use adm_ipc::{
    load_or_create_token, AppSettings, CategoryRule, DownloadOfferDto, Envelope,
    GrabberProjectStatusDto, HealthDiagnosticsDto, MediaProbeResultDto, MessageBody,
    QueueCompletionAction, QueueDto, QueueScheduleDto, SiteRule, TaskStatusDto,
    DEFAULT_MAIN_QUEUE_MAX_CONCURRENT, MAIN_QUEUE_ID,
};
use adm_platform::spawn_sibling_daemon;
use futures_util::{SinkExt, StreamExt};
use std::sync::{Arc, Mutex};
use tokio::runtime::Runtime;
use tokio::sync::mpsc;
use tokio::time::{sleep, Duration};
use tokio_tungstenite::tungstenite::Message;
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub struct PowerCountdownSnapshot {
    pub countdown_id: String,
    pub source: String,
    pub action: QueueCompletionAction,
    pub remaining_secs: u64,
}

#[derive(Debug, Clone)]
pub struct ClientSnapshot {
    pub connected: bool,
    pub tasks: Vec<TaskStatusDto>,
    pub categories: Vec<CategoryRule>,
    pub queues: Vec<QueueDto>,
    pub pending_offers: Vec<DownloadOfferDto>,
    pub diagnostics: Option<HealthDiagnosticsDto>,
    pub media_probe: Option<MediaProbeResultDto>,
    pub media_probe_error: Option<String>,
    pub media_probe_version: u64,
    pub site_rules: Vec<SiteRule>,
    pub site_rules_version: u64,
    pub power_countdown: Option<PowerCountdownSnapshot>,
    pub exported_tasks: Option<(String, String, usize)>,
    pub exported_version: u64,
    pub grabber_projects: Vec<GrabberProjectStatusDto>,
    pub grabber_version: u64,
    pub settings: AppSettings,
    pub settings_version: u64,
    pub focus_counter: u64,
    pub exit_requested: bool,
    pub resolved_proxy: String,
    pub status_msg: String,
}

impl Default for ClientSnapshot {
    fn default() -> Self {
        Self {
            connected: false,
            tasks: Vec::new(),
            categories: Vec::new(),
            queues: vec![QueueDto {
                queue_id: MAIN_QUEUE_ID.into(),
                name: "Main Queue".into(),
                queue_type: adm_ipc::QueueType::Download,
                max_concurrent: DEFAULT_MAIN_QUEUE_MAX_CONCURRENT,
                running: true,
                sync_interval_mins: adm_ipc::DEFAULT_SYNC_INTERVAL_MINS,
                retry_interval_secs: adm_ipc::DEFAULT_RETRY_INTERVAL_SECS,
                max_retries: adm_ipc::DEFAULT_MAX_RETRIES,
                schedule: QueueScheduleDto::default(),
                completion_action: QueueCompletionAction::None,
                completion_command: None,
                force_shutdown: false,
            }],
            pending_offers: Vec::new(),
            diagnostics: None,
            media_probe: None,
            media_probe_error: None,
            media_probe_version: 0,
            site_rules: Vec::new(),
            site_rules_version: 0,
            power_countdown: None,
            exported_tasks: None,
            exported_version: 0,
            grabber_projects: Vec::new(),
            grabber_version: 0,
            settings: AppSettings::default(),
            settings_version: 0,
            focus_counter: 0,
            exit_requested: false,
            resolved_proxy: "connecting...".into(),
            status_msg: "Connecting to adm-daemon...".into(),
        }
    }
}

/// Thin WebSocket client connecting `adm-gui` to the single-instance `adm-daemon`.
/// Zero direct engine or SQLite coupling (mirrors the future Tauri v2 client contract).
#[derive(Clone)]
pub struct DaemonClient {
    cmd_tx: mpsc::UnboundedSender<MessageBody>,
    state: Arc<Mutex<ClientSnapshot>>,
    repaint_ctx: Arc<Mutex<Option<eframe::egui::Context>>>,
}

impl DaemonClient {
    pub fn connect(rt: &Arc<Runtime>, port: u16) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let state = Arc::new(Mutex::new(ClientSnapshot::default()));
        let repaint_ctx: Arc<Mutex<Option<eframe::egui::Context>>> = Arc::new(Mutex::new(None));
        let bg_state = state.clone();
        let bg_ctx = repaint_ctx.clone();
        rt.spawn(async move {
            run_ws_loop(port, cmd_rx, bg_state, bg_ctx).await;
        });
        // Keep GUI responsive for tray/clipboard/offer events even when the main window is hidden in tray.
        let wake_ctx = repaint_ctx.clone();
        rt.spawn(async move {
            let mut ticker = tokio::time::interval(Duration::from_millis(300));
            loop {
                ticker.tick().await;
                if let Ok(g) = wake_ctx.lock() {
                    if let Some(ctx) = g.as_ref() {
                        ctx.request_repaint();
                    }
                }
            }
        });
        Self {
            cmd_tx,
            state,
            repaint_ctx,
        }
    }

    pub fn attach_egui_ctx(&self, ctx: eframe::egui::Context) {
        if let Ok(mut g) = self.repaint_ctx.lock() {
            *g = Some(ctx);
        }
    }

    pub fn snapshot(&self) -> ClientSnapshot {
        self.state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn send(&self, body: MessageBody) {
        let _ = self.cmd_tx.send(body);
    }
}

/// Send a one-shot `FocusGui` request to the running `adm-daemon` so the already-open GUI window
/// comes to the foreground when a second `adm-gui` instance is launched.
pub async fn request_focus_existing_gui(port: u16) {
    let Ok(token) = load_or_create_token() else {
        return;
    };
    let url = format!("ws://127.0.0.1:{port}/?token={token}");
    if let Ok((mut ws, _)) = tokio_tungstenite::connect_async(&url).await {
        let env = Envelope::request(1, MessageBody::FocusGui);
        if let Ok(json) = serde_json::to_string(&env) {
            let _ = ws.send(Message::Text(json.into())).await;
            let _ = tokio::time::timeout(Duration::from_millis(500), ws.next()).await;
        }
        let _ = ws.close(None).await;
    }
}

async fn send_envelope<S>(ws_write: &mut S, seq: &mut u64, body: MessageBody) -> bool
where
    S: SinkExt<Message> + Unpin,
{
    let env = Envelope::request(*seq, body);
    *seq += 1;
    match serde_json::to_string(&env) {
        Ok(json) => ws_write.send(Message::Text(json.into())).await.is_ok(),
        Err(_) => false,
    }
}

async fn run_ws_loop(
    port: u16,
    mut cmd_rx: mpsc::UnboundedReceiver<MessageBody>,
    state: Arc<Mutex<ClientSnapshot>>,
    repaint_ctx: Arc<Mutex<Option<eframe::egui::Context>>>,
) {
    let mut seq: u64 = 1;
    let mut consecutive_failures: u32 = 0;

    loop {
        // Re-read token on every connect attempt so GUI and newly-spawned daemon always agree.
        let token = match load_or_create_token() {
            Ok(t) => t,
            Err(e) => {
                warn!(error = %e, "failed to load IPC token");
                sleep(Duration::from_millis(500)).await;
                continue;
            }
        };
        let url = format!("ws://127.0.0.1:{port}/?token={token}");

        match tokio_tungstenite::connect_async(&url).await {
            Ok((ws, _)) => {
                consecutive_failures = 0;
                info!(%port, "adm-gui connected to adm-daemon over WebSocket");
                if let Ok(mut g) = state.lock() {
                    g.connected = true;
                    g.status_msg = format!("Connected: ws://127.0.0.1:{port}");
                }

                let (mut ws_write, mut ws_read) = ws.split();

                let init_ok = send_envelope(
                    &mut ws_write,
                    &mut seq,
                    MessageBody::Hello {
                        client_version: env!("CARGO_PKG_VERSION").into(),
                        browser: "adm-gui".into(),
                        auth_token: Some(token),
                    },
                )
                .await
                    && send_envelope(&mut ws_write, &mut seq, MessageBody::GetSettings).await
                    && send_envelope(&mut ws_write, &mut seq, MessageBody::ListCategories).await
                    && send_envelope(&mut ws_write, &mut seq, MessageBody::ListQueues).await
                    && send_envelope(&mut ws_write, &mut seq, MessageBody::ListPendingOffers).await
                    && send_envelope(&mut ws_write, &mut seq, MessageBody::GetDiagnostics).await
                    && send_envelope(&mut ws_write, &mut seq, MessageBody::ListSiteRules).await
                    && send_envelope(&mut ws_write, &mut seq, MessageBody::ListGrabberProjects).await
                    && send_envelope(&mut ws_write, &mut seq, MessageBody::ListTasks).await;

                if init_ok {
                    let mut sync_tick = tokio::time::interval(Duration::from_millis(800));
                    loop {
                        tokio::select! {
                            Some(cmd) = cmd_rx.recv() => {
                                if !send_envelope(&mut ws_write, &mut seq, cmd).await {
                                    break;
                                }
                            }
                            _ = sync_tick.tick() => {
                                if !send_envelope(&mut ws_write, &mut seq, MessageBody::ListTasks).await
                                    || !send_envelope(&mut ws_write, &mut seq, MessageBody::ListQueues).await
                                {
                                    break;
                                }
                            }
                            incoming = ws_read.next() => {
                                match incoming {
                                    Some(Ok(Message::Text(txt))) => {
                                        if let Ok(env) = serde_json::from_str::<Envelope>(&txt) {
                                            let refresh = apply_incoming(&state, env);
                                            if let Ok(g) = repaint_ctx.lock() {
                                                if let Some(ctx) = g.as_ref() {
                                                    ctx.request_repaint();
                                                }
                                            }
                                            if refresh
                                                && !send_envelope(&mut ws_write, &mut seq, MessageBody::ListTasks).await
                                            {
                                                break;
                                            }
                                        }
                                    }
                                    Some(Ok(Message::Close(_))) | None => break,
                                    Some(Err(e)) => {
                                        warn!(error = %e, "WS read error in adm-gui");
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }

                if let Ok(mut g) = state.lock() {
                    g.connected = false;
                    g.status_msg = "Disconnected from adm-daemon, reconnecting...".into();
                }
            }
            Err(_) => {
                if consecutive_failures == 0 || consecutive_failures % 10 == 0 {
                    let _ = spawn_sibling_daemon(Some(port));
                }
                consecutive_failures = consecutive_failures.saturating_add(1);
                if let Ok(mut g) = state.lock() {
                    g.connected = false;
                    g.status_msg = format!("Starting / connecting adm-daemon on :{port}...");
                }
            }
        }

        sleep(Duration::from_millis(400)).await;
    }
}

fn apply_incoming(state: &Arc<Mutex<ClientSnapshot>>, env: Envelope) -> bool {
    let Ok(mut g) = state.lock() else {
        return false;
    };
    match env.body {
        MessageBody::TaskList { tasks } => {
            g.tasks = tasks;
            false
        }
        MessageBody::CategoryList { categories } => {
            g.categories = categories;
            false
        }
        MessageBody::QueueList { queues } => {
            g.queues = queues;
            false
        }
        MessageBody::PendingOffersList { offers } => {
            g.pending_offers = offers;
            false
        }
        MessageBody::DownloadOfferPending { offer } => {
            if let Some(existing) = g
                .pending_offers
                .iter_mut()
                .find(|o| o.offer_id == offer.offer_id)
            {
                *existing = offer;
            } else {
                g.pending_offers.push(offer);
            }
            false
        }
        MessageBody::DownloadOfferResolved {
            offer_id, accepted, ..
        } => {
            g.pending_offers.retain(|o| o.offer_id != offer_id);
            accepted
        }
        MessageBody::DiagnosticsReport { report } => {
            g.diagnostics = Some(report);
            false
        }
        MessageBody::SiteRulesList { version, rules } => {
            g.site_rules_version = version;
            g.site_rules = rules;
            false
        }
        MessageBody::PowerActionCountdown {
            countdown_id,
            source,
            action,
            remaining_secs,
        } => {
            if remaining_secs == 0 {
                g.power_countdown = None;
                if action == QueueCompletionAction::ExitApp {
                    g.exit_requested = true;
                }
            } else {
                g.power_countdown = Some(PowerCountdownSnapshot {
                    countdown_id,
                    source,
                    action,
                    remaining_secs,
                });
            }
            false
        }
        MessageBody::PowerActionCancelled { countdown_id } => {
            if g.power_countdown
                .as_ref()
                .is_some_and(|c| c.countdown_id == countdown_id)
            {
                g.power_countdown = None;
            }
            false
        }
        MessageBody::ExportedTasks {
            format,
            content,
            count,
        } => {
            g.exported_tasks = Some((format, content, count));
            g.exported_version += 1;
            false
        }
        MessageBody::GrabberProjectsList { projects } => {
            g.grabber_projects = projects;
            g.grabber_version += 1;
            false
        }
        MessageBody::GrabberProjectUpdate { project } => {
            if let Some(existing) = g
                .grabber_projects
                .iter_mut()
                .find(|p| p.config.project_id == project.config.project_id)
            {
                *existing = project;
            } else {
                g.grabber_projects.push(project);
                g.grabber_projects
                    .sort_by(|a, b| a.config.name.cmp(&b.config.name));
            }
            g.grabber_version += 1;
            false
        }
        MessageBody::MediaProbeResult { result } => {
            g.media_probe = Some(result);
            g.media_probe_error = None;
            g.media_probe_version += 1;
            false
        }
        MessageBody::Error { code, message } if code == "probe_media_failed" => {
            g.media_probe = None;
            g.media_probe_error = Some(message);
            g.media_probe_version += 1;
            false
        }
        MessageBody::SettingsSnapshot {
            settings,
            resolved_proxy,
        }
        | MessageBody::SettingsUpdated {
            settings,
            resolved_proxy,
        } => {
            g.settings = settings;
            g.settings_version += 1;
            g.resolved_proxy = resolved_proxy;
            false
        }
        MessageBody::FocusGui => {
            g.focus_counter += 1;
            false
        }
        MessageBody::TaskProgress {
            task_id,
            filename,
            output_path,
            downloaded_bytes,
            total_bytes,
            speed_bps,
            active_workers,
            total_splits,
            status,
            is_live_recording,
            recorded_duration_secs,
            segments,
            ..
        } => {
            if let Some(t) = g.tasks.iter_mut().find(|t| t.task_id == task_id) {
                if !filename.is_empty() {
                    t.filename = filename;
                }
                if !output_path.is_empty() {
                    t.output_path = output_path;
                }
                t.downloaded_bytes = downloaded_bytes;
                t.total_bytes = total_bytes;
                t.speed_bps = speed_bps;
                t.active_workers = active_workers;
                t.total_splits = total_splits;
                t.status = status;
                t.is_live_recording = is_live_recording;
                t.recorded_duration_secs = recorded_duration_secs;
                t.segments = segments;
                false
            } else {
                true
            }
        }
        MessageBody::DownloadDecision { accepted: true, .. }
        | MessageBody::Ack { ok: true, .. }
        | MessageBody::ChecksumResult { .. } => true,
        _ => false,
    }
}
