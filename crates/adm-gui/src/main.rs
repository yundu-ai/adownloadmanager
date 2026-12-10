#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod categories_tab;
mod clipboard_drop;
mod dialogs;
mod fonts;
mod i18n;
mod ipc_client;
mod offer_dialog;
mod options;
mod picker;
mod progress_window;
mod sidebar;
mod speed_limiter_ui;
mod task_properties;
mod task_table;
mod tray;
mod widgets;

use adm_ipc::{
    AppSettings, ConflictPolicy, MessageBody, DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, DEFAULT_WS_PORT,
    MAIN_QUEUE_ID,
};
use adm_platform::{gui_lock_path, SingleInstanceLock};
use eframe::egui;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

use clipboard_drop::{ClipboardMonitorState, DropTargetState};
use dialogs::AddDialogsState;
use i18n::{tr, translate_status, Language};
use ipc_client::{request_focus_existing_gui, DaemonClient};
use offer_dialog::OfferDialogsState;
use options::OptionsDialogState;
use progress_window::TaskProgressWindowsState;
use sidebar::{show_sidebar, SidebarFilter};
use speed_limiter_ui::SpeedLimiterUiState;
use task_properties::TaskPropertiesDialogState;
use task_table::{TableAction, TaskTableState};
use tray::{TrayAction, TrayHandle};
use widgets::{draw_segment_visualizer, format_bytes};

struct AdmGuiApp {
    _rt: Arc<Runtime>,
    _gui_lock: SingleInstanceLock,
    client: DaemonClient,
    tray: Option<TrayHandle>,
    main_window_hidden: bool,
    allow_exit: bool,
    filter: SidebarFilter,
    lang: Language,
    settings: AppSettings,
    seen_settings_version: u64,
    seen_focus_counter: u64,
    options_dlg: OptionsDialogState,
    add_dialogs: AddDialogsState,
    offer_dialogs: OfferDialogsState,
    progress_windows: TaskProgressWindowsState,
    clipboard_monitor: ClipboardMonitorState,
    drop_target: DropTargetState,
    props_dialog: TaskPropertiesDialogState,
    table: TaskTableState,
    speed_limiter_ui: SpeedLimiterUiState,
    transient_status: Option<(String, Instant)>,
}

impl AdmGuiApp {
    fn new(rt: Arc<Runtime>, gui_lock: SingleInstanceLock, client: DaemonClient) -> Self {
        let initial = AppSettings::default();
        let lang = Language::from_code(&initial.language);
        let default_conns = initial.default_max_connections;
        let initial_limit_kbps = initial.global_speed_limit_kbps;
        let options_dlg =
            OptionsDialogState::from_settings(initial.clone(), DEFAULT_MAIN_QUEUE_MAX_CONCURRENT);
        let tray = TrayHandle::try_create(lang);

        Self {
            _rt: rt,
            _gui_lock: gui_lock,
            client,
            tray,
            main_window_hidden: false,
            allow_exit: false,
            filter: SidebarFilter::All,
            lang,
            settings: initial,
            seen_settings_version: 0,
            seen_focus_counter: 0,
            options_dlg,
            add_dialogs: AddDialogsState::new(default_conns),
            offer_dialogs: OfferDialogsState::default(),
            progress_windows: TaskProgressWindowsState::default(),
            clipboard_monitor: ClipboardMonitorState::default(),
            drop_target: DropTargetState::default(),
            props_dialog: TaskPropertiesDialogState::default(),
            table: TaskTableState::default(),
            speed_limiter_ui: SpeedLimiterUiState::new(initial_limit_kbps),
            transient_status: None,
        }
    }

    fn apply_new_settings(&mut self, next: AppSettings) {
        self.lang = Language::from_code(&next.language);
        self.add_dialogs.new_connections = next.default_max_connections;
        self.speed_limiter_ui.sync_from_settings(&next);
        self.settings = next.clone();
        self.transient_status = Some((
            tr(self.lang).opt_saved_msg.to_string(),
            Instant::now() + Duration::from_secs(4),
        ));
        self.client.send(MessageBody::UpdateSettings { settings: next });
    }

    fn show_main_window(&mut self, ctx: &egui::Context) {
        self.main_window_hidden = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_main_window(&mut self, ctx: &egui::Context) {
        self.main_window_hidden = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn handle_tray_actions(&mut self, ctx: &egui::Context) {
        let actions = self
            .tray
            .as_ref()
            .map(TrayHandle::poll_actions)
            .unwrap_or_default();
        for action in actions {
            match action {
                TrayAction::ToggleMainWindow => {
                    if self.main_window_hidden {
                        self.show_main_window(ctx);
                    } else {
                        self.hide_main_window(ctx);
                    }
                }
                TrayAction::NewTask => {
                    self.show_main_window(ctx);
                    self.add_dialogs.new_connections = self.settings.default_max_connections;
                    self.add_dialogs.show_add_url = true;
                }
                TrayAction::ToggleSpeedLimiter => {
                    let next_enabled = !self.settings.speed_limiter_enabled;
                    self.settings.speed_limiter_enabled = next_enabled;
                    self.client.send(MessageBody::SetGlobalSpeedLimiter {
                        enabled: next_enabled,
                        limit_kbps: self.settings.global_speed_limit_kbps,
                    });
                }
                TrayAction::ToggleClipboardMonitor => {
                    let mut next = self.settings.clone();
                    next.clipboard_monitor_enabled = !next.clipboard_monitor_enabled;
                    self.apply_new_settings(next);
                }
                TrayAction::ToggleDropTarget => {
                    let mut next = self.settings.clone();
                    next.drop_target_enabled = !next.drop_target_enabled;
                    self.apply_new_settings(next);
                }
                TrayAction::PauseAll => {
                    self.client.send(MessageBody::PauseAllTasks);
                }
                TrayAction::ExitApp => {
                    self.allow_exit = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}

impl eframe::App for AdmGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(Duration::from_millis(200));

        // Handle close-to-tray behavior when user clicks the main window's close button.
        if ctx.input(|i| i.viewport().close_requested())
            && !self.allow_exit
            && self.settings.close_to_tray
            && self.tray.is_some()
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_main_window(ctx);
        }

        self.handle_tray_actions(ctx);

        let snap = self.client.snapshot();
        if snap.settings_version != self.seen_settings_version {
            self.seen_settings_version = snap.settings_version;
            self.settings = snap.settings.clone();
            self.lang = Language::from_code(&self.settings.language);
            self.add_dialogs.new_connections = self.settings.default_max_connections;
            self.speed_limiter_ui.sync_from_settings(&self.settings);
        }
        if snap.focus_counter != self.seen_focus_counter {
            self.seen_focus_counter = snap.focus_counter;
            self.show_main_window(ctx);
        }

        if !snap.connected
            || self
                .transient_status
                .as_ref()
                .is_some_and(|(_, exp)| Instant::now() >= *exp)
        {
            self.transient_status = None;
        }

        let s = tr(self.lang);
        let tasks_all = snap.tasks;
        let categories_all = snap.categories;
        let queues_all = snap.queues;
        let pending_offers = snap.pending_offers;
        let total_speed: u64 = tasks_all.iter().map(|t| t.speed_bps).sum();

        if let Some(tray) = self.tray.as_mut() {
            tray.update_status(self.lang, total_speed, self.settings.speed_limiter_enabled);
        }

        let main_queue_max = queues_all
            .iter()
            .find(|q| q.queue_id == MAIN_QUEUE_ID)
            .map(|q| q.max_concurrent)
            .unwrap_or(DEFAULT_MAIN_QUEUE_MAX_CONCURRENT);
        let proxy_text = snap.resolved_proxy;
        let status_line = self
            .transient_status
            .as_ref()
            .map(|(msg, _)| msg.clone())
            .unwrap_or_else(|| snap.status_msg.clone());

        // Top toolbar
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(format!("+ {}", s.btn_new_task)).clicked() {
                    self.add_dialogs.new_connections = self.settings.default_max_connections;
                    self.add_dialogs.show_add_url = true;
                }
                if ui.button(s.btn_media_stream).clicked() {
                    self.add_dialogs.show_add_media = true;
                }
                ui.separator();

                let sel_ids = self.table.selected_list();
                let has_sel = !sel_ids.is_empty();

                if ui.add_enabled(has_sel, egui::Button::new(s.btn_resume)).clicked() {
                    for id in &sel_ids {
                        self.client
                            .send(MessageBody::ResumeTask { task_id: id.clone() });
                    }
                }
                if ui.add_enabled(has_sel, egui::Button::new(s.btn_stop)).clicked() {
                    for id in &sel_ids {
                        self.client
                            .send(MessageBody::CancelTask { task_id: id.clone() });
                    }
                }
                if ui.button(s.btn_stop_all).clicked() {
                    self.client.send(MessageBody::PauseAllTasks);
                }
                ui.separator();

                if ui.add_enabled(has_sel, egui::Button::new(s.btn_delete)).clicked() {
                    self.table.open_delete_confirm(sel_ids);
                }
                if ui.button(s.btn_delete_all).clicked() {
                    self.client
                        .send(MessageBody::DeleteAllTasks { delete_files: false });
                    self.table.clear_selection();
                }
                ui.separator();

                if ui.button(s.btn_options).clicked() {
                    self.options_dlg.open_with(self.settings.clone(), main_queue_max);
                }
                ui.separator();

                self.speed_limiter_ui.draw_toolbar_controls(
                    ui,
                    self.lang,
                    &mut self.settings,
                    &self.client,
                );
                ui.separator();

                let mut picked_lang = self.lang;
                egui::ComboBox::from_id_salt("toolbar_lang")
                    .width(92.0)
                    .selected_text(picked_lang.display_name())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut picked_lang, Language::ZhCn, "简体中文");
                        ui.selectable_value(&mut picked_lang, Language::En, "English");
                    });
                if picked_lang != self.lang {
                    let mut next = self.settings.clone();
                    next.language = picked_lang.code().to_string();
                    self.apply_new_settings(next);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(74, 222, 128),
                        format!("{}: {}/s", s.total_speed, format_bytes(total_speed)),
                    );
                });
            });
            ui.add_space(4.0);
        });

        // Bottom live segment visualizer + status bar
        egui::TopBottomPanel::bottom("segment_panel")
            .min_height(130.0)
            .show(ctx, |ui| {
                ui.add_space(4.0);
                let selected = self
                    .table
                    .primary_selected
                    .as_deref()
                    .and_then(|id| tasks_all.iter().find(|t| t.task_id == id));

                if let Some(task) = selected {
                    ui.horizontal(|ui| {
                        ui.strong(&task.filename);
                        ui.label(format!(
                            "| {}: {} | {}: {} | {}: {}",
                            s.workers_label,
                            task.active_workers,
                            s.splits_label,
                            task.total_splits,
                            s.save_path_label,
                            task.output_path
                        ));
                        self.speed_limiter_ui.draw_task_limit_control(
                            ui,
                            self.lang,
                            task,
                            &self.client,
                        );
                    });
                    if task.status == "conflict" {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                egui::Color32::from_rgb(250, 204, 21),
                                translate_status(self.lang, &task.status),
                            );
                            for (label, policy) in [
                                (s.conflict_auto_rename, ConflictPolicy::AutoRename),
                                (s.conflict_overwrite, ConflictPolicy::Overwrite),
                                (s.conflict_skip, ConflictPolicy::Skip),
                            ] {
                                if ui.small_button(label).clicked() {
                                    self.client.send(MessageBody::ResolveConflict {
                                        task_id: task.task_id.clone(),
                                        policy,
                                    });
                                }
                            }
                        });
                    }
                    if task.status.starts_with("failed:") {
                        ui.colored_label(
                            egui::Color32::from_rgb(248, 113, 113),
                            translate_status(self.lang, &task.status),
                        );
                    }
                    ui.add_space(4.0);
                    draw_segment_visualizer(ui, self.lang, task.total_bytes, &task.segments);
                } else {
                    ui.label(s.select_task_hint);
                }
                ui.separator();
                ui.small(format!(
                    "{} | {}: {} | {}: {}",
                    status_line,
                    s.proxy_label,
                    proxy_text,
                    s.save_path_label,
                    self.settings.download_dir
                ));
            });

        // Left category & queue sidebar
        show_sidebar(
            ctx,
            self.lang,
            &tasks_all,
            &categories_all,
            &queues_all,
            &mut self.filter,
            &self.client,
        );

        // Center searchable, sortable, multi-select task table with context menu
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(action) = self.table.show(
                ui,
                ctx,
                self.lang,
                &tasks_all,
                &categories_all,
                &queues_all,
                &self.filter,
                &self.client,
            ) {
                match action {
                    TableAction::OpenProperties(task) => self.props_dialog.open_for(&task),
                    TableAction::OpenProgressWindow(tid) => self.progress_windows.open_task(tid),
                    TableAction::RequestDelete(_) => {}
                }
            }
        });

        self.clipboard_monitor.poll(&self.settings, &self.client);
        if self
            .drop_target
            .show(ctx, self.lang, self.settings.drop_target_enabled, &self.client)
        {
            let mut next = self.settings.clone();
            next.drop_target_enabled = false;
            self.apply_new_settings(next);
        }

        self.progress_windows
            .sync_auto_open(&tasks_all, self.settings.auto_open_progress_window);
        self.progress_windows
            .show(ctx, self.lang, &tasks_all, &self.client);
        self.add_dialogs.show(ctx, self.lang, &self.client);
        self.props_dialog.show(ctx, self.lang, &self.client);
        self.offer_dialogs.show(
            ctx,
            self.lang,
            &pending_offers,
            &categories_all,
            &queues_all,
            &self.settings.download_dir,
            &self.client,
        );
        if let Some((updated, next_max_concurrent)) =
            self.options_dlg
                .show(ctx, self.lang, &categories_all, &self.client)
        {
            self.apply_new_settings(updated);
            self.client.send(MessageBody::UpdateQueue {
                queue_id: MAIN_QUEUE_ID.into(),
                max_concurrent: next_max_concurrent,
            });
        }
    }
}

fn main() -> eframe::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let rt = Arc::new(
        tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("failed to create Tokio runtime"),
    );

    // Enforce single GUI instance: if another adm-gui is open, ask daemon to focus it and exit.
    let gui_lock = match SingleInstanceLock::try_acquire(&gui_lock_path()) {
        Ok(Some(lock)) => lock,
        Ok(None) => {
            rt.block_on(request_focus_existing_gui(DEFAULT_WS_PORT));
            return Ok(());
        }
        Err(e) => panic!("failed to acquire GUI instance lock: {e}"),
    };

    let client = DaemonClient::connect(&rt, DEFAULT_WS_PORT);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(tr(Language::ZhCn).app_title)
            .with_inner_size([1180.0, 700.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ADM",
        options,
        Box::new(move |cc| {
            fonts::install_cjk_fonts(&cc.egui_ctx);
            Ok(Box::new(AdmGuiApp::new(rt, gui_lock, client)))
        }),
    )
}
