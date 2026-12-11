import type { TranslationDict } from '@/i18n/zhCN';
import type { TaskColumnId } from '@/stores/tablePrefs';

export function getColumnLabel(id: TaskColumnId, t: TranslationDict): string {
  switch (id) {
    case 'filename':
      return t.table.name;
    case 'category':
      return t.table.category;
    case 'queue':
      return t.table.queue;
    case 'size':
      return t.table.size;
    case 'progress':
      return t.table.progress;
    case 'speed':
      return t.table.speed;
    case 'eta':
      return t.table.eta;
    case 'status':
      return t.table.status;
    case 'created_at':
      return t.table.createdAt;
    case 'last_attempt_at':
      return t.table.lastAttemptAt;
    case 'save_path':
      return t.table.savePath;
    case 'referer':
      return t.table.referer;
    case 'description':
      return t.table.description;
  }
}
