import {
  Check,
  Copy,
  Database,
  Search,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  TerminalSquare,
  X,
} from 'lucide-react';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import type { CommandCategory } from '../data/commandCatalog';
import {
  QUICK_POPULAR_IDS,
  buildGiveCommand,
  buildSecondaryCommand,
  clampInt,
  isAdminRole,
  loadIdCatalog,
  searchCommands,
  searchGameIds,
  type CommandBuilderOptions,
  type GameIdEntry,
  type IdCategory,
} from '../lib/catalog';
import type { TranslationKey } from '../lib/i18n';
import type { AccountProfile, AppLanguage } from '../types';

interface CatalogPageProps {
  t: (key: TranslationKey) => string;
  language: AppLanguage;
  profile: AccountProfile | null;
}

type CatalogTab = 'ids' | 'commands';

const PAGE_STEP = 60;

const ID_CATEGORY_LABELS: Record<IdCategory | 'all', { ja: string; en: string }> = {
  all: { ja: 'すべて', en: 'All' },
  avatar: { ja: 'キャラ', en: 'Characters' },
  lightcone: { ja: '光円錐', en: 'Light Cones' },
  item: { ja: 'アイテム・素材', en: 'Items & Mats' },
  relic: { ja: '遺物', en: 'Relics' },
  cosmetic: { ja: '壁紙・アイコン', en: 'Cosmetics' },
  scene: { ja: 'マップ', en: 'Scenes' },
  monster: { ja: '敵・ボス', en: 'Monsters' },
};

const CMD_CATEGORY_LABELS: Record<CommandCategory | 'all', { ja: string; en: string }> = {
  all: { ja: 'すべて', en: 'All' },
  items: { ja: 'アイテム・育成', en: 'Items & Growth' },
  combat: { ja: '戦闘・進行', en: 'Combat & Progress' },
  studio: { ja: '撮影・XLua', en: 'Studio & XLua' },
  world: { ja: '移動・検索', en: 'World & Help' },
  admin: { ja: '管理者限定', en: 'Admin Only' },
};

export function CatalogPage({ t, language, profile }: CatalogPageProps) {
  const isEn = language === 'en';
  const [tab, setTab] = useState<CatalogTab>('ids');

  // ID catalog state
  const [entries, setEntries] = useState<GameIdEntry[]>([]);
  const [catalogVersion, setCatalogVersion] = useState<string>('4.7.54');
  const [counts, setCounts] = useState<Record<IdCategory, number> | null>(null);
  const [loadingIds, setLoadingIds] = useState(true);
  const [idQuery, setIdQuery] = useState('');
  const [idCategory, setIdCategory] = useState<IdCategory | 'all'>('all');
  const [rarityFilter, setRarityFilter] = useState<number | 'all'>('all');
  const [visibleLimit, setVisibleLimit] = useState(PAGE_STEP);

  // Command builder defaults for 1-click /give copy
  const [builderOpts, setBuilderOpts] = useState<CommandBuilderOptions>({
    amount: 100,
    level: 80,
    rank: 6,
    promotion: 6,
  });

  // Command search state
  const [cmdQuery, setCmdQuery] = useState('');
  const [cmdCategory, setCmdCategory] = useState<CommandCategory | 'all'>('all');

  // Clipboard toast feedback
  const [copiedKey, setCopiedKey] = useState<string | null>(null);
  const [toastText, setToastText] = useState<string | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const admin = isAdminRole(profile?.role);

  useEffect(() => {
    let active = true;
    void loadIdCatalog()
      .then((loaded) => {
        if (!active) return;
        setEntries(loaded.entries);
        setCatalogVersion(loaded.version);
        setCounts(loaded.counts);
      })
      .finally(() => {
        if (active) setLoadingIds(false);
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    return () => {
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    };
  }, []);

  useEffect(() => {
    if (!admin && cmdCategory === 'admin') {
      setCmdCategory('all');
    }
  }, [admin, cmdCategory]);

  const handleCopy = useCallback(async (text: string, key: string) => {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      const textarea = document.createElement('textarea');
      textarea.value = text;
      textarea.style.position = 'fixed';
      textarea.style.opacity = '0';
      document.body.appendChild(textarea);
      textarea.select();
      document.execCommand('copy');
      document.body.removeChild(textarea);
    }
    setCopiedKey(key);
    setToastText(text);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setCopiedKey(null);
      setToastText(null);
    }, 2200);
  }, []);

  const idSearchResult = useMemo(
    () => searchGameIds(entries, idQuery, idCategory, rarityFilter, visibleLimit),
    [entries, idQuery, idCategory, rarityFilter, visibleLimit],
  );

  const cmdSearchResult = useMemo(
    () => searchCommands(cmdQuery, cmdCategory, profile?.role),
    [cmdQuery, cmdCategory, profile?.role],
  );

  const cmdCategories: Array<CommandCategory | 'all'> = admin
    ? ['all', 'items', 'combat', 'studio', 'world', 'admin']
    : ['all', 'items', 'combat', 'studio', 'world'];

  const idCategories: Array<IdCategory | 'all'> = [
    'all',
    'avatar',
    'lightcone',
    'item',
    'relic',
    'cosmetic',
    'scene',
    'monster',
  ];

  const renderRarityStars = (rarity: number) => {
    if (rarity <= 0) return null;
    const tone = rarity >= 5 ? 'is-gold' : rarity === 4 ? 'is-violet' : 'is-sky';
    return (
      <span className={`bps-rarity-badge ${tone}`} aria-label={`${rarity} star`}>
        ★{rarity}
      </span>
    );
  };

  return (
    <div className="bps-page bps-catalog-page">
      <div className="bps-page-header">
        <div>
          <h1 className="bps-page-title">{t('catalogHeading')}</h1>
          <p className="bps-page-sub">{t('catalogSubheading')}</p>
        </div>

        <div className="bps-catalog-mode-switch" role="tablist" aria-label={t('catalogHeading')}>
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'ids'}
            className={`bps-mode-pill ${tab === 'ids' ? 'is-active' : ''}`}
            onClick={() => setTab('ids')}
          >
            <Database size={15} />
            <span>{t('catalogTabIds')}</span>
            <span className="bps-mode-count">{entries.length.toLocaleString()}</span>
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === 'commands'}
            className={`bps-mode-pill ${tab === 'commands' ? 'is-active' : ''}`}
            onClick={() => setTab('commands')}
          >
            <TerminalSquare size={15} />
            <span>{t('catalogTabCommands')}</span>
            <span className="bps-mode-count">{cmdSearchResult.totalAccessible}</span>
          </button>
        </div>
      </div>

      {tab === 'ids' && (
        <>
          <section className="bps-glass-card bps-catalog-controls">
            <div className="bps-search-row">
              <div className="bps-search-input-wrap">
                <Search size={16} className="bps-search-icon" aria-hidden="true" />
                <input
                  type="text"
                  className="bps-search-input"
                  value={idQuery}
                  onChange={(e) => {
                    setIdQuery(e.target.value);
                    setVisibleLimit(PAGE_STEP);
                  }}
                  placeholder={t('catalogIdSearchPlaceholder')}
                  aria-label={t('catalogTabIds')}
                />
                {idQuery && (
                  <button
                    type="button"
                    className="bps-search-clear"
                    onClick={() => {
                      setIdQuery('');
                      setVisibleLimit(PAGE_STEP);
                    }}
                    aria-label={t('catalogClearSearch')}
                  >
                    <X size={14} />
                  </button>
                )}
              </div>

              <div className="bps-rarity-filter" role="group" aria-label="Rarity filter">
                {(['all', 5, 4, 3] as const).map((r) => (
                  <button
                    key={String(r)}
                    type="button"
                    className={`bps-filter-chip ${rarityFilter === r ? 'is-active' : ''}`}
                    onClick={() => {
                      setRarityFilter(r);
                      setVisibleLimit(PAGE_STEP);
                    }}
                  >
                    {r === 'all' ? (isEn ? 'All ★' : '全レア') : r === 3 ? '★1-3' : `★${r}`}
                  </button>
                ))}
              </div>
            </div>

            <div className="bps-chip-strip" role="group" aria-label="Category filter">
              {idCategories.map((cat) => {
                const count = cat === 'all' ? entries.length : (counts?.[cat] ?? 0);
                return (
                  <button
                    key={cat}
                    type="button"
                    className={`bps-cat-pill ${idCategory === cat ? 'is-active' : ''}`}
                    onClick={() => {
                      setIdCategory(cat);
                      setVisibleLimit(PAGE_STEP);
                    }}
                  >
                    <span>{isEn ? ID_CATEGORY_LABELS[cat].en : ID_CATEGORY_LABELS[cat].ja}</span>
                    <small>{count.toLocaleString()}</small>
                  </button>
                );
              })}
            </div>

            <div className="bps-builder-bar">
              <div className="bps-builder-title">
                <Sparkles size={14} />
                <span>{t('catalogBuilderTitle')}</span>
              </div>
              <div className="bps-builder-inputs">
                <label className="bps-mini-num">
                  <span>x</span>
                  <input
                    type="number"
                    min={1}
                    max={999999}
                    value={builderOpts.amount}
                    onChange={(e) =>
                      setBuilderOpts((prev) => ({
                        ...prev,
                        amount: clampInt(Number(e.target.value), 1, 999999),
                      }))
                    }
                    aria-label="Amount"
                  />
                </label>
                <label className="bps-mini-num">
                  <span>lv</span>
                  <input
                    type="number"
                    min={1}
                    max={80}
                    value={builderOpts.level}
                    onChange={(e) =>
                      setBuilderOpts((prev) => ({
                        ...prev,
                        level: clampInt(Number(e.target.value), 1, 80),
                      }))
                    }
                    aria-label="Level"
                  />
                </label>
                <label className="bps-mini-num">
                  <span>r</span>
                  <input
                    type="number"
                    min={0}
                    max={6}
                    value={builderOpts.rank}
                    onChange={(e) =>
                      setBuilderOpts((prev) => ({
                        ...prev,
                        rank: clampInt(Number(e.target.value), 0, 6),
                      }))
                    }
                    aria-label="Rank"
                  />
                </label>
                <label className="bps-mini-num">
                  <span>p</span>
                  <input
                    type="number"
                    min={0}
                    max={6}
                    value={builderOpts.promotion}
                    onChange={(e) =>
                      setBuilderOpts((prev) => ({
                        ...prev,
                        promotion: clampInt(Number(e.target.value), 0, 6),
                      }))
                    }
                    aria-label="Ascension"
                  />
                </label>
              </div>
              <span className="bps-catalog-ver">DATA v{catalogVersion}</span>
            </div>

            {!idQuery && idCategory === 'all' && rarityFilter === 'all' && (
              <div className="bps-popular-strip">
                <span className="bps-popular-label">{t('catalogPopularItems')}</span>
                <div className="bps-popular-chips">
                  {QUICK_POPULAR_IDS.map((pop) => {
                    const key = `pop-${pop.id}`;
                    const copied = copiedKey === key;
                    return (
                      <button
                        key={pop.id}
                        type="button"
                        className={`bps-popular-chip ${copied ? 'is-copied' : ''}`}
                        onClick={() => void handleCopy(pop.cmd, key)}
                        title={pop.cmd}
                      >
                        <span className="bps-popular-id">#{pop.id}</span>
                        <span>{isEn ? pop.en : pop.ja}</span>
                        {copied ? <Check size={12} /> : <Copy size={12} />}
                      </button>
                    );
                  })}
                </div>
              </div>
            )}
          </section>

          <div className="bps-catalog-meta-row">
            <span>
              {loadingIds
                ? t('catalogLoading')
                : isEn
                  ? `Showing ${idSearchResult.items.length.toLocaleString()} of ${idSearchResult.total.toLocaleString()} matches`
                  : `${idSearchResult.total.toLocaleString()} 件中 ${idSearchResult.items.length.toLocaleString()} 件を表示`}
            </span>
            <span className="bps-muted">{t('catalogCopyHint')}</span>
          </div>

          {!loadingIds && idSearchResult.items.length === 0 ? (
            <section className="bps-glass-card bps-empty-card">
              <p>{t('catalogNoResults')}</p>
            </section>
          ) : (
            <div className="bps-id-grid">
              {idSearchResult.items.map((entry) => {
                const primaryCmd = buildGiveCommand(entry, builderOpts);
                const secondary = buildSecondaryCommand(entry);
                const idKey = `id-${entry.category}-${entry.id}`;
                const cmdKey = `cmd-${entry.category}-${entry.id}`;
                const secKey = `sec-${entry.category}-${entry.id}`;
                const catLabel = isEn
                  ? ID_CATEGORY_LABELS[entry.category].en
                  : ID_CATEGORY_LABELS[entry.category].ja;
                const primaryName = isEn ? entry.nameEn || entry.nameJa : entry.nameJa;
                const altName = isEn ? entry.nameJa : entry.nameEn;

                return (
                  <article key={`${entry.category}:${entry.id}`} className="bps-id-card">
                    <div className="bps-id-card-top">
                      <div className="bps-id-badges">
                        <code className="bps-id-code">{entry.id}</code>
                        <span className={`bps-cat-tag cat-${entry.category}`}>{catLabel}</span>
                        {renderRarityStars(entry.rarity)}
                      </div>
                      {entry.meta && <span className="bps-id-meta">{entry.meta}</span>}
                    </div>

                    <div className="bps-id-card-body">
                      <h3 className="bps-id-name">{primaryName}</h3>
                      {altName && altName !== primaryName && (
                        <p className="bps-id-alt">{altName}</p>
                      )}
                    </div>

                    <div className="bps-id-card-actions">
                      <button
                        type="button"
                        className={`bps-copy-btn ${copiedKey === idKey ? 'is-copied' : ''}`}
                        onClick={() => void handleCopy(String(entry.id), idKey)}
                      >
                        {copiedKey === idKey ? <Check size={13} /> : <Copy size={13} />}
                        <span>ID</span>
                      </button>

                      <button
                        type="button"
                        className={`bps-copy-btn is-primary ${copiedKey === cmdKey ? 'is-copied' : ''}`}
                        onClick={() => void handleCopy(primaryCmd, cmdKey)}
                        title={primaryCmd}
                      >
                        {copiedKey === cmdKey ? <Check size={13} /> : <Copy size={13} />}
                        <code>{primaryCmd}</code>
                      </button>

                      {secondary && (
                        <button
                          type="button"
                          className={`bps-copy-btn ${copiedKey === secKey ? 'is-copied' : ''}`}
                          onClick={() => void handleCopy(secondary.command, secKey)}
                          title={secondary.command}
                        >
                          {copiedKey === secKey ? <Check size={13} /> : <Copy size={13} />}
                          <span>{secondary.label}</span>
                        </button>
                      )}
                    </div>
                  </article>
                );
              })}
            </div>
          )}

          {idSearchResult.items.length < idSearchResult.total && (
            <div className="bps-load-more-row">
              <button
                type="button"
                className="btn btn-outline"
                onClick={() => setVisibleLimit((prev) => prev + PAGE_STEP)}
              >
                {isEn
                  ? `Load more (${Math.min(PAGE_STEP, idSearchResult.total - idSearchResult.items.length)} more)`
                  : `さらに表示（残り ${(idSearchResult.total - idSearchResult.items.length).toLocaleString()} 件）`}
              </button>
            </div>
          )}
        </>
      )}

      {tab === 'commands' && (
        <>
          <section className="bps-glass-card bps-catalog-controls">
            <div className="bps-search-row">
              <div className="bps-search-input-wrap">
                <Search size={16} className="bps-search-icon" aria-hidden="true" />
                <input
                  type="text"
                  className="bps-search-input"
                  value={cmdQuery}
                  onChange={(e) => setCmdQuery(e.target.value)}
                  placeholder={t('catalogCmdSearchPlaceholder')}
                  aria-label={t('catalogTabCommands')}
                />
                {cmdQuery && (
                  <button
                    type="button"
                    className="bps-search-clear"
                    onClick={() => setCmdQuery('')}
                    aria-label={t('catalogClearSearch')}
                  >
                    <X size={14} />
                  </button>
                )}
              </div>

              <div className={`bps-role-badge ${admin ? 'is-admin' : ''}`}>
                <ShieldCheck size={14} />
                <span>
                  {admin ? t('catalogRoleAdmin') : t('catalogRolePlayer')}
                </span>
              </div>
            </div>

            <div className="bps-chip-strip" role="group" aria-label="Command category filter">
              {cmdCategories.map((cat) => (
                <button
                  key={cat}
                  type="button"
                  className={`bps-cat-pill ${cmdCategory === cat ? 'is-active' : ''}`}
                  onClick={() => setCmdCategory(cat)}
                >
                  <span>{isEn ? CMD_CATEGORY_LABELS[cat].en : CMD_CATEGORY_LABELS[cat].ja}</span>
                </button>
              ))}
            </div>

            <p className="bps-policy-note">
              <ShieldAlert size={14} />
              <span>{t('catalogRestrictedPolicyNote')}</span>
            </p>
          </section>

          {cmdSearchResult.matchedRestrictedKeyword && (
            <section className="bps-glass-card bps-restricted-alert" role="status">
              <ShieldAlert size={18} />
              <div>
                <strong>
                  /{cmdSearchResult.matchedRestrictedKeyword} — {t('catalogRestrictedTitle')}
                </strong>
                <p>{t('catalogRestrictedDesc')}</p>
              </div>
            </section>
          )}

          {cmdSearchResult.items.length === 0 ? (
            <section className="bps-glass-card bps-empty-card">
              <p>{t('catalogNoResults')}</p>
            </section>
          ) : (
            <div className="bps-cmd-grid">
              {cmdSearchResult.items.map((cmd) => {
                const usageKey = `usage-${cmd.id}`;
                const catLabel = isEn
                  ? CMD_CATEGORY_LABELS[cmd.category].en
                  : CMD_CATEGORY_LABELS[cmd.category].ja;
                return (
                  <article key={cmd.id} className="bps-cmd-card">
                    <div className="bps-cmd-card-head">
                      <div className="bps-cmd-title-group">
                        <code className="bps-cmd-label">/{cmd.label}</code>
                        {cmd.aliases.slice(0, 4).map((alias) => (
                          <span key={alias} className="bps-alias-chip">
                            /{alias}
                          </span>
                        ))}
                      </div>
                      <div className="bps-cmd-badges">
                        <span className={`bps-cat-tag cat-${cmd.category}`}>{catLabel}</span>
                        <span className={`bps-perm-chip ${cmd.access === 'admin' ? 'is-admin' : ''}`}>
                          {cmd.access === 'admin' ? 'ADMIN' : 'PLAYER'}
                        </span>
                      </div>
                    </div>

                    <p className="bps-cmd-desc">{isEn ? cmd.descEn : cmd.descJa}</p>

                    <div className="bps-cmd-usage-row">
                      <code className="bps-cmd-usage">{cmd.usage}</code>
                      <button
                        type="button"
                        className={`bps-copy-btn ${copiedKey === usageKey ? 'is-copied' : ''}`}
                        onClick={() => void handleCopy(cmd.usage, usageKey)}
                        title={t('toolsCopyUrl')}
                      >
                        {copiedKey === usageKey ? <Check size={13} /> : <Copy size={13} />}
                      </button>
                    </div>

                    {cmd.examples.length > 0 && (
                      <div className="bps-cmd-examples">
                        {cmd.examples.map((ex, idx) => {
                          const exKey = `ex-${cmd.id}-${idx}`;
                          const copied = copiedKey === exKey;
                          return (
                            <button
                              key={ex}
                              type="button"
                              className={`bps-example-pill ${copied ? 'is-copied' : ''}`}
                              onClick={() => void handleCopy(ex, exKey)}
                            >
                              <code>{ex}</code>
                              {copied ? <Check size={12} /> : <Copy size={12} />}
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </article>
                );
              })}
            </div>
          )}
        </>
      )}

      {toastText && (
        <div className="bps-copy-toast" role="status" aria-live="polite">
          <Check size={15} />
          <span>{t('toolsCopied')}:</span>
          <code>{toastText}</code>
        </div>
      )}
    </div>
  );
}
