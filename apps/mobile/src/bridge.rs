//! In-process `AdmTransport` bridge connecting `adm-ui` directly to `adm-daemon::InProcessRuntime`.

use std::sync::Arc;

use adm_daemon::{InProcessConfig, InProcessRuntime};
use adm_ipc::MessageBody;
use adm_platform::{MobileHostBridge, MobileOsKind, MobilePlatform};
use adm_ui::{AdmTransport, TransportHandle};
use tokio::sync::mpsc;

/// In-process command dispatcher implementing `adm_ui::AdmTransport` without any TCP/WebSocket hop.
#[derive(Clone)]
pub struct InProcessTransport {
    cmd_tx: mpsc::UnboundedSender<MobileCommand>,
}

enum MobileCommand {
    Send(MessageBody),
    Shutdown,
}

impl AdmTransport for InProcessTransport {
    fn send(&self, body: MessageBody) {
        let _ = self.cmd_tx.send(MobileCommand::Send(body));
    }

    fn shutdown(&self) {
        let _ = self.cmd_tx.send(MobileCommand::Shutdown);
    }
}

/// Boot the embedded `DownloadManager` inside the mobile app sandbox and return a `TransportHandle`
/// paired with an inbound `MessageBody` stream for Ironside reactive state updates.
pub fn start_mobile_engine(
    config: InProcessConfig,
    os_kind: MobileOsKind,
    host_bridge: Arc<dyn MobileHostBridge>,
) -> Result<(TransportHandle, mpsc::UnboundedReceiver<MessageBody>), String> {
    let platform = Arc::new(MobilePlatform::new(
        os_kind,
        config.data_dir.clone(),
        config.download_dir.clone(),
        host_bridge,
    ));
    let runtime = InProcessRuntime::start(config, platform)
        .map_err(|e| format!("failed to start embedded ADM engine: {e}"))?;

    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<MobileCommand>();
    let (evt_tx, evt_rx) = mpsc::unbounded_channel::<MessageBody>();

    // Forward daemon broadcast events directly into the UI signal stream.
    let mut bcast_rx = runtime.subscribe_events();
    let evt_tx_bcast = evt_tx.clone();
    tokio::spawn(async move {
        loop {
            match bcast_rx.recv().await {
                Ok(env) => {
                    if evt_tx_bcast.send(env.body).is_err() {
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });

    // Hydrate initial state and serve inbound UI commands on the Tokio runtime.
    tokio::spawn(async move {
        for msg in runtime.hydrate_initial_messages().await {
            if evt_tx.send(msg).is_err() {
                return;
            }
        }
        while let Some(cmd) = cmd_rx.recv().await {
            match cmd {
                MobileCommand::Send(body) => {
                    let reply = runtime.dispatch_message(body).await;
                    if evt_tx.send(reply).is_err() {
                        break;
                    }
                }
                MobileCommand::Shutdown => {
                    runtime.request_shutdown();
                    break;
                }
            }
        }
    });

    let handle = TransportHandle::new(Arc::new(InProcessTransport { cmd_tx }));
    Ok((handle, evt_rx))
}
