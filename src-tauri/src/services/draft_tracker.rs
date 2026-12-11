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

    /// MTGA 重启 / 日志截断：清空半成品配对与当前草稿（已落库数据不回滚）。
    pub fn reset(&mut self) {
        self.parser.reset();
        self.current = None;
        self.current_pack = None;
    }

    /// 输入一行日志；返回解析出的草稿事件（便于测试/诊断），并已完成落库。
    pub fn ingest_line(&mut self, line: &str, now: i64) -> Result<Option<DraftLogEvent>, AppError> {
        let Some(event) = self.parser.feed_line(line) else {
            return Ok(None);
        };
        self.apply(&event, now)?;
        Ok(Some(event))
    }

    fn apply(&mut self, event: &DraftLogEvent, now: i64) -> Result<(), AppError> {
        match event {
            DraftLogEvent::SessionStart {
                draft_id,
                event_name,
                set_code,
                draft_type,
            } => {
                draft_repo::upsert_session(
                    &self.db, draft_id, event_name, set_code, draft_type, now,
                )?;
                if self
                    .current
                    .as_ref()
                    .map_or(true, |current| current.draft_id != *draft_id)
                {
                    self.current = Some(CurrentDraft {
                        draft_id: draft_id.clone(),
                    });
                    self.current_pack = None;
                }
            }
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
                let Some(current) = self.current.as_ref() else {
                    debug!(
                        pack = pack_number,
                        pick = pick_number,
                        "draft pick without session start; skipped"
                    );
                    return Ok(());
                };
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
            DraftLogEvent::Completed { picked_pool } => {
                let Some(current) = self.current.as_ref() else {
                    return Ok(());
                };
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
