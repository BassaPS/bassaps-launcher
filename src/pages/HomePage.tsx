import {
  BookOpen,
  Check,
  Copy,
  ExternalLink,
  FolderOpen,
  Play,
  Radio,
  Server,
  Square,
  TerminalSquare,
  UserPlus,
  Wrench,
} from 'lucide-react';
import { useState } from 'react';
import servicesSnapshot from '../config/services.snapshot.json';
import { StarRailStage } from '../components/StarRailStage';
import { StatusCard } from '../components/StatusCard';
import { openExternalUrl } from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import type {
  LauncherConfig,
  LaunchStateSnapshot,
  PageId,
  ServiceStatusKind,
  SrToolsRelayStatus,
} from '../types';

interface HomePageProps {
  t: (key: TranslationKey) => string;
  config: LauncherConfig;
  activeEndpoint: string;
  launchState: LaunchStateSnapshot;
  relayStatus: SrToolsRelayStatus;
  overallStatus: ServiceStatusKind;
  onOverallStatusChange: (status: ServiceStatusKind) => void;
  onPickExe: () => Promise<void>;
  onLaunchGame: () => Promise<void>;
  onStartProxyOnly: () => Promise<void>;
  onStopSession: () => Promise<void>;
  onStartRelay: () => Promise<void>;
  onStopRelay: () => Promise<void>;
  onOpenSettings: () => void;
  onNavigate: (page: PageId) => void;
}

function basenameOf(filePath: string | null): string | null {
  if (!filePath) return null;
  const parts = filePath.split(/[\\/]/);
  return parts[parts.length - 1] || filePath;
}

export function HomePage({
  t,
  config,
  activeEndpoint,
  launchState,
  relayStatus,
  overallStatus,
  onOverallStatusChange,
  onPickExe,
  onLaunchGame,
  onStartProxyOnly,
  onStopSession,
  onStartRelay,
  onStopRelay,
  onOpenSettings,
  onNavigate,
}: HomePageProps) {
  const [copied, setCopied] = useState(false);
  const [relayBusy, setRelayBusy] = useState(false);

  const isBusy =
    launchState.phase === 'preparing' || launchState.phase === 'cleaning_up';
  const isActive =
    launchState.phase === 'game_running' || launchState.phase === 'proxy_only';

  const presetLabel =
    config.serverPreset === 'local'
      ? t('presetLocal')
      : config.serverPreset === 'custom'
        ? t('presetCustom')
        : t('presetBassaps');

  const exeName = basenameOf(config.gameExePath);

  const launchStatusText =
    launchState.phase === 'game_running'
      ? t('statusGameRunning')
      : launchState.phase === 'proxy_only'
        ? t('statusProxyRunning')
        : launchState.phase === 'preparing'
          ? t('launchPreparing')
          : config.gameExePath
            ? t('statusReady')
            : t('statusNeedExe');

  const handleToggleRelay = async () => {
    setRelayBusy(true);
    try {
      if (relayStatus.running) {
        await onStopRelay();
      } else {
        await onStartRelay();
      }
    } finally {
      setRelayBusy(false);
    }
  };

  const handleCopyRelay = async () => {
    if (!relayStatus.relayUrl) return;
    try {
      await navigator.clipboard.writeText(relayStatus.relayUrl);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      /* ignore */
    }
  };

  return (
    <div className="bps-home-canvas">
      {/* Unified Cinematic 3D Stage & Floating Action Dock */}
      <section className="bps-cinematic-stage">
        <StarRailStage phase={launchState.phase} />

        <div className="bps-stage-scrim" aria-hidden="true" />

        <div className="bps-stage-content">
          {/* Top HUD Row */}
          <div className="bps-stage-hud-top">
            <span className="bps-hud-kicker">
              <span className="bps-kicker-star" aria-hidden="true">✦</span>
              {t('heroEyebrow')} // {t('gameSubtitle')}
            </span>
            <span className={`bps-hud-status status-${overallStatus}`}>
              <span className="bps-dot" aria-hidden="true" />
              <span>BASSAPS NETWORK</span>
            </span>
          </div>

          {/* Center Display Typography */}
          <div className="bps-stage-hero-copy">
            <h1 className="bps-stage-title">{t('gameTitle')}</h1>
            <p className="bps-stage-lead">{t('heroDesc')}</p>
            <div className="bps-stage-live-line">
              <span className={`bps-dot phase-${launchState.phase}`} aria-hidden="true" />
              <span>{launchStatusText}</span>
              {launchState.proxyPort && (
                <code className="bps-stage-port">127.0.0.1:{launchState.proxyPort}</code>
              )}
            </div>
            {launchState.error && (
              <div className="bps-stage-error" role="alert">
                {launchState.error}
              </div>
            )}
          </div>

          {/* Bottom Floating Glass Action Dock */}
          <div className="bps-action-dock">
            <div className="bps-dock-chips">
              <button
                type="button"
                className={`bps-dock-chip ${!config.gameExePath ? 'is-warning' : ''}`}
                onClick={() => void onPickExe()}
                title={config.gameExePath ?? t('gameFileUnset')}
              >
                <FolderOpen size={15} />
                <span className="bps-dock-chip-body">
                  <small>{t('gameFileTitle')}</small>
                  <strong>{exeName ?? t('selectFile')}</strong>
                </span>
              </button>

              <button
                type="button"
                className="bps-dock-chip"
                onClick={onOpenSettings}
                title={activeEndpoint}
              >
                <Server size={15} />
                <span className="bps-dock-chip-body">
                  <small>{presetLabel}</small>
                  <strong>{activeEndpoint.replace(/^https?:\/\//, '')}</strong>
                </span>
              </button>
            </div>

            <div className="bps-dock-cta">
              {!isActive ? (
                <>
                  <button
                    type="button"
                    className="bps-dock-secondary"
                    disabled={isBusy}
                    onClick={() => void onStartProxyOnly()}
                    title={t('launchProxyOnly')}
                    aria-label={t('launchProxyOnly')}
                  >
                    <Radio size={17} />
                  </button>
                  <button
                    type="button"
                    className="bps-dock-primary"
                    disabled={isBusy || !config.gameExePath}
                    onClick={() => void onLaunchGame()}
                  >
                    <Play size={18} fill="currentColor" />
                    <span>{isBusy ? t('launchPreparing') : t('launchGame')}</span>
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="bps-dock-stop"
                  disabled={isBusy}
                  onClick={() => void onStopSession()}
                >
                  <Square size={16} fill="currentColor" />
                  <span>{t('launchStop')}</span>
                </button>
              )}
            </div>
          </div>
        </div>
      </section>

      {/* Lower 2-column Bento Grid */}
      <div className="bps-bento-grid">
        <div className="bps-bento-main">
          <StatusCard t={t} onOverallStatusChange={onOverallStatusChange} />
        </div>

        <div className="bps-bento-side">
          {/* Smart SRTools Quick Control Widget */}
          <section className="bps-glass-card">
            <div className="bps-card-header">
              <div className="bps-title-with-icon">
                <Wrench size={16} />
                <h2 className="bps-card-title">{t('toolsRelayTitle')}</h2>
              </div>
              <span
                className={`bps-status-pill ${relayStatus.running ? 'status-operational' : 'status-unknown'}`}
              >
                {relayStatus.running ? t('relayActive') : t('relayStopped')}
              </span>
            </div>

            <div className="bps-quick-relay-bar">
              <code>
                {relayStatus.relayUrl ??
                  (config.srtoolsRelayPort > 0
                    ? `http://127.0.0.1:${config.srtoolsRelayPort}`
                    : 'http://127.0.0.1:<auto>')}
              </code>
              <div className="bps-quick-relay-btns">
                {relayStatus.relayUrl && (
                  <button
                    type="button"
                    className="bps-mini-btn"
                    onClick={() => void handleCopyRelay()}
                    title={t('toolsCopyUrl')}
                  >
                    {copied ? <Check size={14} /> : <Copy size={14} />}
                  </button>
                )}
                <button
                  type="button"
                  className={`bps-mini-btn ${relayStatus.running ? 'is-stop' : 'is-start'}`}
                  disabled={relayBusy}
                  onClick={() => void handleToggleRelay()}
                >
                  {relayStatus.running ? t('toolsRelayStop') : t('toolsRelayStart')}
                </button>
              </div>
            </div>

            <div className="bps-quick-links">
              <button
                type="button"
                className="bps-chip-link is-featured"
                onClick={() =>
                  void openExternalUrl(
                    servicesSnapshot.services.srtools?.url ?? 'https://srtools.bassaps.com/',
                  )
                }
              >
                <span>BASSAPS SRTools</span>
                <ExternalLink size={12} />
              </button>
              <button
                type="button"
                className="bps-chip-link"
                onClick={() => onNavigate('tools')}
              >
                <span>{t('openToolsPage')}</span>
              </button>
              <button
                type="button"
                className="bps-chip-link"
                onClick={() => onNavigate('catalog')}
              >
                <TerminalSquare size={12} />
                <span>{t('homeCatalogCard')}</span>
              </button>
            </div>
          </section>

          {/* Compact Guide & Register Shortcut Bento */}
          <div className="bps-shortcut-pair">
            <button
              type="button"
              className="bps-shortcut-card"
              onClick={() => onNavigate('guide')}
            >
              <BookOpen size={18} />
              <strong>{t('setupGuide')}</strong>
              <span>{t('setupGuideDesc')}</span>
            </button>
            <button
              type="button"
              className="bps-shortcut-card"
              onClick={() => void openExternalUrl(servicesSnapshot.services.register.url)}
            >
              <UserPlus size={18} />
              <strong>{t('registerAccount')}</strong>
              <span>{t('registerAccountDesc')}</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
