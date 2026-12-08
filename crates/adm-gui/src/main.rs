#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fonts;
mod i18n;
mod options;
mod widgets;

use adm_daemon::{run_pipe_server, run_ws_server, DownloadManager};
use adm_ipc::{load_or_create_token, TaskStatusDto, DEFAULT_WS_PORT};
use adm_media::RemuxBackend;
use adm_store::{default_download_dir, AppSettings, TaskStore};
use eframe::egui;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::runtime::Runtime;
use tracing::{error, info};

use i18n::{tr, translate_category, translate_status, Language};
use options::OptionsDialogState;
use widgets::{draw_segment_visualizer, format_bytes, infer_name};

#[derive(Clone, Copy, PartialEq, Eq)]
enum SidebarFilter {
    All,
    Active,
    Completed,
    Paused,
    Category(&'static str),
}

struct AdmGuiApp {
    rt: Arc<Runtime>,
    manager: DownloadManager,
    cached_tasks: Arc<Mutex<Vec<TaskStatusDto>>>,
    selected_task_id: Option<String>,
    filter: SidebarFilter,
    lang: Language,
    settings: AppSettings,
    options_dlg: OptionsDialogState,
    show_add_url: bool,
    new_url: String,
    new_filename: String,
    new_referer: String,
    new_connections: usize,
    new_limit_kbps: String,
    show_add_media: bool,
    new_media_url: String,
    new_media_filename: String,
    new_media_referer: String,
    new_media_backend: RemuxBackend,
    proxy_label: Arc<Mutex<String>>,
    status_msg: String,
}

impl AdmGuiApp {
    fn new(
        rt: Arc<Runtime>,
        manager: DownloadManager,
        settings: AppSettings,
        initial_proxy: String,
    ) -> Self {
        let cached_tasks = Arc::new(Mutex::new(Vec::new()));
        let poll_mgr = manager.clone();
        let poll_cache = cached_tasks.clone();
        rt.spawn(async move {
            loop {
                let list = poll_mgr.list_tasks_snapshot().await;
                if let Ok(mut g) = poll_cache.lock() {
                    *g = list;
                }
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        });

        let lang = Language::from_code(&settings.language);
        let default_conns = settings.default_max_connections;
        let options_dlg = OptionsDialogState::from_settings(settings.clone());

        Self {
            rt,
            manager,
            cached_tasks,
            selected_task_id: None,
            filter: SidebarFilter::All,
            lang,
            settings,
            options_dlg,
            show_add_url: false,
            new_url: String::new(),
            new_filename: String::new(),
            new_referer: String::new(),
            new_connections: default_conns,
            new_limit_kbps: "0".into(),
            show_add_media: false,
            new_media_url: String::new(),
            new_media_filename: String::new(),
            new_media_referer: String::new(),
            new_media_backend: RemuxBackend::Auto,
            proxy_label: Arc::new(Mutex::new(initial_proxy)),
            status_msg: format!("WS 127.0.0.1:{DEFAULT_WS_PORT} & Named Pipe"),
        }
    }

    fn apply_new_settings(&mut self, next: AppSettings) {
        self.lang = Language::from_code(&next.language);
        self.new_connections = next.default_max_connections;
        self.settings = next.clone();
        self.status_msg = tr(self.lang).opt_saved_msg.to_string();
        let mgr = self.manager.clone();
        let lbl = self.proxy_label.clone();
        self.rt.spawn(async move {
            if let Ok(r) = mgr.apply_settings(next).await {
                if let Ok(mut g) = lbl.lock() {
                    *g = format_resolved_proxy(&r);
                }
            }
        });
    }

    fn matches_filter(&self, t: &TaskStatusDto) -> bool {
        match self.filter {
            SidebarFilter::All => true,
            SidebarFilter::Active => {
                t.status.starts_with("downloading")
                    || t.status == "remuxing"
                    || t.status == "fetching manifest"
            }
            SidebarFilter::Completed => t.status.starts_with("completed"),
            SidebarFilter::Paused => t.status == "paused" || t.status.starts_with("failed"),
            SidebarFilter::Category(cat) => t.category.eq_ignore_ascii_case(cat),
        }
    }
}

impl eframe::App for AdmGuiApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.request_repaint_after(std::time::Duration::from_millis(200));
        let s = tr(self.lang);
        let tasks_all = self.cached_tasks.lock().map(|g| g.clone()).unwrap_or_default();
        let proxy_text = self.proxy_label.lock().map(|g| g.clone()).unwrap_or_default();

        // Top toolbar (IDM-style)
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if ui.button(format!("+ {}", s.btn_new_task)).clicked() {
                    self.new_connections = self.settings.default_max_connections;
                    self.show_add_url = true;
                }
                if ui.button(s.btn_media_stream).clicked() {
                    self.show_add_media = true;
                }
                ui.separator();

                let sel_id = self.selected_task_id.clone();
                let has_sel = sel_id.is_some();

                if ui.add_enabled(has_sel, egui::Button::new(s.btn_resume)).clicked() {
                    if let Some(id) = sel_id.clone() {
                        let mgr = self.manager.clone();
                        self.rt.spawn(async move { mgr.resume_task(&id).await; });
                    }
                }
                if ui.add_enabled(has_sel, egui::Button::new(s.btn_stop)).clicked() {
                    if let Some(id) = sel_id.clone() {
                        let mgr = self.manager.clone();
                        self.rt.spawn(async move { mgr.pause_task(&id).await; });
                    }
                }
                if ui.button(s.btn_stop_all).clicked() {
                    let mgr = self.manager.clone();
                    self.rt.spawn(async move { mgr.stop_all_tasks().await; });
                }
                ui.separator();

                if ui.add_enabled(has_sel, egui::Button::new(s.btn_delete)).clicked() {
                    if let Some(id) = sel_id {
                        let mgr = self.manager.clone();
                        self.rt.spawn(async move { mgr.delete_task(&id, false).await; });
                        self.selected_task_id = None;
                    }
                }
                if ui.button(s.btn_delete_all).clicked() {
                    let mgr = self.manager.clone();
                    self.rt.spawn(async move { mgr.delete_all_tasks().await; });
                    self.selected_task_id = None;
                }
                ui.separator();

                if ui.button(s.btn_options).clicked() {
                    self.options_dlg.open_with(self.settings.clone());
                }

                // Quick Language Switcher right in the toolbar!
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
                    self.status_msg,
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

                let filters: [(&str, SidebarFilter); 10] = [
                    (s.cat_all, SidebarFilter::All),
                    (s.cat_active, SidebarFilter::Active),
                    (s.cat_completed, SidebarFilter::Completed),
                    (s.cat_paused, SidebarFilter::Paused),
                    (s.cat_video, SidebarFilter::Category("Video")),
                    (s.cat_music, SidebarFilter::Category("Music")),
                    (s.cat_compressed, SidebarFilter::Category("Compressed")),
                    (s.cat_programs, SidebarFilter::Category("Programs")),
                    (s.cat_documents, SidebarFilter::Category("Documents")),
                    (s.cat_general, SidebarFilter::Category("General")),
                ];

                for (label, f) in filters {
                    let count = tasks_all
                        .iter()
                        .filter(|t| match f {
                            SidebarFilter::All => true,
                            SidebarFilter::Active => {
                                t.status.starts_with("downloading")
                                    || t.status == "remuxing"
                                    || t.status == "fetching manifest"
                            }
                            SidebarFilter::Completed => t.status.starts_with("completed"),
                            SidebarFilter::Paused => {
                                t.status == "paused" || t.status.starts_with("failed")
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
                                Some(tot) if t.task_kind == "media" && !t.status.starts_with("completed") => {
                                    format!("{} / ~{}", format_bytes(t.downloaded_bytes), format_bytes(tot))
                                }
                                Some(tot) => format!(
                                    "{} / {}",
                                    format_bytes(t.downloaded_bytes),
                                    format_bytes(tot)
                                ),
                                None => format_bytes(t.downloaded_bytes),
                            };
                            ui.label(size_str);
                            let frac = if t.task_kind == "media" && !t.segments.is_empty() && !t.status.starts_with("completed") {
                                let done = t.segments.iter().filter(|sg| sg.state == "completed").count();
                                (done as f32 / t.segments.len() as f32).clamp(0.0, 1.0)
                            } else {
                                match t.total_bytes {
                                    Some(tot) if tot > 0 => {
                                        (t.downloaded_bytes as f32 / tot as f32).clamp(0.0, 1.0)
                                    }
                                    _ => if t.status.starts_with("completed") { 1.0 } else { 0.0 },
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

        self.show_add_dialogs(ctx);
        if let Some(updated) = self.options_dlg.show(ctx, self.lang) {
            self.apply_new_settings(updated);
        }
    }
}

impl AdmGuiApp {
    fn show_add_dialogs(&mut self, ctx: &egui::Context) {
        let s = tr(self.lang);

        if self.show_add_url {
            let mut open = true;
            egui::Window::new(s.dlg_add_url_title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(s.field_url);
                    ui.add(egui::TextEdit::singleline(&mut self.new_url).desired_width(430.0));
                    ui.label(s.field_filename_opt);
                    ui.add(egui::TextEdit::singleline(&mut self.new_filename).desired_width(430.0));
                    ui.label(s.field_referer_opt);
                    ui.add(egui::TextEdit::singleline(&mut self.new_referer).desired_width(430.0));
                    ui.horizontal(|ui| {
                        ui.label(s.field_max_conns);
                        ui.add(egui::Slider::new(&mut self.new_connections, 1..=32));
                    });
                    ui.horizontal(|ui| {
                        ui.label(s.field_speed_limit);
                        ui.add(
                            egui::TextEdit::singleline(&mut self.new_limit_kbps)
                                .desired_width(80.0),
                        );
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(s.btn_start_download).clicked()
                            && !self.new_url.trim().is_empty()
                        {
                            let url = self.new_url.trim().to_string();
                            let fname = if self.new_filename.trim().is_empty() {
                                infer_name(&url)
                            } else {
                                self.new_filename.trim().to_string()
                            };
                            let mut headers = HashMap::new();
                            if !self.new_referer.trim().is_empty() {
                                headers.insert("Referer".into(), self.new_referer.trim().to_string());
                            }
                            let conns = self.new_connections;
                            let limit = self
                                .new_limit_kbps
                                .trim()
                                .parse::<u64>()
                                .ok()
                                .filter(|&k| k > 0)
                                .map(|k| k * 1024);
                            let mgr = self.manager.clone();
                            self.rt.spawn(async move {
                                mgr.spawn_file_download(url, fname, headers, conns, limit).await;
                            });
                            self.new_url.clear();
                            self.new_filename.clear();
                            self.new_referer.clear();
                            self.show_add_url = false;
                        }
                        if ui.button(s.btn_cancel).clicked() {
                            self.show_add_url = false;
                        }
                    });
                });
            if !open {
                self.show_add_url = false;
            }
        }

        if self.show_add_media {
            let mut open = true;
            egui::Window::new(s.dlg_add_media_title)
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(s.field_manifest_url);
                    ui.add(egui::TextEdit::singleline(&mut self.new_media_url).desired_width(430.0));
                    ui.label(s.field_output_mp4);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_media_filename)
                            .desired_width(430.0),
                    );
                    ui.label(s.field_referer_opt);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_media_referer)
                            .desired_width(430.0),
                    );
                    ui.horizontal(|ui| {
                        ui.label(s.field_remux_backend);
                        ui.selectable_value(
                            &mut self.new_media_backend,
                            RemuxBackend::Auto,
                            s.backend_auto,
                        );
                        ui.selectable_value(
                            &mut self.new_media_backend,
                            RemuxBackend::NativePureRust,
                            s.backend_native,
                        );
                        ui.selectable_value(
                            &mut self.new_media_backend,
                            RemuxBackend::FfmpegCopy,
                            s.backend_ffmpeg,
                        );
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(s.btn_start_media).clicked()
                            && !self.new_media_url.trim().is_empty()
                        {
                            let url = self.new_media_url.trim().to_string();
                            let fname = self.new_media_filename.trim().to_string();
                            let mut headers = HashMap::new();
                            if !self.new_media_referer.trim().is_empty() {
                                headers.insert(
                                    "Referer".into(),
                                    self.new_media_referer.trim().to_string(),
                                );
                            }
                            let backend = self.new_media_backend;
                            let mgr = self.manager.clone();
                            self.rt.spawn(async move {
                                mgr.spawn_media_download(url, fname, headers, backend).await;
                            });
                            self.new_media_url.clear();
                            self.new_media_referer.clear();
                            self.show_add_media = false;
                        }
                        if ui.button(s.btn_cancel).clicked() {
                            self.show_add_media = false;
                        }
                    });
                });
            if !open {
                self.show_add_media = false;
            }
        }
    }
}

fn format_resolved_proxy(r: &adm_core::ResolvedProxy) -> String {
    match &r.url {
        Some(u) => format!("{u} ({})", r.source),
        None => r.source.to_string(),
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

    let token = load_or_create_token().expect("failed to init IPC token");
    let store = TaskStore::open(&TaskStore::default_db_path()).expect("failed to open SQLite DB");
    let manager = DownloadManager::new(default_download_dir(), token, DEFAULT_WS_PORT, store)
        .expect("failed to initialize download manager");

    let (settings, initial_proxy) = rt.block_on(async {
        let s = manager.settings().await;
        let p = format_resolved_proxy(&manager.resolved_proxy().await);
        (s, p)
    });
    let lang = Language::from_code(&settings.language);

    let ws_mgr = manager.clone();
    let pipe_mgr = manager.clone();
    rt.spawn(async move {
        if let Err(e) = run_ws_server(DEFAULT_WS_PORT, ws_mgr).await {
            info!(error = %e, "embedded WS server skipped (another adm-daemon may be running)");
        }
    });
    rt.spawn(async move {
        if let Err(e) = run_pipe_server(pipe_mgr).await {
            error!(error = %e, "embedded Named Pipe server exited");
        }
    });

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(tr(lang).app_title)
            .with_inner_size([1080.0, 680.0]),
        ..Default::default()
    };

    eframe::run_native(
        "ADM",
        options,
        Box::new(move |cc| {
            fonts::install_cjk_fonts(&cc.egui_ctx);
            Ok(Box::new(AdmGuiApp::new(rt, manager, settings, initial_proxy)))
        }),
    )
}
