//! Lightweight cloneable IPC dispatcher injected into desktop shell components (no-op in SSR tests).

use std::sync::Arc;

use adm_ipc::MessageBody;

use crate::ipc_client::AdmWsClient;

#[derive(Clone, Default)]
pub struct IpcHandle {
    inner: Option<Arc<AdmWsClient>>,
}

impl PartialEq for IpcHandle {
    fn eq(&self, other: &Self) -> bool {
        match (&self.inner, &other.inner) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

impl IpcHandle {
    pub fn noop() -> Self {
        Self { inner: None }
    }

    pub fn live(client: AdmWsClient) -> Self {
        Self {
            inner: Some(Arc::new(client)),
        }
    }

    pub fn send(&self, body: MessageBody) {
        if let Some(ref client) = self.inner {
            client.send(body);
        }
    }

    pub fn send_and_refresh_tasks(&self, body: MessageBody) {
        if let Some(ref client) = self.inner {
            client.send(body);
            client.send(MessageBody::ListTasks);
        }
    }

    pub async fn request(&self, body: MessageBody) -> Result<MessageBody, String> {
        match &self.inner {
            Some(client) => client.request(body).await,
            None => Err("IPC client unavailable".to_string()),
        }
    }

    pub fn shutdown(&self) {
        if let Some(ref client) = self.inner {
            client.shutdown();
        }
    }

    pub fn to_transport(&self) -> adm_ui::TransportHandle {
        adm_ui::TransportHandle::new(Arc::new(self.clone()))
    }
}

impl adm_ui::AdmTransport for IpcHandle {
    fn send(&self, body: MessageBody) {
        IpcHandle::send(self, body);
    }

    fn send_and_refresh_tasks(&self, body: MessageBody) {
        IpcHandle::send_and_refresh_tasks(self, body);
    }

    fn shutdown(&self) {
        IpcHandle::shutdown(self);
    }
}
