//! Incremental tail of MTGA `Player.log` with restart/truncation detection.
//!
//! 连续性检测（Issue #41）：
//! - 维护「文件指纹」（长度 + 前 64 字节），覆盖变短 / 变长原地重写 / 同长度替换；
//! - `NotFound` 时置 `saw_missing`，文件再次出现时强制 reset + `restarted`；
//! - 单轮读取有上限（分块追读），避免长会话首轮把整个文件读入内存。

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Upper bound for a single log line. MTGA game-state lines are large, but an endless line
/// without a newline means the file is not a log we can reason about; drop it instead of
/// growing memory without bound.
pub const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;

/// 单次 `poll` 最多读取的字节数（剩余部分下次继续）。
pub const MAX_CHUNK_BYTES: usize = 1024 * 1024;

/// 文件头指纹长度（不足按实际长度比较）。
const FINGERPRINT_HEAD_BYTES: usize = 64;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PollBatch {
    /// Complete lines appended since the previous poll (line ending stripped).
    pub lines: Vec<String>,
    /// Set when the file was truncated/replaced (game restart) and the cursor was rewound.
    pub restarted: bool,
    /// Lines dropped because they exceeded `MAX_LINE_BYTES`.
    pub dropped_lines: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileFingerprint {
    len: u64,
    head: Vec<u8>,
}

/// Tracks a byte offset into `Player.log` and yields only newly appended complete lines.
pub struct PlayerLogWatcher {
    path: PathBuf,
    offset: u64,
    partial: Vec<u8>,
    discarding_oversized: bool,
    fingerprint: Option<FileFingerprint>,
    saw_missing: bool,
}

impl PlayerLogWatcher {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            offset: 0,
            partial: Vec::new(),
            discarding_oversized: false,
            fingerprint: None,
            saw_missing: false,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn offset(&self) -> u64 {
        self.offset
    }

    /// Rewinds the cursor and drops buffered bytes. Called on truncation and on session reset.
    pub fn reset(&mut self) {
        self.offset = 0;
        self.partial.clear();
        self.discarding_oversized = false;
        self.fingerprint = None;
        self.saw_missing = false;
    }

    /// Reads everything appended since the last poll.
    ///
    /// A missing file is not an error: the watcher yields nothing until MTGA creates the log,
    /// and the next appearance is treated as a restart (so callers reset their engine state).
    pub fn poll(&mut self) -> std::io::Result<PollBatch> {
        let mut batch = PollBatch::default();
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                self.saw_missing = true;
                return Ok(batch);
            }
            Err(err) => return Err(err),
        };

        let size = file.metadata()?.len();
        let head = read_head(&mut file, size)?;

        let replaced = self.detect_replacement(size, &head);
        self.saw_missing = false;
        if replaced {
            self.reset();
            batch.restarted = true;
        }
        self.fingerprint = Some(FileFingerprint {
            len: size,
            head: head.clone(),
        });

        if size <= self.offset {
            return Ok(batch);
        }

        // 分块读取：单轮最多 MAX_CHUNK_BYTES，剩余内容留给下一次 poll。
        let remaining = size - self.offset;
        let read_len = remaining.min(MAX_CHUNK_BYTES as u64);
        file.seek(SeekFrom::Start(self.offset))?;
        let mut appended = Vec::with_capacity(read_len as usize);
        file.take(read_len).read_to_end(&mut appended)?;
        self.offset += appended.len() as u64;

        let slice = if self.discarding_oversized {
            if let Some(newline_pos) = appended.iter().position(|&b| b == b'\n') {
                self.discarding_oversized = false;
                &appended[newline_pos + 1..]
            } else {
                return Ok(batch);
            }
        } else {
            &appended[..]
        };

        let mut combined = std::mem::take(&mut self.partial);
        combined.extend_from_slice(slice);

        let mut line_start = 0usize;
        for (index, &byte) in combined.iter().enumerate() {
            if byte != b'\n' {
                continue;
            }
            let mut line_end = index;
            if line_end > line_start && combined[line_end - 1] == b'\r' {
                line_end -= 1;
            }
            if let Some(line) = decode_line(&combined[line_start..line_end], &mut batch) {
                batch.lines.push(line);
            }
            line_start = index + 1;
        }

        let tail = &combined[line_start..];
        if tail.len() > MAX_LINE_BYTES {
            batch.dropped_lines += 1;
            self.partial.clear();
            self.discarding_oversized = true;
        } else {
            self.partial = tail.to_vec();
        }

        Ok(batch)
    }

    /// 长度变化之外，再用「头部指纹」识别原地重写/同长度替换。
    fn detect_replacement(&self, size: u64, head: &[u8]) -> bool {
        // 只有「曾经读到过文件、随后消失、再次出现」才视为删除重建；首次出现不算重启。
        if self.saw_missing && self.fingerprint.is_some() {
            return true;
        }
        let Some(prev) = &self.fingerprint else {
            return false;
        };
        if size < self.offset || size < prev.len {
            return true;
        }
        // 文件从 <64B 正常追加到更长时，旧头仍是新头的前缀，不能误报为替换。
        !head.starts_with(&prev.head)
    }
}

fn read_head(file: &mut File, size: u64) -> std::io::Result<Vec<u8>> {
    let len = size.min(FINGERPRINT_HEAD_BYTES as u64) as usize;
    if len == 0 {
        return Ok(Vec::new());
    }
    file.seek(SeekFrom::Start(0))?;
    let mut head = vec![0u8; len];
    file.read_exact(&mut head)?;
    Ok(head)
}

fn decode_line(raw: &[u8], batch: &mut PollBatch) -> Option<String> {
    if raw.is_empty() || raw.len() > MAX_LINE_BYTES {
        if raw.len() > MAX_LINE_BYTES {
            batch.dropped_lines += 1;
        }
        return None;
    }
    Some(String::from_utf8_lossy(raw).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, OpenOptions};
    use std::io::Write;

    fn temp_log(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("tmp")
            .join("watcher-tests");
        fs::create_dir_all(&dir).expect("create target/tmp/watcher-tests");
        let path = dir.join(format!("{name}-{}.log", std::process::id()));
        let _ = fs::remove_file(&path);
        path
    }

    fn write_lines(path: &Path, lines: &[u8]) {
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)
            .expect("open log");
        file.write_all(lines).expect("write log");
        file.flush().expect("flush log");
    }

    #[test]
    fn yields_only_appended_lines() {
        let path = temp_log("append");
        let mut watcher = PlayerLogWatcher::new(&path);
        let batch = watcher.poll().expect("missing file is ok");
        assert!(batch.lines.is_empty());
        assert!(!batch.restarted);

        write_lines(&path, b"first\nsecond\n");
        let batch = watcher.poll().expect("poll");
        assert_eq!(batch.lines, vec!["first", "second"]);
        assert!(!batch.restarted);

        let batch = watcher.poll().expect("idle poll");
        assert!(batch.lines.is_empty());
        assert!(!batch.restarted);
    }

    #[test]
    fn buffers_partial_line_until_newline() {
        let path = temp_log("partial");
        let mut watcher = PlayerLogWatcher::new(&path);
        write_lines(&path, b"partial-without-newline");
        let batch = watcher.poll().expect("poll");
        assert!(batch.lines.is_empty());

        let mut file = OpenOptions::new().append(true).open(&path).expect("append");
        file.write_all(b"-done\n").expect("write");
        file.flush().expect("flush");
        let batch = watcher.poll().expect("poll");
        assert!(!batch.restarted, "normal append must not be treated as restart");
        assert_eq!(batch.lines, vec!["partial-without-newline-done"]);
    }

    #[test]
    fn detects_truncation_and_replays_from_start() {
        let path = temp_log("truncate");
        let mut watcher = PlayerLogWatcher::new(&path);
        write_lines(&path, b"old-1\nold-2\n");
        let _ = watcher.poll().expect("initial poll");

        write_lines(&path, b"new\n");
        let batch = watcher.poll().expect("poll after truncate");
        assert!(batch.restarted);
        assert_eq!(batch.lines, vec!["new"]);
    }

    #[test]
    fn detects_in_place_rewrite_that_grows() {
        let path = temp_log("rewrite-grow");
        let mut watcher = PlayerLogWatcher::new(&path);
        write_lines(&path, b"old\n");
        let _ = watcher.poll().expect("initial poll");

        // 新文件比旧 offset 长，且头部内容不同：旧实现会 seek 到中段。
        write_lines(&path, b"new-start\nnew-body\nnew-tail\n");
        let batch = watcher.poll().expect("poll after rewrite");
        assert!(batch.restarted);
        assert_eq!(batch.lines, vec!["new-start", "new-body", "new-tail"]);
    }

    #[test]
    fn growth_across_fingerprint_boundary_is_not_a_restart() {
        let path = temp_log("grow-boundary");
        let mut watcher = PlayerLogWatcher::new(&path);
        write_lines(&path, b"short-head\n");
        let batch = watcher.poll().expect("first poll");
        assert!(!batch.restarted);
        assert_eq!(batch.lines, vec!["short-head"]);

        // 从 <64B 正常追加到 >64B：旧头是新头前缀，不得误报替换/重放。
        let mut file = OpenOptions::new().append(true).open(&path).expect("append");
        let mut appended = vec![b'x'; 100];
        appended.push(b'\n');
        file.write_all(&appended).expect("write");
        file.flush().expect("flush");

        let batch = watcher.poll().expect("second poll");
        assert!(!batch.restarted, "growth past 64B must not be a restart");
        assert_eq!(batch.lines, vec!["x".repeat(100)]);
    }

    #[test]
    fn detects_same_length_replacement() {
        let path = temp_log("same-length");
        let mut watcher = PlayerLogWatcher::new(&path);
        write_lines(&path, b"aaaa\n");
        let _ = watcher.poll().expect("initial poll");

        write_lines(&path, b"bbbb\n");
        let batch = watcher.poll().expect("poll after replacement");
        assert!(batch.restarted);
        assert_eq!(batch.lines, vec!["bbbb"]);
    }

    #[test]
    fn detects_delete_and_recreate() {
        let path = temp_log("delete-recreate");
        let mut watcher = PlayerLogWatcher::new(&path);
        write_lines(&path, b"before\n");
        let _ = watcher.poll().expect("initial poll");

        fs::remove_file(&path).expect("delete log");
        let batch = watcher.poll().expect("missing file is ok");
        assert!(batch.lines.is_empty());

        write_lines(&path, b"after\n");
        let batch = watcher.poll().expect("poll after recreate");
        assert!(batch.restarted);
        assert_eq!(batch.lines, vec!["after"]);
    }

    #[test]
    fn chunked_poll_eventually_reads_all_lines() {
        let path = temp_log("chunked");
        let mut watcher = PlayerLogWatcher::new(&path);
        let line = "x".repeat(1024);
        let mut content = String::new();
        for index in 0..(MAX_CHUNK_BYTES / 1024 + 16) {
            content.push_str(&format!("line-{index}-{line}\n"));
        }
        write_lines(&path, content.as_bytes());

        let mut seen = 0usize;
        loop {
            let batch = watcher.poll().expect("poll");
            seen += batch.lines.len();
            if watcher.offset() >= content.len() as u64 {
                break;
            }
        }
        assert_eq!(seen, MAX_CHUNK_BYTES / 1024 + 16);
    }

    #[test]
    fn reassembles_multibyte_utf8_across_polls() {
        let path = temp_log("utf8-split");
        let mut watcher = PlayerLogWatcher::new(&path);
        let text = "中文行尾\n".as_bytes();
        // Split in the middle of the last multi-byte character.
        let split = text.len() - 1;
        write_lines(&path, &text[..split]);
        let batch = watcher.poll().expect("first poll");
        assert!(batch.lines.is_empty());

        let mut file = OpenOptions::new().append(true).open(&path).expect("append");
        file.write_all(&text[split..]).expect("write");
        file.flush().expect("flush");
        let batch = watcher.poll().expect("second poll");
        assert!(!batch.restarted, "utf8 append must not be treated as restart");
        assert_eq!(batch.lines, vec!["中文行尾"]);
    }

    #[test]
    fn drops_oversized_line_including_subsequent_tail_chunk() {
        let path = temp_log("oversized-tail");
        let mut watcher = PlayerLogWatcher::new(&path);
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&path)
            .expect("open");
        let total = (MAX_LINE_BYTES + 8) as u64;
        file.write_all(&vec![b'a'; MAX_LINE_BYTES + 8])
            .expect("write oversized");
        file.flush().expect("flush");
        // 分块读取：需要多轮 poll 才能消费完整个超大行，最终在 partial 超过上限时丢弃。
        let mut polls = 0usize;
        let mut dropped = 0usize;
        while watcher.offset() < total {
            let batch = watcher.poll().expect("poll oversized chunk");
            dropped += batch.dropped_lines;
            polls += 1;
            assert!(polls < 64, "chunked poll did not converge");
        }
        assert!(dropped >= 1, "oversized line must be dropped");
        assert_eq!(watcher.offset(), total);

        let mut file = OpenOptions::new().append(true).open(&path).expect("append");
        file.write_all(b"\nnext-line\n").expect("append");
        file.flush().expect("flush");
        let batch = watcher.poll().expect("poll after oversized");
        assert_eq!(batch.lines, vec!["next-line"]);
    }
}
