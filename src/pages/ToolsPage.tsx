import { Check, ChevronDown, Copy, ExternalLink, Play, ShieldCheck, Sparkles, Square } from 'lucide-react';
import { useState } from 'react';
import servicesSnapshot from '../config/services.snapshot.json';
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

const OFFICIAL_SRTOOLS_URL =
  servicesSnapshot.services.srtools?.url ?? 'https://srtools.bassaps.com/';

const LEGACY_EXTERNAL_TOOLS = [
  {
    name: 'SRTools (Punklorde)',
    url: 'https://srtools.punklorde.org/',
    descJa: '外部ビルドエディタ（要ローカルリレー）',
    descEn: 'External build editor (requires local relay)',
  },
  {
    name: 'Firefly SRTools',
    url: 'https://srtools.neonteam.dev/',
    descJa: '外部ビルドエディタ（/sr-tools, /sr-tools-export）',
    descEn: 'External build editor (/sr-tools, /sr-tools-export)',
  },
  {
    name: "Amazing's SRTools",
    url: 'https://srtools.pages.dev/',
    descJa: '代替 Web SRTools フロントエンド',
    descEn: 'Alternative web SRTools frontend',
  },
  {
    name: 'Firefly SRAnalysis',
    url: 'https://sranalysis.neonteam.dev/',
    descJa: '戦闘ログ ＆ ビルド解析ビューアー',
    descEn: 'Battle & build analysis viewer',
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
  const [showLegacy, setShowLegacy] = useState(relayStatus.running);

  const isEn = t('navHome') === 'Home';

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

      {/* Primary Card: Official BASSAPS SRTools (Seamless Direct Bridge) */}
      <section className="bassaps-panel bps-card">
        <div className="bps-card-header">
          <div>
            <div className="bps-tool-title-line">
              <h2 className="bps-card-title">BASSAPS SRTools</h2>
              <span className="bps-tool-primary-badge">
                {isEn ? 'OFFICIAL' : '公式・推奨'}
              </span>
            </div>
            <p className="bps-card-sub">
              {isEn
                ? 'Official build editor built directly for BassaPS-LunarCore. Sign in with your regular BassaPS account — no local relay, no manual URLs, instant two-way sync and automatic backups.'
                : 'BassaPS-LunarCore 専用の公式ビルドエディタです。ローカルリレーや URL 入力は不要。普段の BassaPS アカウントでログインするだけで、所持キャラ・装備の自動読込とワンクリック反映・自動バックアップが使えます。'}
            </p>
          </div>
          <span className="bps-status-badge status-operational">
            <span className="bps-dot" aria-hidden="true" />
            {isEn ? 'Direct Sync' : 'リレー不要'}
          </span>
        </div>

        <div className="bps-relay-grid">
          <div className="bps-relay-field">
            <span className="bps-system">{isEn ? 'OFFICIAL URL' : '公式 URL'}</span>
            <code>{OFFICIAL_SRTOOLS_URL}</code>
          </div>
          <div className="bps-relay-field">
            <span className="bps-system">{isEn ? 'FEATURES' : '対応機能'}</span>
            <small className="bps-muted">
              {isEn
                ? 'Two-way sync · Skill/Eidolon effects · 6-slot relic presets · Auto backup restore'
                : '双方向同期 ・ スキル/星魂効果表示 ・ 遺物6部位プリセット ・ 自動バックアップ復元'}
            </small>
          </div>
        </div>

        <div className="bps-relay-actions">
          <button
            type="button"
            className="btn btn-primary"
            onClick={() => void openExternalUrl(OFFICIAL_SRTOOLS_URL)}
          >
            <Sparkles size={15} />
            <span>{isEn ? 'Open BASSAPS SRTools' : 'BASSAPS SRTools を開く'}</span>
            <ExternalLink size={14} />
          </button>
          <span className="bps-muted" style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 12 }}>
            <ShieldCheck size={14} />
            {isEn ? 'No relay needed for official SRTools' : '公式 SRTools の利用にリレー起動は不要です'}
          </span>
        </div>
      </section>

      {/* Collapsible Legacy Section: External SRTools & Local Relay */}
      <section className="bassaps-panel bps-card">
        <div className="bps-card-header">
          <div>
            <h2 className="bps-card-title">
              {isEn ? 'External SRTools & Local Relay (Optional)' : '外部ツール ＆ ローカルリレー（任意）'}
            </h2>
            <p className="bps-card-sub">
              {isEn
                ? 'Only needed if you prefer third-party web SRTools or analysis viewers.'
                : '外部の SRTools サイトや戦闘解析ツールを併用したい場合のみ使用します。'}
            </p>
          </div>
          <button
            type="button"
            className="btn btn-outline bps-btn-sm"
            aria-expanded={showLegacy}
            onClick={() => setShowLegacy((v) => !v)}
          >
            <ChevronDown
              size={14}
              style={{
                transform: showLegacy ? 'rotate(180deg)' : 'none',
                transition: 'transform 150ms ease',
              }}
            />
            <span>{showLegacy ? (isEn ? 'Hide' : '閉じる') : isEn ? 'Show' : '開く'}</span>
          </button>
        </div>

        {showLegacy && (
          <div className="bps-page-stack" style={{ marginTop: 12 }}>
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
              <span
                className={`bps-status-badge ${relayStatus.running ? 'status-operational' : 'status-unknown'}`}
              >
                <span className="bps-dot" aria-hidden="true" />
                {relayStatus.running ? t('relayActive') : t('relayStopped')}
              </span>
            </div>

            <div className="bps-tool-quick-list">
              {LEGACY_EXTERNAL_TOOLS.map((tool) => (
                <button
                  key={tool.url}
                  type="button"
                  className="bps-tool-row"
                  onClick={() => void openExternalUrl(tool.url)}
                >
                  <div className="bps-tool-meta">
                    <div className="bps-tool-title-line">
                      <strong>{tool.name}</strong>
                    </div>
                    <small className="bps-muted">{isEn ? tool.descEn : tool.descJa}</small>
                  </div>
                  <ExternalLink size={15} />
                </button>
              ))}
            </div>
          </div>
        )}
      </section>
    </div>
  );
}
