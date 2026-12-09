#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod categories_tab;
mod dialogs;
mod fonts;
mod i18n;
mod ipc_client;
mod options;
mod speed_limiter_ui;
mod widgets;

use adm_ipc::{AppSettings, MessageBody, TaskStatusDto, DEFAULT_WS_PORT};
use adm_platform::{gui_lock_path, SingleInstanceLock};
use eframe::egui;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;

use dialogs::AddDialogsState;
use i18n::{tr, translate_category, translate_status, Language};
use ipc_client::{request_focus_existing_gui, DaemonClient};
use options::OptionsDialogState;
use speed_limiter_ui::SpeedLimiterUiState;
use widgets::{draw_segment_visualizer, format_bytes};

#[derive(Clone, PartialEq, Eq)]
enum SidebarFilter {
    All,
    Active,
    Completed,
    Paused,
    Category(String),
}

struct AdmGuiApp {
    _rt: Arc<Runtime>,
    _gui_lock: SingleInstanceLock,
    client: DaemonClient,
    selected_task_id: Option<String>,
    filter: SidebarFilter,
    lang: Language,
    settings: AppSettings,
    seen_settings_version: u64,
    seen_focus_counter: u64,
    options_dlg: OptionsDialogState,
    add_dialogs: AddDialogsState,
    speed_limiter_ui: SpeedLimiterUiState,
    transient_status: Option<(String, Instant)>,
}

impl AdmGuiApp {
    fn new(rt: Arc<Runtime>, gui_lock: SingleInstanceLock, client: DaemonClient) -> Self {
        let initial = AppSettings::default();
        let lang = Language::from_code(&initial.language);
        let default_conns = initial.default_max_connections;
        let initial_limit_kbps = initial.global_speed_limit_kbps;
        let options_dlg = OptionsDialogState::from_settings(initial.clone());

        Self {
            _rt: rt,
            _gui_lock: gui_lock,
            client,
            selected_task_id: None,
            filter: SidebarFilter::All,
            lang,
            settings: initial,
            seen_settings_version: 0,
            seen_focus_counter: 0,
            options_dlg,
            add_dialogs: AddDialogsState::new(default_conns),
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

    fn matches_filter(&self, t: &TaskStatusDto) -> bool {
        match &self.filter {
            SidebarFilter::All => true,
            SidebarFilter::Active => {
                t.status.starts_with("downloading")
                    || t.status == "remuxing"
                    || t.status == "fetching manifest"
            }
            SidebarFilter::Completed => t.status.starts_with("completed") || t.status == "skipped",
            SidebarFilter::Paused => {
                t.status == "paused" || t.status == "conflict" || t.status.starts_with("failed")
            }
            SidebarFilter::Category(cat) => t.category.eq_ignore_ascii_case(cat),
        }
    }
}

impl eframe::App for AdmGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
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
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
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

                let sel_id = self.selected_task_id.clone();
                let has_sel = sel_id.is_some();

                if ui.add_enabled(has_sel, egui::Button::new(s.btn_resume)).clicked() {
                    if let Some(id) = sel_id.clone() {
                        self.client.send(MessageBody::ResumeTask { task_id: id });
                    }
                }
                if ui.add_enabled(has_sel, egui::Button::new(s.btn_stop)).clicked() {
                    if let Some(id) = sel_id.clone() {
                        self.client.send(MessageBody::CancelTask { task_id: id });
                    }
                }
                if ui.button(s.btn_stop_all).clicked() {
                    self.client.send(MessageBody::PauseAllTasks);
                }
                ui.separator();

                if ui.add_enabled(has_sel, egui::Button::new(s.btn_delete)).clicked() {
                    if let Some(id) = sel_id {
                        self.client.send(MessageBody::DeleteTask {
                            task_id: id,
                            delete_file: false,
                        });
                        self.selected_task_id = None;
                    }
                }
                if ui.button(s.btn_delete_all).clicked() {
                    self.client
                        .send(MessageBody::DeleteAllTasks { delete_files: false });
                    self.selected_task_id = None;
                }
                ui.separator();

                if ui.button(s.btn_options).clicked() {
                    self.options_dlg.open_with(self.settings.clone());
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
                    let total_speed: u64 = tasks_all.iter().map(|t| t.speed_bps).sum();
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
                    .selected_task_id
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

        // Left category sidebar
        egui::SidePanel::left("sidebar")
            .default_width(180.0)
            .show(ctx, |ui| {
                ui.add_space(6.0);
                ui.heading(s.categories);
                ui.separator();

                let mut filters: Vec<(String, SidebarFilter)> = vec![
                    (s.cat_all.to_string(), SidebarFilter::All),
                    (s.cat_active.to_string(), SidebarFilter::Active),
                    (s.cat_completed.to_string(), SidebarFilter::Completed),
                    (s.cat_paused.to_string(), SidebarFilter::Paused),
                ];
                if categories_all.is_empty() {
                    for name in ["Video", "Music", "Compressed", "Programs", "Documents", "General"]
                    {
                        filters.push((
                            translate_category(self.lang, name),
                            SidebarFilter::Category(name.to_string()),
                        ));
                    }
                } else {
                    for cat in &categories_all {
                        filters.push((
                            translate_category(self.lang, &cat.name),
                            SidebarFilter::Category(cat.name.clone()),
                        ));
                    }
                }

                for (label, f) in filters {
                    let count = tasks_all
                        .iter()
                        .filter(|t| match &f {
                            SidebarFilter::All => true,
                            SidebarFilter::Active => {
                                t.status.starts_with("downloading")
                                    || t.status == "remuxing"
                                    || t.status == "fetching manifest"
                            }
                            SidebarFilter::Completed => {
                                t.status.starts_with("completed") || t.status == "skipped"
                            }
                            SidebarFilter::Paused => {
                                t.status == "paused"
                                    || t.status == "conflict"
                                    || t.status.starts_with("failed")
                            }
                            SidebarFilter::Category(c) => t.category.eq_ignore_ascii_case(c),
                        })
                        .count();
                    if ui
                        .selectable_label(self.filter == f, format!("{label} ({count})"))
                        .clicked()
                    {
                        self.filter = f;
                    }
                }
            });

        // Center task table
        egui::CentralPanel::default().show(ctx, |ui| {
            let visible: Vec<&TaskStatusDto> =
                tasks_all.iter().filter(|t| self.matches_filter(t)).collect();

            if visible.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.label(s.empty_list_hint);
                });
                return;
            }

            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("tasks_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.strong(s.col_file);
                        ui.strong(s.col_category);
                        ui.strong(s.col_size);
                        ui.strong(s.col_progress);
                        ui.strong(s.col_speed_splits);
                        ui.strong(s.col_status);
                        ui.end_row();

                        for t in visible {
                            let is_sel = self.selected_task_id.as_deref() == Some(&t.task_id);
                            if ui.selectable_label(is_sel, &t.filename).clicked() {
                                self.selected_task_id = Some(t.task_id.clone());
                            }
                            ui.label(translate_category(self.lang, &t.category));
                            let size_str = match t.total_bytes {
                                Some(tot)
                                    if t.task_kind == "media"
                                        && !t.status.starts_with("completed") =>
                                {
                                    format!(
                                        "{} / ~{}",
                                        format_bytes(t.downloaded_bytes),
                                        format_bytes(tot)
                                    )
                                }
                                Some(tot) => format!(
                                    "{} / {}",
                                    format_bytes(t.downloaded_bytes),
                                    format_bytes(tot)
                                ),
                                None => format_bytes(t.downloaded_bytes),
                            };
                            ui.label(size_str);
                            let frac = if t.task_kind == "media"
                                && !t.segments.is_empty()
                                && !t.status.starts_with("completed")
                            {
                                let done = t
                                    .segments
                                    .iter()
                                    .filter(|sg| sg.state == "completed")
                                    .count();
                                (done as f32 / t.segments.len() as f32).clamp(0.0, 1.0)
                            } else {
                                match t.total_bytes {
                                    Some(tot) if tot > 0 => {
                                        (t.downloaded_bytes as f32 / tot as f32).clamp(0.0, 1.0)
                                    }
                                    _ => {
                                        if t.status.starts_with("completed") {
                                            1.0
                                        } else {
                                            0.0
                                        }
                                    }
                                }
                            };
                            ui.add(
                                egui::ProgressBar::new(frac)
                                    .desired_width(140.0)
                                    .show_percentage(),
                            );
                            ui.label(format!(
                                "{}/s | {} / {}",
                                format_bytes(t.speed_bps),
                                t.active_workers,
                                t.total_splits
                            ));
                            ui.label(translate_status(self.lang, &t.status));
                            ui.end_row();
                        }
                    });
            });
        });

        self.add_dialogs.show(ctx, self.lang, &self.client);
        if let Some(updated) =
            self.options_dlg
                .show(ctx, self.lang, &categories_all, &self.client)
        {
            self.apply_new_settings(updated);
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
            .with_inner_size([1080.0, 680.0]),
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
