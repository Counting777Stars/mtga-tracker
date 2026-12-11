    use super::{
        evaluate_constructed, ConstructedInput, ResolvedMetaCard,
    };
    use crate::engine::match_state::{MatchState, OpponentCard, OpponentPlayed};
    use crate::engine::meta_types::{MetaArchetype, MetaCardRate};
    use crate::engine::threat_eval::{CardProfile, OpenMana};
    use std::collections::HashMap;

    fn card_profile(arena_id: i64, name: &str, types: &[&str], cost: &str) -> CardProfile {
        CardProfile {
            arena_id,
            name_en: name.to_string(),
            mana_cost: cost.to_string(),
            cmc: 2.0,
            types: types.iter().map(|value| value.to_string()).collect(),
            rarity: "rare".to_string(),
            power: None,
            toughness: None,
            en_text: String::new(),
        }
    }

    fn resolved(arena_id: i64, name: &str, types: &[&str], cost: &str) -> ResolvedMetaCard {
        ResolvedMetaCard {
            arena_id,
            profile: card_profile(arena_id, name, types, cost),
            colors: vec!["U".to_string()],
        }
    }

    fn rate(name: &str, inclusion: f64) -> MetaCardRate {
        MetaCardRate {
            name_en: name.to_string(),
            inclusion_rate: inclusion,
            avg_copies: None,
        }
    }

    fn archetype() -> MetaArchetype {
        MetaArchetype {
            id: "a1".to_string(),
            name: "Azorius Aggro".to_string(),
            meta_share: 0.5,
            signature_cards: vec![rate("Elite Vanguard", 0.9)],
            mainboard_cards: vec![
                rate("Elite Vanguard", 0.9),
                rate("Counterspell", 0.6),
                rate("Doom Blade", 0.5),
            ],
            sideboard_cards: vec![rate("Spell Pierce", 0.3)],
        }
    }

    fn input<'a>(
        resolved_cards: &'a HashMap<String, ResolvedMetaCard>,
        observed: &'a HashMap<i64, CardProfile>,
        open_mana: &'a OpenMana,
        game_number: i32,
    ) -> ConstructedInput<'a> {
        ConstructedInput {
            format_key: "standard",
            quality: "direct",
            game_number,
            archetypes: &[],
            staples: &[],
            resolved_cards,
            observed_cards: observed,
            commander_colors: None,
            selected_archetype_id: None,
            open_mana,
            now_ms: 0,
        }
    }

    #[test]
    fn unseen_threats_respect_inclusion_and_sideboard_rules() {
        let mut resolved_cards = HashMap::new();
        resolved_cards.insert(
            "elite vanguard".to_string(),
            resolved(1, "Elite Vanguard", &["creature"], "{1}{W}"),
        );
        resolved_cards.insert(
            "counterspell".to_string(),
            resolved(2, "Counterspell", &["instant"], "{1}{U}"),
        );
        resolved_cards.insert(
            "doom blade".to_string(),
            resolved(3, "Doom Blade", &["instant"], "{1}{B}"),
        );
        resolved_cards.insert(
            "spell pierce".to_string(),
            resolved(4, "Spell Pierce", &["instant"], "{U}"),
        );
        let mut observed = HashMap::new();
        observed.insert(1, card_profile(1, "Elite Vanguard", &["creature"], "{1}{W}"));
        let state = MatchState {
            active: true,
            opponent_cards: vec![OpponentCard {
                instance_id: 11,
                grp_id: 1,
                zone: "battlefield".to_string(),
                power: Some(2),
                toughness: Some(1),
                is_tapped: false,
                card_types: vec!["creature".to_string()],
                is_token: false,
            }],
            opponent_played_cards: vec![OpponentPlayed {
                grp_id: 1,
                count: 1,
                zone: "battlefield".to_string(),
            }],
            ..MatchState::default()
        };
        let mana = OpenMana {
            total: 2,
            colors: [("U".to_string(), 2)].into_iter().collect(),
            manual: false,
        };
        let archetypes = vec![archetype()];
        let mut ctx = input(&resolved_cards, &observed, &mana, 1);
        ctx.archetypes = &archetypes;
        let result = evaluate_constructed(&state, &ctx);
        assert!(result
            .items
            .iter()
            .any(|item| item.timing == "now" && item.arena_id == 1));
        assert!(result
            .items
            .iter()
            .any(|item| item.timing == "next_turn" && item.arena_id == 3));
        assert!(result
            .items
            .iter()
            .any(|item| item.timing == "open_mana" && item.arena_id == 2));
        assert!(!result
            .items
            .iter()
            .any(|item| item.timing == "open_mana" && item.arena_id == 4));
        assert!(result.items.len() <= super::MAX_ITEMS);
    }

    #[test]
    fn bo3_sideboard_cards_are_marked_only_from_game_two() {
        let mut resolved_cards = HashMap::new();
        resolved_cards.insert(
            "elite vanguard".to_string(),
            resolved(1, "Elite Vanguard", &["creature"], "{1}{W}"),
        );
        resolved_cards.insert(
            "spell pierce".to_string(),
            resolved(4, "Spell Pierce", &["instant"], "{U}"),
        );
        let observed = HashMap::new();
        let mana = OpenMana {
            total: 1,
            colors: [("U".to_string(), 1)].into_iter().collect(),
            manual: false,
        };
        let archetypes = vec![archetype()];
        let mut ctx = input(&resolved_cards, &observed, &mana, 2);
        ctx.archetypes = &archetypes;
        ctx.selected_archetype_id = Some("a1");
        let mut state = MatchState::default();
        state.active = true;
        let result = evaluate_constructed(&state, &ctx);
        assert!(result.items.iter().any(|item| item.arena_id == 4
            && item.is_sideboard == Some(true)
            && item.timing == "open_mana"));
    }

    #[test]
    fn constructed_seen_threshold_keeps_cards_until_four_copies() {
        let mut resolved_cards = HashMap::new();
        resolved_cards.insert(
            "counterspell".to_string(),
            resolved(2, "Counterspell", &["instant"], "{1}{U}"),
        );
        let mut observed = HashMap::new();
        observed.insert(2, card_profile(2, "Counterspell", &["instant"], "{1}{U}"));
        let mana = OpenMana {
            total: 2,
            colors: [("U".to_string(), 2)].into_iter().collect(),
            manual: false,
        };
        let archetypes = vec![archetype()];
        let mut ctx = input(&resolved_cards, &observed, &mana, 1);
        ctx.archetypes = &archetypes;
        ctx.selected_archetype_id = Some("a1");

        let mut seen_once = MatchState::default();
        seen_once.active = true;
        seen_once.opponent_played_cards = vec![OpponentPlayed {
            grp_id: 2,
            count: 1,
            zone: "graveyard".to_string(),
        }];
        let first = evaluate_constructed(&seen_once, &ctx);
        assert!(first
            .items
            .iter()
            .any(|item| item.arena_id == 2 && item.timing == "open_mana"));

        seen_once.opponent_played_cards[0].count = 4;
        let exhausted = evaluate_constructed(&seen_once, &ctx);
        assert!(!exhausted.items.iter().any(|item| item.arena_id == 2));
    }

    #[test]
    fn observed_battlefield_cards_are_emitted_as_now_threats() {
        let mut resolved_cards = HashMap::new();
        resolved_cards.insert(
            "elite vanguard".to_string(),
            resolved(1, "Elite Vanguard", &["creature"], "{1}{W}"),
        );
        let mut observed = HashMap::new();
        observed.insert(1, card_profile(1, "Elite Vanguard", &["creature"], "{1}{W}"));
        let state = MatchState {
            active: true,
            opponent_cards: vec![OpponentCard {
                instance_id: 11,
                grp_id: 1,
                zone: "battlefield".to_string(),
                power: Some(2),
                toughness: Some(1),
                is_tapped: false,
                card_types: vec!["creature".to_string()],
                is_token: false,
            }],
            opponent_played_cards: vec![OpponentPlayed {
                grp_id: 1,
                count: 1,
                zone: "battlefield".to_string(),
            }],
            ..MatchState::default()
        };
        let mana = OpenMana::default();
        let archetypes = vec![archetype()];
        let mut ctx = input(&resolved_cards, &observed, &mana, 1);
        ctx.archetypes = &archetypes;
        let result = evaluate_constructed(&state, &ctx);
        let item = result
            .items
            .iter()
            .find(|item| item.arena_id == 1)
            .expect("battlefield threat");
        assert_eq!(item.timing, "now");
        assert_eq!(item.zone.as_deref(), Some("battlefield"));
        assert_eq!(item.inclusion_rate, Some(0.9));
    }

    #[test]
    fn brawl_staples_respect_commander_colors() {
        let mut resolved_cards = HashMap::new();
        resolved_cards.insert(
            "counterspell".to_string(),
            resolved(2, "Counterspell", &["instant"], "{1}{U}"),
        );
        resolved_cards.insert(
            "doom blade".to_string(),
            resolved(3, "Doom Blade", &["instant"], "{1}{B}"),
        );
        let mut resolved_card = resolved(2, "Counterspell", &["instant"], "{1}{U}");
        resolved_card.colors = vec!["U".to_string()];
        resolved_cards.insert("counterspell".to_string(), resolved_card);
        let mut resolved_card = resolved(3, "Doom Blade", &["instant"], "{1}{B}");
        resolved_card.colors = vec!["B".to_string()];
        resolved_cards.insert("doom blade".to_string(), resolved_card);
        let staples = vec![
            crate::engine::meta_types::MetaStaple {
                name_en: "Counterspell".to_string(),
                inclusion_rate: 0.8,
            },
            crate::engine::meta_types::MetaStaple {
                name_en: "Doom Blade".to_string(),
                inclusion_rate: 0.8,
            },
        ];
        let observed = HashMap::new();
        let mana = OpenMana {
            total: 2,
            colors: [("U".to_string(), 2)].into_iter().collect(),
            manual: false,
        };
        let commander_colors = vec!["U".to_string()];
        let mut state = MatchState::default();
        state.active = true;
        state.opponent_commander_grp_id = Some(99);
        let ctx = ConstructedInput {
            format_key: "historic_brawl",
            quality: "proxy",
            game_number: 1,
            archetypes: &[],
            staples: &staples,
            resolved_cards: &resolved_cards,
            observed_cards: &observed,
            commander_colors: Some(&commander_colors),
            selected_archetype_id: None,
            open_mana: &mana,
            now_ms: 0,
        };
        let result = evaluate_constructed(&state, &ctx);
        assert_eq!(result.ratings_source, "meta_snapshot_proxy");
        assert!(result
            .items
            .iter()
            .any(|item| item.arena_id == 2 && item.source_kind == "brawl_staples"));
        assert!(!result.items.iter().any(|item| item.arena_id == 3));
    }
