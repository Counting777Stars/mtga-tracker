use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::{
    load_ai_server_config, normalize_deck_engine, normalize_server_url, parse_deck_response,
    save_ai_server_config, url_host_is_loopback, AiClient, AiDeckResponse, Timeouts,
};
use crate::db::Database;

async fn read_request(socket: &mut tokio::net::TcpStream) -> String {
    let mut buffer = [0u8; 4096];
    let read = socket.read(&mut buffer).await.unwrap_or(0);
    String::from_utf8_lossy(&buffer[..read]).to_string()
}

async fn respond(socket: &mut tokio::net::TcpStream, status: u16, body: &str) {
    let reason = if status == 200 { "OK" } else { "MOCK" };
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = socket.write_all(response.as_bytes()).await;
    let _ = socket.flush().await;
}

async fn spawn_manifest_server(health_status: u16, delay: Option<Duration>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        for _ in 0..2 {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let request = read_request(&mut socket).await;
            if let Some(delay) = delay {
                tokio::time::sleep(delay).await;
            }
            if request.starts_with("GET /health") {
                respond(&mut socket, health_status, "{}").await;
            } else {
                respond(
                    &mut socket,
                    200,
                    r#"{"sets":[{"setCode":"TRK","hasDraftBot":true,"hasDeckBuilder":false,"hasSynergyMatrix":true},{"expansion":"ECL","has_draft_bot":true,"has_deck_builder":true,"has_synergy_matrix":true}]}"#,
                )
                .await;
            }
        }
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn health_and_manifest_success_are_mapped() {
    let url = spawn_manifest_server(200, None).await;
    let client = AiClient::new(&url, None).expect("client");
    let status = client.check_status().await;
    assert!(status.configured);
    assert!(status.reachable);
    assert!(status.error.is_none());
    assert_eq!(status.sets.len(), 2);
    assert_eq!(status.sets[0].set_code, "TRK");
    assert!(status.sets[0].has_draft_bot);
    assert!(status.sets[0].has_synergy_matrix);
    assert!(!status.sets[0].has_deck_builder);
    assert_eq!(status.sets[1].set_code, "ECL");
    assert!(status.sets[1].has_deck_builder);
}

#[tokio::test]
async fn http_500_and_404_are_unreachable() {
    for status_code in [500u16, 404] {
        let url = spawn_manifest_server(status_code, None).await;
        let client = AiClient::new(&url, None).expect("client");
        let status = client.check_status().await;
        assert!(!status.reachable);
        assert!(status.error.is_some());
    }
}

#[tokio::test]
async fn slow_response_times_out() {
    let url = spawn_manifest_server(200, Some(Duration::from_millis(250))).await;
    let client = AiClient::with_timeouts(
        &url,
        None,
        Timeouts {
            health: Duration::from_millis(40),
            manifest: Duration::from_millis(40),
            score: Duration::from_millis(40),
            build: Duration::from_millis(40),
        },
    )
    .expect("client");
    let status = client.check_status().await;
    assert!(!status.reachable);
    assert!(status.error.is_some());
}

#[test]
fn invalid_urls_are_rejected_without_network() {
    assert!(normalize_server_url("").is_err());
    assert!(normalize_server_url("ftp://127.0.0.1:8080").is_err());
    assert!(normalize_server_url("not a url").is_err());
    assert!(normalize_server_url("http://user:pass@127.0.0.1").is_err());
    assert_eq!(
        normalize_server_url("http://127.0.0.1:8088/").expect("valid"),
        "http://127.0.0.1:8088"
    );
    assert!(url_host_is_loopback("http://127.0.0.1:8088"));
    assert!(url_host_is_loopback("http://localhost:8088"));
    assert!(url_host_is_loopback("http://[::1]:8088"));
    assert!(!url_host_is_loopback("https://api.example.com"));
}

#[test]
fn deck_response_accepts_real_engine_shape() {
    let value = serde_json::json!({
        "main": [{"grp_id": 98488, "count": 39}],
        "sideboard": [],
        "basics": [{"color": "U", "nameEn": "Island", "count": 1}],
        "colors": ["U"]
    });
    let deck: AiDeckResponse = serde_json::from_value(value).expect("real engine shape");
    assert_eq!(deck.main[0].count, 39);
    assert_eq!(deck.basics[0].name_en, "Island");
    assert_eq!(normalize_deck_engine(deck.engine.as_deref()), "ai_deckbuilder");
}

#[test]
fn parse_deck_response_preserves_outer_engine_and_sanitizes_model_id() {
    let synergy = serde_json::json!({
        "engine": "cloud_synergy_deck",
        "model_id": "TRK-synergy-20261126-a1b2c3d4",
        "deck": {
            "main": [{"grp_id": 98488, "count": 39}],
            "sideboard": [],
            "basics": [{"color": "U", "nameEn": "Island", "count": 1}],
            "colors": ["U"]
        }
    });
    let parsed = parse_deck_response(synergy).expect("synergy envelope");
    assert_eq!(parsed.engine.as_deref(), Some("cloud_synergy_deck"));
    assert_eq!(parsed.model_id.as_deref(), Some("TRK-synergy-20261126-a1b2c3d4"));
    assert_eq!(
        normalize_deck_engine(parsed.engine.as_deref()),
        "cloud_synergy_deck"
    );

    let builder = serde_json::json!({
        "engine": "deckbuilder",
        "model_id": "../bad|path",
        "deck": {
            "main": [{"grp_id": 98488, "count": 39}],
            "sideboard": [],
            "basics": [{"color": "U", "nameEn": "Island", "count": 1}],
            "colors": ["U"]
        }
    });
    let parsed_builder = parse_deck_response(builder).expect("deckbuilder envelope");
    assert!(parsed_builder.model_id.is_none());
    assert_eq!(
        normalize_deck_engine(parsed_builder.engine.as_deref()),
        "ai_deckbuilder"
    );
}

#[test]
fn config_persists_and_can_be_cleared_without_schema_change() {
    let db = Database::open_in_memory().expect("db");
    let initial = load_ai_server_config(&db).expect("load");
    assert_eq!(initial.url, "http://127.0.0.1:8088");
    let saved = save_ai_server_config(&db, "http://127.0.0.1:8088/").expect("save");
    assert_eq!(saved.url, "http://127.0.0.1:8088");
    assert_eq!(load_ai_server_config(&db).expect("reload").url, saved.url);
    let cleared = save_ai_server_config(&db, "").expect("clear");
    assert!(cleared.url.is_empty());
    // A stored empty value is a deliberate opt-out; default loopback must not return.
    assert!(load_ai_server_config(&db).expect("cleared reload").url.is_empty());
}

async fn spawn_reload_server(status: u16, body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move {
        if let Ok((mut socket, _)) = listener.accept().await {
            let request = read_request(&mut socket).await;
            let has_header = request.lines().any(|line| {
                line.to_ascii_lowercase().starts_with("x-mtga-reload: 1")
            });
            let has_auth = request.lines().any(|line| {
                line.to_ascii_lowercase().starts_with("authorization:")
            });
            if !has_header || has_auth {
                respond(&mut socket, 403, "{}").await;
            } else {
                respond(&mut socket, status, body).await;
            }
        }
    });
    format!("http://{addr}")
}

#[tokio::test]
async fn reload_respects_loopback_and_maps_status_codes() {
    let remote = AiClient::new("https://api.example.com", Some("secret".into())).expect("remote");
    assert_eq!(remote.reload("TRK").await, Err("denied"));

    let ok_url = spawn_reload_server(
        200,
        r#"{"generation":2,"model_ids":{"TRK":"TRK-draftbot-20261215-abcdef01"}}"#,
    )
    .await;
    let local = AiClient::new(&ok_url, Some("secret".into())).expect("local");
    assert_eq!(
        local.reload("trk").await.as_deref(),
        Ok("TRK-draftbot-20261215-abcdef01")
    );

    let denied_url = spawn_reload_server(403, "{}").await;
    assert_eq!(
        AiClient::new(&denied_url, None).unwrap().reload("TRK").await,
        Err("denied")
    );

    let failed_url = spawn_reload_server(503, "{}").await;
    assert_eq!(
        AiClient::new(&failed_url, None).unwrap().reload("TRK").await,
        Err("failed")
    );

    let unsafe_id_url = spawn_reload_server(200, r#"{"model_ids":{"TRK":"../bad"}}"#).await;
    assert_eq!(
        AiClient::new(&unsafe_id_url, None).unwrap().reload("TRK").await,
        Err("failed")
    );
}
