// Canonical TypeScript type definitions for ADM (A Download Manager) plugins.
// Aligned with `schemas/plugin/*.schema.json` and `crates/adm-plugin/src/host.rs`.

export type AdmLogLevel = "debug" | "info" | "warn" | "error";

export interface AdmHttpRequest {
  method: string;
  url: string;
  headers?: Record<string, string>;
  body?: string;
  timeout_ms?: number;
}

export interface AdmHttpResponse {
  status: number;
  final_url: string;
  headers: Record<string, string>;
  body: string;
}

export interface AdmProcessOutput {
  exit_code: number;
  stdout: string;
  stderr: string;
}

export interface AdmPluginHost<TSettings extends Record<string, unknown> = Record<string, unknown>> {
  /** Return user settings merged with `manifest.json -> settings_schema` defaults. */
  getSettings(): TSettings;
  /** Emit a structured diagnostic log entry owned by this plugin. */
  log(level: AdmLogLevel, message: string): void;
  /** Send a permission-checked HTTP request (requires `permissions.network.domains`). */
  httpRequest(req: AdmHttpRequest): AdmHttpResponse;
  /** Read UTF-8 text from an allowed path (requires `permissions.fs`). */
  fsReadText(path: string): string;
  /** Write UTF-8 text to an allowed path (requires `permissions.fs`). */
  fsWriteText(path: string, content: string): void;
  /** Run an allowlisted external executable directly without shell expansion (requires `permissions.process.programs`). */
  runProcess(program: string, args: string[]): AdmProcessOutput;
}

export interface CaptureMediaCandidate {
  url: string;
  kind?: string | null;
  mime?: string | null;
  label?: string | null;
  filename?: string | null;
  drm_protected?: boolean;
}

export interface CaptureSubtitleCandidate {
  url: string;
  language?: string | null;
  label?: string | null;
  format?: string | null;
}

export interface CaptureEnrichRequest {
  page_url: string;
  host: string;
  page_title?: string | null;
  fields?: Record<string, string | null | undefined>;
  raw_snapshots?: Record<string, unknown>;
  media?: CaptureMediaCandidate[];
  subtitles?: CaptureSubtitleCandidate[];
}

export interface CaptureExtraMedia {
  url: string;
  kind?: string | null;
  mime?: string | null;
  label?: string | null;
  filename?: string | null;
}

export interface CaptureEnrichResponse {
  filename?: string | null;
  title?: string | null;
  category?: string | null;
  subdirectory?: string | null;
  tags?: string[];
  metadata?: Record<string, string>;
  preferred_media_urls?: string[];
  exclude_media_urls?: string[];
  extra_media?: CaptureExtraMedia[];
  extra_subtitles?: CaptureSubtitleCandidate[];
}

export interface ResolveUrlRequest {
  url: string;
  host: string;
  headers?: Record<string, string>;
}

export interface ResolveUrlResponse {
  download_url: string;
  filename?: string | null;
  headers?: Record<string, string>;
  category?: string | null;
  subdirectory?: string | null;
  metadata?: Record<string, string>;
}

export interface BeforeDownloadRequest {
  task_id: string;
  url: string;
  host: string;
  filename: string;
  category?: string | null;
  headers?: Record<string, string>;
}

export interface BeforeDownloadResponse {
  filename?: string | null;
  headers_patch?: Record<string, string>;
  remove_headers?: string[];
  category?: string | null;
  subdirectory?: string | null;
}

export interface AfterDownloadRequest {
  task_id: string;
  url: string;
  host: string;
  filename: string;
  output_path: string;
  category?: string | null;
  total_bytes?: number | null;
}

export interface AfterDownloadResponse {
  notes?: string | null;
  artifacts_created?: string[];
}

declare global {
  const adm: AdmPluginHost;
}
