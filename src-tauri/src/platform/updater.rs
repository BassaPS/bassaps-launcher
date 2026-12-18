//! Verified self-updater for BASSAPS Launcher.
//!
//! Fetches release metadata from Download Center, compares SemVer versions,
//! downloads strictly from `github.com/BassaPS/bassaps-launcher/releases/download/...`
//! (allowing GitHub CDN redirects only), verifies the mandatory SHA-256 digest,
//! and applies either the NSIS installer or an atomic Portable ZIP swap with rollback.

use crate::platform::releases::{
    fetch_latest_release_default, is_primary_launcher_download_url, LatestReleaseSnapshot,
    ReleaseAssetInfo,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::fs::{self, File};
use std::io::{Cursor, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use thiserror::Error;
use url::Url;

const MAX_UPDATE_BYTES: u64 = 120 * 1024 * 1024; // 120 MiB
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);

const ALLOWED_CDN_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "github-releases.githubusercontent.com",
];

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("failed to check latest release: {0}")]
    CheckFailed(String),
    #[error("cannot update while the game is running; close the game first")]
    GameRunning,
    #[error("no downloadable update asset found in the latest release")]
    NoAsset,
    #[error("update asset url is outside the trusted BassaPS/bassaps-launcher repository")]
    UntrustedUrl,
    #[error("update asset does not provide a valid SHA-256 digest; manual update required")]
    MissingDigest,
    #[error("download failed: {0}")]
    DownloadFailed(String),
    #[error("downloaded file exceeded 120 MiB safety limit")]
    TooLarge,
    #[error("SHA-256 checksum mismatch (expected {expected}, got {actual})")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("archive extraction failed: {0}")]
    ExtractFailed(String),
    #[error("failed to apply update: {0}")]
    ApplyFailed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub installed_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_tag: Option<String>,
    pub release_name: Option<String>,
    pub release_url: Option<String>,
    pub published_at: Option<String>,
    pub release_notes: Option<String>,
    pub update_kind: Option<String>,
    pub selected_asset: Option<ReleaseAssetInfo>,
    pub installer_asset: Option<ReleaseAssetInfo>,
    pub portable_asset: Option<ReleaseAssetInfo>,
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
    pub message: String,
}

pub type ProgressCallback = Arc<dyn Fn(UpdateProgressEvent) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Option<String>,
}

fn parse_version(raw: &str) -> Option<ParsedVersion> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let (core, prerelease) = match trimmed.split_once('-') {
        Some((c, pre)) => (c, Some(pre.to_string())),
        None => (trimmed, None),
    };
    let core = core.split('+').next().unwrap_or(core);
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some(ParsedVersion {
        major,
        minor,
        patch,
        prerelease,
    })
}

pub fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    let va = parse_version(a)?;
    let vb = parse_version(b)?;
    let num_cmp = (va.major, va.minor, va.patch).cmp(&(vb.major, vb.minor, vb.patch));
    if num_cmp != Ordering::Equal {
        return Some(num_cmp);
    }
    match (&va.prerelease, &vb.prerelease) {
        (None, None) => Some(Ordering::Equal),
        (Some(_), None) => Some(Ordering::Less),
        (None, Some(_)) => Some(Ordering::Greater),
        (Some(pa), Some(pb)) => Some(pa.cmp(pb)),
    }
}

pub fn is_newer_version(installed: &str, latest: &str) -> bool {
    matches!(compare_versions(installed, latest), Some(Ordering::Less))
}

fn is_installed_copy(exe_path: &Path) -> bool {
    let lower = exe_path.to_string_lossy().to_ascii_lowercase();
    lower.contains("\\program files\\")
        || lower.contains("\\program files (x86)\\")
        || lower.contains("\\appdata\\local\\programs\\")
}

pub fn build_update_check(
    installed_version: &str,
    snapshot: &LatestReleaseSnapshot,
    current_exe: Option<&Path>,
) -> UpdateCheckResult {
    let Some(latest) = &snapshot.latest else {
        return UpdateCheckResult {
            installed_version: installed_version.to_string(),
            latest_version: None,
            update_available: false,
            release_tag: None,
            release_name: None,
            release_url: None,
            published_at: None,
            release_notes: None,
            update_kind: None,
            selected_asset: None,
            installer_asset: None,
            portable_asset: None,
            stale: snapshot.stale,
        };
    };

    let update_available = is_newer_version(installed_version, &latest.version);
    let prefer_installer = current_exe.map(is_installed_copy).unwrap_or(false);

    let (update_kind, selected_asset) = if prefer_installer {
        if let Some(inst) = &snapshot.installer_asset {
            (Some("installer".to_string()), Some(inst.clone()))
        } else if let Some(zip) = &snapshot.recommended_asset {
            (Some("portable_zip".to_string()), Some(zip.clone()))
        } else {
            (None, None)
        }
    } else if let Some(zip) = &snapshot.recommended_asset {
        (Some("portable_zip".to_string()), Some(zip.clone()))
    } else if let Some(inst) = &snapshot.installer_asset {
        (Some("installer".to_string()), Some(inst.clone()))
    } else {
        (None, None)
    };

    UpdateCheckResult {
        installed_version: installed_version.to_string(),
        latest_version: Some(latest.version.clone()),
        update_available,
        release_tag: Some(latest.tag.clone()),
        release_name: Some(latest.name.clone()),
        release_url: Some(latest.url.clone()),
        published_at: Some(latest.published_at.clone()),
        release_notes: latest.body.clone(),
        update_kind,
        selected_asset,
        installer_asset: snapshot.installer_asset.clone(),
        portable_asset: snapshot.recommended_asset.clone(),
        stale: snapshot.stale,
    }
}

pub async fn check_for_update(installed_version: &str) -> Result<UpdateCheckResult, UpdateError> {
    let snapshot = fetch_latest_release_default()
        .await
        .map_err(|e| UpdateError::CheckFailed(e.to_string()))?;
    let exe = std::env::current_exe().ok();
    Ok(build_update_check(
        installed_version,
        &snapshot,
        exe.as_deref(),
    ))
}

pub fn is_allowed_download_redirect(url: &Url) -> bool {
    if url.scheme() != "https" || !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    let Some(host) = url.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    ALLOWED_CDN_HOSTS.contains(&host.as_str())
}

pub fn verify_sha256_hex(bytes: &[u8], expected_digest: &str) -> Result<String, UpdateError> {
    let expected = expected_digest
        .trim()
        .strip_prefix("sha256:")
        .ok_or(UpdateError::MissingDigest)?
        .to_ascii_lowercase();
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(UpdateError::MissingDigest);
    }
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let actual = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    if actual != expected {
        return Err(UpdateError::ChecksumMismatch { expected, actual });
    }
    Ok(actual)
}

fn build_download_client() -> Result<reqwest::Client, UpdateError> {
    let redirect = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("too many redirects");
        }
        if is_allowed_download_redirect(attempt.url()) {
            attempt.follow()
        } else {
            attempt.error("disallowed redirect host")
        }
    });
    reqwest::Client::builder()
        .redirect(redirect)
        .timeout(DOWNLOAD_TIMEOUT)
        .user_agent("BASSAPS-Launcher/1.1")
        .build()
        .map_err(|e| UpdateError::DownloadFailed(e.to_string()))
}

pub async fn download_verified_asset(
    url: &str,
    expected_digest: &str,
    require_primary_repo: bool,
    on_progress: Option<ProgressCallback>,
) -> Result<Vec<u8>, UpdateError> {
    if require_primary_repo && !is_primary_launcher_download_url(url) {
        return Err(UpdateError::UntrustedUrl);
    }

    let client = build_download_client()?;
    let mut resp = client
        .get(url)
        .header("Accept", "application/octet-stream")
        .send()
        .await
        .map_err(|e| UpdateError::DownloadFailed(e.to_string()))?;

    if !resp.status().is_success() {
        return Err(UpdateError::DownloadFailed(format!(
            "HTTP {}",
            resp.status().as_u16()
        )));
    }

    let total = resp.content_length();
    if let Some(len) = total {
        if len > MAX_UPDATE_BYTES {
            return Err(UpdateError::TooLarge);
        }
    }

    let mut buffer = Vec::with_capacity(total.unwrap_or(1024 * 1024).min(MAX_UPDATE_BYTES) as usize);
    let mut last_percent: Option<u8> = None;

    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| UpdateError::DownloadFailed(e.to_string()))?
    {
        if (buffer.len() as u64) + (chunk.len() as u64) > MAX_UPDATE_BYTES {
            return Err(UpdateError::TooLarge);
        }
        buffer.extend_from_slice(&chunk);

        if let Some(cb) = &on_progress {
            let pct = total.and_then(|t| {
                (buffer.len() as u64)
                    .saturating_mul(100)
                    .checked_div(t)
                    .map(|p| p.min(100) as u8)
            });
            if pct != last_percent || pct.is_none() {
                last_percent = pct;
                cb(UpdateProgressEvent {
                    stage: "downloading".to_string(),
                    downloaded_bytes: buffer.len() as u64,
                    total_bytes: total,
                    percent: pct,
                    message: format!("Downloading update ({} KB)", buffer.len() / 1024),
                });
            }
        }
    }

    if let Some(cb) = &on_progress {
        cb(UpdateProgressEvent {
            stage: "verifying".to_string(),
            downloaded_bytes: buffer.len() as u64,
            total_bytes: Some(buffer.len() as u64),
            percent: Some(100),
            message: "Verifying SHA-256 checksum...".to_string(),
        });
    }

    verify_sha256_hex(&buffer, expected_digest)?;
    Ok(buffer)
}

pub fn extract_zip_safely(zip_bytes: &[u8], dest_dir: &Path) -> Result<Vec<PathBuf>, UpdateError> {
    if dest_dir.exists() {
        let _ = fs::remove_dir_all(dest_dir);
    }
    fs::create_dir_all(dest_dir).map_err(|e| UpdateError::ExtractFailed(e.to_string()))?;

    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|e| UpdateError::ExtractFailed(e.to_string()))?;

    let mut extracted = Vec::new();
    let mut total_extracted: u64 = 0;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| UpdateError::ExtractFailed(e.to_string()))?;

        let raw_name = entry.name().replace('\\', "/");
        let rel_path = Path::new(&raw_name);
        for comp in rel_path.components() {
            match comp {
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return Err(UpdateError::ExtractFailed(format!(
                        "unsafe zip entry path: {}",
                        entry.name()
                    )));
                }
                _ => {}
            }
        }

        let out_path = dest_dir.join(rel_path);
        if entry.is_dir() {
            fs::create_dir_all(&out_path)
                .map_err(|e| UpdateError::ExtractFailed(e.to_string()))?;
            continue;
        }

        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).map_err(|e| UpdateError::ExtractFailed(e.to_string()))?;
        }

        let mut out_file =
            File::create(&out_path).map_err(|e| UpdateError::ExtractFailed(e.to_string()))?;
        let written = std::io::copy(&mut entry, &mut out_file)
            .map_err(|e| UpdateError::ExtractFailed(e.to_string()))?;
        total_extracted = total_extracted.saturating_add(written);
        if total_extracted > MAX_UPDATE_BYTES * 2 {
            return Err(UpdateError::ExtractFailed(
                "extracted archive exceeded size limit".to_string(),
            ));
        }
        extracted.push(out_path);
    }

    Ok(extracted)
}

fn sanitize_tag_segment(tag: &str) -> String {
    let cleaned: String = tag
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "latest".to_string()
    } else {
        cleaned
    }
}

fn ps_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

pub fn prepare_and_launch_update(
    tag: &str,
    update_kind: &str,
    asset_name: &str,
    verified_bytes: &[u8],
    on_progress: Option<ProgressCallback>,
) -> Result<(), UpdateError> {
    let temp_root = std::env::temp_dir()
        .join("BASSAPS-Updater")
        .join(sanitize_tag_segment(tag));
    if temp_root.exists() {
        let _ = fs::remove_dir_all(&temp_root);
    }
    fs::create_dir_all(&temp_root).map_err(|e| UpdateError::ApplyFailed(e.to_string()))?;

    if update_kind == "installer" {
        if let Some(cb) = &on_progress {
            cb(UpdateProgressEvent {
                stage: "applying".to_string(),
                downloaded_bytes: verified_bytes.len() as u64,
                total_bytes: Some(verified_bytes.len() as u64),
                percent: Some(100),
                message: "Launching verified installer...".to_string(),
            });
        }
        let safe_name = Path::new(asset_name)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("BASSAPSLauncher-setup.exe");
        let installer_path = temp_root.join(safe_name);
        fs::write(&installer_path, verified_bytes)
            .map_err(|e| UpdateError::ApplyFailed(e.to_string()))?;

        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x08000000;
            let pid = std::process::id();
            let script_path = temp_root.join("run-installer.ps1");
            let script = format!(
                "$ErrorActionPreference = 'Stop'\r\n\
                 $pidToWait = {pid}\r\n\
                 $installer = {inst}\r\n\
                 for ($i = 0; $i -lt 60; $i++) {{\r\n\
                   if (-not (Get-Process -Id $pidToWait -ErrorAction SilentlyContinue)) {{ break }}\r\n\
                   Start-Sleep -Milliseconds 500\r\n\
                 }}\r\n\
                 Start-Process -FilePath $installer\r\n",
                pid = pid,
                inst = ps_single_quote(&installer_path.to_string_lossy()),
            );
            let mut file =
                File::create(&script_path).map_err(|e| UpdateError::ApplyFailed(e.to_string()))?;
            file.write_all(&[0xEF, 0xBB, 0xBF])
                .and_then(|()| file.write_all(script.as_bytes()))
                .map_err(|e| UpdateError::ApplyFailed(e.to_string()))?;

            std::process::Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-WindowStyle",
                    "Hidden",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(&script_path)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| UpdateError::ApplyFailed(e.to_string()))?;
        }
        return Ok(());
    }

    // Portable ZIP atomic self-replacement path
    if let Some(cb) = &on_progress {
        cb(UpdateProgressEvent {
            stage: "extracting".to_string(),
            downloaded_bytes: verified_bytes.len() as u64,
            total_bytes: Some(verified_bytes.len() as u64),
            percent: Some(100),
            message: "Extracting verified release archive...".to_string(),
        });
    }

    let extract_dir = temp_root.join("extracted");
    let extracted = extract_zip_safely(verified_bytes, &extract_dir)?;

    let new_exe = extracted
        .iter()
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| {
                    let l = n.to_ascii_lowercase();
                    l == "bassapslauncher.exe" || l == "bassaps-launcher.exe"
                })
                .unwrap_or(false)
        })
        .cloned()
        .ok_or_else(|| {
            UpdateError::ExtractFailed(
                "BASSAPSLauncher.exe not found inside verified ZIP".to_string(),
            )
        })?;

    let current_exe =
        std::env::current_exe().map_err(|e| UpdateError::ApplyFailed(e.to_string()))?;
    let current_dir = current_exe
        .parent()
        .ok_or_else(|| UpdateError::ApplyFailed("cannot resolve launcher directory".into()))?;

    if let Some(cb) = &on_progress {
        cb(UpdateProgressEvent {
            stage: "applying".to_string(),
            downloaded_bytes: verified_bytes.len() as u64,
            total_bytes: Some(verified_bytes.len() as u64),
            percent: Some(100),
            message: "Applying update and restarting...".to_string(),
        });
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        let pid = std::process::id();
        let script_path = temp_root.join("apply-portable-update.ps1");
        let extract_payload_root = new_exe.parent().unwrap_or(&extract_dir);
        let backup_exe = format!("{}.bak", current_exe.to_string_lossy());
        let script = format!(
            "$ErrorActionPreference = 'Stop'\r\n\
             $pidToWait = {pid}\r\n\
             $targetExe = {target_exe}\r\n\
             $backupExe = {backup_exe}\r\n\
             $newExe = {new_exe}\r\n\
             $extractRoot = {extract_root}\r\n\
             $targetDir = {target_dir}\r\n\
             $tempRoot = {temp_root}\r\n\
             for ($i = 0; $i -lt 60; $i++) {{\r\n\
               if (-not (Get-Process -Id $pidToWait -ErrorAction SilentlyContinue)) {{ break }}\r\n\
               Start-Sleep -Milliseconds 500\r\n\
             }}\r\n\
             Start-Sleep -Milliseconds 400\r\n\
             try {{\r\n\
               if (Test-Path -LiteralPath $backupExe) {{ Remove-Item -LiteralPath $backupExe -Force }}\r\n\
               Move-Item -LiteralPath $targetExe -Destination $backupExe -Force\r\n\
               Copy-Item -LiteralPath $newExe -Destination $targetExe -Force\r\n\
               foreach ($doc in @('LICENSE','NOTICE','README.txt')) {{\r\n\
                 $srcDoc = Join-Path $extractRoot $doc\r\n\
                 if (Test-Path -LiteralPath $srcDoc) {{ Copy-Item -LiteralPath $srcDoc -Destination (Join-Path $targetDir $doc) -Force }}\r\n\
               }}\r\n\
               $srcLic = Join-Path $extractRoot 'LICENSES'\r\n\
               if (Test-Path -LiteralPath $srcLic) {{ Copy-Item -LiteralPath $srcLic -Destination $targetDir -Recurse -Force }}\r\n\
               Remove-Item -LiteralPath $backupExe -Force -ErrorAction SilentlyContinue\r\n\
             }} catch {{\r\n\
               if ((Test-Path -LiteralPath $backupExe) -and -not (Test-Path -LiteralPath $targetExe)) {{\r\n\
                 Move-Item -LiteralPath $backupExe -Destination $targetExe -Force -ErrorAction SilentlyContinue\r\n\
               }}\r\n\
               throw\r\n\
             }}\r\n\
             Start-Process -FilePath $targetExe\r\n\
             Start-Sleep -Seconds 2\r\n\
             Remove-Item -LiteralPath $tempRoot -Recurse -Force -ErrorAction SilentlyContinue\r\n",
            pid = pid,
            target_exe = ps_single_quote(&current_exe.to_string_lossy()),
            backup_exe = ps_single_quote(&backup_exe),
            new_exe = ps_single_quote(&new_exe.to_string_lossy()),
            extract_root = ps_single_quote(&extract_payload_root.to_string_lossy()),
            target_dir = ps_single_quote(&current_dir.to_string_lossy()),
            temp_root = ps_single_quote(&temp_root.to_string_lossy()),
        );

        let mut file =
            File::create(&script_path).map_err(|e| UpdateError::ApplyFailed(e.to_string()))?;
        file.write_all(&[0xEF, 0xBB, 0xBF])
            .and_then(|()| file.write_all(script.as_bytes()))
            .map_err(|e| UpdateError::ApplyFailed(e.to_string()))?;

        std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(&script_path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| UpdateError::ApplyFailed(e.to_string()))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{routing::get, Router};
    use tempfile::TempDir;
    use tokio::net::TcpListener;

    #[test]
    fn semver_comparison_handles_v_prefix_numeric_parts_and_prerelease() {
        assert!(is_newer_version("1.0.0", "v1.1.0"));
        assert!(is_newer_version("1.2.0", "1.10.0"));
        assert!(is_newer_version("1.0.0-alpha.1", "1.0.0"));
        assert!(!is_newer_version("1.1.0", "v1.1.0"));
        assert!(!is_newer_version("1.2.0", "v1.1.9"));
    }

    #[test]
    fn redirect_policy_allows_only_github_cdn_over_https() {
        assert!(is_allowed_download_redirect(
            &Url::parse("https://objects.githubusercontent.com/github-production-release-asset-1/test.zip").unwrap()
        ));
        assert!(is_allowed_download_redirect(
            &Url::parse("https://release-assets.githubusercontent.com/test.zip").unwrap()
        ));
        assert!(!is_allowed_download_redirect(
            &Url::parse("http://objects.githubusercontent.com/test.zip").unwrap()
        ));
        assert!(!is_allowed_download_redirect(
            &Url::parse("https://evil.example/test.zip").unwrap()
        ));
    }

    #[test]
    fn sha256_verification_accepts_match_and_rejects_tampering() {
        let payload = b"bassaps-verified-binary";
        let mut hasher = Sha256::new();
        hasher.update(payload);
        let hex: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
        let digest = format!("sha256:{hex}");

        assert!(verify_sha256_hex(payload, &digest).is_ok());
        assert!(matches!(
            verify_sha256_hex(b"tampered", &digest),
            Err(UpdateError::ChecksumMismatch { .. })
        ));
        assert!(matches!(
            verify_sha256_hex(payload, "md5:1234"),
            Err(UpdateError::MissingDigest)
        ));
    }

    #[test]
    fn safe_zip_extractor_extracts_valid_archive_and_blocks_zip_slip() {
        let mut good_buf = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut good_buf);
            let opts = zip::write::SimpleFileOptions::default();
            writer.start_file("BASSAPSLauncher.exe", opts).unwrap();
            writer.write_all(b"MZ-TEST").unwrap();
            writer.finish().unwrap();
        }
        let tmp = TempDir::new().unwrap();
        let files = extract_zip_safely(&good_buf.into_inner(), &tmp.path().join("ok")).unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0].ends_with("BASSAPSLauncher.exe"));

        let mut evil_buf = Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut evil_buf);
            let opts = zip::write::SimpleFileOptions::default();
            writer.start_file("../evil.exe", opts).unwrap();
            writer.write_all(b"bad").unwrap();
            writer.finish().unwrap();
        }
        assert!(extract_zip_safely(&evil_buf.into_inner(), &tmp.path().join("bad")).is_err());
    }

    #[tokio::test]
    async fn download_verified_asset_streams_and_validates_sha256() {
        let body = b"BASSAPS-LAUNCHER-TEST-ARCHIVE".to_vec();
        let mut hasher = Sha256::new();
        hasher.update(&body);
        let digest = format!(
            "sha256:{}",
            hasher
                .finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );

        let body_clone = body.clone();
        let app = Router::new().route(
            "/asset.zip",
            get(move || {
                let b = body_clone.clone();
                async move { b }
            }),
        );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let url = format!("http://{addr}/asset.zip");
        // Untrusted repo URL is rejected when require_primary_repo=true
        assert!(matches!(
            download_verified_asset(&url, &digest, true, None).await,
            Err(UpdateError::UntrustedUrl)
        ));

        // Verified download succeeds on local mock when repo guard disabled for test
        let downloaded = download_verified_asset(&url, &digest, false, None)
            .await
            .unwrap();
        assert_eq!(downloaded, body);

        server.abort();
    }
}
