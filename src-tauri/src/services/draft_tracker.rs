//! Phase 4A-4：把 `DraftLineParser` 的事件落到 SQLite（幂等）。
//!
//! 只处理 `BotDraft`（Quick Draft）真实样本已覆盖的路径；Premier Draft / Sealed 的
//! `Draft.Notify` / `EventPlayerDraftMakePick` 结构尚无真实样本，解析器遇到时按未知行
//! 忽略（后续抓到样本再按独立 Issue 扩展）。

use std::sync::Arc;

use tracing::debug;

use crate::db::{draft_repo, Database};
use crate::error::AppError;
use crate::log_parser::draft::{DraftLineParser, DraftLogEvent};

#[derive(Debug, Clone)]
struct CurrentDraft {
    draft_id: String,
    event_name: String,
    set_code: String,
    draft_type: String,
    persisted: bool,
}

#[derive(Debug, Clone)]
struct CurrentPack {
    pack_number: u32,
    pick_number: u32,
    cards: Vec<i64>,
}

pub struct DraftTracker {
    db: Arc<Database>,
    parser: DraftLineParser,
    current: Option<CurrentDraft>,
    current_pack: Option<CurrentPack>,
}

impl DraftTracker {
    pub fn new(db: Arc<Database>) -> Self {
        Self {
            db,
            parser: DraftLineParser::new(),
            current: None,
            current_pack: None,
        }
    }

    /// MTGA 重启 / 日志截断：清空半成品配对、课程缓存与当前草稿（已落库数据不回滚）。
    pub fn reset(&mut self) {
        self.parser.reset();
        self.current = None;
        self.current_pack = None;
    }

    /// 清空当前活跃草稿内存追踪，保留 `EventGetCoursesV2` 课程缓存。
    pub fn clear_active_session(&mut self) {
        self.parser.clear_active_session();
        self.current = None;
        self.current_pack = None;
    }

    /// 输入一行日志；返回最后一条解析事件（单事件测试兼容接口）。
    pub fn ingest_line(&mut self, line: &str, now: i64) -> Result<Option<DraftLogEvent>, AppError> {
        Ok(self.ingest_line_events(line, now)?.into_iter().last())
    }

    /// 输入一行日志；按因果顺序落库并返回所有草稿事件。
    pub fn ingest_line_events(
        &mut self,
        line: &str,
        now: i64,
    ) -> Result<Vec<DraftLogEvent>, AppError> {
        let events = self.parser.feed_line_events(line);
        for event in &events {
            self.apply(event, now, true)?;
        }
        Ok(events)
    }

    /// 启动历史追读阶段纯内存重建：绝不写 SQLite，保留 `persisted = false` 供后续 live 补落库。
    pub fn replay_line_in_memory(&mut self, line: &str) -> Vec<DraftLogEvent> {
        let events = self.parser.feed_line_events(line);
        for event in &events {
            let _ = self.apply(event, 0, false);
        }
        events
    }

    fn apply(&mut self, event: &DraftLogEvent, now: i64, persist: bool) -> Result<(), AppError> {
        match event {
            DraftLogEvent::SessionStart {
                draft_id,
                event_name,
                set_code,
                draft_type,
            } => {
                if persist {
                    draft_repo::upsert_session(
                        &self.db, draft_id, event_name, set_code, draft_type, now,
                    )?;
                }
                let same_draft = self
                    .current
                    .as_ref()
                    .is_some_and(|current| current.draft_id == *draft_id);
                if !same_draft {
                    self.current = Some(CurrentDraft {
                        draft_id: draft_id.clone(),
                        event_name: event_name.clone(),
                        set_code: set_code.clone(),
                        draft_type: draft_type.clone(),
                        persisted: persist,
                    });
                    self.current_pack = None;
                } else if persist {
                    if let Some(current) = self.current.as_mut() {
                        current.persisted = true;
                    }
                }
            }
            DraftLogEvent::ResumedPool { .. } => {}
            DraftLogEvent::PackUpdate {
                pack_number,
                pick_number,
                cards,
            } => {
                if self.current.is_some() {
                    self.current_pack = Some(CurrentPack {
                        pack_number: *pack_number,
                        pick_number: *pick_number,
                        cards: cards.clone(),
                    });
                }
            }
            DraftLogEvent::PickMade {
                pack_number,
                pick_number,
                picked,
            } => {
                if !persist {
                    return Ok(());
                }
                let Some(current) = self.current.as_mut() else {
                    debug!(
                        pack = pack_number,
                        pick = pick_number,
                        "draft pick without session start; skipped"
                    );
                    return Ok(());
                };
                if !current.persisted {
                    draft_repo::upsert_session(
                        &self.db,
                        &current.draft_id,
                        &current.event_name,
                        &current.set_code,
                        &current.draft_type,
                        now,
                    )?;
                    current.persisted = true;
                }
                let pack_cards_json = match self.current_pack.as_ref() {
                    Some(pack)
                        if pack.pack_number == *pack_number && pack.pick_number == *pick_number =>
                    {
                        serde_json::to_string(&pack.cards)
                            .map_err(|e| AppError::db(e.to_string()))?
                    }
                    _ => "[]".to_string(),
                };
                for picked_arena_id in picked {
                    draft_repo::insert_pick(
                        &self.db,
                        &current.draft_id,
                        *pack_number + 1,
                        *pick_number + 1,
                        &pack_cards_json,
                        *picked_arena_id,
                        now,
                    )?;
                }
            }
            DraftLogEvent::SessionPaused => {
                self.current = None;
                self.current_pack = None;
            }
            DraftLogEvent::Completed { picked_pool } => {
                if !persist {
                    self.current = None;
                    self.current_pack = None;
                    return Ok(());
                }
                let Some(current) = self.current.as_mut() else {
                    return Ok(());
                };
                if !current.persisted {
                    draft_repo::upsert_session(
                        &self.db,
                        &current.draft_id,
                        &current.event_name,
                        &current.set_code,
                        &current.draft_type,
                        now,
                    )?;
                }
                let json = serde_json::to_string(picked_pool)
                    .map_err(|e| AppError::db(e.to_string()))?;
                draft_repo::update_picked_pool(&self.db, &current.draft_id, &json)?;
                self.current = None;
                self.current_pack = None;
            }
        }
        Ok(())
    }
}
