import {
  COMMAND_CATALOG,
  RESTRICTED_COMMAND_KEYWORDS,
  type CommandCategory,
  type CommandEntry,
} from '../data/commandCatalog';

export type IdCategory =
  | 'avatar'
  | 'lightcone'
  | 'item'
  | 'cosmetic'
  | 'relic'
  | 'scene'
  | 'monster';

export type IdCatalogTuple = [
  id: number,
  category: IdCategory,
  rarity: number,
  nameJa: string,
  nameEn: string,
  meta: string,
];

export interface IdCatalogPayload {
  version: string;
  generatedAt: string;
  counts: Record<IdCategory, number>;
  entries: IdCatalogTuple[];
}

export interface GameIdEntry {
  id: number;
  category: IdCategory;
  rarity: number;
  nameJa: string;
  nameEn: string;
  meta: string;
  searchKey: string;
}

export interface CommandBuilderOptions {
  amount: number;
  level: number;
  rank: number;
  promotion: number;
}

export interface CommandSearchResult {
  items: CommandEntry[];
  matchedRestrictedKeyword: string | null;
  totalAccessible: number;
}

let cachedCatalogPromise: Promise<{
  version: string;
  counts: Record<IdCategory, number>;
  entries: GameIdEntry[];
}> | null = null;

export function loadIdCatalog(): Promise<{
  version: string;
  counts: Record<IdCategory, number>;
  entries: GameIdEntry[];
}> {
  if (!cachedCatalogPromise) {
    cachedCatalogPromise = import('../data/idCatalog.json').then((mod) => {
      const data = mod.default as unknown as IdCatalogPayload;
      const entries: GameIdEntry[] = data.entries.map(
        ([id, category, rarity, nameJa, nameEn, meta]) => ({
          id,
          category,
          rarity,
          nameJa,
          nameEn,
          meta,
          searchKey: `${id} ${nameJa} ${nameEn} ${meta}`.toLowerCase(),
        }),
      );
      return {
        version: data.version,
        counts: data.counts,
        entries,
      };
    });
  }
  return cachedCatalogPromise;
}

export function isAdminRole(role: string | null | undefined): boolean {
  const normalized = (role ?? '').trim().toLowerCase();
  return normalized === 'admin' || normalized === 'owner';
}

export function detectRestrictedCommandQuery(query: string): string | null {
  const cleaned = query.trim().replace(/^[/!]+/, '').toLowerCase();
  if (!cleaned) return null;
  const firstToken = cleaned.split(/\s+/)[0] ?? '';
  if (RESTRICTED_COMMAND_KEYWORDS.has(firstToken)) {
    return firstToken;
  }
  return null;
}

export function searchCommands(
  query: string,
  category: CommandCategory | 'all',
  role: string | null | undefined,
): CommandSearchResult {
  const allowAdmin = isAdminRole(role);
  const accessible = COMMAND_CATALOG.filter((cmd) => allowAdmin || cmd.access === 'player');
  const matchedRestrictedKeyword = detectRestrictedCommandQuery(query);

  const normalized = query.trim().replace(/^[/!]+/, '').toLowerCase();
  const tokens = normalized ? normalized.split(/\s+/).filter(Boolean) : [];

  const filtered = accessible.filter((cmd) => {
    if (category !== 'all' && cmd.category !== category) return false;
    if (tokens.length === 0) return true;
    const haystack = [
      cmd.label,
      ...cmd.aliases,
      cmd.usage,
      cmd.descJa,
      cmd.descEn,
      cmd.permission,
    ]
      .join(' ')
      .toLowerCase();
    return tokens.every((tok) => haystack.includes(tok));
  });

  if (normalized) {
    filtered.sort((a, b) => {
      const aExact = a.label === normalized || a.aliases.includes(normalized) ? 0 : 1;
      const bExact = b.label === normalized || b.aliases.includes(normalized) ? 0 : 1;
      if (aExact !== bExact) return aExact - bExact;
      const aPrefix = a.label.startsWith(normalized) ? 0 : 1;
      const bPrefix = b.label.startsWith(normalized) ? 0 : 1;
      if (aPrefix !== bPrefix) return aPrefix - bPrefix;
      return a.label.localeCompare(b.label);
    });
  }

  return {
    items: filtered,
    matchedRestrictedKeyword,
    totalAccessible: accessible.length,
  };
}

export function searchGameIds(
  entries: readonly GameIdEntry[],
  query: string,
  category: IdCategory | 'all',
  rarityFilter: number | 'all',
  limit: number,
): { items: GameIdEntry[]; total: number } {
  const trimmed = query.trim().toLowerCase();
  const tokens = trimmed ? trimmed.split(/\s+/).filter(Boolean) : [];
  const exactId = /^\d+$/.test(trimmed) ? Number(trimmed) : -1;

  const exact: GameIdEntry[] = [];
  const prefix: GameIdEntry[] = [];
  const partial: GameIdEntry[] = [];

  for (let i = 0; i < entries.length; i += 1) {
    const entry = entries[i];
    if (category !== 'all' && entry.category !== category) continue;
    if (rarityFilter !== 'all') {
      if (rarityFilter === 3) {
        if (entry.rarity > 3) continue;
      } else if (entry.rarity !== rarityFilter) {
        continue;
      }
    }

    if (tokens.length === 0) {
      partial.push(entry);
      continue;
    }

    if (exactId > 0 && entry.id === exactId) {
      exact.push(entry);
      continue;
    }

    let ok = true;
    for (let t = 0; t < tokens.length; t += 1) {
      if (!entry.searchKey.includes(tokens[t])) {
        ok = false;
        break;
      }
    }
    if (!ok) continue;

    if (
      entry.nameJa.toLowerCase().startsWith(trimmed) ||
      entry.nameEn.toLowerCase().startsWith(trimmed)
    ) {
      prefix.push(entry);
    } else {
      partial.push(entry);
    }
  }

  const total = exact.length + prefix.length + partial.length;
  const items: GameIdEntry[] = [];
  for (const list of [exact, prefix, partial]) {
    for (let i = 0; i < list.length && items.length < limit; i += 1) {
      items.push(list[i]);
    }
    if (items.length >= limit) break;
  }

  return { items, total };
}

export function clampInt(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.max(min, Math.min(max, Math.round(value)));
}

export function buildGiveCommand(entry: GameIdEntry, opts: CommandBuilderOptions): string {
  const amount = clampInt(opts.amount, 1, 999999);
  const level = clampInt(opts.level, 1, 80);
  const rank = clampInt(opts.rank, 0, 6);
  const promotion = clampInt(opts.promotion, 0, 6);

  switch (entry.category) {
    case 'avatar':
      return `/give ${entry.id} lv${level} r${rank} p${promotion}`;
    case 'lightcone': {
      const superimpose = clampInt(rank, 1, 5);
      return `/give ${entry.id} lv${level} r${superimpose} p${promotion}`;
    }
    case 'relic': {
      const relicLv = clampInt(level, 0, 15);
      return `/give ${entry.id} lv${relicLv}`;
    }
    case 'cosmetic':
      if (entry.meta.includes('カード')) {
        return `/cosmetic card ${entry.id}`;
      }
      return `/give ${entry.id}`;
    case 'scene': {
      const floorMatch = /floor\s+(\d+)/i.exec(entry.meta);
      return floorMatch ? `/scene ${entry.id} ${floorMatch[1]}` : `/scene ${entry.id}`;
    }
    case 'monster':
      return `/spawn ${entry.id} x1 lv${level}`;
    case 'item':
    default:
      return amount > 1 ? `/give ${entry.id} x${amount}` : `/give ${entry.id}`;
  }
}

export function buildSecondaryCommand(entry: GameIdEntry): { label: string; command: string } | null {
  if (entry.category === 'avatar') {
    return { label: '/maxavatar', command: `/maxavatar ${entry.id}` };
  }
  if (entry.category === 'item' && entry.id === 1) {
    return { label: '/jade', command: '/jade 16000' };
  }
  if (entry.category === 'cosmetic') {
    return { label: '/cosmetic', command: '/cosmetic' };
  }
  return null;
}

export const QUICK_POPULAR_IDS: ReadonlyArray<{
  id: number;
  ja: string;
  en: string;
  cmd: string;
}> = [
  { id: 1, ja: '星玉', en: 'Stellar Jade', cmd: '/give 1 x16000' },
  { id: 2, ja: '信用ポイント', en: 'Credit', cmd: '/give 2 x1000000' },
  { id: 102, ja: '星軌専用チケット', en: 'Special Pass', cmd: '/give 102 x100' },
  { id: 101, ja: '星軌チケット', en: 'Star Rail Pass', cmd: '/give 101 x100' },
  { id: 201, ja: '燃料', en: 'Fuel', cmd: '/give 201 x50' },
  { id: 235, ja: '遺物残骸', en: 'Relic Remains', cmd: '/give 235 x10000' },
  { id: 236, ja: '自塑樹脂', en: 'Self-Modeling Resin', cmd: '/give 236 x50' },
  { id: 237, ja: '遂願樹脂', en: 'Wishful Resin', cmd: '/give 237 x50' },
  { id: 238, ja: '変数サイコロ', en: 'Variable Dice', cmd: '/give 238 x50' },
];
