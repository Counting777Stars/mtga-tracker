    use super::{
        checked_within_interval, failure_within_backoff, format_status, record_last_error,
        write_i64, write_string, MetaSnapshotService, SETTING_CHECKED_AT, SETTING_CUSTOM_URL,
        SETTING_MANIFEST_JSON,
    };
    use crate::db::{meta_repo, Database};
    use std::sync::atomic::Ordering;
    use std::sync::Arc;

    fn service_with_db() -> (Arc<Database>, MetaSnapshotService) {
        let db = Arc::new(Database::open_in_memory().expect("db"));
        let service = MetaSnapshotService::new(Arc::clone(&db)).expect("service");
        (db, service)
    }

    fn block_on<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime")
            .block_on(future)
    }

    fn payload(format: &str, generated_at: i64) -> String {
        format!(
            r#"{{"schemaVersion":1,"format":"{format}","generatedAt":{generated_at},"quality":"direct","sampleSize":12}}"#
        )
    }

    #[test]
    fn empty_cache_reports_all_frozen_formats_as_missing() {
        let (_db, service) = service_with_db();
        let status = service.status().expect("status");
        assert_eq!(status.ttl_seconds, super::META_TTL_SECONDS);
        assert_eq!(status.formats.len(), super::META_FORMATS.len());
        assert!(status.formats.iter().all(|entry| entry.generated_at.is_none()));
        assert!(status.formats.iter().all(|entry| entry.stale));
        assert!(status.formats.iter().all(|entry| entry.quality == "none"));
        assert!(!status.in_flight);
    }

    #[test]
    fn status_reads_cached_payload_metadata() {
        let (db, service) = service_with_db();
        let now = chrono::Utc::now().timestamp();
        meta_repo::upsert(
            &db,
            &meta_repo::MetaSnapshotRow {
                format_key: "standard".to_string(),
                schema_version: 1,
                generated_at: now - 60,
                fetched_at: now,
                source_url: "https://example.test/meta/standard.json".to_string(),
                payload_json: payload("standard", now - 60),
            },
        )
        .expect("insert");
        let status = service.status().expect("status");
        let standard = status
            .formats
            .iter()
            .find(|entry| entry.format == "standard")
            .expect("standard row");
        assert_eq!(standard.generated_at, Some(now - 60));
        assert_eq!(standard.fetched_at, Some(now));
        assert_eq!(standard.sample_size, 12);
        assert_eq!(standard.quality, "direct");
        assert!(!standard.stale);
        let timeless = status
            .formats
            .iter()
            .find(|entry| entry.format == "timeless")
            .expect("timeless row");
        assert!(timeless.generated_at.is_none());
    }

    #[test]
    fn cached_payload_with_quality_none_is_kept_visible() {
        let now = 1_700_000_000;
        let row = meta_repo::MetaSnapshotRow {
            format_key: "timeless".to_string(),
            schema_version: 1,
            generated_at: now,
            fetched_at: now,
            source_url: "https://example.test/meta/timeless.json".to_string(),
            payload_json: r#"{"schemaVersion":1,"format":"timeless","generatedAt":1700000000,"quality":"none","sampleSize":0}"#.to_string(),
        };
        let status = format_status("timeless", &[row], None, now);
        assert_eq!(status.quality, "none");
        assert_eq!(status.sample_size, 0);
        assert!(!status.stale);
    }

    #[test]
    fn custom_url_validation_rejects_non_http_schemes() {
        let (_db, service) = service_with_db();
        assert!(service
            .set_custom_url(Some("file:///tmp/manifest.json".to_string()))
            .is_err());
        assert!(service
            .set_custom_url(Some("https://example.test/meta/manifest.json".to_string()))
            .is_ok());
        let status = service.status().expect("status");
        assert_eq!(
            status.custom_url.as_deref(),
            Some("https://example.test/meta/manifest.json")
        );
        assert!(service.set_custom_url(None).is_ok());
        assert!(service.status().expect("status").custom_url.is_none());
    }

    #[test]
    fn startup_schedule_helpers_respect_intervals() {
        let now = 1_700_000_000;
        assert!(checked_within_interval(Some(now - 60), now));
        assert!(!checked_within_interval(Some(now - 86_401), now));
        assert!(!checked_within_interval(None, now));
        assert!(failure_within_backoff(now - 60, now));
        assert!(!failure_within_backoff(now - 86_401, now));
    }

    #[test]
    fn silent_check_skips_when_checked_recently() {
        let (db, service) = service_with_db();
        let now = chrono::Utc::now().timestamp();
        write_i64(&db, SETTING_CHECKED_AT, now - 60).expect("write checked_at");
        block_on(service.silent_check());
        let status = service.status().expect("status");
        assert_eq!(status.checked_at, Some(now - 60));
        assert!(!status.in_flight);
        assert!(status.last_error.is_none());
    }

    #[test]
    fn silent_check_participates_in_the_single_flight_lock() {
        let (_db, service) = service_with_db();
        service.in_flight.store(true, Ordering::Release);
        block_on(service.silent_check());
        // It must return immediately without clearing someone else's lock.
        assert!(service.in_flight.load(Ordering::Acquire));
        service.in_flight.store(false, Ordering::Release);
    }

    #[test]
    fn manual_sync_rejects_when_a_sync_is_already_in_flight() {
        let (_db, service) = service_with_db();
        service.in_flight.store(true, Ordering::Release);
        let error = block_on(service.sync_now(false)).expect_err("must reject");
        assert_eq!(error.code, "META_SYNC_IN_FLIGHT");
        service.in_flight.store(false, Ordering::Release);
    }

    #[test]
    fn manual_sync_is_not_blocked_by_recent_check_interval() {
        let (db, service) = service_with_db();
        let now = chrono::Utc::now().timestamp();
        // A non-http custom URL makes the request fail deterministically without
        // real network I/O; the important part is that it reaches the fetch path
        // instead of returning the 24h `skipped` result.
        write_string(&db, SETTING_CUSTOM_URL, "file:///tmp/manifest.json").expect("write url");
        write_i64(&db, SETTING_CHECKED_AT, now - 60).expect("write checked_at");
        let error = block_on(service.sync_now(false)).expect_err("must attempt fetch");
        assert_ne!(error.code, "META_SYNC_RETRY_LATER");
        assert_eq!(error.code, "NETWORK_ERROR");
    }

    #[test]
    fn ensure_format_rejects_unknown_formats_without_network() {
        let (_db, service) = service_with_db();
        let error = block_on(service.ensure_format("modern")).expect_err("must reject");
        assert_eq!(error.code, "INVALID_INPUT");
    }

    #[test]
    fn ensure_format_skips_network_when_the_cached_format_is_current() {
        let (db, service) = service_with_db();
        let now = chrono::Utc::now().timestamp();
        write_string(
            &db,
            SETTING_MANIFEST_JSON,
            r#"{"schemaVersion":1,"generatedAt":1700000000,"formats":{"standard":{"generatedAt":1700000000,"schemaVersion":1,"quality":"direct","sampleSize":64}}}"#,
        )
        .expect("write manifest");
        meta_repo::upsert(
            &db,
            &meta_repo::MetaSnapshotRow {
                format_key: "standard".to_string(),
                schema_version: 1,
                generated_at: 1_700_000_000,
                fetched_at: now,
                source_url: "https://example.test/meta/standard.json".to_string(),
                payload_json: "{}".to_string(),
            },
        )
        .expect("insert cache");
        let fetched = block_on(service.ensure_format("standard")).expect("ensure");
        assert!(!fetched);
    }

    #[test]
    fn ensure_format_defers_to_an_active_sync() {
        let (_db, service) = service_with_db();
        service.in_flight.store(true, Ordering::Release);
        let fetched = block_on(service.ensure_format("standard")).expect("ensure");
        assert!(!fetched);
        service.in_flight.store(false, Ordering::Release);
    }

    #[test]
    fn ensure_format_respects_the_failure_backoff_without_network() {
        let (db, service) = service_with_db();
        let now = chrono::Utc::now().timestamp();
        record_last_error(&db, now - 60, "previous failure").expect("write failure");
        let fetched = block_on(service.ensure_format("standard")).expect("ensure");
        assert!(!fetched);
    }

    #[test]
    fn manifest_only_status_can_describe_formats_before_payload_fetch() {
        let (db, service) = service_with_db();
        let now = chrono::Utc::now().timestamp();
        write_string(
            &db,
            SETTING_MANIFEST_JSON,
            r#"{"schemaVersion":1,"generatedAt":1700000000,"formats":{"standard":{"generatedAt":1700000000,"schemaVersion":1,"quality":"direct","sampleSize":99}}}"#,
        )
        .expect("write manifest");
        write_i64(&db, SETTING_CHECKED_AT, now).expect("write checked");
        let status = service.status().expect("status");
        let standard = status
            .formats
            .iter()
            .find(|entry| entry.format == "standard")
            .expect("standard");
        assert_eq!(standard.quality, "direct");
        assert_eq!(standard.generated_at, Some(1_700_000_000));
        assert!(standard.fetched_at.is_none());
        assert!(standard.stale);
        assert_eq!(standard.sample_size, 99);
        assert_eq!(status.checked_at, Some(now));
    }
