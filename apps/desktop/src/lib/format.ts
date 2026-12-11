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

export function formatEta(downloaded: number, total: number | null, speedBps: number): string {
  if (total == null || total <= 0 || speedBps <= 0) return '—';
  const remaining = Math.max(0, total - downloaded);
  if (remaining === 0) return '0s';
  const secs = Math.ceil(remaining / speedBps);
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

export function computeTaskProgress(downloaded: number, total: number | null, status: string): number {
  if (isCompletedTaskStatus(status)) return 100;
  if (total == null || total <= 0) return 0;
  return Math.max(0, Math.min(100, (downloaded / total) * 100));
}
