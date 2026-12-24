import {
  Activity,
  BookOpen,
  Compass,
  Download,
  FileText,
  Home,
  Info,
  Megaphone,
  Newspaper,
  PackagePlus,
  TerminalSquare,
  UserCheck,
  Wrench,
} from 'lucide-react';
import servicesSnapshot from '../config/services.snapshot.json';
import { openExternalUrl } from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import type { LaunchStateSnapshot, PageId, SrToolsRelayStatus } from '../types';

interface SidebarProps {
  t: (key: TranslationKey) => string;
  activePage: PageId;
  collapsed: boolean;
  launchState: LaunchStateSnapshot;
  relayStatus: SrToolsRelayStatus;
  uiLocked?: boolean;
  onSelectPage: (page: PageId) => void;
}

const NAV_ITEMS: ReadonlyArray<{
  id: PageId;
  labelKey: TranslationKey;
  sub: string;
  icon: typeof Home;
}> = [
  { id: 'home', labelKey: 'navHome', sub: 'PLAY & HUB', icon: Home },
  { id: 'catalog', labelKey: 'navCatalog', sub: 'COMMANDS & ID', icon: TerminalSquare },
  { id: 'patches', labelKey: 'navPatches', sub: 'PATCH & LANG', icon: PackagePlus },
  { id: 'news', labelKey: 'navNews', sub: 'UPDATES', icon: Newspaper },
  { id: 'guide', labelKey: 'navGuide', sub: 'CHECKLIST', icon: BookOpen },
  { id: 'tools', labelKey: 'navTools', sub: 'SRTOOLS', icon: Wrench },
  { id: 'about', labelKey: 'navAbout', sub: 'SYSTEM', icon: Info },
];

const SERVICE_ICONS: Record<string, typeof Compass> = {
  portal: Compass,
  news: Megaphone,
  download: Download,
  docs: FileText,
  status: Activity,
  register: UserCheck,
};

const SERVICE_SHORT_LABELS: Record<string, { ja: string; en: string }> = {
  portal: { ja: 'Portal', en: 'Portal' },
  news: { ja: 'お知らせ', en: 'News' },
  download: { ja: '配布', en: 'Download' },
  docs: { ja: 'ガイド', en: 'Docs' },
  status: { ja: '稼働', en: 'Status' },
  register: { ja: '登録', en: 'Account' },
};

export function Sidebar({
  t,
  activePage,
  collapsed,
  launchState,
  relayStatus,
  uiLocked = false,
  onSelectPage,
}: SidebarProps) {
  const isEn = t('navHome') === 'Home';

  return (
    <aside
      className={`bps-rail ${collapsed ? 'is-collapsed' : ''} ${uiLocked ? 'is-locked' : ''}`}
      aria-label="Primary navigation"
    >
      <div className="bps-rail-top">
        {!collapsed && <div className="bps-rail-label">NAVIGATION</div>}
        <nav className="bps-rail-nav">
          {NAV_ITEMS.map(({ id, labelKey, sub, icon: Icon }) => {
            const active = activePage === id;
            const label = t(labelKey);
            return (
              <button
                key={id}
                type="button"
                className={`bps-rail-item ${active ? 'is-active' : ''}`}
                disabled={uiLocked}
                aria-current={active ? 'page' : undefined}
                aria-label={label}
                title={uiLocked ? t('uiLockedHint') : undefined}
                data-tooltip={collapsed && !uiLocked ? `${label} · ${sub}` : undefined}
                onClick={() => {
                  if (!uiLocked) onSelectPage(id);
                }}
              >
                <span className="bps-rail-indicator" aria-hidden="true" />
                <span className="bps-rail-icon">
                  <Icon size={18} />
                </span>
                {!collapsed && (
                  <span className="bps-rail-text">
                    <span className="bps-rail-title">{label}</span>
                    <span className="bps-rail-sub">{sub}</span>
                  </span>
                )}
              </button>
            );
          })}
        </nav>
      </div>

      <div className="bps-rail-bottom">
        {/* Live Local Engines Micro Telemetry */}
        <div className={`bps-rail-telemetry ${collapsed ? 'is-compact' : ''}`}>
          <div
            className="bps-rail-tel-row"
            title={`Proxy: ${launchState.proxyPort ? `127.0.0.1:${launchState.proxyPort}` : 'OFF'}`}
          >
            <span className={`bps-dot phase-${launchState.phase}`} aria-hidden="true" />
            {!collapsed && (
              <>
                <span>PROXY</span>
                <code>{launchState.proxyPort ? `:${launchState.proxyPort}` : 'OFF'}</code>
              </>
            )}
          </div>
          <div
            className="bps-rail-tel-row"
            title={`SRTools Relay: ${relayStatus.port ? `127.0.0.1:${relayStatus.port}` : 'OFF'}`}
          >
            <span
              className={`bps-dot ${relayStatus.running ? 'phase-game_running' : 'phase-idle'}`}
              aria-hidden="true"
            />
            {!collapsed && (
              <>
                <span>RELAY</span>
                <code>{relayStatus.port ? `:${relayStatus.port}` : 'OFF'}</code>
              </>
            )}
          </div>
        </div>

        {/* Network Quick Dock */}
        {!collapsed && <div className="bps-rail-label">BASSAPS NETWORK</div>}
        <div className={`bps-net-dock ${collapsed ? 'is-compact' : ''}`} aria-label="BASSAPS Services">
          {servicesSnapshot.navigation.map((item) => {
            const Icon = SERVICE_ICONS[item.id] ?? Compass;
            const short = SERVICE_SHORT_LABELS[item.id]
              ? isEn
                ? SERVICE_SHORT_LABELS[item.id].en
                : SERVICE_SHORT_LABELS[item.id].ja
              : item.label;
            return (
              <button
                key={item.id}
                type="button"
                className="bps-net-tile"
                disabled={uiLocked}
                title={uiLocked ? t('uiLockedHint') : `${short} (${item.url})`}
                aria-label={short}
                onClick={() => {
                  if (!uiLocked) void openExternalUrl(item.url);
                }}
              >
                <Icon size={14} />
                {!collapsed && <span>{short}</span>}
              </button>
            );
          })}
        </div>

        {!collapsed && (
          <div className="bps-rail-foot">
            <span>BASSAPS Launcher</span>
            <span>GPL-3.0</span>
          </div>
        )}
      </div>
    </aside>
  );
}
