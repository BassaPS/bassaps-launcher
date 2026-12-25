use thiserror::Error;
use url::Url;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LinkPolicyError {
    #[error("invalid url")]
    InvalidUrl,
    #[error("url scheme is not permitted")]
    DisallowedScheme,
    #[error("url host or path is not permitted")]
    DisallowedTarget,
    #[error("failed to open url in browser: {0}")]
    OpenFailed(String),
}

const ALLOWED_BASSAPS_HOSTS: &[&str] = &[
    "bassaps.com",
    "register.bassaps.com",
    "download.bassaps.com",
    "docs.bassaps.com",
    "status.bassaps.com",
    "srtools.bassaps.com",
];

const ALLOWED_OFFICIAL_NEWS_HOSTS: &[&str] = &[
    "hsr.hoyoverse.com",
    "www.hoyoverse.com",
    "hoyolab.com",
    "www.hoyolab.com",
    "act.hoyoverse.com",
];

const ALLOWED_TOOL_URLS: &[&str] = &[
    "https://srtools.punklorde.org/",
    "https://srtools.neonteam.dev/",
    "https://srtools.pages.dev/",
    "https://sranalysis.neonteam.dev/",
];

const ALLOWED_COMMUNITY_URLS: &[&str] = &["https://discord.gg/qzV75FbKe"];

pub fn validate_external_web_url(raw: &str) -> Result<String, LinkPolicyError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.chars().any(|c| c.is_control()) {
        return Err(LinkPolicyError::InvalidUrl);
    }
    let parsed = Url::parse(trimmed).map_err(|_| LinkPolicyError::InvalidUrl)?;
    if parsed.scheme() != "https" {
        return Err(LinkPolicyError::DisallowedScheme);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.port().is_some() {
        return Err(LinkPolicyError::DisallowedTarget);
    }
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return Err(LinkPolicyError::InvalidUrl);
    };

    if ALLOWED_BASSAPS_HOSTS.contains(&host.as_str()) {
        return Ok(parsed.to_string());
    }

    if host == "github.com" {
        let lower = parsed.path().to_ascii_lowercase();
        if lower == "/bassaps/bassaps-launcher"
            || lower.starts_with("/bassaps/bassaps-launcher/")
            || lower == "/bassaps/launcher"
            || lower.starts_with("/bassaps/launcher/")
            || lower == "/bassaps/lunarcore-open"
            || lower.starts_with("/bassaps/lunarcore-open/")
            || lower == "/grasscutters/cultivation"
            || lower.starts_with("/grasscutters/cultivation/")
        {
            return Ok(parsed.to_string());
        }
        return Err(LinkPolicyError::DisallowedTarget);
    }

    if ALLOWED_COMMUNITY_URLS.contains(&parsed.as_str()) {
        return Ok(parsed.to_string());
    }

    if ALLOWED_TOOL_URLS
        .iter()
        .any(|prefix| parsed.as_str() == *prefix || parsed.as_str().starts_with(prefix))
    {
        return Ok(parsed.to_string());
    }

    Err(LinkPolicyError::DisallowedTarget)
}

pub fn validate_news_article_url(source: &str, raw: &str) -> Result<String, LinkPolicyError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.chars().any(|c| c.is_control()) {
        return Err(LinkPolicyError::InvalidUrl);
    }
    let parsed = Url::parse(trimmed).map_err(|_| LinkPolicyError::InvalidUrl)?;
    if parsed.scheme() != "https" {
        return Err(LinkPolicyError::DisallowedScheme);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.port().is_some() {
        return Err(LinkPolicyError::DisallowedTarget);
    }
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return Err(LinkPolicyError::InvalidUrl);
    };

    match source {
        "bassaps" => {
            if host == "register.bassaps.com" && parsed.path().starts_with("/announcements") {
                return Ok(parsed.to_string());
            }
            if host == "bassaps.com" && parsed.path().starts_with("/news") {
                return Ok(parsed.to_string());
            }
            Err(LinkPolicyError::DisallowedTarget)
        }
        "official" => {
            if ALLOWED_OFFICIAL_NEWS_HOSTS.contains(&host.as_str()) {
                return Ok(parsed.to_string());
            }
            Err(LinkPolicyError::DisallowedTarget)
        }
        _ => Err(LinkPolicyError::DisallowedTarget),
    }
}

pub fn validate_news_image_url(source: &str, raw: &str) -> Result<String, LinkPolicyError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 || trimmed.chars().any(|c| c.is_control()) {
        return Err(LinkPolicyError::InvalidUrl);
    }
    let parsed = Url::parse(trimmed).map_err(|_| LinkPolicyError::InvalidUrl)?;
    if parsed.scheme() != "https" {
        return Err(LinkPolicyError::DisallowedScheme);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() || parsed.port().is_some() {
        return Err(LinkPolicyError::DisallowedTarget);
    }
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return Err(LinkPolicyError::InvalidUrl);
    };

    match source {
        "bassaps" => {
            if host == "register.bassaps.com" && parsed.path().starts_with("/api/files/") {
                Ok(parsed.to_string())
            } else {
                Err(LinkPolicyError::DisallowedTarget)
            }
        }
        "official" => {
            if host.ends_with(".hoyoverse.com")
                || host.ends_with(".hoyolab.com")
                || host == "fastcdn.hoyoverse.com"
                || host == "launcher-webstatic.hoyoverse.com"
            {
                Ok(parsed.to_string())
            } else {
                Err(LinkPolicyError::DisallowedTarget)
            }
        }
        _ => Err(LinkPolicyError::DisallowedTarget),
    }
}

pub fn validate_device_verification_url(raw: &str) -> Result<String, LinkPolicyError> {
    let parsed = Url::parse(raw.trim()).map_err(|_| LinkPolicyError::InvalidUrl)?;
    if parsed.scheme() != "https"
        || parsed.host_str() != Some("register.bassaps.com")
        || parsed.port().is_some()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.path() != "/login"
    {
        return Err(LinkPolicyError::DisallowedTarget);
    }
    Ok(parsed.to_string())
}

pub fn open_validated_url(validated_url: &str) -> Result<(), LinkPolicyError> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::mem::{size_of, zeroed};
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::{ShellExecuteExW, SHELLEXECUTEINFOW};

        let op: Vec<u16> = OsStr::new("open").encode_wide().chain(Some(0)).collect();
        let target: Vec<u16> = OsStr::new(validated_url)
            .encode_wide()
            .chain(Some(0))
            .collect();

        let mut info: SHELLEXECUTEINFOW = unsafe { zeroed() };
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.lpVerb = op.as_ptr();
        info.lpFile = target.as_ptr();
        info.nShow = 1; // SW_SHOWNORMAL

        let ok = unsafe { ShellExecuteExW(&mut info) };
        if ok == 0 {
            return Err(LinkPolicyError::OpenFailed(
                "ShellExecuteExW returned 0".to_string(),
            ));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = validated_url;
        Err(LinkPolicyError::OpenFailed(
            "unsupported platform".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allows_known_bassaps_and_repo_urls() {
        assert!(validate_external_web_url("https://bassaps.com/news").is_ok());
        assert!(validate_external_web_url("https://docs.bassaps.com/guide/getting-started").is_ok());
        assert!(validate_external_web_url("https://srtools.bassaps.com/").is_ok());
        assert!(validate_external_web_url("https://github.com/BassaPS/bassaps-launcher/releases").is_ok());
        assert!(validate_external_web_url("https://github.com/BassaPS/launcher/releases").is_ok());
        assert!(validate_external_web_url("https://srtools.punklorde.org/").is_ok());
        assert!(validate_external_web_url("https://srtools.punklorde.org").is_ok());
        assert!(validate_external_web_url("https://github.com/Grasscutters/Cultivation").is_ok());
        assert!(validate_external_web_url("https://discord.gg/qzV75FbKe").is_ok());
    }

    #[test]
    fn rejects_unsafe_or_unknown_urls() {
        assert!(validate_external_web_url("http://bassaps.com/").is_err());
        assert!(validate_external_web_url("file:///C:/Windows/System32/calc.exe").is_err());
        assert!(validate_external_web_url("javascript:alert(1)").is_err());
        assert!(validate_external_web_url("https://evil.example/phish").is_err());
        assert!(validate_external_web_url("https://github.com/someone/else").is_err());
        assert!(validate_external_web_url("https://user@bassaps.com/").is_err());
    }

    #[test]
    fn validates_news_and_device_urls_by_source() {
        assert!(validate_news_article_url(
            "bassaps",
            "https://register.bassaps.com/announcements#1234"
        )
        .is_ok());
        assert!(validate_news_article_url("bassaps", "https://hsr.hoyoverse.com/news").is_err());
        assert!(validate_news_article_url("official", "https://hsr.hoyoverse.com/ja-jp/news").is_ok());
        assert!(validate_news_image_url(
            "bassaps",
            "https://register.bassaps.com/api/files/abc-123"
        )
        .is_ok());
        assert!(validate_news_image_url("bassaps", "https://evil.example/a.png").is_err());
        assert!(validate_device_verification_url(
            "https://register.bassaps.com/login?user_code=ABCDEF123456"
        )
        .is_ok());
        assert!(validate_device_verification_url("https://evil.example/login").is_err());
    }
}
