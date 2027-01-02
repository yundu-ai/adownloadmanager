//! Platform-agnostic IPC transport abstraction decoupling `adm-ui` from WebSocket vs in-process engines.

use std::sync::Arc;

use adm_ipc::MessageBody;

/// Transport interface implemented by:
/// - `adm-desktop`: local WebSocket (`ws://127.0.0.1:17890`) to `adm-daemon`
/// - `adm-mobile`: in-process `DownloadManager` on iOS & Android
/// - `adm-ohos`: in-process `DownloadManager` bridge on HarmonyOS NEXT
pub trait AdmTransport: Send + Sync {
    fn send(&self, body: MessageBody);

    fn send_and_refresh_tasks(&self, body: MessageBody) {
        self.send(body);
        self.send(MessageBody::ListTasks);
    }

    fn shutdown(&self) {}
}

/// No-op transport for headless `UiTestHarness` tests and offline previews.
#[derive(Debug, Default)]
pub struct NoopTransport;

impl AdmTransport for NoopTransport {
    fn send(&self, _body: MessageBody) {}
}

/// Lightweight cloneable handle passed into Ironside `Component` structs.
#[derive(Clone)]
pub struct TransportHandle {
    inner: Arc<dyn AdmTransport>,
}

impl Default for TransportHandle {
    fn default() -> Self {
        Self::noop()
    }
}

impl PartialEq for TransportHandle {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}

impl TransportHandle {
    pub fn noop() -> Self {
        Self {
            inner: Arc::new(NoopTransport),
        }
    }

    pub fn new(transport: Arc<dyn AdmTransport>) -> Self {
        Self { inner: transport }
    }

    pub fn send(&self, body: MessageBody) {
        self.inner.send(body);
    }

    pub fn send_and_refresh_tasks(&self, body: MessageBody) {
        self.inner.send_and_refresh_tasks(body);
    }

    pub fn shutdown(&self) {
        self.inner.shutdown();
    }
}
