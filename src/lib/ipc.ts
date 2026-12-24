import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import type {
  AccountProfile,
  AppInfo,
  ApplyLanguagePatchOptions,
  ApplyPatchOptions,
  BackupSummary,
  CaStatus,
  DeviceFlowStarted,
  DevicePollResult,
  GameLanguageStatus,
  LanguagePatchResult,
  LatestReleaseSnapshot,
  LauncherConfig,
  LaunchStateSnapshot,
  NewsArticle,
  NewsArticleDetail,
  PatchApplyResult,
  PatchInspection,
  PatchProgressEvent,
  RestoreBackupResult,
  SrToolsRelayStatus,
  StatusSnapshot,
  SystemProxyStatus,
  UpdateCheckResult,
  UpdateProgressEvent,
} from '../types';

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && typeof window.__TAURI_INTERNALS__ !== 'undefined';
}

export const DEFAULT_CONFIG: LauncherConfig = {
  schemaVersion: 1,
  gameExePath: null,
  serverPreset: 'bassaps',
  customServerUrl: '',
  localServerUrl: 'http://127.0.0.1:21000',
  proxyPort: 8080,
  srtoolsRelayPort: 21080,
  theme: 'system',
  language: 'ja',
  sidebarCollapsed: false,
  sendLauncherTokenToCustomServer: false,
  autoCheckUpdates: true,
  deviceId: 'preview-device',
};

export const DEFAULT_LAUNCH_STATE: LaunchStateSnapshot = {
  phase: 'idle',
  proxyPort: null,
  targetUrl: null,
  gamePid: null,
  message: 'Ready',
  error: null,
  updatedAt: new Date().toISOString(),
};

export function resolveEffectiveServerUrl(config: LauncherConfig): string {
  if (config.serverPreset === 'local') {
    return config.localServerUrl.trim().replace(/\/+$/, '') || 'http://127.0.0.1:21000';
  }
  if (config.serverPreset === 'custom') {
    return config.customServerUrl.trim().replace(/\/+$/, '') || 'http://hsr.bassaps.com:21000';
  }
  return 'http://hsr.bassaps.com:21000';
}

export async function getAppInfo(): Promise<AppInfo> {
  if (!isTauriRuntime()) {
    return {
      version: '1.2.4',
      platform: 'windows',
      arch: 'x86_64',
      dataDir: '%APPDATA%\\BASSAPS\\Launcher',
      isElevated: true,
    };
  }
  return invoke<AppInfo>('get_app_info');
}

export async function reopenAsAdmin(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('reopen_as_admin');
}

export async function getConfig(): Promise<LauncherConfig> {
  if (!isTauriRuntime()) return DEFAULT_CONFIG;
  return invoke<LauncherConfig>('get_config');
}

export async function saveConfig(config: LauncherConfig): Promise<LauncherConfig> {
  if (!isTauriRuntime()) return config;
  return invoke<LauncherConfig>('save_config', { config });
}

export async function pickGameExecutable(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openDialog({
    multiple: false,
    directory: false,
    filters: [{ name: 'Windows Executable', extensions: ['exe'] }],
  });
  return typeof selected === 'string' ? selected : null;
}

export async function pickPatchFile(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openDialog({
    multiple: false,
    directory: false,
    filters: [
      {
        name: 'HDiff / LDiff / Archive',
        extensions: ['zip', '7z', 'hdiff', 'ldiff', 'manifest'],
      },
      { name: 'All Files', extensions: ['*'] },
    ],
  });
  return typeof selected === 'string' ? selected : null;
}

export async function pickPatchDirectory(): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  const selected = await openDialog({
    multiple: false,
    directory: true,
  });
  return typeof selected === 'string' ? selected : null;
}

export async function inspectGamePatch(patchSource: string): Promise<PatchInspection> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required to inspect patch packages.');
  }
  return invoke<PatchInspection>('inspect_game_patch', { patchSource });
}

export async function applyGamePatch(
  patchSource: string,
  options: ApplyPatchOptions,
): Promise<PatchApplyResult> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required to apply game patches.');
  }
  return invoke<PatchApplyResult>('apply_game_patch', { patchSource, options });
}

export async function listPatchBackups(kind?: 'patch' | 'lang'): Promise<BackupSummary[]> {
  if (!isTauriRuntime()) return [];
  return invoke<BackupSummary[]>('list_patch_backups', { kind: kind ?? null });
}

export async function restorePatchBackup(backupId: string): Promise<RestoreBackupResult> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required to restore backups.');
  }
  return invoke<RestoreBackupResult>('restore_patch_backup', { backupId });
}

export async function deletePatchBackup(backupId: string): Promise<void> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required to delete backups.');
  }
  await invoke<void>('delete_patch_backup', { backupId });
}

export async function inspectGameLanguages(): Promise<GameLanguageStatus> {
  if (!isTauriRuntime()) {
    return {
      gameDir: 'StarRail (Desktop preview)',
      activeAudioLang: 'Japanese',
      registeredAudioLangs: ['Japanese'],
      voicePacks: [
        {
          code: 'jp',
          canonicalName: 'Japanese',
          installed: true,
          active: true,
          fileCount: 12,
          totalBytes: 3_420_000_000,
        },
        {
          code: 'en',
          canonicalName: 'English',
          installed: false,
          active: false,
          fileCount: 0,
          totalBytes: 0,
        },
        {
          code: 'cn',
          canonicalName: 'Chinese',
          installed: false,
          active: false,
          fileCount: 0,
          totalBytes: 0,
        },
        {
          code: 'kr',
          canonicalName: 'Korean',
          installed: false,
          active: false,
          fileCount: 0,
          totalBytes: 0,
        },
      ],
      designDataLangs: [
        { code: 'jp', fileCount: 1, totalBytes: 8_400_000 },
        { code: 'en', fileCount: 1, totalBytes: 8_100_000 },
      ],
      backups: [],
    };
  }
  return invoke<GameLanguageStatus>('inspect_game_languages');
}

export async function setGameAudioLanguage(language: string): Promise<GameLanguageStatus> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required to switch game audio language.');
  }
  return invoke<GameLanguageStatus>('set_game_audio_language', { language });
}

export async function applyLanguagePatch(
  patchSource: string,
  options: ApplyLanguagePatchOptions,
): Promise<LanguagePatchResult> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required to install language patches.');
  }
  return invoke<LanguagePatchResult>('apply_language_patch', { patchSource, options });
}

export async function listenPatchProgress(
  handler: (event: PatchProgressEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<PatchProgressEvent>('launcher:patch-progress', (ev) => handler(ev.payload));
}

export async function listenCloseBlocked(handler: () => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen('launcher:close-blocked', () => handler());
}

export async function getLaunchState(): Promise<LaunchStateSnapshot> {
  if (!isTauriRuntime()) return DEFAULT_LAUNCH_STATE;
  return invoke<LaunchStateSnapshot>('get_launch_state');
}

export async function launchGame(): Promise<LaunchStateSnapshot> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required to launch the game.');
  }
  return invoke<LaunchStateSnapshot>('launch_game');
}

export async function startProxyOnly(): Promise<LaunchStateSnapshot> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required to start the local proxy.');
  }
  return invoke<LaunchStateSnapshot>('start_proxy_only');
}

export async function stopSession(): Promise<LaunchStateSnapshot> {
  if (!isTauriRuntime()) return DEFAULT_LAUNCH_STATE;
  return invoke<LaunchStateSnapshot>('stop_session');
}

export async function listenLaunchState(
  handler: (snapshot: LaunchStateSnapshot) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<LaunchStateSnapshot>('launcher:state-changed', (event) => {
    handler(event.payload);
  });
}

export async function getCaCertificateStatus(): Promise<CaStatus> {
  if (!isTauriRuntime()) {
    return {
      certExists: false,
      certPath: '%APPDATA%\\BASSAPS\\Launcher\\ca\\cert.crt',
      installedInUserStore: false,
    };
  }
  return invoke<CaStatus>('get_ca_certificate_status');
}

export async function ensureAndInstallCa(regenerate = false): Promise<CaStatus> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required to manage the CA certificate.');
  }
  return invoke<CaStatus>('ensure_and_install_ca', { regenerate });
}

export async function getSystemProxyStatus(): Promise<SystemProxyStatus> {
  if (!isTauriRuntime()) {
    return { proxyEnable: false, proxyServer: null, backupPresent: false };
  }
  return invoke<SystemProxyStatus>('get_system_proxy_status');
}

export async function emergencyResetProxy(): Promise<SystemProxyStatus> {
  if (!isTauriRuntime()) {
    return { proxyEnable: false, proxyServer: null, backupPresent: false };
  }
  return invoke<SystemProxyStatus>('emergency_reset_proxy');
}

export async function getSrToolsRelayStatus(): Promise<SrToolsRelayStatus> {
  if (!isTauriRuntime()) {
    return { running: false, port: null, relayUrl: null, targetUrl: null };
  }
  return invoke<SrToolsRelayStatus>('get_srtools_relay_status');
}

export async function startSrToolsRelay(): Promise<SrToolsRelayStatus> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required to start the SRTools relay.');
  }
  return invoke<SrToolsRelayStatus>('start_srtools_relay');
}

export async function stopSrToolsRelay(): Promise<SrToolsRelayStatus> {
  if (!isTauriRuntime()) {
    return { running: false, port: null, relayUrl: null, targetUrl: null };
  }
  return invoke<SrToolsRelayStatus>('stop_srtools_relay');
}

export async function fetchPlatformStatus(): Promise<StatusSnapshot> {
  if (!isTauriRuntime()) {
    throw new Error('Status API requires desktop runtime.');
  }
  return invoke<StatusSnapshot>('fetch_platform_status');
}

export async function fetchLatestRelease(): Promise<LatestReleaseSnapshot> {
  if (!isTauriRuntime()) {
    throw new Error('Releases API requires desktop runtime.');
  }
  return invoke<LatestReleaseSnapshot>('fetch_latest_release');
}

export async function checkForUpdate(): Promise<UpdateCheckResult> {
  if (!isTauriRuntime()) {
    throw new Error('Updater requires desktop runtime.');
  }
  return invoke<UpdateCheckResult>('check_for_update');
}

export async function downloadAndApplyUpdate(preferInstaller?: boolean): Promise<void> {
  if (!isTauriRuntime()) {
    throw new Error('Auto-update requires desktop runtime.');
  }
  await invoke<void>('download_and_apply_update', {
    preferInstaller: preferInstaller ?? null,
  });
}

export async function listenUpdateProgress(
  handler: (event: UpdateProgressEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<UpdateProgressEvent>('launcher:update-progress', (ev) => handler(ev.payload));
}

export async function fetchNews(
  source: 'bassaps' | 'official',
  lang: 'ja' | 'en',
): Promise<NewsArticle[]> {
  if (!isTauriRuntime()) return [];
  return invoke<NewsArticle[]>('fetch_news', { source, lang });
}

export async function fetchNewsImage(
  source: 'bassaps' | 'official',
  articleId: string,
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>('fetch_news_image', { source, articleId });
}

export async function fetchNewsDetail(
  source: 'bassaps' | 'official',
  articleId: string,
  lang: 'ja' | 'en',
): Promise<NewsArticleDetail> {
  if (!isTauriRuntime()) {
    throw new Error('Article preview requires desktop runtime.');
  }
  return invoke<NewsArticleDetail>('fetch_news_detail', { source, articleId, lang });
}

export async function fetchNewsInlineImage(
  source: 'bassaps' | 'official',
  imageKey: string,
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string | null>('fetch_news_inline_image', { source, imageKey });
}

export async function openNewsArticle(
  source: 'bassaps' | 'official',
  articleId: string,
): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('open_news_article', { source, articleId });
}

export async function openExternalUrl(url: string): Promise<void> {
  if (!isTauriRuntime()) {
    window.open(url, '_blank', 'noopener,noreferrer');
    return;
  }
  await invoke<void>('open_external_url', { url });
}

export async function startAccountLogin(): Promise<DeviceFlowStarted> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required for device login.');
  }
  return invoke<DeviceFlowStarted>('start_account_login');
}

export async function pollAccountLogin(): Promise<DevicePollResult> {
  if (!isTauriRuntime()) {
    throw new Error('Desktop runtime is required for device login.');
  }
  return invoke<DevicePollResult>('poll_account_login');
}

export async function cancelAccountLogin(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('cancel_account_login');
}

export async function getAccountProfile(): Promise<AccountProfile | null> {
  if (!isTauriRuntime()) return null;
  return invoke<AccountProfile | null>('get_account_profile');
}

export async function sendAccountHeartbeat(): Promise<AccountProfile | null> {
  if (!isTauriRuntime()) return null;
  return invoke<AccountProfile | null>('send_account_heartbeat');
}

export async function logoutAccount(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>('logout_account');
}

export async function minimizeWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().minimize();
}

export async function toggleMaximizeWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().toggleMaximize();
}

export async function closeWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await getCurrentWindow().close();
}
