import { ExternalLink, RefreshCw } from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import servicesSnapshot from '../config/services.snapshot.json';
import { fetchPlatformStatus, openExternalUrl } from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import { evaluateStatusSnapshot, formatJstTimestamp } from '../lib/status';
import type { ServiceStatusKind, StatusSnapshot } from '../types';

interface StatusCardProps {
  t: (key: TranslationKey) => string;
  onOverallStatusChange?: (status: ServiceStatusKind) => void;
}

const POLL_INTERVAL_MS = 60_000;

function statusLabelKey(status: ServiceStatusKind): TranslationKey {
  switch (status) {
    case 'operational':
      return 'statusOperational';
    case 'degraded':
      return 'statusDegraded';
    case 'partial_outage':
      return 'statusPartialOutage';
    case 'major_outage':
      return 'statusMajorOutage';
    case 'maintenance':
      return 'statusMaintenance';
    case 'not_monitored':
      return 'statusNotMonitored';
    default:
      return 'statusUnknown';
  }
}

export function StatusCard({ t, onOverallStatusChange }: StatusCardProps) {
  const [snapshot, setSnapshot] = useState<StatusSnapshot | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [nowMs, setNowMs] = useState(() => Date.now());
  const generationRef = useRef(0);
  const lastAttemptRef = useRef(0);

  const load = useCallback(async () => {
    const gen = ++generationRef.current;
    lastAttemptRef.current = Date.now();
    setLoading(true);
    try {
      const next = await fetchPlatformStatus();
      if (gen !== generationRef.current) return;
      setSnapshot(next);
      setError(null);
      setNowMs(Date.now());
    } catch (err) {
      if (gen !== generationRef.current) return;
      setError(err instanceof Error ? err.message : String(err));
      setNowMs(Date.now());
    } finally {
      if (gen === generationRef.current) {
        setLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    const startTimer = window.setTimeout(() => {
      void load();
    }, 0);

    const pollTimer = window.setInterval(() => {
      if (!document.hidden) {
        void load();
      }
    }, POLL_INTERVAL_MS);

    const tickTimer = window.setInterval(() => {
      if (!document.hidden) {
        setNowMs(Date.now());
      }
    }, 30_000);

    const onVisibility = () => {
      if (!document.hidden) {
        const elapsed = Date.now() - lastAttemptRef.current;
        setNowMs(Date.now());
        if (elapsed >= POLL_INTERVAL_MS) {
          void load();
        }
      }
    };
    document.addEventListener('visibilitychange', onVisibility);

    return () => {
      generationRef.current += 1;
      window.clearTimeout(startTimer);
      window.clearInterval(pollTimer);
      window.clearInterval(tickTimer);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  }, [load]);

  const evaluated = useMemo(
    () => (snapshot ? evaluateStatusSnapshot(snapshot, nowMs) : null),
    [snapshot, nowMs],
  );

  useEffect(() => {
    if (evaluated && onOverallStatusChange) {
      onOverallStatusChange(evaluated.overallStatus);
    }
  }, [evaluated, onOverallStatusChange]);

  const overall = evaluated?.overallStatus ?? 'unknown';

  return (
    <section className="bassaps-panel bassaps-platform-status bps-card">
      <div className="bps-card-header">
        <div>
          <h2 className="bps-card-title">{t('serviceStatusTitle')}</h2>
          <p className="bps-card-sub">
            {t('overallStatusLabel')}
            {evaluated?.updatedAt ? ` · ${formatJstTimestamp(evaluated.updatedAt)}` : ''}
          </p>
        </div>
        <div className="bps-card-header-right">
          <span className={`bps-status-badge status-${overall}`}>
            <span className="bps-dot" aria-hidden="true" />
            {t(statusLabelKey(overall))}
          </span>
          <button
            type="button"
            className="bps-ghost-btn"
            onClick={() => void load()}
            disabled={loading}
          >
            <RefreshCw size={14} className={loading ? 'bps-spin' : ''} />
            <span>{t('refresh')}</span>
          </button>
        </div>
      </div>

      {error && (
        <div className="bps-inline-alert" role="status">
          <strong>{t('statusFetchFailed')}</strong>
          {snapshot ? ` — ${t('statusPreviousResult')}` : ''}
        </div>
      )}

      {!evaluated && loading ? (
        <p className="bps-muted">{t('statusLoading')}</p>
      ) : (
        <div className="bassaps-platform-rows bps-status-grid">
          {(evaluated?.rows ?? [
            { id: 'm7h-http', label: 'M7H HTTP', expectedProbe: 'http' as const, effectiveStatus: 'unknown' as const, lastCheckedAt: null, responseTimeMs: null, insufficientSamples: true, uptime24h: null },
            { id: 'm7h-game', label: 'M7H Game UDP', expectedProbe: 'udp' as const, effectiveStatus: 'unknown' as const, lastCheckedAt: null, responseTimeMs: null, insufficientSamples: true, uptime24h: null },
            { id: 'account', label: 'Account Portal', expectedProbe: 'http' as const, effectiveStatus: 'unknown' as const, lastCheckedAt: null, responseTimeMs: null, insufficientSamples: true, uptime24h: null },
            { id: 'docs', label: 'Documentation', expectedProbe: 'http' as const, effectiveStatus: 'unknown' as const, lastCheckedAt: null, responseTimeMs: null, insufficientSamples: true, uptime24h: null },
          ]).map((row) => (
            <div key={row.id} className="bps-status-cell">
              <div className="bps-status-cell-top">
                <span className="bps-status-name">{row.label}</span>
                <span className={`bps-status-pill status-${row.effectiveStatus}`}>
                  {t(statusLabelKey(row.effectiveStatus))}
                </span>
              </div>
              <small className="bps-muted">
                {row.lastCheckedAt ? formatJstTimestamp(row.lastCheckedAt) : t('statusNoData')}
                {' · '}
                {row.insufficientSamples
                  ? t('statusInsufficientSamples')
                  : row.uptime24h !== null
                    ? `${row.uptime24h.toFixed(1)}%`
                    : t('statusNoData')}
                {row.responseTimeMs !== null ? ` · ${Math.round(row.responseTimeMs)}ms` : ''}
              </small>
            </div>
          ))}
        </div>
      )}

      <div className="bps-card-footer">
        <small className="bps-muted">{t('statusDisclaimer')}</small>
        <button
          type="button"
          className="bps-ext-link"
          onClick={() => void openExternalUrl(servicesSnapshot.services.status.url)}
        >
          <span>{t('statusOpenSite')}</span>
          <ExternalLink size={12} />
        </button>
      </div>
    </section>
  );
}
