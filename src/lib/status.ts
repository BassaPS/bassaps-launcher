import type { ServiceStatusKind, StatusServiceItem, StatusSnapshot } from '../types';

const STALE_THRESHOLD_MS = 450_000; // 7 minutes 30 seconds (per status-api.md)
const FUTURE_SKEW_MS = 60_000; // 1 minute tolerance
const MIN_UPTIME_SAMPLES = 20;

export interface EvaluatedServiceRow {
  id: string;
  label: string;
  expectedProbe: 'http' | 'udp';
  effectiveStatus: ServiceStatusKind;
  lastCheckedAt: string | null;
  responseTimeMs: number | null;
  insufficientSamples: boolean;
  uptime24h: number | null;
}

export interface EvaluatedStatusView {
  overallStatus: ServiceStatusKind;
  updatedAt: string | null;
  rows: EvaluatedServiceRow[];
  incidentCount: number;
}

const DISPLAY_TARGETS: ReadonlyArray<{
  id: string;
  label: string;
  expectedProbe: 'http' | 'udp';
}> = [
  { id: 'm7h-http', label: 'M7H HTTP', expectedProbe: 'http' },
  { id: 'm7h-game', label: 'M7H Game UDP', expectedProbe: 'udp' },
  { id: 'account', label: 'Account Portal', expectedProbe: 'http' },
  { id: 'docs', label: 'Documentation', expectedProbe: 'http' },
];

function isFreshTimestamp(iso: string | null, nowMs: number): boolean {
  if (!iso) return false;
  const ts = Date.parse(iso);
  if (!Number.isFinite(ts)) return false;
  if (ts > nowMs + FUTURE_SKEW_MS) return false;
  return nowMs - ts <= STALE_THRESHOLD_MS;
}

function evaluateService(
  item: StatusServiceItem | undefined,
  expectedProbe: 'http' | 'udp',
  nowMs: number,
): Omit<EvaluatedServiceRow, 'id' | 'label' | 'expectedProbe'> {
  if (!item) {
    return {
      effectiveStatus: 'unknown',
      lastCheckedAt: null,
      responseTimeMs: null,
      insufficientSamples: true,
      uptime24h: null,
    };
  }
  if (!item.enabled) {
    return {
      effectiveStatus: 'not_monitored',
      lastCheckedAt: item.lastCheckedAt,
      responseTimeMs: null,
      insufficientSamples: true,
      uptime24h: null,
    };
  }

  const samples24h = item.samples?.['24h'] ?? 0;
  const insufficientSamples = samples24h < MIN_UPTIME_SAMPLES;
  const uptime24h = insufficientSamples ? null : (item.uptime?.['24h'] ?? null);

  if (item.monitoringType.toLowerCase() !== expectedProbe) {
    return {
      effectiveStatus: 'unknown',
      lastCheckedAt: item.lastCheckedAt,
      responseTimeMs: null,
      insufficientSamples,
      uptime24h,
    };
  }

  // Maintenance and explicit outage overrides may remain valid even if lastCheckedAt is stale.
  const isExplicitOverride =
    item.status === 'maintenance' ||
    item.status === 'partial_outage' ||
    item.status === 'major_outage';
  const effectiveStatus: ServiceStatusKind =
    isExplicitOverride || isFreshTimestamp(item.lastCheckedAt, nowMs)
      ? item.status
      : 'unknown';

  return {
    effectiveStatus,
    lastCheckedAt: item.lastCheckedAt,
    responseTimeMs: effectiveStatus === 'unknown' ? null : item.responseTimeMs,
    insufficientSamples,
    uptime24h,
  };
}

export function evaluateStatusSnapshot(
  snapshot: StatusSnapshot,
  nowMs = Date.now(),
): EvaluatedStatusView {
  const byId = new Map(snapshot.services.map((s) => [s.id, s]));

  const rows: EvaluatedServiceRow[] = DISPLAY_TARGETS.map((target) => ({
    id: target.id,
    label: target.label,
    expectedProbe: target.expectedProbe,
    ...evaluateService(byId.get(target.id), target.expectedProbe, nowMs),
  }));

  let overallStatus = snapshot.overallStatus;
  if (overallStatus === 'operational') {
    const enabledRows = rows.filter((r) => r.effectiveStatus !== 'not_monitored');
    const anyDegradedOrUnknown = enabledRows.some((r) => r.effectiveStatus !== 'operational');
    if (
      enabledRows.length === 0 ||
      anyDegradedOrUnknown ||
      !isFreshTimestamp(snapshot.updatedAt, nowMs)
    ) {
      overallStatus = 'unknown';
    }
  }

  return {
    overallStatus,
    updatedAt: snapshot.updatedAt,
    rows,
    incidentCount: snapshot.incidentCount,
  };
}

export function formatJstTimestamp(iso: string | null): string {
  if (!iso) return '--';
  const date = new Date(iso);
  if (!Number.isFinite(date.getTime())) return '--';
  try {
    return (
      new Intl.DateTimeFormat('ja-JP', {
        timeZone: 'Asia/Tokyo',
        month: '2-digit',
        day: '2-digit',
        hour: '2-digit',
        minute: '2-digit',
      }).format(date) + ' JST'
    );
  } catch {
    return iso;
  }
}
