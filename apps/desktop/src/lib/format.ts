export function isActiveTaskStatus(status: string): boolean {
  const s = status.toLowerCase();
  return (
    s.startsWith('downloading') ||
    s.startsWith('probing') ||
    s.startsWith('recording') ||
    s === 'active' ||
    s === 'remuxing' ||
    s === 'fetching manifest'
  );
}

export function isCompletedTaskStatus(status: string): boolean {
  const s = status.toLowerCase();
  return s === 'completed' || s === 'skipped';
}

export function isQueuedTaskStatus(status: string): boolean {
  return status.toLowerCase() === 'queued';
}

export function isPausedOrFailedTaskStatus(status: string): boolean {
  const s = status.toLowerCase();
  return (
    s === 'paused' ||
    s === 'quota_paused' ||
    s === 'conflict' ||
    s === 'failed' ||
    s === 'cancelled' ||
    s.startsWith('failed')
  );
}

export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes) || bytes < 0) return '—';
  if (bytes === 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  const exp = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
  const val = bytes / 1024 ** exp;
  return `${val >= 100 || exp === 0 ? val.toFixed(0) : val >= 10 ? val.toFixed(1) : val.toFixed(2)} ${units[exp]}`;
}

export function formatSpeed(bps: number): string {
  if (!Number.isFinite(bps) || bps <= 0) return '0 B/s';
  return `${formatBytes(bps)}/s`;
}

export function computeEtaSeconds(
  downloaded: number,
  total: number | null,
  speedBps: number,
): number {
  if (total == null || total <= 0 || speedBps <= 0) return Number.POSITIVE_INFINITY;
  const remaining = Math.max(0, total - downloaded);
  if (remaining === 0) return 0;
  return Math.ceil(remaining / speedBps);
}

export function formatEta(downloaded: number, total: number | null, speedBps: number): string {
  const secs = computeEtaSeconds(downloaded, total, speedBps);
  if (!Number.isFinite(secs)) return '—';
  if (secs === 0) return '0s';
  return formatDuration(secs);
}

export function formatDuration(totalSecs: number): string {
  if (!Number.isFinite(totalSecs) || totalSecs < 0) return '—';
  const secs = Math.floor(totalSecs);
  const h = Math.floor(secs / 3600);
  const m = Math.floor((secs % 3600) / 60);
  const s = secs % 60;
  if (h > 0) return `${h}h ${String(m).padStart(2, '0')}m`;
  if (m > 0) return `${m}m ${String(s).padStart(2, '0')}s`;
  return `${s}s`;
}

export function computeTaskProgress(
  downloaded: number,
  total: number | null,
  status: string,
): number {
  if (isCompletedTaskStatus(status)) return 100;
  if (total == null || total <= 0) return 0;
  return Math.max(0, Math.min(100, (downloaded / total) * 100));
}

/** Format a Unix epoch timestamp (seconds or milliseconds) in the user's local timezone. */
export function formatLocalTimestamp(unixTs: number | null | undefined): string {
  if (unixTs == null || !Number.isFinite(unixTs) || unixTs <= 0) return '—';
  const ms = unixTs > 1_000_000_000_000 ? unixTs : unixTs * 1000;
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return '—';
  const yyyy = d.getFullYear();
  const mm = String(d.getMonth() + 1).padStart(2, '0');
  const dd = String(d.getDate()).padStart(2, '0');
  const hh = String(d.getHours()).padStart(2, '0');
  const min = String(d.getMinutes()).padStart(2, '0');
  const ss = String(d.getSeconds()).padStart(2, '0');
  return `${yyyy}-${mm}-${dd} ${hh}:${min}:${ss}`;
}

export function extractParentDir(outputPath: string): string {
  if (!outputPath) return '';
  const trimmed = outputPath.replace(/[\\/]+$/, '');
  const lastSlash = Math.max(trimmed.lastIndexOf('/'), trimmed.lastIndexOf('\\'));
  if (lastSlash <= 0) return lastSlash === 0 ? '/' : '';
  return trimmed.slice(0, lastSlash);
}

export function formatByteRange(start: number, end: number): string {
  if (!Number.isFinite(start) || !Number.isFinite(end)) return '—';
  if (end <= start) return formatBytes(start);
  return `${formatBytes(start)} – ${formatBytes(end)}`;
}
