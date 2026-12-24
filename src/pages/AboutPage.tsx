import {
  CheckCircle2,
  Download,
  ExternalLink,
  Lock,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
} from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import servicesSnapshot from '../config/services.snapshot.json';
import {
  checkForUpdate,
  downloadAndApplyUpdate,
  emergencyResetProxy,
  fetchLatestRelease,
  getCaCertificateStatus,
  getSystemProxyStatus,
  listenUpdateProgress,
  openExternalUrl,
} from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import { evaluateReleaseFreshness, formatBytes } from '../lib/releases';
import { formatJstTimestamp } from '../lib/status';
import type {
  AppInfo,
  CaStatus,
  LatestReleaseSnapshot,
  LaunchStateSnapshot,
  SystemProxyStatus,
  UpdateCheckResult,
  UpdateProgressEvent,
} from '../types';

interface AboutPageProps {
  t: (key: TranslationKey) => string;
  appInfo: AppInfo | null;
  launchState: LaunchStateSnapshot;
  updateCheck: UpdateCheckResult | null;
  closeBlockedFlash?: boolean;
  onBusyLockChange?: (reason: string | null) => void;
  onUpdateCheckChange: (result: UpdateCheckResult | null) => void;
}

export function AboutPage({
  t,
  appInfo,
  launchState,
  updateCheck,
  closeBlockedFlash = false,
  onBusyLockChange,
  onUpdateCheckChange,
}: AboutPageProps) {
  const [release, setRelease] = useState<LatestReleaseSnapshot | null>(null);
  const [releaseError, setReleaseError] = useState<string | null>(null);
  const [loadingRelease, setLoadingRelease] = useState(true);
  const [caStatus, setCaStatus] = useState<CaStatus | null>(null);
  const [proxyStatus, setProxyStatus] = useState<SystemProxyStatus | null>(null);
  const [resetBusy, setResetBusy] = useState(false);
  const [updating, setUpdating] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgressEvent | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [preferredMode, setPreferredMode] = useState<'auto' | 'installer' | 'portable_zip'>('auto');

  const loadRelease = useCallback(async () => {
    setLoadingRelease(true);
    setReleaseError(null);
    try {
      const [snap, check] = await Promise.all([
        fetchLatestRelease(),
        checkForUpdate().catch(() => null),
      ]);
      setRelease(snap);
      if (check) onUpdateCheckChange(check);
    } catch (err) {
      setReleaseError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoadingRelease(false);
    }
  }, [onUpdateCheckChange]);

  const loadDiagnostics = useCallback(async () => {
    void getCaCertificateStatus().then(setCaStatus).catch(() => {});
    void getSystemProxyStatus().then(setProxyStatus).catch(() => {});
  }, []);

  useEffect(() => {
    void loadRelease();
    void loadDiagnostics();
  }, [loadRelease, loadDiagnostics]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void listenUpdateProgress((ev) => {
      if (!active) return;
      setUpdateProgress(ev);
      if (ev.stage === 'error') {
        setUpdateError(ev.message);
        setUpdating(false);
      }
    }).then((fn) => {
      if (active) unlisten = fn;
      else fn();
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    onBusyLockChange?.(updating ? t('aboutUpdateRunning') : null);
    return () => {
      onBusyLockChange?.(null);
    };
  }, [updating, onBusyLockChange, t]);

  const handleEmergencyReset = async () => {
    setResetBusy(true);
    try {
      const next = await emergencyResetProxy();
      setProxyStatus(next);
    } finally {
      setResetBusy(false);
    }
  };

  const handleAutoUpdate = async () => {
    setUpdating(true);
    setUpdateError(null);
    setUpdateProgress({
      stage: 'checking',
      downloadedBytes: 0,
      totalBytes: null,
      percent: null,
      message: t('aboutUpdateRunning'),
    });
    try {
      const preferInstaller =
        preferredMode === 'installer'
          ? true
          : preferredMode === 'portable_zip'
            ? false
            : undefined;
      await downloadAndApplyUpdate(preferInstaller);
    } catch (err) {
      setUpdateError(err instanceof Error ? err.message : String(err));
      setUpdating(false);
    }
  };

  const freshness = release ? evaluateReleaseFreshness(release) : null;
  const isGameRunning =
    launchState.phase === 'game_running' || launchState.phase === 'preparing';
  const effectiveKind =
    preferredMode === 'auto' ? (updateCheck?.updateKind ?? null) : preferredMode;
  const selectedAsset =
    effectiveKind === 'installer'
      ? (updateCheck?.installerAsset ?? release?.installerAsset ?? updateCheck?.selectedAsset ?? null)
      : effectiveKind === 'portable_zip'
        ? (updateCheck?.portableAsset ?? release?.recommendedAsset ?? updateCheck?.selectedAsset ?? null)
        : (updateCheck?.selectedAsset ?? release?.recommendedAsset ?? null);
  const hasBothUpdateModes = Boolean(updateCheck?.installerAsset && updateCheck?.portableAsset);
  const releaseNotes = updateCheck?.releaseNotes ?? release?.latest?.body ?? null;
  const canAutoUpdate = Boolean(
    updateCheck?.updateAvailable && selectedAsset?.digest && !isGameRunning,
  );

  return (
    <div className="bassaps-page bps-page-stack">
      <div className="bps-page-header">
        <div>
          <h1 className="bps-page-title">{t('aboutHeading')}</h1>
          <p className="bps-page-subtitle">{t('aboutSubheading')}</p>
        </div>
      </div>

      {updating &&
        createPortal(
          <div
            className="bps-busy-lock-overlay"
            role="dialog"
            aria-modal="true"
            aria-label={t('aboutUpdateRunning')}
          >
            <div
              className={`bassaps-panel bps-busy-lock-card ${closeBlockedFlash ? 'is-flashing' : ''}`}
            >
              <div className="bps-busy-lock-head">
                <span className="bps-lock-pill">
                  <Lock size={12} />
                  <span>{t('uiLockedBadge')}</span>
                </span>
                <RefreshCw size={16} className="bps-spin bps-muted" />
              </div>
              <h2 className="bps-busy-lock-title">{t('aboutUpdateRunning')}</h2>
              <p className="bps-busy-lock-desc">
                {closeBlockedFlash ? t('uiLockedCloseBlocked') : t('uiLockedOverlayDesc')}
              </p>
              {updateProgress && (
                <div className="bps-update-progress" role="status" aria-live="polite">
                  <div className="bps-update-progress-head">
                    <span className="bps-busy-lock-msg">{updateProgress.message}</span>
                    <span className="bps-mono">
                      {updateProgress.percent != null ? `${updateProgress.percent}%` : '...'}
                    </span>
                  </div>
                  <div className="bps-update-bar">
                    <div
                      className="bps-update-bar-fill"
                      style={{ width: `${updateProgress.percent ?? 25}%` }}
                    />
                  </div>
                </div>
              )}
            </div>
          </div>,
          document.body,
        )}

      {/* Release comparison & Verified Auto-Updater card */}
      <section className="bassaps-panel bassaps-release bps-card">
        <div className="bps-card-header">
          <div className="bps-title-with-icon">
            <h2 className="bps-card-title">{t('aboutLatestVersion')}</h2>
            {!releaseError &&
              updateCheck?.latestVersion &&
              (updateCheck.updateAvailable ? (
                <span className="bps-status-pill status-degraded">
                  {t('aboutUpdateAvailable')}
                </span>
              ) : (
                <span className="bps-status-pill status-operational">
                  <CheckCircle2 size={12} />
                  <span>{t('aboutUpdateLatestOk')}</span>
                </span>
              ))}
          </div>
          <button
            type="button"
            className="bps-ghost-btn"
            disabled={loadingRelease || updating}
            onClick={() => void loadRelease()}
          >
            <RefreshCw size={14} className={loadingRelease ? 'bps-spin' : ''} />
            <span>{t('refresh')}</span>
          </button>
        </div>

        <div className="bps-version-grid">
          <div className="bps-version-tile">
            <span className="bps-system">{t('aboutInstalledVersion')}</span>
            <strong className="bassaps-version">v{appInfo?.version ?? '1.2.3'}</strong>
            <small className="bps-mono bps-muted">
              {appInfo ? `${appInfo.platform} / ${appInfo.arch}` : 'windows / x86_64'}
            </small>
          </div>

          <div className="bps-version-tile">
            <span className="bps-system">{t('aboutLatestVersion')}</span>
            {releaseError ? (
              <span className="bps-error-text">{releaseError}</span>
            ) : release?.latest ? (
              <>
                <strong className="bassaps-version">{release.latest.version}</strong>
                <small className="bps-mono bps-muted">
                  {release.latest.tag} · {formatJstTimestamp(release.latest.publishedAt)}
                </small>
                {selectedAsset && (
                  <small className="bps-mono bps-muted">
                    {selectedAsset.name} ({formatBytes(selectedAsset.size)})
                    {effectiveKind
                      ? ` · ${
                          effectiveKind === 'installer'
                            ? t('aboutUpdateModeInstaller')
                            : t('aboutUpdateModeZip')
                        }`
                      : ''}
                  </small>
                )}
              </>
            ) : (
              <span className="bps-muted">--</span>
            )}
          </div>
        </div>

        {freshness === 'stale' && (
          <div className="bps-inline-alert">{t('aboutReleaseStale')}</div>
        )}
        {updateCheck?.updateAvailable && isGameRunning && (
          <div className="bps-inline-alert">{t('aboutUpdateGameBlocked')}</div>
        )}
        {updateCheck?.updateAvailable && selectedAsset && !selectedAsset.digest && (
          <div className="bps-inline-alert">{t('aboutUpdateNoDigest')}</div>
        )}

        {updateProgress && updating && (
          <div className="bps-update-progress" role="status" aria-live="polite">
            <div className="bps-update-progress-head">
              <span>{updateProgress.message}</span>
              <span className="bps-mono">
                {updateProgress.percent != null ? `${updateProgress.percent}%` : '...'}
              </span>
            </div>
            <div className="bps-update-bar">
              <div
                className="bps-update-bar-fill"
                style={{ width: `${updateProgress.percent ?? 25}%` }}
              />
            </div>
          </div>
        )}

        {updateError && (
          <div className="bps-feedback is-error" role="alert">
            {updateError}
          </div>
        )}

        {updateCheck?.updateAvailable && hasBothUpdateModes && (
          <div className="bps-update-mode-row">
            <span className="bps-system">{t('aboutUpdateModeLabel')}</span>
            <div className="bps-filter-pills" role="group" aria-label={t('aboutUpdateModeLabel')}>
              <button
                type="button"
                className={`bps-filter-pill ${effectiveKind === 'installer' ? 'is-active' : ''}`}
                disabled={updating}
                onClick={() => setPreferredMode('installer')}
              >
                {t('aboutUpdateModeInstaller')}
              </button>
              <button
                type="button"
                className={`bps-filter-pill ${effectiveKind === 'portable_zip' ? 'is-active' : ''}`}
                disabled={updating}
                onClick={() => setPreferredMode('portable_zip')}
              >
                {t('aboutUpdateModeZip')}
              </button>
            </div>
          </div>
        )}

        {releaseNotes && (
          <details className="bps-release-notes">
            <summary>{t('aboutUpdateNotes')}</summary>
            <pre>{releaseNotes}</pre>
          </details>
        )}

        <p className="bps-muted">{t('aboutReleaseUpToDate')}</p>

        <div className="bps-step-actions">
          {updateCheck?.updateAvailable && (
            <button
              type="button"
              className="btn btn-primary bps-btn-sm"
              disabled={!canAutoUpdate || updating}
              onClick={() => void handleAutoUpdate()}
            >
              <Download size={14} />
              <span>{updating ? t('aboutUpdateRunning') : t('aboutUpdateNow')}</span>
            </button>
          )}
          <button
            type="button"
            className={
              updateCheck?.updateAvailable
                ? 'btn btn-outline bps-btn-sm'
                : 'btn btn-primary bps-btn-sm'
            }
            onClick={() => void openExternalUrl(servicesSnapshot.services.download.url)}
          >
            <span>{t('aboutOpenDownload')}</span>
            <ExternalLink size={14} />
          </button>
          <button
            type="button"
            className="btn btn-outline bps-btn-sm"
            onClick={() => void openExternalUrl(servicesSnapshot.distribution.launcherReleases)}
          >
            <span>{t('aboutOpenReleases')}</span>
            <ExternalLink size={14} />
          </button>
        </div>
      </section>

      {/* Diagnostics */}
      <section className="bassaps-panel bps-card">
        <h2 className="bps-card-title">{t('aboutDiagTitle')}</h2>
        <div className="bps-diag-grid">
          <div className="bps-diag-item">
            <span className="bps-system">{t('aboutCaLabel')}</span>
            <div className="bps-badge-inline">
              {caStatus?.installedInUserStore ? (
                <>
                  <ShieldCheck size={16} className="bps-icon-ok" />
                  <span>{t('aboutCaInstalled')}</span>
                </>
              ) : (
                <>
                  <ShieldAlert size={16} />
                  <span>{t('aboutCaNotInstalled')}</span>
                </>
              )}
            </div>
            {caStatus?.certPath && <code className="bps-path-code">{caStatus.certPath}</code>}
          </div>

          <div className="bps-diag-item">
            <span className="bps-system">{t('aboutProxyLabel')}</span>
            <strong>
              {proxyStatus?.proxyEnable ? t('aboutProxyEnabled') : t('aboutProxyDisabled')}
            </strong>
            {proxyStatus?.proxyServer && (
              <code className="bps-path-code">{proxyStatus.proxyServer}</code>
            )}
          </div>
        </div>
        <div>
          <button
            type="button"
            className="btn btn-outline bps-btn-sm"
            disabled={resetBusy}
            onClick={() => void handleEmergencyReset()}
          >
            {t('aboutEmergencyReset')}
          </button>
        </div>
      </section>

      {/* Licenses & Attributions */}
      <section className="bassaps-panel bps-card">
        <h2 className="bps-card-title">{t('aboutLicensesTitle')}</h2>
        <p className="bps-muted">{t('aboutLicensesDesc')}</p>
        <ul className="bps-license-list">
          <li>
            <strong>BASSAPS Launcher</strong> — GNU General Public License v3.0 (GPL-3.0)
          </li>
          <li>
            <strong>Grasscutters/Cultivation</strong> — Apache License 2.0 (Adapted proxy, CA &amp; Windows system proxy core)
          </li>
          <li>
            <strong>Tauri v2 / hudsucker / rcgen / Three.js / React / Lucide</strong> — Apache-2.0 / MIT
          </li>
          <li>
            <strong>TwintailTeam/hdiffpatch-rs (sisong/HDiffPatch) / sevenz-rust2 / zstd</strong> — MIT / Apache-2.0 (Pure-Rust HDiff / LDiff / 7z patch engine)
          </li>
          <li>
            <strong>BASSAPS Design System Fonts</strong> — Space Grotesk, Fredoka, M PLUS Rounded 1c, JetBrains Mono (SIL OFL 1.1)
          </li>
        </ul>
        <div className="bps-step-actions">
          <button
            type="button"
            className="bps-ext-link"
            onClick={() => void openExternalUrl('https://github.com/Grasscutters/Cultivation')}
          >
            <span>Grasscutters/Cultivation</span>
            <ExternalLink size={12} />
          </button>
          <button
            type="button"
            className="bps-ext-link"
            onClick={() => void openExternalUrl(servicesSnapshot.distribution.launcherRepository)}
          >
            <span>BassaPS/bassaps-launcher</span>
            <ExternalLink size={12} />
          </button>
        </div>
      </section>
    </div>
  );
}
