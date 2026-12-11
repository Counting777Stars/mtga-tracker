//! Phase 4B-1 Meta snapshot IPC/status types and schema constants.
//!
//! Pure serde types only: no network, no Tauri. The manifest / per-format payload
//! structs intentionally ignore unknown fields so a newer weekly snapshot can add
//! data without breaking older clients; only the fields this stage consumes are
//! declared here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Static snapshot schema version frozen by the 4B-1 RFC (`meta_schema_version = 1`).
pub const META_SCHEMA_VERSION: u32 = 1;
/// Cache is considered stale after seven days; stale data is still usable.
pub const META_TTL_SECONDS: i64 = 7 * 24 * 60 * 60;
/// startup silent check: look at the manifest at most once per day.
pub const META_CHECK_INTERVAL_SECONDS: i64 = 24 * 60 * 60;
/// After a failed attempt, do not retry automatically for one day.
pub const META_FAILURE_RETRY_SECONDS: i64 = 24 * 60 * 60;

/// Frozen 4B format whitelist in display order.
///
/// `standard_brawl` was removed by the 4B-1 final RFC; `timeless` is a
/// placeholder (`quality: "none"`) until a compliant data source exists.
pub const META_FORMATS: [&str; 5] = [
    "standard",
    "pioneer",
    "historic",
    "historic_brawl",
    "timeless",
];

pub const META_QUALITY_DIRECT: &str = "direct";
pub const META_QUALITY_PROXY: &str = "proxy";
pub const META_QUALITY_NONE: &str = "none";

/// Per-format cache status returned to the DevTools panel.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetaSnapshotFormatStatus {
    pub format: String,
    /// `direct` / `proxy` / `none`; empty when no cache exists yet.
    pub quality: String,
    pub generated_at: Option<i64>,
    pub fetched_at: Option<i64>,
    pub sample_size: i64,
    pub stale: bool,
    pub source_url: Option<String>,
    pub schema_version: Option<u32>,
}

/// Whole-cache status; intentionally network-free.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetaSnapshotStatus {
    pub ttl_seconds: i64,
    pub checked_at: Option<i64>,
    pub in_flight: bool,
    pub last_error: Option<String>,
    pub custom_url: Option<String>,
    pub formats: Vec<MetaSnapshotFormatStatus>,
}

/// Result of one explicit / startup sync attempt.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetaSnapshotSyncResult {
    pub synced: Vec<String>,
    pub skipped: bool,
    pub errors: Vec<String>,
    pub checked_at: Option<i64>,
}

/// `meta/manifest.json` projection (unknown fields ignored).
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetaManifest {
    pub schema_version: u32,
    pub generated_at: i64,
    pub formats: BTreeMap<String, MetaManifestFormat>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetaManifestFormat {
    pub generated_at: i64,
    #[serde(default)]
    pub size_bytes: Option<i64>,
    pub schema_version: u32,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub sample_size: i64,
}

/// Per-format snapshot envelope projection (archetypes/staples stay opaque here).
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetaSnapshotEnvelope {
    pub schema_version: u32,
    pub format: String,
    pub generated_at: i64,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub sample_size: i64,
}

/// Full per-format snapshot used by the 4B-2 archetype/threat engine.
///
/// `source/license/attribution` are kept for the UI attribution pass; the engine
/// only consumes the aggregate rates.
#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetaSnapshotFile {
    pub schema_version: u32,
    pub format: String,
    pub generated_at: i64,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub attribution: String,
    #[serde(default)]
    pub quality: String,
    #[serde(default)]
    pub sample_size: i64,
    #[serde(default)]
    pub archetypes: Vec<MetaArchetype>,
    #[serde(default)]
    pub staples: Vec<MetaStaple>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetaArchetype {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub meta_share: f64,
    #[serde(default)]
    pub signature_cards: Vec<MetaCardRate>,
    #[serde(default)]
    pub mainboard_cards: Vec<MetaCardRate>,
    #[serde(default)]
    pub sideboard_cards: Vec<MetaCardRate>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetaCardRate {
    pub name_en: String,
    #[serde(default)]
    pub inclusion_rate: f64,
    #[serde(default)]
    pub avg_copies: Option<f64>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MetaStaple {
    pub name_en: String,
    #[serde(default)]
    pub inclusion_rate: f64,
}

/// Parse a cached per-format payload and validate the aggregate schema.
pub fn parse_snapshot(payload_json: &str) -> Result<MetaSnapshotFile, String> {
    let snapshot: MetaSnapshotFile = serde_json::from_str(payload_json)
        .map_err(|err| format!("meta snapshot is not valid JSON: {err}"))?;
    if snapshot.schema_version != META_SCHEMA_VERSION {
        return Err(format!(
            "snapshot schemaVersion {} is not supported (expected {META_SCHEMA_VERSION})",
            snapshot.schema_version
        ));
    }
    if snapshot.format.trim().is_empty() {
        return Err("snapshot format must not be empty".to_string());
    }
    if snapshot.generated_at <= 0 {
        return Err("snapshot generatedAt must be positive".to_string());
    }
    if !snapshot.quality.is_empty() && !is_known_quality(&snapshot.quality) {
        return Err(format!("unknown snapshot quality {:?}", snapshot.quality));
    }
    if snapshot.sample_size < 0 {
        return Err("snapshot sampleSize must be non-negative".to_string());
    }
    for archetype in &snapshot.archetypes {
        if archetype.id.trim().is_empty() || archetype.name.trim().is_empty() {
            return Err("archetype id/name must not be empty".to_string());
        }
        if !valid_rate(archetype.meta_share) {
            return Err(format!("archetype {} metaShare is out of range", archetype.id));
        }
        for card in archetype
            .mainboard_cards
            .iter()
            .chain(archetype.sideboard_cards.iter())
            .chain(archetype.signature_cards.iter())
        {
            if card.name_en.trim().is_empty() {
                return Err(format!("archetype {} has an empty card name", archetype.id));
            }
            if !valid_rate(card.inclusion_rate) {
                return Err(format!(
                    "archetype {} card {} inclusionRate is out of range",
                    archetype.id, card.name_en
                ));
            }
        }
    }
    for staple in &snapshot.staples {
        if staple.name_en.trim().is_empty() || !valid_rate(staple.inclusion_rate) {
            return Err("historic_brawl staple name/inclusionRate is invalid".to_string());
        }
    }
    Ok(snapshot)
}

fn valid_rate(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

fn is_known_quality(value: &str) -> bool {
    matches!(
        value,
        META_QUALITY_DIRECT | META_QUALITY_PROXY | META_QUALITY_NONE
    )
}

/// Schema/version validation for the manifest. Returns a human-readable reason.
pub fn validate_manifest(manifest: &MetaManifest) -> Result<(), String> {
    if manifest.schema_version != META_SCHEMA_VERSION {
        return Err(format!(
            "manifest schemaVersion {} is not supported (expected {META_SCHEMA_VERSION})",
            manifest.schema_version
        ));
    }
    if manifest.generated_at <= 0 {
        return Err("manifest generatedAt must be positive".to_string());
    }
    if manifest.formats.is_empty() {
        return Err("manifest has no formats".to_string());
    }
    for (key, entry) in &manifest.formats {
        if entry.schema_version != META_SCHEMA_VERSION {
            return Err(format!(
                "format {key} schemaVersion {} is not supported",
                entry.schema_version
            ));
        }
        if entry.generated_at <= 0 {
            return Err(format!("format {key} generatedAt must be positive"));
        }
        if !entry.quality.is_empty() && !is_known_quality(&entry.quality) {
            return Err(format!("format {key} has unknown quality {:?}", entry.quality));
        }
        if entry.sample_size < 0 {
            return Err(format!("format {key} sampleSize must be non-negative"));
        }
    }
    Ok(())
}

/// Validate one per-format payload against the requested key.
pub fn validate_format(payload: &MetaSnapshotEnvelope, expected_format: &str) -> Result<(), String> {
    if payload.schema_version != META_SCHEMA_VERSION {
        return Err(format!(
            "format schemaVersion {} is not supported (expected {META_SCHEMA_VERSION})",
            payload.schema_version
        ));
    }
    if payload.format != expected_format {
        return Err(format!(
            "format mismatch: requested {expected_format}, payload says {}",
            payload.format
        ));
    }
    if payload.generated_at <= 0 {
        return Err("format generatedAt must be positive".to_string());
    }
    if !payload.quality.is_empty() && !is_known_quality(&payload.quality) {
        return Err(format!("unknown quality {:?}", payload.quality));
    }
    if payload.sample_size < 0 {
        return Err("sampleSize must be non-negative".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        parse_snapshot, validate_format, validate_manifest, MetaSnapshotEnvelope,
    };

    fn manifest_json() -> &'static str {
        r#"{
          "schemaVersion": 1,
          "generatedAt": 1700000000,
          "formats": {
            "standard": {"generatedAt": 1700000000, "sizeBytes": 1234, "schemaVersion": 1, "quality": "direct", "sampleSize": 120},
            "timeless": {"generatedAt": 1700000000, "sizeBytes": 40, "schemaVersion": 1, "quality": "none", "sampleSize": 0}
          }
        }"#
    }

    #[test]
    fn manifest_projection_accepts_the_frozen_schema() {
        let manifest: super::MetaManifest = serde_json::from_str(manifest_json()).expect("parse");
        validate_manifest(&manifest).expect("valid manifest");
        assert_eq!(manifest.formats.len(), 2);
        assert_eq!(manifest.formats["standard"].sample_size, 120);
    }

    #[test]
    fn manifest_validation_rejects_unknown_schema_and_quality() {
        let mut manifest: super::MetaManifest = serde_json::from_str(manifest_json()).expect("parse");
        manifest.schema_version = 2;
        assert!(validate_manifest(&manifest).is_err());

        let mut manifest: super::MetaManifest = serde_json::from_str(manifest_json()).expect("parse");
        manifest.formats.get_mut("standard").expect("entry").quality = "mystery".to_string();
        assert!(validate_manifest(&manifest).is_err());
    }

    #[test]
    fn format_validation_rejects_key_mismatch() {
        let payload = MetaSnapshotEnvelope {
            schema_version: 1,
            format: "standard".to_string(),
            generated_at: 1700000000,
            quality: "direct".to_string(),
            sample_size: 12,
        };
        validate_format(&payload, "standard").expect("valid");
        assert!(validate_format(&payload, "pioneer").is_err());
    }

    #[test]
    fn unknown_fields_are_ignored_for_forward_compatibility() {
        let payload: MetaSnapshotEnvelope = serde_json::from_str(
            r#"{"schemaVersion":1,"format":"historic","generatedAt":1700000000,"quality":"proxy","sampleSize":7,"futureField":true}"#,
        )
        .expect("parse");
        validate_format(&payload, "historic").expect("valid");
    }

    #[test]
    fn parse_snapshot_reads_archetypes_and_staples() {
        let snapshot = parse_snapshot(
            r#"{
              "schemaVersion": 1,
              "format": "standard",
              "generatedAt": 1700000000,
              "source": "MTGTop8",
              "license": "aggregate-only",
              "attribution": "https://mtgtop8.com/format?f=ST",
              "quality": "direct",
              "sampleSize": 64,
              "archetypes": [{
                "id": "a1", "name": "Azorius Aggro", "metaShare": 0.25,
                "signatureCards": [{"nameEn": "Elite Vanguard", "inclusionRate": 0.9, "avgCopies": 4.0}],
                "mainboardCards": [{"nameEn": "Elite Vanguard", "inclusionRate": 0.9}],
                "sideboardCards": [{"nameEn": "Spell Pierce", "inclusionRate": 0.4}]
              }],
              "staples": []
            }"#,
        )
        .expect("parse");
        assert_eq!(snapshot.format, "standard");
        assert_eq!(snapshot.archetypes.len(), 1);
        assert_eq!(snapshot.archetypes[0].mainboard_cards[0].name_en, "Elite Vanguard");
        assert_eq!(snapshot.archetypes[0].mainboard_cards[0].inclusion_rate, 0.9);
    }

    #[test]
    fn parse_snapshot_rejects_invalid_rates_and_empty_format() {
        assert!(parse_snapshot(
            r#"{"schemaVersion":1,"format":"standard","generatedAt":1700000000,"quality":"direct","sampleSize":1,"archetypes":[{"id":"a","name":"A","metaShare":1.5}]}"#
        )
        .is_err());
        assert!(parse_snapshot(
            r#"{"schemaVersion":1,"format":"","generatedAt":1700000000,"quality":"none","sampleSize":0}"#
        )
        .is_err());
    }
}
