use adm_ipc::{
    GrabberLayoutMode, GrabberProjectStatusDto, GrabberResourceDto, MessageBody, QueueDto,
};
use eframe::egui;
use std::collections::{BTreeMap, HashSet};

use super::GrabberWizardState;
use crate::i18n::Strings;
use crate::ipc_client::DaemonClient;
use crate::widgets::format_bytes;

impl GrabberWizardState {
    pub(super) fn draw_preview_step(
        &mut self,
        ui: &mut egui::Ui,
        s: &Strings,
        active_proj: Option<&GrabberProjectStatusDto>,
        queues: &[QueueDto],
        default_dir: &str,
        client: &DaemonClient,
    ) {
        let g = &s.grabber;
        let Some(proj) = active_proj else {
            ui.label(g.preview_empty_hint.as_str());
            return;
        };

        let resources = &proj.resources;
        ui.horizontal(|ui| {
            ui.strong(format!(
                "{}: {} | {}: {} | {}: {} ({}: {})",
                g.label_state,
                proj.state,
                g.label_pages,
                proj.pages_crawled,
                g.label_resources,
                resources.len(),
                g.label_selected,
                self.selected_urls.len()
            ));
            if proj.state == "crawling" && ui.button(g.btn_stop.as_str()).clicked() {
                client.send(MessageBody::StopGrabberProject {
                    project_id: proj.config.project_id.clone(),
                });
            }
        });

        ui.horizontal_wrapped(|ui| {
            if ui.small_button(g.btn_select_all.as_str()).clicked() {
                self.selected_urls = resources.iter().map(|r| r.url.clone()).collect();
            }
            if ui.small_button(g.btn_select_none.as_str()).clicked() {
                self.selected_urls.clear();
            }
            if ui.small_button(g.btn_select_invert.as_str()).clicked() {
                self.selected_urls = resources
                    .iter()
                    .filter(|r| !self.selected_urls.contains(&r.url))
                    .map(|r| r.url.clone())
                    .collect();
            }
            for kind in [
                "image", "media", "document", "archive", "page", "style", "script",
            ] {
                if ui.small_button(format!("+{kind}")).clicked() {
                    toggle_kind(&mut self.selected_urls, resources, kind);
                }
            }
            ui.checkbox(&mut self.tree_view, g.directory_tree.as_str());
        });
        ui.separator();

        egui::ScrollArea::vertical()
            .id_salt("grabber_res_preview")
            .max_height(310.0)
            .show(ui, |ui| {
                if self.tree_view {
                    draw_directory_tree(ui, &mut self.selected_urls, resources);
                } else {
                    for r in resources {
                        draw_resource_row(ui, &mut self.selected_urls, r, true);
                    }
                }
            });

        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.radio_value(
                &mut self.layout_mode,
                GrabberLayoutMode::MirrorDirectory,
                g.layout_mirror.as_str(),
            );
            ui.radio_value(
                &mut self.layout_mode,
                GrabberLayoutMode::FlatDirectory,
                g.layout_flat.as_str(),
            );
            draw_queue_combo(
                ui,
                "grabber_enq_queue",
                &mut self.queue_id,
                queues,
                s.sidebar.main_queue_name.as_str(),
            );
            let sel_count = self.selected_urls.len();
            let count_str = sel_count.to_string();
            let btn_label = g.btn_enqueue_selected.replace("{count}", &count_str);
            if ui
                .add_enabled(sel_count > 0, egui::Button::new(btn_label))
                .clicked()
            {
                let target = if self.target_dir.trim().is_empty() {
                    default_dir.to_string()
                } else {
                    self.target_dir.trim().to_string()
                };
                client.send(MessageBody::EnqueueGrabberResources {
                    project_id: proj.config.project_id.clone(),
                    resource_urls: self.selected_urls.iter().cloned().collect(),
                    target_dir: Some(target),
                    layout_mode: Some(self.layout_mode),
                    queue_id: Some(self.queue_id.clone()),
                });
                self.status_hint = g.hint_enqueued.replace("{count}", &count_str);
            }
        });
    }
}

fn draw_directory_tree(
    ui: &mut egui::Ui,
    selected: &mut HashSet<String>,
    resources: &[GrabberResourceDto],
) {
    let mut grouped: BTreeMap<String, Vec<&GrabberResourceDto>> = BTreeMap::new();
    for r in resources {
        let folder = r
            .relative_path
            .rsplit_once('/')
            .map(|(dir, _)| format!("/{dir}"))
            .unwrap_or_else(|| "/".into());
        grouped.entry(folder).or_default().push(r);
    }
    for (folder, items) in grouped {
        let mut folder_checked = items.iter().all(|r| selected.contains(&r.url));
        ui.horizontal(|ui| {
            if ui.checkbox(&mut folder_checked, "").changed() {
                for r in &items {
                    if folder_checked {
                        selected.insert(r.url.clone());
                    } else {
                        selected.remove(&r.url);
                    }
                }
            }
            egui::CollapsingHeader::new(format!("{folder} ({})", items.len()))
                .default_open(true)
                .show(ui, |ui| {
                    for r in &items {
                        draw_resource_row(ui, selected, r, false);
                    }
                });
        });
    }
}

fn draw_resource_row(
    ui: &mut egui::Ui,
    selected: &mut HashSet<String>,
    r: &GrabberResourceDto,
    show_full_rel: bool,
) {
    let mut checked = selected.contains(&r.url);
    let size_txt = r.size_bytes.map(format_bytes).unwrap_or_else(|| "-".into());
    let name_display = if show_full_rel {
        &r.relative_path
    } else {
        &r.filename
    };
    let label = format!(
        "{name_display}  [{}]  ({size_txt}, d={})",
        r.resource_kind, r.depth
    );
    if ui.checkbox(&mut checked, label).changed() {
        if checked {
            selected.insert(r.url.clone());
        } else {
            selected.remove(&r.url);
        }
    }
}

fn toggle_kind(selected: &mut HashSet<String>, resources: &[GrabberResourceDto], kind: &str) {
    let matching: Vec<&String> = resources
        .iter()
        .filter(|r| r.resource_kind == kind)
        .map(|r| &r.url)
        .collect();
    if matching.is_empty() {
        return;
    }
    let all_sel = matching.iter().all(|u| selected.contains(*u));
    for u in matching {
        if all_sel {
            selected.remove(u);
        } else {
            selected.insert(u.clone());
        }
    }
}

pub(super) fn draw_queue_combo(
    ui: &mut egui::Ui,
    id: &str,
    queue_id: &mut String,
    queues: &[QueueDto],
    fallback_main_label: &str,
) {
    let cur_label = queues
        .iter()
        .find(|q| q.queue_id == *queue_id)
        .map(|q| q.name.as_str())
        .unwrap_or(fallback_main_label);
    egui::ComboBox::from_id_salt(id)
        .selected_text(cur_label)
        .show_ui(ui, |ui| {
            for q in queues {
                ui.selectable_value(queue_id, q.queue_id.clone(), &q.name);
            }
        });
}
