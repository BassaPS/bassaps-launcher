import { ExternalLink, RefreshCw, ShieldAlert, ShieldCheck } from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import servicesSnapshot from '../config/services.snapshot.json';
import {
  emergencyResetProxy,
  fetchLatestRelease,
  getCaCertificateStatus,
  getSystemProxyStatus,
  openExternalUrl,
} from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import { evaluateReleaseFreshness, formatBytes } from '../lib/releases';
import { formatJstTimestamp } from '../lib/status';
import type { AppInfo, CaStatus, LatestReleaseSnapshot, SystemProxyStatus } from '../types';

interface AboutPageProps {
  t: (key: TranslationKey) => string;
  appInfo: AppInfo | null;
}

export function AboutPage({ t, appInfo }: AboutPageProps) {
  const [release, setRelease] = useState<LatestReleaseSnapshot | null>(null);
  const [releaseError, setReleaseError] = useState<string | null>(null);
  const [loadingRelease, setLoadingRelease] = useState(true);
  const [caStatus, setCaStatus] = useState<CaStatus | null>(null);
  const [proxyStatus, setProxyStatus] = useState<SystemProxyStatus | null>(null);
  const [resetBusy, setResetBusy] = useState(false);

  const loadRelease = useCallback(async () => {
    setLoadingRelease(true);
    setReleaseError(null);
    try {
      const snap = await fetchLatestRelease();
      setRelease(snap);
    } catch (err) {
      setReleaseError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoadingRelease(false);
    }
  }, []);

  const loadDiagnostics = useCallback(async () => {
    void getCaCertificateStatus().then(setCaStatus).catch(() => {});
    void getSystemProxyStatus().then(setProxyStatus).catch(() => {});
  }, []);

  useEffect(() => {
    void loadRelease();
    void loadDiagnostics();
  }, [loadRelease, loadDiagnostics]);

  const handleEmergencyReset = async () => {
    setResetBusy(true);
    try {
      const next = await emergencyResetProxy();
      setProxyStatus(next);
    } finally {
      setResetBusy(false);
    }
  };

  const freshness = release ? evaluateReleaseFreshness(release) : null;

  return (
    <div className="bassaps-page bps-page-stack">
      <div className="bps-page-header">
        <div>
          <h1 className="bps-page-title">{t('aboutHeading')}</h1>
          <p className="bps-page-subtitle">{t('aboutSubheading')}</p>
        </div>
      </div>

      {/* Release comparison card */}
      <section className="bassaps-panel bassaps-release bps-card">
        <div className="bps-card-header">
          <h2 className="bps-card-title">{t('aboutLatestVersion')}</h2>
          <button
            type="button"
            className="bps-ghost-btn"
            disabled={loadingRelease}
            onClick={() => void loadRelease()}
          >
            <RefreshCw size={14} className={loadingRelease ? 'bps-spin' : ''} />
            <span>{t('refresh')}</span>
          </button>
        </div>

        <div className="bps-version-grid">
          <div className="bps-version-tile">
            <span className="bps-system">{t('aboutInstalledVersion')}</span>
            <strong className="bassaps-version">v{appInfo?.version ?? '2.0.0-alpha.1'}</strong>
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
                {release.recommendedAsset && (
                  <small className="bps-mono bps-muted">
                    {release.recommendedAsset.name} ({formatBytes(release.recommendedAsset.size)})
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
        <p className="bps-muted">{t('aboutReleaseUpToDate')}</p>

        <div className="bps-step-actions">
          <button
            type="button"
            className="btn btn-primary bps-btn-sm"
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
