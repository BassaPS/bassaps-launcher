import { describe, expect, it } from 'vitest';
import { evaluateReleaseFreshness, formatBytes } from '../lib/releases';
import { evaluateStatusSnapshot } from '../lib/status';
import type { LatestReleaseSnapshot, StatusSnapshot } from '../types';

describe('status evaluation contract', () => {
  it('suppresses operational overall status when checks are stale (>7m30s)', () => {
    const now = Date.parse('2026-12-17T12:00:00Z');
    const staleSnap: StatusSnapshot = {
      overallStatus: 'operational',
      updatedAt: '2026-12-17T11:50:00Z',
      generatedAt: '2026-12-17T11:59:00Z',
      fetchedAt: '2026-12-17T11:59:30Z',
      incidentCount: 0,
      services: [
        {
          id: 'm7h-http',
          name: 'M7H HTTP',
          group: 'Game',
          description: 'HTTP',
          monitoringType: 'http',
          enabled: true,
          status: 'operational',
          responseTimeMs: 45,
          lastCheckedAt: '2026-12-17T11:50:00Z',
          samples: { '24h': 50 },
          uptime: { '24h': 100 },
        },
      ],
    };

    const evaluated = evaluateStatusSnapshot(staleSnap, now);
    expect(evaluated.overallStatus).toBe('unknown');
    expect(evaluated.rows.find((r) => r.id === 'm7h-http')?.effectiveStatus).toBe('unknown');
  });

  it('marks <20 samples as insufficient and separates UDP unmonitored targets', () => {
    const now = Date.parse('2026-12-17T12:00:00Z');
    const freshSnap: StatusSnapshot = {
      overallStatus: 'operational',
      updatedAt: '2026-12-17T11:58:00Z',
      generatedAt: '2026-12-17T11:59:00Z',
      fetchedAt: '2026-12-17T11:59:30Z',
      incidentCount: 0,
      services: [
        {
          id: 'm7h-http',
          name: 'M7H HTTP',
          group: 'Game',
          description: 'HTTP',
          monitoringType: 'http',
          enabled: true,
          status: 'operational',
          responseTimeMs: 32,
          lastCheckedAt: '2026-12-17T11:58:00Z',
          samples: { '24h': 12 },
          uptime: { '24h': 100 },
        },
        {
          id: 'm7h-game',
          name: 'M7H Game UDP',
          group: 'Game',
          description: 'UDP',
          monitoringType: 'udp',
          enabled: false,
          status: 'not_monitored',
          responseTimeMs: null,
          lastCheckedAt: null,
          samples: { '24h': 0 },
          uptime: { '24h': null },
        },
        {
          id: 'account',
          name: 'Account Portal',
          group: 'Web',
          description: 'HTTP',
          monitoringType: 'http',
          enabled: true,
          status: 'operational',
          responseTimeMs: 28,
          lastCheckedAt: '2026-12-17T11:58:00Z',
          samples: { '24h': 100 },
          uptime: { '24h': 99.5 },
        },
        {
          id: 'docs',
          name: 'Documentation',
          group: 'Web',
          description: 'HTTP',
          monitoringType: 'http',
          enabled: true,
          status: 'operational',
          responseTimeMs: 22,
          lastCheckedAt: '2026-12-17T11:58:00Z',
          samples: { '24h': 100 },
          uptime: { '24h': 100 },
        },
      ],
    };

    const evaluated = evaluateStatusSnapshot(freshSnap, now);
    expect(evaluated.overallStatus).toBe('operational');
    const m7hHttp = evaluated.rows.find((r) => r.id === 'm7h-http');
    expect(m7hHttp?.insufficientSamples).toBe(true);
    expect(m7hHttp?.uptime24h).toBeNull();
    const m7hUdp = evaluated.rows.find((r) => r.id === 'm7h-game');
    expect(m7hUdp?.effectiveStatus).toBe('not_monitored');
  });
});

describe('release freshness contract', () => {
  it('classifies fresh, stale, and expired release snapshots', () => {
    const now = Date.parse('2026-12-17T12:00:00Z');
    const base: LatestReleaseSnapshot = {
      latest: null,
      recommendedAsset: null,
      recommendedAssetProvided: true,
      fetchedAt: '2026-12-17T11:55:00Z',
      stale: false,
      checkedAt: '2026-12-17T12:00:00Z',
    };
    expect(evaluateReleaseFreshness(base, now)).toBe('fresh');
    expect(evaluateReleaseFreshness({ ...base, stale: true }, now)).toBe('stale');
    expect(
      evaluateReleaseFreshness({ ...base, fetchedAt: '2026-12-01T00:00:00Z' }, now),
    ).toBe('expired');
    expect(formatBytes(1536)).toBe('1.5 KB');
  });
});
