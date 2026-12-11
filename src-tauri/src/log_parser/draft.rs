//! Phase 4A-4：Quick Draft / Sealed `Player.log` 事件解析（Issue #53 4A-4）。
//!
//! 只解析"外层标记行 + 下一行 JSON payload"的官方日志结构：
//! - `EventJoin` 响应 → `Course.CourseId` = draft_id、`InternalEventName` = 赛事名；
//! - `BotDraftDraftStatus` 响应 → 当前 pack/pick + 可选牌；
//! - `BotDraftDraftPick` 请求 → 本次选择（`PickInfo.CardIds`，0-based）；
//! - `BotDraftDraftPick` 响应 → 下一包（`PickNext`）或完成池（`Completed`）。
//!
//! 解析器严格无副作用、单行输入，方便用真实脱敏 fixture 回放；
//! 数据库写入在 `services/draft_tracker.rs`，解析与落库分离。

use serde_json::Value;

/// 解析出的草稿事件（同一 draft 内按行顺序产出）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DraftLogEvent {
    SessionStart {
        draft_id: String,
        event_name: String,
        set_code: String,
        draft_type: String,
    },
    PackUpdate {
        pack_number: u32,
        pick_number: u32,
        cards: Vec<i64>,
    },
    PickMade {
        pack_number: u32,
        pick_number: u32,
        picked: Vec<i64>,
    },
    Completed {
        picked_pool: Vec<i64>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PendingResponse {
    #[default]
    None,
    EventJoin,
    Status,
    Pick,
}

/// 跨多行配对的草稿日志解析器（标记行 → 下一行 JSON payload）。
#[derive(Debug, Default)]
pub struct DraftLineParser {
    pending: PendingResponse,
}

impl DraftLineParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// 日志被截断/替换（MTGA 重启）时清空半成品配对。
    pub fn reset(&mut self) {
        self.pending = PendingResponse::None;
    }

    /// 输入一行日志，返回完整草稿事件（一包一事件；无事件返回 None）。
    pub fn feed_line(&mut self, raw: &str) -> Option<DraftLogEvent> {
        let line = raw.trim();
        if line.is_empty() {
            return None;
        }
        if line.starts_with('{') {
            let pending = self.pending;
            self.pending = PendingResponse::None;
            return match pending {
                PendingResponse::None => None,
                _ => parse_payload(pending, line),
            };
        }
        // 非 JSON 行：丢弃未完成的配对，再识别新的标记行。
        self.pending = PendingResponse::None;
        if line.starts_with("<== EventJoin(") {
            self.pending = PendingResponse::EventJoin;
        } else if line.starts_with("<== BotDraftDraftStatus(") {
            self.pending = PendingResponse::Status;
        } else if line.starts_with("<== BotDraftDraftPick(") {
            self.pending = PendingResponse::Pick;
        } else if let Some(request) = line
            .strip_prefix("[UnityCrossThreadLogger]==> BotDraftDraftPick ")
            .or_else(|| line.strip_prefix("==> BotDraftDraftPick "))
        {
            return parse_pick_request(request);
        }
        None
    }
}

fn parse_payload(pending: PendingResponse, line: &str) -> Option<DraftLogEvent> {
    let outer: Value = serde_json::from_str(line).ok()?;
    match pending {
        PendingResponse::EventJoin => parse_event_join(&outer),
        PendingResponse::Status | PendingResponse::Pick => {
            let payload = outer.get("Payload")?;
            let inner: Value = match payload {
                Value::String(raw) => serde_json::from_str(raw).ok()?,
                other => other.clone(),
            };
            parse_draft_payload(&inner)
        }
        PendingResponse::None => None,
    }
}

fn parse_event_join(outer: &Value) -> Option<DraftLogEvent> {
    let course = outer.get("Course")?;
    let draft_id = course.get("CourseId")?.as_str()?.trim().to_string();
    let event_name = course.get("InternalEventName")?.as_str()?.trim().to_string();
    if draft_id.is_empty() || event_name.is_empty() {
        return None;
    }
    let current_module = course
        .get("CurrentModule")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some(DraftLogEvent::SessionStart {
        draft_id,
        set_code: crate::engine::format::extract_set_code(&event_name)
            .unwrap_or_else(|| "UNKNOWN".to_string()),
        draft_type: draft_type_for(&event_name, current_module).to_string(),
        event_name,
    })
}

fn parse_draft_payload(payload: &Value) -> Option<DraftLogEvent> {
    if payload.get("Result").and_then(Value::as_str) != Some("Success") {
        return None;
    }
    let status = payload
        .get("DraftStatus")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let pack_number = payload.get("PackNumber")?.as_u64()? as u32;
    let pick_number = payload.get("PickNumber")?.as_u64()? as u32;
    let picked = parse_ids(payload.get("PickedCards"));
    if status == "Completed" {
        return Some(DraftLogEvent::Completed {
            picked_pool: picked,
        });
    }
    if status == "PickNext" {
        return Some(DraftLogEvent::PackUpdate {
            pack_number,
            pick_number,
            cards: parse_ids(payload.get("DraftPack")),
        });
    }
    None
}

fn parse_pick_request(request: &str) -> Option<DraftLogEvent> {
    let outer: Value = serde_json::from_str(request).ok()?;
    let inner: Value = match outer.get("request")? {
        Value::String(raw) => serde_json::from_str(raw).ok()?,
        other => other.clone(),
    };
    let pick_info = inner.get("PickInfo")?;
    let pack_number = pick_info.get("PackNumber")?.as_u64()? as u32;
    let pick_number = pick_info.get("PickNumber")?.as_u64()? as u32;
    let picked = parse_ids(pick_info.get("CardIds"));
    if picked.is_empty() {
        return None;
    }
    Some(DraftLogEvent::PickMade {
        pack_number,
        pick_number,
        picked,
    })
}

fn parse_ids(value: Option<&Value>) -> Vec<i64> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| match item {
            Value::String(raw) => raw.trim().parse::<i64>().ok(),
            Value::Number(number) => number.as_i64(),
            _ => None,
        })
        .filter(|id| *id > 0)
        .collect()
}

fn draft_type_for(event_name: &str, current_module: &str) -> &'static str {
    if event_name.starts_with("QuickDraft") || current_module.eq_ignore_ascii_case("BotDraft") {
        "QuickDraft"
    } else if event_name.starts_with("PremierDraft") {
        "PremierDraft"
    } else if event_name.starts_with("TradSealed") || event_name.starts_with("Sealed") {
        "Sealed"
    } else {
        "Other"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event_join_lines() -> [&'static str; 2] {
        [
            "<== EventJoin(00000000-0000-4000-8000-000000000001)",
            r#"{"Course":{"CourseId":"00000000-0000-4000-8000-000000000002","InternalEventName":"QuickDraft_TRK_20261208","CurrentModule":"BotDraft"}}"#,
        ]
    }

    #[test]
    fn parses_event_join_response_after_marker() {
        let mut parser = DraftLineParser::new();
        let lines = event_join_lines();
        assert_eq!(parser.feed_line(lines[0]), None);
        let event = parser.feed_line(lines[1]).expect("session start");
        assert_eq!(
            event,
            DraftLogEvent::SessionStart {
                draft_id: "00000000-0000-4000-8000-000000000002".to_string(),
                event_name: "QuickDraft_TRK_20261208".to_string(),
                set_code: "TRK".to_string(),
                draft_type: "QuickDraft".to_string(),
            }
        );
    }

    #[test]
    fn parses_status_payload_and_pick_request() {
        let mut parser = DraftLineParser::new();
        assert_eq!(parser.feed_line("<== BotDraftDraftStatus(uuid)"), None);
        let payload = r#"{"CurrentModule":"BotDraft","Payload":"{\"Result\":\"Success\",\"EventName\":\"QuickDraft_TRK_20261208\",\"DraftStatus\":\"PickNext\",\"PackNumber\":0,\"PickNumber\":0,\"DraftPack\":[\"106688\",\"106613\"],\"PickedCards\":[]}"}"#;
        assert_eq!(
            parser.feed_line(payload),
            Some(DraftLogEvent::PackUpdate {
                pack_number: 0,
                pick_number: 0,
                cards: vec![106688, 106613],
            })
        );
        let request = r#"[UnityCrossThreadLogger]==> BotDraftDraftPick {"id":"uuid","request":"{\"EventName\":\"QuickDraft_TRK_20261208\",\"PickInfo\":{\"EventName\":\"QuickDraft_TRK_20261208\",\"CardIds\":[\"106613\"],\"PackNumber\":0,\"PickNumber\":0}}"}"#;
        assert_eq!(
            parser.feed_line(request),
            Some(DraftLogEvent::PickMade {
                pack_number: 0,
                pick_number: 0,
                picked: vec![106613],
            })
        );
    }

    #[test]
    fn parses_completed_pool_and_ignores_broken_pairs() {
        let mut parser = DraftLineParser::new();
        assert_eq!(parser.feed_line("<== BotDraftDraftPick(uuid)"), None);
        let done = r#"{"CurrentModule":"DeckSelect","Payload":"{\"Result\":\"Success\",\"DraftStatus\":\"Completed\",\"PackNumber\":2,\"PickNumber\":13,\"DraftPack\":[],\"PickedCards\":[\"1\",\"2\",\"3\"]}"}"#;
        assert_eq!(
            parser.feed_line(done),
            Some(DraftLogEvent::Completed {
                picked_pool: vec![1, 2, 3],
            })
        );
        // 标记行后跟普通日志 → 配对丢弃，不误报。
        assert_eq!(parser.feed_line("<== BotDraftDraftPick(uuid)"), None);
        assert_eq!(parser.feed_line("some unrelated log line"), None);
        assert_eq!(parser.feed_line(r#"{"foo":1}"#), None);
    }
}
