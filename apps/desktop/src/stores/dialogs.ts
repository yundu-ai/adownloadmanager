import { create } from 'zustand';

export type BatchIoTab = 'pattern' | 'import' | 'export';

export interface DialogsState {
  addDownloadOpen: boolean;
  addDownloadInitialUrl: string;
  addMediaOpen: boolean;
  clipboardImportOpen: boolean;
  batchIoOpen: boolean;
  batchIoInitialTab: BatchIoTab;
  propertiesTaskId: string | null;
  batchSaveDirTaskIds: string[] | null;
  deleteConfirmTaskIds: string[] | null;
  openAddDownload: (initialUrl?: string) => void;
  closeAddDownload: () => void;
  openAddMedia: () => void;
  closeAddMedia: () => void;
  openClipboardImport: () => void;
  closeClipboardImport: () => void;
  openBatchIo: (tab?: BatchIoTab) => void;
  closeBatchIo: () => void;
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
  batchIoOpen: false,
  batchIoInitialTab: 'pattern' as BatchIoTab,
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
  openBatchIo: (tab = 'pattern') =>
    set({ batchIoOpen: true, batchIoInitialTab: tab }),
  closeBatchIo: () => set({ batchIoOpen: false }),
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
