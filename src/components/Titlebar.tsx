import {
  Download,
  Lock,
  Monitor,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Settings,
  ShieldAlert,
  ShieldCheck,
  Sun,
  User,
} from 'lucide-react';
import { useState } from 'react';
import { closeWindow, minimizeWindow, reopenAsAdmin, toggleMaximizeWindow } from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import type {
  AccountProfile,
  AppInfo,
  AppLanguage,
  LaunchStateSnapshot,
  ThemeMode,
  UpdateCheckResult,
} from '../types';

interface TitlebarProps {
  t: (key: TranslationKey) => string;
  theme: ThemeMode;
  language: AppLanguage;
  sidebarCollapsed: boolean;
  profile: AccountProfile | null;
  appInfo: AppInfo | null;
  activeEndpoint: string;
  launchState: LaunchStateSnapshot;
  updateCheck: UpdateCheckResult | null;
  uiLocked?: boolean;
  busyLockReason?: string | null;
  closeBlockedFlash?: boolean;
  onThemeChange: (next: ThemeMode) => void;
  onLanguageChange: (next: AppLanguage) => void;
  onToggleSidebar: () => void;
  onOpenAccount: () => void;
  onOpenSettings: () => void;
  onOpenUpdates: () => void;
}

export function resolveAccountDisplayName(profile: AccountProfile | null): string | null {
  if (!profile) return null;
  if (profile.nickname && profile.nickname.trim()) return profile.nickname;
  if (profile.username && profile.username.trim()) return profile.username;
  if (profile.name && profile.name.trim()) return profile.name;
  if (profile.id && profile.id.trim()) return `UID ${profile.id}`;
  if (profile.uid !== undefined && profile.uid !== null) return `UID ${String(profile.uid)}`;
  return null;
}

export function Titlebar({
  t,
  theme,
  language,
  sidebarCollapsed,
  profile,
  appInfo,
  activeEndpoint,
  launchState,
  updateCheck,
  uiLocked = false,
  busyLockReason = null,
  closeBlockedFlash = false,
  onThemeChange,
  onLanguageChange,
  onToggleSidebar,
  onOpenAccount,
  onOpenSettings,
  onOpenUpdates,
}: TitlebarProps) {
  const [maximized, setMaximized] = useState(false);
  const displayName = resolveAccountDisplayName(profile);
  const avatarInitial = displayName ? displayName.slice(0, 1).toUpperCase() : null;
  const shortHost = activeEndpoint.replace(/^https?:\/\//, '');

  const sessionPillLabel =
    launchState.phase === 'game_running'
      ? 'LIVE'
      : launchState.phase === 'proxy_only'
        ? `PROXY :${launchState.proxyPort ?? ''}`
        : launchState.phase === 'preparing'
          ? 'SYNC'
          : 'STANDBY';

  const handleMinimize = async () => {
    if (uiLocked) return;
    await minimizeWindow();
  };

  const handleToggleMaximize = async () => {
    if (uiLocked) return;
    await toggleMaximizeWindow();
    setMaximized((prev) => !prev);
  };

  const handleClose = async () => {
    if (uiLocked) return;
    await closeWindow();
  };

  const dragAttrs = uiLocked ? {} : { 'data-tauri-drag-region': '' };

  return (
    <header className={`bps-topbar ${uiLocked ? 'is-locked' : ''}`}>
      {/* Left Sidebar Toggle + Brand + Elevation Indicator */}
      <div className="bps-topbar-left" {...dragAttrs}>
        <button
          type="button"
          className={`bps-rail-toggle ${sidebarCollapsed ? 'is-collapsed' : ''}`}
          disabled={uiLocked}
          onClick={onToggleSidebar}
          aria-label={sidebarCollapsed ? 'Expand sidebar' : 'Collapse sidebar'}
          aria-pressed={sidebarCollapsed}
          title={uiLocked ? t('uiLockedHint') : sidebarCollapsed ? 'Expand sidebar' : 'Collapse sidebar'}
        >
          {sidebarCollapsed ? <PanelLeftOpen size={15} /> : <PanelLeftClose size={15} />}
        </button>

        <div className="bps-logo-lockup" {...dragAttrs}>
          <span className="bps-logo-star" aria-hidden="true">
            <img src="/bassaps/brand-star.svg" alt="" width={18} height={18} />
          </span>
          <strong className="bps-wordmark">
            BASS<b>APS</b>
          </strong>
          <span className="bps-ver-pill">v{appInfo?.version?.split('-')[0] ?? '1.2.5'}</span>
        </div>

        {uiLocked && (
          <span
            className={`bps-lock-pill ${closeBlockedFlash ? 'is-flashing' : ''}`}
            role="status"
            title={busyLockReason ?? t('uiLockedHint')}
          >
            <Lock size={12} />
            <span>{t('uiLockedBadge')}</span>
          </span>
        )}

        {!uiLocked && updateCheck?.updateAvailable && updateCheck.latestVersion && (
          <button
            type="button"
            className="bps-update-pill"
            onClick={onOpenUpdates}
            title={`${t('aboutUpdateAvailable')}: ${updateCheck.latestVersion}`}
          >
            <Download size={12} />
            <span>
              {t('updatePillLabel')} {updateCheck.latestVersion}
            </span>
          </button>
        )}

        {appInfo &&
          (appInfo.isElevated ? (
            <span className="bps-elev-chip is-admin" title="Administrator mode active">
              <ShieldCheck size={12} />
              <span>ADMIN</span>
            </span>
          ) : (
            <button
              type="button"
              className="bps-elev-chip is-standard"
              disabled={uiLocked}
              onClick={() => void reopenAsAdmin()}
              title={uiLocked ? t('uiLockedHint') : 'Restart as Administrator'}
            >
              <ShieldAlert size={12} />
              <span>ELEVATE</span>
            </button>
          ))}
      </div>

      {/* Center Interactive Endpoint Status Pill */}
      <div className="bps-topbar-center" {...dragAttrs}>
        <button
          type="button"
          className={`bps-endpoint-pill phase-${launchState.phase}`}
          disabled={uiLocked}
          onClick={onOpenSettings}
          title={uiLocked ? t('uiLockedHint') : t('settings')}
        >
          <span className={`bps-dot phase-${launchState.phase}`} aria-hidden="true" />
          <span className="bps-endpoint-pill-host">{shortHost}</span>
          <span className="bps-endpoint-pill-tag">{sessionPillLabel}</span>
        </button>
      </div>

      {/* Right Custom Segmented Controls + Account + Y2K Jewel Window Capsule */}
      <div className="bps-topbar-right">
        <div className="bps-seg-group" role="group" aria-label="Theme">
          {(
            [
              { id: 'system', label: t('themeSystem'), icon: Monitor },
              { id: 'light', label: t('themeLight'), icon: Sun },
              { id: 'dark', label: t('themeDark'), icon: Moon },
            ] as const
          ).map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              type="button"
              className={`bps-seg-btn ${theme === id ? 'is-active' : ''}`}
              disabled={uiLocked}
              aria-pressed={theme === id}
              aria-label={label}
              title={uiLocked ? t('uiLockedHint') : label}
              onClick={() => onThemeChange(id)}
            >
              <Icon size={14} />
            </button>
          ))}
        </div>

        <div className="bps-seg-group" role="group" aria-label="Language">
          {(['ja', 'en'] as const).map((code) => (
            <button
              key={code}
              type="button"
              className={`bps-seg-btn bps-seg-lang ${language === code ? 'is-active' : ''}`}
              disabled={uiLocked}
              aria-pressed={language === code}
              title={uiLocked ? t('uiLockedHint') : undefined}
              onClick={() => onLanguageChange(code)}
            >
              {code.toUpperCase()}
            </button>
          ))}
        </div>

        <button
          type="button"
          className={`bps-account-pill ${displayName ? 'is-signed-in' : ''}`}
          disabled={uiLocked}
          onClick={onOpenAccount}
          title={uiLocked ? t('uiLockedHint') : t('accountTitle')}
        >
          <span className="bps-avatar-ring" aria-hidden="true">
            {avatarInitial ? <span>{avatarInitial}</span> : <User size={13} />}
          </span>
          <span className="bps-account-pill-label">{displayName ?? t('accountLogin')}</span>
        </button>

        <button
          type="button"
          className="bps-settings-orb"
          disabled={uiLocked}
          onClick={onOpenSettings}
          aria-label={t('settings')}
          title={uiLocked ? t('uiLockedHint') : t('settings')}
        >
          <Settings size={15} />
        </button>

        {/* Y2K Pastel Jewel Capsule Window Controls */}
        <div
          className={`bps-win-capsule ${uiLocked ? 'is-locked' : ''}`}
          role="group"
          aria-label="Window controls"
        >
          <button
            type="button"
            className="bps-orb-ctrl is-min"
            disabled={uiLocked}
            onClick={() => void handleMinimize()}
            aria-label="Minimize"
            title={uiLocked ? t('uiLockedHint') : 'Minimize'}
          >
            <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
              <path
                d="M2.5 6.5h7"
                stroke="currentColor"
                strokeWidth="1.8"
                strokeLinecap="round"
              />
            </svg>
          </button>
          <button
            type="button"
            className="bps-orb-ctrl is-max"
            disabled={uiLocked}
            onClick={() => void handleToggleMaximize()}
            aria-label="Maximize"
            title={uiLocked ? t('uiLockedHint') : 'Maximize'}
          >
            {maximized ? (
              <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
                <rect
                  x="2.2"
                  y="4"
                  width="5.6"
                  height="5.6"
                  rx="1.5"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.6"
                />
                <path
                  d="M4.5 2.4h4.2a1.3 1.3 0 0 1 1.3 1.3v4.2"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.6"
                  strokeLinecap="round"
                />
              </svg>
            ) : (
              <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
                <rect
                  x="2.4"
                  y="2.4"
                  width="7.2"
                  height="7.2"
                  rx="2"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.7"
                />
              </svg>
            )}
          </button>
          <button
            type="button"
            className="bps-orb-ctrl is-close"
            disabled={uiLocked}
            onClick={() => void handleClose()}
            aria-label="Close"
            title={uiLocked ? t('uiLockedHint') : 'Close'}
          >
            <svg viewBox="0 0 12 12" width="10" height="10" aria-hidden="true">
              <path
                d="M3 3l6 6M9 3l-6 6"
                stroke="currentColor"
                strokeWidth="1.85"
                strokeLinecap="round"
              />
            </svg>
          </button>
        </div>
      </div>
    </header>
  );
}
