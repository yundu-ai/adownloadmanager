pub mod export_tab;
pub mod import_tab;
pub mod pattern_tab;

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::components::dialogs::batch_io::export_tab::ExportTab;
use crate::components::dialogs::batch_io::import_tab::ImportTab;
use crate::components::dialogs::batch_io::pattern_tab::PatternTab;
use crate::i18n::tr;
use crate::icons::{IconClipboard, IconDownload, IconStack, IconUpload, IconX};
use crate::state::{ActiveDialog, BatchIoTab, DesktopState};

#[component]
pub fn BatchIoDialog(
    mut state: Signal<DesktopState>,
    ipc: IpcHandle,
    initial_tab: BatchIoTab,
) -> Element {
    let mut active_tab = use_signal(move || initial_tab);

    let lang = state.read().ui.language;
    let s = tr(lang);
    let d = s.dialogs;
    let b = s.batch_io;
    let cur_tab = *active_tab.read();

    rsx! {
        div {
            class: "adm-modal-backdrop",
            "data-testid": "dialog-batch-io",
            onclick: move |_| state.write().close_dialog(),
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    state.write().close_dialog();
                }
            },
            div {
                class: "adm-modal adm-modal-lg",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "adm-modal-header",
                    h3 { class: "adm-modal-title",
                        IconStack { size: 16 }
                        span { "{b.dialog_title}" }
                    }
                    div { class: "adm-grab-footer-group",
                        button {
                            r#type: "button",
                            class: "adm-btn adm-btn-subtle adm-btn-xs",
                            "data-testid": "btn-switch-clipboard-import",
                            onclick: move |_| state.write().open_dialog(ActiveDialog::ClipboardImport),
                            IconClipboard { size: 12 }
                            span { "{b.open_clipboard_btn}" }
                        }
                        button {
                            r#type: "button",
                            class: "adm-btn adm-btn-icon adm-btn-subtle",
                            title: "{d.close}",
                            onclick: move |_| state.write().close_dialog(),
                            IconX { size: 15 }
                        }
                    }
                }

                // 3-Tab Switcher: Pattern / Import / Export
                div { class: "adm-batch-tabs", "data-testid": "batch-io-tabs",
                    button {
                        r#type: "button",
                        class: if cur_tab == BatchIoTab::Pattern { "adm-sched-tab is-active" } else { "adm-sched-tab" },
                        "data-testid": "tab-batch-pattern",
                        onclick: move |_| active_tab.set(BatchIoTab::Pattern),
                        IconStack { size: 14 }
                        span { "{b.tab_pattern}" }
                    }
                    button {
                        r#type: "button",
                        class: if cur_tab == BatchIoTab::Import { "adm-sched-tab is-active" } else { "adm-sched-tab" },
                        "data-testid": "tab-batch-import",
                        onclick: move |_| active_tab.set(BatchIoTab::Import),
                        IconUpload { size: 14 }
                        span { "{b.tab_import}" }
                    }
                    button {
                        r#type: "button",
                        class: if cur_tab == BatchIoTab::Export { "adm-sched-tab is-active" } else { "adm-sched-tab" },
                        "data-testid": "tab-batch-export",
                        onclick: move |_| active_tab.set(BatchIoTab::Export),
                        IconDownload { size: 14 }
                        span { "{b.tab_export}" }
                    }
                }

                div { class: "adm-modal-body",
                    match cur_tab {
                        BatchIoTab::Pattern => rsx! { PatternTab { state, ipc: ipc.clone() } },
                        BatchIoTab::Import => rsx! { ImportTab { state, ipc: ipc.clone() } },
                        BatchIoTab::Export => rsx! { ExportTab { state, ipc: ipc.clone() } },
                    }
                }
            }
        }
    }
}
