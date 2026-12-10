use adm_ipc::{
    CategoryRule, ConflictPolicy, DownloadOfferDto, MessageBody, OfferAction, QueueDto,
    MAIN_QUEUE_ID,
};
use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use crate::i18n::{tr, translate_category, Language};
use crate::ipc_client::DaemonClient;
use crate::picker::pick_folder;
use crate::widgets::format_bytes;

struct OfferDraft {
    filename: String,
    category: String,
    save_dir: String,
    queue_id: String,
    conflict_policy: ConflictPolicy,
    expected_checksum: String,
    responded: bool,
}

#[derive(Default)]
pub struct OfferDialogsState {
    drafts: HashMap<String, OfferDraft>,
}

impl OfferDialogsState {
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        lang: Language,
        pending_offers: &[DownloadOfferDto],
        categories: &[CategoryRule],
        queues: &[QueueDto],
        base_download_dir: &str,
        client: &DaemonClient,
    ) {
        let active_ids: HashSet<&str> = pending_offers
            .iter()
            .map(|o| o.offer_id.as_str())
            .collect();
        self.drafts
            .retain(|id, _| active_ids.contains(id.as_str()));

        let s = tr(lang);

        for offer in pending_offers {
            let draft = self
                .drafts
                .entry(offer.offer_id.clone())
                .or_insert_with(|| OfferDraft {
                    filename: offer.filename.clone(),
                    category: offer.category.clone(),
                    save_dir: offer.save_dir.clone(),
                    queue_id: offer.queue_id.clone(),
                    conflict_policy: offer.conflict_policy,
                    expected_checksum: String::new(),
                    responded: false,
                });

            if draft.responded {
                continue;
            }

            let viewport_id = egui::ViewportId::from_hash_of(("adm_offer", &offer.offer_id));
            let builder = egui::ViewportBuilder::default()
                .with_title(format!("{} — {}", s.offer_dialog_title, offer.filename))
                .with_inner_size([560.0, 360.0])
                .with_min_inner_size([460.0, 320.0])
                .with_always_on_top();

            let mut chosen_action: Option<OfferAction> = None;

            ctx.show_viewport_immediate(viewport_id, builder, |vp_ctx, _class| {
                if vp_ctx.input(|i| i.viewport().close_requested()) {
                    chosen_action = Some(OfferAction::Reject);
                }

                egui::CentralPanel::default().show(vp_ctx, |ui| {
                    ui.heading(s.offer_dialog_title);
                    ui.add_space(4.0);

                    egui::Grid::new(("offer_info_grid", &offer.offer_id))
                        .num_columns(2)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            ui.strong(s.field_url);
                            ui.add(
                                egui::Label::new(egui::RichText::new(&offer.url).monospace())
                                    .truncate(),
                            );
                            ui.end_row();

                            ui.strong(s.offer_size_label);
                            let size_text = offer
                                .file_size
                                .map(format_bytes)
                                .unwrap_or_else(|| s.offer_unknown.to_string());
                            let resume_text = match offer.supports_range {
                                Some(true) => s.offer_resume_yes,
                                Some(false) => s.offer_resume_no,
                                None => s.offer_unknown,
                            };
                            ui.label(format!(
                                "{size_text}  |  {}: {resume_text}",
                                s.offer_resume_label
                            ));
                            ui.end_row();

                            ui.strong(s.offer_filename_label);
                            ui.add(
                                egui::TextEdit::singleline(&mut draft.filename)
                                    .desired_width(380.0),
                            );
                            ui.end_row();

                            ui.strong(s.col_category);
                            let prev_cat = draft.category.clone();
                            egui::ComboBox::from_id_salt(("offer_cat", &offer.offer_id))
                                .width(220.0)
                                .selected_text(translate_category(lang, &draft.category))
                                .show_ui(ui, |ui| {
                                    for cat in categories {
                                        ui.selectable_value(
                                            &mut draft.category,
                                            cat.name.clone(),
                                            translate_category(lang, &cat.name),
                                        );
                                    }
                                });
                            if draft.category != prev_cat {
                                if let Some(rule) = categories
                                    .iter()
                                    .find(|c| c.name.eq_ignore_ascii_case(&draft.category))
                                {
                                    draft.save_dir =
                                        resolve_save_dir(base_download_dir, &rule.save_dir);
                                }
                            }
                            ui.end_row();

                            ui.strong(s.save_path_label);
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut draft.save_dir)
                                        .desired_width(305.0),
                                );
                                if ui.button(s.btn_browse).clicked() {
                                    if let Some(picked) = pick_folder(&draft.save_dir) {
                                        draft.save_dir = picked;
                                    }
                                }
                            });
                            ui.end_row();

                            ui.strong(s.queues_heading);
                            let selected_q_label = queues
                                .iter()
                                .find(|q| q.queue_id == draft.queue_id)
                                .map(|q| {
                                    if q.queue_id == MAIN_QUEUE_ID {
                                        s.main_queue_name.to_string()
                                    } else {
                                        q.name.clone()
                                    }
                                })
                                .unwrap_or_else(|| s.main_queue_name.to_string());
                            egui::ComboBox::from_id_salt(("offer_queue", &offer.offer_id))
                                .width(220.0)
                                .selected_text(selected_q_label)
                                .show_ui(ui, |ui| {
                                    for q in queues {
                                        let label = if q.queue_id == MAIN_QUEUE_ID {
                                            s.main_queue_name.to_string()
                                        } else {
                                            q.name.clone()
                                        };
                                        ui.selectable_value(
                                            &mut draft.queue_id,
                                            q.queue_id.clone(),
                                            label,
                                        );
                                    }
                                });
                            ui.end_row();

                            ui.strong(s.opt_conflict_policy);
                            let policy_label = match draft.conflict_policy {
                                ConflictPolicy::AutoRename => s.conflict_auto_rename,
                                ConflictPolicy::Overwrite => s.conflict_overwrite,
                                ConflictPolicy::Skip => s.conflict_skip,
                                ConflictPolicy::Ask => s.conflict_ask,
                            };
                            egui::ComboBox::from_id_salt(("offer_conflict", &offer.offer_id))
                                .width(280.0)
                                .selected_text(policy_label)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(
                                        &mut draft.conflict_policy,
                                        ConflictPolicy::AutoRename,
                                        s.conflict_auto_rename,
                                    );
                                    ui.selectable_value(
                                        &mut draft.conflict_policy,
                                        ConflictPolicy::Overwrite,
                                        s.conflict_overwrite,
                                    );
                                    ui.selectable_value(
                                        &mut draft.conflict_policy,
                                        ConflictPolicy::Skip,
                                        s.conflict_skip,
                                    );
                                    ui.selectable_value(
                                        &mut draft.conflict_policy,
                                        ConflictPolicy::Ask,
                                        s.conflict_ask,
                                    );
                                });
                            ui.end_row();

                            ui.strong(s.props_expected_checksum);
                            ui.add(
                                egui::TextEdit::singleline(&mut draft.expected_checksum)
                                    .desired_width(380.0),
                            );
                            ui.end_row();
                        });

                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(s.btn_offer_start_now).clicked() {
                            chosen_action = Some(OfferAction::StartNow);
                        }
                        if ui.button(s.btn_offer_download_later).clicked() {
                            chosen_action = Some(OfferAction::DownloadLater);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(s.btn_cancel).clicked() {
                                chosen_action = Some(OfferAction::Reject);
                            }
                        });
                    });
                });
            });

            if let Some(action) = chosen_action {
                draft.responded = true;
                let expected = {
                    let t = draft.expected_checksum.trim();
                    (!t.is_empty()).then(|| t.to_string())
                };
                client.send(MessageBody::RespondDownloadOffer {
                    offer_id: offer.offer_id.clone(),
                    action,
                    filename: Some(draft.filename.trim().to_string()),
                    category: Some(draft.category.clone()),
                    save_dir: Some(draft.save_dir.trim().to_string()),
                    queue_id: Some(draft.queue_id.clone()),
                    conflict_policy: Some(draft.conflict_policy),
                    expected_checksum: expected,
                });
            }
        }
    }
}

fn resolve_save_dir(base_download_dir: &str, cat_save_dir: &str) -> String {
    let trimmed = cat_save_dir.trim();
    if trimmed.is_empty() {
        return base_download_dir.to_string();
    }
    let path = PathBuf::from(trimmed);
    if path.is_absolute() {
        path.display().to_string()
    } else {
        PathBuf::from(base_download_dir)
            .join(path)
            .display()
            .to_string()
    }
}
