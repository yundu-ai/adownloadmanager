use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

wit_bindgen::generate!({
    path: "wit/world.wit",
    world: "plugin",
});

#[derive(Deserialize, Default)]
struct PluginSettings {
    #[serde(default)]
    filename_template: Option<String>,
    #[serde(default)]
    max_filename_length: Option<usize>,
}

#[derive(Deserialize)]
struct CaptureEnrichRequest {
    #[serde(default)]
    page_title: Option<String>,
    #[serde(default)]
    fields: BTreeMap<String, Option<String>>,
}

#[derive(Serialize)]
struct CaptureEnrichResponse {
    filename: String,
    title: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tags: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    metadata: BTreeMap<String, String>,
}

fn sanitize_segment(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_space = true;
    for ch in raw.chars() {
        let forbidden = matches!(
            ch,
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1f'
        );
        if forbidden || ch.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out.trim_matches(|c: char| c == '.' || c.is_whitespace())
        .to_string()
}

fn truncate_chars(text: &str, max_len: usize) -> String {
    let truncated: String = text.chars().take(max_len).collect();
    truncated
        .trim_end_matches(|c: char| matches!(c, '.' | '-' | '_') || c.is_whitespace())
        .to_string()
}

struct AdmPlugin;

impl exports::adm::plugin::hooks::Guest for AdmPlugin {
    fn on_capture_enrich(request_json: String) -> Result<Option<String>, String> {
        let req: CaptureEnrichRequest =
            serde_json::from_str(&request_json).map_err(|e| format!("invalid request JSON: {e}"))?;
        let settings: PluginSettings =
            serde_json::from_str(&adm::plugin::host::get_settings_json()).unwrap_or_default();

        let template = settings
            .filename_template
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("{author} - {title}");
        let max_len = settings.max_filename_length.unwrap_or(120).clamp(24, 200);

        let field = |key: &str| -> String {
            req.fields
                .get(key)
                .and_then(|v| v.as_deref())
                .map(sanitize_segment)
                .unwrap_or_default()
        };

        let author = field("author");
        let title = field("title");
        let video_id = field("video_id");

        let mut stem = if !author.is_empty() && !title.is_empty() {
            sanitize_segment(
                &template
                    .replace("{author}", &author)
                    .replace("{title}", &title)
                    .replace("{video_id}", &video_id),
            )
        } else if !title.is_empty() {
            title
        } else if !author.is_empty() && !video_id.is_empty() {
            sanitize_segment(&format!("{author} - {video_id}"))
        } else if let Some(page_title) = req.page_title.as_deref() {
            sanitize_segment(page_title)
        } else {
            String::new()
        };

        stem = truncate_chars(&stem, max_len);
        if stem.is_empty() {
            return Ok(None);
        }

        let mut metadata = BTreeMap::new();
        if !author.is_empty() {
            metadata.insert("author".to_string(), author.clone());
        }
        if !video_id.is_empty() {
            metadata.insert("video_id".to_string(), video_id);
        }
        let tags = if author.is_empty() {
            Vec::new()
        } else {
            vec![author]
        };

        let resp = CaptureEnrichResponse {
            filename: format!("{stem}.mp4"),
            title: stem,
            tags,
            metadata,
        };
        serde_json::to_string(&resp)
            .map(Some)
            .map_err(|e| format!("failed to serialize response: {e}"))
    }

    fn on_resolve_url(_request_json: String) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn before_download(_request_json: String) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn after_download(_request_json: String) -> Result<Option<String>, String> {
        Ok(None)
    }
}

export!(AdmPlugin);
