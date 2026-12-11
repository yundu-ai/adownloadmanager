import type {
  BatchDownloadItem,
  CategoryRule,
  DownloadOfferDto,
  DuplicateUrlAction,
  GrabberLayoutMode,
  GrabberProjectConfigDto,
  GrabberProjectStatusDto,
  GrabberTemplateDto,
  HealthDiagnosticsDto,
  MediaProbeResultDto,
  MediaSelectionDto,
  OfferAction,
  QueueCompletionAction,
  QueueDto,
  QueueScheduleDto,
  QueueType,
  RemuxBackendPreference,
  SegmentDto,
  SiteRule,
  TaskCompletionAction,
  TaskStatusDto,
  ZipEntryInfoDto,
} from './dto';
import type { AppSettings, ConflictPolicy, MediaPanelSettings } from './settings';

export type MessageBody =
  | {
      type: 'hello';
      client_version: string;
      browser: string;
      auth_token?: string | null;
    }
  | {
      type: 'welcome';
      protocol_version: number;
      daemon_version: string;
      ws_url: string;
      auth_token: string;
      capture_extensions: string[];
      excluded_domains: string[];
      site_rules?: SiteRule[];
      media_auto_best_quality?: boolean;
      force_capture_hotkey?: string;
      bypass_capture_hotkey?: string;
      media_panel?: MediaPanelSettings;
    }
  | {
      type: 'config_updated';
      capture_extensions: string[];
      excluded_domains: string[];
      site_rules?: SiteRule[];
      media_auto_best_quality?: boolean;
      force_capture_hotkey?: string;
      bypass_capture_hotkey?: string;
      media_panel?: MediaPanelSettings;
    }
  | { type: 'list_site_rules' }
  | { type: 'site_rules_list'; version: number; rules: SiteRule[] }
  | { type: 'import_site_rules_json'; json: string }
  | { type: 'ping' }
  | { type: 'pong' }
  | {
      type: 'offer_download';
      browser_download_id?: number | null;
      url: string;
      final_url?: string | null;
      filename?: string | null;
      mime?: string | null;
      file_size?: number | null;
      referer?: string | null;
      cookies?: string | null;
      user_agent?: string | null;
      headers?: Record<string, string>;
      method?: string | null;
      post_body_b64?: string | null;
      proxy_override?: string | null;
    }
  | {
      type: 'download_file';
      url: string;
      filename?: string | null;
      headers?: Record<string, string>;
      max_connections?: number | null;
      speed_limit_bps?: number | null;
      conflict_policy?: ConflictPolicy | null;
      method?: string | null;
      post_body_b64?: string | null;
      expected_checksum?: string | null;
      proxy_override?: string | null;
      save_dir?: string | null;
      queue_id?: string | null;
      start_now?: boolean | null;
      completion_action?: TaskCompletionAction | null;
    }
  | {
      type: 'preview_remote_zip';
      url: string;
      headers?: Record<string, string>;
      proxy_override?: string | null;
    }
  | {
      type: 'remote_zip_preview_result';
      url: string;
      total_bytes: number;
      entries: ZipEntryInfoDto[];
    }
  | {
      type: 'batch_download_files';
      items: BatchDownloadItem[];
      queue_id?: string | null;
      category?: string | null;
    }
  | {
      type: 'batch_import_clipboard';
      text: string;
      queue_id?: string | null;
      category?: string | null;
      start_now?: boolean;
    }
  | {
      type: 'batch_download_result';
      accepted_count: number;
      task_ids: string[];
    }
  | {
      type: 'duplicate_url_detected';
      pending_id: string;
      url: string;
      existing_task_id: string;
      existing_filename: string;
      existing_status: string;
      existing_output_path: string;
      suggested_filename: string;
      browser_download_id?: number | null;
    }
  | {
      type: 'resolve_duplicate_url';
      pending_id: string;
      action: DuplicateUrlAction;
    }
  | {
      type: 'duplicate_url_resolved';
      pending_id: string;
      action: DuplicateUrlAction;
      task_id?: string | null;
    }
  | {
      type: 'export_tasks';
      format: 'txt' | 'ef2' | string;
      task_ids?: string[];
      queue_id?: string | null;
    }
  | {
      type: 'exported_tasks';
      format: string;
      content: string;
      count: number;
    }
  | {
      type: 'download_decision';
      accepted: boolean;
      task_id?: string | null;
      reason?: string | null;
      offer_id?: string | null;
      pending_confirmation?: boolean;
    }
  | { type: 'download_offer_pending'; offer: DownloadOfferDto }
  | {
      type: 'respond_download_offer';
      offer_id: string;
      action: OfferAction;
      filename?: string | null;
      category?: string | null;
      save_dir?: string | null;
      queue_id?: string | null;
      conflict_policy?: ConflictPolicy | null;
      description?: string | null;
      expected_checksum?: string | null;
    }
  | {
      type: 'download_offer_resolved';
      offer_id: string;
      browser_download_id?: number | null;
      accepted: boolean;
      action: OfferAction;
      task_id?: string | null;
      reason?: string | null;
    }
  | { type: 'list_pending_offers' }
  | { type: 'pending_offers_list'; offers: DownloadOfferDto[] }
  | {
      type: 'probe_media';
      manifest_url: string;
      headers?: Record<string, string>;
      page_title?: string | null;
    }
  | { type: 'media_probe_result'; result: MediaProbeResultDto }
  | {
      type: 'download_media';
      manifest_url: string;
      filename?: string | null;
      headers?: Record<string, string>;
      remux_backend?: RemuxBackendPreference;
      selection?: MediaSelectionDto | null;
      proxy_override?: string | null;
      save_dir?: string | null;
      queue_id?: string | null;
      start_now?: boolean | null;
      completion_action?: TaskCompletionAction | null;
    }
  | { type: 'stop_live_recording'; task_id: string }
  | { type: 'list_tasks' }
  | { type: 'task_list'; tasks: TaskStatusDto[] }
  | { type: 'list_queues' }
  | { type: 'queue_list'; queues: QueueDto[] }
  | { type: 'update_queue'; queue_id: string; max_concurrent: number }
  | {
      type: 'create_queue';
      name: string;
      max_concurrent?: number | null;
      queue_type?: QueueType;
      sync_interval_mins?: number | null;
    }
  | {
      type: 'configure_queue';
      queue_id: string;
      name?: string | null;
      queue_type?: QueueType | null;
      max_concurrent?: number | null;
      sync_interval_mins?: number | null;
      retry_interval_secs?: number | null;
      max_retries?: number | null;
      schedule?: QueueScheduleDto | null;
      completion_action?: QueueCompletionAction | null;
      completion_command?: string | null;
      force_shutdown?: boolean | null;
    }
  | { type: 'delete_queue'; queue_id: string }
  | { type: 'reorder_queue_tasks'; queue_id: string; task_ids: string[] }
  | { type: 'start_queue'; queue_id: string }
  | { type: 'stop_queue'; queue_id: string }
  | { type: 'trigger_sync_queue'; queue_id: string }
  | {
      type: 'sync_queue_event';
      queue_id: string;
      task_id: string;
      outcome: string;
      message: string;
    }
  | {
      type: 'power_action_countdown';
      countdown_id: string;
      source: string;
      action: QueueCompletionAction;
      remaining_secs: number;
    }
  | { type: 'cancel_power_action'; countdown_id: string }
  | { type: 'power_action_cancelled'; countdown_id: string }
  | { type: 'cancel_task'; task_id: string }
  | { type: 'pause_all_tasks' }
  | { type: 'resume_task'; task_id: string }
  | { type: 'redownload_task'; task_id: string }
  | { type: 'begin_address_refresh'; task_id: string }
  | { type: 'cancel_address_refresh'; task_id: string }
  | {
      type: 'address_refresh_started';
      task_id: string;
      referer?: string | null;
      filename: string;
      task_kind: string;
    }
  | { type: 'address_refresh_ended'; task_id: string; completed: boolean }
  | { type: 'open_task_file'; task_id: string }
  | { type: 'reveal_task_in_folder'; task_id: string }
  | {
      type: 'update_task_properties';
      task_id: string;
      url?: string | null;
      filename?: string | null;
      save_dir?: string | null;
      referer?: string | null;
      description?: string | null;
      headers?: Record<string, string> | null;
      speed_limit_bps?: number | null;
      expected_checksum?: string | null;
      force_sync_without_validator?: boolean | null;
      ignore_quota?: boolean | null;
    }
  | { type: 'batch_change_save_dir'; task_ids: string[]; target_dir: string }
  | {
      type: 'verify_task_checksum';
      task_id: string;
      expected_checksum?: string | null;
      algorithm?: string | null;
    }
  | {
      type: 'checksum_result';
      task_id: string;
      algorithm: string;
      actual: string;
      expected?: string | null;
      status: string;
    }
  | {
      type: 'move_task';
      task_id: string;
      category?: string | null;
      queue_id?: string | null;
    }
  | { type: 'delete_task'; task_id: string; delete_file?: boolean }
  | { type: 'delete_all_tasks'; delete_files?: boolean }
  | { type: 'clear_completed_tasks'; delete_files?: boolean }
  | { type: 'get_settings' }
  | { type: 'settings_snapshot'; settings: AppSettings; resolved_proxy: string }
  | { type: 'update_settings'; settings: AppSettings }
  | { type: 'exclude_media_panel_domain'; domain: string }
  | { type: 'settings_updated'; settings: AppSettings; resolved_proxy: string }
  | { type: 'list_categories' }
  | { type: 'category_list'; categories: CategoryRule[] }
  | { type: 'upsert_category'; category: CategoryRule }
  | { type: 'delete_category'; id: string }
  | { type: 'set_global_speed_limiter'; enabled: boolean; limit_kbps: number }
  | { type: 'get_quota_status' }
  | {
      type: 'quota_status';
      enabled: boolean;
      used_bytes: number;
      limit_bytes: number;
      remaining_bytes: number;
      window_secs: number;
      reset_in_secs: number;
      quota_paused_task_ids: string[];
    }
  | { type: 'set_task_speed_limit'; task_id: string; rate_bps: number | null }
  | {
      type: 'set_task_completion_action';
      task_id: string;
      action: TaskCompletionAction;
    }
  | { type: 'resolve_conflict'; task_id: string; policy: ConflictPolicy }
  | { type: 'focus_gui' }
  | { type: 'get_diagnostics' }
  | { type: 'diagnostics_report'; report: HealthDiagnosticsDto }
  | { type: 'install_native_host'; browser: string; extension_id?: string | null }
  | { type: 'uninstall_native_host'; browser: string }
  | { type: 'set_autostart'; enabled: boolean }
  | { type: 'list_grabber_projects' }
  | { type: 'grabber_projects_list'; projects: GrabberProjectStatusDto[] }
  | { type: 'save_grabber_project'; config: GrabberProjectConfigDto }
  | { type: 'delete_grabber_project'; project_id: string }
  | { type: 'start_grabber_project'; project_id: string }
  | { type: 'stop_grabber_project'; project_id: string }
  | { type: 'grabber_project_update'; project: GrabberProjectStatusDto }
  | {
      type: 'enqueue_grabber_resources';
      project_id: string;
      resource_urls: string[];
      target_dir?: string | null;
      layout_mode?: GrabberLayoutMode | null;
      queue_id?: string | null;
    }
  | { type: 'list_grabber_templates' }
  | { type: 'grabber_templates_list'; templates: GrabberTemplateDto[] }
  | { type: 'save_grabber_template'; template: GrabberTemplateDto }
  | { type: 'delete_grabber_template'; template_id: string }
  | {
      type: 'sync_grabber_cookie';
      project_id?: string | null;
      site_url: string;
      cookie_header: string;
    }
  | { type: 'finalize_grabber_mirror'; project_id: string }
  | {
      type: 'task_progress';
      task_id: string;
      url: string;
      filename: string;
      output_path: string;
      downloaded_bytes: number;
      total_bytes: number | null;
      speed_bps: number;
      active_workers: number;
      total_splits: number;
      status: string;
      is_live_recording: boolean;
      recorded_duration_secs: number;
      segments: SegmentDto[];
    }
  | { type: 'ack'; ok: boolean; message?: string | null }
  | { type: 'error'; code: string; message: string };

export type Envelope<T extends MessageBody = MessageBody> = {
  seq: number;
  reply_to?: number;
} & T;
