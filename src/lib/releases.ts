import type { LatestReleaseSnapshot } from '../types';

const FRESH_LIMIT_MS = 10 * 60 * 1000; // 10 minutes
const RETENTION_LIMIT_MS = 7 * 24 * 60 * 60 * 1000; // 7 days
const FUTURE_SKEW_MS = 60 * 1000;

export type ReleaseFreshness = 'fresh' | 'stale' | 'expired';

export function evaluateReleaseFreshness(
  snapshot: LatestReleaseSnapshot,
  nowMs = Date.now(),
): ReleaseFreshness {
  const fetchedMs = Date.parse(snapshot.fetchedAt);
  if (!Number.isFinite(fetchedMs) || fetchedMs > nowMs + FUTURE_SKEW_MS) {
    return 'expired';
  }
  const age = nowMs - fetchedMs;
  if (age >= RETENTION_LIMIT_MS) {
    return 'expired';
  }
  if (snapshot.stale || age >= FRESH_LIMIT_MS) {
    return 'stale';
  }
  return 'fresh';
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return '0 B';
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB'];
  let val = bytes / 1024;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  return `${val.toFixed(1)} ${units[idx]}`;
}
