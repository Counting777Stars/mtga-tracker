use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use regex::Regex;

use crate::models::HealthCheckStatus;

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub app_data_dir: PathBuf,
    pub db_path: PathBuf,
    pub image_cache_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub seed_dir: PathBuf,
}

impl AppPaths {
    pub fn from_base_dir(app_data_dir: PathBuf, seed_dir: PathBuf) -> Self {
        let db_path = app_data_dir.join("mtga_tracker.sqlite");
        let image_cache_dir = app_data_dir.join("cache").join("images");
        let logs_dir = app_data_dir.join("logs");
        let _ = fs::create_dir_all(&app_data_dir);
        let _ = fs::create_dir_all(&image_cache_dir);
        let _ = fs::create_dir_all(&logs_dir);
        Self {
            app_data_dir,
            db_path,
            image_cache_dir,
            logs_dir,
            seed_dir,
        }
    }

    pub fn resolve_default_app_data() -> PathBuf {
        if let Ok(override_dir) = std::env::var("MTGA_TRACKER_HOME") {
            if !override_dir.trim().is_empty() {
                return PathBuf::from(override_dir);
            }
        }
        if let Ok(appdata) = std::env::var("APPDATA") {
            if !appdata.trim().is_empty() {
                return PathBuf::from(appdata).join("com.mtgatracker.app");
            }
        }
        std::env::temp_dir().join("com.mtgatracker.app")
    }
}

/// Parses Steam's `libraryfolders.vdf` to locate all configured Steam library root paths.
pub fn parse_steam_library_folders(vdf_path: &Path) -> Vec<PathBuf> {
    let Ok(raw) = fs::read_to_string(vdf_path) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();

    if let Ok(re) = Regex::new(r#"(?i)"path"\s+"([^"]+)""#) {
        for cap in re.captures_iter(&raw) {
            let unescaped = cap[1].replace("\\\\", "\\");
            let key = unescaped.to_lowercase();
            if seen.insert(key) {
                paths.push(PathBuf::from(unescaped));
            }
        }
    }

    if paths.is_empty() {
        if let Ok(re_legacy) = Regex::new(r#""\d+"\s+"([A-Za-z]:[^"]+)""#) {
            for cap in re_legacy.captures_iter(&raw) {
                let unescaped = cap[1].replace("\\\\", "\\");
                let key = unescaped.to_lowercase();
                if seen.insert(key) {
                    paths.push(PathBuf::from(unescaped));
                }
            }
        }
    }

    paths
}

#[cfg(windows)]
fn read_windows_registry_str(use_hkcu: bool, subkey: &str, value_name: &str) -> Option<String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
        HKEY_LOCAL_MACHINE, KEY_READ, REG_SZ, REG_VALUE_TYPE,
    };

    let root = if use_hkcu {
        HKEY_CURRENT_USER
    } else {
        HKEY_LOCAL_MACHINE
    };
    let subkey_w: Vec<u16> = subkey.encode_utf16().chain(std::iter::once(0)).collect();
    let value_w: Vec<u16> = value_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();

    let mut hkey = HKEY::default();
    let open_res = unsafe {
        RegOpenKeyExW(
            root,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if open_res.is_err() {
        return None;
    }

    let mut val_type = REG_VALUE_TYPE::default();
    let mut size: u32 = 0;
    let q1 = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value_w.as_ptr()),
            None,
            Some(&mut val_type),
            None,
            Some(&mut size),
        )
    };
    if q1.is_err() || size == 0 {
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        return None;
    }

    let mut buf = vec![0u8; size as usize];
    let q2 = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(value_w.as_ptr()),
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr()),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if q2.is_err() || val_type != REG_SZ {
        return None;
    }

    let words: Vec<u16> = buf
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&w| w != 0)
        .collect();
    let s = OsString::from_wide(&words).to_string_lossy().trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(not(windows))]
fn read_windows_registry_str(_use_hkcu: bool, _subkey: &str, _value_name: &str) -> Option<String> {
    None
}

/// 本机实际存在的盘符（禁止硬编码 C–F，AGENTS 红线 4）。
///
/// 使用 `GetLogicalDrives` 位掩码；非 Windows 返回空（本项目仅支持 Windows 目标）。
#[cfg(windows)]
fn logical_drive_letters() -> Vec<char> {
    use windows::Win32::Storage::FileSystem::GetLogicalDrives;

    // SAFETY: GetLogicalDrives 无参数、无失败副作用；返回值位 0..25 对应 A..Z。
    let mask = unsafe { GetLogicalDrives() };
    (0..26u32)
        .filter(|bit| mask & (1u32 << bit) != 0)
        .map(|bit| (b'A' + bit as u8) as char)
        .collect()
}

#[cfg(not(windows))]
fn logical_drive_letters() -> Vec<char> {
    Vec::new()
}

fn steam_root_candidates() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let reg_queries = [
        (true, r"Software\Valve\Steam", "SteamPath"),
        (false, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
        (false, r"SOFTWARE\Valve\Steam", "InstallPath"),
    ];
    for (hkcu, sub, val) in reg_queries {
        if let Some(found) = read_windows_registry_str(hkcu, sub, val) {
            roots.push(PathBuf::from(found));
        }
    }
    for drive in logical_drive_letters() {
        roots.push(PathBuf::from(format!("{drive}:\\Program Files (x86)\\Steam")));
        roots.push(PathBuf::from(format!("{drive}:\\Program Files\\Steam")));
        roots.push(PathBuf::from(format!("{drive}:\\Steam")));
    }

    let mut dedup = Vec::new();
    let mut seen = HashSet::new();
    for r in roots {
        let k = r.to_string_lossy().to_lowercase();
        if seen.insert(k) {
            dedup.push(r);
        }
    }
    dedup
}

pub fn find_mtga_install_dir(override_dir: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(ov) = override_dir {
        if !ov.as_os_str().is_empty() {
            candidates.push(ov.to_path_buf());
        }
    }
    if let Ok(env_dir) = std::env::var("MTGA_INSTALL_DIR") {
        if !env_dir.trim().is_empty() {
            candidates.push(PathBuf::from(env_dir));
        }
    }

    for (hkcu, sub, val) in [
        (false, r"SOFTWARE\Wizards of the Coast\MTGA", "InstallPath"),
        (false, r"SOFTWARE\WOW6432Node\Wizards of the Coast\MTGA", "InstallPath"),
        (true, r"Software\Wizards of the Coast\MTGA", "InstallPath"),
    ] {
        if let Some(p) = read_windows_registry_str(hkcu, sub, val) {
            candidates.push(PathBuf::from(p));
        }
    }

    for steam_root in steam_root_candidates() {
        candidates.push(steam_root.join("steamapps").join("common").join("MTGA"));
        let vdf = steam_root.join("steamapps").join("libraryfolders.vdf");
        for lib_root in parse_steam_library_folders(&vdf) {
            candidates.push(lib_root.join("steamapps").join("common").join("MTGA"));
        }
    }

    for drive in logical_drive_letters() {
        candidates.push(PathBuf::from(format!(
            "{drive}:\\Program Files\\Wizards of the Coast\\MTGA"
        )));
        candidates.push(PathBuf::from(format!(
            "{drive}:\\Program Files (x86)\\Wizards of the Coast\\MTGA"
        )));
        candidates.push(PathBuf::from(format!(
            "{drive}:\\Program Files\\Epic Games\\MagicTheGatheringArena"
        )));
        candidates.push(PathBuf::from(format!(
            "{drive}:\\SteamLibrary\\steamapps\\common\\MTGA"
        )));
    }

    candidates
        .into_iter()
        .find(|path| path.exists() && path.join("MTGA_Data").exists())
}

pub fn find_mtga_card_db(install_dir: Option<&Path>) -> Option<PathBuf> {
    let dir = install_dir?;
    let raw_dir = dir.join("MTGA_Data").join("Downloads").join("Raw");
    let entries = fs::read_dir(raw_dir).ok()?;

    let mut matches: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
            if name.starts_with("Raw_CardDatabase_") && name.ends_with(".mtga") {
                let mtime = entry
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                matches.push((mtime, path));
            }
        }
    }
    matches.sort_by_key(|(t, _)| *t);
    matches.pop().map(|(_, p)| p)
}

pub fn find_bepinex_card_db(install_dir: Option<&Path>) -> Option<PathBuf> {
    let dir = install_dir?;
    let path = dir.join("BepInEx").join("extras").join("Raw_CardDatabase.mtga");
    if path.exists() {
        Some(path)
    } else {
        None
    }
}

pub fn find_player_log(override_log: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(ov) = override_log {
        if !ov.as_os_str().is_empty() {
            candidates.push(ov.to_path_buf());
        }
    }
    if let Ok(env_log) = std::env::var("MTGA_PLAYER_LOG") {
        if !env_log.trim().is_empty() {
            candidates.push(PathBuf::from(env_log));
        }
    }
    if let Ok(userprofile) = std::env::var("USERPROFILE") {
        candidates.push(
            PathBuf::from(userprofile)
                .join("AppData")
                .join("LocalLow")
                .join("Wizards Of The Coast")
                .join("MTGA")
                .join("Player.log"),
        );
    }
    if let Ok(local_appdata) = std::env::var("LOCALAPPDATA") {
        if let Some(appdata_root) = Path::new(&local_appdata).parent() {
            candidates.push(
                appdata_root
                    .join("LocalLow")
                    .join("Wizards Of The Coast")
                    .join("MTGA")
                    .join("Player.log"),
            );
        }
    }

    candidates.into_iter().find(|p| p.exists())
}

const DETAILED_LOG_MARKERS: &[&str] = &[
    "greToClientEvent",
    "DraftStatus",
    "Draft.Notify",
    "EventGetCoursesV2",
    "Client.SceneChange",
    "matchGameRoomStateChangedEvent",
    "DETAILED LOGS: ENABLED",
];

pub fn detect_detailed_logs(log_path: Option<&Path>) -> bool {
    let Some(path) = log_path else {
        return false;
    };
    let Ok(mut file) = File::open(path) else {
        return false;
    };
    let Ok(meta) = file.metadata() else {
        return false;
    };
    let size = meta.len();
    if size == 0 {
        return false;
    }

    let head_len = size.min(65_536) as usize;
    let mut head_buf = vec![0u8; head_len];
    if file.read_exact(&mut head_buf).is_err() {
        return false;
    }
    let mut sample = String::from_utf8_lossy(&head_buf).into_owned();

    if size > 65_536 {
        let tail_start = size.saturating_sub(262_144);
        let tail_len = (size - tail_start) as usize;
        if file.seek(SeekFrom::Start(tail_start)).is_ok() {
            let mut tail_buf = vec![0u8; tail_len];
            if file.read_exact(&mut tail_buf).is_ok() {
                sample.push('\n');
                sample.push_str(&String::from_utf8_lossy(&tail_buf));
            }
        }
    }

    let lower_last_disabled = sample.rfind("DETAILED LOGS: DISABLED");
    let lower_last_enabled = sample.rfind("DETAILED LOGS: ENABLED");
    if let Some(dis_pos) = lower_last_disabled {
        let has_newer_marker = lower_last_enabled.is_some_and(|pos| pos > dis_pos)
            || DETAILED_LOG_MARKERS
                .iter()
                .filter_map(|m| sample.rfind(m))
                .any(|pos| pos > dis_pos);
        return has_newer_marker;
    }

    DETAILED_LOG_MARKERS
        .iter()
        .any(|marker| sample.contains(marker))
}

pub fn run_health_check_sync(
    override_install_dir: Option<&Path>,
    override_log_path: Option<&Path>,
) -> HealthCheckStatus {
    let install_dir = find_mtga_install_dir(override_install_dir);
    let card_db = find_mtga_card_db(install_dir.as_deref());
    let bepinex_db = find_bepinex_card_db(install_dir.as_deref());
    let player_log = find_player_log(override_log_path);
    let detailed_logs_enabled = detect_detailed_logs(player_log.as_deref());

    HealthCheckStatus {
        mtga_installed_detected: install_dir.is_some() && card_db.is_some(),
        mtga_card_db_path: card_db.map(|p| p.to_string_lossy().into_owned()),
        bepinex_detected: bepinex_db.is_some(),
        player_log_found: player_log.is_some(),
        detailed_logs_enabled,
        ai_model_status: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detected_drive_letters_are_valid_uppercase_ascii() {
        let mut drives = logical_drive_letters();
        drives.sort_unstable();
        drives.dedup();
        for drive in drives {
            assert!(drive.is_ascii_uppercase(), "unexpected drive letter: {drive}");
            assert!(matches!(drive, 'A'..='Z'), "out of range: {drive}");
        }
    }
}
