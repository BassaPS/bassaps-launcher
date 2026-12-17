import { ExternalLink, LogOut, ShieldCheck, X } from 'lucide-react';
import { resolveAccountDisplayName } from './Titlebar';
import { useEffect, useRef, useState } from 'react';
import {
  cancelAccountLogin,
  logoutAccount,
  openExternalUrl,
  pollAccountLogin,
  startAccountLogin,
} from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import type { AccountProfile, DeviceFlowStarted } from '../types';

interface AccountModalProps {
  open: boolean;
  t: (key: TranslationKey) => string;
  profile: AccountProfile | null;
  onClose: () => void;
  onProfileChange: (next: AccountProfile | null) => void;
}

export function AccountModal({
  open,
  t,
  profile,
  onClose,
  onProfileChange,
}: AccountModalProps) {
  const [flow, setFlow] = useState<DeviceFlowStarted | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const pollTimerRef = useRef<number | null>(null);

  const stopPolling = () => {
    if (pollTimerRef.current !== null) {
      window.clearTimeout(pollTimerRef.current);
      pollTimerRef.current = null;
    }
  };

  useEffect(() => {
    if (!open) {
      stopPolling();
    }
    return () => stopPolling();
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  const schedulePoll = (delaySeconds: number) => {
    stopPolling();
    pollTimerRef.current = window.setTimeout(async () => {
      try {
        const res = await pollAccountLogin();
        if (res.status === 'approved' && res.profile) {
          setFlow(null);
          setError(null);
          onProfileChange(res.profile);
          return;
        }
        if (res.status === 'pending') {
          schedulePoll(delaySeconds);
          return;
        }
        if (res.status === 'slow_down') {
          schedulePoll(delaySeconds + 3);
          return;
        }
        setFlow(null);
        setError(res.message || res.status);
      } catch (err) {
        setFlow(null);
        setError(err instanceof Error ? err.message : String(err));
      }
    }, Math.max(delaySeconds, 5) * 1000);
  };

  const handleStartLogin = async () => {
    setBusy(true);
    setError(null);
    try {
      const started = await startAccountLogin();
      setFlow(started);
      schedulePoll(started.interval || 5);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCancel = async () => {
    stopPolling();
    setFlow(null);
    await cancelAccountLogin();
  };

  const handleLogout = async () => {
    setBusy(true);
    setError(null);
    try {
      await logoutAccount();
      onProfileChange(null);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="bps-modal-backdrop" role="presentation" onClick={onClose}>
      <div
        className="modal-box bps-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="account-dialog-title"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="bps-modal-header">
          <h2 id="account-dialog-title">{t('accountTitle')}</h2>
          <button
            type="button"
            className="bps-modal-close"
            onClick={onClose}
            aria-label={t('close')}
            title={t('close')}
          >
            <X size={15} strokeWidth={2.5} />
          </button>
        </div>

        <div className="bps-modal-body">
          {profile ? (
            <div className="bps-account-card">
              <div className="bps-account-badge">
                <ShieldCheck size={18} />
                <span>{t('accountSignedInAs')}</span>
              </div>
              <div className="bps-account-name">
                {resolveAccountDisplayName(profile) ?? 'BASSAPS User'}
              </div>
              <div className="bps-mono bps-muted">
                ID: {String(profile.id ?? profile.uid ?? '--')}
                {profile.role ? ` · ${profile.role}` : ''}
              </div>
              <div className="bps-modal-actions">
                <button
                  type="button"
                  className="btn btn-outline"
                  disabled={busy}
                  onClick={() => void handleLogout()}
                >
                  <LogOut size={15} /> {t('accountLogout')}
                </button>
              </div>
            </div>
          ) : flow ? (
            <div className="bps-device-flow">
              <p className="bps-muted">{t('accountWaiting')}</p>
              <div className="bps-code-box">
                <span className="bps-system">{t('accountCodeLabel')}</span>
                <strong className="bps-user-code">{flow.userCode}</strong>
              </div>
              <div className="bps-modal-actions">
                <button
                  type="button"
                  className="btn btn-outline"
                  onClick={() => void openExternalUrl(flow.verificationUri)}
                >
                  <ExternalLink size={15} /> {t('accountOpenAgain')}
                </button>
                <button
                  type="button"
                  className="btn btn-outline"
                  onClick={() => void handleCancel()}
                >
                  {t('accountCancel')}
                </button>
              </div>
            </div>
          ) : (
            <div className="bps-account-login">
              <p className="bps-muted">{t('accountHint')}</p>
              <div className="bps-modal-actions">
                <button
                  type="button"
                  className="btn btn-primary"
                  disabled={busy}
                  onClick={() => void handleStartLogin()}
                >
                  <ExternalLink size={15} /> {t('accountStartLogin')}
                </button>
              </div>
            </div>
          )}

          {error && (
            <div className="bps-feedback is-error" role="alert">
              {error}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
