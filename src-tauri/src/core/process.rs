//! Game process launcher, lifecycle state machine, and automatic proxy cleanup.
//!
//! Process watcher design inspired by Grasscutters/Cultivation (Apache-2.0), rewritten
//! cleanly around an explicit state machine with deterministic rollback and cleanup.

use crate::core::admin::{spawn_elevated_executable, ElevatedProcessHandle};
use crate::core::proxy::{
    enable_system_proxy_with_backup, ensure_ca_files, restore_system_proxy_from_backup,
    start_proxy_server, CaStoreBackend, RunningProxy, SystemProxyBackend, WindowsCaStoreBackend,
    WindowsSystemProxyBackend,
};
use crate::storage::config::LauncherConfig;
use crate::storage::vault::load_secret;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, RwLock as StdRwLock};
use thiserror::Error;
use tokio::sync::{oneshot, Mutex};
use tokio::task::JoinHandle;

#[derive(Debug, Error)]
pub enum LaunchError {
    #[error("game executable path is not configured")]
    GamePathNotSet,
    #[error("game executable does not exist: {0}")]
    GameExecutableMissing(String),
    #[error("game path must point to a Windows .exe file")]
    InvalidExecutablePath,
    #[error("a session is already active")]
    AlreadyRunning,
    #[error("proxy error: {0}")]
    Proxy(#[from] crate::core::proxy::ProxyError),
    #[error("failed to spawn game process: {0}")]
    SpawnFailed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LaunchPhase {
    Idle,
    Preparing,
    ProxyOnly,
    GameRunning,
    CleaningUp,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchStateSnapshot {
    pub phase: LaunchPhase,
    pub proxy_port: Option<u16>,
    pub target_url: Option<String>,
    pub game_pid: Option<u32>,
    pub message: String,
    pub error: Option<String>,
    pub updated_at: String,
}

impl Default for LaunchStateSnapshot {
    fn default() -> Self {
        Self {
            phase: LaunchPhase::Idle,
            proxy_port: None,
            target_url: None,
            game_pid: None,
            message: "Ready".to_string(),
            error: None,
            updated_at: Utc::now().to_rfc3339(),
        }
    }
}

pub type StateEmitter = Arc<dyn Fn(&LaunchStateSnapshot) + Send + Sync>;

struct ActiveSession {
    proxy: Option<RunningProxy>,
    stop_watcher_tx: Option<oneshot::Sender<()>>,
    watcher_task: Option<JoinHandle<()>>,
}

pub struct SessionManager {
    base_dir: PathBuf,
    backend: Arc<dyn SystemProxyBackend>,
    ca_backend: Arc<dyn CaStoreBackend>,
    shared_launcher_token: Arc<StdRwLock<Option<String>>>,
    allow_custom_token_target: Arc<StdRwLock<bool>>,
    state: Arc<Mutex<LaunchStateSnapshot>>,
    active: Arc<Mutex<Option<ActiveSession>>>,
    emitter: Arc<Mutex<Option<StateEmitter>>>,
}

impl SessionManager {
    pub fn new(base_dir: PathBuf) -> Self {
        Self::with_backends(
            base_dir,
            Arc::new(WindowsSystemProxyBackend),
            Arc::new(WindowsCaStoreBackend),
        )
    }

    pub fn with_backends(
        base_dir: PathBuf,
        backend: Arc<dyn SystemProxyBackend>,
        ca_backend: Arc<dyn CaStoreBackend>,
    ) -> Self {
        let initial_token = load_secret(&base_dir).ok().flatten();
        Self {
            base_dir,
            backend,
            ca_backend,
            shared_launcher_token: Arc::new(StdRwLock::new(initial_token)),
            allow_custom_token_target: Arc::new(StdRwLock::new(false)),
            state: Arc::new(Mutex::new(LaunchStateSnapshot::default())),
            active: Arc::new(Mutex::new(None)),
            emitter: Arc::new(Mutex::new(None)),
        }
    }

    pub fn sync_launcher_token_from_vault(&self) {
        let token = load_secret(&self.base_dir).ok().flatten();
        if let Ok(mut guard) = self.shared_launcher_token.write() {
            *guard = token;
        }
    }

    pub fn set_allow_custom_token_target(&self, allow: bool) {
        if let Ok(mut guard) = self.allow_custom_token_target.write() {
            *guard = allow;
        }
    }

    pub async fn set_emitter(&self, emitter: StateEmitter) {
        *self.emitter.lock().await = Some(emitter);
    }

    pub async fn snapshot(&self) -> LaunchStateSnapshot {
        self.state.lock().await.clone()
    }

    async fn publish_state(&self, next: LaunchStateSnapshot) {
        *self.state.lock().await = next.clone();
        if let Some(emit) = self.emitter.lock().await.clone() {
            emit(&next);
        }
    }

    pub fn validate_game_executable(path: &str) -> Result<PathBuf, LaunchError> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err(LaunchError::GamePathNotSet);
        }
        let pb = PathBuf::from(trimmed);
        if !pb.exists() || !pb.is_file() {
            return Err(LaunchError::GameExecutableMissing(trimmed.to_string()));
        }
        let is_exe = pb
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);
        if !is_exe {
            return Err(LaunchError::InvalidExecutablePath);
        }
        Ok(pb)
    }

    pub async fn start_game(
        self: &Arc<Self>,
        config: &LauncherConfig,
    ) -> Result<LaunchStateSnapshot, LaunchError> {
        {
            let active = self.active.lock().await;
            if active.is_some() {
                return Err(LaunchError::AlreadyRunning);
            }
        }

        let exe_path = match config.game_exe_path.as_deref() {
            Some(p) => Self::validate_game_executable(p)?,
            None => return Err(LaunchError::GamePathNotSet),
        };
        let target_url = config.resolve_server_base_url();

        self.publish_state(LaunchStateSnapshot {
            phase: LaunchPhase::Preparing,
            proxy_port: None,
            target_url: Some(target_url.clone()),
            game_pid: None,
            message: "Preparing local CA and proxy...".to_string(),
            error: None,
            updated_at: Utc::now().to_rfc3339(),
        })
        .await;

        // Ensure CA files exist and attempt user root store registration if missing.
        let (cert_path, _) = match ensure_ca_files(&self.base_dir) {
            Ok(paths) => paths,
            Err(err) => {
                self.publish_failure(&target_url, &err.to_string()).await;
                return Err(err.into());
            }
        };
        if !self.ca_backend.is_installed() {
            if let Err(err) = self.ca_backend.install(&cert_path) {
                tracing::warn!(
                    "User root CA installation did not complete automatically: {}",
                    err
                );
            }
        }

        self.sync_launcher_token_from_vault();
        self.set_allow_custom_token_target(config.send_launcher_token_to_custom_server);

        let proxy = match start_proxy_server(
            &self.base_dir,
            config.proxy_port,
            &target_url,
            Arc::clone(&self.shared_launcher_token),
            Arc::clone(&self.allow_custom_token_target),
        )
        .await
        {
            Ok(p) => p,
            Err(err) => {
                self.publish_failure(&target_url, &err.to_string()).await;
                return Err(err.into());
            }
        };
        let bound_port = proxy.bound_port;

        if let Err(err) =
            enable_system_proxy_with_backup(&self.base_dir, self.backend.as_ref(), bound_port)
        {
            proxy.stop().await;
            self.publish_failure(&target_url, &err.to_string()).await;
            return Err(err.into());
        }

        // Launch the game executable in its own working directory.
        // If Windows returns OS error 740 (ERROR_ELEVATION_REQUIRED), automatically elevate via ShellExecuteExW("runas").
        let mut cmd = Command::new(&exe_path);
        if let Some(parent) = exe_path.parent() {
            cmd.current_dir(parent);
        }

        enum ManagedChild {
            Direct(std::process::Child),
            Elevated(ElevatedProcessHandle),
        }

        impl ManagedChild {
            fn pid(&self) -> u32 {
                match self {
                    Self::Direct(c) => c.id(),
                    Self::Elevated(h) => h.pid(),
                }
            }
            fn has_exited(&mut self) -> Result<bool, std::io::Error> {
                match self {
                    Self::Direct(c) => Ok(c.try_wait()?.is_some()),
                    Self::Elevated(h) => Ok(h.has_exited()),
                }
            }
        }

        let mut child = match cmd.spawn() {
            Ok(c) => ManagedChild::Direct(c),
            Err(err) if err.raw_os_error() == Some(740) => {
                match spawn_elevated_executable(&exe_path) {
                    Ok(handle) => ManagedChild::Elevated(handle),
                    Err(elev_err) => {
                        let _ = restore_system_proxy_from_backup(
                            &self.base_dir,
                            self.backend.as_ref(),
                        );
                        proxy.stop().await;
                        self.publish_failure(&target_url, &elev_err).await;
                        return Err(LaunchError::SpawnFailed(elev_err));
                    }
                }
            }
            Err(err) => {
                let _ = restore_system_proxy_from_backup(&self.base_dir, self.backend.as_ref());
                proxy.stop().await;
                let msg = format!("Could not launch {}: {}", exe_path.display(), err);
                self.publish_failure(&target_url, &msg).await;
                return Err(LaunchError::SpawnFailed(msg));
            }
        };
        let pid = child.pid();

        let running_snapshot = LaunchStateSnapshot {
            phase: LaunchPhase::GameRunning,
            proxy_port: Some(bound_port),
            target_url: Some(target_url.clone()),
            game_pid: Some(pid),
            message: format!("Game running (PID {pid}) via 127.0.0.1:{bound_port}"),
            error: None,
            updated_at: Utc::now().to_rfc3339(),
        };
        self.publish_state(running_snapshot.clone()).await;

        let (stop_tx, mut stop_rx) = oneshot::channel::<()>();
        let manager = Arc::clone(self);
        let watcher_task = tokio::spawn(async move {
            let mut exited_naturally = false;
            loop {
                tokio::select! {
                    _ = &mut stop_rx => {
                        break;
                    }
                    _ = tokio::time::sleep(std::time::Duration::from_secs(2)) => {
                        match child.has_exited() {
                            Ok(true) => {
                                exited_naturally = true;
                                break;
                            }
                            Ok(false) => {}
                            Err(err) => {
                                tracing::warn!("Error polling game process PID {}: {}", pid, err);
                                exited_naturally = true;
                                break;
                            }
                        }
                    }
                }
            }

            if exited_naturally {
                manager.cleanup_after_exit("Game exited. System proxy restored.").await;
            }
        });

        *self.active.lock().await = Some(ActiveSession {
            proxy: Some(proxy),
            stop_watcher_tx: Some(stop_tx),
            watcher_task: Some(watcher_task),
        });

        Ok(running_snapshot)
    }

    pub async fn start_proxy_only(
        self: &Arc<Self>,
        config: &LauncherConfig,
    ) -> Result<LaunchStateSnapshot, LaunchError> {
        {
            let active = self.active.lock().await;
            if active.is_some() {
                return Err(LaunchError::AlreadyRunning);
            }
        }
        let target_url = config.resolve_server_base_url();
        let (cert_path, _) = ensure_ca_files(&self.base_dir)?;
        if !self.ca_backend.is_installed() {
            let _ = self.ca_backend.install(&cert_path);
        }

        self.sync_launcher_token_from_vault();
        self.set_allow_custom_token_target(config.send_launcher_token_to_custom_server);

        let proxy = start_proxy_server(
            &self.base_dir,
            config.proxy_port,
            &target_url,
            Arc::clone(&self.shared_launcher_token),
            Arc::clone(&self.allow_custom_token_target),
        )
        .await?;
        let bound_port = proxy.bound_port;
        if let Err(err) =
            enable_system_proxy_with_backup(&self.base_dir, self.backend.as_ref(), bound_port)
        {
            proxy.stop().await;
            return Err(err.into());
        }

        let snap = LaunchStateSnapshot {
            phase: LaunchPhase::ProxyOnly,
            proxy_port: Some(bound_port),
            target_url: Some(target_url),
            game_pid: None,
            message: format!("Proxy active on 127.0.0.1:{bound_port}"),
            error: None,
            updated_at: Utc::now().to_rfc3339(),
        };
        self.publish_state(snap.clone()).await;

        *self.active.lock().await = Some(ActiveSession {
            proxy: Some(proxy),
            stop_watcher_tx: None,
            watcher_task: None,
        });
        Ok(snap)
    }

    pub async fn stop_session(&self) -> LaunchStateSnapshot {
        self.cleanup_internal("Proxy stopped and system settings restored.", true)
            .await
    }

    async fn cleanup_after_exit(&self, message: &str) {
        let _ = self.cleanup_internal(message, false).await;
    }

    async fn cleanup_internal(&self, done_message: &str, cancel_watcher: bool) -> LaunchStateSnapshot {
        let taken = self.active.lock().await.take();
        if let Some(mut session) = taken {
            self.publish_state(LaunchStateSnapshot {
                phase: LaunchPhase::CleaningUp,
                proxy_port: None,
                target_url: None,
                game_pid: None,
                message: "Stopping proxy and restoring system settings...".to_string(),
                error: None,
                updated_at: Utc::now().to_rfc3339(),
            })
            .await;

            if cancel_watcher {
                if let Some(tx) = session.stop_watcher_tx.take() {
                    let _ = tx.send(());
                }
                if let Some(handle) = session.watcher_task.take() {
                    let _ = tokio::time::timeout(std::time::Duration::from_secs(2), handle).await;
                }
            }
            if let Some(proxy) = session.proxy.take() {
                proxy.stop().await;
            }
        }

        if let Err(err) = restore_system_proxy_from_backup(&self.base_dir, self.backend.as_ref()) {
            tracing::error!("Failed to restore system proxy: {}", err);
        }

        let idle = LaunchStateSnapshot {
            phase: LaunchPhase::Idle,
            proxy_port: None,
            target_url: None,
            game_pid: None,
            message: done_message.to_string(),
            error: None,
            updated_at: Utc::now().to_rfc3339(),
        };
        self.publish_state(idle.clone()).await;
        idle
    }

    pub fn emergency_restore_sync(&self) {
        let _ = restore_system_proxy_from_backup(&self.base_dir, self.backend.as_ref());
    }

    async fn publish_failure(&self, target_url: &str, error_msg: &str) {
        self.publish_state(LaunchStateSnapshot {
            phase: LaunchPhase::Failed,
            proxy_port: None,
            target_url: Some(target_url.to_string()),
            game_pid: None,
            message: "Launch failed".to_string(),
            error: Some(error_msg.to_string()),
            updated_at: Utc::now().to_rfc3339(),
        })
        .await;
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::proxy::{ProxyError, SystemProxySnapshot};
    use std::sync::Mutex as StdMutex;
    use tempfile::tempdir;

    struct DummyBackend(StdMutex<SystemProxySnapshot>);

    impl DummyBackend {
        fn new() -> Self {
            Self(StdMutex::new(SystemProxySnapshot {
                proxy_enable: 0,
                proxy_server: None,
                proxy_override: None,
            }))
        }
    }

    impl SystemProxyBackend for DummyBackend {
        fn read_current(&self) -> Result<SystemProxySnapshot, ProxyError> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn apply(&self, snapshot: &SystemProxySnapshot) -> Result<(), ProxyError> {
            *self.0.lock().unwrap() = snapshot.clone();
            Ok(())
        }
    }

    #[test]
    fn validates_game_executable_constraints() {
        let dir = tempdir().unwrap();
        let txt = dir.path().join("not_a_game.txt");
        std::fs::write(&txt, "hi").unwrap();
        let exe = dir.path().join("StarRail.exe");
        std::fs::write(&exe, "stub").unwrap();

        assert!(SessionManager::validate_game_executable("").is_err());
        assert!(SessionManager::validate_game_executable(txt.to_str().unwrap()).is_err());
        assert!(SessionManager::validate_game_executable(exe.to_str().unwrap()).is_ok());
    }

    struct DummyCaBackend;
    impl CaStoreBackend for DummyCaBackend {
        fn is_installed(&self) -> bool {
            true
        }
        fn install(&self, _cert_path: &Path) -> Result<(), ProxyError> {
            Ok(())
        }
    }

    #[tokio::test]
    async fn proxy_only_lifecycle_enables_and_restores_backend() {
        let dir = tempdir().unwrap();
        let backend = Arc::new(DummyBackend::new());
        let mgr = Arc::new(SessionManager::with_backends(
            dir.path().to_path_buf(),
            backend.clone(),
            Arc::new(DummyCaBackend),
        ));
        let cfg = LauncherConfig {
            proxy_port: 0,
            ..LauncherConfig::default()
        };

        let started = mgr.start_proxy_only(&cfg).await.unwrap();
        assert_eq!(started.phase, LaunchPhase::ProxyOnly);
        assert!(started.proxy_port.unwrap() > 0);
        assert_eq!(backend.0.lock().unwrap().proxy_enable, 1);

        let stopped = mgr.stop_session().await;
        assert_eq!(stopped.phase, LaunchPhase::Idle);
        assert_eq!(backend.0.lock().unwrap().proxy_enable, 0);
    }
}
