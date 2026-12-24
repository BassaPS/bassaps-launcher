import { LoaderCircle, Lock } from 'lucide-react';
import { createPortal } from 'react-dom';
import type { TranslationKey } from '../lib/i18n';

interface OperationLockOverlayProps {
  open: boolean;
  t: (key: TranslationKey) => string;
  title: string;
  closeBlockedFlash?: boolean;
  stageLabel?: string | null;
  percent?: number | null;
  current?: number | null;
  total?: number | null;
  currentFile?: string | null;
  detailMessage?: string | null;
}

function truncateMiddlePath(path: string, maxLen = 58): string {
  if (path.length <= maxLen) return path;
  const keepHead = 20;
  const keepTail = maxLen - keepHead - 1;
  return `${path.slice(0, keepHead)}…${path.slice(path.length - keepTail)}`;
}

export function OperationLockOverlay({
  open,
  t,
  title,
  closeBlockedFlash = false,
  stageLabel = null,
  percent = null,
  current = null,
  total = null,
  currentFile = null,
  detailMessage = null,
}: OperationLockOverlayProps) {
  if (!open) return null;

  const hasCount =
    typeof current === 'number' && typeof total === 'number' && total > 0 && current >= 0;
  const hasPercent = typeof percent === 'number' && Number.isFinite(percent);
  const clampedPercent = hasPercent ? Math.max(0, Math.min(100, Math.round(percent))) : null;
  const indeterminate = !hasPercent || (clampedPercent === 0 && !hasCount);
  const barWidth = indeterminate
    ? '32%'
    : `${Math.max(clampedPercent ?? 0, hasCount && (current ?? 0) > 0 ? 2 : 0)}%`;

  return createPortal(
    <div
      className="bps-busy-lock-overlay"
      role="dialog"
      aria-modal="true"
      aria-label={title}
    >
      <div className={`bps-busy-lock-card ${closeBlockedFlash ? 'is-flashing' : ''}`}>
        <div className="bps-busy-lock-accent" aria-hidden="true" />

        <div className="bps-busy-lock-head">
          <span className={`bps-lock-pill ${closeBlockedFlash ? 'is-flashing' : ''}`}>
            <Lock size={12} />
            <span>{t('uiLockedBadge')}</span>
          </span>
          <div className="bps-busy-lock-pct-group">
            {clampedPercent !== null && (
              <span className="bps-busy-lock-pct">{clampedPercent}%</span>
            )}
            <LoaderCircle size={18} className="bps-spin bps-busy-lock-spinner" aria-hidden="true" />
          </div>
        </div>

        <div className="bps-busy-lock-copy">
          <h2 className="bps-busy-lock-title">{title}</h2>
          <p className={`bps-busy-lock-desc ${closeBlockedFlash ? 'is-alert' : ''}`}>
            {closeBlockedFlash ? t('uiLockedCloseBlocked') : t('uiLockedOverlayDesc')}
          </p>
        </div>

        <div className="bps-lock-progress-box" role="status" aria-live="polite">
          <div className="bps-lock-progress-meta">
            <span className="bps-lock-stage-label">
              {stageLabel || detailMessage || title}
            </span>
            {hasCount && (
              <span className="bps-lock-count-pill">
                {(current ?? 0).toLocaleString()} / {(total ?? 0).toLocaleString()}
              </span>
            )}
          </div>

          <div className="bps-lock-bar-track">
            <div
              className={`bps-lock-bar-fill ${indeterminate ? 'is-indeterminate' : ''}`}
              style={{ width: barWidth }}
            />
          </div>

          {currentFile ? (
            <div className="bps-lock-file-chip" title={currentFile}>
              <code>{truncateMiddlePath(currentFile)}</code>
            </div>
          ) : (
            detailMessage &&
            stageLabel &&
            detailMessage !== stageLabel && (
              <div className="bps-lock-file-chip">
                <span>{detailMessage}</span>
              </div>
            )
          )}
        </div>
      </div>
    </div>,
    document.body,
  );
}
