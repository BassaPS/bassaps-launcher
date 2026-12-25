import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { App } from '../App';
import { OperationLockOverlay } from '../components/OperationLockOverlay';
import { Sidebar } from '../components/Sidebar';
import { Titlebar } from '../components/Titlebar';
import { installDesktopGuards } from '../lib/desktopGuard';
import { createTranslator } from '../lib/i18n';
import { DEFAULT_LAUNCH_STATE } from '../lib/ipc';

describe('BASSAPS Launcher UI shell', () => {
  it('renders unified 3D home hub, navigates across all views, and opens settings modal', async () => {
    render(<App />);

    expect(await screen.findByText('崩壊：スターレイル')).toBeInTheDocument();
    expect(screen.getAllByText('hsr.bassaps.com:21000').length).toBeGreaterThan(0);
    expect(screen.getByText('サービス稼働状況')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /BASSAPS SRTools/ })).toBeInTheDocument();

    // Navigate to Command & ID Lookup view
    fireEvent.click(screen.getByRole('button', { name: 'コマンド・ID' }));
    expect(screen.getByText('コマンド ＆ ID 検索')).toBeInTheDocument();
    expect(await screen.findByText('星玉')).toBeInTheDocument();

    // Switch to Command Search tab and verify restricted server/account command guard
    fireEvent.click(screen.getByRole('tab', { name: /コマンド検索/ }));
    const cmdInput = screen.getByLabelText('コマンド検索');
    fireEvent.change(cmdInput, { target: { value: '/stop' } });
    expect(screen.getByText(/制限対象コマンド/)).toBeInTheDocument();

    // Navigate to Patches & Language Packs view and switch tabs
    fireEvent.click(screen.getByRole('button', { name: /パッチ・言語/ }));
    expect(screen.getByText('パッチ適用 ＆ 言語管理')).toBeInTheDocument();
    expect(screen.getByText('パッチソースを選択')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('tab', { name: /言語・ボイスパッチ/ }));
    expect(await screen.findByText('ゲーム内ボイス言語')).toBeInTheDocument();
    expect(screen.getByText('日本語ボイス')).toBeInTheDocument();

    // Navigate to Game Tools / SRTools view and verify official BASSAPS SRTools is primary
    fireEvent.click(screen.getByRole('button', { name: /ゲームツール/ }));
    expect(screen.getByText('BASSAPS SRTools')).toBeInTheDocument();
    expect(screen.getByText('公式・推奨')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /BASSAPS SRTools を開く/ })).toBeInTheDocument();

    // Navigate to News view
    fireEvent.click(screen.getByRole('button', { name: /ニュース/ }));
    expect(screen.getByRole('tab', { name: 'BASSAPS 運営告知' })).toBeInTheDocument();
    expect(screen.getByRole('tab', { name: '崩壊：スターレイル公式' })).toBeInTheDocument();

    // Navigate to Guide view
    fireEvent.click(screen.getByRole('button', { name: /プレイガイド/ }));
    expect(screen.getByText('1. アカウントを準備する')).toBeInTheDocument();

    // Navigate to About view and confirm clean GPL-3.0 / Cultivation attribution and v1.2.4
    fireEvent.click(screen.getByRole('button', { name: /このアプリについて/ }));
    expect(screen.getAllByText(/GPL-3\.0/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/v1\.2\.4/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/hdiffpatch-rs/).length).toBeGreaterThan(0);
    expect(screen.getAllByText(/Grasscutters\/Cultivation/).length).toBeGreaterThan(0);
    expect(screen.queryByText(/CyreneLauncher/i)).not.toBeInTheDocument();

    // Open Settings modal, verify auto-update checkbox, and switch preset
    fireEvent.click(screen.getByRole('button', { name: '設定' }));
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    expect(screen.getByLabelText('起動時にアップデートを自動確認する')).toBeChecked();
    const preset = screen.getByLabelText('サーバー接続先プリセット');
    fireEvent.change(preset, { target: { value: 'custom' } });
    expect(screen.getByLabelText('カスタムサーバー URL')).toBeInTheDocument();

    // Close settings modal
    fireEvent.click(screen.getAllByRole('button', { name: '閉じる' })[0]);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });

  it('switches language via custom segmented pill buttons and collapses sidebar to icon mode', async () => {
    render(<App />);
    const enBtn = await screen.findByRole('button', { name: 'EN' });
    fireEvent.click(enBtn);
    expect(await screen.findByText('Honkai: Star Rail')).toBeInTheDocument();
    expect(screen.getByText('Service Status')).toBeInTheDocument();

    const toggleBtn = screen.getByRole('button', { name: 'Collapse sidebar' });
    fireEvent.click(toggleBtn);
    expect(await screen.findByRole('button', { name: 'Expand sidebar' })).toBeInTheDocument();
  });

  it('suppresses default browser right-click context menu and reload/print shortcuts', () => {
    const cleanup = installDesktopGuards(window);
    try {
      const ctxEvent = new MouseEvent('contextmenu', { bubbles: true, cancelable: true });
      document.body.dispatchEvent(ctxEvent);
      expect(ctxEvent.defaultPrevented).toBe(true);

      const printEvent = new KeyboardEvent('keydown', {
        key: 'p',
        ctrlKey: true,
        bubbles: true,
        cancelable: true,
      });
      window.dispatchEvent(printEvent);
      expect(printEvent.defaultPrevented).toBe(true);

      const copyEvent = new KeyboardEvent('keydown', {
        key: 'c',
        ctrlKey: true,
        bubbles: true,
        cancelable: true,
      });
      window.dispatchEvent(copyEvent);
      expect(copyEvent.defaultPrevented).toBe(false);
    } finally {
      cleanup();
    }
  });

  it('locks window dragging, close button, and sidebar navigation while applying patches', () => {
    const t = createTranslator('ja');
    const onSelectPage = vi.fn();
    const { container } = render(
      <>
        <Titlebar
          t={t}
          theme="light"
          language="ja"
          sidebarCollapsed={false}
          profile={null}
          appInfo={{
            version: '1.2.4',
            platform: 'windows',
            arch: 'x86_64',
            dataDir: '',
            isElevated: true,
          }}
          activeEndpoint="http://hsr.bassaps.com:21000"
          launchState={DEFAULT_LAUNCH_STATE}
          updateCheck={null}
          uiLocked={true}
          busyLockReason="パッチ適用中…"
          onThemeChange={vi.fn()}
          onLanguageChange={vi.fn()}
          onToggleSidebar={vi.fn()}
          onOpenAccount={vi.fn()}
          onOpenSettings={vi.fn()}
          onOpenUpdates={vi.fn()}
        />
        <Sidebar
          t={t}
          activePage="patches"
          collapsed={false}
          launchState={DEFAULT_LAUNCH_STATE}
          relayStatus={{ running: false, port: null, relayUrl: null, targetUrl: null }}
          uiLocked={true}
          onSelectPage={onSelectPage}
        />
      </>,
    );

    expect(screen.getByText('反映中 · 操作ロック')).toBeInTheDocument();
    expect(container.querySelectorAll('[data-tauri-drag-region]').length).toBe(0);
    expect(screen.getByRole('button', { name: 'Close' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Maximize' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Minimize' })).toBeDisabled();
    expect(screen.getByRole('button', { name: '設定' })).toBeDisabled();

    const homeNav = screen.getByRole('button', { name: 'ホーム' });
    expect(homeNav).toBeDisabled();
    fireEvent.click(homeNav);
    expect(onSelectPage).not.toHaveBeenCalled();
  });

  it('renders opaque OperationLockOverlay with stage label, count pill, and middle-truncated path', () => {
    const t = createTranslator('ja');
    render(
      <OperationLockOverlay
        open={true}
        t={t}
        title="パッチ適用中…"
        stageLabel="アーカイブを展開中"
        percent={12}
        current={68}
        total={3493}
        currentFile="StarRail_Data/StreamingAssets/Asb/Windows/01567db51b21c248863a2795ac2384f.block"
      />,
    );

    expect(screen.getByRole('dialog', { name: 'パッチ適用中…' })).toBeInTheDocument();
    expect(screen.getByText('12%')).toBeInTheDocument();
    expect(screen.getByText('アーカイブを展開中')).toBeInTheDocument();
    expect(screen.getByText('68 / 3,493')).toBeInTheDocument();
    expect(screen.getByText(/01567db51b21c248863a2795ac2384f\.block/)).toBeInTheDocument();
  });
});
