mod en;
mod zh_cn;

use en::EN;
use zh_cn::ZH_CN;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    ZhCn,
    En,
}

impl Language {
    pub fn from_code(code: &str) -> Self {
        if code.to_ascii_lowercase().starts_with("en") {
            Self::En
        } else {
            Self::ZhCn
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::En => "en",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::ZhCn => "简体中文",
            Self::En => "English",
        }
    }
}

pub struct Strings {
    pub app_title: &'static str,
    // Toolbar
    pub btn_new_task: &'static str,
    pub btn_media_stream: &'static str,
    pub btn_resume: &'static str,
    pub btn_stop: &'static str,
    pub btn_stop_all: &'static str,
    pub btn_delete: &'static str,
    pub btn_delete_all: &'static str,
    pub btn_options: &'static str,
    pub btn_limiter_on: &'static str,
    pub btn_limiter_off: &'static str,
    pub btn_apply: &'static str,
    pub task_limit_label: &'static str,
    pub total_speed: &'static str,
    // Sidebar
    pub categories: &'static str,
    pub cat_all: &'static str,
    pub cat_active: &'static str,
    pub cat_queued: &'static str,
    pub cat_completed: &'static str,
    pub cat_paused: &'static str,
    pub cat_video: &'static str,
    pub cat_music: &'static str,
    pub cat_compressed: &'static str,
    pub cat_programs: &'static str,
    pub cat_documents: &'static str,
    pub cat_general: &'static str,
    // Queues
    pub queues_heading: &'static str,
    pub main_queue_name: &'static str,
    pub queue_running: &'static str,
    pub queue_stopped: &'static str,
    pub btn_start_queue: &'static str,
    pub btn_stop_queue: &'static str,
    pub queue_active_short: &'static str,
    pub queue_queued_short: &'static str,
    // Table columns
    pub col_file: &'static str,
    pub col_category: &'static str,
    pub col_size: &'static str,
    pub col_progress: &'static str,
    pub col_speed_splits: &'static str,
    pub col_eta: &'static str,
    pub col_added_at: &'static str,
    pub col_status: &'static str,
    pub empty_list_hint: &'static str,
    pub search_label: &'static str,
    pub search_hint: &'static str,
    pub selected_count_label: &'static str,
    // Context menu & dialogs
    pub ctx_open_file: &'static str,
    pub ctx_open_folder: &'static str,
    pub ctx_progress_window: &'static str,
    pub ctx_copy_url: &'static str,
    pub ctx_properties: &'static str,
    pub ctx_refresh_address: &'static str,
    pub ctx_cancel_refresh: &'static str,
    pub ctx_redownload: &'static str,
    pub ctx_move_category: &'static str,
    pub ctx_move_queue: &'static str,
    pub ctx_delete: &'static str,
    pub dlg_delete_title: &'static str,
    pub dlg_delete_prompt: &'static str,
    pub dlg_delete_with_file: &'static str,
    pub props_title: &'static str,
    pub props_description: &'static str,
    pub props_headers_label: &'static str,
    pub props_expected_checksum: &'static str,
    pub props_actual_checksum: &'static str,
    pub props_checksum_status: &'static str,
    pub props_post_process_result: &'static str,
    pub btn_verify_checksum: &'static str,
    pub checksum_verified: &'static str,
    pub checksum_mismatch: &'static str,
    pub checksum_computed: &'static str,
    pub opt_notifications_enabled: &'static str,
    pub opt_notification_sound: &'static str,
    pub opt_post_process_enabled: &'static str,
    pub opt_post_process_cmd: &'static str,
    pub opt_post_process_hint: &'static str,
    pub btn_browse: &'static str,
    // Tray & Clipboard / Drop Target
    pub tray_toggle_window: &'static str,
    pub tray_toggle_limiter: &'static str,
    pub tray_toggle_clipboard: &'static str,
    pub tray_toggle_drop_target: &'static str,
    pub tray_exit: &'static str,
    pub opt_close_to_tray: &'static str,
    pub opt_auto_open_progress: &'static str,
    pub opt_clipboard_monitor: &'static str,
    pub opt_drop_target: &'static str,
    pub drop_target_title: &'static str,
    pub drop_target_hint: &'static str,
    pub drop_target_add: &'static str,
    // Progress window
    pub prog_enable_limit: &'static str,
    pub prog_on_complete_label: &'static str,
    pub prog_action_none: &'static str,
    pub prog_action_open_file: &'static str,
    pub prog_action_open_folder: &'static str,
    pub prog_connections_heading: &'static str,
    pub prog_col_downloaded: &'static str,
    pub prog_col_speed: &'static str,
    pub prog_col_range: &'static str,
    pub conn_connecting: &'static str,
    pub conn_receiving: &'static str,
    pub conn_completed: &'static str,
    pub conn_pending: &'static str,
    pub btn_close: &'static str,
    // Bottom segment visualizer
    pub select_task_hint: &'static str,
    pub seg_wait_hint: &'static str,
    pub legend: &'static str,
    pub legend_active: &'static str,
    pub legend_done: &'static str,
    pub legend_pending: &'static str,
    pub total_segments_suffix: &'static str,
    pub workers_label: &'static str,
    pub splits_label: &'static str,
    pub save_path_label: &'static str,
    pub proxy_label: &'static str,
    // Modals & Download Offer
    pub dlg_add_url_title: &'static str,
    pub dlg_add_media_title: &'static str,
    pub offer_dialog_title: &'static str,
    pub offer_size_label: &'static str,
    pub offer_resume_label: &'static str,
    pub offer_resume_yes: &'static str,
    pub offer_resume_no: &'static str,
    pub offer_unknown: &'static str,
    pub offer_filename_label: &'static str,
    pub btn_offer_start_now: &'static str,
    pub btn_offer_download_later: &'static str,
    pub field_url: &'static str,
    pub field_manifest_url: &'static str,
    pub field_filename_opt: &'static str,
    pub field_output_mp4: &'static str,
    pub field_referer_opt: &'static str,
    pub field_max_conns: &'static str,
    pub field_speed_limit: &'static str,
    pub field_remux_backend: &'static str,
    pub backend_auto: &'static str,
    pub backend_native: &'static str,
    pub backend_ffmpeg: &'static str,
    pub btn_start_download: &'static str,
    pub btn_start_media: &'static str,
    pub btn_ok: &'static str,
    pub btn_cancel: &'static str,
    pub btn_reset_default: &'static str,
    // Options tabs
    pub options_title: &'static str,
    pub tab_general: &'static str,
    pub tab_categories: &'static str,
    pub tab_file_types: &'static str,
    pub tab_download: &'static str,
    pub tab_connection: &'static str,
    pub tab_proxy: &'static str,
    pub tab_integration: &'static str,
    pub diag_health_heading: &'static str,
    pub diag_daemon_label: &'static str,
    pub diag_ws_label: &'static str,
    pub diag_native_host_label: &'static str,
    pub diag_disconnected: &'static str,
    pub diag_ffmpeg_missing_short: &'static str,
    pub diag_autostart_label: &'static str,
    pub diag_ffmpeg_path_label: &'static str,
    pub diag_chrome_ext_id: &'static str,
    pub diag_btn_refresh: &'static str,
    pub diag_btn_start_daemon: &'static str,
    pub diag_btn_redetect: &'static str,
    pub diag_btn_install: &'static str,
    pub diag_btn_uninstall: &'static str,
    pub diag_btn_install_all: &'static str,
    pub opt_language: &'static str,
    pub opt_save_dir: &'static str,
    pub opt_silent_download_mode: &'static str,
    pub opt_media_auto_best: &'static str,
    pub btn_probe_media: &'static str,
    pub media_video_track: &'static str,
    pub media_audio_track: &'static str,
    pub media_subtitle_track: &'static str,
    pub media_audio_only: &'static str,
    pub media_none: &'static str,
    pub media_drm_blocked: &'static str,
    pub opt_conflict_policy: &'static str,
    pub conflict_auto_rename: &'static str,
    pub conflict_overwrite: &'static str,
    pub conflict_skip: &'static str,
    pub conflict_ask: &'static str,
    pub cat_field_name: &'static str,
    pub cat_field_exts: &'static str,
    pub cat_field_save_dir: &'static str,
    pub btn_add_category: &'static str,
    pub btn_save_category: &'static str,
    pub btn_delete_category: &'static str,
    pub cat_builtin_hint: &'static str,
    pub opt_capture_exts: &'static str,
    pub opt_excluded_domains: &'static str,
    pub opt_site_rules_title: &'static str,
    pub btn_import_site_rules: &'static str,
    pub opt_force_hotkey: &'static str,
    pub opt_space_separated: &'static str,
    pub opt_user_agent: &'static str,
    pub opt_default_conns: &'static str,
    pub opt_enable_limiter: &'static str,
    pub opt_max_concurrent: &'static str,
    pub opt_global_limit: &'static str,
    pub opt_host_rules_title: &'static str,
    pub opt_host_pattern_hint: &'static str,
    pub btn_add_rule: &'static str,
    pub btn_remove_rule: &'static str,
    pub opt_proxy_direct: &'static str,
    pub opt_proxy_system: &'static str,
    pub opt_proxy_manual: &'static str,
    pub opt_proxy_scheme: &'static str,
    pub opt_proxy_host: &'static str,
    pub opt_proxy_port: &'static str,
    pub opt_proxy_user: &'static str,
    pub opt_proxy_pass: &'static str,
    pub opt_saved_msg: &'static str,
}

pub fn tr(lang: Language) -> &'static Strings {
    match lang {
        Language::ZhCn => &ZH_CN,
        Language::En => &EN,
    }
}

pub fn translate_category(lang: Language, cat: &str) -> String {
    let s = tr(lang);
    match cat {
        "Video" => s.cat_video.to_string(),
        "Music" => s.cat_music.to_string(),
        "Compressed" => s.cat_compressed.to_string(),
        "Programs" => s.cat_programs.to_string(),
        "Documents" => s.cat_documents.to_string(),
        "General" => s.cat_general.to_string(),
        custom => custom.to_string(),
    }
}

pub fn translate_status(lang: Language, status: &str) -> String {
    if lang == Language::En {
        return match status {
            "queued" => "Queued".into(),
            other => other.to_string(),
        };
    }
    match status {
        "queued" => "排队中".into(),
        "downloading" => "下载中".into(),
        "paused" => "已暂停".into(),
        "completed" => "已完成".into(),
        "skipped" => "已跳过".into(),
        "conflict" => "文件冲突".into(),
        "remuxing" => "无损混流中".into(),
        "fetching manifest" => "解析清单中".into(),
        s if s.starts_with("completed (") => s.replacen("completed", "已完成", 1),
        s if s.starts_with("downloading (") => s.replacen("downloading", "分片下载中", 1),
        s if s.starts_with("failed:") => s.replacen("failed:", "失败:", 1),
        other => other.to_string(),
    }
}
