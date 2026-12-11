import {
  DEFAULT_WS_PORT,
  type Envelope,
  type MessageBody,
} from './types';
import {
  fetchDaemonConnectionInfo,
  isTauriRuntime,
} from '@/lib/tauriBridge';

export const WS_OVERRIDE_STORAGE_KEY = 'adm.desktop.ws.v1';

export interface ConnectionTarget {
  wsUrl: string;
  authToken: string;
  portableMode?: boolean;
  dataDir?: string;
}

export interface WsLike {
  readonly readyState: number;
  onopen: ((ev: Event) => void) | null;
  onmessage: ((ev: MessageEvent) => void) | null;
  onerror: ((ev: Event) => void) | null;
  onclose: ((ev: CloseEvent) => void) | null;
  send(data: string): void;
  close(code?: number, reason?: string): void;
}

export type WsFactory = (url: string) => WsLike;

export interface AdmWsClientOptions {
  clientVersion?: string;
  wsFactory?: WsFactory;
  resolveTarget?: () => Promise<ConnectionTarget>;
  requestTimeoutMs?: number;
  baseReconnectMs?: number;
  maxReconnectMs?: number;
  autoHydrate?: boolean;
  onMessage?: (envelope: Envelope) => void;
  onStatusChange?: (
    status: 'connecting' | 'connected' | 'disconnected' | 'error',
    detail?: {
      wsUrl?: string;
      daemonVersion?: string;
      error?: string;
      portableMode?: boolean;
      dataDir?: string;
    },
  ) => void;
}

interface PendingRequest {
  resolve: (env: Envelope) => void;
  reject: (err: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

export class AdmIpcError extends Error {
  readonly code: string;
  constructor(code: string, message: string) {
    super(message);
    this.name = 'AdmIpcError';
    this.code = code;
  }
}

export async function defaultResolveConnectionTarget(): Promise<ConnectionTarget> {
  if (isTauriRuntime()) {
    const info = await fetchDaemonConnectionInfo();
    if (info) {
      return {
        wsUrl: info.ws_url,
        authToken: info.auth_token,
        portableMode: info.portable_mode,
        dataDir: info.data_dir,
      };
    }
  }

  if (typeof window !== 'undefined') {
    const params = new URLSearchParams(window.location.search);
    const paramWs = params.get('ws')?.trim();
    const paramToken = params.get('token')?.trim();
    if (paramWs || paramToken) {
      const target: ConnectionTarget = {
        wsUrl: paramWs || `ws://127.0.0.1:${DEFAULT_WS_PORT}`,
        authToken: paramToken || '',
      };
      try {
        window.localStorage.setItem(WS_OVERRIDE_STORAGE_KEY, JSON.stringify(target));
      } catch {
        // Ignore storage restrictions.
      }
      return target;
    }

    try {
      const saved = window.localStorage.getItem(WS_OVERRIDE_STORAGE_KEY);
      if (saved) {
        const parsed = JSON.parse(saved) as Partial<ConnectionTarget>;
        if (parsed.wsUrl) {
          return {
            wsUrl: parsed.wsUrl,
            authToken: parsed.authToken ?? '',
          };
        }
      }
    } catch {
      // Ignore malformed storage data.
    }
  }

  return {
    wsUrl: `ws://127.0.0.1:${DEFAULT_WS_PORT}`,
    authToken: '',
  };
}

export function buildAuthenticatedWsUrl(wsUrl: string, authToken: string): string {
  const trimmed = wsUrl.trim().replace(/\/+$/, '');
  if (!authToken) {
    return trimmed;
  }
  const sep = trimmed.includes('?') ? '&' : '/?';
  return `${trimmed}${sep}token=${encodeURIComponent(authToken)}`;
}

const WS_OPEN = 1;

export class AdmWsClient {
  private ws: WsLike | null = null;
  private nextSeq = 1;
  private pending = new Map<number, PendingRequest>();
  private listeners = new Set<(env: Envelope) => void>();
  private reconnectTimer: ReturnType<typeof setTimeout> | null = null;
  private syncTimer: ReturnType<typeof setInterval> | null = null;
  private reconnectAttempts = 0;
  private manualClose = false;
  private target: ConnectionTarget | null = null;

  private readonly clientVersion: string;
  private readonly wsFactory: WsFactory;
  private readonly resolveTarget: () => Promise<ConnectionTarget>;
  private readonly requestTimeoutMs: number;
  private readonly baseReconnectMs: number;
  private readonly maxReconnectMs: number;
  private readonly autoHydrate: boolean;
  private readonly onStatusChange?: AdmWsClientOptions['onStatusChange'];

  constructor(options: AdmWsClientOptions = {}) {
    this.clientVersion = options.clientVersion ?? '0.1.0';
    this.wsFactory = options.wsFactory ?? ((url) => new WebSocket(url));
    this.resolveTarget = options.resolveTarget ?? defaultResolveConnectionTarget;
    this.requestTimeoutMs = options.requestTimeoutMs ?? 10_000;
    this.baseReconnectMs = options.baseReconnectMs ?? 500;
    this.maxReconnectMs = options.maxReconnectMs ?? 8_000;
    this.autoHydrate = options.autoHydrate ?? true;
    this.onStatusChange = options.onStatusChange;
    if (options.onMessage) {
      this.listeners.add(options.onMessage);
    }
  }

  subscribe(listener: (env: Envelope) => void): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  isOpen(): boolean {
    return this.ws !== null && this.ws.readyState === WS_OPEN;
  }

  async connect(): Promise<void> {
    this.manualClose = false;
    this.clearTimers();

    try {
      this.target = await this.resolveTarget();
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      this.onStatusChange?.('error', { error: msg });
      this.scheduleReconnect();
      return;
    }

    const { wsUrl, authToken, portableMode, dataDir } = this.target;
    this.onStatusChange?.('connecting', { wsUrl, portableMode, dataDir });

    const fullUrl = buildAuthenticatedWsUrl(wsUrl, authToken);
    let socket: WsLike;
    try {
      socket = this.wsFactory(fullUrl);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      this.onStatusChange?.('error', { wsUrl, error: msg });
      this.scheduleReconnect();
      return;
    }

    this.ws = socket;

    socket.onopen = () => {
      if (this.ws !== socket) return;
      this.reconnectAttempts = 0;
      void this.performHandshakeAndHydrate(wsUrl, authToken, portableMode, dataDir);
    };

    socket.onmessage = (event) => {
      if (this.ws !== socket) return;
      if (typeof event.data !== 'string') return;
      let parsed: Envelope;
      try {
        parsed = JSON.parse(event.data) as Envelope;
      } catch {
        return;
      }
      this.handleEnvelope(parsed);
    };

    socket.onerror = () => {
      if (this.ws !== socket) return;
      this.onStatusChange?.('error', {
        wsUrl,
        error: 'WebSocket connection error',
      });
    };

    socket.onclose = () => {
      if (this.ws !== socket) return;
      this.ws = null;
      this.stopSyncLoop();
      this.rejectAllPending(new Error('WebSocket disconnected'));
      this.onStatusChange?.('disconnected', { wsUrl });
      if (!this.manualClose) {
        this.scheduleReconnect();
      }
    };
  }

  disconnect(): void {
    this.manualClose = true;
    this.clearTimers();
    this.rejectAllPending(new Error('Client disconnected'));
    if (this.ws) {
      const sock = this.ws;
      this.ws = null;
      try {
        sock.close(1000, 'client shutdown');
      } catch {
        // Ignore close errors.
      }
    }
    this.onStatusChange?.('disconnected');
  }

  send(body: MessageBody): number {
    if (!this.ws || this.ws.readyState !== WS_OPEN) {
      throw new Error('WebSocket is not connected');
    }
    const seq = this.nextSeq++;
    const envelope: Envelope = { seq, ...body };
    this.ws.send(JSON.stringify(envelope));
    return seq;
  }

  request<T extends MessageBody = MessageBody>(
    body: MessageBody,
    timeoutMs = this.requestTimeoutMs,
  ): Promise<Envelope<T>> {
    return new Promise<Envelope<T>>((resolve, reject) => {
      let seq: number;
      try {
        seq = this.send(body);
      } catch (err) {
        reject(err instanceof Error ? err : new Error(String(err)));
        return;
      }

      const timer = setTimeout(() => {
        this.pending.delete(seq);
        reject(new Error(`IPC request '${body.type}' (seq=${seq}) timed out after ${timeoutMs}ms`));
      }, timeoutMs);

      this.pending.set(seq, {
        resolve: (env) => resolve(env as Envelope<T>),
        reject,
        timer,
      });
    });
  }

  private async performHandshakeAndHydrate(
    wsUrl: string,
    authToken: string,
    portableMode?: boolean,
    dataDir?: string,
  ): Promise<void> {
    try {
      const welcome = await this.request<Extract<MessageBody, { type: 'welcome' }>>({
        type: 'hello',
        client_version: this.clientVersion,
        browser: 'adm-desktop',
        auth_token: authToken || null,
      });

      this.onStatusChange?.('connected', {
        wsUrl: welcome.ws_url || wsUrl,
        daemonVersion: welcome.daemon_version,
        portableMode,
        dataDir,
      });

      if (this.autoHydrate) {
        this.hydrateSnapshots();
        this.startSyncLoop();
      }
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      this.onStatusChange?.('error', { wsUrl, error: msg });
      if (this.ws) {
        try {
          this.ws.close();
        } catch {
          // Ignore close errors.
        }
      }
    }
  }

  hydrateSnapshots(): void {
    const commands: MessageBody[] = [
      { type: 'list_tasks' },
      { type: 'list_queues' },
      { type: 'list_categories' },
      { type: 'get_settings' },
      { type: 'get_quota_status' },
      { type: 'list_grabber_projects' },
      { type: 'list_grabber_templates' },
      { type: 'list_pending_offers' },
      { type: 'get_diagnostics' },
    ];
    for (const cmd of commands) {
      try {
        this.send(cmd);
      } catch {
        break;
      }
    }
  }

  private handleEnvelope(env: Envelope): void {
    for (const listener of this.listeners) {
      listener(env);
    }

    if (typeof env.reply_to === 'number') {
      const entry = this.pending.get(env.reply_to);
      if (entry) {
        clearTimeout(entry.timer);
        this.pending.delete(env.reply_to);
        if (env.type === 'error') {
          entry.reject(new AdmIpcError(env.code, env.message));
        } else {
          entry.resolve(env);
        }
      }
    }
  }

  private startSyncLoop(): void {
    this.stopSyncLoop();
    this.syncTimer = setInterval(() => {
      if (!this.isOpen()) return;
      try {
        this.send({ type: 'get_quota_status' });
        this.send({ type: 'list_queues' });
      } catch {
        // Ignore transient send errors.
      }
    }, 5_000);
  }

  private stopSyncLoop(): void {
    if (this.syncTimer !== null) {
      clearInterval(this.syncTimer);
      this.syncTimer = null;
    }
  }

  private scheduleReconnect(): void {
    if (this.manualClose || this.reconnectTimer !== null) return;
    const delay = Math.min(
      this.maxReconnectMs,
      this.baseReconnectMs * 2 ** Math.min(this.reconnectAttempts, 5),
    );
    this.reconnectAttempts += 1;
    this.reconnectTimer = setTimeout(() => {
      this.reconnectTimer = null;
      void this.connect();
    }, delay);
  }

  private clearTimers(): void {
    if (this.reconnectTimer !== null) {
      clearTimeout(this.reconnectTimer);
      this.reconnectTimer = null;
    }
    this.stopSyncLoop();
  }

  private rejectAllPending(err: Error): void {
    for (const [seq, entry] of this.pending) {
      clearTimeout(entry.timer);
      entry.reject(err);
      this.pending.delete(seq);
    }
  }
}
