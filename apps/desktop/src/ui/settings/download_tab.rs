use std::sync::Arc;

use adm_ipc::{AppSettings, ConflictPolicy, DuplicateUrlPolicy};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_reactivity::Signal;
use ironside_widget::{NumberInput, Select, SelectOption, Switch, TextInput};

use crate::context::AppCtx;
use crate::ui::kit::{card, field_row, hstack, title_text, vstack};
use crate::ui::settings::fields::SettingsTextFields;

pub fn download_tab_node(
    ctx: &AppCtx,
    draft: &Signal<AppSettings>,
    fields: &SettingsTextFields,
) -> WidgetNode {
    let ss = ctx.strings().settings;
    let d = draft.get();

    let silent = Signal::new(d.silent_download_mode);
    let d_si = draft.clone();
    let auto_prog = Signal::new(d.auto_open_progress_window);
    let d_ap = draft.clone();
    let prefetch = Signal::new(d.offer_prefetch_enabled);
    let d_pf = draft.clone();
    let notif = Signal::new(d.notifications_enabled);
    let d_nf = draft.clone();
    let pp_en = Signal::new(d.post_process_enabled);
    let d_pp = draft.clone();

    let conflict_sig = Signal::new(
        match d.conflict_policy {
            ConflictPolicy::AutoRename => "auto_rename",
            ConflictPolicy::Overwrite => "overwrite",
            ConflictPolicy::Skip => "skip",
            ConflictPolicy::Ask => "ask",
        }
        .to_string(),
    );
    let d_cp = draft.clone();
    let conflict_opts = vec![
        SelectOption::new("auto_rename", ss.conflict_auto_rename),
        SelectOption::new("overwrite", ss.conflict_overwrite),
        SelectOption::new("skip", ss.conflict_skip),
        SelectOption::new("ask", ss.conflict_ask),
    ];

    let dup_sig = Signal::new(
        match d.duplicate_url_policy {
            DuplicateUrlPolicy::Ask => "ask",
            DuplicateUrlPolicy::Overwrite => "overwrite",
            DuplicateUrlPolicy::AutoRename => "auto_rename",
            DuplicateUrlPolicy::OpenExisting => "open_existing",
            DuplicateUrlPolicy::Skip => "skip",
        }
        .to_string(),
    );
    let d_dp = draft.clone();
    let dup_opts = vec![
        SelectOption::new("ask", ss.dup_ask),
        SelectOption::new("overwrite", ss.dup_overwrite),
        SelectOption::new("auto_rename", ss.dup_auto_rename),
        SelectOption::new("open_existing", ss.dup_open_existing),
        SelectOption::new("skip", ss.dup_skip),
    ];

    let temp_ed = fields.temp_download_dir.clone();
    let d_td = draft.clone();
    let ua_ed = fields.default_user_agent.clone();
    let d_ua = draft.clone();
    let pp_cmd = fields.post_process_command.clone();
    let d_pc = draft.clone();
    let pf_mb = Signal::new(d.offer_prefetch_max_mb as f64);
    let d_pmb = draft.clone();

    vstack(
        vec![
            card(
                vec![
                    title_text(ss.sec_dl_behavior, 13.5),
                    hstack(
                        vec![
                            WidgetNode::component(
                                Switch::new(ss.lbl_silent_mode, silent).on_change(move |v| {
                                    let mut n = d_si.get();
                                    n.silent_download_mode = v;
                                    d_si.set(n);
                                }),
                            ),
                            WidgetNode::component(
                                Switch::new(ss.lbl_auto_progress, auto_prog).on_change(move |v| {
                                    let mut n = d_ap.get();
                                    n.auto_open_progress_window = v;
                                    d_ap.set(n);
                                }),
                            ),
                            WidgetNode::component(
                                Switch::new(ss.lbl_os_notifications, notif).on_change(move |v| {
                                    let mut n = d_nf.get();
                                    n.notifications_enabled = v;
                                    d_nf.set(n);
                                }),
                            ),
                        ],
                        10.0,
                        FlexAlign::Start,
                    ),
                    hstack(
                        vec![
                            field_row(
                                ss.lbl_conflict_policy,
                                WidgetNode::component(
                                    Select::new(conflict_opts, conflict_sig)
                                        .width(180.0)
                                        .on_change(move |val| {
                                            let mut n = d_cp.get();
                                            n.conflict_policy = match val.as_str() {
                                                "overwrite" => ConflictPolicy::Overwrite,
                                                "skip" => ConflictPolicy::Skip,
                                                "ask" => ConflictPolicy::Ask,
                                                _ => ConflictPolicy::AutoRename,
                                            };
                                            d_cp.set(n);
                                        }),
                                ),
                            ),
                            field_row(
                                ss.lbl_duplicate_policy,
                                WidgetNode::component(
                                    Select::new(dup_opts, dup_sig).width(180.0).on_change(
                                        move |val| {
                                            let mut n = d_dp.get();
                                            n.duplicate_url_policy = match val.as_str() {
                                                "overwrite" => DuplicateUrlPolicy::Overwrite,
                                                "auto_rename" => DuplicateUrlPolicy::AutoRename,
                                                "open_existing" => DuplicateUrlPolicy::OpenExisting,
                                                "skip" => DuplicateUrlPolicy::Skip,
                                                _ => DuplicateUrlPolicy::Ask,
                                            };
                                            d_dp.set(n);
                                        },
                                    ),
                                ),
                            ),
                        ],
                        10.0,
                        FlexAlign::Start,
                    ),
                ],
                8.0,
            ),
            card(
                vec![
                    title_text(ss.sec_prefetch, 13.5),
                    hstack(
                        vec![
                            WidgetNode::component(
                                Switch::new(ss.lbl_prefetch_enabled, prefetch).on_change(
                                    move |v| {
                                        let mut n = d_pf.get();
                                        n.offer_prefetch_enabled = v;
                                        d_pf.set(n);
                                    },
                                ),
                            ),
                            field_row(
                                ss.lbl_prefetch_max_mb,
                                WidgetNode::component(
                                    NumberInput::new(pf_mb, 1.0, 512.0)
                                        .step(4.0)
                                        .precision(0)
                                        .on_change(move |v| {
                                            let mut n = d_pmb.get();
                                            n.offer_prefetch_max_mb = v.max(1.0) as u64;
                                            d_pmb.set(n);
                                        }),
                                ),
                            ),
                        ],
                        12.0,
                        FlexAlign::Start,
                    ),
                    field_row(
                        ss.lbl_temp_dir,
                        WidgetNode::component(
                            TextInput::new(temp_ed)
                                .placeholder(ss.hint_temp_dir)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(420.0)
                                .on_change(move |v| {
                                    let mut n = d_td.get();
                                    n.temp_download_dir = v.to_string();
                                    d_td.set(n);
                                }),
                        ),
                    ),
                    field_row(
                        ss.lbl_user_agent,
                        WidgetNode::component(
                            TextInput::new(ua_ed)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(420.0)
                                .on_change(move |v| {
                                    let mut n = d_ua.get();
                                    n.default_user_agent = v.to_string();
                                    d_ua.set(n);
                                }),
                        ),
                    ),
                ],
                8.0,
            ),
            card(
                vec![
                    title_text(ss.sec_antivirus, 13.5),
                    WidgetNode::component(
                        Switch::new(ss.lbl_post_process_enabled, pp_en).on_change(move |v| {
                            let mut n = d_pp.get();
                            n.post_process_enabled = v;
                            d_pp.set(n);
                        }),
                    ),
                    field_row(
                        ss.lbl_post_process_cmd,
                        WidgetNode::component(
                            TextInput::new(pp_cmd)
                                .placeholder(ss.hint_post_process_placeholders)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(440.0)
                                .on_change(move |v| {
                                    let mut n = d_pc.get();
                                    n.post_process_command = v.to_string();
                                    d_pc.set(n);
                                }),
                        ),
                    ),
                ],
                6.0,
            ),
        ],
        10.0,
    )
}
