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

export type ArticleBlock =
  | { kind: 'heading'; level: number; text: string }
  | { kind: 'paragraph'; text: string }
  | { kind: 'list'; ordered: boolean; items: string[] }
  | { kind: 'quote'; text: string }
  | { kind: 'image'; image_key: string; alt?: string | null }
  | { kind: 'divider' };

export interface NewsArticleDetail {
  id: string;
  source: 'bassaps' | 'official';
  title: string;
  time: string;
  kind: string;
  pinned: boolean;
  hasCoverImage: boolean;
  format: 'markdown' | 'blocks';
  markdown: string | null;
  blocks: ArticleBlock[];
  inlineImageKeys: string[];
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

export interface HDiffMeta {
  diffFormat: string;
  isDirectory: boolean;
  compression: string;
  checksum: string;
  oldSize: number;
  newSize: number;
  oldFileCount: number | null;
  newFileCount: number | null;
}

export interface PatchInspection {
  format: string;
  sourcePath: string;
  gameDir: string;
  filesToAdd: number;
  filesToPatch: number;
  filesToDelete: number;
  missingTargets: string[];
  availableVersionTags: string[];
  detectedVersionTag: string | null;
  diffMeta: HDiffMeta | null;
  sampleTargets: string[];
  warnings: string[];
}

export interface ApplyPatchOptions {
  targetRelativePath: string | null;
  versionTag: string | null;
  createBackup: boolean;
  verifyMd5: boolean;
  cleanupDeleteFiles: boolean;
}

export interface PatchProgressEvent {
  stage: string;
  current: number;
  total: number;
  percent: number;
  currentFile: string | null;
  message: string;
}

export interface PatchApplyResult {
  format: string;
  filesAdded: number;
  filesPatched: number;
  filesDeleted: number;
  backupId: string | null;
  warnings: string[];
}

export interface BackupSummary {
  id: string;
  kind: string;
  label: string;
  createdAt: string;
  fileCount: number;
  skippedLargeCount: number;
}

export interface RestoreBackupResult {
  backupId: string;
  restoredFiles: number;
  removedAddedFiles: number;
}

export interface VoicePackInfo {
  code: string;
  canonicalName: string;
  installed: boolean;
  active: boolean;
  fileCount: number;
  totalBytes: number;
}

export interface DesignDataLangInfo {
  code: string;
  fileCount: number;
  totalBytes: number;
}

export interface GameLanguageStatus {
  gameDir: string;
  activeAudioLang: string | null;
  registeredAudioLangs: string[];
  voicePacks: VoicePackInfo[];
  designDataLangs: DesignDataLangInfo[];
  backups: BackupSummary[];
}

export interface ApplyLanguagePatchOptions {
  targetLanguage: string | null;
  mode: 'auto' | 'voice_pack' | 'design_data';
  createBackup: boolean;
  activateAudioLanguage: boolean;
}

export interface LanguagePatchResult {
  modeApplied: string;
  filesInstalled: number;
  filesPatched: number;
  backupId: string | null;
  activeAudioLang: string | null;
  warnings: string[];
}

export type PageId = 'home' | 'catalog' | 'patches' | 'news' | 'guide' | 'tools' | 'about';

declare global {
  interface Window {
    BassapsAppearance?: {
      apply: (value: ThemeMode, save?: boolean) => void;
      read: () => ThemeMode;
    };
    __TAURI_INTERNALS__?: unknown;
  }
}
