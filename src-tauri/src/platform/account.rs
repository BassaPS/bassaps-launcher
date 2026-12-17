//! BASSAPS Account Portal Device Flow authentication client (`regiister/server/launcher-auth.ts`).
//!
//! Bearer tokens never cross IPC to the WebView frontend. Tokens are sealed using Windows DPAPI
//! (`storage::vault`) and only profile metadata + flow states are exposed to the UI.

use crate::security::link_policy::{open_validated_url, validate_device_verification_url};
use crate::storage::vault::{clear_secret, load_secret, save_secret};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::sync::Mutex;

pub const DEFAULT_REGISTER_ORIGIN: &str = "https://register.bassaps.com";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Debug, Error)]
pub enum AccountError {
    #[error("http request failed: {0}")]
    Http(String),
    #[error("failed to parse server response: {0}")]
    Decode(String),
    #[error("authentication service error ({status}): {code}")]
    Api { status: u16, code: String },
    #[error("no pending device login flow")]
    NoPendingFlow,
    #[error("vault error: {0}")]
    Vault(#[from] crate::storage::vault::VaultError),
    #[error("link policy error: {0}")]
    LinkPolicy(#[from] crate::security::link_policy::LinkPolicyError),
}

/// Matches the live Register `/api/launcher/*` user payload (`{ id, name, image, role }`)
/// while remaining forward-compatible with optional `uid`/`username`/`nickname` fields.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfile {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub uid: Option<serde_json::Value>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub nickname: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub is_admin: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceFlowStarted {
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DevicePollResult {
    pub status: String, // "approved" | "pending" | "slow_down" | "expired" | "error"
    pub profile: Option<AccountProfile>,
    pub message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawDeviceCodeResponse {
    device_code: String,
    user_code: String,
    #[serde(alias = "verification_uri")]
    verification_uri_complete: String,
    #[serde(default = "default_expires_in")]
    expires_in: u64,
    #[serde(default = "default_interval")]
    interval: u64,
}

fn default_expires_in() -> u64 {
    600
}

fn default_interval() -> u64 {
    5
}

#[derive(Debug, Deserialize)]
struct RawDeviceTokenResponse {
    token: String,
    user: AccountProfile,
}

#[derive(Debug, Deserialize)]
struct RawProfileEnvelope {
    user: AccountProfile,
}

#[derive(Debug, Deserialize)]
struct RawErrorEnvelope {
    #[serde(default)]
    error: String,
}

fn parse_json_body<T: serde::de::DeserializeOwned>(text: &str, context: &str) -> Result<T, AccountError> {
    serde_json::from_str::<T>(text).map_err(|e| {
        let preview: String = text.trim().chars().take(120).collect();
        AccountError::Decode(format!("{context}: {e} (body: {preview})"))
    })
}

struct PendingDeviceFlow {
    device_code: String,
    expires_at: Instant,
}

pub struct AccountManager {
    base_dir: PathBuf,
    origin: String,
    pending: Mutex<Option<PendingDeviceFlow>>,
}

impl AccountManager {
    pub fn new(base_dir: PathBuf) -> Self {
        Self::with_origin(base_dir, DEFAULT_REGISTER_ORIGIN.to_string())
    }

    pub fn with_origin(base_dir: PathBuf, origin: String) -> Self {
        Self {
            base_dir,
            origin: origin.trim_end_matches('/').to_string(),
            pending: Mutex::new(None),
        }
    }

    fn client() -> Result<reqwest::Client, AccountError> {
        reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(REQUEST_TIMEOUT)
            .user_agent("BASSAPS-Launcher/1.0")
            .build()
            .map_err(|e| AccountError::Http(e.to_string()))
    }

    pub async fn start_device_login(
        &self,
        device_id: &str,
        app_version: &str,
        open_browser: bool,
    ) -> Result<DeviceFlowStarted, AccountError> {
        let host = hostname::get()
            .ok()
            .and_then(|h| h.into_string().ok())
            .unwrap_or_else(|| "Windows-PC".to_string());
        let host_trimmed: String = host.chars().take(128).collect();

        let body = serde_json::json!({
            "hostname": host_trimmed,
            "version": app_version,
            "os": std::env::consts::OS,
            "device_id": device_id,
        });

        let url = format!("{}/api/launcher/device/code", self.origin);
        let resp = Self::client()?
            .post(&url)
            .header("Accept", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| AccountError::Http(e.to_string()))?;

        let status = resp.status().as_u16();
        let raw_text = resp
            .text()
            .await
            .map_err(|e| AccountError::Http(e.to_string()))?;

        if status != 200 {
            let code = serde_json::from_str::<RawErrorEnvelope>(&raw_text)
                .ok()
                .filter(|e| !e.error.is_empty())
                .map(|e| e.error)
                .unwrap_or_else(|| format!("http_{status}"));
            return Err(AccountError::Api { status, code });
        }

        let parsed: RawDeviceCodeResponse = parse_json_body(&raw_text, "device/code")?;

        let verified_uri = if self.origin == DEFAULT_REGISTER_ORIGIN {
            validate_device_verification_url(&parsed.verification_uri_complete)?
        } else {
            parsed.verification_uri_complete.clone()
        };

        if open_browser {
            open_validated_url(&verified_uri)?;
        }

        *self.pending.lock().await = Some(PendingDeviceFlow {
            device_code: parsed.device_code,
            expires_at: Instant::now() + Duration::from_secs(parsed.expires_in),
        });

        Ok(DeviceFlowStarted {
            user_code: parsed.user_code,
            verification_uri: verified_uri,
            expires_in: parsed.expires_in,
            interval: parsed.interval.max(5),
        })
    }

    pub async fn cancel_device_login(&self) {
        *self.pending.lock().await = None;
    }

    pub async fn poll_device_login(&self) -> Result<DevicePollResult, AccountError> {
        let device_code = {
            let mut guard = self.pending.lock().await;
            let Some(flow) = guard.as_ref() else {
                return Err(AccountError::NoPendingFlow);
            };
            if Instant::now() >= flow.expires_at {
                *guard = None;
                return Ok(DevicePollResult {
                    status: "expired".to_string(),
                    profile: None,
                    message: Some("Device authorization code expired.".to_string()),
                });
            }
            flow.device_code.clone()
        };

        let url = format!("{}/api/launcher/device/token", self.origin);
        let resp = Self::client()?
            .post(&url)
            .header("Accept", "application/json")
            .json(&serde_json::json!({ "device_code": device_code }))
            .send()
            .await
            .map_err(|e| AccountError::Http(e.to_string()))?;

        let status = resp.status().as_u16();
        let raw_text = resp
            .text()
            .await
            .map_err(|e| AccountError::Http(e.to_string()))?;

        if status == 200 {
            let token_resp: RawDeviceTokenResponse = parse_json_body(&raw_text, "device/token")?;
            save_secret(&self.base_dir, &token_resp.token)?;
            *self.pending.lock().await = None;
            return Ok(DevicePollResult {
                status: "approved".to_string(),
                profile: Some(token_resp.user),
                message: None,
            });
        }

        let err_code = serde_json::from_str::<RawErrorEnvelope>(&raw_text)
            .ok()
            .filter(|e| !e.error.is_empty())
            .map(|e| e.error)
            .unwrap_or_else(|| format!("http_{status}"));

        match err_code.as_str() {
            "authorization_pending" => Ok(DevicePollResult {
                status: "pending".to_string(),
                profile: None,
                message: None,
            }),
            "slow_down" => Ok(DevicePollResult {
                status: "slow_down".to_string(),
                profile: None,
                message: None,
            }),
            "expired_token" | "invalid_grant" => {
                *self.pending.lock().await = None;
                Ok(DevicePollResult {
                    status: "expired".to_string(),
                    profile: None,
                    message: Some(err_code),
                })
            }
            _ => Ok(DevicePollResult {
                status: "error".to_string(),
                profile: None,
                message: Some(err_code),
            }),
        }
    }

    pub async fn get_profile(&self) -> Result<Option<AccountProfile>, AccountError> {
        let Some(token) = load_secret(&self.base_dir)? else {
            return Ok(None);
        };

        let url = format!("{}/api/launcher/me", self.origin);
        let resp = Self::client()?
            .get(&url)
            .header("Accept", "application/json")
            .header("Authorization", format!("Bearer {token}"))
            .send()
            .await
            .map_err(|e| AccountError::Http(e.to_string()))?;

        let status = resp.status().as_u16();
        let raw_text = resp
            .text()
            .await
            .map_err(|e| AccountError::Http(e.to_string()))?;

        if status == 401 {
            let _ = clear_secret(&self.base_dir);
            return Ok(None);
        }
        if status != 200 {
            let code = serde_json::from_str::<RawErrorEnvelope>(&raw_text)
                .ok()
                .filter(|e| !e.error.is_empty())
                .map(|e| e.error)
                .unwrap_or_else(|| format!("http_{status}"));
            return Err(AccountError::Api { status, code });
        }

        let envelope: RawProfileEnvelope = parse_json_body(&raw_text, "me")?;
        Ok(Some(envelope.user))
    }

    pub async fn heartbeat(&self) -> Result<Option<AccountProfile>, AccountError> {
        let Some(token) = load_secret(&self.base_dir)? else {
            return Ok(None);
        };

        let url = format!("{}/api/launcher/heartbeat", self.origin);
        let resp = Self::client()?
            .post(&url)
            .header("Accept", "application/json")
            .header("Authorization", format!("Bearer {token}"))
            .json(&serde_json::json!({}))
            .send()
            .await
            .map_err(|e| AccountError::Http(e.to_string()))?;

        let status = resp.status().as_u16();
        let raw_text = resp
            .text()
            .await
            .map_err(|e| AccountError::Http(e.to_string()))?;

        if status == 401 {
            let _ = clear_secret(&self.base_dir);
            return Ok(None);
        }
        if status != 200 {
            return Err(AccountError::Api {
                status,
                code: "heartbeat_failed".to_string(),
            });
        }
        let envelope: RawProfileEnvelope = parse_json_body(&raw_text, "heartbeat")?;
        Ok(Some(envelope.user))
    }

    pub async fn logout(&self) -> Result<(), AccountError> {
        *self.pending.lock().await = None;
        if let Ok(Some(token)) = load_secret(&self.base_dir) {
            let url = format!("{}/api/launcher/logout", self.origin);
            let _ = Self::client()?
                .post(&url)
                .header("Authorization", format!("Bearer {token}"))
                .json(&serde_json::json!({}))
                .send()
                .await;
        }
        clear_secret(&self.base_dir)?;
        Ok(())
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use axum::{
        http::StatusCode,
        routing::{get, post},
        Json, Router,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tempfile::tempdir;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn device_flow_end_to_end_matches_live_register_user_schema() {
        let dir = tempdir().unwrap();
        let poll_count = Arc::new(AtomicUsize::new(0));
        let poll_count_clone = Arc::clone(&poll_count);
        let sample_token = "a".repeat(64);
        let expected_auth = format!("Bearer {sample_token}");

        let app = Router::new()
            .route(
                "/api/launcher/device/code",
                post(|| async {
                    Json(serde_json::json!({
                        "device_code": "b".repeat(64),
                        "user_code": "ABCD1234EF56",
                        "verification_uri_complete": "https://register.bassaps.com/login?user_code=ABCD1234EF56",
                        "expires_in": 600,
                        "interval": 5
                    }))
                }),
            )
            .route(
                "/api/launcher/device/token",
                post(move || {
                    let count = poll_count_clone.fetch_add(1, Ordering::SeqCst);
                    let tok = sample_token.clone();
                    async move {
                        if count == 0 {
                            (
                                StatusCode::BAD_REQUEST,
                                Json(serde_json::json!({ "error": "authorization_pending" })),
                            )
                        } else {
                            // Exact live payload shape from regiister/server/m7h-player.ts:
                            (
                                StatusCode::OK,
                                Json(serde_json::json!({
                                    "token": tok,
                                    "user": { "id": "10001", "name": "UID 10001", "image": "", "role": "user" }
                                })),
                            )
                        }
                    }
                }),
            )
            .route(
                "/api/launcher/me",
                get(move |headers: axum::http::HeaderMap| {
                    let expected = expected_auth.clone();
                    async move {
                        let got = headers
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("");
                        if got == expected {
                            (
                                StatusCode::OK,
                                Json(serde_json::json!({
                                    "user": { "id": "10001", "name": "UID 10001", "image": "", "role": "user" }
                                })),
                            )
                        } else {
                            (
                                StatusCode::UNAUTHORIZED,
                                Json(serde_json::json!({ "error": "invalid_credentials" })),
                            )
                        }
                    }
                }),
            )
            .route(
                "/api/launcher/logout",
                post(|| async { Json(serde_json::json!({ "ok": true })) }),
            );

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let mgr = AccountManager::with_origin(
            dir.path().to_path_buf(),
            format!("http://127.0.0.1:{port}"),
        );

        let started = mgr
            .start_device_login("dev-1", "2.0.0-alpha.1", false)
            .await
            .unwrap();
        assert_eq!(started.user_code, "ABCD1234EF56");

        let first = mgr.poll_device_login().await.unwrap();
        assert_eq!(first.status, "pending");

        let second = mgr.poll_device_login().await.unwrap();
        assert_eq!(second.status, "approved");
        let prof = second.profile.unwrap();
        assert_eq!(prof.id.as_deref(), Some("10001"));
        assert_eq!(prof.name.as_deref(), Some("UID 10001"));

        let me = mgr.get_profile().await.unwrap().unwrap();
        assert_eq!(me.id.as_deref(), Some("10001"));

        mgr.logout().await.unwrap();
        assert!(mgr.get_profile().await.unwrap().is_none());

        server.abort();
    }
}
