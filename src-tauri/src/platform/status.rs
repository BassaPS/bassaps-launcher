//! BASSAPS Status API v1 client (`shared/contracts/status-api.md`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use thiserror::Error;

pub const DEFAULT_STATUS_API_URL: &str = "https://status.bassaps.com/api/v1/status";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_RESPONSE_BYTES: usize = 1024 * 1024; // 1 MiB

#[derive(Debug, Error)]
pub enum StatusError {
    #[error("http request failed: {0}")]
    Http(String),
    #[error("response exceeded maximum size")]
    TooLarge,
    #[error("unexpected status code: {0}")]
    HttpStatus(u16),
    #[error("invalid status payload: {0}")]
    InvalidPayload(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceStatusKind {
    Operational,
    Degraded,
    PartialOutage,
    MajorOutage,
    Maintenance,
    Unknown,
    NotMonitored,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodSamples {
    #[serde(rename = "24h")]
    pub h24: u64,
    #[serde(rename = "7d")]
    pub d7: u64,
    #[serde(rename = "30d")]
    pub d30: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodUptime {
    #[serde(rename = "24h")]
    pub h24: Option<f64>,
    #[serde(rename = "7d")]
    pub d7: Option<f64>,
    #[serde(rename = "30d")]
    pub d30: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusServiceItem {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub group: String,
    #[serde(default)]
    pub description: String,
    pub monitoring_type: String,
    pub enabled: bool,
    pub status: ServiceStatusKind,
    pub response_time_ms: Option<f64>,
    pub last_checked_at: Option<String>,
    #[serde(default)]
    pub samples: Option<HashMap<String, u64>>,
    #[serde(default)]
    pub uptime: Option<HashMap<String, Option<f64>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusSnapshot {
    pub overall_status: ServiceStatusKind,
    pub updated_at: Option<String>,
    pub generated_at: String,
    pub fetched_at: String,
    pub services: Vec<StatusServiceItem>,
    pub incident_count: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawStatusResponse {
    overall_status: ServiceStatusKind,
    updated_at: Option<String>,
    generated_at: String,
    services: Vec<StatusServiceItem>,
    incidents: Vec<serde_json::Value>,
}

fn validate_iso_utc(raw: &str) -> Result<(), StatusError> {
    DateTime::parse_from_rfc3339(raw)
        .map_err(|_| StatusError::InvalidPayload(format!("invalid timestamp: {raw}")))?;
    Ok(())
}

pub async fn fetch_status_default() -> Result<StatusSnapshot, StatusError> {
    fetch_status_from_url(DEFAULT_STATUS_API_URL).await
}

pub async fn fetch_status_from_url(url: &str) -> Result<StatusSnapshot, StatusError> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(REQUEST_TIMEOUT)
        .user_agent("BASSAPS-Launcher/1.0")
        .build()
        .map_err(|e| StatusError::Http(e.to_string()))?;

    let resp = client
        .get(url)
        .header("Accept", "application/json")
        .header("Cache-Control", "no-store")
        .send()
        .await
        .map_err(|e| StatusError::Http(e.to_string()))?;

    let code = resp.status().as_u16();
    if code != 200 {
        return Err(StatusError::HttpStatus(code));
    }

    if let Some(len) = resp.content_length() {
        if len as usize > MAX_RESPONSE_BYTES {
            return Err(StatusError::TooLarge);
        }
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| StatusError::Http(e.to_string()))?;
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err(StatusError::TooLarge);
    }

    parse_and_validate_status(&bytes)
}

pub fn parse_and_validate_status(bytes: &[u8]) -> Result<StatusSnapshot, StatusError> {
    let raw: RawStatusResponse = serde_json::from_slice(bytes)
        .map_err(|e| StatusError::InvalidPayload(e.to_string()))?;

    validate_iso_utc(&raw.generated_at)?;
    if let Some(ref updated) = raw.updated_at {
        validate_iso_utc(updated)?;
    }

    let mut seen_ids = HashSet::new();
    for svc in &raw.services {
        if svc.id.trim().is_empty() || svc.name.trim().is_empty() {
            return Err(StatusError::InvalidPayload(
                "service id and name must be non-empty".into(),
            ));
        }
        if !seen_ids.insert(svc.id.clone()) {
            return Err(StatusError::InvalidPayload(format!(
                "duplicate service id: {}",
                svc.id
            )));
        }
        if let Some(ref checked) = svc.last_checked_at {
            validate_iso_utc(checked)?;
        }
    }

    Ok(StatusSnapshot {
        overall_status: raw.overall_status,
        updated_at: raw.updated_at,
        generated_at: raw.generated_at,
        fetched_at: Utc::now().to_rfc3339(),
        services: raw.services,
        incident_count: raw.incidents.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_status_payload() {
        let json = br#"{
          "overallStatus": "operational",
          "updatedAt": "2026-12-17T10:00:00Z",
          "generatedAt": "2026-12-17T10:01:00Z",
          "services": [
            {
              "id": "m7h-http",
              "name": "M7H HTTP",
              "group": "Game",
              "description": "HTTP reachability",
              "monitoringType": "http",
              "enabled": true,
              "status": "operational",
              "responseTimeMs": 42,
              "lastCheckedAt": "2026-12-17T10:00:00Z",
              "samples": { "24h": 280, "7d": 2000, "30d": 8000 }
            }
          ],
          "incidents": []
        }"#;
        let parsed = parse_and_validate_status(json).unwrap();
        assert_eq!(parsed.overall_status, ServiceStatusKind::Operational);
        assert_eq!(parsed.services.len(), 1);
        assert_eq!(parsed.incident_count, 0);
    }

    #[test]
    fn rejects_duplicate_service_ids_and_unknown_enum() {
        let dup = br#"{
          "overallStatus": "operational",
          "updatedAt": null,
          "generatedAt": "2026-12-17T10:01:00Z",
          "services": [
            { "id": "docs", "name": "Docs", "monitoringType": "http", "enabled": true, "status": "operational", "responseTimeMs": 10, "lastCheckedAt": "2026-12-17T10:00:00Z" },
            { "id": "docs", "name": "Docs 2", "monitoringType": "http", "enabled": true, "status": "operational", "responseTimeMs": 10, "lastCheckedAt": "2026-12-17T10:00:00Z" }
          ],
          "incidents": []
        }"#;
        assert!(parse_and_validate_status(dup).is_err());

        let unknown_status = br#"{
          "overallStatus": "super_fine",
          "updatedAt": null,
          "generatedAt": "2026-12-17T10:01:00Z",
          "services": [],
          "incidents": []
        }"#;
        assert!(parse_and_validate_status(unknown_status).is_err());
    }
}
