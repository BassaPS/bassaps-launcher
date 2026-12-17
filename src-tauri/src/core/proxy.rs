//! Local HTTP/HTTPS MITM proxy, local CA management, and Windows system proxy lifecycle.
//!
//! Adapted from Grasscutters/Cultivation (`src-tauri/src/proxy.rs`), licensed under
//! the Apache License, Version 2.0 (https://github.com/Grasscutters/Cultivation).
//!
//! BASSAPS modifications:
//! - Migrated to hudsucker 0.25 / rcgen 0.14 / http 1.x / Tauri v2
//! - Restricted listener bind address strictly to 127.0.0.1 (with port 0 auto-selection)
//! - Tightened host matching to exact domain boundaries instead of substring matching
//! - Rewrites Host header alongside URI to match the target private server
//! - Added prior Windows proxy backup snapshot, WinInet refresh notification, and crash recovery
//! - Added explicit graceful shutdown channel and mockable OS backends for isolated testing

use crate::storage::config::validate_and_normalize_server_url;
use http::header::{HeaderName, HOST};
use http::{HeaderValue, Method, Request, Response, Uri};
use hudsucker::certificate_authority::RcgenAuthority;
use hudsucker::{Body, HttpContext, HttpHandler, Proxy, RequestOrResponse};
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose};
use serde::{Deserialize, Serialize};
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, RwLock};
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use url::Url;

pub const CA_COMMON_NAME: &str = "BASSAPS Launcher Local CA";
pub const CA_ORG_NAME: &str = "BASSAPS";
pub const LAUNCHER_TOKEN_HEADER: &str = "x-bassaps-launcher-token";

/// Target game domains redirected to the configured BASSAPS / M7H server.
/// Domain-boundary matching prevents accidental matches on lookalike hostnames.
const REDIRECT_DOMAINS: &[&str] = &[
    "starrails.com",
    "bhsr.com",
    "hoyoverse.com",
    "mihoyo.com",
];

#[derive(Debug, Error)]
pub enum ProxyError {
    #[error("invalid target server url: {0}")]
    InvalidTarget(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("certificate error: {0}")]
    Certificate(String),
    #[error("failed to bind local proxy on port {port}: {source}")]
    BindFailed {
        port: u16,
        #[source]
        source: std::io::Error,
    },
    #[error("system proxy error: {0}")]
    SystemProxy(String),
    #[error("proxy build error: {0}")]
    Build(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaStatus {
    pub cert_exists: bool,
    pub cert_path: String,
    pub installed_in_user_store: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SystemProxySnapshot {
    pub proxy_enable: u32,
    pub proxy_server: Option<String>,
    pub proxy_override: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemProxyStatus {
    pub proxy_enable: bool,
    pub proxy_server: Option<String>,
    pub backup_present: bool,
}

pub fn should_redirect_host(host: &str) -> bool {
    let lower = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    REDIRECT_DOMAINS
        .iter()
        .any(|domain| lower == *domain || lower.ends_with(&format!(".{domain}")))
}

pub fn is_redirect_target(uri: &Uri) -> bool {
    if let Some(host) = uri.host() {
        return should_redirect_host(host);
    }
    if let Some(authority) = uri.authority() {
        return should_redirect_host(authority.host());
    }
    false
}

pub fn rewrite_uri_for_target(original: &Uri, target_base: &str) -> Result<(Uri, String), ProxyError> {
    let normalized = validate_and_normalize_server_url(target_base)
        .map_err(|e| ProxyError::InvalidTarget(e.to_string()))?;
    let parsed_target =
        Url::parse(&normalized).map_err(|e| ProxyError::InvalidTarget(e.to_string()))?;
    let target_host = parsed_target
        .host_str()
        .ok_or_else(|| ProxyError::InvalidTarget("missing target host".into()))?;
    let host_header = match parsed_target.port() {
        Some(port) => format!("{target_host}:{port}"),
        None => target_host.to_string(),
    };

    let path_and_query = original
        .path_and_query()
        .map(|pq| pq.as_str())
        .unwrap_or("/");
    let joined = if path_and_query.starts_with('/') {
        format!("{normalized}{path_and_query}")
    } else {
        format!("{normalized}/{path_and_query}")
    };
    let rewritten =
        Uri::from_str(&joined).map_err(|e| ProxyError::InvalidTarget(e.to_string()))?;
    Ok((rewritten, host_header))
}

pub fn is_valid_launcher_token(token: &str) -> bool {
    let trimmed = token.trim();
    trimmed.len() == 64
        && trimmed
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub fn is_launcher_token_login_path(path: &str) -> bool {
    let normalized = path.trim_end_matches('/');
    normalized == "/account/ma-passport/api/appLoginByPassword"
        || normalized == "/account/ma-cn-passport/app/loginByPassword"
        || normalized.ends_with("/mdk/shield/api/login")
        || normalized.ends_with("/account/ma-passport/api/appLoginByPassword")
}

pub fn is_trusted_token_target(target_base: &str, allow_custom: bool) -> bool {
    let Ok(parsed) = Url::parse(target_base.trim()) else {
        return false;
    };
    let Some(host) = parsed.host_str().map(|h| h.to_ascii_lowercase()) else {
        return false;
    };
    if host == "bassaps.com"
        || host.ends_with(".bassaps.com")
        || host == "localhost"
        || host == "127.0.0.1"
        || host == "::1"
        || host == "[::1]"
    {
        return true;
    }
    allow_custom
}

#[derive(Clone)]
struct BassapsProxyHandler {
    target_base: Arc<RwLock<String>>,
    launcher_token: Arc<RwLock<Option<String>>>,
    allow_custom_token_target: Arc<RwLock<bool>>,
}

impl HttpHandler for BassapsProxyHandler {
    async fn handle_request(
        &mut self,
        _ctx: &HttpContext,
        mut req: Request<Body>,
    ) -> RequestOrResponse {
        if req.method() == Method::CONNECT {
            return req.into();
        }
        if is_redirect_target(req.uri()) {
            let target = self
                .target_base
                .read()
                .map(|g| g.clone())
                .unwrap_or_else(|_| crate::storage::config::DEFAULT_BASSAPS_SERVER_URL.to_string());
            let original_path = req.uri().path().to_string();
            let is_post = req.method() == Method::POST;

            if let Ok((new_uri, host_header)) = rewrite_uri_for_target(req.uri(), &target) {
                *req.uri_mut() = new_uri;
                if let Ok(val) = HeaderValue::from_str(&host_header) {
                    req.headers_mut().insert(HOST, val);
                }

                // Always strip any untrusted client-supplied launcher token header first.
                let token_header_name = HeaderName::from_static(LAUNCHER_TOKEN_HEADER);
                req.headers_mut().remove(&token_header_name);

                // Inject X-Bassaps-Launcher-Token strictly on redirected POST login endpoints
                // when targeting a trusted BASSAPS/loopback (or explicitly permitted custom) server.
                if is_post && is_launcher_token_login_path(&original_path) {
                    let allow_custom = self
                        .allow_custom_token_target
                        .read()
                        .map(|g| *g)
                        .unwrap_or(false);
                    if is_trusted_token_target(&target, allow_custom) {
                        if let Some(tok) = self
                            .launcher_token
                            .read()
                            .ok()
                            .and_then(|g| g.clone())
                            .filter(|t| is_valid_launcher_token(t))
                        {
                            if let Ok(val) = HeaderValue::from_str(tok.trim()) {
                                req.headers_mut().insert(token_header_name, val);
                            }
                        }
                    }
                }
            }
        }
        req.into()
    }

    async fn handle_response(
        &mut self,
        _ctx: &HttpContext,
        res: Response<Body>,
    ) -> Response<Body> {
        res
    }

    async fn should_intercept_connect(
        &mut self,
        _ctx: &HttpContext,
        req: &Request<Body>,
    ) -> bool {
        is_redirect_target(req.uri())
    }

    async fn should_intercept_tls(
        &mut self,
        _ctx: &HttpContext,
        client_hello: rustls::server::ClientHello<'_>,
    ) -> bool {
        client_hello
            .server_name()
            .map(should_redirect_host)
            .unwrap_or(false)
    }
}

pub fn ca_dir(base_dir: &Path) -> PathBuf {
    base_dir.join("ca")
}

pub fn ca_cert_path(base_dir: &Path) -> PathBuf {
    ca_dir(base_dir).join("cert.crt")
}

pub fn ca_key_path(base_dir: &Path) -> PathBuf {
    ca_dir(base_dir).join("private.key")
}

pub fn ensure_ca_files(base_dir: &Path) -> Result<(PathBuf, PathBuf), ProxyError> {
    let dir = ca_dir(base_dir);
    fs::create_dir_all(&dir)?;
    let cert_path = ca_cert_path(base_dir);
    let key_path = ca_key_path(base_dir);

    if cert_path.exists() && key_path.exists() {
        // Validate existing files can still be parsed by rcgen.
        if load_issuer(&cert_path, &key_path).is_ok() {
            return Ok((cert_path, key_path));
        }
        tracing::warn!("Existing CA files failed validation; regenerating local CA.");
    }

    regenerate_ca_files(base_dir)
}

pub fn regenerate_ca_files(base_dir: &Path) -> Result<(PathBuf, PathBuf), ProxyError> {
    let dir = ca_dir(base_dir);
    fs::create_dir_all(&dir)?;
    let cert_path = ca_cert_path(base_dir);
    let key_path = ca_key_path(base_dir);

    let mut params = CertificateParams::default();
    params
        .distinguished_name
        .push(DnType::CommonName, CA_COMMON_NAME);
    params
        .distinguished_name
        .push(DnType::OrganizationName, CA_ORG_NAME);
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
    ];

    let key_pair = KeyPair::generate().map_err(|e| ProxyError::Certificate(e.to_string()))?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| ProxyError::Certificate(e.to_string()))?;

    fs::write(&cert_path, cert.pem())?;
    fs::write(&key_path, key_pair.serialize_pem())?;

    Ok((cert_path, key_path))
}

fn load_issuer(cert_path: &Path, key_path: &Path) -> Result<Issuer<'static, KeyPair>, ProxyError> {
    let cert_pem = fs::read_to_string(cert_path)?;
    let key_pem = fs::read_to_string(key_path)?;
    let key_pair = KeyPair::from_pem(&key_pem).map_err(|e| ProxyError::Certificate(e.to_string()))?;
    Issuer::from_ca_cert_pem(&cert_pem, key_pair)
        .map_err(|e| ProxyError::Certificate(e.to_string()))
}

pub fn is_ca_installed_in_user_store() -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        Command::new("certutil")
            .args(["-user", "-verifystore", "Root", CA_COMMON_NAME])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|out| out.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

pub fn install_ca_in_user_store(cert_path: &Path) -> Result<(), ProxyError> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        const CREATE_NO_WINDOW: u32 = 0x08000000;

        let cert_str = cert_path
            .to_str()
            .ok_or_else(|| ProxyError::Certificate("invalid certificate path".into()))?;
        let output = Command::new("certutil")
            .args(["-user", "-addstore", "Root", cert_str])
            .creation_flags(CREATE_NO_WINDOW)
            .output()?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            return Err(ProxyError::Certificate(format!(
                "certutil exited with {}: {} {}",
                output.status,
                stdout.trim(),
                stderr.trim()
            )));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = cert_path;
        Ok(())
    }
}

pub trait CaStoreBackend: Send + Sync {
    fn is_installed(&self) -> bool;
    fn install(&self, cert_path: &Path) -> Result<(), ProxyError>;
}

#[derive(Default)]
pub struct WindowsCaStoreBackend;

impl CaStoreBackend for WindowsCaStoreBackend {
    fn is_installed(&self) -> bool {
        is_ca_installed_in_user_store()
    }

    fn install(&self, cert_path: &Path) -> Result<(), ProxyError> {
        install_ca_in_user_store(cert_path)
    }
}

pub fn get_ca_status(base_dir: &Path) -> CaStatus {
    let cert_path = ca_cert_path(base_dir);
    let cert_exists = cert_path.exists() && ca_key_path(base_dir).exists();
    CaStatus {
        cert_exists,
        cert_path: cert_path.to_string_lossy().to_string(),
        installed_in_user_store: cert_exists && is_ca_installed_in_user_store(),
    }
}

pub fn proxy_backup_path(base_dir: &Path) -> PathBuf {
    base_dir.join("proxy-backup.json")
}

pub trait SystemProxyBackend: Send + Sync {
    fn read_current(&self) -> Result<SystemProxySnapshot, ProxyError>;
    fn apply(&self, snapshot: &SystemProxySnapshot) -> Result<(), ProxyError>;
}

#[derive(Default)]
pub struct WindowsSystemProxyBackend;

#[cfg(windows)]
impl SystemProxyBackend for WindowsSystemProxyBackend {
    fn read_current(&self) -> Result<SystemProxySnapshot, ProxyError> {
        use winreg::enums::{HKEY_CURRENT_USER, KEY_READ};
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Internet Settings",
                KEY_READ,
            )
            .map_err(|e| ProxyError::SystemProxy(format!("open Internet Settings: {e}")))?;

        let proxy_enable: u32 = key.get_value("ProxyEnable").unwrap_or(0);
        let proxy_server: Option<String> = key.get_value("ProxyServer").ok();
        let proxy_override: Option<String> = key.get_value("ProxyOverride").ok();

        Ok(SystemProxySnapshot {
            proxy_enable,
            proxy_server,
            proxy_override,
        })
    }

    fn apply(&self, snapshot: &SystemProxySnapshot) -> Result<(), ProxyError> {
        use std::ptr;
        use windows_sys::Win32::Networking::WinInet::{
            InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
        };
        use winreg::enums::{HKEY_CURRENT_USER, KEY_WRITE};
        use winreg::RegKey;

        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        let key = hkcu
            .open_subkey_with_flags(
                r"Software\Microsoft\Windows\CurrentVersion\Internet Settings",
                KEY_WRITE,
            )
            .map_err(|e| ProxyError::SystemProxy(format!("open Internet Settings for write: {e}")))?;

        key.set_value("ProxyEnable", &snapshot.proxy_enable)
            .map_err(|e| ProxyError::SystemProxy(format!("set ProxyEnable: {e}")))?;

        match &snapshot.proxy_server {
            Some(val) => key
                .set_value("ProxyServer", val)
                .map_err(|e| ProxyError::SystemProxy(format!("set ProxyServer: {e}")))?,
            None => {
                let _ = key.delete_value("ProxyServer");
            }
        }

        match &snapshot.proxy_override {
            Some(val) => key
                .set_value("ProxyOverride", val)
                .map_err(|e| ProxyError::SystemProxy(format!("set ProxyOverride: {e}")))?,
            None => {
                let _ = key.delete_value("ProxyOverride");
            }
        }

        // Notify WinInet immediately so newly launched and active Windows clients pick up changes.
        unsafe {
            InternetSetOptionW(ptr::null_mut(), INTERNET_OPTION_SETTINGS_CHANGED, ptr::null_mut(), 0);
            InternetSetOptionW(ptr::null_mut(), INTERNET_OPTION_REFRESH, ptr::null_mut(), 0);
        }

        Ok(())
    }
}

#[cfg(not(windows))]
impl SystemProxyBackend for WindowsSystemProxyBackend {
    fn read_current(&self) -> Result<SystemProxySnapshot, ProxyError> {
        Ok(SystemProxySnapshot {
            proxy_enable: 0,
            proxy_server: None,
            proxy_override: None,
        })
    }

    fn apply(&self, _snapshot: &SystemProxySnapshot) -> Result<(), ProxyError> {
        Ok(())
    }
}

pub fn enable_system_proxy_with_backup(
    base_dir: &Path,
    backend: &dyn SystemProxyBackend,
    port: u16,
) -> Result<(), ProxyError> {
    fs::create_dir_all(base_dir)?;
    let backup_path = proxy_backup_path(base_dir);
    if !backup_path.exists() {
        let previous = backend.read_current()?;
        let data = serde_json::to_vec_pretty(&previous)
            .map_err(|e| ProxyError::SystemProxy(e.to_string()))?;
        fs::write(&backup_path, data)?;
    }

    let next = SystemProxySnapshot {
        proxy_enable: 1,
        proxy_server: Some(format!("http=127.0.0.1:{port};https=127.0.0.1:{port}")),
        proxy_override: Some("localhost;127.0.0.1;<local>".to_string()),
    };
    backend.apply(&next)
}

pub fn restore_system_proxy_from_backup(
    base_dir: &Path,
    backend: &dyn SystemProxyBackend,
) -> Result<bool, ProxyError> {
    let backup_path = proxy_backup_path(base_dir);
    if backup_path.exists() {
        let raw = fs::read_to_string(&backup_path)?;
        let snapshot = serde_json::from_str::<SystemProxySnapshot>(&raw).unwrap_or(
            SystemProxySnapshot {
                proxy_enable: 0,
                proxy_server: None,
                proxy_override: None,
            },
        );
        backend.apply(&snapshot)?;
        let _ = fs::remove_file(&backup_path);
        return Ok(true);
    }

    // Fallback: ensure ProxyEnable is disabled without wiping custom ProxyServer unless ours.
    let current = backend.read_current()?;
    if current.proxy_enable == 1 {
        let is_loopback = current
            .proxy_server
            .as_deref()
            .map(|s| s.contains("127.0.0.1:"))
            .unwrap_or(false);
        let restored = SystemProxySnapshot {
            proxy_enable: 0,
            proxy_server: if is_loopback {
                None
            } else {
                current.proxy_server
            },
            proxy_override: current.proxy_override,
        };
        backend.apply(&restored)?;
        return Ok(true);
    }
    Ok(false)
}

pub fn recover_stale_proxy_if_needed(
    base_dir: &Path,
    backend: &dyn SystemProxyBackend,
) -> Result<bool, ProxyError> {
    if proxy_backup_path(base_dir).exists() {
        tracing::warn!("Detected leftover proxy backup from prior session; restoring Windows proxy.");
        return restore_system_proxy_from_backup(base_dir, backend);
    }
    Ok(false)
}

pub fn inspect_system_proxy(
    base_dir: &Path,
    backend: &dyn SystemProxyBackend,
) -> Result<SystemProxyStatus, ProxyError> {
    let current = backend.read_current()?;
    Ok(SystemProxyStatus {
        proxy_enable: current.proxy_enable != 0,
        proxy_server: current.proxy_server,
        backup_present: proxy_backup_path(base_dir).exists(),
    })
}

pub struct RunningProxy {
    pub bound_port: u16,
    target_base: Arc<RwLock<String>>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

impl RunningProxy {
    pub fn update_target(&self, new_target: &str) -> Result<(), ProxyError> {
        let normalized = validate_and_normalize_server_url(new_target)
            .map_err(|e| ProxyError::InvalidTarget(e.to_string()))?;
        if let Ok(mut guard) = self.target_base.write() {
            *guard = normalized;
        }
        Ok(())
    }

    pub async fn stop(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.task.take() {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(3), handle).await;
        }
    }
}

pub async fn start_proxy_server(
    base_dir: &Path,
    requested_port: u16,
    target_base: &str,
    launcher_token: Arc<RwLock<Option<String>>>,
    allow_custom_token_target: Arc<RwLock<bool>>,
) -> Result<RunningProxy, ProxyError> {
    let normalized = validate_and_normalize_server_url(target_base)
        .map_err(|e| ProxyError::InvalidTarget(e.to_string()))?;
    let (cert_path, key_path) = ensure_ca_files(base_dir)?;
    let issuer = load_issuer(&cert_path, &key_path)?;

    let crypto_provider = rustls::crypto::aws_lc_rs::default_provider();
    let authority = RcgenAuthority::new(issuer, 1_000, crypto_provider.clone());

    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], requested_port)))
        .await
        .map_err(|source| ProxyError::BindFailed {
            port: requested_port,
            source,
        })?;
    let bound_port = listener.local_addr()?.port();

    let target_arc = Arc::new(RwLock::new(normalized));
    let handler = BassapsProxyHandler {
        target_base: Arc::clone(&target_arc),
        launcher_token,
        allow_custom_token_target,
    };

    let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
    let proxy = Proxy::builder()
        .with_listener(listener)
        .with_ca(authority)
        .with_rustls_connector(crypto_provider)
        .with_http_handler(handler)
        .with_graceful_shutdown(async move {
            let _ = shutdown_rx.await;
        })
        .build()
        .map_err(|e| ProxyError::Build(e.to_string()))?;

    let task = tokio::spawn(async move {
        if let Err(err) = proxy.start().await {
            tracing::error!("Local proxy exited with error: {}", err);
        }
    });

    Ok(RunningProxy {
        bound_port,
        target_base: target_arc,
        shutdown_tx: Some(shutdown_tx),
        task: Some(task),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{routing::get, Router};
    use std::sync::Mutex;
    use tempfile::tempdir;

    struct MockProxyBackend {
        state: Mutex<SystemProxySnapshot>,
    }

    impl MockProxyBackend {
        fn new(initial: SystemProxySnapshot) -> Self {
            Self {
                state: Mutex::new(initial),
            }
        }
        fn current(&self) -> SystemProxySnapshot {
            self.state.lock().unwrap().clone()
        }
    }

    impl SystemProxyBackend for MockProxyBackend {
        fn read_current(&self) -> Result<SystemProxySnapshot, ProxyError> {
            Ok(self.state.lock().unwrap().clone())
        }
        fn apply(&self, snapshot: &SystemProxySnapshot) -> Result<(), ProxyError> {
            *self.state.lock().unwrap() = snapshot.clone();
            Ok(())
        }
    }

    #[test]
    fn host_matching_respects_domain_boundaries() {
        assert!(should_redirect_host("starrails.com"));
        assert!(should_redirect_host("global-dispatch.starrails.com"));
        assert!(should_redirect_host("api-os-takumi.hoyoverse.com"));
        assert!(should_redirect_host("hk4e-sdk.mihoyo.com"));
        assert!(should_redirect_host("prod-official-asia.bhsr.com"));

        assert!(!should_redirect_host("evil-starrails.com"));
        assert!(!should_redirect_host("starrails.com.attacker.example"));
        assert!(!should_redirect_host("bassaps.com"));
        assert!(!should_redirect_host("github.com"));
    }

    #[test]
    fn rewrites_target_uri_and_host_header() {
        let orig = Uri::from_str(
            "https://prod-official-asia.bhsr.com/query_dispatch?version=OSPRODWin2.7.0&language_type=3",
        )
        .unwrap();
        let (rewritten, host) =
            rewrite_uri_for_target(&orig, "http://hsr.bassaps.com:21000/").unwrap();
        assert_eq!(
            rewritten.to_string(),
            "http://hsr.bassaps.com:21000/query_dispatch?version=OSPRODWin2.7.0&language_type=3"
        );
        assert_eq!(host, "hsr.bassaps.com:21000");
    }

    #[test]
    fn system_proxy_backup_and_restore_preserves_prior_state() {
        let dir = tempdir().unwrap();
        let initial = SystemProxySnapshot {
            proxy_enable: 0,
            proxy_server: Some("corp-proxy.local:3128".to_string()),
            proxy_override: Some("*.corp.local".to_string()),
        };
        let backend = MockProxyBackend::new(initial.clone());

        enable_system_proxy_with_backup(dir.path(), &backend, 8080).unwrap();
        assert_eq!(backend.current().proxy_enable, 1);
        assert_eq!(
            backend.current().proxy_server.as_deref(),
            Some("http=127.0.0.1:8080;https=127.0.0.1:8080")
        );
        assert!(proxy_backup_path(dir.path()).exists());

        // Crash recovery restores the exact pre-existing snapshot.
        let recovered = recover_stale_proxy_if_needed(dir.path(), &backend).unwrap();
        assert!(recovered);
        assert_eq!(backend.current(), initial);
        assert!(!proxy_backup_path(dir.path()).exists());
    }

    #[tokio::test]
    async fn local_mitm_proxy_redirects_http_game_domain_and_injects_launcher_token_only_on_login_posts() {
        use axum::http::HeaderMap;
        use axum::routing::post;

        let dir = tempdir().unwrap();
        let valid_token = "a".repeat(64);
        let expected_tok_for_app = valid_token.clone();
        let expected_tok_for_shield = valid_token.clone();

        let mock_app = Router::new()
            .route(
                "/query_dispatch",
                get(|headers: HeaderMap| async move {
                    if headers.contains_key(LAUNCHER_TOKEN_HEADER) {
                        "leaked-token"
                    } else {
                        "bassaps-dispatch-ok"
                    }
                }),
            )
            .route(
                "/sdk/dataUpload",
                post(|headers: HeaderMap| async move {
                    if headers.contains_key(LAUNCHER_TOKEN_HEADER) {
                        "leaked-token"
                    } else {
                        "upload-ok-no-token"
                    }
                }),
            )
            .route(
                "/hkrpg_global/account/ma-passport/api/appLoginByPassword",
                post(move |headers: HeaderMap| {
                    let expected = expected_tok_for_app.clone();
                    async move {
                        let got = headers
                            .get(LAUNCHER_TOKEN_HEADER)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("");
                        if got == expected {
                            "app-login-token-ok"
                        } else {
                            "missing-token"
                        }
                    }
                }),
            )
            .route(
                "/hkrpg_global/mdk/shield/api/login",
                post(move |headers: HeaderMap| {
                    let expected = expected_tok_for_shield.clone();
                    async move {
                        let got = headers
                            .get(LAUNCHER_TOKEN_HEADER)
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or("");
                        if got == expected {
                            "shield-login-token-ok"
                        } else {
                            "missing-token"
                        }
                    }
                }),
            );

        let target_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target_port = target_listener.local_addr().unwrap().port();
        let target_handle = tokio::spawn(async move {
            axum::serve(target_listener, mock_app).await.unwrap();
        });

        let target_url = format!("http://127.0.0.1:{target_port}");
        let shared_token = Arc::new(RwLock::new(Some(valid_token)));
        let allow_custom = Arc::new(RwLock::new(false));
        let proxy = start_proxy_server(dir.path(), 0, &target_url, shared_token, allow_custom)
            .await
            .unwrap();
        assert!(proxy.bound_port > 0);
        assert!(ca_cert_path(dir.path()).exists());

        let client = reqwest::Client::builder()
            .proxy(reqwest::Proxy::http(format!("http://127.0.0.1:{}", proxy.bound_port)).unwrap())
            .build()
            .unwrap();

        // 1. GET /query_dispatch must NOT receive X-Bassaps-Launcher-Token
        let dispatch_resp = client
            .get("http://prod-official-asia.bhsr.com/query_dispatch")
            .send()
            .await
            .unwrap();
        assert_eq!(dispatch_resp.text().await.unwrap(), "bassaps-dispatch-ok");

        // 2. POST /sdk/dataUpload must NOT receive X-Bassaps-Launcher-Token
        let upload_resp = client
            .post("http://hkrpg-log-upload-os.hoyoverse.com/sdk/dataUpload")
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(upload_resp.text().await.unwrap(), "upload-ok-no-token");

        // 3. POST appLoginByPassword MUST receive X-Bassaps-Launcher-Token
        let app_login = client
            .post("http://hkrpg-sdk-os-static.hoyoverse.com/hkrpg_global/account/ma-passport/api/appLoginByPassword")
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(app_login.text().await.unwrap(), "app-login-token-ok");

        // 4. POST mdk/shield/api/login MUST receive X-Bassaps-Launcher-Token
        let shield_login = client
            .post("http://hkrpg-sdk-os-static.hoyoverse.com/hkrpg_global/mdk/shield/api/login")
            .body("{}")
            .send()
            .await
            .unwrap();
        assert_eq!(shield_login.text().await.unwrap(), "shield-login-token-ok");

        proxy.stop().await;
        target_handle.abort();
    }

    #[test]
    fn trusted_token_target_guards_external_custom_hosts() {
        assert!(is_trusted_token_target("http://hsr.bassaps.com:21000", false));
        assert!(is_trusted_token_target("http://127.0.0.1:21000", false));
        assert!(is_trusted_token_target("http://localhost:443", false));
        assert!(!is_trusted_token_target("http://evil.example:21000", false));
        assert!(is_trusted_token_target("http://custom.server.example:21000", true));
    }
}
