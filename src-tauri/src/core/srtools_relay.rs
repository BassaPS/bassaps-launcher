//! Local HTTP relay server for SRTools <-> M7H integration.
//!
//! Only forwards POST requests for `/sr-tools` and `/sr-tools-export` to the configured
//! M7H server base URL so browser-based HTTPS SRTools apps can reach an HTTP M7H server
//! through `http://127.0.0.1:<port>` without turning the launcher into an open proxy.

use crate::storage::config::validate_and_normalize_server_url;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::header::{ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS, ACCESS_CONTROL_ALLOW_ORIGIN, CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::{oneshot, Mutex};
use tokio::task::JoinHandle;

const MAX_IMPORT_BYTES: usize = 4 * 1024 * 1024; // 4 MiB
const MAX_EXPORT_REQUEST_BYTES: usize = 64 * 1024; // 64 KiB
const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Error)]
pub enum RelayError {
    #[error("invalid target server url: {0}")]
    InvalidTarget(String),
    #[error("failed to bind SRTools relay on port {port}: {source}")]
    BindFailed {
        port: u16,
        #[source]
        source: std::io::Error,
    },
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SrToolsRelayStatus {
    pub running: bool,
    pub port: Option<u16>,
    pub relay_url: Option<String>,
    pub target_url: Option<String>,
}

#[derive(Clone)]
struct RelayAppState {
    target_base: Arc<RwLock<String>>,
    client: reqwest::Client,
}

fn cors_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(
        ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET, POST, OPTIONS"),
    );
    headers.insert(
        ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static("Content-Type, Accept"),
    );
    headers.insert(
        HeaderName::from_static("access-control-allow-private-network"),
        HeaderValue::from_static("true"),
    );
    headers
}

async fn handle_preflight() -> Response {
    (StatusCode::NO_CONTENT, cors_headers()).into_response()
}

async fn handle_health(State(state): State<RelayAppState>) -> Response {
    let target = state
        .target_base
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let body = serde_json::json!({
        "ok": true,
        "service": "bassaps-srtools-relay",
        "target": target,
        "endpoints": ["/sr-tools", "/sr-tools-export"]
    });
    (StatusCode::OK, cors_headers(), Json(body)).into_response()
}

async fn handle_sr_tools_import(State(state): State<RelayAppState>, body: Bytes) -> Response {
    handle_import_path(&state, "/sr-tools", body).await
}

async fn handle_builds_only_root(State(state): State<RelayAppState>, body: Bytes) -> Response {
    handle_import_path(&state, "/builds-only", body).await
}

async fn handle_builds_only_import(State(state): State<RelayAppState>, body: Bytes) -> Response {
    handle_import_path(&state, "/builds-only/sr-tools", body).await
}

async fn handle_import_path(state: &RelayAppState, path: &str, body: Bytes) -> Response {
    if body.len() > MAX_IMPORT_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            cors_headers(),
            "Payload exceeds 4 MiB limit",
        )
            .into_response();
    }
    forward_post(state, path, body).await
}

async fn handle_sr_tools_export(State(state): State<RelayAppState>, body: Bytes) -> Response {
    handle_export_path(&state, "/sr-tools-export", body).await
}

async fn handle_sr_tools_export_slash(State(state): State<RelayAppState>, body: Bytes) -> Response {
    handle_export_path(&state, "/sr-tools/export", body).await
}

async fn handle_builds_only_export(State(state): State<RelayAppState>, body: Bytes) -> Response {
    handle_export_path(&state, "/builds-only/sr-tools-export", body).await
}

async fn handle_builds_only_export_slash(
    State(state): State<RelayAppState>,
    body: Bytes,
) -> Response {
    handle_export_path(&state, "/builds-only/sr-tools/export", body).await
}

async fn handle_export_path(state: &RelayAppState, path: &str, body: Bytes) -> Response {
    if body.len() > MAX_EXPORT_REQUEST_BYTES {
        return (
            StatusCode::PAYLOAD_TOO_LARGE,
            cors_headers(),
            "Export request exceeds 64 KiB limit",
        )
            .into_response();
    }
    forward_post(state, path, body).await
}

async fn forward_post(state: &RelayAppState, path: &str, body: Bytes) -> Response {
    let target = state
        .target_base
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let url = format!("{target}{path}");

    let upstream = state
        .client
        .request(Method::POST, &url)
        .header(CONTENT_TYPE, "application/json")
        .body(body)
        .send()
        .await;

    match upstream {
        Ok(resp) => {
            let status =
                StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
            let mut headers = cors_headers();
            if let Some(ct) = resp.headers().get(CONTENT_TYPE) {
                headers.insert(CONTENT_TYPE, ct.clone());
            }
            if let Some(cd) = resp.headers().get(CONTENT_DISPOSITION) {
                headers.insert(CONTENT_DISPOSITION, cd.clone());
            }
            match resp.bytes().await {
                Ok(bytes) => (status, headers, bytes).into_response(),
                Err(err) => (
                    StatusCode::BAD_GATEWAY,
                    cors_headers(),
                    format!("Upstream read error: {err}"),
                )
                    .into_response(),
            }
        }
        Err(err) => (
            StatusCode::BAD_GATEWAY,
            cors_headers(),
            format!("Upstream connection error: {err}"),
        )
            .into_response(),
    }
}

struct RunningRelay {
    port: u16,
    target_base: Arc<RwLock<String>>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

pub struct SrToolsRelayManager {
    active: Mutex<Option<RunningRelay>>,
}

impl Default for SrToolsRelayManager {
    fn default() -> Self {
        Self {
            active: Mutex::new(None),
        }
    }
}

impl SrToolsRelayManager {
    pub async fn status(&self) -> SrToolsRelayStatus {
        let guard = self.active.lock().await;
        match guard.as_ref() {
            Some(relay) => SrToolsRelayStatus {
                running: true,
                port: Some(relay.port),
                relay_url: Some(format!("http://127.0.0.1:{}", relay.port)),
                target_url: relay.target_base.read().ok().map(|g| g.clone()),
            },
            None => SrToolsRelayStatus {
                running: false,
                port: None,
                relay_url: None,
                target_url: None,
            },
        }
    }

    pub async fn update_target_if_running(&self, target_url: &str) {
        if let Ok(normalized) = validate_and_normalize_server_url(target_url) {
            let guard = self.active.lock().await;
            if let Some(relay) = guard.as_ref() {
                if let Ok(mut target) = relay.target_base.write() {
                    *target = normalized;
                }
            }
        }
    }

    pub async fn start(
        &self,
        requested_port: u16,
        target_url: &str,
    ) -> Result<SrToolsRelayStatus, RelayError> {
        let normalized = validate_and_normalize_server_url(target_url)
            .map_err(|e| RelayError::InvalidTarget(e.to_string()))?;

        // Stop any previous relay instance cleanly before starting a new one.
        self.stop().await;

        let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], requested_port)))
            .await
            .map_err(|source| RelayError::BindFailed {
                port: requested_port,
                source,
            })?;
        let bound_port = listener.local_addr()?.port();

        let target_arc = Arc::new(RwLock::new(normalized.clone()));
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(UPSTREAM_TIMEOUT)
            .no_proxy()
            .build()
            .map_err(|e| RelayError::InvalidTarget(e.to_string()))?;

        let app_state = RelayAppState {
            target_base: Arc::clone(&target_arc),
            client,
        };

        let router = Router::new()
            .route("/health", get(handle_health).options(handle_preflight))
            .route("/sr-tools", post(handle_sr_tools_import).options(handle_preflight))
            .route(
                "/sr-tools-export",
                post(handle_sr_tools_export).options(handle_preflight),
            )
            .route(
                "/sr-tools/export",
                post(handle_sr_tools_export_slash).options(handle_preflight),
            )
            .route(
                "/builds-only",
                post(handle_builds_only_root).options(handle_preflight),
            )
            .route(
                "/builds-only/",
                post(handle_builds_only_root).options(handle_preflight),
            )
            .route(
                "/builds-only/sr-tools",
                post(handle_builds_only_import).options(handle_preflight),
            )
            .route(
                "/builds-only/sr-tools-export",
                post(handle_builds_only_export).options(handle_preflight),
            )
            .route(
                "/builds-only/sr-tools/export",
                post(handle_builds_only_export_slash).options(handle_preflight),
            )
            .with_state(app_state);

        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let task = tokio::spawn(async move {
            let server = axum::serve(listener, router).with_graceful_shutdown(async move {
                let _ = shutdown_rx.await;
            });
            if let Err(err) = server.await {
                tracing::error!("SRTools relay error: {}", err);
            }
        });

        *self.active.lock().await = Some(RunningRelay {
            port: bound_port,
            target_base: target_arc,
            shutdown_tx: Some(shutdown_tx),
            task: Some(task),
        });

        Ok(SrToolsRelayStatus {
            running: true,
            port: Some(bound_port),
            relay_url: Some(format!("http://127.0.0.1:{bound_port}")),
            target_url: Some(normalized),
        })
    }

    pub async fn stop(&self) -> SrToolsRelayStatus {
        let taken = self.active.lock().await.take();
        if let Some(mut relay) = taken {
            if let Some(tx) = relay.shutdown_tx.take() {
                let _ = tx.send(());
            }
            if let Some(handle) = relay.task.take() {
                let _ = tokio::time::timeout(Duration::from_secs(2), handle).await;
            }
        }
        SrToolsRelayStatus {
            running: false,
            port: None,
            relay_url: None,
            target_url: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn relay_forwards_allowed_routes_and_blocks_unknown_paths() {
        let mock_m7h = Router::new()
            .route(
                "/sr-tools",
                post(|body: Bytes| async move {
                    format!("imported:{} bytes", body.len())
                }),
            )
            .route(
                "/sr-tools-export",
                post(|| async { "{\"exported\":true}" }),
            );
        let upstream_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let upstream_port = upstream_listener.local_addr().unwrap().port();
        let upstream_task = tokio::spawn(async move {
            axum::serve(upstream_listener, mock_m7h).await.unwrap();
        });

        let mgr = SrToolsRelayManager::default();
        let status = mgr
            .start(0, &format!("http://127.0.0.1:{upstream_port}"))
            .await
            .unwrap();
        assert!(status.running);
        let relay_url = status.relay_url.unwrap();

        let client = reqwest::Client::builder().no_proxy().build().unwrap();

        // /health works and includes CORS + PNA headers.
        let health = client.get(format!("{relay_url}/health")).send().await.unwrap();
        assert_eq!(health.status(), StatusCode::OK);
        assert_eq!(
            health.headers().get("access-control-allow-private-network").unwrap(),
            "true"
        );

        // /sr-tools forwards POST payload.
        let imp = client
            .post(format!("{relay_url}/sr-tools"))
            .body("{\"username\":\"10001\",\"password\":\"pw\",\"data\":{}}")
            .send()
            .await
            .unwrap();
        assert_eq!(imp.status(), StatusCode::OK);
        assert!(imp.text().await.unwrap().starts_with("imported:"));

        // /sr-tools-export forwards POST payload.
        let exp = client
            .post(format!("{relay_url}/sr-tools-export"))
            .body("{\"username\":\"10001\",\"password\":\"pw\"}")
            .send()
            .await
            .unwrap();
        assert_eq!(exp.status(), StatusCode::OK);
        assert_eq!(exp.text().await.unwrap(), "{\"exported\":true}");

        // Arbitrary paths are rejected (not an open proxy).
        let blocked = client
            .post(format!("{relay_url}/admin/delete"))
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(blocked.status(), StatusCode::NOT_FOUND);

        let stopped = mgr.stop().await;
        assert!(!stopped.running);
        upstream_task.abort();
    }
}
