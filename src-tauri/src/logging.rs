use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use regex::Regex;
use tracing_subscriber::fmt::writer::MakeWriter;
use tracing_subscriber::{fmt, EnvFilter};

pub const MAX_LOG_FILE_BYTES: u64 = 5 * 1024 * 1024;
pub const MAX_LOG_FILES: usize = 5;

static LOGGER_INIT: OnceLock<()> = OnceLock::new();

pub struct RollingFileWriter {
    dir: PathBuf,
    prefix: String,
    max_bytes: u64,
    state: Mutex<RollingState>,
}

struct RollingState {
    file: Option<File>,
    current_size: u64,
}

impl RollingFileWriter {
    pub fn new(dir: PathBuf, prefix: impl Into<String>) -> Self {
        Self::with_max_bytes(dir, prefix, MAX_LOG_FILE_BYTES)
    }

    pub fn with_max_bytes(dir: PathBuf, prefix: impl Into<String>, max_bytes: u64) -> Self {
        let _ = fs::create_dir_all(&dir);
        let prefix = prefix.into();
        let active = dir.join(format!("{prefix}.log"));
        let current_size = fs::metadata(&active).map(|m| m.len()).unwrap_or(0);
        let file = OpenOptions::new().create(true).append(true).open(&active).ok();
        Self {
            dir,
            prefix,
            max_bytes: max_bytes.max(1024),
            state: Mutex::new(RollingState { file, current_size }),
        }
    }

    fn rotate_locked(&self, state: &mut RollingState) {
        state.file.take();
        for idx in (1..MAX_LOG_FILES).rev() {
            let src = if idx == 1 {
                self.dir.join(format!("{}.log", self.prefix))
            } else {
                self.dir.join(format!("{}.{}.log", self.prefix, idx - 1))
            };
            let dst = self.dir.join(format!("{}.{}.log", self.prefix, idx));
            if src.exists() {
                let _ = fs::remove_file(&dst);
                let _ = fs::rename(&src, &dst);
            }
        }
        let active = self.dir.join(format!("{}.log", self.prefix));
        state.file = OpenOptions::new().create(true).append(true).open(&active).ok();
        state.current_size = 0;
    }

    /// Writes a scrubbed log buffer to the active rolling file, ensuring rotation and size bounds.
    pub fn write_scrubbed(&self, raw: &[u8]) -> std::io::Result<usize> {
        let text = String::from_utf8_lossy(raw);
        let scrubbed = redact_sensitive(&text);
        let max_len = self.max_bytes as usize;
        let bytes = if scrubbed.len() > max_len {
            let mut end = max_len.saturating_sub(16);
            while end > 0 && !scrubbed.is_char_boundary(end) {
                end -= 1;
            }
            format!("{}\n", &scrubbed[..end]).into_bytes()
        } else {
            scrubbed.into_bytes()
        };

        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.current_size + bytes.len() as u64 > self.max_bytes {
            self.rotate_locked(&mut guard);
        }
        if let Some(f) = guard.file.as_mut() {
            f.write_all(&bytes)?;
            guard.current_size += bytes.len() as u64;
        }
        Ok(raw.len())
    }
}

pub struct LockedFileHandle<'a> {
    writer: &'a RollingFileWriter,
    buf: Vec<u8>,
}

impl LockedFileHandle<'_> {
    fn drain_complete_lines(&mut self) -> std::io::Result<()> {
        if let Some(pos) = self.buf.iter().rposition(|&b| b == b'\n') {
            let chunk = self.buf[..=pos].to_vec();
            self.buf.drain(..=pos);
            self.writer.write_scrubbed(&chunk)?;
        } else if self.buf.len() > self.writer.max_bytes as usize {
            let chunk = std::mem::take(&mut self.buf);
            self.writer.write_scrubbed(&chunk)?;
        }
        Ok(())
    }

    fn drain_all(&mut self) -> std::io::Result<()> {
        if !self.buf.is_empty() {
            let chunk = std::mem::take(&mut self.buf);
            self.writer.write_scrubbed(&chunk)?;
        }
        Ok(())
    }
}

impl Write for LockedFileHandle<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.buf.extend_from_slice(buf);
        self.drain_complete_lines()?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.drain_all()?;
        let mut guard = self.writer.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = guard.file.as_mut() {
            f.flush()?;
        }
        Ok(())
    }
}

impl Drop for LockedFileHandle<'_> {
    fn drop(&mut self) {
        let _ = self.drain_all();
    }
}

impl<'a> MakeWriter<'a> for RollingFileWriter {
    type Writer = LockedFileHandle<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        LockedFileHandle {
            writer: self,
            buf: Vec::with_capacity(256),
        }
    }
}

pub fn init_logging(logs_dir: &Path) {
    LOGGER_INIT.get_or_init(|| {
        let writer = RollingFileWriter::new(logs_dir.to_path_buf(), "mtga-tracker");
        let filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| EnvFilter::new("info,reqwest=warn,rusqlite=warn"));
        let _ = fmt()
            .with_env_filter(filter)
            .with_writer(writer)
            .with_ansi(false)
            .try_init();
    });
}

/// Scrubs access tokens, passwords, 6-digit OTP codes, Ed25519 PEM keys, and Arena Account IDs.
pub fn redact_sensitive(input: &str) -> String {
    static RE_JSON_SECRET_STR: OnceLock<Regex> = OnceLock::new();
    static RE_JSON_SECRET_NUM: OnceLock<Regex> = OnceLock::new();
    static RE_JSON_ARENA_ID_STR: OnceLock<Regex> = OnceLock::new();
    static RE_JSON_ARENA_ID_NUM: OnceLock<Regex> = OnceLock::new();
    static RE_KV_SECRET_DQUOTED: OnceLock<Regex> = OnceLock::new();
    static RE_KV_SECRET_SQUOTED: OnceLock<Regex> = OnceLock::new();
    static RE_KV_SECRET_KEY: OnceLock<Regex> = OnceLock::new();
    static RE_KV_ARENA_DQUOTED: OnceLock<Regex> = OnceLock::new();
    static RE_KV_ARENA_SQUOTED: OnceLock<Regex> = OnceLock::new();
    static RE_KV_ARENA_KEY: OnceLock<Regex> = OnceLock::new();
    static RE_BEARER: OnceLock<Regex> = OnceLock::new();
    static RE_HEADER_SECRET: OnceLock<Regex> = OnceLock::new();
    static RE_BASIC_AUTH: OnceLock<Regex> = OnceLock::new();
    static RE_PEM: OnceLock<Regex> = OnceLock::new();

    let json_secret_str = RE_JSON_SECRET_STR.get_or_init(|| {
        Regex::new(
            r#"(?i)("(?:access_token|accessToken|refresh_token|refreshToken|client_secret|clientSecret|password|otp|otp_code|otpCode|verification_code|verificationCode|secret|private_key|privateKey)"\s*:\s*")((?:[^"\\]|\\.)*)(")"#,
        )
        .expect("valid regex")
    });
    let json_secret_num = RE_JSON_SECRET_NUM.get_or_init(|| {
        Regex::new(
            r#"(?i)("(?:access_token|accessToken|refresh_token|refreshToken|client_secret|clientSecret|password|otp|otp_code|otpCode|verification_code|verificationCode|secret|private_key|privateKey)"\s*:\s*)(-?\d+(?:\.\d+)?)\b"#,
        )
        .expect("valid regex")
    });
    let json_arena_str = RE_JSON_ARENA_ID_STR.get_or_init(|| {
        Regex::new(
            r#"(?i)("(?:accountId|account_id|playerId|player_id|screenName|screen_name|displayName|display_name|nickname|userId|user_id|playerName|player_name|sessionId|session_id|matchId|match_id|transactionId|transaction_id)"\s*:\s*")((?:[^"\\]|\\.)*)(")"#,
        )
        .expect("valid regex")
    });
    let json_arena_num = RE_JSON_ARENA_ID_NUM.get_or_init(|| {
        Regex::new(
            r#"(?i)("(?:accountId|account_id|playerId|player_id|screenName|screen_name|displayName|display_name|nickname|userId|user_id|playerName|player_name|sessionId|session_id|matchId|match_id|transactionId|transaction_id)"\s*:\s*)(-?\d+)\b"#,
        )
        .expect("valid regex")
    });
    let kv_secret_dquoted = RE_KV_SECRET_DQUOTED.get_or_init(|| {
        Regex::new(
            r#"(?i)\b(access_token|accessToken|refresh_token|refreshToken|client_secret|clientSecret|password|private_key|privateKey|secret|otp|otp_code|otpCode|verification_code|verificationCode)\s*[=:]\s*"(?:[^"\\]|\\.)*""#,
        )
        .expect("valid regex")
    });
    let kv_secret_squoted = RE_KV_SECRET_SQUOTED.get_or_init(|| {
        Regex::new(
            r#"(?i)\b(access_token|accessToken|refresh_token|refreshToken|client_secret|clientSecret|password|private_key|privateKey|secret|otp|otp_code|otpCode|verification_code|verificationCode)\s*[=:]\s*'(?:[^'\\]|\\.)*'"#,
        )
        .expect("valid regex")
    });
    let kv_secret_key = RE_KV_SECRET_KEY.get_or_init(|| {
        Regex::new(
            r"(?i)\b(access_token|accessToken|refresh_token|refreshToken|client_secret|clientSecret|password|private_key|privateKey|secret|otp|otp_code|otpCode|verification_code|verificationCode)\s*[=:]\s*",
        )
        .expect("valid regex")
    });
    let kv_arena_dquoted = RE_KV_ARENA_DQUOTED.get_or_init(|| {
        Regex::new(
            r#"(?i)\b(accountId|account_id|playerId|player_id|screenName|screen_name|displayName|display_name|nickname|userId|user_id|playerName|player_name|sessionId|session_id|matchId|match_id|transactionId|transaction_id)\s*[=:]\s*"(?:[^"\\]|\\.)*""#,
        )
        .expect("valid regex")
    });
    let kv_arena_squoted = RE_KV_ARENA_SQUOTED.get_or_init(|| {
        Regex::new(
            r#"(?i)\b(accountId|account_id|playerId|player_id|screenName|screen_name|displayName|display_name|nickname|userId|user_id|playerName|player_name|sessionId|session_id|matchId|match_id|transactionId|transaction_id)\s*[=:]\s*'(?:[^'\\]|\\.)*'"#,
        )
        .expect("valid regex")
    });
    let kv_arena_key = RE_KV_ARENA_KEY.get_or_init(|| {
        Regex::new(
            r"(?i)\b(accountId|account_id|playerId|player_id|screenName|screen_name|displayName|display_name|nickname|userId|user_id|playerName|player_name|sessionId|session_id|matchId|match_id|transactionId|transaction_id)\s*[=:]\s*",
        )
        .expect("valid regex")
    });
    let bearer = RE_BEARER
        .get_or_init(|| Regex::new(r"(?i)(Bearer\s+)[A-Za-z0-9\-._~+/]+=*").expect("valid regex"));
    let header_secret = RE_HEADER_SECRET.get_or_init(|| {
        Regex::new(
            r"(?im)^((?:cookie|set-cookie|authorization|proxy-authorization|x-api-key)\s*:\s*).*$",
        )
        .expect("valid regex")
    });
    let basic_auth = RE_BASIC_AUTH
        .get_or_init(|| Regex::new(r"(?i)\b(Basic\s+)[A-Za-z0-9+/=]{8,}").expect("valid regex"));
    let pem = RE_PEM.get_or_init(|| {
        Regex::new(r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----")
            .expect("valid regex")
    });

    let s = pem.replace_all(input, "[REDACTED_PRIVATE_KEY]");
    let s = json_secret_str.replace_all(&s, "${1}[REDACTED]${3}");
    let s = json_secret_num.replace_all(&s, "${1}\"[REDACTED]\"");
    let s = json_arena_str.replace_all(&s, "${1}[REDACTED_PLAYER]${3}");
    let s = json_arena_num.replace_all(&s, "${1}\"[REDACTED_PLAYER]\"");
    let s = kv_secret_dquoted.replace_all(&s, "${1}=[REDACTED]");
    let s = kv_secret_squoted.replace_all(&s, "${1}=[REDACTED]");
    let s = kv_arena_dquoted.replace_all(&s, "${1}=[REDACTED_PLAYER]");
    let s = kv_arena_squoted.replace_all(&s, "${1}=[REDACTED_PLAYER]");
    let s = bearer.replace_all(&s, "${1}[REDACTED]");
    let s = basic_auth.replace_all(&s, "${1}[REDACTED]");
    let s = header_secret.replace_all(&s, "${1}[REDACTED]");
    let s = redact_unquoted_kv(&s, kv_secret_key, "[REDACTED]");
    redact_unquoted_kv(&s, kv_arena_key, "[REDACTED_PLAYER]")
}

fn redact_unquoted_kv(input: &str, key_re: &Regex, placeholder: &str) -> String {
    static RE_NEXT_KV_FIELD: OnceLock<Regex> = OnceLock::new();
    let next_kv_re = RE_NEXT_KV_FIELD.get_or_init(|| {
        Regex::new(r"^[A-Za-z_][A-Za-z0-9_.-]*\s*[=:]").expect("valid regex")
    });

    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;

    while let Some(caps) = key_re.captures(&input[cursor..]) {
        let full = caps.get(0).unwrap();
        let abs_start = cursor + full.start();
        let abs_val_start = cursor + full.end();
        let key_name = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let rest = &input[abs_val_start..];

        // Skip already-redacted placeholders produced by quoted/JSON passes.
        if rest.starts_with("[REDACTED") {
            out.push_str(&input[cursor..abs_val_start]);
            cursor = abs_val_start;
            continue;
        }

        // Consume multi-word unquoted value up to hard delimiters or next `field=`/`{...}`.
        let mut rel_end = rest.len();
        for (idx, ch) in rest.char_indices() {
            if matches!(ch, ',' | ';' | '}' | ']' | '\r' | '\n') {
                rel_end = idx;
                break;
            }
            if ch == ' ' || ch == '\t' {
                let after = rest[idx..].trim_start_matches([' ', '\t']);
                if after.is_empty()
                    || after.starts_with('{')
                    || after.starts_with("[REDACTED")
                    || next_kv_re.is_match(after)
                {
                    rel_end = idx;
                    break;
                }
            }
        }

        out.push_str(&input[cursor..abs_start]);
        out.push_str(key_name);
        out.push('=');
        out.push_str(placeholder);
        cursor = abs_val_start + rel_end;
    }

    out.push_str(&input[cursor..]);
    out
}
