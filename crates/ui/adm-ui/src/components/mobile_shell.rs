//! Responsive Cross-Platform Mobile Shell (iOS, Android & HarmonyOS NEXT) built with `ironside::rsx!`.

use std::collections::HashMap;
use std::rc::Rc;

use adm_ipc::{MessageBody, RemuxBackendPreference};
use ironside::prelude::*;

use crate::components::workbench::WorkbenchPanel;
use crate::format::format_speed;
use crate::state::{MobileTab, WorkbenchAppState};
use crate::transport::TransportHandle;

pub struct MobileShellRoot {
    state: Signal<WorkbenchAppState>,
    ipc: TransportHandle,
    url_input: Signal<TextEditor>,
    filename_input: Signal<TextEditor>,
}

impl MobileShellRoot {
    pub fn new(state: Signal<WorkbenchAppState>, ipc: TransportHandle) -> Self {
        Self {
            state,
            ipc,
            url_input: Signal::new(TextEditor::new()),
            filename_input: Signal::new(TextEditor::new()),
        }
    }
}

impl Component for MobileShellRoot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let snap = self.state.get();
        let zh = snap.zh_cn;
        let visible = snap.visible_tasks();
        let total_speed = snap.total_speed_bps();
        let total_conns = snap.total_active_connections();
        let active_tab = snap.active_tab;

        let brand = format!("{} · {}", snap.app_label, snap.platform_tag);
        let telemetry = format!("{total_conns} conn · {}", format_speed(total_speed));

        let notice_nodes: Vec<WidgetNode> = snap
            .notice
            .as_ref()
            .map(|msg| {
                let st_dismiss = self.state.clone();
                let line = format!("! {msg}");
                vec![rsx! {
                    <Row panel p={8} items-center gap={8}>
                        <Text>{line}</Text>
                        <Spacer />
                        <Button on_click={move || st_dismiss.update(|s| s.notice = None)}>"×"</Button>
                    </Row>
                }]
            })
            .unwrap_or_default();

        let main_pane = match active_tab {
            MobileTab::Queue => {
                let st_sel = self.state.clone();
                let st_new = self.state.clone();
                WidgetNode::component(WorkbenchPanel {
                    app_label: snap.app_label.clone(),
                    endpoint_label: snap.endpoint_label.clone(),
                    tasks: visible,
                    selected_id: snap.selected_task_id.clone(),
                    total_speed_bps: total_speed,
                    total_connections: total_conns,
                    zh_cn: zh,
                    show_chrome: true,
                    ipc: self.ipc.clone(),
                    on_select: Rc::new(move |tid: String| {
                        st_sel.update(|s| {
                            s.selected_task_id = Some(tid);
                            s.mobile_detail_open = true;
                        });
                    }),
                    on_new_download: Rc::new(move || {
                        st_new.update(|s| s.active_tab = MobileTab::Add);
                    }),
                    on_delete_task: None,
                    inspector_open: false,
                    on_toggle_inspector: None,
                    detail_aside: None,
                })
            }
            MobileTab::Add => {
                let url_sig = self.url_input.clone();
                let name_sig = self.filename_input.clone();
                let st_sub = self.state.clone();
                let ipc_add = self.ipc.clone();
                let heading = if zh {
                    "新建多段下载 / HLS·DASH 媒体流"
                } else {
                    "New Download / HLS·DASH Stream"
                };
                let name_ph = if zh {
                    "可选：自定义保存文件名"
                } else {
                    "Optional: custom filename"
                };
                let btn_lbl = if zh {
                    "开始 8 路并发下载"
                } else {
                    "Start 8-conn Download"
                };
                let url_field = WidgetNode::component(
                    TextInput::new(self.url_input.clone())
                        .placeholder("https://... (.tar.xz / .mp4 / .m3u8 / .mpd)"),
                );
                let name_field = WidgetNode::component(
                    TextInput::new(self.filename_input.clone()).placeholder(name_ph),
                );

                rsx! {
                    <Col p={16} gap={10}>
                        <Text title_md>{heading}</Text>
                        {url_field}
                        {name_field}
                        <PrimaryButton on_click={move || {
                            let raw_url = url_sig.get().text.trim().to_string();
                            if raw_url.is_empty() {
                                return;
                            }
                            let custom_name = {
                                let v = name_sig.get().text.trim().to_string();
                                (!v.is_empty()).then_some(v)
                            };
                            let lower = raw_url.to_ascii_lowercase();
                            let is_stream = lower.contains(".m3u8") || lower.contains(".mpd");
                            if is_stream {
                                ipc_add.send_and_refresh_tasks(MessageBody::DownloadMedia {
                                    manifest_url: raw_url,
                                    filename: custom_name,
                                    headers: HashMap::new(),
                                    remux_backend: RemuxBackendPreference::Auto,
                                    selection: None,
                                    proxy_override: None,
                                    save_dir: None,
                                    queue_id: None,
                                    start_now: Some(true),
                                    completion_action: None,
                                });
                            } else {
                                let conns = st_sub.get().settings.default_max_connections;
                                ipc_add.send_and_refresh_tasks(MessageBody::DownloadFile {
                                    url: raw_url,
                                    filename: custom_name,
                                    headers: HashMap::new(),
                                    max_connections: Some(conns),
                                    speed_limit_bps: None,
                                    conflict_policy: None,
                                    method: None,
                                    post_body_b64: None,
                                    expected_checksum: None,
                                    proxy_override: None,
                                    save_dir: None,
                                    queue_id: None,
                                    start_now: Some(true),
                                    completion_action: None,
                                });
                            }
                            url_sig.set(TextEditor::new());
                            name_sig.set(TextEditor::new());
                            st_sub.update(|s| {
                                s.active_tab = MobileTab::Queue;
                                s.mobile_detail_open = false;
                            });
                        }}>{btn_lbl}</PrimaryButton>
                    </Col>
                }
            }
            MobileTab::Settings => {
                let st_theme = self.state.clone();
                let st_lang = self.state.clone();
                let theme_lbl = if snap.dark_theme {
                    if zh { "深森绿暗色" } else { "Forest Dark" }
                } else if zh {
                    "浅色模式"
                } else {
                    "Light"
                };
                let lang_lbl = if zh { "中文 / EN" } else { "EN / 中文" };
                let wasm_note = if snap.wasm_runtime_enabled {
                    "oxc + boa_engine + wasmtime WIT"
                } else {
                    "oxc + boa_engine (zero-JIT mobile safe)"
                };

                let conn_btns: Vec<WidgetNode> = [4usize, 8, 12, 16]
                    .into_iter()
                    .map(|n| {
                        let st_c = self.state.clone();
                        let ipc_c = self.ipc.clone();
                        let lbl = format!("{n} conn");
                        let on_tap = move || {
                            let mut next = st_c.get().settings.clone();
                            next.default_max_connections = n;
                            st_c.update(|s| s.settings.default_max_connections = n);
                            ipc_c.send(MessageBody::UpdateSettings { settings: next });
                        };
                        if snap.settings.default_max_connections == n {
                            rsx! { <PrimaryButton on_click={on_tap}>{lbl}</PrimaryButton> }
                        } else {
                            rsx! { <Button on_click={on_tap}>{lbl}</Button> }
                        }
                    })
                    .collect();

                let appearance_lbl = if zh {
                    "外观与语言"
                } else {
                    "Appearance & Language"
                };
                let conns_lbl = if zh {
                    "下载并发连接数"
                } else {
                    "Default Connections"
                };
                let runtime_line = format!(
                    "$ runtime  {} · {}",
                    snap.platform_tag, snap.endpoint_label
                );
                let plugin_line = format!(
                    "$ plugins  {} loaded · {wasm_note}",
                    snap.plugin_count
                );

                rsx! {
                    <Col p={16} gap={10}>
                        <Text title_md>{appearance_lbl}</Text>
                        <Row gap={8} items-center>
                            <Button on_click={move || st_theme.update(|s| s.dark_theme = !s.dark_theme)}>{theme_lbl}</Button>
                            <Button on_click={move || st_lang.update(|s| s.zh_cn = !s.zh_cn)}>{lang_lbl}</Button>
                        </Row>
                        <Text title_md>{conns_lbl}</Text>
                        <Row gap={8} items-center>
                            {conn_btns}
                        </Row>
                        <Col panel rounded={8} p={12} gap={6}>
                            <Text>{runtime_line}</Text>
                            <Text>"$ media    pure-Rust ts_to_mp4 + fMP4 muxer (0 FFmpeg)"</Text>
                            <Text>{plugin_line}</Text>
                        </Col>
                    </Col>
                }
            }
        };

        let st_q = self.state.clone();
        let st_a = self.state.clone();
        let st_s = self.state.clone();
        let tab_btn = |lbl: &str, active: bool, cb: Box<dyn Fn()>| {
            if active {
                rsx! { <PrimaryButton on_click={move || cb()}>{lbl}</PrimaryButton> }
            } else {
                rsx! { <Button on_click={move || cb()}>{lbl}</Button> }
            }
        };
        let tab_q = tab_btn(
            if zh { "任务队列" } else { "Queue" },
            active_tab == MobileTab::Queue,
            Box::new(move || st_q.update(|s| s.active_tab = MobileTab::Queue)),
        );
        let tab_a = tab_btn(
            if zh { "+ 新建" } else { "+ New" },
            active_tab == MobileTab::Add,
            Box::new(move || st_a.update(|s| s.active_tab = MobileTab::Add)),
        );
        let tab_s = tab_btn(
            if zh { "设置" } else { "Settings" },
            active_tab == MobileTab::Settings,
            Box::new(move || st_s.update(|s| s.active_tab = MobileTab::Settings)),
        );

        rsx! {
            <Col surface gap={0}>
                <Row panel p={12} items-center gap={10}>
                    <Text>{brand}</Text>
                    <Spacer />
                    <Text text-color={current_theme_tokens().accent_primary}>{telemetry}</Text>
                </Row>
                {notice_nodes}
                {main_pane}
                <Row panel p={10} items-center gap={8}>
                    {tab_q}
                    <Spacer />
                    {tab_a}
                    <Spacer />
                    {tab_s}
                </Row>
            </Col>
        }
    }
}
