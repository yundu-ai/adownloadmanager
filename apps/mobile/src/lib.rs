//! ADM Mobile Cross-Platform Shell (iOS & Android) built on Ironside + `adm-ui` + in-process `adm-daemon`.

pub mod bridge;

use std::path::PathBuf;
use std::sync::Arc;

use adm_daemon::InProcessConfig;
use adm_platform::{MobileOsKind, RecordingMobileHostBridge};
use adm_ui::{MobileShellRoot, TransportHandle, WorkbenchAppState};
use ironside::prelude::*;

use crate::bridge::start_mobile_engine;

/// Resolve sandboxed data and download directories for iOS / Android mobile runtime.
pub fn default_mobile_dirs() -> (PathBuf, PathBuf) {
    let base = adm_platform::data_dir();
    let downloads = base.join("downloads");
    (base, downloads)
}

/// Root Ironside component rendered by iOS and Android mobile shells.
pub struct MobileApp {
    state: Signal<WorkbenchAppState>,
    ipc: TransportHandle,
}

impl MobileApp {
    /// Mounts a mobile shell connected to a caller-managed state signal and transport.
    pub fn with_state(state: Signal<WorkbenchAppState>, ipc: TransportHandle) -> Self {
        Self { state, ipc }
    }

    /// Boots the zero-JIT in-process `adm-daemon` engine and returns the mounted `MobileApp`
    /// together with the async IPC event receiver for host event-loop pumping.
    pub fn start_in_process() -> (
        Self,
        Option<tokio::sync::mpsc::UnboundedReceiver<adm_ipc::MessageBody>>,
    ) {
        let os_kind = MobileOsKind::detect_compile_target();
        let wasm_enabled = cfg!(feature = "wasm-runtime");
        let mut initial = WorkbenchAppState::new(
            "adm-mobile",
            "in-process",
            os_kind.as_str(),
            wasm_enabled,
        );
        let (data_dir, download_dir) = default_mobile_dirs();
        let cfg = InProcessConfig {
            data_dir,
            download_dir,
            client_label: format!("adm-mobile-{}", os_kind.as_str()),
        };
        match start_mobile_engine(cfg, os_kind, Arc::new(RecordingMobileHostBridge::new())) {
            Ok((ipc, rx)) => (
                Self {
                    state: Signal::new(initial),
                    ipc,
                },
                Some(rx),
            ),
            Err(err) => {
                initial.notice = Some(err);
                (
                    Self {
                        state: Signal::new(initial),
                        ipc: TransportHandle::noop(),
                    },
                    None,
                )
            }
        }
    }

    pub fn state(&self) -> Signal<WorkbenchAppState> {
        self.state.clone()
    }

    pub fn ipc(&self) -> &TransportHandle {
        &self.ipc
    }
}

impl Component for MobileApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::component(MobileShellRoot::new(self.state.clone(), self.ipc.clone()))
    }

    fn on_unmount(&mut self) {
        self.ipc.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adm_ipc::MessageBody;
    use ironside_widget::UiTestHarness;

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

        let sig = Signal::new(app_state);
        let harness = UiTestHarness::mount(
            MobileApp::with_state(sig, ipc.clone()),
            Size::new(430.0, 932.0),
        );
        let rendered = harness.rendered_texts().join("\n");
        assert!(rendered.contains("adm-mobile"));
        assert!(rendered.contains("ios"));

        ipc.shutdown();
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
