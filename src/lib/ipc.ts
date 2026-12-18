import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open as openDialog } from '@tauri-apps/plugin-dialog';
import type {
  AccountProfile,
  AppInfo,
  CaStatus,
  DeviceFlowStarted,
  DevicePollResult,
  LatestReleaseSnapshot,
  LauncherConfig,
  LaunchStateSnapshot,
  NewsArticle,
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
      version: '1.1.0',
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
