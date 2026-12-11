//! MTGA `InternalEventName` classification.
//!
//! The engine never emits localized text: it returns a stable snake_case `key` plus the coarse
//! `category`, so the UI layer can render the label in the user's interface language without
//! baking Chinese/English strings into the Rust core.

use std::sync::OnceLock;

use regex::Regex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatCategory {
    Limited,
    Constructed,
    Brawl,
    Unknown,
}

impl FormatCategory {
    pub fn as_str(self) -> &'static str {
        match self {
            FormatCategory::Limited => "limited",
            FormatCategory::Constructed => "constructed",
            FormatCategory::Brawl => "brawl",
            FormatCategory::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatClassification {
    pub category: FormatCategory,
    pub key: &'static str,
}

/// Classifies any `InternalEventName` into `(category, i18n key)`.
pub fn classify_event_format(event_name: &str, has_commander: bool) -> FormatClassification {
    let low = event_name.trim().to_ascii_lowercase();

    if has_commander || low.contains("brawl") {
        let key = if low.contains("historic") || low.contains("friendly_brawl") {
            "brawl.historic"
        } else if low.contains("standard") {
            "brawl.standard"
        } else {
            "brawl.generic"
        };
        return FormatClassification {
            category: FormatCategory::Brawl,
            key,
        };
    }

    const LIMITED_RULES: [(&str, &str); 12] = [
        ("premierdraft", "limited.premier_draft"),
        ("quickdraft", "limited.quick_draft"),
        ("traddraft", "limited.traditional_draft"),
        ("picktwodraft", "limited.pick_two"),
        ("tradsealed", "limited.traditional_sealed"),
        ("arenadirect", "limited.arena_direct"),
        ("contenderdraft", "limited.contender_draft"),
        ("cubedraft", "limited.cube_draft"),
        ("cubesealed", "limited.cube_sealed"),
        ("sealed", "limited.sealed"),
        ("botdraft", "limited.bot_draft"),
        ("jumpin", "limited.jump_in"),
    ];
    for (needle, key) in LIMITED_RULES {
        if low.contains(needle) {
            return FormatClassification {
                category: FormatCategory::Limited,
                key,
            };
        }
    }

    const CONSTRUCTED_RULES: [(&str, &str); 15] = [
        ("timeless", "constructed.timeless"),
        ("explorer", "constructed.explorer"),
        ("pioneer", "constructed.pioneer"),
        ("historic", "constructed.historic"),
        ("alchemy", "constructed.alchemy"),
        ("aibot", "constructed.ai_bot"),
        ("spark", "constructed.ai_bot"),
        ("direct", "constructed.direct"),
        ("challenge", "constructed.direct"),
        ("midweek", "constructed.midweek"),
        ("mwm", "constructed.midweek"),
        ("traditional", "constructed.traditional_bo3"),
        ("trad_", "constructed.traditional_bo3"),
        ("_bo3", "constructed.traditional_bo3"),
        ("ladder", "constructed.ladder"),
    ];
    for (needle, key) in CONSTRUCTED_RULES {
        if low.contains(needle) {
            return FormatClassification {
                category: FormatCategory::Constructed,
                key,
            };
        }
    }
    if low.contains("ranked") {
        return FormatClassification {
            category: FormatCategory::Constructed,
            key: "constructed.ladder",
        };
    }
    if low.contains("play")
        || low.contains("standard")
        || low.contains("constructed")
        || low.contains("starter")
    {
        return FormatClassification {
            category: FormatCategory::Constructed,
            key: "constructed.play",
        };
    }

    FormatClassification {
        category: FormatCategory::Unknown,
        key: "unknown",
    }
}

/// Maps a runtime `format_key` to the frozen 4B Meta-data source key (ADR-004).
///
/// `constructed.ladder` / `constructed.play` / `constructed.traditional_bo3` are the
/// Arena Standard queues; Alchemy (to be retired), Standard Brawl (removed by the
/// 4B-1 final RFC), AI-bot matches and unknown formats deliberately return `None`
/// so no Meta prediction is shown for them.
pub fn meta_format_key(format_key: &str) -> Option<&'static str> {
    match format_key.trim() {
        "constructed.play" | "constructed.ladder" | "constructed.traditional_bo3" => {
            Some("standard")
        }
        "constructed.explorer" | "constructed.pioneer" => Some("pioneer"),
        "constructed.historic" => Some("historic"),
        "constructed.timeless" => Some("timeless"),
        "brawl.historic" => Some("historic_brawl"),
        _ => None,
    }
}

/// Extracts the set code from names such as `PremierDraft_ECL_20261129` or
/// `ArenaDirect_MKM_20260101`.
pub fn extract_set_code(event_name: &str) -> Option<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:(?:QuickDraft|PremierDraft|TradDraft|PickTwoDraft|BotDraft|CompDraft|ContenderDraft|Sealed|TradSealed|CubeDraft)_([A-Z0-9]{3,6})|ArenaDirect_([A-Z0-9]{3,6})_)",
        )
        .expect("set code regex must compile")
    });
    re.captures(event_name)
        .and_then(|caps| caps.get(1).or_else(|| caps.get(2)))
        .map(|m| m.as_str().to_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_limited_events() {
        for event in [
            "QuickDraft_ECL_20261129",
            "PremierDraft_KHM_20261201",
            "Sealed_TRK_20261128",
            "TradSealed_TRK_20261128",
        ] {
            let result = classify_event_format(event, false);
            assert_eq!(result.category, FormatCategory::Limited, "{event}");
        }
    }

    #[test]
    fn classifies_constructed_events() {
        for event in [
            "Ladder",
            "Traditional_Ladder",
            "Historic_Play",
            "Alchemy_Ladder",
            "Explorer_Play",
            "Timeless_Ladder",
            "DirectGame",
            "Midweek_Magic_2026",
            "AIBotMatch",
        ] {
            let result = classify_event_format(event, false);
            assert_eq!(result.category, FormatCategory::Constructed, "{event}");
        }
        assert_eq!(
            classify_event_format("AIBotMatch", false).key,
            "constructed.ai_bot"
        );
        assert_eq!(
            classify_event_format("Traditional_Ladder", false).key,
            "constructed.traditional_bo3"
        );
    }

    #[test]
    fn classifies_brawl_with_commander() {
        assert_eq!(
            classify_event_format("Historic_Brawl", true).category,
            FormatCategory::Brawl
        );
        assert_eq!(
            classify_event_format("Friendly_Brawl_Standard", true).key,
            "brawl.historic"
        );
    }

    #[test]
    fn meta_format_key_covers_the_4b_whitelist_only() {
        assert_eq!(meta_format_key("constructed.play"), Some("standard"));
        assert_eq!(meta_format_key("constructed.ladder"), Some("standard"));
        assert_eq!(meta_format_key("constructed.traditional_bo3"), Some("standard"));
        assert_eq!(meta_format_key("constructed.explorer"), Some("pioneer"));
        assert_eq!(meta_format_key("constructed.pioneer"), Some("pioneer"));
        assert_eq!(meta_format_key("constructed.historic"), Some("historic"));
        assert_eq!(meta_format_key("constructed.timeless"), Some("timeless"));
        assert_eq!(meta_format_key("brawl.historic"), Some("historic_brawl"));
        // 4B-1 final RFC removed Standard Brawl from the Meta whitelist.
        assert_eq!(meta_format_key("brawl.standard"), None);
        assert_eq!(meta_format_key("constructed.alchemy"), None);
        assert_eq!(meta_format_key("constructed.ai_bot"), None);
        assert_eq!(meta_format_key("brawl.generic"), None);
        assert_eq!(meta_format_key("limited.premier_draft"), None);
        assert_eq!(meta_format_key("unknown"), None);
    }

    #[test]
    fn extracts_set_codes() {
        assert_eq!(
            extract_set_code("PremierDraft_ECL_20261129").as_deref(),
            Some("ECL")
        );
        assert_eq!(
            extract_set_code("ArenaDirect_MKM_20260101").as_deref(),
            Some("MKM")
        );
        assert_eq!(extract_set_code("Ladder"), None);
    }
}
