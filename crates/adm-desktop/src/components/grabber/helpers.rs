#[cfg(test)]
#[path = "helpers_tests.rs"]
mod tests;

use adm_ipc::{
    GrabberLayoutMode, GrabberProjectConfigDto, GrabberProjectStatusDto, GrabberResourceDto,
    GrabberTemplateDto, QueueScheduleDto,
};
use std::collections::{BTreeMap, HashSet};

use crate::i18n::{tr, Language};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrabberKindFilter {
    #[default]
    All,
    Images,
    Media,
    Documents,
    Web,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlatSortColumn {
    #[default]
    Filename,
    Kind,
    Size,
    Depth,
    Path,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderCheckState {
    Unchecked,
    Partial,
    Checked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderTreeNode {
    pub path: String,
    pub name: String,
    pub subfolders: BTreeMap<String, FolderTreeNode>,
    pub files: Vec<GrabberResourceDto>,
}

/// Canonical 4 built-in preset Grabber templates used as deterministic fallback before daemon hydration.
pub fn builtin_grabber_templates() -> Vec<GrabberTemplateDto> {
    let mk = |id: &str, name: &str, cfg: GrabberProjectConfigDto| GrabberTemplateDto {
        template_id: id.into(),
        name: name.into(),
        is_builtin: true,
        config_json: serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into()),
        updated_at: 0,
    };

    vec![
        mk(
            "preset-all-images",
            "全站图片 / All Images",
            GrabberProjectConfigDto {
                name: "全站图片 / All Images".into(),
                include_extensions: [
                    "jpg", "jpeg", "png", "gif", "webp", "svg", "avif", "bmp", "ico",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                ..Default::default()
            },
        ),
        mk(
            "preset-all-media",
            "全站音视频 / All Audio & Video",
            GrabberProjectConfigDto {
                name: "全站音视频 / All Audio & Video".into(),
                include_extensions: [
                    "mp4", "mkv", "webm", "mov", "flv", "mp3", "aac", "m4a", "flac", "ogg", "wav",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                ..Default::default()
            },
        ),
        mk(
            "preset-all-docs",
            "全站文档 / All Documents",
            GrabberProjectConfigDto {
                name: "全站文档 / All Documents".into(),
                include_extensions: [
                    "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "md", "csv",
                    "epub", "zip", "7z", "rar",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                ..Default::default()
            },
        ),
        mk(
            "preset-offline-mirror",
            "离线整站镜像 / Offline Site Mirror",
            GrabberProjectConfigDto {
                name: "离线整站镜像 / Offline Site Mirror".into(),
                layout_mode: GrabberLayoutMode::MirrorDirectory,
                rewrite_links_for_offline: true,
                include_extensions: [
                    "html", "htm", "css", "js", "jpg", "jpeg", "png", "gif", "webp", "svg",
                    "woff", "woff2", "ttf", "ico",
                ]
                .into_iter()
                .map(String::from)
                .collect(),
                ..Default::default()
            },
        ),
    ]
}

pub fn effective_grabber_templates(stored: &[GrabberTemplateDto]) -> Vec<GrabberTemplateDto> {
    if stored.is_empty() {
        builtin_grabber_templates()
    } else {
        stored.to_vec()
    }
}

pub fn localize_template_name(tpl: &GrabberTemplateDto, lang: Language) -> String {
    let g = tr(lang).grabber;
    match tpl.template_id.as_str() {
        "preset-all-images" => g.preset_all_images.to_string(),
        "preset-all-media" => g.preset_all_media.to_string(),
        "preset-all-docs" => g.preset_all_docs.to_string(),
        "preset-offline-mirror" => g.preset_offline_mirror.to_string(),
        _ => tpl.name.clone(),
    }
}

pub fn template_summary(tpl: &GrabberTemplateDto) -> String {
    let Ok(cfg) = serde_json::from_str::<GrabberProjectConfigDto>(&tpl.config_json) else {
        return String::new();
    };
    if !cfg.include_extensions.is_empty() {
        let preview: Vec<&str> = cfg
            .include_extensions
            .iter()
            .take(5)
            .map(String::as_str)
            .collect();
        let suffix = if cfg.include_extensions.len() > 5 {
            ", …"
        } else {
            ""
        };
        format!(".{}{suffix}", preview.join(", ."))
    } else if cfg.rewrite_links_for_offline {
        "Mirror + Offline Links".to_string()
    } else {
        format!("Depth {}", cfg.max_depth)
    }
}

/// Apply a Grabber template's crawl/filter/layout fields onto `current`, preserving
/// project identity, start URL, credentials, target directory, queue, and schedule.
pub fn apply_template_to_draft(
    current: &GrabberProjectConfigDto,
    tpl: &GrabberTemplateDto,
) -> Result<GrabberProjectConfigDto, String> {
    let parsed: GrabberProjectConfigDto = serde_json::from_str(&tpl.config_json)
        .map_err(|e| format!("invalid template JSON: {e}"))?;

    let mut next = parsed;
    next.project_id = current.project_id.clone();
    if !current.name.trim().is_empty() {
        next.name = current.name.clone();
    } else {
        next.name = tpl.name.clone();
    }
    next.start_url = current.start_url.clone();
    next.cookie_header = current.cookie_header.clone();
    if !current.target_dir.trim().is_empty() {
        next.target_dir = current.target_dir.clone();
    }
    if !current.queue_id.trim().is_empty() {
        next.queue_id = current.queue_id.clone();
    }
    if current.schedule.is_some() {
        next.schedule = current.schedule.clone();
    }
    if is_dedup_disabled(next.layout_mode) {
        next.hide_duplicate_files = false;
    }
    Ok(next)
}

/// Produce a clean template `config_json` stripping instance identity and secret cookies.
pub fn template_config_json_from_draft(draft: &GrabberProjectConfigDto) -> Result<String, String> {
    let mut sanitized = draft.clone();
    sanitized.project_id.clear();
    sanitized.start_url.clear();
    sanitized.cookie_header = None;
    serde_json::to_string(&sanitized).map_err(|e| format!("failed to serialize template: {e}"))
}

/// Duplicate hiding is automatically disabled in `MirrorDirectory` mode so every local path stays valid.
pub fn is_dedup_disabled(layout: GrabberLayoutMode) -> bool {
    layout == GrabberLayoutMode::MirrorDirectory
}

pub fn parse_pattern_list(raw: &str) -> Vec<String> {
    raw.split(|c: char| matches!(c, ',' | ';' | '\n' | '\r') || c.is_whitespace())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

pub fn format_pattern_list(items: &[String]) -> String {
    items.join(", ")
}

/// Returns `true` only when the parsed items of `raw_buf` diverge from `items`,
/// preventing re-renders from swallowing trailing commas/spaces while the user types.
pub fn should_sync_pattern_buffer(raw_buf: &str, items: &[String]) -> bool {
    parse_pattern_list(raw_buf) != items
}

pub fn matches_kind_filter(res: &GrabberResourceDto, filter: GrabberKindFilter) -> bool {
    match filter {
        GrabberKindFilter::All => true,
        GrabberKindFilter::Images => is_image_resource(res),
        GrabberKindFilter::Media => {
            res.resource_kind == "media"
                || res
                    .mime
                    .as_deref()
                    .is_some_and(|m| m.starts_with("video/") || m.starts_with("audio/"))
        }
        GrabberKindFilter::Documents => {
            matches!(res.resource_kind.as_str(), "document" | "archive")
                || res
                    .mime
                    .as_deref()
                    .is_some_and(|m| m.contains("pdf") || m.contains("msword") || m.contains("zip"))
        }
        GrabberKindFilter::Web => {
            matches!(res.resource_kind.as_str(), "page" | "style" | "script")
                || res.mime.as_deref().is_some_and(|m| {
                    m.starts_with("text/html")
                        || m.starts_with("text/css")
                        || m.contains("javascript")
                })
        }
    }
}

pub fn filter_resources(
    resources: &[GrabberResourceDto],
    kind: GrabberKindFilter,
    query: &str,
) -> Vec<GrabberResourceDto> {
    let q = query.trim().to_ascii_lowercase();
    resources
        .iter()
        .filter(|r| matches_kind_filter(r, kind))
        .filter(|r| {
            if q.is_empty() {
                return true;
            }
            r.filename.to_ascii_lowercase().contains(&q)
                || r.relative_path.to_ascii_lowercase().contains(&q)
                || r.url.to_ascii_lowercase().contains(&q)
                || r.resource_kind.to_ascii_lowercase().contains(&q)
                || r.mime
                    .as_deref()
                    .is_some_and(|m| m.to_ascii_lowercase().contains(&q))
        })
        .cloned()
        .collect()
}

pub fn sort_resources(resources: &mut [GrabberResourceDto], col: FlatSortColumn, asc: bool) {
    resources.sort_by(|a, b| {
        let ord = match col {
            FlatSortColumn::Filename => a
                .filename
                .to_ascii_lowercase()
                .cmp(&b.filename.to_ascii_lowercase()),
            FlatSortColumn::Kind => a.resource_kind.cmp(&b.resource_kind),
            FlatSortColumn::Size => a.size_bytes.unwrap_or(0).cmp(&b.size_bytes.unwrap_or(0)),
            FlatSortColumn::Depth => a.depth.cmp(&b.depth),
            FlatSortColumn::Path => a
                .relative_path
                .to_ascii_lowercase()
                .cmp(&b.relative_path.to_ascii_lowercase()),
        };
        let ord = ord.then_with(|| a.url.cmp(&b.url));
        if asc {
            ord
        } else {
            ord.reverse()
        }
    });
}

/// Build a nested folder tree from `GrabberResourceDto::relative_path`.
pub fn build_directory_tree(resources: &[GrabberResourceDto]) -> FolderTreeNode {
    let mut root = FolderTreeNode {
        path: String::new(),
        name: "/".to_string(),
        subfolders: BTreeMap::new(),
        files: Vec::new(),
    };

    for res in resources {
        let clean = res.relative_path.replace('\\', "/");
        let segments: Vec<&str> = clean
            .split('/')
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != ".")
            .collect();

        let dir_parts = if segments.len() > 1 {
            &segments[..segments.len() - 1]
        } else {
            &[][..]
        };

        let mut cur = &mut root;
        let mut prefix = String::new();
        for seg in dir_parts {
            if !prefix.is_empty() {
                prefix.push('/');
            }
            prefix.push_str(seg);
            let next_path = prefix.clone();
            cur = cur
                .subfolders
                .entry((*seg).to_string())
                .or_insert_with(|| FolderTreeNode {
                    path: next_path,
                    name: (*seg).to_string(),
                    subfolders: BTreeMap::new(),
                    files: Vec::new(),
                });
        }
        cur.files.push(res.clone());
    }

    sort_tree_files(&mut root);
    root
}

fn sort_tree_files(node: &mut FolderTreeNode) {
    node.files.sort_by(|a, b| {
        a.filename
            .to_ascii_lowercase()
            .cmp(&b.filename.to_ascii_lowercase())
            .then_with(|| a.url.cmp(&b.url))
    });
    for sub in node.subfolders.values_mut() {
        sort_tree_files(sub);
    }
}

pub fn collect_subtree_urls(node: &FolderTreeNode) -> Vec<String> {
    let mut urls = Vec::new();
    collect_urls_rec(node, &mut urls);
    urls
}

fn collect_urls_rec(node: &FolderTreeNode, out: &mut Vec<String>) {
    for f in &node.files {
        out.push(f.url.clone());
    }
    for sub in node.subfolders.values() {
        collect_urls_rec(sub, out);
    }
}

pub fn folder_check_state(node: &FolderTreeNode, selected: &HashSet<String>) -> FolderCheckState {
    let urls = collect_subtree_urls(node);
    if urls.is_empty() {
        return FolderCheckState::Unchecked;
    }
    let count = urls.iter().filter(|u| selected.contains(*u)).count();
    if count == 0 {
        FolderCheckState::Unchecked
    } else if count == urls.len() {
        FolderCheckState::Checked
    } else {
        FolderCheckState::Partial
    }
}

pub fn toggle_folder_selection(node: &FolderTreeNode, selected: &mut HashSet<String>) {
    let urls = collect_subtree_urls(node);
    if folder_check_state(node, selected) == FolderCheckState::Checked {
        for u in urls {
            selected.remove(&u);
        }
    } else {
        for u in urls {
            selected.insert(u);
        }
    }
}

pub fn is_image_resource(res: &GrabberResourceDto) -> bool {
    if res.resource_kind == "image" {
        return true;
    }
    if res
        .mime
        .as_deref()
        .is_some_and(|m| m.to_ascii_lowercase().starts_with("image/"))
    {
        return true;
    }
    let lower = res.filename.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".avif", ".bmp", ".ico"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

pub fn should_show_finalize_mirror(project: &GrabberProjectStatusDto) -> bool {
    project.config.layout_mode == GrabberLayoutMode::MirrorDirectory
        && project.config.rewrite_links_for_offline
        && !project.config.project_id.trim().is_empty()
}

pub fn has_active_schedule(schedule: &Option<QueueScheduleDto>) -> bool {
    schedule.as_ref().is_some_and(|s| {
        s.start_enabled || s.stop_enabled || s.start_on_startup || s.one_time_date.is_some()
    })
}

pub fn size_bytes_to_input_and_unit(bytes: Option<u64>) -> (String, &'static str) {
    const MIB: u64 = 1024 * 1024;
    const KIB: u64 = 1024;
    match bytes {
        None | Some(0) => (String::new(), "KB"),
        Some(b) if b >= MIB && b % MIB == 0 => ((b / MIB).to_string(), "MB"),
        Some(b) => ((b.div_ceil(KIB)).to_string(), "KB"),
    }
}

pub fn parse_size_input_to_bytes(raw: &str, unit: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let val = trimmed.parse::<u64>().ok()?;
    if val == 0 {
        return None;
    }
    let mult = if unit.eq_ignore_ascii_case("MB") {
        1024 * 1024
    } else {
        1024
    };
    val.checked_mul(mult)
}
