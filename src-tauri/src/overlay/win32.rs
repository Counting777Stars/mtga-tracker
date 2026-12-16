use tracing::{info, warn};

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
fn find_mtga_hwnd() -> Option<windows::Win32::Foundation::HWND> {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::FindWindowW;

    for (class_opt, title_opt) in [(Some("UnityWndClass"), Some("MTGA")), (None, Some("MTGA"))] {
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
            if !h.is_invalid() && !h.0.is_null() {
                return Some(h);
            }
        }
    }
    None
}

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn PrintWindow(
        hwnd: windows::Win32::Foundation::HWND,
        hdcblt: windows::Win32::Graphics::Gdi::HDC,
        nflags: u32,
    ) -> windows::Win32::Foundation::BOOL;
}

/// Captures a single read-only MTGA client frame via `PrintWindow`, downsampled
/// in GDI before copying to CPU grayscale (`(frame, phys_w, phys_h)`).
#[cfg(windows)]
pub fn capture_mtga_client_gray(
    max_width: u32,
) -> Option<(super::draft_grid_detector::GrayFrame, u32, u32)> {
    use std::ffi::c_void;
    use windows::Win32::Foundation::RECT;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
        ReleaseDC, SelectObject, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, DIB_RGB_COLORS, HALFTONE, SRCCOPY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, IsIconic};

    const PW_CLIENTONLY: u32 = 0x0000_0001;
    const PW_RENDERFULLCONTENT: u32 = 0x0000_0002;

    let hwnd = find_mtga_hwnd()?;
    if unsafe { IsIconic(hwnd).as_bool() } {
        return None;
    }
    let mut client = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut client) }.is_err() {
        return None;
    }
    let phys_w = (client.right - client.left).max(0) as u32;
    let phys_h = (client.bottom - client.top).max(0) as u32;
    if phys_w < 320 || phys_h < 180 {
        return None;
    }

    let cap_w = max_width.clamp(320, 1280).min(phys_w);
    let cap_h = ((u64::from(phys_h) * u64::from(cap_w)) / u64::from(phys_w)).max(1) as u32;

    unsafe {
        let hdc_win = GetDC(hwnd);
        if hdc_win.is_invalid() {
            return None;
        }
        let hdc_full = CreateCompatibleDC(hdc_win);
        let hdc_small = CreateCompatibleDC(hdc_win);
        let bmp_full = CreateCompatibleBitmap(hdc_win, phys_w as i32, phys_h as i32);
        let bmp_small = CreateCompatibleBitmap(hdc_win, cap_w as i32, cap_h as i32);

        let mut frame_out = None;
        if !hdc_full.is_invalid()
            && !hdc_small.is_invalid()
            && !bmp_full.is_invalid()
            && !bmp_small.is_invalid()
        {
            let old_full = SelectObject(hdc_full, bmp_full);
            let old_small = SelectObject(hdc_small, bmp_small);
            if PrintWindow(hwnd, hdc_full, PW_CLIENTONLY | PW_RENDERFULLCONTENT).as_bool() {
                let _ = SetStretchBltMode(hdc_small, HALFTONE);
                let stretched = StretchBlt(
                    hdc_small,
                    0,
                    0,
                    cap_w as i32,
                    cap_h as i32,
                    hdc_full,
                    0,
                    0,
                    phys_w as i32,
                    phys_h as i32,
                    SRCCOPY,
                );
                if stretched.as_bool() {
                    let mut bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: cap_w as i32,
                            biHeight: -(cap_h as i32),
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB.0,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let mut bgra = vec![0u8; (cap_w as usize) * (cap_h as usize) * 4];
                    let lines = GetDIBits(
                        hdc_small,
                        bmp_small,
                        0,
                        cap_h,
                        Some(bgra.as_mut_ptr() as *mut c_void),
                        &mut bmi,
                        DIB_RGB_COLORS,
                    );
                    if lines > 0 {
                        let pixels = bgra
                            .chunks_exact(4)
                            .map(|px| {
                                ((u32::from(px[2]) * 77
                                    + u32::from(px[1]) * 150
                                    + u32::from(px[0]) * 29)
                                    >> 8) as u8
                            })
                            .collect();
                        frame_out = Some((
                            super::draft_grid_detector::GrayFrame {
                                width: cap_w,
                                height: cap_h,
                                pixels,
                            },
                            phys_w,
                            phys_h,
                        ));
                    }
                }
            }
            let _ = SelectObject(hdc_small, old_small);
            let _ = SelectObject(hdc_full, old_full);
        }

        if !bmp_small.is_invalid() {
            let _ = DeleteObject(bmp_small);
        }
        if !bmp_full.is_invalid() {
            let _ = DeleteObject(bmp_full);
        }
        if !hdc_small.is_invalid() {
            let _ = DeleteDC(hdc_small);
        }
        if !hdc_full.is_invalid() {
            let _ = DeleteDC(hdc_full);
        }
        let _ = ReleaseDC(hwnd, hdc_win);
        frame_out
    }
}

#[cfg(not(windows))]
pub fn capture_mtga_client_gray(
    _max_width: u32,
) -> Option<(super::draft_grid_detector::GrayFrame, u32, u32)> {
    None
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

    fn hide_overlay_window(&self, overlay_hwnd: isize) -> bool {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
        if overlay_hwnd == 0 {
            return false;
        }
        let hwnd = HWND(overlay_hwnd as *mut core::ffi::c_void);
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        true
    }

    fn log_overlay_window_bounds(
        &self,
        overlay_hwnd: isize,
        requested_width: u32,
        requested_height: u32,
        dpr: f64,
    ) {
        use windows::Win32::Foundation::{HWND, RECT};
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindow, GetWindowLongPtrW, GetWindowRect, GWL_EXSTYLE, GW_CHILD, GW_HWNDNEXT,
            WS_EX_TRANSPARENT,
        };
        if overlay_hwnd == 0 {
            return;
        }
        let hwnd = HWND(overlay_hwnd as *mut core::ffi::c_void);
        let extent = |window: HWND| -> (i32, i32, u32, u32) {
            let mut rect = RECT::default();
            if unsafe { GetWindowRect(window, &mut rect) }.is_err() {
                return (0, 0, 0, 0);
            }
            (
                rect.left,
                rect.top,
                (rect.right - rect.left).max(0) as u32,
                (rect.bottom - rect.top).max(0) as u32,
            )
        };
        let (x, y, width, height) = extent(hwnd);
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        let transparent = (style & WS_EX_TRANSPARENT.0 as isize) != 0;
        info!(
            overlay_hwnd,
            x,
            y,
            width,
            height,
            requested_width,
            requested_height,
            dpr = format!("{dpr:.2}"),
            transparent,
            "overlay window bounds"
        );
        let mut child = match unsafe { GetWindow(hwnd, GW_CHILD) } {
            Ok(window) => window,
            Err(_) => return,
        };
        let mut index = 0;
        while !child.0.is_null() && index < 4 {
            let (cx, cy, cw, ch) = extent(child);
            info!(index, cx, cy, cw, ch, "overlay child window bounds");
            child = match unsafe { GetWindow(child, GW_HWNDNEXT) } {
                Ok(window) => window,
                Err(_) => break,
            };
            index += 1;
        }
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
        use windows::Win32::Foundation::{POINT, RECT};
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        use windows::Win32::UI::WindowsAndMessaging::{
            GetClientRect, GetForegroundWindow, IsIconic,
        };
        use crate::models::PhysicalRect;

        let hwnd = find_mtga_hwnd()?;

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
            GetWindowLongW, SetWindowLongW, GWL_EXSTYLE, WS_EX_LAYERED, WS_EX_NOACTIVATE,
            WS_EX_TRANSPARENT,
        };

        let hwnd = HWND(overlay_hwnd as *mut core::ffi::c_void);
        if hwnd.0.is_null() {
            return Err(AppError::invalid_input("invalid overlay HWND"));
        }

        let layer = WS_EX_LAYERED.0 as i32;
        let no_activate = WS_EX_NOACTIVATE.0 as i32;
        let transparent = WS_EX_TRANSPARENT.0 as i32;

        let current = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) };
        let mut desired = current | layer | no_activate;
        if ignore {
            desired |= transparent;
        } else {
            desired &= !transparent;
        }
        if desired == current {
            // 样式未变化时短路：避免每 33ms tick 都触碰窗口造成透明窗重绘抖动（R5）。
            return Ok(());
        }
        unsafe {
            // 只改扩展样式；不要再触发 frame-changed 重算，否则会走 WM_NCCALCSIZE，
            // 在鼠标进出热区时让 WebView2 透明窗闪烁（Phase 3e R5/OVL-002）。
            SetWindowLongW(hwnd, GWL_EXSTYLE, desired);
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

/// Batch 2C-2 Amendment A：原生 `set_ignore_cursor_events` 走 tao `WindowFlags::apply_diff`
/// 时会按 tao 缓存整体重算 `GWL_EXSTYLE`，抹掉 raw 写入的 `WS_EX_NOACTIVATE`（`ignore=false`
/// 时还会去掉 `WS_EX_LAYERED`）。本函数在**主事件循环线程**紧接原生调用执行：
/// 1) 缺失时补回这两个不变量（已存在则短路；绝不碰 `WS_EX_TRANSPARENT`、不发 `SWP_FRAMECHANGED`），
///    从而保持 `WS_EX_TRANSPARENT` 仍由 Tauri 原生独占写入；
/// 2) 只读父 HWND + 前 4 个子 HWND 的 `GWL_EXSTYLE`，打 1 行日志（实际位与 `requested_ignore`
///    不一致时打 `warn!`，用于实机自证原生写入是否真正生效）。
#[cfg(windows)]
pub fn after_click_through_apply(
    overlay_hwnd: isize,
    requested_ignore: bool,
    reason: &'static str,
) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindow, GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, GW_CHILD, GW_HWNDNEXT,
        WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
    };

    if overlay_hwnd == 0 {
        return;
    }
    let hwnd = HWND(overlay_hwnd as *mut core::ffi::c_void);
    let transparent_bit = WS_EX_TRANSPARENT.0 as isize;
    let no_activate_bit = WS_EX_NOACTIVATE.0 as isize;
    let layered_bit = WS_EX_LAYERED.0 as isize;

    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let invariants = no_activate_bit | layered_bit;
        if style & invariants != invariants {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style | invariants);
        }
    }

    // 以 SetWindowLongPtrW 之后的实际值为准（不信任本地变量，失败时也能暴露真实状态）。
    let parent_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    let transparent = parent_style & transparent_bit != 0;
    let layered = parent_style & layered_bit != 0;
    let no_activate = parent_style & no_activate_bit != 0;

    let mut children: u32 = 0;
    let mut child_transparent_mask: u32 = 0;
    let mut child = unsafe { GetWindow(hwnd, GW_CHILD) }.ok();
    while let Some(window) = child {
        if window.0.is_null() || children >= 4 {
            break;
        }
        let child_style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
        if child_style & transparent_bit != 0 {
            child_transparent_mask |= 1 << children;
        }
        children += 1;
        child = unsafe { GetWindow(window, GW_HWNDNEXT) }.ok();
    }

    if transparent == requested_ignore {
        info!(
            overlay_hwnd,
            reason,
            requested_ignore,
            transparent,
            layered,
            no_activate,
            children,
            child_transparent_mask = format!("0x{child_transparent_mask:x}"),
            "overlay click-through state"
        );
    } else {
        warn!(
            overlay_hwnd,
            reason,
            requested_ignore,
            transparent,
            layered,
            no_activate,
            children,
            child_transparent_mask = format!("0x{child_transparent_mask:x}"),
            "overlay click-through state mismatch"
        );
    }
}

#[cfg(not(windows))]
pub fn after_click_through_apply(
    _overlay_hwnd: isize,
    _requested_ignore: bool,
    _reason: &'static str,
) {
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
