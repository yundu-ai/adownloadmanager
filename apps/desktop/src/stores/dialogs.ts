import { create } from 'zustand';

export interface DialogsState {
  addDownloadOpen: boolean;
  addDownloadInitialUrl: string;
  addMediaOpen: boolean;
  clipboardImportOpen: boolean;
  propertiesTaskId: string | null;
  batchSaveDirTaskIds: string[] | null;
  deleteConfirmTaskIds: string[] | null;
  openAddDownload: (initialUrl?: string) => void;
  closeAddDownload: () => void;
  openAddMedia: () => void;
  closeAddMedia: () => void;
  openClipboardImport: () => void;
  closeClipboardImport: () => void;
  openTaskProperties: (taskId: string) => void;
  closeTaskProperties: () => void;
  openBatchSaveDir: (taskIds: string[]) => void;
  closeBatchSaveDir: () => void;
  openDeleteConfirm: (taskIds: string[]) => void;
  closeDeleteConfirm: () => void;
  reset: () => void;
}

const initialState = {
  addDownloadOpen: false,
  addDownloadInitialUrl: '',
  addMediaOpen: false,
  clipboardImportOpen: false,
  propertiesTaskId: null as string | null,
  batchSaveDirTaskIds: null as string[] | null,
  deleteConfirmTaskIds: null as string[] | null,
};

export const useDialogsStore = create<DialogsState>((set) => ({
  ...initialState,
  openAddDownload: (initialUrl = '') =>
    set({ addDownloadOpen: true, addDownloadInitialUrl: initialUrl }),
  closeAddDownload: () => set({ addDownloadOpen: false, addDownloadInitialUrl: '' }),
  openAddMedia: () => set({ addMediaOpen: true }),
  closeAddMedia: () => set({ addMediaOpen: false }),
  openClipboardImport: () => set({ clipboardImportOpen: true }),
  closeClipboardImport: () => set({ clipboardImportOpen: false }),
  openTaskProperties: (taskId) => set({ propertiesTaskId: taskId }),
  closeTaskProperties: () => set({ propertiesTaskId: null }),
  openBatchSaveDir: (taskIds) =>
    set({ batchSaveDirTaskIds: taskIds.length > 0 ? [...taskIds] : null }),
  closeBatchSaveDir: () => set({ batchSaveDirTaskIds: null }),
  openDeleteConfirm: (taskIds) =>
    set({ deleteConfirmTaskIds: taskIds.length > 0 ? [...taskIds] : null }),
  closeDeleteConfirm: () => set({ deleteConfirmTaskIds: null }),
  reset: () => set(initialState),
}));
