//! BASSAPS Download Center Releases API client (`shared/contracts/releases-api.md`).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use thiserror::Error;
use url::Url;

pub const DEFAULT_RELEASES_API_URL: &str = "https://download.bassaps.com/api/apps/launcher/latest";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_RESPONSE_BYTES: usize = 512 * 1024; // 512 KiB

#[derive(Debug, Error)]
pub enum ReleasesError {
    #[error("http request failed: {0}")]
    Http(String),
    #[error("response exceeded maximum size")]
    TooLarge,
    #[error("unexpected status code: {0}")]
    HttpStatus(u16),
    #[error("invalid release payload: {0}")]
    InvalidPayload(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseAssetInfo {
    pub id: u64,
    pub name: String,
    pub size: u64,
    pub url: String,
    pub digest: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseInfo {
    pub id: u64,
    pub tag: String,
    pub name: String,
    pub version: String,
    pub published_at: String,
    pub prerelease: bool,
    pub url: String,
    pub body: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LatestReleaseSnapshot {
    pub latest: Option<ReleaseInfo>,
    pub recommended_asset: Option<ReleaseAssetInfo>,
    pub installer_asset: Option<ReleaseAssetInfo>,
    pub recommended_asset_provided: bool,
    pub fetched_at: String,
    pub stale: bool,
    pub checked_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawAsset {
    id: u64,
    name: String,
    size: u64,
    url: String,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRelease {
    id: u64,
    tag: String,
    name: String,
    version: String,
    published_at: String,
    prerelease: bool,
    url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLatestResponse {
    latest: Option<RawRelease>,
    fetched_at: String,
    stale: bool,
    #[serde(default)]
    recommended_asset: Option<Option<RawAsset>>,
}

fn validate_iso(raw: &str) -> Result<(), ReleasesError> {
    DateTime::parse_from_rfc3339(raw)
        .map_err(|_| ReleasesError::InvalidPayload(format!("invalid timestamp: {raw}")))?;
    Ok(())
}

pub(crate) fn is_valid_github_release_url(raw: &str, expected_kind: &str) -> bool {
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    if parsed.scheme() != "https"
        || parsed.host_str().map(|h| h.to_ascii_lowercase()).as_deref() != Some("github.com")
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return false;
    }
    let path_lower = parsed.path().to_ascii_lowercase();
    let kind_lower = expected_kind.to_ascii_lowercase();
    let allowed_prefixes = [
        format!("/bassaps/bassaps-launcher/releases/{kind_lower}/"),
        format!("/bassaps/launcher/releases/{kind_lower}/"),
        format!("/bassaps/bassapslauncher/releases/{kind_lower}/"),
    ];
    allowed_prefixes.iter().any(|p| path_lower.starts_with(p))
}

pub(crate) fn is_primary_launcher_download_url(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    if parsed.scheme() != "https"
        || parsed.host_str().map(|h| h.to_ascii_lowercase()).as_deref() != Some("github.com")
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return false;
    }
    parsed
        .path()
        .to_ascii_lowercase()
        .starts_with("/bassaps/bassaps-launcher/releases/download/")
}

fn sanitize_digest(digest: Option<String>) -> Option<String> {
    let raw = digest?;
    let hex = raw.strip_prefix("sha256:")?;
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("sha256:{}", hex.to_ascii_lowercase()))
    } else {
        None
    }
}

pub async fn fetch_latest_release_default() -> Result<LatestReleaseSnapshot, ReleasesError> {
    fetch_latest_release_from_url(DEFAULT_RELEASES_API_URL).await
}

pub async fn fetch_latest_release_from_url(url: &str) -> Result<LatestReleaseSnapshot, ReleasesError> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(REQUEST_TIMEOUT)
        .user_agent("BASSAPS-Launcher/1.2")
        .build()
        .map_err(|e| ReleasesError::Http(e.to_string()))?;

    let resp = client
        .get(url)
        .header("Accept", "application/json")
        .header("Cache-Control", "no-store")
        .send()
        .await
        .map_err(|e| ReleasesError::Http(e.to_string()))?;

    let code = resp.status().as_u16();
    if code != 200 {
        return Err(ReleasesError::HttpStatus(code));
    }

    if let Some(len) = resp.content_length() {
        if len as usize > MAX_RESPONSE_BYTES {
            return Err(ReleasesError::TooLarge);
        }
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| ReleasesError::Http(e.to_string()))?;
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err(ReleasesError::TooLarge);
    }

    parse_and_validate_latest(&bytes)
}

pub fn parse_and_validate_latest(bytes: &[u8]) -> Result<LatestReleaseSnapshot, ReleasesError> {
    let raw: RawLatestResponse = serde_json::from_slice(bytes)
        .map_err(|e| ReleasesError::InvalidPayload(e.to_string()))?;
    validate_iso(&raw.fetched_at)?;

    let recommended_asset_provided = raw.recommended_asset.is_some();

    let Some(rel) = raw.latest else {
        return Ok(LatestReleaseSnapshot {
            latest: None,
            recommended_asset: None,
            installer_asset: None,
            recommended_asset_provided,
            fetched_at: raw.fetched_at,
            stale: raw.stale,
            checked_at: Utc::now().to_rfc3339(),
        });
    };

    if rel.prerelease {
        return Err(ReleasesError::InvalidPayload(
            "latest release cannot be a prerelease".into(),
        ));
    }
    validate_iso(&rel.published_at)?;
    if !is_valid_github_release_url(&rel.url, "tag") {
        return Err(ReleasesError::InvalidPayload(
            "release url points outside allowed repositories".into(),
        ));
    }

    let recommended = match raw.recommended_asset.flatten() {
        Some(asset) => {
            if !is_valid_github_release_url(&asset.url, "download") {
                return Err(ReleasesError::InvalidPayload(
                    "recommended asset url points outside allowed repositories".into(),
                ));
            }
            let matched = rel
                .assets
                .iter()
                .any(|a| a.id == asset.id && a.name == asset.name && a.url == asset.url);
            if !matched {
                return Err(ReleasesError::InvalidPayload(
                    "recommended asset not found in release assets".into(),
                ));
            }
            Some(ReleaseAssetInfo {
                id: asset.id,
                name: asset.name,
                size: asset.size,
                url: asset.url,
                digest: sanitize_digest(asset.digest),
            })
        }
        None => None,
    };

    let installer_asset = rel
        .assets
        .iter()
        .find(|a| {
            let lower = a.name.to_ascii_lowercase();
            (lower.ends_with("-setup.exe") || lower.ends_with(".msi"))
                && is_valid_github_release_url(&a.url, "download")
        })
        .map(|a| ReleaseAssetInfo {
            id: a.id,
            name: a.name.clone(),
            size: a.size,
            url: a.url.clone(),
            digest: sanitize_digest(a.digest.clone()),
        });

    let safe_body = rel.body.map(|b| {
        if b.chars().count() > 8000 {
            b.chars().take(8000).collect::<String>()
        } else {
            b
        }
    });

    Ok(LatestReleaseSnapshot {
        latest: Some(ReleaseInfo {
            id: rel.id,
            tag: rel.tag,
            name: rel.name,
            version: rel.version,
            published_at: rel.published_at,
            prerelease: rel.prerelease,
            url: rel.url,
            body: safe_body,
        }),
        recommended_asset: recommended,
        installer_asset,
        recommended_asset_provided,
        fetched_at: raw.fetched_at,
        stale: raw.stale,
        checked_at: Utc::now().to_rfc3339(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_latest_release_and_recommended_asset() {
        let json = br#"{
          "latest": {
            "id": 100,
            "tag": "v1.0.0",
            "name": "BASSAPS Launcher v1.0.0",
            "version": "v1.0.0",
            "publishedAt": "2026-12-18T00:00:00Z",
            "body": "Notes",
            "prerelease": false,
            "url": "https://github.com/BassaPS/bassaps-launcher/releases/tag/v1.0.0",
            "assets": [
              {
                "id": 200,
                "name": "BASSAPSLauncher-1.0.0-windows-x64.zip",
                "size": 12345678,
                "url": "https://github.com/BassaPS/bassaps-launcher/releases/download/v1.0.0/BASSAPSLauncher-1.0.0-windows-x64.zip",
                "downloads": 5,
                "digest": "sha256:8ff946f1865bbea37da9ec183abf1be7c0715ef5bd95e0e6736ee5f3ed30ea15"
              }
            ]
          },
          "recommendedAsset": {
            "id": 200,
            "name": "BASSAPSLauncher-1.0.0-windows-x64.zip",
            "size": 12345678,
            "url": "https://github.com/BassaPS/bassaps-launcher/releases/download/v1.0.0/BASSAPSLauncher-1.0.0-windows-x64.zip",
            "downloads": 5,
            "digest": "sha256:8ff946f1865bbea37da9ec183abf1be7c0715ef5bd95e0e6736ee5f3ed30ea15"
          },
          "fetchedAt": "2026-12-18T01:00:00Z",
          "stale": false
        }"#;
        let parsed = parse_and_validate_latest(json).unwrap();
        assert_eq!(parsed.latest.unwrap().tag, "v1.0.0");
        assert!(parsed.recommended_asset.is_some());
        assert!(!parsed.stale);
    }

    #[test]
    fn detects_installer_asset_alongside_portable_zip() {
        let json = br#"{
          "latest": {
            "id": 101,
            "tag": "v1.1.0",
            "name": "BASSAPS Launcher v1.1.0",
            "version": "v1.1.0",
            "publishedAt": "2026-12-18T10:00:00Z",
            "body": "Auto-update & NSIS installer",
            "prerelease": false,
            "url": "https://github.com/BassaPS/bassaps-launcher/releases/tag/v1.1.0",
            "assets": [
              {
                "id": 201,
                "name": "BASSAPSLauncher-1.1.0-windows-x64.zip",
                "size": 12000000,
                "url": "https://github.com/BassaPS/bassaps-launcher/releases/download/v1.1.0/BASSAPSLauncher-1.1.0-windows-x64.zip",
                "downloads": 0,
                "digest": "sha256:8ff946f1865bbea37da9ec183abf1be7c0715ef5bd95e0e6736ee5f3ed30ea15"
              },
              {
                "id": 202,
                "name": "BASSAPSLauncher-1.1.0-windows-x64-setup.exe",
                "size": 10500000,
                "url": "https://github.com/BassaPS/bassaps-launcher/releases/download/v1.1.0/BASSAPSLauncher-1.1.0-windows-x64-setup.exe",
                "downloads": 0,
                "digest": "sha256:1111111111111111111111111111111111111111111111111111111111111111"
              }
            ]
          },
          "recommendedAsset": {
            "id": 201,
            "name": "BASSAPSLauncher-1.1.0-windows-x64.zip",
            "size": 12000000,
            "url": "https://github.com/BassaPS/bassaps-launcher/releases/download/v1.1.0/BASSAPSLauncher-1.1.0-windows-x64.zip",
            "downloads": 0,
            "digest": "sha256:8ff946f1865bbea37da9ec183abf1be7c0715ef5bd95e0e6736ee5f3ed30ea15"
          },
          "fetchedAt": "2026-12-18T10:05:00Z",
          "stale": false
        }"#;
        let parsed = parse_and_validate_latest(json).unwrap();
        assert_eq!(
            parsed.recommended_asset.as_ref().unwrap().name,
            "BASSAPSLauncher-1.1.0-windows-x64.zip"
        );
        assert_eq!(
            parsed.installer_asset.as_ref().unwrap().name,
            "BASSAPSLauncher-1.1.0-windows-x64-setup.exe"
        );
    }

    #[test]
    fn rejects_untrusted_repo_asset_url() {
        let json = br#"{
          "latest": {
            "id": 100,
            "tag": "v1.3.0",
            "name": "Fake",
            "version": "v1.3.0",
            "publishedAt": "2026-11-27T12:00:00Z",
            "prerelease": false,
            "url": "https://github.com/evil/launcher/releases/tag/v1.3.0",
            "assets": []
          },
          "fetchedAt": "2026-12-17T10:00:00Z",
          "stale": false
        }"#;
        assert!(parse_and_validate_latest(json).is_err());
    }
}
