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

use std::collections::HashMap;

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
    /// 重入已开始轮抓时从状态响应同步的非落库已抓牌池快照。
    ResumedPool {
        picked_pool: Vec<i64>,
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
    /// 玩家退出 Draft 场景（如切回 Home），收起实时选牌悬浮窗而不删库。
    SessionPaused,
    Completed {
        picked_pool: Vec<i64>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct KnownCourse {
    course_id: String,
    draft_type: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum PendingResponse {
    #[default]
    None,
    EventJoin,
    Courses,
    Status,
    Pick,
}

/// 跨多行配对的草稿日志解析器（标记行 → 下一行 JSON payload）。
#[derive(Debug, Default)]
pub struct DraftLineParser {
    pending: PendingResponse,
    known_courses: HashMap<String, KnownCourse>,
    active_session: bool,
}

impl DraftLineParser {
    pub fn new() -> Self {
        Self::default()
    }

    /// 日志被截断/替换（MTGA 重启）时清空半成品配对、课程缓存与活跃会话标记。
    pub fn reset(&mut self) {
        self.pending = PendingResponse::None;
        self.known_courses.clear();
        self.active_session = false;
    }

    /// 仅清空当前活跃会话标记，保留 `EventGetCoursesV2` 课程元数据以便后续重入恢复。
    pub fn clear_active_session(&mut self) {
        self.pending = PendingResponse::None;
        self.active_session = false;
    }

    /// 输入一行日志，返回完整草稿事件（单事件兼容接口）。
    pub fn feed_line(&mut self, raw: &str) -> Option<DraftLogEvent> {
        self.feed_line_events(raw).into_iter().last()
    }

    /// 输入一行日志，按因果顺序返回 0..N 个草稿事件（重入无 EventJoin 时先补发 SessionStart）。
    pub fn feed_line_events(&mut self, raw: &str) -> Vec<DraftLogEvent> {
        let line = raw.trim();
        if line.is_empty() {
            return Vec::new();
        }
        if line.starts_with('{') {
            let pending = std::mem::take(&mut self.pending);
            if matches!(pending, PendingResponse::None) {
                if self.active_session && line.contains("\"matchGameRoomStateChangedEvent\"") {
                    self.active_session = false;
                    return vec![DraftLogEvent::SessionPaused];
                }
                return Vec::new();
            }
            return self.parse_payload_events(pending, line);
        }
        // 非 JSON 行：丢弃未完成的配对，再识别新的标记行。
        self.pending = PendingResponse::None;
        if line.starts_with("<== EventJoin(") {
            self.pending = PendingResponse::EventJoin;
        } else if line.starts_with("<== EventGetCoursesV2(") {
            self.pending = PendingResponse::Courses;
        } else if line.starts_with("<== BotDraftDraftStatus(") {
            self.pending = PendingResponse::Status;
        } else if line.starts_with("<== BotDraftDraftPick(") {
            self.pending = PendingResponse::Pick;
        } else if let Some(request) = line
            .strip_prefix("[UnityCrossThreadLogger]==> BotDraftDraftPick ")
            .or_else(|| line.strip_prefix("==> BotDraftDraftPick "))
        {
            return parse_pick_request(request).into_iter().collect();
        } else if let Some(scene_raw) = line
            .strip_prefix("[UnityCrossThreadLogger]Client.SceneChange ")
            .or_else(|| line.strip_prefix("Client.SceneChange "))
        {
            if scene_exited_draft(scene_raw) && self.active_session {
                self.active_session = false;
                return vec![DraftLogEvent::SessionPaused];
            }
        } else if self.active_session && line.contains("\"matchGameRoomStateChangedEvent\"") {
            self.active_session = false;
            return vec![DraftLogEvent::SessionPaused];
        }
        Vec::new()
    }

    fn parse_payload_events(&mut self, pending: PendingResponse, line: &str) -> Vec<DraftLogEvent> {
        let Ok(outer) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        match pending {
            PendingResponse::EventJoin => {
                let Some(event) = parse_event_join(&outer) else {
                    return Vec::new();
                };
                if let DraftLogEvent::SessionStart {
                    draft_id,
                    event_name,
                    draft_type,
                    ..
                } = &event
                {
                    self.known_courses.insert(
                        event_name.clone(),
                        KnownCourse {
                            course_id: draft_id.clone(),
                            draft_type: draft_type.clone(),
                        },
                    );
                    self.active_session = true;
                }
                vec![event]
            }
            PendingResponse::Courses => {
                self.record_courses(&outer);
                Vec::new()
            }
            PendingResponse::Status | PendingResponse::Pick => {
                self.parse_status_or_pick_response(&outer)
            }
            PendingResponse::None => Vec::new(),
        }
    }

    fn record_courses(&mut self, outer: &Value) {
        let Some(courses) = outer.get("Courses").and_then(Value::as_array) else {
            return;
        };
        for course in courses {
            let course_id = course
                .get("CourseId")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default();
            let event_name = course
                .get("InternalEventName")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default();
            if course_id.is_empty() || event_name.is_empty() {
                continue;
            }
            let current_module = course
                .get("CurrentModule")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if !is_limited_draft_event(event_name, current_module) {
                continue;
            }
            self.known_courses.insert(
                event_name.to_string(),
                KnownCourse {
                    course_id: course_id.to_string(),
                    draft_type: draft_type_for(event_name, current_module).to_string(),
                },
            );
        }
    }

    fn parse_status_or_pick_response(&mut self, outer: &Value) -> Vec<DraftLogEvent> {
        let Some(payload) = outer.get("Payload") else {
            return Vec::new();
        };
        let inner: Value = match payload {
            Value::String(raw) => match serde_json::from_str(raw) {
                Ok(parsed) => parsed,
                Err(_) => return Vec::new(),
            },
            other => other.clone(),
        };
        if inner.get("Result").and_then(Value::as_str) != Some("Success") {
            return Vec::new();
        }
        let status = inner
            .get("DraftStatus")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let Some(pack_number) = inner.get("PackNumber").and_then(Value::as_u64) else {
            return Vec::new();
        };
        let Some(pick_number) = inner.get("PickNumber").and_then(Value::as_u64) else {
            return Vec::new();
        };
        let picked = parse_ids(inner.get("PickedCards"));
        if status == "Completed" {
            self.active_session = false;
            return vec![DraftLogEvent::Completed {
                picked_pool: picked,
            }];
        }
        if status != "PickNext" {
            return Vec::new();
        }
        let cards = parse_ids(inner.get("DraftPack"));
        // 空包防御：DraftPack 为空时不合成会话，也不激活空选牌面板。
        if cards.is_empty() {
            return Vec::new();
        }
        let mut events = Vec::new();
        if !self.active_session {
            let event_name = inner
                .get("EventName")
                .and_then(Value::as_str)
                .map(str::trim)
                .unwrap_or_default();
            if !event_name.is_empty() {
                let current_module = outer
                    .get("CurrentModule")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let known = self.known_courses.get(event_name);
                let draft_id = known
                    .map(|course| course.course_id.clone())
                    .unwrap_or_else(|| format!("resume:{event_name}"));
                let draft_type = known
                    .map(|course| course.draft_type.clone())
                    .unwrap_or_else(|| draft_type_for(event_name, current_module).to_string());
                let set_code = crate::engine::format::extract_set_code(event_name)
                    .unwrap_or_else(|| "UNKNOWN".to_string());
                events.push(DraftLogEvent::SessionStart {
                    draft_id,
                    event_name: event_name.to_string(),
                    set_code,
                    draft_type,
                });
                self.active_session = true;
                if !picked.is_empty() {
                    events.push(DraftLogEvent::ResumedPool {
                        picked_pool: picked,
                    });
                }
            }
        }
        events.push(DraftLogEvent::PackUpdate {
            pack_number: pack_number as u32,
            pick_number: pick_number as u32,
            cards,
        });
        events
    }
}

fn scene_exited_draft(scene_raw: &str) -> bool {
    let Ok(json) = serde_json::from_str::<Value>(scene_raw.trim()) else {
        return false;
    };
    let Some(to_scene) = json.get("toSceneName").and_then(Value::as_str).map(str::trim) else {
        return false;
    };
    !to_scene.is_empty() && to_scene != "Draft"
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
    if !is_limited_draft_event(&event_name, current_module) {
        return None;
    }
    Some(DraftLogEvent::SessionStart {
        draft_id,
        set_code: crate::engine::format::extract_set_code(&event_name)
            .unwrap_or_else(|| "UNKNOWN".to_string()),
        draft_type: draft_type_for(&event_name, current_module).to_string(),
        event_name,
    })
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

fn is_limited_draft_event(event_name: &str, current_module: &str) -> bool {
    let limited_name = [
        "QuickDraft",
        "PremierDraft",
        "TradDraft",
        "CompDraft",
        "CubeDraft",
        "Sealed",
        "TradSealed",
        "OmniscienceDraft",
        "TurboDraft",
        "PhantomDraft",
        "PickTwoDraft",
    ]
    .iter()
    .any(|prefix| event_name.starts_with(prefix));
    let limited_module = ["BotDraft", "HumanDraft", "Draft", "Sealed"]
        .iter()
        .any(|module| current_module.eq_ignore_ascii_case(module));
    limited_name || limited_module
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

    #[test]
    fn resumes_session_from_courses_and_status_and_handles_scene_pause_reentry() {
        let mut parser = DraftLineParser::new();
        // 1. EventGetCoursesV2 caches real CourseId without activating on Home screen.
        assert!(parser
            .feed_line_events("<== EventGetCoursesV2(00000000-0000-4000-8000-000000000010)")
            .is_empty());
        assert!(parser
            .feed_line_events(
                r#"{"Courses":[{"CourseId":"00000000-0000-4000-8000-000000000099","InternalEventName":"QuickDraft_TRK_20261208","CurrentModule":"BotDraft"}]}"#
            )
            .is_empty());
        // Entering Draft scene does not clear or emit prematurely.
        assert!(parser
            .feed_line_events(
                r#"[UnityCrossThreadLogger]Client.SceneChange {"fromSceneName":"EventLanding","toSceneName":"Draft","initiator":"System","context":"BotDraft"}"#
            )
            .is_empty());

        // 2. BotDraftDraftStatus without EventJoin synthesizes SessionStart + ResumedPool + PackUpdate.
        assert!(parser
            .feed_line_events("<== BotDraftDraftStatus(00000000-0000-4000-8000-000000000011)")
            .is_empty());
        let events = parser.feed_line_events(
            r#"{"CurrentModule":"BotDraft","Payload":"{\"Result\":\"Success\",\"EventName\":\"QuickDraft_TRK_20261208\",\"DraftStatus\":\"PickNext\",\"PackNumber\":1,\"PickNumber\":2,\"DraftPack\":[\"106688\",\"106613\"],\"PickedCards\":[\"106596\",\"106625\"]}"}"#,
        );
        assert_eq!(
            events,
            vec![
                DraftLogEvent::SessionStart {
                    draft_id: "00000000-0000-4000-8000-000000000099".to_string(),
                    event_name: "QuickDraft_TRK_20261208".to_string(),
                    set_code: "TRK".to_string(),
                    draft_type: "QuickDraft".to_string(),
                },
                DraftLogEvent::ResumedPool {
                    picked_pool: vec![106596, 106625],
                },
                DraftLogEvent::PackUpdate {
                    pack_number: 1,
                    pick_number: 2,
                    cards: vec![106688, 106613],
                },
            ]
        );

        // 3. Leaving Draft -> Home emits SessionPaused while retaining known_courses cache.
        assert_eq!(
            parser.feed_line_events(
                r#"[UnityCrossThreadLogger]Client.SceneChange {"fromSceneName":"Draft","toSceneName":"Home","initiator":"System","context":"Landing Page"}"#
            ),
            vec![DraftLogEvent::SessionPaused]
        );
        // Re-entering Draft again without EventJoin recovers with the cached CourseId.
        assert!(parser
            .feed_line_events("<== BotDraftDraftStatus(00000000-0000-4000-8000-000000000012)")
            .is_empty());
        let reentered = parser.feed_line_events(
            r#"{"CurrentModule":"BotDraft","Payload":"{\"Result\":\"Success\",\"EventName\":\"QuickDraft_TRK_20261208\",\"DraftStatus\":\"PickNext\",\"PackNumber\":1,\"PickNumber\":2,\"DraftPack\":[\"106688\",\"106613\"],\"PickedCards\":[]}"}"#,
        );
        assert_eq!(reentered.len(), 2);
        assert!(matches!(
            &reentered[0],
            DraftLogEvent::SessionStart { draft_id, .. } if draft_id == "00000000-0000-4000-8000-000000000099"
        ));
        assert!(matches!(&reentered[1], DraftLogEvent::PackUpdate { .. }));
    }

    #[test]
    fn ignores_empty_draft_pack_and_closes_on_match_start() {
        let mut parser = DraftLineParser::new();
        assert!(parser
            .feed_line_events("<== BotDraftDraftStatus(00000000-0000-4000-8000-000000000020)")
            .is_empty());
        assert!(parser
            .feed_line_events(
                r#"{"CurrentModule":"BotDraft","Payload":"{\"Result\":\"Success\",\"EventName\":\"QuickDraft_TRK_20261208\",\"DraftStatus\":\"PickNext\",\"PackNumber\":0,\"PickNumber\":0,\"DraftPack\":[],\"PickedCards\":[]}"}"#
            )
            .is_empty());

        // Start valid resumed session, then enter match room -> SessionPaused.
        assert!(parser
            .feed_line_events("<== BotDraftDraftStatus(00000000-0000-4000-8000-000000000021)")
            .is_empty());
        assert_eq!(
            parser
                .feed_line_events(
                    r#"{"CurrentModule":"BotDraft","Payload":"{\"Result\":\"Success\",\"EventName\":\"QuickDraft_TRK_20261208\",\"DraftStatus\":\"PickNext\",\"PackNumber\":0,\"PickNumber\":0,\"DraftPack\":[\"106688\"],\"PickedCards\":[]}"}"#
                )
                .len(),
            2
        );
        assert_eq!(
            parser.feed_line_events(
                r#"[UnityCrossThreadLogger]{"matchGameRoomStateChangedEvent":{"gameRoomInfo":{"stateType":"MatchGameRoomStateType_Playing"}}}"#
            ),
            vec![DraftLogEvent::SessionPaused]
        );
    }

    #[test]
    fn ignores_constructed_event_join_and_courses() {
        let mut parser = DraftLineParser::new();
        assert!(parser
            .feed_line_events("<== EventGetCoursesV2(00000000-0000-4000-8000-000000000030)")
            .is_empty());
        assert!(parser
            .feed_line_events(
                r#"{"Courses":[{"CourseId":"00000000-0000-4000-8000-000000000031","InternalEventName":"Timeless_Ladder","CurrentModule":"DeckSelect"}]}"#
            )
            .is_empty());
        assert!(parser
            .feed_line_events("<== EventJoin(00000000-0000-4000-8000-000000000032)")
            .is_empty());
        assert!(parser
            .feed_line_events(
                r#"{"Course":{"CourseId":"00000000-0000-4000-8000-000000000031","InternalEventName":"Timeless_Ladder","CurrentModule":"DeckSelect"}}"#
            )
            .is_empty());
        assert!(parser
            .feed_line_events("<== EventJoin(00000000-0000-4000-8000-000000000033)")
            .is_empty());
        assert!(parser
            .feed_line_events(
                r#"{"Course":{"CourseId":"00000000-0000-4000-8000-000000000034","InternalEventName":"Ladder","CurrentModule":"CreateMatch"}}"#
            )
            .is_empty());
    }
}
