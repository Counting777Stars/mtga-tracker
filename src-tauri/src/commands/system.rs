use std::sync::atomic::Ordering;

use tauri::{AppHandle, State};

use crate::config::run_health_check_sync;
use crate::db::Database;
use crate::error::AppError;
use crate::models::HealthCheckStatus;
use crate::state::AppState;
use crate::sync::ai_client::{
    client_from_config, load_ai_server_config, offline_status, AiServerStatus,
};

pub(crate) async fn probe_ai_model_status(db: &Database) -> AiServerStatus {
    let config = match load_ai_server_config(db) {
        Ok(config) => config,
        Err(err) => {
            return AiServerStatus {
                configured: true,
                reachable: false,
                latency_ms: None,
                error: Some(err.message),
                sets: Vec::new(),
            };
        }
    };
    match client_from_config(&config) {
        Ok(Some(client)) => client.check_status().await,
        Ok(None) => offline_status(),
        Err(err) => AiServerStatus {
            configured: true,
            reachable: false,
            latency_ms: None,
            error: Some(err.message),
            sets: Vec::new(),
        },
    }
}

#[tauri::command]
pub async fn run_health_check(state: State<'_, AppState>) -> Result<HealthCheckStatus, AppError> {
    let mut status = run_health_check_sync(None, None);
    status.ai_model_status = Some(probe_ai_model_status(&state.db).await);
    Ok(status)
}

/// Explicit quit path (Q1): set the shutdown flag, then let Tauri exit cleanly.
#[tauri::command]
pub fn exit_app(app: AppHandle, state: State<'_, AppState>) {
    state.shutdown.store(true, Ordering::Release);
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;
    use crate::sync::ai_client::save_ai_server_config;

    #[tokio::test]
    async fn probe_ai_model_status_handles_disabled_online_and_unreachable() {
        let db = Database::open_in_memory().expect("db");
        save_ai_server_config(&db, "").expect("disable ai server");
        let disabled = probe_ai_model_status(&db).await;
        assert!(!disabled.configured);
        assert!(!disabled.reachable);
        assert!(disabled.sets.is_empty());

        let listener = TcpListener::bind("127.0.0.1:0").await.expect("listener");
        let addr = listener.local_addr().expect("addr");
        let server = tokio::spawn(async move {
            for _ in 0..2 {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = [0u8; 2048];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.starts_with("GET /health") {
                    r#"{"status":"ok"}"#
                } else {
                    r#"{"sets":[{"expansion":"TRK","has_draft_bot":true,"has_deck_builder":false,"has_synergy_matrix":true,"draft_bot_model_id":"TRK-draftbot-20261126-f6b4ba71"}]}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(resp.as_bytes()).await;
                let _ = socket.flush().await;
            }
        });

        save_ai_server_config(&db, &format!("http://{addr}")).expect("save mock url");
        let online = probe_ai_model_status(&db).await;
        let _ = server.await;
        assert!(online.configured);
        assert!(online.reachable);
        assert_eq!(online.sets.len(), 1);
        assert_eq!(online.sets[0].set_code, "TRK");
        assert_eq!(
            online.sets[0].draft_bot_model_id.as_deref(),
            Some("TRK-draftbot-20261126-f6b4ba71")
        );

        let dead_listener = TcpListener::bind("127.0.0.1:0").await.expect("dead listener");
        let dead_addr = dead_listener.local_addr().expect("dead addr");
        drop(dead_listener);
        save_ai_server_config(&db, &format!("http://{dead_addr}")).expect("save dead url");
        let unreachable = probe_ai_model_status(&db).await;
        assert!(unreachable.configured);
        assert!(!unreachable.reachable);
    }
}
