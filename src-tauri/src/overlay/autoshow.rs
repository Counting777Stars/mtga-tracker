//! Issue #65 PR-B：对局自动唤醒（autoShowOnMatch）的纯决策与单次标记。
//!
//! 决策与窗口/焦点实际副作用分离，便于单测；命令侧只在 `Show` 时调用
//! `show_and_align_overlay` 并记录 `last_autoshow_match_id`。

use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutoShowDecision {
    Skip,
    Show { clear_manual_hide: bool },
}

/// `already_shown_for_match` 由调用方用 `last_autoshow_match_id` 判断：
/// 本局自动唤醒成功后不再重复；用户本局手动隐藏也不会再次弹出。
pub fn decide_auto_show(
    enabled: bool,
    user_hidden: bool,
    edit_mode: bool,
    visible: bool,
    foreground: bool,
    already_shown_for_match: bool,
) -> AutoShowDecision {
    if !enabled || edit_mode || visible || !foreground || already_shown_for_match {
        return AutoShowDecision::Skip;
    }
    AutoShowDecision::Show {
        clear_manual_hide: user_hidden,
    }
}

fn last_autoshow_match_id() -> &'static Mutex<Option<String>> {
    static LAST: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(None))
}

pub fn was_autoshowed(match_id: &str) -> bool {
    last_autoshow_match_id()
        .lock()
        .map(|guard| guard.as_deref() == Some(match_id))
        .unwrap_or(false)
}

pub fn mark_autoshowed(match_id: &str) {
    if let Ok(mut guard) = last_autoshow_match_id().lock() {
        *guard = Some(match_id.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_once_when_hidden_and_foreground() {
        assert_eq!(
            decide_auto_show(true, true, false, false, true, false),
            AutoShowDecision::Show {
                clear_manual_hide: true
            }
        );
        assert_eq!(
            decide_auto_show(true, false, false, false, true, false),
            AutoShowDecision::Show {
                clear_manual_hide: false
            }
        );
    }

    #[test]
    fn skips_when_disabled_or_unsafe() {
        for decision in [
            decide_auto_show(false, false, false, false, true, false),
            decide_auto_show(true, false, true, false, true, false),
            decide_auto_show(true, false, false, true, true, false),
            decide_auto_show(true, false, false, false, false, false),
            decide_auto_show(true, false, false, false, true, true),
        ] {
            assert_eq!(decision, AutoShowDecision::Skip);
        }
    }

    #[test]
    fn autoshow_marker_tracks_only_the_current_match() {
        mark_autoshowed("match-a");
        assert!(was_autoshowed("match-a"));
        assert!(!was_autoshowed("match-b"));
        mark_autoshowed("match-b");
        assert!(was_autoshowed("match-b"));
        assert!(!was_autoshowed("match-a"));
    }
}
