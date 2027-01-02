//! 4-Step Grabber Project Wizard (Start/Templates, Save/Offline Mirror, Scope, Filters/Schedule).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use adm_desktop_core::helpers::grabber::{
    apply_template_to_draft, effective_grabber_templates, format_pattern_list, is_dedup_disabled,
    localize_template_name, parse_pattern_list,
};
use adm_desktop_core::state::GrabberMode;
use adm_ipc::{
    GrabberDomainScope, GrabberLayoutMode, GrabberProjectConfigDto, MessageBody, QueueScheduleDto,
};
use ironside_core::component::WidgetNode;
use ironside_core::style::FlexAlign;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::{NumberInput, Select, SelectOption, Switch, TextInput};

use crate::context::AppCtx;
use crate::ui::kit::{
    card, field_row, hstack, muted_text, nav_item, primary_button, subtle_button, title_text,
    vstack,
};

#[derive(Clone)]
pub struct GrabberWizardDraft {
    pub config: Signal<GrabberProjectConfigDto>,
    pub name: Signal<TextEditor>,
    pub start_url: Signal<TextEditor>,
    pub target_dir: Signal<TextEditor>,
    pub include_ext: Signal<TextEditor>,
    pub exclude_ext: Signal<TextEditor>,
    pub filename_pats: Signal<TextEditor>,
    pub max_depth: Signal<f64>,
    pub ext_depth: Signal<f64>,
    pub max_conc: Signal<f64>,
    pub polite_ms: Signal<f64>,
    pub error: Signal<Option<String>>,
}

impl GrabberWizardDraft {
    pub fn new(default_dir: String) -> Self {
        let cfg = GrabberProjectConfigDto {
            target_dir: default_dir.clone(),
            ..GrabberProjectConfigDto::default()
        };
        Self {
            config: Signal::new(cfg),
            name: Signal::new(TextEditor::new()),
            start_url: Signal::new(TextEditor::new()),
            target_dir: Signal::new(TextEditor::with_text(default_dir)),
            include_ext: Signal::new(TextEditor::new()),
            exclude_ext: Signal::new(TextEditor::new()),
            filename_pats: Signal::new(TextEditor::new()),
            max_depth: Signal::new(2.0),
            ext_depth: Signal::new(0.0),
            max_conc: Signal::new(4.0),
            polite_ms: Signal::new(0.0),
            error: Signal::new(None),
        }
    }

    pub fn load_config(&self, cfg: GrabberProjectConfigDto) {
        self.name.set(TextEditor::with_text(cfg.name.clone()));
        self.start_url
            .set(TextEditor::with_text(cfg.start_url.clone()));
        self.target_dir
            .set(TextEditor::with_text(cfg.target_dir.clone()));
        self.include_ext
            .set(TextEditor::with_text(format_pattern_list(
                &cfg.include_extensions,
            )));
        self.exclude_ext
            .set(TextEditor::with_text(format_pattern_list(
                &cfg.exclude_extensions,
            )));
        self.filename_pats
            .set(TextEditor::with_text(format_pattern_list(
                &cfg.filename_patterns,
            )));
        self.max_depth.set(cfg.max_depth as f64);
        self.ext_depth.set(cfg.external_max_depth as f64);
        self.max_conc.set(cfg.max_concurrency as f64);
        self.polite_ms.set(cfg.polite_delay_ms as f64);
        self.config.set(cfg);
    }

    pub fn collect_config(&self) -> GrabberProjectConfigDto {
        let mut cfg = self.config.get();
        cfg.name = self.name.get().text.trim().to_string();
        cfg.start_url = self.start_url.get().text.trim().to_string();
        cfg.target_dir = self.target_dir.get().text.trim().to_string();
        cfg.include_extensions = parse_pattern_list(&self.include_ext.get().text);
        cfg.exclude_extensions = parse_pattern_list(&self.exclude_ext.get().text);
        cfg.filename_patterns = parse_pattern_list(&self.filename_pats.get().text);
        cfg.max_depth = self.max_depth.get().clamp(0.0, 16.0) as u8;
        cfg.external_max_depth = self.ext_depth.get().clamp(0.0, 8.0) as u8;
        cfg.max_concurrency = self.max_conc.get().clamp(1.0, 16.0) as usize;
        cfg.polite_delay_ms = self.polite_ms.get().max(0.0) as u64;
        if cfg.project_id.is_empty() {
            static NEXT_GRABBER_ID: AtomicU64 = AtomicU64::new(1);
            let seq = NEXT_GRABBER_ID.fetch_add(1, Ordering::Relaxed);
            let mut hash = 0xcbf2_9ce4_8422_2325u64;
            for b in cfg.start_url.as_bytes() {
                hash ^= u64::from(*b);
                hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
            cfg.project_id = format!("grab-{hash:016x}-{seq}");
        }
        cfg
    }
}

pub fn wizard_node(ctx: &AppCtx, draft: &GrabberWizardDraft) -> WidgetNode {
    let st = ctx.state.get();
    let g = ctx.strings().grabber;
    let step = st.ui.grabber_step.clamp(1, 4);
    let cfg = draft.config.get();

    let stepper = hstack(
        vec![
            step_btn(ctx, 1, g.step1_title, step),
            step_btn(ctx, 2, g.step2_title, step),
            step_btn(ctx, 3, g.step3_title, step),
            step_btn(ctx, 4, g.step4_title, step),
        ],
        6.0,
        FlexAlign::Start,
    );

    let step_body = match step {
        1 => {
            let templates = effective_grabber_templates(&st.grabber_templates);
            let mut tpl_btns = Vec::new();
            for tpl in templates {
                let label = localize_template_name(&tpl, st.ui.language);
                let d_tpl = draft.clone();
                tpl_btns.push(subtle_button(label, move || {
                    let current = d_tpl.collect_config();
                    if let Ok(applied) = apply_template_to_draft(&current, &tpl) {
                        d_tpl.load_config(applied);
                    }
                }));
            }
            let use_login = Signal::new(cfg.use_site_logins);
            let cfg_sig = draft.config.clone();
            card(
                vec![
                    title_text(g.templates_heading, 13.0),
                    hstack(tpl_btns, 6.0, FlexAlign::Start),
                    title_text(g.project_basics_heading, 13.0),
                    field_row(
                        g.project_name_label,
                        WidgetNode::component(
                            TextInput::new(draft.name.clone())
                                .placeholder(g.project_name_placeholder)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(420.0),
                        ),
                    ),
                    field_row(
                        g.start_url_label,
                        WidgetNode::component(
                            TextInput::new(draft.start_url.clone())
                                .placeholder(g.start_url_placeholder)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(460.0),
                        ),
                    ),
                    WidgetNode::component(
                        Switch::new(g.use_site_logins_label, use_login).on_change(move |v| {
                            let mut n = cfg_sig.get();
                            n.use_site_logins = v;
                            cfg_sig.set(n);
                        }),
                    ),
                ],
                8.0,
            )
        }
        2 => {
            let layout_sig = Signal::new(
                match cfg.layout_mode {
                    GrabberLayoutMode::MirrorDirectory => "mirror",
                    GrabberLayoutMode::FlatDirectory => "flat",
                    GrabberLayoutMode::ByCategory => "category",
                }
                .to_string(),
            );
            let cfg_l = draft.config.clone();
            let layout_opts = vec![
                SelectOption::new("mirror", g.layout_mirror_title),
                SelectOption::new("flat", g.layout_flat_title),
                SelectOption::new("category", g.layout_category_title),
            ];
            let rw_sig = Signal::new(cfg.rewrite_links_for_offline);
            let cfg_rw = draft.config.clone();
            let host_pick = ctx.host.clone();
            let dir_pick = draft.target_dir.clone();
            card(
                vec![
                    title_text(g.layout_heading, 13.0),
                    WidgetNode::component(
                        Select::new(layout_opts, layout_sig)
                            .width(260.0)
                            .on_change(move |v| {
                                let mut n = cfg_l.get();
                                n.layout_mode = match v.as_str() {
                                    "flat" => GrabberLayoutMode::FlatDirectory,
                                    "category" => GrabberLayoutMode::ByCategory,
                                    _ => GrabberLayoutMode::MirrorDirectory,
                                };
                                cfg_l.set(n);
                            }),
                    ),
                    WidgetNode::component(Switch::new(g.rewrite_offline_label, rw_sig).on_change(
                        move |v| {
                            let mut n = cfg_rw.get();
                            n.rewrite_links_for_offline = v;
                            cfg_rw.set(n);
                        },
                    )),
                    field_row(
                        g.target_dir_label,
                        hstack(
                            vec![
                                WidgetNode::component(
                                    TextInput::new(draft.target_dir.clone())
                                        .clipboard(Arc::clone(&ctx.clipboard))
                                        .width(360.0),
                                ),
                                subtle_button(g.browse_dir_btn, move || {
                                    if let Some(dir) = (host_pick.pick_folder)(g.target_dir_label) {
                                        dir_pick.set(TextEditor::with_text(dir));
                                    }
                                }),
                            ],
                            6.0,
                            FlexAlign::Start,
                        ),
                    ),
                ],
                8.0,
            )
        }
        3 => {
            let scope_sig = Signal::new(
                match cfg.domain_scope {
                    GrabberDomainScope::SameHost => "same_host",
                    GrabberDomainScope::IncludeSubdomains => "subdomains",
                    GrabberDomainScope::AllowExternalResources => "external",
                }
                .to_string(),
            );
            let cfg_sc = draft.config.clone();
            let scope_opts = vec![
                SelectOption::new("same_host", g.scope_same_host),
                SelectOption::new("subdomains", g.scope_subdomains),
                SelectOption::new("external", g.scope_external),
            ];
            let forbid = Signal::new(cfg.forbid_parent_directory);
            let cfg_fb = draft.config.clone();
            card(
                vec![
                    title_text(g.depth_heading, 13.0),
                    hstack(
                        vec![
                            field_row(
                                g.current_depth_label,
                                WidgetNode::component(
                                    NumberInput::new(draft.max_depth.clone(), 0.0, 16.0)
                                        .step(1.0)
                                        .precision(0),
                                ),
                            ),
                            field_row(
                                g.external_depth_label,
                                WidgetNode::component(
                                    NumberInput::new(draft.ext_depth.clone(), 0.0, 8.0)
                                        .step(1.0)
                                        .precision(0),
                                ),
                            ),
                            field_row(
                                g.max_concurrency_label,
                                WidgetNode::component(
                                    NumberInput::new(draft.max_conc.clone(), 1.0, 16.0)
                                        .step(1.0)
                                        .precision(0),
                                ),
                            ),
                            field_row(
                                g.polite_delay_label,
                                WidgetNode::component(
                                    NumberInput::new(draft.polite_ms.clone(), 0.0, 10_000.0)
                                        .step(100.0)
                                        .precision(0),
                                ),
                            ),
                        ],
                        10.0,
                        FlexAlign::Start,
                    ),
                    field_row(
                        g.domain_scope_label,
                        WidgetNode::component(
                            Select::new(scope_opts, scope_sig)
                                .width(240.0)
                                .on_change(move |v| {
                                    let mut n = cfg_sc.get();
                                    n.domain_scope = match v.as_str() {
                                        "subdomains" => GrabberDomainScope::IncludeSubdomains,
                                        "external" => GrabberDomainScope::AllowExternalResources,
                                        _ => GrabberDomainScope::SameHost,
                                    };
                                    cfg_sc.set(n);
                                }),
                        ),
                    ),
                    WidgetNode::component(Switch::new(g.forbid_parent_label, forbid).on_change(
                        move |v| {
                            let mut n = cfg_fb.get();
                            n.forbid_parent_directory = v;
                            cfg_fb.set(n);
                        },
                    )),
                ],
                8.0,
            )
        }
        _ => {
            let dedup_disabled = is_dedup_disabled(cfg.layout_mode);
            let hide_dup = Signal::new(cfg.hide_duplicate_files && !dedup_disabled);
            let cfg_hd = draft.config.clone();
            let auto_dl = Signal::new(cfg.auto_download);
            let cfg_ad = draft.config.clone();
            let sched_en = Signal::new(cfg.schedule.is_some());
            let cfg_sch = draft.config.clone();
            card(
                vec![
                    title_text(g.filters_heading, 13.0),
                    hstack(
                        vec![
                            field_row(
                                g.include_ext_label,
                                WidgetNode::component(
                                    TextInput::new(draft.include_ext.clone())
                                        .clipboard(Arc::clone(&ctx.clipboard))
                                        .width(220.0),
                                ),
                            ),
                            field_row(
                                g.exclude_ext_label,
                                WidgetNode::component(
                                    TextInput::new(draft.exclude_ext.clone())
                                        .clipboard(Arc::clone(&ctx.clipboard))
                                        .width(220.0),
                                ),
                            ),
                        ],
                        10.0,
                        FlexAlign::Start,
                    ),
                    field_row(
                        g.filename_patterns_label,
                        WidgetNode::component(
                            TextInput::new(draft.filename_pats.clone())
                                .placeholder(g.filename_patterns_placeholder)
                                .clipboard(Arc::clone(&ctx.clipboard))
                                .width(450.0),
                        ),
                    ),
                    hstack(
                        vec![
                            WidgetNode::component(
                                Switch::new(g.hide_duplicates_label, hide_dup).on_change(
                                    move |v| {
                                        let mut n = cfg_hd.get();
                                        n.hide_duplicate_files = v;
                                        cfg_hd.set(n);
                                    },
                                ),
                            ),
                            WidgetNode::component(
                                Switch::new(g.exec_mode_auto, auto_dl).on_change(move |v| {
                                    let mut n = cfg_ad.get();
                                    n.auto_download = v;
                                    cfg_ad.set(n);
                                }),
                            ),
                            WidgetNode::component(
                                Switch::new(g.schedule_enable_label, sched_en).on_change(
                                    move |v| {
                                        let mut n = cfg_sch.get();
                                        n.schedule = v.then(QueueScheduleDto::default);
                                        cfg_sch.set(n);
                                    },
                                ),
                            ),
                        ],
                        10.0,
                        FlexAlign::Start,
                    ),
                ],
                8.0,
            )
        }
    };

    let c_prev = ctx.clone();
    let c_next = ctx.clone();
    let c_save = ctx.clone();
    let d_save = draft.clone();
    let c_start = ctx.clone();
    let d_start = draft.clone();

    let mut nav_row = Vec::new();
    if step > 1 {
        nav_row.push(subtle_button(g.prev_step, move || {
            c_prev.update_state(|s| s.ui.grabber_step = (step - 1).max(1));
        }));
    }
    if step < 4 {
        nav_row.push(primary_button(g.next_step, move || {
            c_next.update_state(|s| s.ui.grabber_step = (step + 1).min(4));
        }));
    }
    nav_row.push(subtle_button(g.save_project_btn, move || {
        submit_grabber(&c_save, &d_save, false);
    }));
    nav_row.push(primary_button(g.save_and_start_btn, move || {
        submit_grabber(&c_start, &d_start, true);
    }));

    let mut out = vec![stepper, step_body];
    if let Some(err) = draft.error.get() {
        out.push(muted_text(err));
    }
    out.push(hstack(nav_row, 8.0, FlexAlign::End));
    vstack(out, 10.0)
}

fn step_btn(ctx: &AppCtx, idx: u8, label: &'static str, current: u8) -> WidgetNode {
    let c = ctx.clone();
    nav_item(format!("{idx}. {label}"), current == idx, move || {
        c.update_state(|s| s.ui.grabber_step = idx);
    })
}

fn submit_grabber(ctx: &AppCtx, draft: &GrabberWizardDraft, start_immediately: bool) {
    let cfg = draft.collect_config();
    if !cfg.start_url.starts_with("http://") && !cfg.start_url.starts_with("https://") {
        draft
            .error
            .set(Some(ctx.strings().grabber.err_invalid_start_url.into()));
        return;
    }
    draft.error.set(None);
    let pid = cfg.project_id.clone();
    ctx.ipc
        .send(MessageBody::SaveGrabberProject { config: cfg });
    if start_immediately {
        ctx.ipc.send(MessageBody::StartGrabberProject {
            project_id: pid.clone(),
        });
    }
    ctx.ipc.send(MessageBody::ListGrabberProjects);
    ctx.update_state(|s| {
        s.ui.grabber_project_id = Some(pid);
        if start_immediately {
            s.ui.grabber_mode = GrabberMode::Results;
        }
    });
}
