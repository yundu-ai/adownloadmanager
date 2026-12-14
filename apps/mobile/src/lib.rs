//! ADM Mobile Cross-Platform Shell (iOS & Android) built on Dioxus 0.7 + `adm-ui` + in-process `adm-daemon`.

pub mod bridge;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use adm_daemon::InProcessConfig;
use adm_platform::{MobileOsKind, RecordingMobileHostBridge};
use adm_ui::{MobileShellRoot, TransportHandle, WorkbenchAppState};
use dioxus::prelude::*;
use tokio::sync::mpsc;

use crate::bridge::start_mobile_engine;

/// Resolve sandboxed data and download directories for iOS / Android mobile runtime.
pub fn default_mobile_dirs() -> (PathBuf, PathBuf) {
    let base = adm_platform::data_dir();
    let downloads = base.join("downloads");
    (base, downloads)
}

/// Root Dioxus 0.7 component rendered by iOS and Android mobile apps.
#[component]
pub fn MobileApp() -> Element {
    let os_kind = MobileOsKind::detect_compile_target();
    let wasm_enabled = cfg!(feature = "wasm-runtime");

    let state = use_signal(move || {
        WorkbenchAppState::new(
            "adm-mobile",
            "in-process",
            os_kind.as_str(),
            wasm_enabled,
        )
    });

    let engine = use_hook(move || {
        let (data_dir, download_dir) = default_mobile_dirs();
        let cfg = InProcessConfig {
            data_dir,
            download_dir,
            client_label: format!("adm-mobile-{}", os_kind.as_str()),
        };
        match start_mobile_engine(cfg, os_kind, Arc::new(RecordingMobileHostBridge::new())) {
            Ok((handle, rx)) => (handle, Rc::new(RefCell::new(Some(rx))), None),
            Err(err) => (TransportHandle::noop(), Rc::new(RefCell::new(None)), Some(err)),
        }
    });

    let ipc = engine.0.clone();
    let rx_slot = engine.1.clone();
    let boot_err = engine.2.clone();

    let ipc_drop = ipc.clone();
    use_drop(move || {
        ipc_drop.shutdown();
    });

    use_hook(move || {
        let mut st_sig = state;
        if let Some(err) = boot_err {
            st_sig.write().notice = Some(err);
        }
        let maybe_rx: Option<mpsc::UnboundedReceiver<adm_ipc::MessageBody>> =
            rx_slot.borrow_mut().take();
        if let Some(mut rx) = maybe_rx {
            spawn(async move {
                while let Some(msg) = rx.recv().await {
                    st_sig.write().apply_message(msg);
                }
            });
        }
    });

    rsx! {
        MobileShellRoot { state, ipc }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adm_ipc::MessageBody;

    #[tokio::test]
    async fn mobile_in_process_engine_hydrates_and_renders_official_workbench_shell() {
        let tmp = std::env::temp_dir().join(format!("adm-mobile-test-{}", uuid::Uuid::new_v4()));
        let cfg = InProcessConfig {
            data_dir: tmp.join("data"),
            download_dir: tmp.join("downloads"),
            client_label: "adm-mobile-test".into(),
        };
        let (ipc, mut rx) =
            start_mobile_engine(cfg, MobileOsKind::Ios, Arc::new(RecordingMobileHostBridge::new()))
                .expect("mobile engine should boot cleanly");

        let mut app_state =
            WorkbenchAppState::new("adm-mobile", "in-process", MobileOsKind::Ios.as_str(), false);

        // Drain initial hydration snapshot messages (Welcome, Settings, Queues, Categories, Tasks, Quota, Plugins)
        for _ in 0..7 {
            let msg = tokio::time::timeout(std::time::Duration::from_secs(3), rx.recv())
                .await
                .expect("hydration message should arrive promptly")
                .expect("event channel should remain open");
            app_state.apply_message(msg);
        }

        // Send a live Ping over AdmTransport and verify Pong arrives via in-process channel
        ipc.send(MessageBody::Ping);
        let reply = tokio::time::timeout(std::time::Duration::from_secs(3), rx.recv())
            .await
            .expect("pong should arrive")
            .expect("channel open");
        assert!(matches!(reply, MessageBody::Pong));

        #[derive(Clone)]
        struct Seed(WorkbenchAppState);
        impl PartialEq for Seed {
            fn eq(&self, _other: &Self) -> bool {
                false
            }
        }
        #[component]
        fn Harness(seed: Seed, ipc: TransportHandle) -> Element {
            let state = use_signal(move || seed.0.clone());
            rsx! { MobileShellRoot { state, ipc } }
        }

        let html = dioxus_ssr::render_element(rsx! {
            Harness { seed: Seed(app_state), ipc: ipc.clone() }
        });
        assert!(html.contains(r#"data-testid="adm-mobile-shell""#));
        assert!(html.contains(r#"data-platform="ios""#));
        assert!(html.contains("zero-JIT") || html.contains("adm-mobile"));

        ipc.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
