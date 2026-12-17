use adm_ipc::{MessageBody, UpdatePluginSettingsRequest};
use dioxus::prelude::*;
use serde_json::{Map, Value};
use std::collections::HashMap;

pub use super::schema_model::{
    apply_bool_change, apply_field_change, extract_schema_fields, field_validation_errors,
    reset_to_defaults, SchemaFieldKind, SchemaFieldModel,
};
use super::schema_model::{build_raw_inputs, merge_with_defaults, value_to_text};
use crate::app::IpcHandle;
use crate::i18n::{tr, PluginsStrings};
use crate::icons::{IconAlertTriangle, IconRotateCcw, IconSave, IconSliders};
use crate::state::DesktopState;

fn format_string_constraint(
    p: &PluginsStrings,
    min_length: Option<u64>,
    max_length: Option<u64>,
) -> Option<String> {
    match (min_length, max_length) {
        (Some(min), Some(max)) => Some(format!("{} {min}–{max}", p.length_hint_prefix)),
        (Some(min), None) => Some(format!("{} ≥ {min}", p.length_hint_prefix)),
        (None, Some(max)) => Some(format!("{} ≤ {max}", p.length_hint_prefix)),
        (None, None) => None,
    }
}

fn format_number_constraint<T: std::fmt::Display>(
    p: &PluginsStrings,
    min: Option<T>,
    max: Option<T>,
) -> Option<String> {
    match (min, max) {
        (Some(lo), Some(hi)) => Some(format!("{} {lo}–{hi}", p.range_hint_prefix)),
        (Some(lo), None) => Some(format!("{} ≥ {lo}", p.range_hint_prefix)),
        (None, Some(hi)) => Some(format!("{} ≤ {hi}", p.range_hint_prefix)),
        (None, None) => None,
    }
}

#[component]
pub fn PluginSchemaForm(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    plugin_id: String,
    schema: Value,
) -> Element {
    let initial_saved = {
        let st = state.read();
        let saved = st
            .plugins
            .plugins
            .iter()
            .find(|p| p.id == plugin_id)
            .map(|p| p.settings.clone())
            .unwrap_or_else(|| Value::Object(Map::new()));
        merge_with_defaults(&schema, &saved)
    };

    let mut draft = use_signal(|| initial_saved.clone());
    let mut raw_inputs = use_signal(|| build_raw_inputs(&schema, &initial_saved));
    let mut last_synced = use_signal(|| initial_saved);

    let pid_eff = plugin_id.clone();
    let schema_eff = schema.clone();
    use_effect(move || {
        let ext_saved = state
            .read()
            .plugins
            .plugins
            .iter()
            .find(|p| p.id == pid_eff)
            .map(|p| p.settings.clone())
            .unwrap_or_else(|| Value::Object(Map::new()));
        let merged = merge_with_defaults(&schema_eff, &ext_saved);
        if merged != *last_synced.peek() {
            last_synced.set(merged.clone());
            draft.set(merged.clone());
            raw_inputs.set(build_raw_inputs(&schema_eff, &merged));
        }
    });

    let snap = state.read();
    let lang = snap.ui.language;
    let validation_errors = snap.plugins.last_validation_errors.clone();
    drop(snap);

    let p = tr(lang).plugins;
    let fields = extract_schema_fields(&schema, &draft.read());
    let schema_reset = schema.clone();
    let pid_save = plugin_id.clone();
    let ipc_save = ipc.clone();
    let saved_fallback = p.action_settings_saved;

    rsx! {
        section { class: "px-4 py-3.5 rounded-lg border border-border bg-card text-card-foreground flex flex-col gap-[11px]", "data-testid": "plugin-schema-form",
            h3 { class: "m-0 text-[13.5px] font-semibold inline-flex items-center gap-[7px]",
                IconSliders { size: 15 }
                span { "{p.sec_settings}" }
            }

            if fields.is_empty() {
                p { class: "text-[11px] text-muted-foreground", "{p.no_settings_schema}" }
            } else {
                for field in fields {
                    {
                        let key = field.key.clone();
                        let field_errs: Vec<String> = field_validation_errors(&key, &validation_errors)
                            .into_iter()
                            .map(ToOwned::to_owned)
                            .collect();
                        render_schema_field(field, field_errs, draft, raw_inputs, p)
                    }
                }

                if !validation_errors.is_empty() {
                    div { class: "px-3 py-2.5 rounded-(--radius) border border-status-danger/45 bg-danger-soft text-status-danger flex flex-col gap-[5px]", "data-testid": "plugin-validation-errors",
                        div { class: "flex items-center gap-[7px] flex-wrap text-[12.5px] font-semibold",
                            IconAlertTriangle { size: 14 }
                            span { "{p.validation_errors_title}" }
                        }
                        ul { class: "m-0 pl-4 list-disc text-[11.5px] text-foreground flex flex-col gap-0.5",
                            for err in validation_errors.iter() {
                                li { class: "num", "{err}" }
                            }
                        }
                    }
                }

                div { class: "flex items-center justify-end gap-2 pt-1.5 border-t border-border",
                    button {
                        class: "inline-flex items-center justify-center gap-1.5 h-8 px-2.5 rounded-(--radius) border border-border bg-card text-foreground text-[12.5px] font-medium whitespace-nowrap transition-colors hover:bg-accent disabled:opacity-50 disabled:cursor-not-allowed",
                        "data-testid": "btn-plugin-reset-defaults",
                        onclick: move |_| {
                            let defaults = reset_to_defaults(&schema_reset);
                            draft.set(defaults.clone());
                            raw_inputs.set(build_raw_inputs(&schema_reset, &defaults));
                            state.write().plugins.last_validation_errors.clear();
                        },
                        IconRotateCcw { size: 13 }
                        span { "{p.btn_reset_defaults}" }
                    }
                    button {
                        class: "inline-flex items-center justify-center gap-1.5 h-8 px-3 rounded-(--radius) border border-primary/80 bg-primary text-primary-foreground text-[12.5px] font-semibold whitespace-nowrap transition-colors hover:bg-primary/90 disabled:opacity-50 disabled:cursor-not-allowed",
                        "data-testid": "btn-plugin-save-settings",
                        onclick: move |_| {
                            let payload = draft.read().clone();
                            let pid = pid_save.clone();
                            let ipc_c = ipc_save.clone();
                            spawn(async move {
                                match ipc_c
                                    .request(MessageBody::UpdatePluginSettings(
                                        UpdatePluginSettingsRequest {
                                            plugin_id: pid,
                                            settings: payload,
                                        },
                                    ))
                                    .await
                                {
                                    Ok(MessageBody::PluginActionResult(res))
                                        if res.ok && res.message.is_none() =>
                                    {
                                        state.write().plugins.last_action_message =
                                            Some(saved_fallback.to_string());
                                    }
                                    Err(err) => {
                                        let mut st = state.write();
                                        st.plugins.last_action_ok = Some(false);
                                        st.plugins.last_action_message = Some(err);
                                    }
                                    _ => {}
                                }
                            });
                        },
                        IconSave { size: 14 }
                        span { "{p.btn_save_settings}" }
                    }
                }
            }
        }
    }
}

fn render_schema_field(
    field: SchemaFieldModel,
    field_errs: Vec<String>,
    mut draft: Signal<Value>,
    mut raw_inputs: Signal<HashMap<String, String>>,
    p: &'static PluginsStrings,
) -> Element {
    let key = field.key.clone();
    let test_id = format!("schema-field-{key}");

    match &field.kind {
        SchemaFieldKind::Boolean => {
            let checked = field.current_value.as_bool().unwrap_or(false);
            let k_cb = key.clone();
            rsx! {
                div { key: "sf-{key}", class: "flex flex-col gap-[5px] min-w-0",
                    label { class: "inline-flex items-center gap-[7px] text-[12.5px] cursor-pointer",
                        input {
                            r#type: "checkbox",
                            "data-testid": "{test_id}",
                            checked,
                            onchange: move |evt| {
                                apply_bool_change(&mut draft.write(), &k_cb, evt.checked());
                            },
                        }
                        span { "{field.title}" }
                    }
                    if let Some(ref desc) = field.description {
                        span { class: "text-[11px] text-muted-foreground", "{desc}" }
                    }
                    for err in field_errs {
                        span { class: "text-[11.5px] text-status-danger font-medium num", "{err}" }
                    }
                }
            }
        }
        SchemaFieldKind::Enum(options) => {
            let current = value_to_text(&field.current_value);
            let f_cb = field.clone();
            rsx! {
                div { key: "sf-{key}", class: "flex flex-col gap-[5px] min-w-0",
                    label { class: "text-[11.5px] font-semibold text-muted-foreground", "{field.title}" }
                    select {
                        class: "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed",
                        "data-testid": "{test_id}",
                        value: "{current}",
                        onchange: move |evt| {
                            let val = evt.value();
                            raw_inputs.write().insert(f_cb.key.clone(), val.clone());
                            apply_field_change(&mut draft.write(), &f_cb, &val);
                        },
                        for opt in options.iter() {
                            option { value: "{opt}", selected: current == *opt, "{opt}" }
                        }
                    }
                    if let Some(ref desc) = field.description {
                        span { class: "text-[11px] text-muted-foreground", "{desc}" }
                    }
                    for err in field_errs {
                        span { class: "text-[11.5px] text-status-danger font-medium num", "{err}" }
                    }
                }
            }
        }
        SchemaFieldKind::String {
            min_length,
            max_length,
        } => {
            let current = value_to_text(&field.current_value);
            let constraint = format_string_constraint(p, *min_length, *max_length);
            let f_cb = field.clone();
            rsx! {
                div { key: "sf-{key}", class: "flex flex-col gap-[5px] min-w-0",
                    div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                        label { class: "text-[11.5px] font-semibold text-muted-foreground", "{field.title}" }
                        if let Some(c) = constraint {
                            span { class: "text-[11px] text-muted-foreground num", "{c}" }
                        }
                    }
                    input {
                        class: "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed",
                        r#type: "text",
                        "data-testid": "{test_id}",
                        value: "{current}",
                        oninput: move |evt| {
                            let val = evt.value();
                            raw_inputs.write().insert(f_cb.key.clone(), val.clone());
                            apply_field_change(&mut draft.write(), &f_cb, &val);
                        },
                    }
                    if let Some(ref desc) = field.description {
                        span { class: "text-[11px] text-muted-foreground", "{desc}" }
                    }
                    for err in field_errs {
                        span { class: "text-[11.5px] text-status-danger font-medium num", "{err}" }
                    }
                }
            }
        }
        SchemaFieldKind::Integer { minimum, maximum } => {
            let constraint = format_number_constraint(p, *minimum, *maximum);
            let min_attr = minimum.map(|m| m.to_string()).unwrap_or_default();
            let max_attr = maximum.map(|m| m.to_string()).unwrap_or_default();
            render_numeric_field(
                field,
                field_errs,
                draft,
                raw_inputs,
                "1",
                min_attr,
                max_attr,
                constraint,
            )
        }
        SchemaFieldKind::Number { minimum, maximum } => {
            let constraint = format_number_constraint(p, *minimum, *maximum);
            let min_attr = minimum.map(|m| m.to_string()).unwrap_or_default();
            let max_attr = maximum.map(|m| m.to_string()).unwrap_or_default();
            render_numeric_field(
                field,
                field_errs,
                draft,
                raw_inputs,
                "any",
                min_attr,
                max_attr,
                constraint,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_numeric_field(
    field: SchemaFieldModel,
    field_errs: Vec<String>,
    mut draft: Signal<Value>,
    mut raw_inputs: Signal<HashMap<String, String>>,
    step: &'static str,
    min_attr: String,
    max_attr: String,
    constraint: Option<String>,
) -> Element {
    let key = field.key.clone();
    let test_id = format!("schema-field-{key}");
    let current = raw_inputs
        .read()
        .get(&key)
        .cloned()
        .unwrap_or_else(|| value_to_text(&field.current_value));
    let f_cb = field.clone();
    rsx! {
        div { key: "sf-{key}", class: "flex flex-col gap-[5px] min-w-0",
            div { class: "flex items-center justify-between gap-2.5 flex-wrap",
                label { class: "text-[11.5px] font-semibold text-muted-foreground", "{field.title}" }
                if let Some(c) = constraint {
                    span { class: "text-[11px] text-muted-foreground num", "{c}" }
                }
            }
            input {
                class: "w-full min-w-0 h-8 px-[9px] rounded-(--radius) border border-input bg-background text-foreground text-[12.5px] transition-colors focus:outline-none focus:border-primary focus:ring-2 focus:ring-accent-soft disabled:opacity-50 disabled:cursor-not-allowed num",
                r#type: "number",
                step: "{step}",
                min: "{min_attr}",
                max: "{max_attr}",
                "data-testid": "{test_id}",
                value: "{current}",
                oninput: move |evt| {
                    let val = evt.value();
                    raw_inputs.write().insert(f_cb.key.clone(), val.clone());
                    apply_field_change(&mut draft.write(), &f_cb, &val);
                },
            }
            if let Some(ref desc) = field.description {
                span { class: "text-[11px] text-muted-foreground", "{desc}" }
            }
            for err in field_errs {
                span { class: "text-[11.5px] text-status-danger font-medium num", "{err}" }
            }
        }
    }
}
