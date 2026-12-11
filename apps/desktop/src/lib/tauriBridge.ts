import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';

export interface DaemonConnectionInfo {
  ws_url: string;
  auth_token: string;
  port: number;
  portable_mode: boolean;
  data_dir: string;
  daemon_spawned: boolean;
}

export type TaskbarProgressState =
  | 'none'
  | 'normal'
  | 'indeterminate'
  | 'paused'
  | 'error';

export type ChildWindowKind = 'offer' | 'drop' | 'drop_target' | 'progress' | 'complete';

export interface FileDragInfo {
  ready: boolean;
  canonical_path: string;
  file_url: string;
  filename: string;
  mime: string;
}

export interface NativeDragDropEvent {
  type: 'enter' | 'over' | 'drop' | 'leave';
  paths: string[];
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export async function fetchDaemonConnectionInfo(
  port?: number,
): Promise<DaemonConnectionInfo | null> {
  if (!isTauriRuntime()) {
    return null;
  }
  return invoke<DaemonConnectionInfo>('get_daemon_connection_info', {
    port: port ?? null,
  });
}

export async function syncTaskbarProgress(
  progress: number | null,
  state: TaskbarProgressState,
): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke('set_taskbar_progress', { progress, state });
  } catch {
    // Taskbar progress is best-effort across desktop environments.
  }
}

export async function syncCloseToTray(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke('set_close_to_tray', { enabled });
  } catch {
    // Ignore outside Tauri desktop runtime.
  }
}

export async function focusMainWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke('focus_main_window');
  } catch {
    // Ignore outside Tauri desktop runtime.
  }
}

export async function openChildWindow(
  kind: ChildWindowKind,
  payload?: string,
  options?: { minimized?: boolean },
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string>('open_child_window', {
    kind,
    payload: payload ?? null,
    minimized: options?.minimized ?? false,
  });
}

export async function closeChildWindow(label: string): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  try {
    return await invoke<boolean>('close_child_window', { label });
  } catch {
    return false;
  }
}

export async function toggleDropTargetWindow(): Promise<boolean | null> {
  if (!isTauriRuntime()) return null;
  try {
    return await invoke<boolean>('toggle_drop_target_window');
  } catch {
    return null;
  }
}

export async function closeCurrentWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await getCurrentWindow().close();
  } catch {
    // Ignore outside Tauri desktop runtime.
  }
}

export async function setAlwaysOnTop(
  enabled: boolean,
  label?: string,
): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke('set_always_on_top', {
      enabled,
      label: label ?? null,
    });
  } catch {
    // Ignore outside Tauri desktop runtime.
  }
}

export async function setWindowTitle(
  title: string,
  label?: string,
): Promise<void> {
  if (typeof document !== 'undefined') {
    document.title = title;
  }
  if (!isTauriRuntime()) return;
  try {
    await invoke('set_window_title', {
      title,
      label: label ?? null,
    });
  } catch {
    // Ignore outside Tauri desktop runtime.
  }
}

export async function openFileWithSystem(path: string): Promise<boolean> {
  if (!path.trim() || !isTauriRuntime()) return false;
  try {
    await invoke('open_file_with_system', { path });
    return true;
  } catch {
    return false;
  }
}

export async function readClipboardText(): Promise<string | null> {
  if (isTauriRuntime()) {
    try {
      return await invoke<string | null>('read_clipboard_text');
    } catch {
      return null;
    }
  }
  if (
    typeof navigator !== 'undefined' &&
    navigator.clipboard &&
    typeof navigator.clipboard.readText === 'function'
  ) {
    if (typeof document !== 'undefined' && typeof document.hasFocus === 'function' && !document.hasFocus()) {
      return null;
    }
    try {
      return await navigator.clipboard.readText();
    } catch {
      return null;
    }
  }
  return null;
}

export async function readLocalLinkFile(path: string): Promise<string | null> {
  if (!path.trim() || !isTauriRuntime()) return null;
  try {
    return await invoke<string>('read_local_link_file', { path });
  } catch {
    return null;
  }
}

export async function startFileDrag(path: string): Promise<FileDragInfo | null> {
  if (!path.trim() || !isTauriRuntime()) return null;
  try {
    return await invoke<FileDragInfo>('start_file_drag', { path });
  } catch {
    return null;
  }
}

export async function listenWebviewDragDrop(
  handler: (event: NativeDragDropEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  try {
    return await getCurrentWebview().onDragDropEvent((event) => {
      const payload = event.payload;
      if (payload.type === 'enter') {
        handler({ type: 'enter', paths: payload.paths });
      } else if (payload.type === 'over') {
        handler({ type: 'over', paths: [] });
      } else if (payload.type === 'drop') {
        handler({ type: 'drop', paths: payload.paths });
      } else {
        handler({ type: 'leave', paths: [] });
      }
    });
  } catch {
    return () => {};
  }
}

export async function listenTrayAction(
  handler: (action: string) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<{ action: string }>('adm://tray-action', (event) => {
    handler(event.payload.action);
  });
}

export interface PickFileOptions {
  title?: string;
  defaultPath?: string;
  filterName?: string;
  extensions?: string[];
}

export async function pickFolder(options?: {
  title?: string;
  defaultPath?: string;
}): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  try {
    return await invoke<string | null>('pick_folder', {
      title: options?.title ?? null,
      defaultPath: options?.defaultPath ?? null,
    });
  } catch {
    return null;
  }
}

export async function pickOpenFile(options?: PickFileOptions): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  try {
    return await invoke<string | null>('pick_open_file', {
      title: options?.title ?? null,
      defaultPath: options?.defaultPath ?? null,
      filterName: options?.filterName ?? null,
      extensions: options?.extensions ?? null,
    });
  } catch {
    return null;
  }
}

export async function pickSaveFile(options?: {
  title?: string;
  defaultPath?: string;
  defaultName?: string;
}): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  try {
    return await invoke<string | null>('pick_save_file', {
      title: options?.title ?? null,
      defaultPath: options?.defaultPath ?? null,
      defaultName: options?.defaultName ?? null,
    });
  } catch {
    return null;
  }
}

export async function writeExportFile(path: string, content: string): Promise<boolean> {
  if (!path.trim() || !isTauriRuntime()) return false;
  try {
    await invoke('write_export_file', { path, content });
    return true;
  } catch {
    return false;
  }
}
