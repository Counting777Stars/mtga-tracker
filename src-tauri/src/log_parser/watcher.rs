//! Incremental tail of MTGA `Player.log` with restart/truncation detection.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// Upper bound for a single log line. MTGA game-state lines are large, but an endless line
/// without a newline means the file is not a log we can reason about; drop it instead of
/// growing memory without bound.
pub const MAX_LINE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PollBatch {
    /// Complete lines appended since the previous poll (line ending stripped).
    pub lines: Vec<String>,
    /// Set when the file shrank (game restart) and the cursor was rewound to the beginning.
    pub restarted: bool,
    /// Lines dropped because they exceeded `MAX_LINE_BYTES`.
    pub dropped_lines: usize,
}

/// Tracks a byte offset into `Player.log` and yields only newly appended complete lines.
pub struct PlayerLogWatcher {
    path: PathBuf,
    offset: u64,
    partial: Vec<u8>,
    discarding_oversized: bool,
}

impl PlayerLogWatcher {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            offset: 0,
            partial: Vec::new(),
            discarding_oversized: false,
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
    }

    /// Reads everything appended since the last poll.
    ///
    /// A missing file is not an error: the watcher yields nothing until MTGA creates the log.
    pub fn poll(&mut self) -> std::io::Result<PollBatch> {
        let mut batch = PollBatch::default();
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(batch),
            Err(err) => return Err(err),
        };

        let size = file.metadata()?.len();
        if size < self.offset {
            // MTGA truncated the log after a client restart: re-read from byte 0.
            self.reset();
            batch.restarted = true;
        }
        if size == self.offset {
            return Ok(batch);
        }

        file.seek(SeekFrom::Start(self.offset))?;
        let mut appended = Vec::new();
        file.take(size - self.offset).read_to_end(&mut appended)?;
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
        let dir = std::env::temp_dir().join(format!(
            "mtga-watcher-{}-{}",
            std::process::id(),
            name
        ));
        let _ = fs::create_dir_all(&dir);
        dir.join("Player.log")
    }

    #[test]
    fn yields_only_appended_lines() {
        let path = temp_log("append");
        let _ = fs::remove_file(&path);
        let mut watcher = PlayerLogWatcher::new(&path);
        assert!(watcher.poll().unwrap().lines.is_empty());

        fs::write(&path, "first\nsecond\n").unwrap();
        let batch = watcher.poll().unwrap();
        assert_eq!(batch.lines, vec!["first".to_string(), "second".to_string()]);
        assert!(!batch.restarted);

        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(file, "third").unwrap();
        let batch = watcher.poll().unwrap();
        assert_eq!(batch.lines, vec!["third".to_string()]);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn buffers_partial_line_until_newline() {
        let path = temp_log("partial");
        let _ = fs::remove_file(&path);
        let mut watcher = PlayerLogWatcher::new(&path);
        fs::write(&path, "{\"a\":1}").unwrap();
        assert!(watcher.poll().unwrap().lines.is_empty());

        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(file, "").unwrap();
        let batch = watcher.poll().unwrap();
        assert_eq!(batch.lines, vec!["{\"a\":1}".to_string()]);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn detects_truncation_and_replays_from_start() {
        let path = temp_log("truncate");
        let _ = fs::remove_file(&path);
        let mut watcher = PlayerLogWatcher::new(&path);
        fs::write(&path, "aaaa\nbbbb\n").unwrap();
        assert_eq!(watcher.poll().unwrap().lines.len(), 2);

        fs::write(&path, "new\n").unwrap();
        let batch = watcher.poll().unwrap();
        assert!(batch.restarted);
        assert_eq!(batch.lines, vec!["new".to_string()]);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn drops_oversized_line_including_subsequent_tail_chunk() {
        let path = temp_log("oversized-tail");
        let _ = fs::remove_file(&path);
        let mut watcher = PlayerLogWatcher::new(&path);

        let chunk = "x".repeat(MAX_LINE_BYTES + 128);
        fs::write(&path, &chunk).unwrap();
        let batch1 = watcher.poll().unwrap();
        assert!(batch1.lines.is_empty());
        assert_eq!(batch1.dropped_lines, 1);

        // Appending the rest of the oversized line + a subsequent valid line must drop the remainder.
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(file, "tail_fragment_that_must_be_discarded").unwrap();
        writeln!(file, "valid_next_line").unwrap();

        let batch2 = watcher.poll().unwrap();
        assert_eq!(batch2.lines, vec!["valid_next_line".to_string()]);
        assert_eq!(batch2.dropped_lines, 0);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn reassembles_multibyte_utf8_across_polls() {
        let path = temp_log("utf8-split");
        let _ = fs::remove_file(&path);
        let mut watcher = PlayerLogWatcher::new(&path);

        let line = "小村之心布莉姬\n".as_bytes();
        // Split right inside the 3-byte UTF-8 sequence of '之'.
        fs::write(&path, &line[..7]).unwrap();
        assert!(watcher.poll().unwrap().lines.is_empty());

        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(&line[7..]).unwrap();
        let batch = watcher.poll().unwrap();
        assert_eq!(batch.lines, vec!["小村之心布莉姬".to_string()]);
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
