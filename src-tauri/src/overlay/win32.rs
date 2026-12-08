use crate::error::AppError;
use crate::models::{GameWindowMetrics, LogicalRect, PhysicalRect};
use crate::traits::OverlayPlatform;

#[cfg(windows)]
pub struct WindowsOverlayPlatform;

#[cfg(windows)]
impl WindowsOverlayPlatform {
    pub fn new() -> Self {
        Self
    }

    fn dpi_scale_for_hwnd(hwnd: windows::Win32::Foundation::HWND) -> f64 {
        use windows::Win32::UI::HiDpi::GetDpiForWindow;
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi == 0 {
            1.0
        } else {
            f64::from(dpi) / 96.0
        }
    }
}

#[cfg(windows)]
impl OverlayPlatform for WindowsOverlayPlatform {
    fn primary_work_area(&self) -> Option<PhysicalRect> {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETWORKAREA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        };
        let mut rect = RECT::default();
        let result = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some(&mut rect as *mut RECT as *mut std::ffi::c_void),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        if result.is_err() {
            return None;
        }
        let width = (rect.right - rect.left).max(0) as u32;
        let height = (rect.bottom - rect.top).max(0) as u32;
        if width == 0 || height == 0 {
            return None;
        }
        Some(PhysicalRect {
            x: rect.left,
            y: rect.top,
            width,
            height,
        })
    }

    fn foreground_window(&self) -> isize {
        use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        unsafe { GetForegroundWindow().0 as isize }
    }

    fn show_overlay_no_activate(&self, overlay_hwnd: isize) -> bool {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongPtrW, SetWindowLongPtrW, ShowWindow, GWL_EXSTYLE, SW_SHOWNA,
            WS_EX_NOACTIVATE,
        };
        if overlay_hwnd == 0 {
            return false;
        }
        let hwnd = HWND(overlay_hwnd as *mut std::ffi::c_void);
        unsafe {
            // 透明置顶层必须始终 WS_EX_NOACTIVATE，否则 show() 会短暂抢焦点，
            // 触发 poll_loop 的焦点乒乓（Phase 3d H0）。
            let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let no_activate = WS_EX_NOACTIVATE.0 as isize;
            if style & no_activate == 0 {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | no_activate);
            }
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }
        true
    }

    fn enable_dpi_awareness(&self) {
        use windows::Win32::UI::HiDpi::{
            SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        };
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    }

    fn find_mtga_window_metrics(&self) -> Option<GameWindowMetrics> {
        use windows::core::PCWSTR;
        use windows::Win32::Foundation::{HWND, POINT, RECT};
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        use windows::Win32::UI::WindowsAndMessaging::{
            FindWindowW, GetClientRect, GetForegroundWindow, IsIconic,
        };
        use crate::models::PhysicalRect;

        let mut hwnd = HWND::default();
        for (class_opt, title_opt) in [(Some("UnityWndClass"), Some("MTGA")), (None, Some("MTGA"))]
        {
            let class_w: Option<Vec<u16>> =
                class_opt.map(|s| s.encode_utf16().chain(std::iter::once(0)).collect());
            let title_w: Option<Vec<u16>> =
                title_opt.map(|s| s.encode_utf16().chain(std::iter::once(0)).collect());
            let found = unsafe {
                FindWindowW(
                    class_w
                        .as_ref()
                        .map(|v| PCWSTR(v.as_ptr()))
                        .unwrap_or(PCWSTR::null()),
                    title_w
                        .as_ref()
                        .map(|v| PCWSTR(v.as_ptr()))
                        .unwrap_or(PCWSTR::null()),
                )
            };
            if let Ok(h) = found {
                if !h.is_invalid() && h.0 != std::ptr::null_mut() {
                    hwnd = h;
                    break;
                }
            }
        }

        if hwnd.0.is_null() {
            return None;
        }

        let scale = Self::dpi_scale_for_hwnd(hwnd);
        if unsafe { IsIconic(hwnd).as_bool() } {
            let zero_logical = LogicalRect {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
            };
            return Some(GameWindowMetrics {
                rect: zero_logical,
                physical_rect: PhysicalRect::default(),
                safe_viewport: zero_logical,
                scale_factor: scale,
                focused: false,
                minimized: true,
            });
        }

        let mut client = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
            return None;
        }
        let mut origin = POINT { x: 0, y: 0 };
        if !unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
            return None;
        }

        let phys_w = (client.right - client.left).max(0) as u32;
        let phys_h = (client.bottom - client.top).max(0) as u32;
        let width = f64::from(phys_w) / scale;
        let height = f64::from(phys_h) / scale;
        if width < 200.0 || height < 200.0 {
            return None;
        }

        let rect = LogicalRect {
            x: f64::from(origin.x) / scale,
            y: f64::from(origin.y) / scale,
            width,
            height,
        };
        let safe_viewport = self.compute_16_9_safe_viewport(rect);
        let focused = unsafe { GetForegroundWindow() == hwnd };

        Some(GameWindowMetrics {
            rect,
            physical_rect: PhysicalRect {
                x: origin.x,
                y: origin.y,
                width: phys_w,
                height: phys_h,
            },
            safe_viewport,
            scale_factor: scale,
            focused,
            minimized: false,
        })
    }

    fn set_click_through(&self, overlay_hwnd: isize, ignore: bool) -> Result<(), AppError> {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_LAYERED, WS_EX_NOACTIVATE,
            WS_EX_TRANSPARENT,
        };

        let hwnd = HWND(overlay_hwnd as *mut core::ffi::c_void);
        if hwnd.0.is_null() {
            return Err(AppError::invalid_input("invalid overlay HWND"));
        }

        let mut ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) };
        let layered = WS_EX_LAYERED.0 as i32;
        let noactivate = WS_EX_NOACTIVATE.0 as i32;
        let transparent = WS_EX_TRANSPARENT.0 as i32;

        ex_style |= layered | noactivate;
        if ignore {
            ex_style |= transparent;
        } else {
            ex_style &= !transparent;
        }

        unsafe {
            SetWindowLongW(hwnd, GWL_EXSTYLE, ex_style);
            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
        Ok(())
    }

    fn get_cursor_logical(&self, reference_hwnd: isize) -> Option<(f64, f64)> {
        use windows::Win32::Foundation::{HWND, POINT};
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

        // Under Per-Monitor DPI v2, both `GetCursorPos` and `ClientToScreen` report physical
        // virtual-screen pixels, so dividing both by `dpi_scale_for_hwnd(overlay_hwnd)` makes
        // `(cursor - overlay_origin)` exact overlay-local CSS logical px even across mixed-DPI monitors.
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_err() {
            return None;
        }
        let hwnd = HWND(reference_hwnd as *mut core::ffi::c_void);
        let scale = if hwnd.0.is_null() {
            1.0
        } else {
            Self::dpi_scale_for_hwnd(hwnd)
        };
        Some((f64::from(pt.x) / scale, f64::from(pt.y) / scale))
    }

    fn get_window_client_rect_logical(&self, overlay_hwnd: isize) -> Option<(LogicalRect, f64)> {
        use windows::Win32::Foundation::{HWND, POINT, RECT};
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, IsIconic};

        let hwnd = HWND(overlay_hwnd as *mut core::ffi::c_void);
        if hwnd.0.is_null() || unsafe { IsIconic(hwnd).as_bool() } {
            return None;
        }
        let mut client = RECT::default();
        if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
            return None;
        }
        let mut origin = POINT { x: 0, y: 0 };
        if !unsafe { ClientToScreen(hwnd, &mut origin) }.as_bool() {
            return None;
        }
        let scale = Self::dpi_scale_for_hwnd(hwnd);
        let width = f64::from(client.right - client.left) / scale;
        let height = f64::from(client.bottom - client.top) / scale;
        if width < 1.0 || height < 1.0 {
            return None;
        }
        Some((
            LogicalRect {
                x: f64::from(origin.x) / scale,
                y: f64::from(origin.y) / scale,
                width,
                height,
            },
            scale,
        ))
    }
}

pub struct StubOverlayPlatform;

impl OverlayPlatform for StubOverlayPlatform {
    fn enable_dpi_awareness(&self) {}

    fn find_mtga_window_metrics(&self) -> Option<GameWindowMetrics> {
        None
    }

    fn set_click_through(&self, _overlay_hwnd: isize, _ignore: bool) -> Result<(), AppError> {
        Ok(())
    }

    fn get_cursor_logical(&self, _reference_hwnd: isize) -> Option<(f64, f64)> {
        None
    }
}

pub fn create_overlay_platform() -> Box<dyn OverlayPlatform> {
    #[cfg(windows)]
    {
        Box::new(WindowsOverlayPlatform::new())
    }
    #[cfg(not(windows))]
    {
        Box::new(StubOverlayPlatform)
    }
}
