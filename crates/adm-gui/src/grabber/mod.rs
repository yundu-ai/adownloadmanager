mod preview;

use adm_ipc::{
    GrabberDomainScope, GrabberLayoutMode, GrabberProjectConfigDto, GrabberProjectStatusDto,
    MessageBody, QueueDto, MAIN_QUEUE_ID,
};
use eframe::egui;
use std::collections::HashSet;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::i18n::Language;
use crate::ipc_client::DaemonClient;
use crate::picker::pick_folder;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum GrabberStep {
    #[default]
    Configure,
    Preview,
}

#[derive(Default)]
pub struct GrabberWizardState {
    pub open: bool,
    step: GrabberStep,
    pub(super) tree_view: bool,
    pub(super) project_id: String,
    name: String,
    start_url: String,
    max_depth: u8,
    domain_scope: GrabberDomainScope,
    extensions_text: String,
    mime_text: String,
    min_size_kb: String,
    max_size_kb: String,
    cookie_header: String,
    use_site_logins: bool,
    max_concurrency: usize,
    polite_delay_ms: u64,
    pub(super) target_dir: String,
    pub(super) layout_mode: GrabberLayoutMode,
    pub(super) queue_id: String,
    pub(super) selected_urls: HashSet<String>,
    known_urls: HashSet<String>,
    seen_version: u64,
    pub(super) status_hint: String,
}

impl GrabberWizardState {
    pub fn open_wizard(&mut self, default_dir: &str) {
        self.open = true;
        if self.max_depth == 0 {
            self.reset_new(default_dir);
        }
    }

    fn reset_new(&mut self, default_dir: &str) {
        self.project_id.clear();
        self.name.clear();
        self.start_url.clear();
        self.max_depth = 2;
        self.domain_scope = GrabberDomainScope::SameHost;
        self.extensions_text.clear();
        self.mime_text.clear();
        self.min_size_kb.clear();
        self.max_size_kb.clear();
        self.cookie_header.clear();
        self.use_site_logins = true;
        self.max_concurrency = 4;
        self.polite_delay_ms = 0;
        self.target_dir = default_dir.to_string();
        self.layout_mode = GrabberLayoutMode::MirrorDirectory;
        self.queue_id = MAIN_QUEUE_ID.into();
        self.tree_view = true;
        self.selected_urls.clear();
        self.known_urls.clear();
        self.status_hint.clear();
    }

    fn load_project(&mut self, p: &GrabberProjectStatusDto) {
        self.project_id = p.config.project_id.clone();
        self.name = p.config.name.clone();
        self.start_url = p.config.start_url.clone();
        self.max_depth = p.config.max_depth.clamp(1, 5);
        self.domain_scope = p.config.domain_scope;
        self.extensions_text = p.config.include_extensions.join(", ");
        self.mime_text = p.config.include_mime_prefixes.join(", ");
        self.min_size_kb = p
            .config
            .min_size_bytes
            .map(|b| (b / 1024).to_string())
            .unwrap_or_default();
        self.max_size_kb = p
            .config
            .max_size_bytes
            .map(|b| (b / 1024).to_string())
            .unwrap_or_default();
        self.cookie_header = p.config.cookie_header.clone().unwrap_or_default();
        self.use_site_logins = p.config.use_site_logins;
        self.max_concurrency = p.config.max_concurrency.clamp(1, 8);
        self.polite_delay_ms = p.config.polite_delay_ms;
        self.target_dir = p.config.target_dir.clone();
        self.layout_mode = p.config.layout_mode;
        self.queue_id = p.config.queue_id.clone();
        self.selected_urls = p.resources.iter().map(|r| r.url.clone()).collect();
        self.known_urls = self.selected_urls.clone();
        self.status_hint.clear();
    }

    fn build_config(&mut self, default_dir: &str) -> GrabberProjectConfigDto {
        if self.project_id.trim().is_empty() {
            let ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            self.project_id = format!("grab_{ms:x}");
        }
        let parse_kb = |s: &str| {
            s.trim()
                .parse::<u64>()
                .ok()
                .filter(|&v| v > 0)
                .map(|kb| kb * 1024)
        };
        let cookie = Some(self.cookie_header.trim().to_string()).filter(|s| !s.is_empty());
        let target_dir = if self.target_dir.trim().is_empty() {
            default_dir.to_string()
        } else {
            self.target_dir.trim().to_string()
        };
        GrabberProjectConfigDto {
            project_id: self.project_id.clone(),
            name: self.name.trim().to_string(),
            start_url: self.start_url.trim().to_string(),
            max_depth: self.max_depth.clamp(1, 5),
            domain_scope: self.domain_scope,
            include_extensions: split_csv(&self.extensions_text),
            include_mime_prefixes: split_csv(&self.mime_text),
            min_size_bytes: parse_kb(&self.min_size_kb),
            max_size_bytes: parse_kb(&self.max_size_kb),
            cookie_header: cookie,
            use_site_logins: self.use_site_logins,
            max_concurrency: self.max_concurrency.clamp(1, 8),
            polite_delay_ms: self.polite_delay_ms,
            target_dir,
            layout_mode: self.layout_mode,
            queue_id: if self.queue_id.is_empty() {
                MAIN_QUEUE_ID.into()
            } else {
                self.queue_id.clone()
            },
        }
    }

    pub fn sync_updates(&mut self, version: u64, projects: &[GrabberProjectStatusDto]) {
        if version == self.seen_version {
            return;
        }
        self.seen_version = version;
        if let Some(active) = projects
            .iter()
            .find(|p| p.config.project_id == self.project_id)
        {
            for res in &active.resources {
                if self.known_urls.insert(res.url.clone()) {
                    self.selected_urls.insert(res.url.clone());
                }
            }
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        lang: Language,
        projects: &[GrabberProjectStatusDto],
        queues: &[QueueDto],
        default_dir: &str,
        client: &DaemonClient,
    ) {
        if !self.open {
            return;
        }
        let zh = lang == Language::ZhCn;
        let title = if zh {
            "站点抓取器 (Grabber Project)"
        } else {
            "Site Grabber Project Wizard"
        };
        let mut open = self.open;
        egui::Window::new(title)
            .open(&mut open)
            .resizable(true)
            .default_size([860.0, 560.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    self.draw_project_sidebar(ui, zh, projects, default_dir, client);
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.selectable_value(
                                &mut self.step,
                                GrabberStep::Configure,
                                if zh { "1. 抓取向导配置" } else { "1. Configure Crawl" },
                            );
                            ui.selectable_value(
                                &mut self.step,
                                GrabberStep::Preview,
                                if zh {
                                    "2. 资源树预览与下载"
                                } else {
                                    "2. Resource Tree & Enqueue"
                                },
                            );
                        });
                        ui.separator();

                        let active_proj = projects
                            .iter()
                            .find(|p| p.config.project_id == self.project_id);
                        match self.step {
                            GrabberStep::Configure => {
                                self.draw_config_step(
                                    ui,
                                    zh,
                                    active_proj,
                                    queues,
                                    default_dir,
                                    client,
                                );
                            }
                            GrabberStep::Preview => {
                                self.draw_preview_step(
                                    ui,
                                    zh,
                                    active_proj,
                                    queues,
                                    default_dir,
                                    client,
                                );
                            }
                        }
                        if !self.status_hint.is_empty() {
                            ui.add_space(4.0);
                            ui.colored_label(
                                egui::Color32::from_rgb(96, 165, 250),
                                &self.status_hint,
                            );
                        }
                    });
                });
            });
        self.open = open;
    }

    fn draw_project_sidebar(
        &mut self,
        ui: &mut egui::Ui,
        zh: bool,
        projects: &[GrabberProjectStatusDto],
        default_dir: &str,
        client: &DaemonClient,
    ) {
        ui.vertical(|ui| {
            ui.set_width(185.0);
            ui.strong(if zh { "已保存抓取项目" } else { "Saved Projects" });
            if ui
                .button(if zh { "+ 新建抓取项目" } else { "+ New Project" })
                .clicked()
            {
                self.reset_new(default_dir);
                self.step = GrabberStep::Configure;
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("grabber_proj_list")
                .max_height(440.0)
                .show(ui, |ui| {
                    for p in projects {
                        let is_cur = p.config.project_id == self.project_id;
                        let label = format!("{} [{}]", p.config.name, p.state);
                        if ui.selectable_label(is_cur, label).clicked() {
                            self.load_project(p);
                        }
                    }
                });
            if !self.project_id.is_empty()
                && ui
                    .button(if zh { "删除当前抓取项目" } else { "Delete Project" })
                    .clicked()
            {
                client.send(MessageBody::DeleteGrabberProject {
                    project_id: self.project_id.clone(),
                });
                self.reset_new(default_dir);
            }
        });
    }

    fn draw_config_step(
        &mut self,
        ui: &mut egui::Ui,
        zh: bool,
        active_proj: Option<&GrabberProjectStatusDto>,
        queues: &[QueueDto],
        default_dir: &str,
        client: &DaemonClient,
    ) {
        egui::Grid::new("grabber_cfg_grid")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label(if zh { "项目名称:" } else { "Project Name:" });
                ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(420.0));
                ui.end_row();

                ui.label(if zh { "起始 URL:" } else { "Start URL:" });
                ui.add(
                    egui::TextEdit::singleline(&mut self.start_url)
                        .hint_text("https://example.com/docs/")
                        .desired_width(420.0),
                );
                ui.end_row();

                ui.label(if zh { "爬取深度 (1-5):" } else { "Crawl Depth (1-5):" });
                ui.horizontal(|ui| {
                    ui.add(egui::Slider::new(&mut self.max_depth, 1..=5));
                    ui.label(if zh { "并发:" } else { "Concurrency:" });
                    ui.add(egui::DragValue::new(&mut self.max_concurrency).range(1..=8));
                    ui.label(if zh { "延迟(ms):" } else { "Delay(ms):" });
                    ui.add(egui::DragValue::new(&mut self.polite_delay_ms).range(0..=5000));
                });
                ui.end_row();

                ui.label(if zh { "域名边界:" } else { "Domain Scope:" });
                ui.horizontal(|ui| {
                    ui.radio_value(
                        &mut self.domain_scope,
                        GrabberDomainScope::SameHost,
                        if zh { "仅同域" } else { "Same Host" },
                    );
                    ui.radio_value(
                        &mut self.domain_scope,
                        GrabberDomainScope::IncludeSubdomains,
                        if zh { "含子域名" } else { "Include Subdomains" },
                    );
                    ui.radio_value(
                        &mut self.domain_scope,
                        GrabberDomainScope::AllowExternalResources,
                        if zh { "允许外链资源" } else { "Allow External Resources" },
                    );
                });
                ui.end_row();

                ui.label(if zh { "扩展名过滤:" } else { "Extensions:" });
                ui.add(
                    egui::TextEdit::singleline(&mut self.extensions_text)
                        .hint_text("png, jpg, pdf, zip")
                        .desired_width(420.0),
                );
                ui.end_row();

                ui.label(if zh { "MIME 前缀:" } else { "MIME Prefixes:" });
                ui.add(
                    egui::TextEdit::singleline(&mut self.mime_text)
                        .hint_text("image/, application/pdf")
                        .desired_width(420.0),
                );
                ui.end_row();

                ui.label(if zh { "文件大小(KB):" } else { "Size Range (KB):" });
                ui.horizontal(|ui| {
                    ui.label(if zh { "最小" } else { "Min" });
                    ui.add(egui::TextEdit::singleline(&mut self.min_size_kb).desired_width(80.0));
                    ui.label(if zh { "最大" } else { "Max" });
                    ui.add(egui::TextEdit::singleline(&mut self.max_size_kb).desired_width(80.0));
                });
                ui.end_row();

                ui.label("Cookie:");
                ui.add(
                    egui::TextEdit::singleline(&mut self.cookie_header)
                        .password(true)
                        .hint_text("session=...")
                        .desired_width(420.0),
                );
                ui.end_row();

                ui.label(if zh { "站点凭据:" } else { "Site Logins:" });
                ui.checkbox(
                    &mut self.use_site_logins,
                    if zh {
                        "自动复用已保存的 Site Login 凭据"
                    } else {
                        "Reuse saved Site Login credentials"
                    },
                );
                ui.end_row();

                ui.label(if zh { "目标目录:" } else { "Target Dir:" });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.target_dir).desired_width(340.0));
                    if ui.button(if zh { "浏览..." } else { "Browse..." }).clicked() {
                        if let Some(dir) = pick_folder(&self.target_dir) {
                            self.target_dir = dir;
                        }
                    }
                });
                ui.end_row();

                ui.label(if zh { "目录结构:" } else { "Layout:" });
                ui.horizontal(|ui| {
                    ui.radio_value(
                        &mut self.layout_mode,
                        GrabberLayoutMode::MirrorDirectory,
                        if zh { "保持原站相对目录" } else { "Mirror Site Directories" },
                    );
                    ui.radio_value(
                        &mut self.layout_mode,
                        GrabberLayoutMode::FlatDirectory,
                        if zh { "平铺到目标目录" } else { "Flat Directory" },
                    );
                });
                ui.end_row();

                ui.label(if zh { "目标队列:" } else { "Target Queue:" });
                preview::draw_queue_combo(ui, "grabber_cfg_queue", &mut self.queue_id, queues);
                ui.end_row();
            });

        ui.add_space(10.0);
        let crawling = active_proj.is_some_and(|p| p.state == "crawling");
        ui.horizontal(|ui| {
            if ui.button(if zh { "保存配置" } else { "Save Project" }).clicked() {
                let cfg = self.build_config(default_dir);
                client.send(MessageBody::SaveGrabberProject { config: cfg });
                self.status_hint = if zh { "已保存抓取项目" } else { "Project saved" }.into();
            }
            if ui
                .add_enabled(
                    !self.start_url.trim().is_empty(),
                    egui::Button::new(if zh {
                        "保存并开始抓取"
                    } else {
                        "Save & Start Crawl"
                    }),
                )
                .clicked()
            {
                let cfg = self.build_config(default_dir);
                let pid = cfg.project_id.clone();
                self.selected_urls.clear();
                self.known_urls.clear();
                client.send(MessageBody::SaveGrabberProject { config: cfg });
                client.send(MessageBody::StartGrabberProject { project_id: pid });
                self.step = GrabberStep::Preview;
                self.status_hint = if zh {
                    "抓取项目已启动..."
                } else {
                    "Crawl started..."
                }
                .into();
            }
            if ui
                .add_enabled(
                    crawling,
                    egui::Button::new(if zh { "中止抓取" } else { "Stop Crawl" }),
                )
                .clicked()
            {
                client.send(MessageBody::StopGrabberProject {
                    project_id: self.project_id.clone(),
                });
            }
        });
    }
}

fn split_csv(input: &str) -> Vec<String> {
    input
        .split([',', ';', ' '])
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}
