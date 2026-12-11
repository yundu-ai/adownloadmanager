export const ADM_TASK_DRAG_MIME = 'application/x-adm-task-ids';

let activeDraggedTaskIds: string[] = [];

export function writeTaskDragPayload(
  dt: DataTransfer | null | undefined,
  taskIds: string[],
): void {
  const unique = Array.from(new Set(taskIds.filter(Boolean)));
  activeDraggedTaskIds = unique;
  if (!dt) return;
  try {
    dt.effectAllowed = 'move';
    dt.setData(ADM_TASK_DRAG_MIME, JSON.stringify(unique));
    dt.setData('text/plain', unique.join(','));
  } catch {
    // Some synthetic drag events omit writable DataTransfer storage.
  }
}

export function clearActiveDraggedTaskIds(): void {
  activeDraggedTaskIds = [];
}

export function peekActiveDraggedTaskIds(): string[] {
  return activeDraggedTaskIds;
}

export function hasTaskDragPayload(dt: DataTransfer | null | undefined): boolean {
  if (activeDraggedTaskIds.length > 0) return true;
  if (!dt || !dt.types) return false;
  return Array.from(dt.types).includes(ADM_TASK_DRAG_MIME);
}

export function readTaskDragPayload(dt: DataTransfer | null | undefined): string[] {
  if (dt) {
    try {
      const raw = dt.getData(ADM_TASK_DRAG_MIME);
      if (raw) {
        const parsed = JSON.parse(raw) as unknown;
        if (Array.isArray(parsed)) {
          const ids = parsed.filter((item): item is string => typeof item === 'string' && item.length > 0);
          if (ids.length > 0) return Array.from(new Set(ids));
        }
      }
    } catch {
      // Fall back to in-memory active drag state.
    }
  }
  return [...activeDraggedTaskIds];
}
