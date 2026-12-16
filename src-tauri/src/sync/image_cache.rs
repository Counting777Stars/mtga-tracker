use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use reqwest::header::{ACCEPT, USER_AGENT};
use tracing::warn;

use crate::db::repo::StoredCardRow;
use crate::error::AppError;

const MAX_IMAGE_BYTES: usize = 15 * 1024 * 1024;
const MIN_IMAGE_BYTES: usize = 256;
static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Default)]
pub struct CachedCardImages {
    pub art_crop_path: Option<String>,
    pub front_img_path: Option<String>,
    pub back_img_path: Option<String>,
    pub front_img_lang: String,
}

pub struct ImageCacheService {
    crop_dir: PathBuf,
    zhs_dir: PathBuf,
    en_dir: PathBuf,
    back_dir: PathBuf,
    http: reqwest::Client,
}

fn detect_image_format(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some("jpg");
    }
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some("png");
    }
    None
}

#[cfg(windows)]
fn atomic_replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::core::PCWSTR;
    use windows::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let src_w: Vec<u16> = src
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let dst_w: Vec<u16> = dst
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        MoveFileExW(
            PCWSTR(src_w.as_ptr()),
            PCWSTR(dst_w.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    }
    .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e.to_string()))
}

#[cfg(not(windows))]
fn atomic_replace_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::rename(src, dst)
}

impl ImageCacheService {
    pub fn new(base_cache_dir: &Path) -> Result<Self, AppError> {
        let crop_dir = base_cache_dir.join("crop");
        let zhs_dir = base_cache_dir.join("zhs");
        let en_dir = base_cache_dir.join("en");
        let back_dir = base_cache_dir.join("back");

        for dir in [&crop_dir, &zhs_dir, &en_dir, &back_dir] {
            fs::create_dir_all(dir).map_err(|e| AppError::io(e.to_string()))?;
        }

        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| AppError::network(crate::sync::describe_http_error(&e), false))?;

        Ok(Self {
            crop_dir,
            zhs_dir,
            en_dir,
            back_dir,
            http,
        })
    }

    fn stem_for_card(arena_id: i64) -> String {
        format!("gid_{arena_id}")
    }

    fn find_existing(dir: &Path, stem: &str) -> Option<PathBuf> {
        for ext in ["webp", "jpg", "png"] {
            let candidate = dir.join(format!("{stem}.{ext}"));
            if let Ok(meta) = fs::metadata(&candidate) {
                if meta.len() > MIN_IMAGE_BYTES as u64 {
                    return Some(candidate);
                }
            }
        }
        None
    }

    /// Validates magic bytes + size bounds and replaces target atomically via `MoveFileExW` without deleting first.
    pub fn write_atomic(target_path: &Path, bytes: &[u8]) -> Result<PathBuf, AppError> {
        if bytes.len() <= MIN_IMAGE_BYTES || bytes.len() > MAX_IMAGE_BYTES {
            return Err(AppError::network(
                format!("downloaded image payload size out of bounds: {}", bytes.len()),
                false,
            ));
        }
        if detect_image_format(bytes).is_none() {
            return Err(AppError::new(
                "PARSE_ERROR",
                "downloaded payload is not a valid WebP/JPEG/PNG image",
                false,
            ));
        }
        if let Some(parent) = target_path.parent() {
            fs::create_dir_all(parent).map_err(|e| AppError::io(e.to_string()))?;
        }

        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let tmp_name = format!(
            "{}.{}.{}.tmp",
            target_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("img"),
            pid,
            seq
        );
        let tmp_path = target_path.with_file_name(tmp_name);

        if let Err(err) = fs::write(&tmp_path, bytes) {
            let _ = fs::remove_file(&tmp_path);
            return Err(AppError::io(err.to_string()));
        }

        if let Err(err) = atomic_replace_file(&tmp_path, target_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(AppError::io(err.to_string()));
        }

        Ok(target_path.to_path_buf())
    }

    async fn download_to_dir(
        &self,
        url: &str,
        dir: &Path,
        stem: &str,
    ) -> Result<Option<PathBuf>, AppError> {
        if let Some(existing) = Self::find_existing(dir, stem) {
            return Ok(Some(existing));
        }
        let trimmed = url.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }

        let resp = self
            .http
            .get(trimmed)
            .header(USER_AGENT, "MTGATracker/0.1 (Windows; Rust)")
            .header(ACCEPT, "image/webp,image/png,image/jpeg,image/*,*/*")
            .send()
            .await
            .map_err(|e| AppError::network(crate::sync::describe_http_error(&e), true))?;

        if !resp.status().is_success() {
            return Ok(None);
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| AppError::network(crate::sync::describe_http_error(&e), true))?;
        let Some(ext) = detect_image_format(&bytes) else {
            return Ok(None);
        };
        let target = dir.join(format!("{stem}.{ext}"));
        let saved = Self::write_atomic(&target, &bytes)?;
        Ok(Some(saved))
    }

    pub fn get_cached_only(
        &self,
        arena_id: i64,
        preferred_lang: &str,
        is_dfc: bool,
    ) -> CachedCardImages {
        let stem = Self::stem_for_card(arena_id);
        let crop = Self::find_existing(&self.crop_dir, &stem);
        let zhs = Self::find_existing(&self.zhs_dir, &stem);
        let en = Self::find_existing(&self.en_dir, &stem);
        let back = if is_dfc {
            let back_zh = Self::find_existing(&self.back_dir, &format!("{stem}_zh"));
            let back_en = Self::find_existing(&self.back_dir, &format!("{stem}_en"));
            if preferred_lang == "zh" {
                back_zh.or(back_en)
            } else {
                back_en
            }
        } else {
            None
        };

        let (front, front_lang) = if preferred_lang == "zh" {
            if let Some(p) = zhs {
                (Some(p), "zh".to_string())
            } else {
                (en, "en".to_string())
            }
        } else {
            (en, "en".to_string())
        };

        CachedCardImages {
            art_crop_path: crop.map(|p| p.to_string_lossy().into_owned()),
            front_img_path: front.map(|p| p.to_string_lossy().into_owned()),
            back_img_path: back.map(|p| p.to_string_lossy().into_owned()),
            front_img_lang: front_lang,
        }
    }

    /// Issue #221: returns verified `.webp` paths from local cache `(front_candidates, crop_candidates)`
    /// ordered by language preference, keeping front-image artwork priority over crop fallback.
    pub fn webp_template_candidates(
        &self,
        arena_id: i64,
        preferred_lang: &str,
        max_bytes: u64,
    ) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let stem = Self::stem_for_card(arena_id);
        let check = |dir: &Path| -> Option<PathBuf> {
            let p = dir.join(format!("{stem}.webp"));
            let meta = fs::metadata(&p).ok()?;
            if meta.is_file() && meta.len() > MIN_IMAGE_BYTES as u64 && meta.len() <= max_bytes {
                Some(p)
            } else {
                None
            }
        };
        let fronts = if preferred_lang == "zh" {
            [check(&self.zhs_dir), check(&self.en_dir)]
        } else {
            [check(&self.en_dir), check(&self.zhs_dir)]
        }
        .into_iter()
        .flatten()
        .collect();
        let crops = check(&self.crop_dir).into_iter().collect();
        (fronts, crops)
    }

    pub async fn ensure_card_images(
        &self,
        card: &StoredCardRow,
        preferred_lang: &str,
    ) -> CachedCardImages {
        let stem = Self::stem_for_card(card.arena_id);
        let pref_zh = preferred_lang == "zh";

        let art_crop = if let Some(existing) = Self::find_existing(&self.crop_dir, &stem) {
            Some(existing)
        } else if let Some(url) = card.art_crop_url.as_deref() {
            match self.download_to_dir(url, &self.crop_dir, &stem).await {
                Ok(saved) => saved,
                Err(err) => {
                    warn!(
                        arena_id = card.arena_id,
                        url,
                        error = %err.message,
                        "image download failed (art_crop)"
                    );
                    None
                }
            }
        } else {
            None
        };

        let mut front: Option<PathBuf> = None;
        let mut front_lang = "en".to_string();

        if pref_zh {
            if let Some(existing) = Self::find_existing(&self.zhs_dir, &stem) {
                front = Some(existing);
                front_lang = "zh".to_string();
            } else if let Some(url) = card.zhs_img_url.as_deref() {
                match self.download_to_dir(url, &self.zhs_dir, &stem).await {
                    Ok(Some(saved)) => {
                        front = Some(saved);
                        front_lang = "zh".to_string();
                    }
                    Ok(None) => {}
                    Err(err) => warn!(
                        arena_id = card.arena_id,
                        url,
                        error = %err.message,
                        "image download failed (front zh)"
                    ),
                }
            }
        }

        if front.is_none() {
            if let Some(existing) = Self::find_existing(&self.en_dir, &stem) {
                front = Some(existing);
                front_lang = "en".to_string();
            } else if let Some(url) = card.en_img_url.as_deref() {
                match self.download_to_dir(url, &self.en_dir, &stem).await {
                    Ok(Some(saved)) => {
                        front = Some(saved);
                        front_lang = "en".to_string();
                    }
                    Ok(None) => {}
                    Err(err) => warn!(
                        arena_id = card.arena_id,
                        url,
                        error = %err.message,
                        "image download failed (front en)"
                    ),
                }
            }
        }

        let mut back: Option<PathBuf> = None;
        if card.is_dfc {
            if pref_zh {
                let back_zh_stem = format!("{stem}_zh");
                back = Self::find_existing(&self.back_dir, &back_zh_stem);
                if back.is_none() {
                    if let Some(url) = card.back_zhs_url.as_deref() {
                        match self
                            .download_to_dir(url, &self.back_dir, &back_zh_stem)
                            .await
                        {
                            Ok(saved) => back = saved,
                            Err(err) => warn!(
                                arena_id = card.arena_id,
                                url,
                                error = %err.message,
                                "image download failed (back zh)"
                            ),
                        }
                    }
                }
            }
            if back.is_none() {
                let back_en_stem = format!("{stem}_en");
                back = Self::find_existing(&self.back_dir, &back_en_stem);
                if back.is_none() {
                    if let Some(url) = card.back_en_url.as_deref() {
                        match self
                            .download_to_dir(url, &self.back_dir, &back_en_stem)
                            .await
                        {
                            Ok(saved) => back = saved,
                            Err(err) => warn!(
                                arena_id = card.arena_id,
                                url,
                                error = %err.message,
                                "image download failed (back en)"
                            ),
                        }
                    }
                }
            }
        }

        CachedCardImages {
            art_crop_path: art_crop.map(|p| p.to_string_lossy().into_owned()),
            front_img_path: front.map(|p| p.to_string_lossy().into_owned()),
            back_img_path: back.map(|p| p.to_string_lossy().into_owned()),
            front_img_lang: front_lang,
        }
    }
}
