import { RefreshCw, ShieldAlert, ShieldCheck, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import {
  emergencyResetProxy,
  ensureAndInstallCa,
  getCaCertificateStatus,
  getSystemProxyStatus,
} from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import type {
  AppLanguage,
  CaStatus,
  LauncherConfig,
  ServerPreset,
  SystemProxyStatus,
  ThemeMode,
} from '../types';

interface SettingsModalProps {
  open: boolean;
  t: (key: TranslationKey) => string;
  config: LauncherConfig;
  onClose: () => void;
  onSave: (next: LauncherConfig) => Promise<void>;
}

export function SettingsModal({ open, t, config, onClose, onSave }: SettingsModalProps) {
  const [draft, setDraft] = useState<LauncherConfig>(config);
  const [caStatus, setCaStatus] = useState<CaStatus | null>(null);
  const [proxyStatus, setProxyStatus] = useState<SystemProxyStatus | null>(null);
  const [saving, setSaving] = useState(false);
  const [busyAction, setBusyAction] = useState(false);
  const [feedback, setFeedback] = useState<{ kind: 'ok' | 'err'; text: string } | null>(null);

  useEffect(() => {
    if (!open) return;
    setDraft(config);
    setFeedback(null);
    void getCaCertificateStatus().then(setCaStatus).catch(() => {});
    void getSystemProxyStatus().then(setProxyStatus).catch(() => {});
  }, [open, config]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose();
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [open, onClose]);

  if (!open) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    setFeedback(null);
    try {
      await onSave(draft);
      setFeedback({ kind: 'ok', text: t('settingsSaved') });
    } catch (err) {
      setFeedback({
        kind: 'err',
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setSaving(false);
    }
  };

  const handleInstallCa = async (regenerate: boolean) => {
    setBusyAction(true);
    setFeedback(null);
    try {
      const next = await ensureAndInstallCa(regenerate);
      setCaStatus(next);
      setFeedback({ kind: 'ok', text: t('aboutCaInstalled') });
    } catch (err) {
      setFeedback({
        kind: 'err',
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusyAction(false);
    }
  };

  const handleEmergencyReset = async () => {
    setBusyAction(true);
    setFeedback(null);
    try {
      const next = await emergencyResetProxy();
      setProxyStatus(next);
      setFeedback({ kind: 'ok', text: t('aboutProxyDisabled') });
    } catch (err) {
      setFeedback({
        kind: 'err',
        text: err instanceof Error ? err.message : String(err),
      });
    } finally {
      setBusyAction(false);
    }
  };

  return (
    <div className="bps-modal-backdrop" role="presentation" onClick={onClose}>
      <div
        className="modal-box bps-modal"
        role="dialog"
        aria-modal="true"
        aria-labelledby="settings-dialog-title"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="bps-modal-header">
          <h2 id="settings-dialog-title">{t('settingsTitle')}</h2>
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

        <form onSubmit={(e) => void handleSubmit(e)} className="bps-form">
          <div className="bps-field">
            <label htmlFor="preset-select">{t('settingsServerPreset')}</label>
            <select
              id="preset-select"
              value={draft.serverPreset}
              onChange={(e) =>
                setDraft({ ...draft, serverPreset: e.target.value as ServerPreset })
              }
            >
              <option value="bassaps">{t('presetBassaps')} (http://hsr.bassaps.com:21000)</option>
              <option value="local">{t('presetLocal')} (127.0.0.1)</option>
              <option value="custom">{t('presetCustom')}</option>
            </select>
          </div>

          {draft.serverPreset === 'custom' && (
            <>
              <div className="bps-field">
                <label htmlFor="custom-url-input">{t('settingsCustomUrl')}</label>
                <input
                  id="custom-url-input"
                  type="url"
                  placeholder="http://hsr.bassaps.com:21000"
                  value={draft.customServerUrl}
                  onChange={(e) => setDraft({ ...draft, customServerUrl: e.target.value })}
                />
              </div>
              <label className="bps-checkbox-row">
                <input
                  type="checkbox"
                  checked={draft.sendLauncherTokenToCustomServer}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      sendLauncherTokenToCustomServer: e.target.checked,
                    })
                  }
                />
                <span>{t('settingsCustomSendToken')}</span>
              </label>
            </>
          )}

          <p className="bps-muted" style={{ margin: 0, fontSize: '12px' }}>
            {t('settingsTokenNote')}
          </p>

          {draft.serverPreset === 'local' && (
            <div className="bps-field">
              <label htmlFor="local-url-input">{t('settingsLocalUrl')}</label>
              <input
                id="local-url-input"
                type="url"
                placeholder="http://127.0.0.1:21000"
                value={draft.localServerUrl}
                onChange={(e) => setDraft({ ...draft, localServerUrl: e.target.value })}
              />
            </div>
          )}

          <div className="bps-field-row">
            <div className="bps-field">
              <label htmlFor="proxy-port-input">{t('settingsProxyPort')}</label>
              <input
                id="proxy-port-input"
                type="number"
                min={0}
                max={65535}
                value={draft.proxyPort}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    proxyPort: Math.max(0, Math.min(65535, Number(e.target.value) || 0)),
                  })
                }
              />
            </div>
            <div className="bps-field">
              <label htmlFor="relay-port-input">{t('settingsRelayPort')}</label>
              <input
                id="relay-port-input"
                type="number"
                min={0}
                max={65535}
                value={draft.srtoolsRelayPort}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    srtoolsRelayPort: Math.max(0, Math.min(65535, Number(e.target.value) || 0)),
                  })
                }
              />
            </div>
          </div>

          <div className="bps-field-row">
            <div className="bps-field">
              <label htmlFor="settings-theme">Theme</label>
              <select
                id="settings-theme"
                value={draft.theme}
                onChange={(e) => setDraft({ ...draft, theme: e.target.value as ThemeMode })}
              >
                <option value="system">{t('themeSystem')}</option>
                <option value="light">{t('themeLight')}</option>
                <option value="dark">{t('themeDark')}</option>
              </select>
            </div>
            <div className="bps-field">
              <label htmlFor="settings-lang">Language</label>
              <select
                id="settings-lang"
                value={draft.language}
                onChange={(e) => setDraft({ ...draft, language: e.target.value as AppLanguage })}
              >
                <option value="ja">日本語</option>
                <option value="en">English</option>
              </select>
            </div>
          </div>

          <label className="bps-checkbox-row">
            <input
              type="checkbox"
              checked={draft.autoCheckUpdates}
              onChange={(e) => setDraft({ ...draft, autoCheckUpdates: e.target.checked })}
            />
            <span>{t('settingsAutoCheckUpdates')}</span>
          </label>

          <div className="bps-diag-box">
            <div className="bps-diag-row">
              <span>{t('settingsCaActions')}</span>
              <span className="bps-badge-inline">
                {caStatus?.installedInUserStore ? (
                  <>
                    <ShieldCheck size={14} /> {t('aboutCaInstalled')}
                  </>
                ) : (
                  <>
                    <ShieldAlert size={14} /> {t('aboutCaNotInstalled')}
                  </>
                )}
              </span>
            </div>
            <div className="bps-diag-actions">
              <button
                type="button"
                className="btn btn-outline bps-btn-sm"
                disabled={busyAction}
                onClick={() => void handleInstallCa(false)}
              >
                {t('guideInstallCa')}
              </button>
              <button
                type="button"
                className="btn btn-outline bps-btn-sm"
                disabled={busyAction}
                onClick={() => void handleInstallCa(true)}
              >
                <RefreshCw size={14} /> {t('settingsCaRegen')}
              </button>
              <button
                type="button"
                className="btn btn-outline bps-btn-sm"
                disabled={busyAction}
                onClick={() => void handleEmergencyReset()}
              >
                {t('aboutEmergencyReset')}
                {proxyStatus?.proxyEnable ? ' (!)' : ''}
              </button>
            </div>
          </div>

          {feedback && (
            <div
              className={`bps-feedback ${feedback.kind === 'err' ? 'is-error' : 'is-success'}`}
              role="status"
            >
              {feedback.text}
            </div>
          )}

          <div className="bps-modal-actions">
            <button type="button" className="btn btn-outline" onClick={onClose}>
              {t('close')}
            </button>
            <button type="submit" className="btn btn-primary" disabled={saving}>
              {t('settingsSave')}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
}
