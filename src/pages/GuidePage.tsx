import { CheckCircle2, Circle, ExternalLink, FolderOpen, ShieldCheck } from 'lucide-react';
import { useState } from 'react';
import servicesSnapshot from '../config/services.snapshot.json';
import { ensureAndInstallCa, openExternalUrl } from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import type { AccountProfile, CaStatus, LauncherConfig } from '../types';

interface GuidePageProps {
  t: (key: TranslationKey) => string;
  config: LauncherConfig;
  caStatus: CaStatus | null;
  profile: AccountProfile | null;
  onPickExe: () => Promise<void>;
  onCaUpdated: (next: CaStatus) => void;
  onOpenSettings: () => void;
  onOpenAccount: () => void;
}

export function GuidePage({
  t,
  config,
  caStatus,
  profile,
  onPickExe,
  onCaUpdated,
  onOpenSettings,
  onOpenAccount,
}: GuidePageProps) {
  const [busyCa, setBusyCa] = useState(false);
  const [caError, setCaError] = useState<string | null>(null);

  const handleInstallCa = async () => {
    setBusyCa(true);
    setCaError(null);
    try {
      const next = await ensureAndInstallCa(false);
      onCaUpdated(next);
    } catch (err) {
      setCaError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyCa(false);
    }
  };

  const steps = [
    {
      done: Boolean(profile),
      title: t('guideStep1Title'),
      desc: t('guideStep1Desc'),
      action: (
        <div className="bps-step-actions">
          <button type="button" className="btn btn-outline bps-btn-sm" onClick={onOpenAccount}>
            {t('accountLogin')}
          </button>
          <button
            type="button"
            className="btn btn-outline bps-btn-sm"
            onClick={() => void openExternalUrl(servicesSnapshot.services.register.url)}
          >
            {t('registerAccount')} <ExternalLink size={13} />
          </button>
        </div>
      ),
    },
    {
      done: Boolean(config.gameExePath),
      title: t('guideStep2Title'),
      desc: t('guideStep2Desc'),
      action: (
        <button
          type="button"
          className="btn btn-outline bps-btn-sm"
          onClick={() => void onPickExe()}
        >
          <FolderOpen size={14} /> {t('selectFile')}
        </button>
      ),
    },
    {
      done: Boolean(caStatus?.installedInUserStore),
      title: t('guideStep3Title'),
      desc: t('guideStep3Desc'),
      action: (
        <button
          type="button"
          className="btn btn-outline bps-btn-sm"
          disabled={busyCa}
          onClick={() => void handleInstallCa()}
        >
          <ShieldCheck size={14} /> {t('guideInstallCa')}
        </button>
      ),
    },
    {
      done: true,
      title: t('guideStep4Title'),
      desc: t('guideStep4Desc'),
      action: (
        <button type="button" className="btn btn-outline bps-btn-sm" onClick={onOpenSettings}>
          {t('settings')}
        </button>
      ),
    },
    {
      done: Boolean(config.gameExePath && caStatus?.installedInUserStore),
      title: t('guideStep5Title'),
      desc: t('guideStep5Desc'),
      action: null,
    },
  ];

  return (
    <div className="bassaps-page bps-page-stack">
      <div className="bps-page-header">
        <div>
          <h1 className="bps-page-title">{t('guideHeading')}</h1>
          <p className="bps-page-subtitle">{t('guideSubheading')}</p>
        </div>
        <button
          type="button"
          className="btn btn-primary bps-btn-sm"
          onClick={() => void openExternalUrl(servicesSnapshot.guides.gettingStarted)}
        >
          <span>{t('guideOpenDocs')}</span>
          <ExternalLink size={14} />
        </button>
      </div>

      {caError && (
        <div className="bps-feedback is-error" role="alert">
          {caError}
        </div>
      )}

      <div className="bps-guide-list">
        {steps.map((step) => (
          <section key={step.title} className="bassaps-panel bps-guide-step">
            <div className="bps-guide-step-head">
              <div className="bps-guide-step-title">
                {step.done ? (
                  <CheckCircle2 size={20} className="bps-icon-ok" />
                ) : (
                  <Circle size={20} className="bps-muted" />
                )}
                <h3>{step.title}</h3>
              </div>
              <span className={`bps-status-pill ${step.done ? 'status-operational' : 'status-unknown'}`}>
                {step.done ? t('guideDone') : t('guideActionNeeded')}
              </span>
            </div>
            <p className="bps-muted">{step.desc}</p>
            {step.action && <div>{step.action}</div>}
          </section>
        ))}
      </div>
    </div>
  );
}
