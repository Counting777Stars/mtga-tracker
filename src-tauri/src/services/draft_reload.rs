use super::*;
use crate::sync::ai_client::AiDraftScores;

pub(super) fn matches(state: &LiveDraftState, context: &DraftModelContext) -> bool {
    !state.completed
        && state.epoch == context.epoch
        && state.request_seq == context.request_seq
        && state.draft_id == context.draft_id
        && state.set_code == context.set_code
        && state.pack_number == context.pack_number
        && state.pick_number == context.pick_number
        && state.pack_ids == context.pack_grp_ids
        && context.request_seq >= state.applied_seq
}

pub(super) fn accept_model_frame(state: &mut LiveDraftState, context: &DraftModelContext) -> bool {
    if !matches(state, context) {
        return false;
    }
    state.applied_seq = context.request_seq;
    true
}

impl DraftLiveService {
    // Reserve a new sequence only after successful reload. Carry the old scores
    // through re-scoring so a failed or partial response cannot blank the UI.
    fn reserve_reload(&self, ctx: &mut DraftModelContext) -> Result<(), &'static str> {
        let mut guard = self.state.lock().map_err(|_| "failed")?;
        let state = guard.as_mut().filter(|s| matches(s, ctx)).ok_or("stale")?;
        state.request_seq = state.request_seq.checked_add(1).ok_or("failed")?;
        ctx.request_seq = state.request_seq;
        if let Some(old) = &mut state.model_scores {
            old.request_seq = ctx.request_seq;
        }
        Ok(())
    }

    fn has_current_ai_scores(&self, ctx: &DraftModelContext) -> bool {
        self.state
            .lock()
            .ok()
            .and_then(|guard| {
                guard.as_ref().filter(|s| matches(s, ctx)).map(|s| {
                    s.model_scores
                        .as_ref()
                        .is_some_and(|cached| cached.request_seq == s.request_seq)
                })
            })
            .unwrap_or(false)
    }

    fn publish_reload(
        &self,
        ctx: &DraftModelContext,
        expected_id: Option<&str>,
        result: AiDraftScores,
    ) -> Result<(), &'static str> {
        let mut guard = self.state.lock().map_err(|_| "failed")?;
        let state = guard.as_mut().filter(|s| matches(s, ctx)).ok_or("stale")?;
        let model_matches = match expected_id {
            Some(id) => result.model_id.as_deref() == Some(id),
            None => true,
        };
        let resolved_id = expected_id.or(result.model_id.as_deref());
        if !is_ai_draft_source(&result.engine)
            || !model_matches
            || !ctx.pack_grp_ids.iter().all(|gid| {
                result
                    .scores
                    .iter()
                    .any(|s| s.grp_id == *gid && s.score.is_finite())
            })
            || !cache_model_frame(state, ctx, &result.engine, resolved_id, &result.scores)
        {
            return Err("rescore");
        }
        if let Some(app) = &self.app {
            app.emit("overlay:draft_update", &self.build_snapshot(state))
                .map_err(|_| "failed")?;
        }
        Ok(())
    }

    pub async fn reload_current(&self) -> Result<(), &'static str> {
        if self.replaying_history.load(Ordering::Acquire) {
            return Err("stale");
        }
        let mut ctx = self.model_context().ok_or("stale")?;
        let config = load_ai_server_config(&self.db).map_err(|_| "offline")?;
        let client = client_from_config(&config)
            .map_err(|_| "offline")?
            .ok_or("offline")?;
        let reloaded_id = match client.reload(&ctx.set_code).await {
            Ok(id) => Some(id),
            Err("denied") if !self.has_current_ai_scores(&ctx) => None,
            Err(code) => return Err(code),
        };
        self.reserve_reload(&mut ctx)?;
        let scores = client
            .score_draft(
                &ctx.set_code,
                &ctx.pack_grp_ids,
                &ctx.picked_grp_ids,
                &ctx.history,
            )
            .await
            .map_err(|_| if reloaded_id.is_some() { "rescore" } else { "denied" })?;
        self.publish_reload(&ctx, reloaded_id.as_deref(), scores)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reload_rejects_old_frames_and_protects_previous_scores() {
        let service = DraftLiveService::new(Arc::new(Database::open_in_memory().unwrap()));
        service.observe_event(&DraftLogEvent::SessionStart {
            draft_id: "demo".into(),
            event_name: "draft".into(),
            set_code: "TRK".into(),
            draft_type: "QuickDraft".into(),
        });
        let pack = |n| DraftLogEvent::PackUpdate {
            pack_number: 0,
            pick_number: n,
            cards: vec![1, 2],
        };
        service.observe_event(&pack(0));
        let old = service.model_context().unwrap();
        let frame = |n| AiDraftScores {
            engine: "ai_draftbot".into(),
            model_id: Some("new".into()),
            scores: (1..=n)
                .map(|grp_id| AiDraftScore {
                    grp_id,
                    score: 1.,
                    synergy: 0.,
                })
                .collect(),
        };
        service
            .apply_model_scores(&old, "ai_draftbot", Some("old"), &frame(2).scores)
            .unwrap();
        let mut ctx = old.clone();
        ctx.pack_grp_ids.reverse();
        assert_eq!(service.reserve_reload(&mut ctx), Err("stale"));
        ctx = old.clone();
        service.reserve_reload(&mut ctx).unwrap();
        assert!(service
            .apply_model_scores(&old, "ai_draftbot", None, &frame(2).scores)
            .is_none());
        assert_eq!(
            service.publish_reload(&ctx, Some("new"), frame(1)),
            Err("rescore")
        );
        assert_eq!(service.snapshot().unwrap().model_id.as_deref(), Some("old"));
        service.publish_reload(&ctx, Some("new"), frame(2)).unwrap();
        assert_eq!(service.snapshot().unwrap().model_id.as_deref(), Some("new"));
        service.observe_event(&pack(1));
        assert_eq!(service.publish_reload(&ctx, Some("new"), frame(2)), Err("stale"));
        assert_eq!(service.reserve_reload(&mut ctx), Err("stale"));
    }

    #[test]
    fn reload_rejects_mismatched_model_id_and_keeps_existing_scores() {
        let service = DraftLiveService::new(Arc::new(Database::open_in_memory().unwrap()));
        service.observe_event(&DraftLogEvent::SessionStart {
            draft_id: "demo".into(),
            event_name: "draft".into(),
            set_code: "TRK".into(),
            draft_type: "QuickDraft".into(),
        });
        service.observe_event(&DraftLogEvent::PackUpdate {
            pack_number: 0,
            pick_number: 0,
            cards: vec![1, 2],
        });
        let ctx_initial = service.model_context().unwrap();
        assert!(!service.has_current_ai_scores(&ctx_initial));
        let initial_scores = vec![
            AiDraftScore {
                grp_id: 1,
                score: 50.0,
                synergy: 0.0,
            },
            AiDraftScore {
                grp_id: 2,
                score: 40.0,
                synergy: 0.0,
            },
        ];
        service
            .apply_model_scores(&ctx_initial, "ai_draftbot", Some("v1"), &initial_scores)
            .unwrap();
        assert!(service.has_current_ai_scores(&ctx_initial));
        let mut reload_ctx = service.model_context().unwrap();
        service.reserve_reload(&mut reload_ctx).unwrap();
        let mismatched = AiDraftScores {
            engine: "ai_draftbot".into(),
            model_id: Some("v1".into()),
            scores: initial_scores,
        };
        assert_eq!(
            service.publish_reload(&reload_ctx, Some("v2"), mismatched),
            Err("rescore")
        );
        assert_eq!(service.snapshot().unwrap().model_id.as_deref(), Some("v1"));
    }

    #[test]
    fn read_only_rescore_upgrades_offline_pack_without_reload_id() {
        let service = DraftLiveService::new(Arc::new(Database::open_in_memory().unwrap()));
        service.observe_event(&DraftLogEvent::SessionStart {
            draft_id: "demo".into(),
            event_name: "draft".into(),
            set_code: "TRK".into(),
            draft_type: "QuickDraft".into(),
        });
        service.observe_event(&DraftLogEvent::PackUpdate {
            pack_number: 0,
            pick_number: 0,
            cards: vec![1, 2],
        });
        let mut ctx = service.model_context().unwrap();
        assert!(!service.has_current_ai_scores(&ctx));
        service.reserve_reload(&mut ctx).unwrap();
        let fetched = AiDraftScores {
            engine: "ai_draftbot".into(),
            model_id: Some("TRK-draftbot-remote".into()),
            scores: vec![
                AiDraftScore {
                    grp_id: 1,
                    score: 88.0,
                    synergy: 0.0,
                },
                AiDraftScore {
                    grp_id: 2,
                    score: 12.0,
                    synergy: 0.0,
                },
            ],
        };
        service.publish_reload(&ctx, None, fetched).unwrap();
        let snap = service.snapshot().unwrap();
        assert_eq!(snap.ratings_source, "ai_draftbot");
        assert_eq!(snap.model_id.as_deref(), Some("TRK-draftbot-remote"));
    }
}
