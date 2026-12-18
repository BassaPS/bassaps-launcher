import { Check, Copy, ExternalLink, Play, Square } from 'lucide-react';
import { useState } from 'react';
import { openExternalUrl } from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import type { SrToolsRelayStatus } from '../types';

interface ToolsPageProps {
  t: (key: TranslationKey) => string;
  activeEndpoint: string;
  relayStatus: SrToolsRelayStatus;
  onStartRelay: () => Promise<void>;
  onStopRelay: () => Promise<void>;
}

const EXTERNAL_TOOLS = [
  {
    name: 'SRTools (Punklorde)',
    url: 'https://srtools.punklorde.org/',
    descJa: '推奨・メイン：BASSAPS サーバー標準対応のビルドエディタ ＆ JSON インポート／エクスポート',
    descEn: 'Recommended primary SRTools build editor & JSON import/export',
    primary: true,
  },
  {
    name: 'Firefly SRTools',
    url: 'https://srtools.neonteam.dev/',
    descJa: 'サブ・ビルドエディタ（/sr-tools, /sr-tools-export）',
    descEn: 'Alternative build editor (/sr-tools, /sr-tools-export)',
    primary: false,
  },
  {
    name: "Amazing's SRTools",
    url: 'https://srtools.pages.dev/',
    descJa: '代替 Web SRTools フロントエンド',
    descEn: 'Alternative web SRTools frontend',
    primary: false,
  },
  {
    name: 'Firefly SRAnalysis',
    url: 'https://sranalysis.neonteam.dev/',
    descJa: '戦闘ログ ＆ ビルド解析ビューアー',
    descEn: 'Battle & build analysis viewer',
    primary: false,
  },
];

export function ToolsPage({
  t,
  activeEndpoint,
  relayStatus,
  onStartRelay,
  onStopRelay,
}: ToolsPageProps) {
  const [busy, setBusy] = useState(false);
  const [copied, setCopied] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const handleToggle = async () => {
    setBusy(true);
    setError(null);
    try {
      if (relayStatus.running) {
        await onStopRelay();
      } else {
        await onStartRelay();
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCopy = async () => {
    if (!relayStatus.relayUrl) return;
    try {
      await navigator.clipboard.writeText(relayStatus.relayUrl);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      /* clipboard may be unavailable in test environments */
    }
  };

  return (
    <div className="bassaps-page bps-page-stack">
      <div className="bps-page-header">
        <div>
          <h1 className="bps-page-title">{t('toolsHeading')}</h1>
          <p className="bps-page-subtitle">{t('toolsSubheading')}</p>
        </div>
      </div>

      <section className="bassaps-panel bps-card">
        <div className="bps-card-header">
          <div>
            <h2 className="bps-card-title">{t('toolsRelayTitle')}</h2>
            <p className="bps-card-sub">{t('toolsRelayDesc')}</p>
          </div>
          <span
            className={`bps-status-badge ${relayStatus.running ? 'status-operational' : 'status-unknown'}`}
          >
            <span className="bps-dot" aria-hidden="true" />
            {relayStatus.running ? t('relayActive') : t('relayStopped')}
          </span>
        </div>

        <div className="bps-relay-grid">
          <div className="bps-relay-field">
            <span className="bps-system">{t('toolsRelayUrl')}</span>
            <div className="bps-copy-row">
              <code>{relayStatus.relayUrl ?? 'http://127.0.0.1:<port>'}</code>
              <button
                type="button"
                className="btn btn-outline bps-btn-sm"
                disabled={!relayStatus.relayUrl}
                onClick={() => void handleCopy()}
              >
                {copied ? <Check size={14} /> : <Copy size={14} />}
                <span>{copied ? t('toolsCopied') : t('toolsCopyUrl')}</span>
              </button>
            </div>
          </div>

          <div className="bps-relay-field">
            <span className="bps-system">{t('toolsRelayTarget')}</span>
            <code>{relayStatus.targetUrl ?? activeEndpoint}</code>
          </div>
        </div>

        {error && (
          <div className="bps-feedback is-error" role="alert">
            {error}
          </div>
        )}

        <div className="bps-relay-actions">
          <button
            type="button"
            className={relayStatus.running ? 'btn btn-outline' : 'btn btn-primary'}
            disabled={busy}
            onClick={() => void handleToggle()}
          >
            {relayStatus.running ? <Square size={15} /> : <Play size={15} />}
            <span>{relayStatus.running ? t('toolsRelayStop') : t('toolsRelayStart')}</span>
          </button>
        </div>
      </section>

      <section className="bassaps-panel bps-card">
        <div className="bps-card-header">
          <div>
            <h2 className="bps-card-title">{t('toolsExternalTitle')}</h2>
            <p className="bps-card-sub">{t('toolsExternalNote')}</p>
          </div>
        </div>
        <div className="bps-tool-quick-list">
          {EXTERNAL_TOOLS.map((tool) => {
            const isEn = t('navHome') === 'Home';
            return (
              <button
                key={tool.url}
                type="button"
                className={`bps-tool-row ${tool.primary ? 'is-primary' : ''}`}
                onClick={() => void openExternalUrl(tool.url)}
              >
                <div className="bps-tool-meta">
                  <div className="bps-tool-title-line">
                    <strong>{tool.name}</strong>
                    {tool.primary && (
                      <span className="bps-tool-primary-badge">
                        {isEn ? 'PRIMARY' : 'メイン'}
                      </span>
                    )}
                  </div>
                  <small className="bps-muted">{isEn ? tool.descEn : tool.descJa}</small>
                </div>
                <ExternalLink size={15} />
              </button>
            );
          })}
        </div>
      </section>
    </div>
  );
}
