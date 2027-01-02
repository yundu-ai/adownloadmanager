//! Settings Tabs: Categories CRUD and Capture / Hotkeys / Media Panel / Legacy Site Rules JSON.

use std::sync::Arc;

use adm_desktop_core::helpers::settings::{
    BYPASS_HOTKEY_PRESETS, FORCE_HOTKEY_PRESETS, parse_extensions_list, parse_list_tokens,
    validate_site_rules_json,
};
use adm_ipc::{AppSettings, CategoryRule, MessageBody};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{Select, SelectOption, Switch, TextInput, TextInputMode};

use crate::context::AppCtx;
use crate::ui::kit::{
    body_text, card, danger_button, field_row, hstack, muted_text, primary_button, subtle_button,
    title_text, vstack,
};
use crate::ui::settings::fields::SettingsTextFields;

#[derive(Clone)]
pub struct CategoriesFormState {
    pub name: Signal<TextEditor>,
    pub extensions: Signal<TextEditor>,
    pub domains: Signal<TextEditor>,
    pub save_dir: Signal<TextEditor>,
    pub site_rules_json: Signal<TextEditor>,
}

impl CategoriesFormState {
    pub fn new() -> Self {
        Self {
            name: Signal::new(TextEditor::new()),
            extensions: Signal::new(TextEditor::new()),
            domains: Signal::new(TextEditor::new()),
            save_dir: Signal::new(TextEditor::new()),
            site_rules_json: Signal::new(TextEditor::with_text("[]")),
        }
    }
}

impl Default for CategoriesFormState {
    fn default() -> Self {
        Self::new()
    }
}

pub fn categories_tab_node(
    ctx: &AppCtx,
    draft: &Signal<AppSettings>,
    form: &CategoriesFormState,
) -> WidgetNode {
    let st = ctx.state.get();
    let ss = ctx.strings().settings;
    let d = draft.get();
    let rem_sig = Signal::new(d.remember_last_category_dir);
    let d_rem = draft.clone();

    let mut items = vec![card(
        vec![
            title_text(ss.sec_categories, 13.5),
            muted_text(ss.cat_domain_priority_note),
            WidgetNode::component(
                Switch::new(ss.lbl_remember_category_dir, rem_sig).on_change(move |v| {
                    let mut n = d_rem.get();
                    n.remember_last_category_dir = v;
                    d_rem.set(n);
                }),
            ),
        ],
        6.0,
    )];

    // Add / Upsert Category form
    let ipc_add = ctx.ipc.clone();
    let fn_s = form.name.clone();
    let ex_s = form.extensions.clone();
    let dm_s = form.domains.clone();
    let dir_s = form.save_dir.clone();
    items.push(card(
        vec![
            title_text(ss.cat_form_add, 12.5),
            hstack(
                vec![
                    field_row(
                        ss.lbl_cat_name,
                        WidgetNode::component(
                            TextInput::new(form.name.clone())
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(150.0),
                        ),
                    ),
                    field_row(
                        ss.lbl_cat_extensions,
                        WidgetNode::component(
                            TextInput::new(form.extensions.clone())
                                .placeholder("zip, rar, 7z")
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(160.0),
                        ),
                    ),
                    field_row(
                        ss.lbl_cat_domains,
                        WidgetNode::component(
                            TextInput::new(form.domains.clone())
                                .placeholder(ss.ph_cat_domains)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(170.0),
                        ),
                    ),
                ],
                8.0,
                FlexAlign::Start,
            ),
            hstack(
                vec![
                    field_row(
                        ss.lbl_cat_save_dir,
                        WidgetNode::component(
                            TextInput::new(form.save_dir.clone())
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(340.0),
                        ),
                    ),
                    primary_button(ss.btn_add, move || {
                        let name = fn_s.get().text.trim().to_string();
                        if name.is_empty() {
                            return;
                        }
                        let id = name
                            .to_ascii_lowercase()
                            .chars()
                            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                            .collect::<String>();
                        ipc_add.send(MessageBody::UpsertCategory {
                            category: CategoryRule {
                                id,
                                name,
                                extensions: parse_extensions_list(&ex_s.get().text),
                                domain_patterns: parse_list_tokens(&dm_s.get().text),
                                save_dir: dir_s.get().text.trim().to_string(),
                                sort_order: 100,
                            },
                        });
                        ipc_add.send(MessageBody::ListCategories);
                        fn_s.set(TextEditor::new());
                    }),
                ],
                8.0,
                FlexAlign::End,
            ),
        ],
        6.0,
    ));

    for cat in &st.categories {
        let ipc_del = ctx.ipc.clone();
        let cid = cat.id.clone();
        items.push(card(
            vec![hstack(
                vec![
                    vstack(
                        vec![
                            body_text(cat.name.clone()),
                            muted_text(format!(
                                "ext: [{}] · domains: [{}] · {}",
                                cat.extensions.join(", "),
                                cat.domain_patterns.join(", "),
                                cat.save_dir
                            )),
                        ],
                        2.0,
                    ),
                    danger_button(ss.btn_delete, move || {
                        ipc_del.send(MessageBody::DeleteCategory { id: cid.clone() });
                        ipc_del.send(MessageBody::ListCategories);
                    }),
                ],
                8.0,
                FlexAlign::SpaceBetween,
            )],
            4.0,
        ));
    }

    vstack(items, 8.0)
}

pub fn capture_tab_node(
    ctx: &AppCtx,
    draft: &Signal<AppSettings>,
    form: &CategoriesFormState,
    fields: &SettingsTextFields,
) -> WidgetNode {
    let st = ctx.state.get();
    let ss = ctx.strings().settings;
    let d = draft.get();

    let exts_ed = fields.capture_extensions.clone();
    let d_exts = draft.clone();
    let excl_ed = fields.excluded_domains.clone();
    let d_excl = draft.clone();

    let force_sig = Signal::new(d.force_capture_hotkey.clone());
    let d_force = draft.clone();
    let force_opts: Vec<SelectOption> = FORCE_HOTKEY_PRESETS
        .iter()
        .map(|&h| SelectOption::new(h, h))
        .collect();

    let bypass_sig = Signal::new(d.bypass_capture_hotkey.clone());
    let d_bypass = draft.clone();
    let bypass_opts: Vec<SelectOption> = BYPASS_HOTKEY_PRESETS
        .iter()
        .map(|&h| SelectOption::new(h, h))
        .collect();

    let auto_best = Signal::new(d.media_auto_best_quality);
    let d_ab = draft.clone();
    let cap_audio = Signal::new(d.media_panel.capture_audio_players);
    let d_ca = draft.clone();

    let json_text = form.site_rules_json.get().text;
    let validation = validate_site_rules_json(&json_text);
    let valid_label = match &validation {
        Ok(rules) => format!("{} ({})", ss.site_rules_valid, rules.len()),
        Err(e) => format!("{}: {e}", ss.site_rules_invalid),
    };

    let ipc_imp = ctx.ipc.clone();
    let json_sig = form.site_rules_json.clone();

    vstack(
        vec![
            card(
                vec![
                    title_text(ss.sec_capture, 13.5),
                    field_row(
                        ss.lbl_capture_exts,
                        WidgetNode::component(
                            TextInput::new(exts_ed)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(460.0)
                                .on_change(move |v| {
                                    let mut n = d_exts.get();
                                    n.capture_extensions = parse_extensions_list(v);
                                    d_exts.set(n);
                                }),
                        ),
                    ),
                    field_row(
                        ss.lbl_excluded_domains,
                        WidgetNode::component(
                            TextInput::new(excl_ed)
                                .placeholder(ss.hint_excluded_domains)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(460.0)
                                .on_change(move |v| {
                                    let mut n = d_excl.get();
                                    n.excluded_domains = parse_list_tokens(v);
                                    d_excl.set(n);
                                }),
                        ),
                    ),
                    hstack(
                        vec![
                            field_row(
                                ss.lbl_force_hotkey,
                                WidgetNode::component(
                                    Select::new(force_opts, force_sig).width(150.0).on_change(
                                        move |v| {
                                            let mut n = d_force.get();
                                            n.force_capture_hotkey = v.to_string();
                                            d_force.set(n);
                                        },
                                    ),
                                ),
                            ),
                            field_row(
                                ss.lbl_bypass_hotkey,
                                WidgetNode::component(
                                    Select::new(bypass_opts, bypass_sig).width(150.0).on_change(
                                        move |v| {
                                            let mut n = d_bypass.get();
                                            n.bypass_capture_hotkey = v.to_string();
                                            d_bypass.set(n);
                                        },
                                    ),
                                ),
                            ),
                        ],
                        12.0,
                        FlexAlign::Start,
                    ),
                    hstack(
                        vec![
                            WidgetNode::component(
                                Switch::new(ss.lbl_auto_best_quality, auto_best).on_change(
                                    move |v| {
                                        let mut n = d_ab.get();
                                        n.media_auto_best_quality = v;
                                        d_ab.set(n);
                                    },
                                ),
                            ),
                            WidgetNode::component(
                                Switch::new(ss.lbl_capture_audio, cap_audio).on_change(move |v| {
                                    let mut n = d_ca.get();
                                    n.media_panel.capture_audio_players = v;
                                    d_ca.set(n);
                                }),
                            ),
                        ],
                        12.0,
                        FlexAlign::Start,
                    ),
                ],
                8.0,
            ),
            card(
                vec![
                    title_text(
                        format!(
                            "{} ({}: v{}, {} rules)",
                            ss.sec_site_rules,
                            ss.site_rules_version_lbl,
                            st.site_rules_version,
                            st.site_rules.len()
                        ),
                        13.0,
                    ),
                    muted_text(ss.sec_site_rules_desc),
                    WidgetNode::component(
                        TextInput::new(form.site_rules_json.clone())
                            .mode(TextInputMode::MultiLine)
                            .clipboard(Arc::clone(&ctx.clipboard))
                            .width(460.0)
                            .height(70.0),
                    ),
                    hstack(
                        vec![
                            muted_text(valid_label),
                            subtle_button(ss.btn_import_site_rules, move || {
                                let raw = json_sig.get().text;
                                if validate_site_rules_json(&raw).is_ok() {
                                    ipc_imp.send(MessageBody::ImportSiteRulesJson { json: raw });
                                }
                            }),
                        ],
                        8.0,
                        FlexAlign::SpaceBetween,
                    ),
                ],
                6.0,
            ),
        ],
        10.0,
    )
}
