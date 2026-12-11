import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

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

export type ChildWindowKind = 'offer' | 'drop_target' | 'progress' | 'complete';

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
): Promise<string | null> {
  if (!isTauriRuntime()) return null;
  return invoke<string>('open_child_window', {
    kind,
    payload: payload ?? null,
  });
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
