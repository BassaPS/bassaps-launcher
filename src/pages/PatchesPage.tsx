import {
  AlertTriangle,
  CheckCircle2,
  FileArchive,
  FolderOpen,
  Globe,
  History,
  Layers,
  Lock,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Trash2,
  Volume2,
} from 'lucide-react';
import { useCallback, useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import {
  applyGamePatch,
  applyLanguagePatch,
  deletePatchBackup,
  inspectGameLanguages,
  inspectGamePatch,
  listPatchBackups,
  listenPatchProgress,
  pickPatchDirectory,
  pickPatchFile,
  restorePatchBackup,
  setGameAudioLanguage,
} from '../lib/ipc';
import type { TranslationKey } from '../lib/i18n';
import { formatBytes } from '../lib/releases';
import { formatJstTimestamp } from '../lib/status';
import type {
  ApplyLanguagePatchOptions,
  ApplyPatchOptions,
  BackupSummary,
  GameLanguageStatus,
  LanguagePatchResult,
  LauncherConfig,
  LaunchStateSnapshot,
  PatchApplyResult,
  PatchInspection,
  PatchProgressEvent,
} from '../types';

interface PatchesPageProps {
  t: (key: TranslationKey) => string;
  config: LauncherConfig;
  launchState: LaunchStateSnapshot;
  closeBlockedFlash?: boolean;
  onBusyLockChange?: (reason: string | null) => void;
  onPickExe: () => Promise<void>;
}

const FORMAT_LABELS: Record<string, string> = {
  hdiff_zip: 'HDiff / LDiff ZIP Archive',
  hdiff_7z: 'HDiff / LDiff 7z Archive',
  hdiff_dir: 'HDiff / LDiff Folder',
  hdiff_file: 'Standalone .hdiff / .ldiff',
  hdiff_directory_diff: 'HDIFF19 Directory Diff',
  sophon_ldiff: 'Sophon LDiff Manifest',
};

const VOICE_DISPLAY_NAMES: Record<string, { ja: string; en: string }> = {
  jp: { ja: '日本語ボイス', en: 'Japanese Voice' },
  en: { ja: '英語ボイス', en: 'English Voice' },
  cn: { ja: '中国語ボイス', en: 'Chinese Voice' },
  kr: { ja: '韓国語ボイス', en: 'Korean Voice' },
};

export function PatchesPage({
  t,
  config,
  launchState,
  closeBlockedFlash = false,
  onBusyLockChange,
  onPickExe,
}: PatchesPageProps) {
  const [tab, setTab] = useState<'diff' | 'lang'>('diff');

  // HDiff / LDiff Patcher state
  const [patchSource, setPatchSource] = useState<string | null>(null);
  const [inspection, setInspection] = useState<PatchInspection | null>(null);
  const [inspecting, setInspecting] = useState(false);
  const [patchOptions, setPatchOptions] = useState<ApplyPatchOptions>({
    targetRelativePath: null,
    versionTag: null,
    createBackup: true,
    verifyMd5: true,
    cleanupDeleteFiles: true,
  });
  const [patchResult, setPatchResult] = useState<PatchApplyResult | null>(null);
  const [patchBackups, setPatchBackups] = useState<BackupSummary[]>([]);

  // Language & Voice state
  const [langStatus, setLangStatus] = useState<GameLanguageStatus | null>(null);
  const [loadingLang, setLoadingLang] = useState(false);
  const [langSource, setLangSource] = useState<string | null>(null);
  const [langOptions, setLangOptions] = useState<ApplyLanguagePatchOptions>({
    targetLanguage: 'jp',
    mode: 'auto',
    createBackup: true,
    activateAudioLanguage: true,
  });
  const [langResult, setLangResult] = useState<LanguagePatchResult | null>(null);

  // Shared live progress / error / busy states
  const [busy, setBusy] = useState(false);
  const [restoringId, setRestoringId] = useState<string | null>(null);
  const [deletingId, setDeletingId] = useState<string | null>(null);
  const [progress, setProgress] = useState<PatchProgressEvent | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const isEn = t('navHome') === 'Home';
  const hasGame = Boolean(config.gameExePath);
  const isGameRunning =
    launchState.phase === 'game_running' || launchState.phase === 'preparing';
  const activeLockLabel = restoringId
    ? t('patchesRestoring')
    : deletingId
      ? t('patchesDeleting')
      : busy
        ? t('patchesApplying')
        : null;
  const isOperationLocked = activeLockLabel !== null;

  useEffect(() => {
    onBusyLockChange?.(activeLockLabel);
    return () => {
      onBusyLockChange?.(null);
    };
  }, [activeLockLabel, onBusyLockChange]);

  const loadBackups = useCallback(async () => {
    try {
      const list = await listPatchBackups('patch');
      setPatchBackups(list);
    } catch {
      /* ignore in non-tauri preview */
    }
  }, []);

  const loadLanguages = useCallback(async () => {
    setLoadingLang(true);
    try {
      const st = await inspectGameLanguages();
      setLangStatus(st);
    } catch (err) {
      if (hasGame) {
        setError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      setLoadingLang(false);
    }
  }, [hasGame]);

  useEffect(() => {
    void loadBackups();
    if (hasGame) {
      void loadLanguages();
    } else {
      void inspectGameLanguages().then(setLangStatus).catch(() => {});
    }
  }, [hasGame, loadBackups, loadLanguages]);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    void listenPatchProgress((ev) => {
      if (active) setProgress(ev);
    }).then((fn) => {
      if (active) unlisten = fn;
      else fn();
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, []);

  const runInspect = useCallback(async (src: string) => {
    setInspecting(true);
    setError(null);
    setPatchResult(null);
    setNotice(null);
    try {
      const insp = await inspectGamePatch(src);
      setInspection(insp);
      setPatchOptions((prev) => ({
        ...prev,
        versionTag: insp.detectedVersionTag ?? insp.availableVersionTags[0] ?? null,
        targetRelativePath:
          insp.format === 'hdiff_file' ? (insp.sampleTargets[0] ?? prev.targetRelativePath) : null,
      }));
    } catch (err) {
      setInspection(null);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setInspecting(false);
    }
  }, []);

  const handlePickPatchFile = async () => {
    const picked = await pickPatchFile();
    if (!picked) return;
    setPatchSource(picked);
    await runInspect(picked);
  };

  const handlePickPatchFolder = async () => {
    const picked = await pickPatchDirectory();
    if (!picked) return;
    setPatchSource(picked);
    await runInspect(picked);
  };

  const handleApplyPatch = async () => {
    if (!patchSource || busy || isGameRunning) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    setPatchResult(null);
    setProgress({
      stage: 'preparing',
      current: 0,
      total: 1,
      percent: 5,
      currentFile: null,
      message: t('patchesApplying'),
    });
    try {
      const res = await applyGamePatch(patchSource, patchOptions);
      setPatchResult(res);
      await loadBackups();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleRestoreBackup = async (backupId: string) => {
    if (busy || isGameRunning || restoringId || deletingId) return;
    setRestoringId(backupId);
    setProgress(null);
    setError(null);
    setNotice(null);
    try {
      const res = await restorePatchBackup(backupId);
      setNotice(
        `${t('patchesRestoredOk')} (${res.restoredFiles} restored, ${res.removedAddedFiles} removed)`,
      );
      await loadBackups();
      await loadLanguages();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setRestoringId(null);
    }
  };

  const handleDeleteBackup = async (backupId: string) => {
    if (busy || restoringId || deletingId) return;
    setDeletingId(backupId);
    setProgress(null);
    setError(null);
    setNotice(null);
    try {
      await deletePatchBackup(backupId);
      setNotice(t('patchesDeletedOk'));
      await loadBackups();
      if (hasGame) {
        await loadLanguages();
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setDeletingId(null);
    }
  };

  const handleSwitchAudio = async (code: string) => {
    if (busy || isGameRunning) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    try {
      const updated = await setGameAudioLanguage(code);
      setLangStatus(updated);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handlePickLangFile = async () => {
    const picked = await pickPatchFile();
    if (picked) {
      setLangSource(picked);
      setLangResult(null);
      setError(null);
    }
  };

  const handlePickLangFolder = async () => {
    const picked = await pickPatchDirectory();
    if (picked) {
      setLangSource(picked);
      setLangResult(null);
      setError(null);
    }
  };

  const handleApplyLanguagePatch = async () => {
    if (!langSource || busy || isGameRunning) return;
    setBusy(true);
    setError(null);
    setNotice(null);
    setLangResult(null);
    setProgress({
      stage: 'installing_language',
      current: 0,
      total: 1,
      percent: 10,
      currentFile: null,
      message: t('patchesApplying'),
    });
    try {
      const res = await applyLanguagePatch(langSource, langOptions);
      setLangResult(res);
      await loadLanguages();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="bassaps-page bps-page-stack">
      <div className="bps-page-header">
        <div>
          <h1 className="bps-page-title">{t('patchesHeading')}</h1>
          <p className="bps-page-subtitle">{t('patchesSubheading')}</p>
        </div>

        <div className="bps-catalog-mode-switch" role="tablist" aria-label="Patcher mode">
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'diff'}
            disabled={isOperationLocked}
            className={`bps-mode-pill ${tab === 'diff' ? 'is-active' : ''}`}
            onClick={() => {
              if (!isOperationLocked) setTab('diff');
            }}
          >
            <Layers size={14} />
            <span>{t('patchesTabDiff')}</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'lang'}
            disabled={isOperationLocked}
            className={`bps-mode-pill ${tab === 'lang' ? 'is-active' : ''}`}
            onClick={() => {
              if (!isOperationLocked) setTab('lang');
            }}
          >
            <Globe size={14} />
            <span>{t('patchesTabLang')}</span>
          </button>
        </div>
      </div>

      {isOperationLocked &&
        createPortal(
          <div
            className="bps-busy-lock-overlay"
            role="dialog"
            aria-modal="true"
            aria-label={activeLockLabel ?? t('uiLockedOverlayTitle')}
          >
            <div
              className={`bassaps-panel bps-busy-lock-card ${closeBlockedFlash ? 'is-flashing' : ''}`}
            >
              <div className="bps-busy-lock-head">
                <span className="bps-lock-pill">
                  <Lock size={12} />
                  <span>{t('uiLockedBadge')}</span>
                </span>
                <RefreshCw size={16} className="bps-spin bps-muted" />
              </div>
              <h2 className="bps-busy-lock-title">{activeLockLabel ?? t('uiLockedOverlayTitle')}</h2>
              <p className="bps-busy-lock-desc">
                {closeBlockedFlash ? t('uiLockedCloseBlocked') : t('uiLockedOverlayDesc')}
              </p>
              {progress && (
                <div className="bps-update-progress" role="status" aria-live="polite">
                  <div className="bps-update-progress-head">
                    <span className="bps-busy-lock-msg">
                      {progress.message}
                      {progress.currentFile ? ` · ${progress.currentFile}` : ''}
                    </span>
                    <span className="bps-mono">{progress.percent}%</span>
                  </div>
                  <div className="bps-update-bar">
                    <div
                      className="bps-update-bar-fill"
                      style={{ width: `${progress.percent}%` }}
                    />
                  </div>
                </div>
              )}
            </div>
          </div>,
          document.body,
        )}

      {!hasGame && (
        <div className="bps-inline-alert bps-alert-action">
          <span>{t('patchesNeedGame')}</span>
          <button
            type="button"
            className="btn btn-outline bps-btn-sm"
            onClick={() => void onPickExe()}
          >
            {t('selectFile')}
          </button>
        </div>
      )}

      {isGameRunning && <div className="bps-inline-alert">{t('patchesGameRunning')}</div>}

      {error && (
        <div className="bps-feedback is-error" role="alert">
          {error}
        </div>
      )}

      {notice && (
        <div className="bps-feedback is-success" role="status">
          {notice}
        </div>
      )}

      {progress && busy && (
        <div className="bps-update-progress" role="status" aria-live="polite">
          <div className="bps-update-progress-head">
            <span>
              {progress.message}
              {progress.currentFile ? ` · ${progress.currentFile}` : ''}
            </span>
            <span className="bps-mono">{progress.percent}%</span>
          </div>
          <div className="bps-update-bar">
            <div className="bps-update-bar-fill" style={{ width: `${progress.percent}%` }} />
          </div>
        </div>
      )}

      {tab === 'diff' ? (
        <>
          {/* Patch Source Selector & Inspector */}
          <section className="bassaps-panel bps-card">
            <div className="bps-card-header">
              <div>
                <h2 className="bps-card-title">{t('patchesSourceTitle')}</h2>
                <p className="bps-card-sub">{t('patchesSourceDesc')}</p>
              </div>
              {patchSource && (
                <button
                  type="button"
                  className="bps-ghost-btn"
                  disabled={inspecting || busy}
                  onClick={() => void runInspect(patchSource)}
                >
                  <RefreshCw size={13} className={inspecting ? 'bps-spin' : ''} />
                  <span>{t('patchesReinspect')}</span>
                </button>
              )}
            </div>

            <div className="bps-step-actions">
              <button
                type="button"
                className="btn btn-outline bps-btn-sm"
                disabled={busy || !hasGame}
                onClick={() => void handlePickPatchFile()}
              >
                <FileArchive size={15} />
                <span>{t('patchesPickFile')}</span>
              </button>
              <button
                type="button"
                className="btn btn-outline bps-btn-sm"
                disabled={busy || !hasGame}
                onClick={() => void handlePickPatchFolder()}
              >
                <FolderOpen size={15} />
                <span>{t('patchesPickFolder')}</span>
              </button>
            </div>

            <code className="bps-path-code">{patchSource ?? t('patchesNoSource')}</code>

            {inspection && (
              <div className="bps-patch-inspect-box">
                <div className="bps-patch-stats-grid">
                  <div className="bps-patch-stat">
                    <span className="bps-system">{t('patchesFormatLabel')}</span>
                    <strong>{FORMAT_LABELS[inspection.format] ?? inspection.format}</strong>
                    {inspection.diffMeta && (
                      <small className="bps-mono bps-muted">
                        {inspection.diffMeta.diffFormat} · {inspection.diffMeta.compression}
                      </small>
                    )}
                  </div>
                  <div className="bps-patch-stat">
                    <span className="bps-system">{t('patchesAddCount')}</span>
                    <strong>{inspection.filesToAdd}</strong>
                  </div>
                  <div className="bps-patch-stat">
                    <span className="bps-system">{t('patchesDiffCount')}</span>
                    <strong>{inspection.filesToPatch}</strong>
                  </div>
                  <div className="bps-patch-stat">
                    <span className="bps-system">{t('patchesDeleteCount')}</span>
                    <strong>{inspection.filesToDelete}</strong>
                  </div>
                </div>

                {inspection.availableVersionTags.length > 0 && (
                  <div className="bps-field">
                    <label htmlFor="sophon-version-tag">{t('patchesVersionTagLabel')}</label>
                    <select
                      id="sophon-version-tag"
                      value={patchOptions.versionTag ?? ''}
                      onChange={(e) =>
                        setPatchOptions({ ...patchOptions, versionTag: e.target.value || null })
                      }
                    >
                      {inspection.availableVersionTags.map((tag) => (
                        <option key={tag} value={tag}>
                          {tag}
                          {tag === inspection.detectedVersionTag ? ' (Detected)' : ''}
                        </option>
                      ))}
                    </select>
                  </div>
                )}

                {inspection.format === 'hdiff_file' && (
                  <div className="bps-field">
                    <label htmlFor="single-diff-target">{t('patchesTargetRelLabel')}</label>
                    <input
                      id="single-diff-target"
                      type="text"
                      placeholder="StarRail_Data/StreamingAssets/..."
                      value={patchOptions.targetRelativePath ?? ''}
                      onChange={(e) =>
                        setPatchOptions({
                          ...patchOptions,
                          targetRelativePath: e.target.value || null,
                        })
                      }
                    />
                  </div>
                )}

                {inspection.warnings.map((w) => (
                  <div key={w} className="bps-inline-alert">
                    <AlertTriangle size={14} style={{ verticalAlign: 'middle', marginRight: 6 }} />
                    {w}
                  </div>
                ))}

                {inspection.missingTargets.length > 0 && (
                  <details className="bps-release-notes">
                    <summary>
                      {t('patchesMissingWarn')} ({inspection.missingTargets.length})
                    </summary>
                    <pre>{inspection.missingTargets.join('\n')}</pre>
                  </details>
                )}

                <div className="bps-patch-options">
                  <label className="bps-checkbox-row">
                    <input
                      type="checkbox"
                      checked={patchOptions.createBackup}
                      onChange={(e) =>
                        setPatchOptions({ ...patchOptions, createBackup: e.target.checked })
                      }
                    />
                    <span>{t('patchesOptBackup')}</span>
                  </label>
                  <label className="bps-checkbox-row">
                    <input
                      type="checkbox"
                      checked={patchOptions.verifyMd5}
                      onChange={(e) =>
                        setPatchOptions({ ...patchOptions, verifyMd5: e.target.checked })
                      }
                    />
                    <span>{t('patchesOptVerifyMd5')}</span>
                  </label>
                  <label className="bps-checkbox-row">
                    <input
                      type="checkbox"
                      checked={patchOptions.cleanupDeleteFiles}
                      onChange={(e) =>
                        setPatchOptions({
                          ...patchOptions,
                          cleanupDeleteFiles: e.target.checked,
                        })
                      }
                    />
                    <span>{t('patchesOptDelete')}</span>
                  </label>
                </div>

                <div className="bps-step-actions">
                  <button
                    type="button"
                    className="btn btn-primary bps-btn-sm"
                    disabled={busy || isGameRunning || !hasGame}
                    onClick={() => void handleApplyPatch()}
                  >
                    <ShieldCheck size={15} />
                    <span>{busy ? t('patchesApplying') : t('patchesApplyBtn')}</span>
                  </button>
                </div>
              </div>
            )}

            {patchResult && (
              <div className="bps-feedback is-success" role="status">
                <CheckCircle2 size={15} style={{ verticalAlign: 'middle', marginRight: 6 }} />
                {`+${patchResult.filesAdded} added · ${patchResult.filesPatched} patched · ${patchResult.filesDeleted} deleted`}
                {patchResult.backupId ? ` · Backup: ${patchResult.backupId}` : ''}
              </div>
            )}
          </section>

          {/* Patch Backup & Rollback List */}
          <section className="bassaps-panel bps-card">
            <div className="bps-card-header">
              <div className="bps-title-with-icon">
                <History size={16} />
                <h2 className="bps-card-title">{t('patchesBackupTitle')}</h2>
              </div>
              <button
                type="button"
                className="bps-ghost-btn"
                onClick={() => void loadBackups()}
              >
                <RefreshCw size={13} />
                <span>{t('refresh')}</span>
              </button>
            </div>
            {patchBackups.length === 0 ? (
              <p className="bps-muted" style={{ margin: 0 }}>
                {t('patchesBackupEmpty')}
              </p>
            ) : (
              <div className="bps-backup-list">
                {patchBackups.map((bk) => (
                  <div key={bk.id} className="bps-backup-row">
                    <div className="bps-backup-meta">
                      <strong>{bk.label}</strong>
                      <small className="bps-mono bps-muted">
                        {formatJstTimestamp(bk.createdAt)} · {bk.fileCount} files
                        {bk.skippedLargeCount > 0 ? ` (${bk.skippedLargeCount} >128MB skipped)` : ''}
                      </small>
                    </div>
                    <div className="bps-backup-actions">
                      <button
                        type="button"
                        className="btn btn-outline bps-btn-sm"
                        disabled={busy || isGameRunning || restoringId !== null || deletingId !== null}
                        onClick={() => void handleRestoreBackup(bk.id)}
                      >
                        <RotateCcw size={13} />
                        <span>
                          {restoringId === bk.id ? t('patchesRestoring') : t('patchesRestoreBtn')}
                        </span>
                      </button>
                      <button
                        type="button"
                        className="bps-ghost-btn"
                        disabled={busy || restoringId !== null || deletingId !== null}
                        onClick={() => void handleDeleteBackup(bk.id)}
                        title={t('patchesDeleteBackupBtn')}
                        aria-label={`${t('patchesDeleteBackupBtn')} ${bk.label}`}
                      >
                        <Trash2 size={13} />
                        <span>
                          {deletingId === bk.id ? t('patchesDeleting') : t('patchesDeleteBackupBtn')}
                        </span>
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>
        </>
      ) : (
        <>
          {/* Installed Voice Packs & Active Switcher */}
          <section className="bassaps-panel bps-card">
            <div className="bps-card-header">
              <div>
                <h2 className="bps-card-title">{t('langAudioTitle')}</h2>
                <p className="bps-card-sub">{t('langAudioDesc')}</p>
              </div>
              <button
                type="button"
                className="bps-ghost-btn"
                disabled={loadingLang}
                onClick={() => void loadLanguages()}
              >
                <RefreshCw size={13} className={loadingLang ? 'bps-spin' : ''} />
                <span>{t('refresh')}</span>
              </button>
            </div>

            <div className="bps-voice-grid">
              {(langStatus?.voicePacks ?? []).map((vp) => {
                const label = VOICE_DISPLAY_NAMES[vp.code]
                  ? isEn
                    ? VOICE_DISPLAY_NAMES[vp.code].en
                    : VOICE_DISPLAY_NAMES[vp.code].ja
                  : vp.canonicalName;
                return (
                  <div
                    key={vp.code}
                    className={`bps-voice-card ${vp.active ? 'is-active' : ''}`}
                  >
                    <div className="bps-voice-card-head">
                      <div className="bps-title-with-icon">
                        <Volume2 size={15} />
                        <strong>{label}</strong>
                      </div>
                      {vp.active ? (
                        <span className="bps-status-pill status-operational">
                          {t('langActiveBadge')}
                        </span>
                      ) : (
                        <span className="bps-status-pill">
                          {vp.installed ? t('langInstalled') : t('langNotInstalled')}
                        </span>
                      )}
                    </div>
                    <small className="bps-mono bps-muted">
                      {vp.canonicalName}
                      {vp.fileCount > 0
                        ? ` · ${vp.fileCount} files (${formatBytes(vp.totalBytes)})`
                        : ''}
                    </small>
                    {!vp.active && (
                      <button
                        type="button"
                        className="btn btn-outline bps-btn-sm"
                        disabled={busy || isGameRunning || !hasGame}
                        onClick={() => void handleSwitchAudio(vp.code)}
                      >
                        {t('langSwitchBtn')}
                      </button>
                    )}
                  </div>
                );
              })}
            </div>

            <div className="bps-design-lang-strip">
              <span className="bps-system">{t('langDesignTitle')}</span>
              {langStatus && langStatus.designDataLangs.length > 0 ? (
                <div className="bps-quick-links">
                  {langStatus.designDataLangs.map((d) => (
                    <span key={d.code} className="bps-preset-chip">
                      {d.code.toUpperCase()} · {d.fileCount} files ({formatBytes(d.totalBytes)})
                    </span>
                  ))}
                </div>
              ) : (
                <small className="bps-muted">{t('langDesignEmpty')}</small>
              )}
            </div>
          </section>

          {/* Language / Voice Patch Installer */}
          <section className="bassaps-panel bps-card">
            <div className="bps-card-header">
              <div>
                <h2 className="bps-card-title">{t('langInstallTitle')}</h2>
                <p className="bps-card-sub">{t('langInstallDesc')}</p>
              </div>
            </div>

            <div className="bps-step-actions">
              <button
                type="button"
                className="btn btn-outline bps-btn-sm"
                disabled={busy || !hasGame}
                onClick={() => void handlePickLangFile()}
              >
                <FileArchive size={15} />
                <span>{t('patchesPickFile')}</span>
              </button>
              <button
                type="button"
                className="btn btn-outline bps-btn-sm"
                disabled={busy || !hasGame}
                onClick={() => void handlePickLangFolder()}
              >
                <FolderOpen size={15} />
                <span>{t('patchesPickFolder')}</span>
              </button>
            </div>

            <code className="bps-path-code">{langSource ?? t('patchesNoSource')}</code>

            <div className="bps-field-row">
              <div className="bps-field">
                <label htmlFor="lang-patch-mode">{t('langModeLabel')}</label>
                <select
                  id="lang-patch-mode"
                  value={langOptions.mode}
                  onChange={(e) =>
                    setLangOptions({
                      ...langOptions,
                      mode: e.target.value as ApplyLanguagePatchOptions['mode'],
                    })
                  }
                >
                  <option value="auto">{t('langModeAuto')}</option>
                  <option value="voice_pack">{t('langModeVoice')}</option>
                  <option value="design_data">{t('langModeDesign')}</option>
                </select>
              </div>
              <div className="bps-field">
                <label htmlFor="lang-target-code">{t('langTargetLabel')}</label>
                <select
                  id="lang-target-code"
                  value={langOptions.targetLanguage ?? 'jp'}
                  onChange={(e) =>
                    setLangOptions({ ...langOptions, targetLanguage: e.target.value })
                  }
                >
                  <option value="jp">日本語 (jp / Japanese)</option>
                  <option value="en">English (en / English)</option>
                  <option value="cn">中文 (cn / Chinese)</option>
                  <option value="kr">한국어 (kr / Korean)</option>
                  <option value="cht">繁體中文 (cht)</option>
                </select>
              </div>
            </div>

            <div className="bps-patch-options">
              <label className="bps-checkbox-row">
                <input
                  type="checkbox"
                  checked={langOptions.createBackup}
                  onChange={(e) =>
                    setLangOptions({ ...langOptions, createBackup: e.target.checked })
                  }
                />
                <span>{t('patchesOptBackup')}</span>
              </label>
              <label className="bps-checkbox-row">
                <input
                  type="checkbox"
                  checked={langOptions.activateAudioLanguage}
                  onChange={(e) =>
                    setLangOptions({ ...langOptions, activateAudioLanguage: e.target.checked })
                  }
                />
                <span>{t('langOptActivate')}</span>
              </label>
            </div>

            <div className="bps-step-actions">
              <button
                type="button"
                className="btn btn-primary bps-btn-sm"
                disabled={busy || isGameRunning || !hasGame || !langSource}
                onClick={() => void handleApplyLanguagePatch()}
              >
                <Globe size={15} />
                <span>{busy ? t('patchesApplying') : t('langApplyBtn')}</span>
              </button>
            </div>

            {langResult && (
              <div className="bps-feedback is-success" role="status">
                <CheckCircle2 size={15} style={{ verticalAlign: 'middle', marginRight: 6 }} />
                {`${langResult.modeApplied}: ${langResult.filesInstalled} installed`}
                {langResult.filesPatched > 0 ? ` · ${langResult.filesPatched} patched` : ''}
                {langResult.backupId ? ` · Backup: ${langResult.backupId}` : ''}
              </div>
            )}
          </section>

          {/* Language Patch Backup History */}
          <section className="bassaps-panel bps-card">
            <div className="bps-card-header">
              <div className="bps-title-with-icon">
                <History size={16} />
                <h2 className="bps-card-title">{t('patchesBackupTitle')}</h2>
              </div>
            </div>
            {(langStatus?.backups.length ?? 0) === 0 ? (
              <p className="bps-muted" style={{ margin: 0 }}>
                {t('patchesBackupEmpty')}
              </p>
            ) : (
              <div className="bps-backup-list">
                {(langStatus?.backups ?? []).map((bk) => (
                  <div key={bk.id} className="bps-backup-row">
                    <div className="bps-backup-meta">
                      <strong>{bk.label}</strong>
                      <small className="bps-mono bps-muted">
                        {formatJstTimestamp(bk.createdAt)} · {bk.fileCount} files
                      </small>
                    </div>
                    <div className="bps-backup-actions">
                      <button
                        type="button"
                        className="btn btn-outline bps-btn-sm"
                        disabled={busy || isGameRunning || restoringId !== null || deletingId !== null}
                        onClick={() => void handleRestoreBackup(bk.id)}
                      >
                        <RotateCcw size={13} />
                        <span>
                          {restoringId === bk.id ? t('patchesRestoring') : t('patchesRestoreBtn')}
                        </span>
                      </button>
                      <button
                        type="button"
                        className="bps-ghost-btn"
                        disabled={busy || restoringId !== null || deletingId !== null}
                        onClick={() => void handleDeleteBackup(bk.id)}
                        title={t('patchesDeleteBackupBtn')}
                        aria-label={`${t('patchesDeleteBackupBtn')} ${bk.label}`}
                      >
                        <Trash2 size={13} />
                        <span>
                          {deletingId === bk.id ? t('patchesDeleting') : t('patchesDeleteBackupBtn')}
                        </span>
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </section>
        </>
      )}
    </div>
  );
}
