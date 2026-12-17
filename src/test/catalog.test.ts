import { describe, expect, it } from 'vitest';
import {
  buildGiveCommand,
  buildSecondaryCommand,
  detectRestrictedCommandQuery,
  loadIdCatalog,
  searchCommands,
  searchGameIds,
} from '../lib/catalog';

describe('Command & ID catalog search', () => {
  it('excludes server-config and account commands for all roles and flags restricted queries', () => {
    const playerResult = searchCommands('', 'all', 'user');
    const adminResult = searchCommands('', 'all', 'admin');

    const forbidden = ['account', 'password', 'permission', 'reload', 'stop', 'time', 'kick', 'unstuck'];
    for (const label of forbidden) {
      expect(playerResult.items.some((c) => c.label === label)).toBe(false);
      expect(adminResult.items.some((c) => c.label === label)).toBe(false);
      expect(detectRestrictedCommandQuery(label)).toBe(label);
      expect(detectRestrictedCommandQuery(`/${label}`)).toBe(label);
    }

    // Player role cannot see admin-only commands (/status, /announce)
    expect(playerResult.items.some((c) => c.label === 'announce')).toBe(false);
    expect(playerResult.items.some((c) => c.label === 'status')).toBe(false);

    // Admin role can view /status and /announce
    expect(adminResult.items.some((c) => c.label === 'announce')).toBe(true);
    expect(adminResult.items.some((c) => c.label === 'status')).toBe(true);
  });

  it('matches commands by Japanese keyword, alias, and slash prefix', () => {
    const gacha = searchCommands('ガチャ', 'all', 'user');
    expect(gacha.items.some((c) => c.label === 'gacha')).toBe(true);

    const alias = searchCommands('/wm', 'all', 'user');
    expect(alias.items[0]?.label).toBe('watermark');

    const restricted = searchCommands('/stop', 'all', 'admin');
    expect(restricted.matchedRestrictedKeyword).toBe('stop');
    expect(restricted.items.length).toBe(0);
  });

  it('loads the 4.7.x ID catalog and searches by Japanese name, English name, and exact ID', async () => {
    const catalog = await loadIdCatalog();
    expect(catalog.entries.length).toBeGreaterThan(5000);

    const jade = searchGameIds(catalog.entries, '1', 'item', 'all', 10);
    expect(jade.items[0]?.id).toBe(1);
    expect(jade.items[0]?.nameJa).toBe('星玉');

    const acheronJa = searchGameIds(catalog.entries, '黄泉', 'avatar', 5, 10);
    expect(acheronJa.items.some((e) => e.id === 1308)).toBe(true);

    const marchEn = searchGameIds(catalog.entries, 'March 7th', 'avatar', 'all', 10);
    expect(marchEn.items.some((e) => e.id === 1001)).toBe(true);
  });

  it('builds tailored commands per category cleanly', () => {
    const opts = { amount: 50, level: 80, rank: 6, promotion: 6 };

    expect(
      buildGiveCommand(
        { id: 1, category: 'item', rarity: 5, nameJa: '星玉', nameEn: 'Stellar Jade', meta: '通貨', searchKey: '' },
        opts,
      ),
    ).toBe('/give 1 x50');

    expect(
      buildGiveCommand(
        { id: 1308, category: 'avatar', rarity: 5, nameJa: '黄泉', nameEn: 'Acheron', meta: '雷 · 虚無', searchKey: '' },
        opts,
      ),
    ).toBe('/give 1308 lv80 r6 p6');

    expect(
      buildGiveCommand(
        { id: 23024, category: 'lightcone', rarity: 5, nameJa: '流れ逝く岸を歩いて', nameEn: '', meta: '虚無', searchKey: '' },
        opts,
      ),
    ).toBe('/give 23024 lv80 r5 p6');

    expect(
      buildGiveCommand(
        { id: 10000, category: 'scene', rarity: 0, nameJa: '観景車', nameEn: '', meta: 'floor 10000000', searchKey: '' },
        opts,
      ),
    ).toBe('/scene 10000 10000000');

    expect(
      buildSecondaryCommand({
        id: 1308,
        category: 'avatar',
        rarity: 5,
        nameJa: '黄泉',
        nameEn: 'Acheron',
        meta: '',
        searchKey: '',
      })?.command,
    ).toBe('/maxavatar 1308');
  });
});
