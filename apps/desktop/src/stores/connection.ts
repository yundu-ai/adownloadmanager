import { create } from 'zustand';

export type ConnectionStatus = 'disconnected' | 'connecting' | 'connected' | 'error';

export interface ConnectionState {
  status: ConnectionStatus;
  wsUrl: string;
  daemonVersion: string;
  error: string | null;
  portableMode: boolean;
  dataDir: string;
  setConnecting: (wsUrl: string) => void;
  setConnected: (info: {
    wsUrl: string;
    daemonVersion: string;
    portableMode?: boolean;
    dataDir?: string;
  }) => void;
  setDisconnected: (error?: string | null) => void;
  setError: (error: string) => void;
  setRuntimeMeta: (portableMode: boolean, dataDir: string) => void;
  reset: () => void;
}

const initialState = {
  status: 'disconnected' as ConnectionStatus,
  wsUrl: '',
  daemonVersion: '',
  error: null as string | null,
  portableMode: false,
  dataDir: '',
};

export const useConnectionStore = create<ConnectionState>((set) => ({
  ...initialState,
  setConnecting: (wsUrl) => set({ status: 'connecting', wsUrl, error: null }),
  setConnected: ({ wsUrl, daemonVersion, portableMode, dataDir }) =>
    set((prev) => ({
      status: 'connected',
      wsUrl,
      daemonVersion,
      error: null,
      portableMode: portableMode ?? prev.portableMode,
      dataDir: dataDir ?? prev.dataDir,
    })),
  setDisconnected: (error = null) =>
    set({
      status: error ? 'error' : 'disconnected',
      error,
    }),
  setError: (error) => set({ status: 'error', error }),
  setRuntimeMeta: (portableMode, dataDir) => set({ portableMode, dataDir }),
  reset: () => set(initialState),
}));
