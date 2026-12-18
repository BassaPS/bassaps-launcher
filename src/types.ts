export type ServerPreset = 'bassaps' | 'local' | 'custom';
export type ThemeMode = 'system' | 'light' | 'dark';
export type AppLanguage = 'ja' | 'en';

export interface LauncherConfig {
  schemaVersion: number;
  gameExePath: string | null;
  serverPreset: ServerPreset;
  customServerUrl: string;
  localServerUrl: string;
  proxyPort: number;
  srtoolsRelayPort: number;
  theme: ThemeMode;
  language: AppLanguage;
  sidebarCollapsed: boolean;
  sendLauncherTokenToCustomServer: boolean;
  autoCheckUpdates: boolean;
  deviceId: string;
}

export type LaunchPhase =
  | 'idle'
  | 'preparing'
  | 'proxy_only'
  | 'game_running'
  | 'cleaning_up'
  | 'failed';

export interface LaunchStateSnapshot {
  phase: LaunchPhase;
  proxyPort: number | null;
  targetUrl: string | null;
  gamePid: number | null;
  message: string;
  error: string | null;
  updatedAt: string;
}

export interface CaStatus {
  certExists: boolean;
  certPath: string;
  installedInUserStore: boolean;
}

export interface SystemProxyStatus {
  proxyEnable: boolean;
  proxyServer: string | null;
  backupPresent: boolean;
}

export interface SrToolsRelayStatus {
  running: boolean;
  port: number | null;
  relayUrl: string | null;
  targetUrl: string | null;
}

export type ServiceStatusKind =
  | 'operational'
  | 'degraded'
  | 'partial_outage'
  | 'major_outage'
  | 'maintenance'
  | 'unknown'
  | 'not_monitored';

export interface StatusServiceItem {
  id: string;
  name: string;
  group: string;
  description: string;
  monitoringType: string;
  enabled: boolean;
  status: ServiceStatusKind;
  responseTimeMs: number | null;
  lastCheckedAt: string | null;
  samples?: Record<string, number> | null;
  uptime?: Record<string, number | null> | null;
}

export interface StatusSnapshot {
  overallStatus: ServiceStatusKind;
  updatedAt: string | null;
  generatedAt: string;
  fetchedAt: string;
  services: StatusServiceItem[];
  incidentCount: number;
}

export interface ReleaseAssetInfo {
  id: number;
  name: string;
  size: number;
  url: string;
  digest: string | null;
}

export interface ReleaseInfo {
  id: number;
  tag: string;
  name: string;
  version: string;
  publishedAt: string;
  prerelease: boolean;
  url: string;
  body?: string | null;
}

export interface LatestReleaseSnapshot {
  latest: ReleaseInfo | null;
  recommendedAsset: ReleaseAssetInfo | null;
  installerAsset?: ReleaseAssetInfo | null;
  recommendedAssetProvided: boolean;
  fetchedAt: string;
  stale: boolean;
  checkedAt: string;
}

export interface UpdateCheckResult {
  installedVersion: string;
  latestVersion: string | null;
  updateAvailable: boolean;
  releaseTag: string | null;
  releaseName: string | null;
  releaseUrl: string | null;
  publishedAt: string | null;
  releaseNotes: string | null;
  updateKind: 'installer' | 'portable_zip' | null;
  selectedAsset: ReleaseAssetInfo | null;
  installerAsset: ReleaseAssetInfo | null;
  portableAsset: ReleaseAssetInfo | null;
  stale: boolean;
}

export interface UpdateProgressEvent {
  stage:
    | 'checking'
    | 'downloading'
    | 'verifying'
    | 'extracting'
    | 'applying'
    | 'ready_to_restart'
    | 'error';
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
  message: string;
}

export interface NewsArticle {
  id: string;
  source: 'bassaps' | 'official';
  title: string;
  intro: string;
  hasImage: boolean;
  time: string;
  timestamp: number;
  kind: string;
  pinned: boolean;
}

export interface AccountProfile {
  id?: string | null;
  uid?: number | string | null;
  name?: string | null;
  username?: string | null;
  nickname?: string | null;
  email?: string | null;
  image?: string | null;
  role?: string | null;
  isAdmin?: boolean | null;
}

export interface DeviceFlowStarted {
  userCode: string;
  verificationUri: string;
  expiresIn: number;
  interval: number;
}

export interface DevicePollResult {
  status: 'approved' | 'pending' | 'slow_down' | 'expired' | 'error';
  profile: AccountProfile | null;
  message: string | null;
}

export interface AppInfo {
  version: string;
  platform: string;
  arch: string;
  dataDir: string;
  isElevated: boolean;
}

export type PageId = 'home' | 'catalog' | 'news' | 'guide' | 'tools' | 'about';

declare global {
  interface Window {
    BassapsAppearance?: {
      apply: (value: ThemeMode, save?: boolean) => void;
      read: () => ThemeMode;
    };
    __TAURI_INTERNALS__?: unknown;
  }
}
