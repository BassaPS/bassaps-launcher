pub mod core;
pub mod platform;
pub mod security;
pub mod storage;

use crate::core::admin::{is_elevated, reopen_self_as_admin};
use crate::core::language_patch::{
    apply_language_patch as run_apply_language_patch,
    inspect_game_languages as run_inspect_game_languages,
    set_game_audio_language as run_set_game_audio_language, ApplyLanguagePatchOptions,
    GameLanguageStatus, LanguagePatchResult,
};
use crate::core::patcher::{
    apply_game_patch as run_apply_game_patch,
    delete_backup_from_bases as run_delete_backup_from_bases, game_backup_dir,
    inspect_game_patch as run_inspect_game_patch,
    list_backups_in_bases as run_list_backups_in_bases,
    restore_backup_from_bases as run_restore_backup_from_bases, ApplyPatchOptions, BackupSummary,
    PatchApplyResult, PatchError, PatchInspection, PatchProgressEvent, RestoreBackupResult,
};
use crate::core::process::{LaunchPhase, LaunchStateSnapshot, SessionManager};
use crate::core::proxy::{
    ensure_ca_files, get_ca_status, inspect_system_proxy, install_ca_in_user_store,
    recover_stale_proxy_if_needed, regenerate_ca_files, restore_system_proxy_from_backup, CaStatus,
    SystemProxyStatus, WindowsSystemProxyBackend,
};
use crate::core::srtools_relay::{SrToolsRelayManager, SrToolsRelayStatus};
use crate::platform::account::{AccountManager, AccountProfile, DeviceFlowStarted, DevicePollResult};
use crate::platform::news::{NewsArticle, NewsArticleDetail, NewsRegistry};
use crate::platform::releases::{fetch_latest_release_default, LatestReleaseSnapshot};
use crate::platform::status::{fetch_status_default, StatusSnapshot};
use crate::platform::updater::{
    check_for_update as run_update_check, download_verified_asset, prepare_and_launch_update,
    UpdateCheckResult, UpdateError, UpdateProgressEvent,
};
use crate::security::link_policy::{open_validated_url, validate_external_web_url};
use crate::storage::config::{
    app_data_dir, load_config_from, save_config_atomic, LauncherConfig,
};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tauri::{Emitter, Manager, State};
use tokio::sync::RwLock;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// RAII guard tracking active file-mutating critical operations (patch apply, language install,
/// backup restore/delete, auto-update download/staging). While held, window closing (`×` / Alt+F4)
/// and window resizing are blocked, and overlapping critical operations are rejected.
struct CriticalOpGuard {
    counter: Arc<AtomicUsize>,
    window: Option<tauri::WebviewWindow>,
}

impl CriticalOpGuard {
    fn try_acquire(counter: &Arc<AtomicUsize>, app: &tauri::AppHandle) -> Result<Self, String> {
        if counter
            .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return Err(
                "別のパッチまたは復元処理を実行中です。完了までお待ちください。".to_string(),
            );
        }
        let window = app.get_webview_window("main");
        if let Some(w) = &window {
            let _ = w.set_closable(false);
            let _ = w.set_resizable(false);
        }
        Ok(Self {
            counter: Arc::clone(counter),
            window,
        })
    }
}

impl Drop for CriticalOpGuard {
    fn drop(&mut self) {
        if let Some(w) = &self.window {
            let _ = w.set_closable(true);
            let _ = w.set_resizable(true);
        }
        self.counter.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct AppState {
    pub base_dir: PathBuf,
    pub config: RwLock<LauncherConfig>,
    pub session: Arc<SessionManager>,
    pub srtools_relay: Arc<SrToolsRelayManager>,
    pub news: Arc<NewsRegistry>,
    pub account: Arc<AccountManager>,
    pub active_critical_ops: Arc<AtomicUsize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub version: String,
    pub platform: String,
    pub arch: String,
    pub data_dir: String,
    pub is_elevated: bool,
}

#[tauri::command]
fn get_app_info(state: State<'_, Arc<AppState>>) -> AppInfo {
    AppInfo {
        version: APP_VERSION.to_string(),
        platform: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        data_dir: state.base_dir.to_string_lossy().to_string(),
        is_elevated: is_elevated(),
    }
}

#[tauri::command]
fn reopen_as_admin(app: tauri::AppHandle) -> Result<(), String> {
    reopen_self_as_admin()?;
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn get_config(state: State<'_, Arc<AppState>>) -> Result<LauncherConfig, String> {
    Ok(state.config.read().await.clone())
}

#[tauri::command]
async fn save_config(
    state: State<'_, Arc<AppState>>,
    config: LauncherConfig,
) -> Result<LauncherConfig, String> {
    let clean = config.sanitized().map_err(|e| e.to_string())?;
    save_config_atomic(&state.base_dir, &clean).map_err(|e| e.to_string())?;
    let resolved_target = clean.resolve_server_base_url();
    *state.config.write().await = clean.clone();
    state
        .session
        .set_allow_custom_token_target(clean.send_launcher_token_to_custom_server);
    state
        .srtools_relay
        .update_target_if_running(&resolved_target)
        .await;
    Ok(clean)
}

#[tauri::command]
async fn get_launch_state(state: State<'_, Arc<AppState>>) -> Result<LaunchStateSnapshot, String> {
    Ok(state.session.snapshot().await)
}

#[tauri::command]
async fn launch_game(state: State<'_, Arc<AppState>>) -> Result<LaunchStateSnapshot, String> {
    let cfg = state.config.read().await.clone();
    state
        .session
        .start_game(&cfg)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_proxy_only(state: State<'_, Arc<AppState>>) -> Result<LaunchStateSnapshot, String> {
    let cfg = state.config.read().await.clone();
    state
        .session
        .start_proxy_only(&cfg)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn stop_session(state: State<'_, Arc<AppState>>) -> Result<LaunchStateSnapshot, String> {
    Ok(state.session.stop_session().await)
}

#[tauri::command]
fn get_ca_certificate_status(state: State<'_, Arc<AppState>>) -> CaStatus {
    get_ca_status(&state.base_dir)
}

#[tauri::command]
fn ensure_and_install_ca(state: State<'_, Arc<AppState>>, regenerate: bool) -> Result<CaStatus, String> {
    let (cert_path, _) = if regenerate {
        regenerate_ca_files(&state.base_dir).map_err(|e| e.to_string())?
    } else {
        ensure_ca_files(&state.base_dir).map_err(|e| e.to_string())?
    };
    install_ca_in_user_store(&cert_path).map_err(|e| e.to_string())?;
    Ok(get_ca_status(&state.base_dir))
}

#[tauri::command]
fn get_system_proxy_status(state: State<'_, Arc<AppState>>) -> Result<SystemProxyStatus, String> {
    inspect_system_proxy(&state.base_dir, &WindowsSystemProxyBackend).map_err(|e| e.to_string())
}

#[tauri::command]
async fn emergency_reset_proxy(state: State<'_, Arc<AppState>>) -> Result<SystemProxyStatus, String> {
    let _ = state.session.stop_session().await;
    restore_system_proxy_from_backup(&state.base_dir, &WindowsSystemProxyBackend)
        .map_err(|e| e.to_string())?;
    inspect_system_proxy(&state.base_dir, &WindowsSystemProxyBackend).map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_srtools_relay_status(
    state: State<'_, Arc<AppState>>,
) -> Result<SrToolsRelayStatus, String> {
    Ok(state.srtools_relay.status().await)
}

#[tauri::command]
async fn start_srtools_relay(
    state: State<'_, Arc<AppState>>,
) -> Result<SrToolsRelayStatus, String> {
    let cfg = state.config.read().await.clone();
    let target = cfg.resolve_server_base_url();
    state
        .srtools_relay
        .start(cfg.srtools_relay_port, &target)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn stop_srtools_relay(
    state: State<'_, Arc<AppState>>,
) -> Result<SrToolsRelayStatus, String> {
    Ok(state.srtools_relay.stop().await)
}

#[tauri::command]
async fn fetch_platform_status() -> Result<StatusSnapshot, String> {
    fetch_status_default().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_latest_release() -> Result<LatestReleaseSnapshot, String> {
    fetch_latest_release_default()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn check_for_update() -> Result<UpdateCheckResult, String> {
    run_update_check(APP_VERSION)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn download_and_apply_update(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    prefer_installer: Option<bool>,
) -> Result<(), String> {
    let launch = state.session.snapshot().await;
    if launch.phase == LaunchPhase::GameRunning || launch.phase == LaunchPhase::Preparing {
        return Err(UpdateError::GameRunning.to_string());
    }
    let op_guard = CriticalOpGuard::try_acquire(&state.active_critical_ops, &app)?;

    let progress_app = app.clone();
    let emit_progress: Arc<dyn Fn(UpdateProgressEvent) + Send + Sync> = Arc::new(move |ev| {
        let _ = progress_app.emit("launcher:update-progress", ev);
    });

    emit_progress(UpdateProgressEvent {
        stage: "checking".to_string(),
        downloaded_bytes: 0,
        total_bytes: None,
        percent: None,
        message: "Checking latest verified release...".to_string(),
    });

    let check = run_update_check(APP_VERSION)
        .await
        .map_err(|e| e.to_string())?;

    let (kind, asset) = match prefer_installer {
        Some(true) => match check.installer_asset.or(check.selected_asset) {
            Some(a) => {
                let k = if a.name.to_ascii_lowercase().ends_with(".zip") {
                    "portable_zip"
                } else {
                    "installer"
                };
                (k.to_string(), a)
            }
            None => return Err(UpdateError::NoAsset.to_string()),
        },
        Some(false) => match check.portable_asset.or(check.selected_asset) {
            Some(a) => {
                let k = if a.name.to_ascii_lowercase().ends_with(".zip") {
                    "portable_zip"
                } else {
                    "installer"
                };
                (k.to_string(), a)
            }
            None => return Err(UpdateError::NoAsset.to_string()),
        },
        None => match (check.update_kind, check.selected_asset) {
            (Some(k), Some(a)) => (k, a),
            _ => return Err(UpdateError::NoAsset.to_string()),
        },
    };

    let digest = asset
        .digest
        .clone()
        .ok_or_else(|| UpdateError::MissingDigest.to_string())?;

    let verified_bytes =
        download_verified_asset(&asset.url, &digest, true, Some(Arc::clone(&emit_progress)))
            .await
            .map_err(|e| {
                emit_progress(UpdateProgressEvent {
                    stage: "error".to_string(),
                    downloaded_bytes: 0,
                    total_bytes: None,
                    percent: None,
                    message: e.to_string(),
                });
                e.to_string()
            })?;

    // Stop local proxy and SRTools relay and restore system proxy cleanly before swap
    let _ = state.session.stop_session().await;
    let _ = state.srtools_relay.stop().await;

    let tag = check.release_tag.as_deref().unwrap_or("latest");
    prepare_and_launch_update(
        tag,
        &kind,
        &asset.name,
        &verified_bytes,
        Some(Arc::clone(&emit_progress)),
    )
    .map_err(|e| {
        emit_progress(UpdateProgressEvent {
            stage: "error".to_string(),
            downloaded_bytes: 0,
            total_bytes: None,
            percent: None,
            message: e.to_string(),
        });
        e.to_string()
    })?;

    emit_progress(UpdateProgressEvent {
        stage: "ready_to_restart".to_string(),
        downloaded_bytes: verified_bytes.len() as u64,
        total_bytes: Some(verified_bytes.len() as u64),
        percent: Some(100),
        message: "Restarting into updated version...".to_string(),
    });

    // Release the critical-operation lock right before intentional updater exit.
    drop(op_guard);

    let exit_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(350)).await;
        exit_handle.exit(0);
    });

    Ok(())
}

async fn resolve_configured_game_dir(state: &Arc<AppState>) -> Result<PathBuf, String> {
    let cfg = state.config.read().await;
    let exe_str = cfg
        .game_exe_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| PatchError::GameNotConfigured.to_string())?;
    let exe_path = PathBuf::from(exe_str);
    let game_dir = exe_path
        .parent()
        .ok_or_else(|| PatchError::GameNotConfigured.to_string())?
        .to_path_buf();
    if !game_dir.is_dir() {
        return Err(PatchError::SourceNotFound(game_dir.to_string_lossy().to_string()).to_string());
    }
    Ok(game_dir)
}

async fn resolve_optional_game_dir(state: &Arc<AppState>) -> Option<PathBuf> {
    let cfg = state.config.read().await;
    let exe_str = cfg.game_exe_path.as_deref()?.trim();
    if exe_str.is_empty() {
        return None;
    }
    let dir = PathBuf::from(exe_str).parent()?.to_path_buf();
    dir.is_dir().then_some(dir)
}

async fn ensure_game_not_running(state: &Arc<AppState>) -> Result<(), String> {
    let launch = state.session.snapshot().await;
    if launch.phase == LaunchPhase::GameRunning || launch.phase == LaunchPhase::Preparing {
        return Err(PatchError::GameRunning.to_string());
    }
    Ok(())
}

#[tauri::command]
async fn inspect_game_patch(
    state: State<'_, Arc<AppState>>,
    patch_source: String,
) -> Result<PatchInspection, String> {
    let game_dir = resolve_configured_game_dir(&state).await?;
    let source = PathBuf::from(patch_source);
    tokio::task::spawn_blocking(move || run_inspect_game_patch(&game_dir, &source))
        .await
        .map_err(|e| format!("patch inspect worker failed: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_game_patch(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    patch_source: String,
    options: ApplyPatchOptions,
) -> Result<PatchApplyResult, String> {
    ensure_game_not_running(&state).await?;
    let game_dir = resolve_configured_game_dir(&state).await?;
    let _op_guard = CriticalOpGuard::try_acquire(&state.active_critical_ops, &app)?;
    let backup_dir = game_backup_dir(&game_dir);
    let source = PathBuf::from(patch_source);

    let progress_app = app.clone();
    let cb: Arc<dyn Fn(PatchProgressEvent) + Send + Sync> = Arc::new(move |ev| {
        let _ = progress_app.emit("launcher:patch-progress", ev);
    });

    tokio::task::spawn_blocking(move || {
        run_apply_game_patch(&game_dir, &backup_dir, &source, &options, Some(cb))
    })
    .await
    .map_err(|e| format!("patch apply worker failed: {e}"))?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_patch_backups(
    state: State<'_, Arc<AppState>>,
    kind: Option<String>,
) -> Result<Vec<BackupSummary>, String> {
    let legacy_backup_dir = state.base_dir.join("backups");
    let primary_backup_dir = resolve_optional_game_dir(&state)
        .await
        .map(|d| game_backup_dir(&d));
    tokio::task::spawn_blocking(move || match primary_backup_dir {
        Some(primary) => run_list_backups_in_bases(
            &[primary.as_path(), legacy_backup_dir.as_path()],
            kind.as_deref(),
        ),
        None => run_list_backups_in_bases(&[legacy_backup_dir.as_path()], kind.as_deref()),
    })
    .await
    .map_err(|e| format!("backup list worker failed: {e}"))
}

#[tauri::command]
async fn restore_patch_backup(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    backup_id: String,
) -> Result<RestoreBackupResult, String> {
    ensure_game_not_running(&state).await?;
    let game_dir = resolve_configured_game_dir(&state).await?;
    let _op_guard = CriticalOpGuard::try_acquire(&state.active_critical_ops, &app)?;
    let primary_backup_dir = game_backup_dir(&game_dir);
    let legacy_backup_dir = state.base_dir.join("backups");
    tokio::task::spawn_blocking(move || {
        run_restore_backup_from_bases(
            &[primary_backup_dir.as_path(), legacy_backup_dir.as_path()],
            &backup_id,
            &game_dir,
        )
    })
    .await
    .map_err(|e| format!("backup restore worker failed: {e}"))?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn delete_patch_backup(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    backup_id: String,
) -> Result<(), String> {
    let _op_guard = CriticalOpGuard::try_acquire(&state.active_critical_ops, &app)?;
    let legacy_backup_dir = state.base_dir.join("backups");
    let primary_backup_dir = resolve_optional_game_dir(&state)
        .await
        .map(|d| game_backup_dir(&d));
    tokio::task::spawn_blocking(move || match primary_backup_dir {
        Some(primary) => run_delete_backup_from_bases(
            &[primary.as_path(), legacy_backup_dir.as_path()],
            &backup_id,
        ),
        None => run_delete_backup_from_bases(&[legacy_backup_dir.as_path()], &backup_id),
    })
    .await
    .map_err(|e| format!("backup delete worker failed: {e}"))?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn inspect_game_languages(
    state: State<'_, Arc<AppState>>,
) -> Result<GameLanguageStatus, String> {
    let game_dir = resolve_configured_game_dir(&state).await?;
    let legacy_backup_dir = state.base_dir.join("backups");
    tokio::task::spawn_blocking(move || run_inspect_game_languages(&game_dir, &legacy_backup_dir))
        .await
        .map_err(|e| format!("language inspect worker failed: {e}"))
}

#[tauri::command]
async fn set_game_audio_language(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    language: String,
) -> Result<GameLanguageStatus, String> {
    ensure_game_not_running(&state).await?;
    let game_dir = resolve_configured_game_dir(&state).await?;
    let _op_guard = CriticalOpGuard::try_acquire(&state.active_critical_ops, &app)?;
    let legacy_backup_dir = state.base_dir.join("backups");
    tokio::task::spawn_blocking(move || {
        run_set_game_audio_language(&game_dir, &legacy_backup_dir, &language)
    })
    .await
    .map_err(|e| format!("language switch worker failed: {e}"))?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_language_patch(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    patch_source: String,
    options: ApplyLanguagePatchOptions,
) -> Result<LanguagePatchResult, String> {
    ensure_game_not_running(&state).await?;
    let game_dir = resolve_configured_game_dir(&state).await?;
    let _op_guard = CriticalOpGuard::try_acquire(&state.active_critical_ops, &app)?;
    let backup_dir = game_backup_dir(&game_dir);
    let source = PathBuf::from(patch_source);

    let progress_app = app.clone();
    let cb: Arc<dyn Fn(PatchProgressEvent) + Send + Sync> = Arc::new(move |ev| {
        let _ = progress_app.emit("launcher:patch-progress", ev);
    });

    tokio::task::spawn_blocking(move || {
        run_apply_language_patch(&game_dir, &backup_dir, &source, &options, Some(cb))
    })
    .await
    .map_err(|e| format!("language patch worker failed: {e}"))?
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_news(
    state: State<'_, Arc<AppState>>,
    source: String,
    lang: String,
) -> Result<Vec<NewsArticle>, String> {
    state
        .news
        .fetch_news(&source, &lang)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_news_image(
    state: State<'_, Arc<AppState>>,
    source: String,
    article_id: String,
) -> Result<Option<String>, String> {
    state
        .news
        .get_article_image(&source, &article_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_news_detail(
    state: State<'_, Arc<AppState>>,
    source: String,
    article_id: String,
    lang: String,
) -> Result<NewsArticleDetail, String> {
    state
        .news
        .fetch_article_detail(&source, &article_id, &lang)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn fetch_news_inline_image(
    state: State<'_, Arc<AppState>>,
    source: String,
    image_key: String,
) -> Result<Option<String>, String> {
    state
        .news
        .get_inline_image(&source, &image_key)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn open_news_article(
    state: State<'_, Arc<AppState>>,
    source: String,
    article_id: String,
) -> Result<(), String> {
    state
        .news
        .open_article(&source, &article_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    let validated = validate_external_web_url(&url).map_err(|e| e.to_string())?;
    open_validated_url(&validated).map_err(|e| e.to_string())
}

#[tauri::command]
async fn start_account_login(
    state: State<'_, Arc<AppState>>,
) -> Result<DeviceFlowStarted, String> {
    let device_id = state.config.read().await.device_id.clone();
    state
        .account
        .start_device_login(&device_id, APP_VERSION, true)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn poll_account_login(
    state: State<'_, Arc<AppState>>,
) -> Result<DevicePollResult, String> {
    let result = state
        .account
        .poll_device_login()
        .await
        .map_err(|e| e.to_string())?;
    if result.status == "approved" {
        state.session.sync_launcher_token_from_vault();
    }
    Ok(result)
}

#[tauri::command]
async fn cancel_account_login(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    state.account.cancel_device_login().await;
    Ok(())
}

#[tauri::command]
async fn get_account_profile(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<AccountProfile>, String> {
    let profile = state
        .account
        .get_profile()
        .await
        .map_err(|e| e.to_string())?;
    state.session.sync_launcher_token_from_vault();
    Ok(profile)
}

#[tauri::command]
async fn send_account_heartbeat(
    state: State<'_, Arc<AppState>>,
) -> Result<Option<AccountProfile>, String> {
    let profile = state.account.heartbeat().await.map_err(|e| e.to_string())?;
    state.session.sync_launcher_token_from_vault();
    Ok(profile)
}

#[tauri::command]
async fn logout_account(state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let res = state.account.logout().await.map_err(|e| e.to_string());
    state.session.sync_launcher_token_from_vault();
    res
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .try_init();

    let base_dir = app_data_dir();
    if let Err(err) = recover_stale_proxy_if_needed(&base_dir, &WindowsSystemProxyBackend) {
        tracing::warn!("Could not check stale proxy backup on startup: {}", err);
    }

    let initial_config = load_config_from(&base_dir);
    let session = Arc::new(SessionManager::new(base_dir.clone()));
    session.set_allow_custom_token_target(initial_config.send_launcher_token_to_custom_server);
    let active_critical_ops = Arc::new(AtomicUsize::new(0));
    let app_state = Arc::new(AppState {
        base_dir: base_dir.clone(),
        config: RwLock::new(initial_config),
        session: Arc::clone(&session),
        srtools_relay: Arc::new(SrToolsRelayManager::default()),
        news: Arc::new(NewsRegistry::default()),
        account: Arc::new(AccountManager::new(base_dir)),
        active_critical_ops: Arc::clone(&active_critical_ops),
    });

    let cleanup_state = Arc::clone(&app_state);
    let setup_state = Arc::clone(&app_state);
    let window_guard_ops = Arc::clone(&active_critical_ops);

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(app_state)
        .on_window_event(move |window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window_guard_ops.load(Ordering::SeqCst) > 0 {
                    api.prevent_close();
                    let _ = window.emit("launcher:close-blocked", ());
                }
            }
        })
        .setup(move |app| {
            let handle = app.handle().clone();
            let emitter_session = Arc::clone(&setup_state.session);
            tauri::async_runtime::spawn(async move {
                emitter_session
                    .set_emitter(Arc::new(move |snapshot| {
                        let _ = handle.emit("launcher:state-changed", snapshot);
                    }))
                    .await;
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            reopen_as_admin,
            get_config,
            save_config,
            get_launch_state,
            launch_game,
            start_proxy_only,
            stop_session,
            get_ca_certificate_status,
            ensure_and_install_ca,
            get_system_proxy_status,
            emergency_reset_proxy,
            get_srtools_relay_status,
            start_srtools_relay,
            stop_srtools_relay,
            fetch_platform_status,
            fetch_latest_release,
            check_for_update,
            download_and_apply_update,
            inspect_game_patch,
            apply_game_patch,
            list_patch_backups,
            restore_patch_backup,
            delete_patch_backup,
            inspect_game_languages,
            set_game_audio_language,
            apply_language_patch,
            fetch_news,
            fetch_news_image,
            fetch_news_detail,
            fetch_news_inline_image,
            open_news_article,
            open_external_url,
            start_account_login,
            poll_account_login,
            cancel_account_login,
            get_account_profile,
            send_account_heartbeat,
            logout_account,
        ]);

    let app = builder
        .build(tauri::generate_context!())
        .expect("error while building BASSAPS Launcher");

    app.run(move |_app_handle, event| {
        match event {
            tauri::RunEvent::ExitRequested { api, .. } => {
                if cleanup_state.active_critical_ops.load(Ordering::SeqCst) > 0 {
                    api.prevent_exit();
                    return;
                }
                let state = Arc::clone(&cleanup_state);
                state.session.emergency_restore_sync();
                tauri::async_runtime::block_on(async move {
                    let _ = state.session.stop_session().await;
                    let _ = state.srtools_relay.stop().await;
                });
            }
            tauri::RunEvent::Exit => {
                let state = Arc::clone(&cleanup_state);
                state.session.emergency_restore_sync();
                tauri::async_runtime::block_on(async move {
                    let _ = state.session.stop_session().await;
                    let _ = state.srtools_relay.stop().await;
                });
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod critical_op_guard_tests {
    use super::*;

    #[test]
    fn critical_op_counter_enforces_mutual_exclusion_and_releases_on_drop() {
        let counter = Arc::new(AtomicUsize::new(0));
        assert_eq!(
            counter.compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst),
            Ok(0)
        );
        {
            let _guard = CriticalOpGuard {
                counter: Arc::clone(&counter),
                window: None,
            };
            // Concurrent attempt must fail while guard is held
            assert!(counter
                .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_err());
        }
        // Guard drop always resets counter to 0
        assert_eq!(counter.load(Ordering::SeqCst), 0);
    }
}
