use adm_ipc::{
    DownSubSessionDto, DownloadSubtitlesResult, ExternalToolKindDto, ExternalToolProgressEvent,
    ExternalToolStatusDto, MessageBody, PublishAccountAuthEvent, PublishAccountDto,
    PublishDraftPromptEvent, PublishPlatform, PublishTaskDto, PublishTaskStatus, TaskStatusDto,
    has_sidecar_subtitles,
};
use std::collections::HashMap;
use std::path::Path;

use crate::i18n::Language;

/// Returns true only for video Download Tasks (streaming media, Video category, or video file extensions).
pub fn is_video_download_task(task: &TaskStatusDto) -> bool {
    if task.task_kind.eq_ignore_ascii_case("media") || task.category.eq_ignore_ascii_case("video") {
        return true;
    }
    let ext = Path::new(&task.filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        ext.as_str(),
        "mp4" | "mkv" | "webm" | "flv" | "mov" | "ts" | "m2ts" | "m4v" | "avi" | "wmv"
    )
}

/// Prefill seed passed into `ActiveDialog::PublishDraft` from either a completed Download Task,
/// a `PublishDraftPrompt` completion event, or a fresh local-file draft.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PublishDraftSeed {
    pub source_task_id: Option<String>,
    pub media_files: Vec<String>,
    pub title: String,
    pub source_url: Option<String>,
    pub has_companion_subtitles: bool,
    pub subtitle_lossless_notice: Option<String>,
}

impl PublishDraftSeed {
    pub fn from_prompt(prompt: &PublishDraftPromptEvent) -> Self {
        Self {
            source_task_id: Some(prompt.source_task_id.clone()),
            media_files: vec![prompt.video_path.clone()],
            title: prompt.suggested_title.clone(),
            source_url: prompt.source_url.clone(),
            has_companion_subtitles: prompt.has_companion_subtitles,
            subtitle_lossless_notice: prompt.subtitle_lossless_notice.clone(),
        }
    }

    pub fn from_download_task(task: &TaskStatusDto) -> Self {
        let out_path = Path::new(&task.output_path);
        let title = out_path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&task.filename)
            .to_string();
        let has_subs = has_sidecar_subtitles(out_path);
        let source_url = task
            .referer
            .clone()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| Some(task.url.clone()));
        Self {
            source_task_id: Some(task.task_id.clone()),
            media_files: if task.output_path.trim().is_empty() {
                Vec::new()
            } else {
                vec![task.output_path.clone()]
            },
            title,
            source_url,
            has_companion_subtitles: has_subs,
            subtitle_lossless_notice: None,
        }
    }
}

pub fn detect_sidecar_subtitles(video_path: &Path) -> bool {
    has_sidecar_subtitles(video_path)
}

/// Dedicated state slice for external CLI tools, multi-account Publish Accounts,
/// Publish Tasks, and desktop quick subtitle fallbacks.
#[derive(Debug, Clone, Default)]
pub struct CreatorState {
    pub external_tools: Vec<ExternalToolStatusDto>,
    pub tool_progress: HashMap<ExternalToolKindDto, ExternalToolProgressEvent>,
    pub publish_accounts: Vec<PublishAccountDto>,
    pub active_qr_auth: Option<PublishAccountAuthEvent>,
    pub publish_tasks: Vec<PublishTaskDto>,
    pub last_subtitle_fetch: Option<DownloadSubtitlesResult>,
    pub last_downsub_session: Option<DownSubSessionDto>,
    pub pending_publish_prompt: Option<PublishDraftPromptEvent>,
    pub publish_platform_filter: Option<PublishPlatform>,
    pub publish_status_filter: Option<PublishTaskStatus>,
}

impl CreatorState {
    /// Apply any creator-domain IPC message. Returns `Some(notice)` localized for `lang`.
    pub fn apply_message(&mut self, msg: &MessageBody, lang: Language) -> Option<String> {
        let is_en = lang == Language::En;
        match msg {
            MessageBody::ExternalToolsList { tools } => {
                self.external_tools = tools.clone();
                None
            }
            MessageBody::ExternalToolProgress(ev) => {
                let done = ev.stage == "completed" || ev.stage == "failed";
                self.tool_progress.insert(ev.tool, ev.clone());
                if done {
                    Some(format!("{}: {}", ev.tool.display_name(), ev.message))
                } else {
                    None
                }
            }
            MessageBody::PublishAccountsList { accounts } => {
                self.publish_accounts = accounts.clone();
                None
            }
            MessageBody::PublishAccountAuthUpdate(ev) => {
                if let Some(ref updated) = ev.account {
                    upsert_account(&mut self.publish_accounts, updated.clone());
                }
                self.active_qr_auth = Some(ev.clone());
                if ev.state == "authenticated" {
                    Some(ev.message.clone())
                } else {
                    None
                }
            }
            MessageBody::PublishTasksList { tasks } => {
                self.publish_tasks = tasks.clone();
                None
            }
            MessageBody::PublishTaskUpdate { task } => {
                upsert_publish_task(&mut self.publish_tasks, task.clone());
                None
            }
            MessageBody::SubtitlesDownloadResult(res) => {
                self.last_subtitle_fetch = Some(res.clone());
                if !res.output_paths.is_empty() {
                    Some(if is_en {
                        format!("Downloaded {} subtitle file(s)", res.output_paths.len())
                    } else {
                        format!("已下载 {} 份字幕", res.output_paths.len())
                    })
                } else if res.downsub_url.is_some() {
                    Some(if is_en {
                        "Direct & CLI subtitle fetch unavailable; DownSub fallback link ready"
                            .into()
                    } else {
                        "直连与 CLI 均未获取到字幕，已生成 DownSub 兜底链接".into()
                    })
                } else {
                    None
                }
            }
            MessageBody::DownSubSessionStarted(sess) => {
                self.last_downsub_session = Some(sess.clone());
                Some(if is_en {
                    "Opened DownSub in browser; subtitle downloads captured for 15 min".into()
                } else {
                    "已在浏览器打开 DownSub，15 分钟内自动接管字幕下载".into()
                })
            }
            MessageBody::PublishDraftPrompt(prompt) => {
                self.pending_publish_prompt = Some(prompt.clone());
                None
            }
            _ => None,
        }
    }

    pub fn accounts_for_platform(&self, platform: PublishPlatform) -> Vec<PublishAccountDto> {
        self.publish_accounts
            .iter()
            .filter(|a| a.platform == platform)
            .cloned()
            .collect()
    }

    pub fn filtered_publish_tasks(&self) -> Vec<PublishTaskDto> {
        self.publish_tasks
            .iter()
            .filter(|t| {
                self.publish_platform_filter.is_none_or(|p| t.platform == p)
                    && self.publish_status_filter.is_none_or(|s| t.status == s)
            })
            .cloned()
            .collect()
    }
}

fn upsert_account(list: &mut Vec<PublishAccountDto>, acc: PublishAccountDto) {
    if let Some(slot) = list.iter_mut().find(|a| a.id == acc.id) {
        *slot = acc;
    } else {
        list.push(acc);
    }
}

fn upsert_publish_task(list: &mut Vec<PublishTaskDto>, task: PublishTaskDto) {
    if let Some(slot) = list.iter_mut().find(|t| t.id == task.id) {
        *slot = task;
    } else {
        list.insert(0, task);
    }
}

/// Encode a local QR image file (PNG) into a `data:image/png;base64,...` URI for inline WebView display.
pub fn load_qr_image_data_uri(path: &str) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 {
        return None;
    }
    Some(format!("data:image/png;base64,{}", encode_base64(&bytes)))
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3f) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3f) as usize] as char
        } else {
            '='
        });
    }
    out
}
