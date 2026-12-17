pub mod export_tab;
pub mod import_tab;
pub mod pattern_tab;

#[cfg(test)]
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

    let tab_active = "inline-flex h-[34px] items-center gap-1.5 rounded-t-md border-0 border-b-2 border-primary bg-card px-3 text-[12.5px] font-semibold text-primary transition-colors";
    let tab_idle = "inline-flex h-[34px] items-center gap-1.5 rounded-t-md border-0 border-b-2 border-transparent bg-transparent px-3 text-[12.5px] font-medium text-muted-foreground transition-colors hover:bg-accent hover:text-foreground";

    rsx! {
        div {
            class: "adm-modal-backdrop fixed inset-0 z-80 flex items-center justify-center bg-black/45 p-5 backdrop-blur-[2px]",
            "data-testid": "dialog-batch-io",
            onclick: move |_| state.write().close_dialog(),
            onkeydown: move |evt| {
                if evt.key() == Key::Escape {
                    evt.stop_propagation();
                    state.write().close_dialog();
                }
            },
            div {
                class: "flex max-h-[calc(100vh-44px)] w-full max-w-[640px] flex-col overflow-hidden rounded-xl border border-border bg-card text-card-foreground shadow-2xl",
                onclick: move |evt| evt.stop_propagation(),

                div { class: "flex shrink-0 items-center justify-between gap-3 border-b border-border bg-sidebar px-4 py-3.5",
                    h3 { class: "m-0 inline-flex items-center gap-1.5 text-[14.5px] font-semibold",
                        IconStack { size: 16 }
                        span { "{b.dialog_title}" }
                    }
                    div { class: "flex items-center gap-2",
                        button {
                            r#type: "button",
                            class: "inline-flex h-6 items-center justify-center gap-1 whitespace-nowrap rounded-md border border-border bg-card px-2 text-[11.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                            "data-testid": "btn-switch-clipboard-import",
                            onclick: move |_| state.write().open_dialog(ActiveDialog::ClipboardImport),
                            IconClipboard { size: 12 }
                            span { "{b.open_clipboard_btn}" }
                        }
                        button {
                            r#type: "button",
                            class: "inline-flex h-8 w-8 items-center justify-center whitespace-nowrap rounded-md border border-border bg-card p-0 text-[12.5px] font-medium text-foreground transition-colors hover:bg-accent disabled:cursor-not-allowed disabled:opacity-50",
                            title: "{d.close}",
                            onclick: move |_| state.write().close_dialog(),
                            IconX { size: 15 }
                        }
                    }
                }

                // 3-Tab Switcher: Pattern / Import / Export
                div { class: "flex shrink-0 items-center gap-1 border-b border-border bg-sidebar px-4 pt-2", "data-testid": "batch-io-tabs",
                    button {
                        r#type: "button",
                        class: if cur_tab == BatchIoTab::Pattern { tab_active } else { tab_idle },
                        "data-testid": "tab-batch-pattern",
                        onclick: move |_| active_tab.set(BatchIoTab::Pattern),
                        IconStack { size: 14 }
                        span { "{b.tab_pattern}" }
                    }
                    button {
                        r#type: "button",
                        class: if cur_tab == BatchIoTab::Import { tab_active } else { tab_idle },
                        "data-testid": "tab-batch-import",
                        onclick: move |_| active_tab.set(BatchIoTab::Import),
                        IconUpload { size: 14 }
                        span { "{b.tab_import}" }
                    }
                    button {
                        r#type: "button",
                        class: if cur_tab == BatchIoTab::Export { tab_active } else { tab_idle },
                        "data-testid": "tab-batch-export",
                        onclick: move |_| active_tab.set(BatchIoTab::Export),
                        IconDownload { size: 14 }
                        span { "{b.tab_export}" }
                    }
                }

                div { class: "flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto p-4",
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
