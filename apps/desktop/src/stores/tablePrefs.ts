export type TaskColumnId =
  | 'filename'
  | 'category'
  | 'queue'
  | 'size'
  | 'progress'
  | 'speed'
  | 'eta'
  | 'status'
  | 'created_at'
  | 'last_attempt_at'
  | 'save_path'
  | 'referer'
  | 'description';

export interface TaskColumnMeta {
  id: TaskColumnId;
  defaultVisible: boolean;
  defaultWidth: number;
  minWidth: number;
  align: 'left' | 'right';
}

export interface TaskColumnConfig {
  id: TaskColumnId;
  visible: boolean;
  width: number;
}

export const TASK_COLUMN_DEFS: readonly TaskColumnMeta[] = [
  { id: 'filename', defaultVisible: true, defaultWidth: 230, minWidth: 140, align: 'left' },
  { id: 'category', defaultVisible: true, defaultWidth: 108, minWidth: 76, align: 'left' },
  { id: 'queue', defaultVisible: true, defaultWidth: 118, minWidth: 80, align: 'left' },
  { id: 'size', defaultVisible: true, defaultWidth: 140, minWidth: 96, align: 'right' },
  { id: 'progress', defaultVisible: true, defaultWidth: 156, minWidth: 112, align: 'left' },
  { id: 'speed', defaultVisible: true, defaultWidth: 144, minWidth: 96, align: 'right' },
  { id: 'eta', defaultVisible: true, defaultWidth: 84, minWidth: 68, align: 'right' },
  { id: 'status', defaultVisible: true, defaultWidth: 114, minWidth: 88, align: 'right' },
  { id: 'created_at', defaultVisible: true, defaultWidth: 156, minWidth: 128, align: 'right' },
  { id: 'last_attempt_at', defaultVisible: false, defaultWidth: 156, minWidth: 128, align: 'right' },
  { id: 'save_path', defaultVisible: false, defaultWidth: 210, minWidth: 120, align: 'left' },
  { id: 'referer', defaultVisible: false, defaultWidth: 180, minWidth: 110, align: 'left' },
  { id: 'description', defaultVisible: false, defaultWidth: 180, minWidth: 110, align: 'left' },
] as const;

export const TASK_COLUMN_MAP: Record<TaskColumnId, TaskColumnMeta> = Object.fromEntries(
  TASK_COLUMN_DEFS.map((c) => [c.id, c]),
) as Record<TaskColumnId, TaskColumnMeta>;

export function createDefaultTableColumns(): TaskColumnConfig[] {
  return TASK_COLUMN_DEFS.map((c) => ({
    id: c.id,
    visible: c.defaultVisible,
    width: c.defaultWidth,
  }));
}

export function clampColumnWidth(id: TaskColumnId, width: number): number {
  const min = TASK_COLUMN_MAP[id]?.minWidth ?? 72;
  if (!Number.isFinite(width)) return TASK_COLUMN_MAP[id]?.defaultWidth ?? 120;
  return Math.round(Math.max(min, Math.min(640, width)));
}

export function normalizeTableColumns(raw: unknown): TaskColumnConfig[] {
  if (!Array.isArray(raw)) return createDefaultTableColumns();
  const seen = new Set<TaskColumnId>();
  const result: TaskColumnConfig[] = [];

  for (const item of raw) {
    if (!item || typeof item !== 'object') continue;
    const candidate = item as Partial<TaskColumnConfig>;
    if (typeof candidate.id !== 'string' || !(candidate.id in TASK_COLUMN_MAP)) continue;
    const id = candidate.id as TaskColumnId;
    if (seen.has(id)) continue;
    seen.add(id);
    const meta = TASK_COLUMN_MAP[id];
    result.push({
      id,
      visible: typeof candidate.visible === 'boolean' ? candidate.visible : meta.defaultVisible,
      width: clampColumnWidth(id, typeof candidate.width === 'number' ? candidate.width : meta.defaultWidth),
    });
  }

  for (const def of TASK_COLUMN_DEFS) {
    if (!seen.has(def.id)) {
      result.push({ id: def.id, visible: def.defaultVisible, width: def.defaultWidth });
    }
  }

  if (!result.some((c) => c.visible)) {
    const filenameCol = result.find((c) => c.id === 'filename') ?? result[0];
    if (filenameCol) filenameCol.visible = true;
  }

  return result;
}

export type ToolbarButtonId =
  | 'add_url'
  | 'add_media'
  | 'batch_clipboard'
  | 'grabber'
  | 'resume'
  | 'pause'
  | 'stop_all'
  | 'clear_completed'
  | 'delete_selected';

export interface ToolbarButtonConfig {
  id: ToolbarButtonId;
  visible: boolean;
}

export const ALL_TOOLBAR_BUTTON_IDS: readonly ToolbarButtonId[] = [
  'add_url',
  'add_media',
  'batch_clipboard',
  'grabber',
  'resume',
  'pause',
  'stop_all',
  'clear_completed',
  'delete_selected',
] as const;

const TOOLBAR_BUTTON_SET = new Set<string>(ALL_TOOLBAR_BUTTON_IDS);

export function createDefaultToolbarButtons(): ToolbarButtonConfig[] {
  return ALL_TOOLBAR_BUTTON_IDS.map((id) => ({ id, visible: true }));
}

export function normalizeToolbarButtons(raw: unknown): ToolbarButtonConfig[] {
  if (!Array.isArray(raw)) return createDefaultToolbarButtons();
  const seen = new Set<ToolbarButtonId>();
  const result: ToolbarButtonConfig[] = [];

  for (const item of raw) {
    if (!item || typeof item !== 'object') continue;
    const candidate = item as Partial<ToolbarButtonConfig>;
    if (typeof candidate.id !== 'string' || !TOOLBAR_BUTTON_SET.has(candidate.id)) continue;
    const id = candidate.id as ToolbarButtonId;
    if (seen.has(id)) continue;
    seen.add(id);
    result.push({
      id,
      visible: typeof candidate.visible === 'boolean' ? candidate.visible : true,
    });
  }

  for (const id of ALL_TOOLBAR_BUTTON_IDS) {
    if (!seen.has(id)) {
      result.push({ id, visible: true });
    }
  }

  return result;
}

export function reorderById<T extends { id: string }>(
  items: T[],
  fromId: string,
  toId: string,
): T[] {
  if (fromId === toId) return items;
  const fromIdx = items.findIndex((i) => i.id === fromId);
  const toIdx = items.findIndex((i) => i.id === toId);
  if (fromIdx === -1 || toIdx === -1) return items;
  const next = [...items];
  const [moved] = next.splice(fromIdx, 1);
  next.splice(toIdx, 0, moved);
  return next;
}

export function moveById<T extends { id: string }>(
  items: T[],
  id: string,
  delta: -1 | 1,
): T[] {
  const idx = items.findIndex((i) => i.id === id);
  if (idx === -1) return items;
  const target = idx + delta;
  if (target < 0 || target >= items.length) return items;
  const next = [...items];
  const [moved] = next.splice(idx, 1);
  next.splice(target, 0, moved);
  return next;
}

export const MAX_URL_HISTORY = 30;

export function normalizeUrlHistory(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of raw) {
    if (typeof item !== 'string') continue;
    const trimmed = item.trim();
    if (trimmed && !seen.has(trimmed)) {
      seen.add(trimmed);
      out.push(trimmed);
      if (out.length >= MAX_URL_HISTORY) break;
    }
  }
  return out;
}
