use dioxus::prelude::*;

use crate::app::IpcHandle;
use crate::i18n::tr;
use crate::state::DesktopState;

#[component]
pub fn PublishWorkbench(state: Signal<DesktopState>, ipc: IpcHandle) -> Element {
    let _ = &ipc;
    let lang = state.read().ui.language;
    let c = tr(lang).creator;
    rsx! {
        section { class: "adm-creator-page", "data-testid": "view-publish",
            h2 { class: "adm-overview-title", "{c.pub_title}" }
            p { class: "adm-overview-desc", "{c.pub_desc}" }
        }
    }
}
