import { useCallback, useEffect, useMemo, useState } from 'react';
import { AccountModal } from './components/AccountModal';
import { SettingsModal } from './components/SettingsModal';
import { Sidebar } from './components/Sidebar';
import { Titlebar } from './components/Titlebar';
import { createTranslator } from './lib/i18n';
import {
  DEFAULT_CONFIG,
  DEFAULT_LAUNCH_STATE,
  checkForUpdate,
  getAccountProfile,
  getAppInfo,
  getCaCertificateStatus,
  getConfig,
  getLaunchState,
  getSrToolsRelayStatus,
  launchGame,
  listenLaunchState,
  pickGameExecutable,
  resolveEffectiveServerUrl,
  saveConfig,
  sendAccountHeartbeat,
  startProxyOnly,
  startSrToolsRelay,
  stopSession,
  stopSrToolsRelay,
} from './lib/ipc';
import { AboutPage } from './pages/AboutPage';
import { CatalogPage } from './pages/CatalogPage';
import { GuidePage } from './pages/GuidePage';
import { HomePage } from './pages/HomePage';
import { NewsPage } from './pages/NewsPage';
import { PatchesPage } from './pages/PatchesPage';
import { ToolsPage } from './pages/ToolsPage';
import type {
  AccountProfile,
  AppInfo,
  AppLanguage,
  CaStatus,
  LauncherConfig,
  LaunchStateSnapshot,
  PageId,
  ServiceStatusKind,
  SrToolsRelayStatus,
  ThemeMode,
  UpdateCheckResult,
} from './types';

const HEARTBEAT_INTERVAL_MS = 4 * 60 * 1000; // 4 minutes per Register contract
const AUTO_UPDATE_INTERVAL_MS = 6 * 60 * 60 * 1000; // 6 hours background re-check

export function App() {
  const [page, setPage] = useState<PageId>('home');
  const [config, setConfig] = useState<LauncherConfig>(DEFAULT_CONFIG);
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [launchState, setLaunchState] = useState<LaunchStateSnapshot>(DEFAULT_LAUNCH_STATE);
  const [relayStatus, setRelayStatus] = useState<SrToolsRelayStatus>({
    running: false,
    port: null,
    relayUrl: null,
    targetUrl: null,
  });
  const [caStatus, setCaStatus] = useState<CaStatus | null>(null);
  const [profile, setProfile] = useState<AccountProfile | null>(null);
  const [overallStatus, setOverallStatus] = useState<ServiceStatusKind>('unknown');
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [accountOpen, setAccountOpen] = useState(false);
  const [updateCheck, setUpdateCheck] = useState<UpdateCheckResult | null>(null);

  const t = useMemo(() => createTranslator(config.language), [config.language]);
  const activeEndpoint = useMemo(() => resolveEffectiveServerUrl(config), [config]);

  const applyTheme = useCallback((mode: ThemeMode) => {
    window.BassapsAppearance?.apply(mode, true);
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | null = null;
    let active = true;

    void (async () => {
      try {
        const [loadedCfg, info, state, relay, ca, user] = await Promise.all([
          getConfig(),
          getAppInfo(),
          getLaunchState(),
          getSrToolsRelayStatus(),
          getCaCertificateStatus(),
          getAccountProfile().catch(() => null),
        ]);
        if (!active) return;
        setConfig(loadedCfg);
        setAppInfo(info);
        setLaunchState(state);
        setRelayStatus(relay);
        setCaStatus(ca);
        setProfile(user);
        applyTheme(loadedCfg.theme);
        document.documentElement.lang = loadedCfg.language;
        if (loadedCfg.autoCheckUpdates) {
          void checkForUpdate()
            .then((res) => {
              if (active) setUpdateCheck(res);
            })
            .catch(() => {});
        }
      } catch {
        /* fallback defaults already populated */
      }

      unlisten = await listenLaunchState((snapshot) => {
        if (active) setLaunchState(snapshot);
      });
    })();

    return () => {
      active = false;
      unlisten?.();
    };
  }, [applyTheme]);

  // 4-minute account heartbeat when signed in
  useEffect(() => {
    if (!profile) return;
    const timer = window.setInterval(() => {
      if (document.hidden) return;
      void sendAccountHeartbeat()
        .then((next) => setProfile(next))
        .catch(() => {});
    }, HEARTBEAT_INTERVAL_MS);
    return () => window.clearInterval(timer);
  }, [profile]);

  // Periodic 6-hour background update check when enabled and idle
  useEffect(() => {
    if (!config.autoCheckUpdates) return;
    const timer = window.setInterval(() => {
      if (document.hidden || launchState.phase === 'game_running') return;
      void checkForUpdate()
        .then((res) => setUpdateCheck(res))
        .catch(() => {});
    }, AUTO_UPDATE_INTERVAL_MS);
    return () => window.clearInterval(timer);
  }, [config.autoCheckUpdates, launchState.phase]);

  const persistConfig = useCallback(
    async (next: LauncherConfig) => {
      const saved = await saveConfig(next);
      setConfig(saved);
      applyTheme(saved.theme);
      document.documentElement.lang = saved.language;
      const relay = await getSrToolsRelayStatus();
      setRelayStatus(relay);
    },
    [applyTheme],
  );

  const handleThemeChange = (theme: ThemeMode) => {
    void persistConfig({ ...config, theme });
  };

  const handleLanguageChange = (language: AppLanguage) => {
    void persistConfig({ ...config, language });
  };

  const handleToggleSidebar = () => {
    void persistConfig({ ...config, sidebarCollapsed: !config.sidebarCollapsed });
  };

  const handlePickExe = async () => {
    const picked = await pickGameExecutable();
    if (!picked) return;
    await persistConfig({ ...config, gameExePath: picked });
  };

  const handleLaunchGame = async () => {
    try {
      const next = await launchGame();
      setLaunchState(next);
    } catch (err) {
      setLaunchState((prev) => ({
        ...prev,
        phase: 'failed',
        error: err instanceof Error ? err.message : String(err),
      }));
    }
  };

  const handleStartProxyOnly = async () => {
    try {
      const next = await startProxyOnly();
      setLaunchState(next);
    } catch (err) {
      setLaunchState((prev) => ({
        ...prev,
        phase: 'failed',
        error: err instanceof Error ? err.message : String(err),
      }));
    }
  };

  const handleStopSession = async () => {
    const next = await stopSession();
    setLaunchState(next);
  };

  const handleStartRelay = async () => {
    const next = await startSrToolsRelay();
    setRelayStatus(next);
  };

  const handleStopRelay = async () => {
    const next = await stopSrToolsRelay();
    setRelayStatus(next);
  };

  return (
    <div className="bps-shell">
      <Titlebar
        t={t}
        theme={config.theme}
        language={config.language}
        sidebarCollapsed={config.sidebarCollapsed}
        profile={profile}
        appInfo={appInfo}
        activeEndpoint={activeEndpoint}
        launchState={launchState}
        updateCheck={updateCheck}
        onThemeChange={handleThemeChange}
        onLanguageChange={handleLanguageChange}
        onToggleSidebar={handleToggleSidebar}
        onOpenAccount={() => setAccountOpen(true)}
        onOpenSettings={() => setSettingsOpen(true)}
        onOpenUpdates={() => setPage('about')}
      />

      <div className="bps-body">
        <Sidebar
          t={t}
          activePage={page}
          collapsed={config.sidebarCollapsed}
          launchState={launchState}
          relayStatus={relayStatus}
          onSelectPage={setPage}
        />

        <main className="bassaps-content bps-main">
          {page === 'home' && (
            <HomePage
              t={t}
              config={config}
              activeEndpoint={activeEndpoint}
              launchState={launchState}
              relayStatus={relayStatus}
              overallStatus={overallStatus}
              onOverallStatusChange={setOverallStatus}
              onPickExe={handlePickExe}
              onLaunchGame={handleLaunchGame}
              onStartProxyOnly={handleStartProxyOnly}
              onStopSession={handleStopSession}
              onStartRelay={handleStartRelay}
              onStopRelay={handleStopRelay}
              onOpenSettings={() => setSettingsOpen(true)}
              onNavigate={setPage}
            />
          )}

          {page === 'catalog' && (
            <CatalogPage t={t} language={config.language} profile={profile} />
          )}

          {page === 'patches' && (
            <PatchesPage
              t={t}
              config={config}
              launchState={launchState}
              onPickExe={handlePickExe}
            />
          )}

          {page === 'news' && <NewsPage t={t} language={config.language} />}

          {page === 'guide' && (
            <GuidePage
              t={t}
              config={config}
              caStatus={caStatus}
              profile={profile}
              onPickExe={handlePickExe}
              onCaUpdated={setCaStatus}
              onOpenSettings={() => setSettingsOpen(true)}
              onOpenAccount={() => setAccountOpen(true)}
            />
          )}

          {page === 'tools' && (
            <ToolsPage
              t={t}
              activeEndpoint={activeEndpoint}
              relayStatus={relayStatus}
              onStartRelay={handleStartRelay}
              onStopRelay={handleStopRelay}
            />
          )}

          {page === 'about' && (
            <AboutPage
              t={t}
              appInfo={appInfo}
              launchState={launchState}
              updateCheck={updateCheck}
              onUpdateCheckChange={setUpdateCheck}
            />
          )}
        </main>
      </div>

      <SettingsModal
        open={settingsOpen}
        t={t}
        config={config}
        onClose={() => setSettingsOpen(false)}
        onSave={persistConfig}
      />

      <AccountModal
        open={accountOpen}
        t={t}
        profile={profile}
        onClose={() => setAccountOpen(false)}
        onProfileChange={setProfile}
      />
    </div>
  );
}
