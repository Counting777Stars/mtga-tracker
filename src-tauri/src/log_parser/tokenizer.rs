//! Brace-balanced JSON payload extraction shared by every `Player.log` consumer.
//!
//! MTGA writes one JSON document per line, often prefixed by markers such as
//! `[UnityCrossThreadLogger]` and frequently tens of kilobytes long. Splitting on the first
//! `{` alone is not safe because payloads embed escaped braces inside strings (card text).
//! This tokenizer walks the buffer once, tracks string/escape state, and returns the exact
//! balanced slice.

/// Returns the first balanced JSON object embedded in `line`.
///
/// Returns `None` when the line has no opening brace or the object never closes (a partial
/// write that the watcher will finish on the next poll).
pub fn extract_json_payload(line: &str) -> Option<&str> {
    let start = line.find('{')?;
    let bytes = line.as_bytes();
    let mut depth: usize = 0;
    let mut in_string = false;
    let mut escaped = false;

    for (offset, &byte) in bytes[start..].iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }

        match byte {
            b'"' => in_string = true,
            b'{' => depth += 1,
            b'}' => {
                if depth == 0 {
                    // Unmatched closing brace before any object closes: malformed line.
                    return None;
                }
                depth -= 1;
                if depth == 0 {
                    let end = start + offset + 1;
                    return line.get(start..end);
                }
            }
            _ => {}
        }
    }

    None
}

#[cfg(test)]
fn has_unterminated_object(line: &str) -> bool {
    line.contains('{') && extract_json_payload(line).is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_prefixed_object() {
        let line = r#"[UnityCrossThreadLogger]{"a":1,"b":{"c":2}}"#;
        assert_eq!(extract_json_payload(line), Some(r#"{"a":1,"b":{"c":2}}"#));
    }

    #[test]
    fn ignores_braces_inside_strings() {
        let line = r#"prefix {"text":"destroy {target} creature \"now\"","n":1} suffix"#;
        assert_eq!(
            extract_json_payload(line),
            Some(r#"{"text":"destroy {target} creature \"now\"","n":1}"#)
        );
    }

    #[test]
    fn tolerates_unicode_payloads() {
        let line = r#"{"name":"小村之心布莉姬","ok":true}"#;
        assert_eq!(extract_json_payload(line), Some(line));
    }

    #[test]
    fn reports_unterminated_object() {
        let line = r#"{"a":{"b":1}"#;
        assert_eq!(extract_json_payload(line), None);
        assert!(has_unterminated_object(line));
        assert!(!has_unterminated_object("no json here"));
    }

    #[test]
    fn rejects_missing_brace() {
        assert_eq!(extract_json_payload("plain text"), None);
    }
}
