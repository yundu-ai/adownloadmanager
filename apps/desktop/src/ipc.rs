//! Cloneable IPC dispatcher supporting live WebSocket daemon links, no-op mode, and deterministic
//! recorded command queues for `UiTestHarness` behavioral tests.

use std::sync::{Arc, Mutex};

use adm_desktop_core::ipc_client::AdmWsClient;
use adm_ipc::MessageBody;

#[derive(Clone, Default)]
enum IpcBackend {
    #[default]
    Noop,
    Live(Arc<AdmWsClient>),
    Recorded(Arc<Mutex<Vec<MessageBody>>>),
}

#[derive(Clone, Default)]
pub struct IpcHandle {
    backend: IpcBackend,
}

impl IpcHandle {
    pub fn noop() -> Self {
        Self {
            backend: IpcBackend::Noop,
        }
    }

    pub fn live(client: AdmWsClient) -> Self {
        Self {
            backend: IpcBackend::Live(Arc::new(client)),
        }
    }

    /// Creates a recording handle that captures every outgoing `MessageBody` for test assertions.
    pub fn recorded() -> (Self, Arc<Mutex<Vec<MessageBody>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        (
            Self {
                backend: IpcBackend::Recorded(Arc::clone(&log)),
            },
            log,
        )
    }

    pub fn send(&self, body: MessageBody) {
        match &self.backend {
            IpcBackend::Noop => {}
            IpcBackend::Live(client) => client.send(body),
            IpcBackend::Recorded(log) => {
                if let Ok(mut guard) = log.lock() {
                    guard.push(body);
                }
            }
        }
    }

    pub fn send_and_refresh_tasks(&self, body: MessageBody) {
        self.send(body);
        self.send(MessageBody::ListTasks);
    }

    pub async fn request(&self, body: MessageBody) -> Result<MessageBody, String> {
        match &self.backend {
            IpcBackend::Live(client) => client.request(body).await,
            IpcBackend::Recorded(log) => {
                if let Ok(mut guard) = log.lock() {
                    guard.push(body);
                }
                Err("recorded IPC handle has no live daemon".into())
            }
            IpcBackend::Noop => Err("IPC client unavailable".into()),
        }
    }

    pub fn shutdown(&self) {
        if let IpcBackend::Live(client) = &self.backend {
            client.shutdown();
        }
    }
}
