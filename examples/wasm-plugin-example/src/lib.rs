use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

wit_bindgen::generate!({
    path: "../../wit/adm-plugin/world.wit",
    world: "plugin",
});

use adm::plugin::host;
use exports::adm::plugin::hooks::Guest;

struct ExampleWasmPlugin;

#[derive(Deserialize)]
struct CaptureEnrichRequest {
    #[serde(default)]
    page_title: Option<String>,
    #[serde(default)]
    fields: BTreeMap<String, Option<String>>,
}

#[derive(Serialize)]
struct CaptureEnrichResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    filename: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tags: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    metadata: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct ResolveUrlRequest {
    url: String,
    #[serde(default)]
    headers: HashMap<String, String>,
}

#[derive(Deserialize, Serialize)]
struct ResolveUrlResponse {
    download_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    filename: Option<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    headers: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    subdirectory: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    metadata: BTreeMap<String, String>,
}

#[derive(Deserialize)]
struct BeforeDownloadRequest {
    filename: String,
}

#[derive(Serialize)]
struct BeforeDownloadResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    filename: Option<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    headers_patch: HashMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    remove_headers: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    category: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    subdirectory: Option<String>,
}

#[derive(Deserialize)]
struct AfterDownloadRequest {
    task_id: String,
    url: String,
    filename: String,
    output_path: String,
}

#[derive(Serialize)]
struct AfterDownloadResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    notes: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    artifacts_created: Vec<String>,
}

fn read_settings() -> Map<String, Value> {
    let raw = host::get_settings_json();
    serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn setting_str(settings: &Map<String, Value>, key: &str) -> Option<String> {
    settings
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn setting_bool(settings: &Map<String, Value>, key: &str, default: bool) -> bool {
    settings
        .get(key)
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

fn setting_string_list(settings: &Map<String, Value>, key: &str) -> Vec<String> {
    settings
        .get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

impl Guest for ExampleWasmPlugin {
    fn on_capture_enrich(request_json: String) -> Result<Option<String>, String> {
        let settings = read_settings();
        host::log("info", "wasm example on_capture_enrich invoked");

        let req: CaptureEnrichRequest =
            serde_json::from_str(&request_json).map_err(|e| format!("invalid request JSON: {e}"))?;

        let field = |k: &str| {
            req.fields
                .get(k)
                .and_then(|v| v.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };

        if field("trigger_infinite_loop") == Some("1") {
            let mut acc: u64 = 0;
            loop {
                acc = acc.wrapping_add(1);
                std::hint::black_box(acc);
            }
        }

        if field("trigger_invalid_schema") == Some("1") {
            return Ok(Some(r#"{"filename":12345}"#.to_string()));
        }

        if field("abstain") == Some("1") {
            return Ok(None);
        }

        let prefix = setting_str(&settings, "filename_prefix").unwrap_or_default();
        let title = field("title")
            .or_else(|| field("description"))
            .or_else(|| {
                req.page_title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("untitled");

        let stem = format!("{prefix}{title}");
        let filename = if stem.ends_with(".mp4") {
            stem.clone()
        } else {
            format!("{stem}.mp4")
        };

        let mut tags = vec!["wasm-wit".to_string()];
        if let Some(extra_tag) = setting_str(&settings, "extra_tag") {
            tags.push(extra_tag);
        }

        let mut metadata = BTreeMap::new();
        metadata.insert("runtime".to_string(), "wasm".to_string());

        let resp = CaptureEnrichResponse {
            filename: Some(filename),
            title: Some(stem),
            tags,
            metadata,
        };
        serde_json::to_string(&resp)
            .map(Some)
            .map_err(|e| format!("serialize failed: {e}"))
    }

    fn on_resolve_url(request_json: String) -> Result<Option<String>, String> {
        let settings = read_settings();
        host::log("info", "wasm example on_resolve_url invoked");

        let req: ResolveUrlRequest =
            serde_json::from_str(&request_json).map_err(|e| format!("invalid request JSON: {e}"))?;

        let target_url = if let Some(override_url) = setting_str(&settings, "resolve_target_url") {
            override_url
        } else if req.url.ends_with("/meta")
            || req.url.contains("/redirect")
            || req.url.contains("/blocked")
            || req.url.ends_with(".json")
        {
            req.url.clone()
        } else {
            format!("{}/meta", req.url.trim_end_matches('/'))
        };

        let headers = req
            .headers
            .into_iter()
            .map(|(name, value)| host::HttpHeader { name, value })
            .collect();

        let http_req = host::HttpRequest {
            method: "GET".to_string(),
            url: target_url,
            headers,
            body: None,
            timeout_ms: Some(5_000),
        };

        let resp = host::http_request_call(&http_req)?;
        if resp.status < 200 || resp.status >= 300 {
            return Err(format!("upstream HTTP status {}", resp.status));
        }

        let mut resolved: ResolveUrlResponse = serde_json::from_str(&resp.body)
            .map_err(|e| format!("upstream returned invalid JSON: {e}"))?;
        resolved
            .metadata
            .entry("runtime".to_string())
            .or_insert_with(|| "wasm".to_string());

        serde_json::to_string(&resolved)
            .map(Some)
            .map_err(|e| format!("serialize failed: {e}"))
    }

    fn before_download(request_json: String) -> Result<Option<String>, String> {
        let settings = read_settings();
        host::log("info", "wasm example before_download invoked");

        let req: BeforeDownloadRequest =
            serde_json::from_str(&request_json).map_err(|e| format!("invalid request JSON: {e}"))?;

        let mut headers_patch = HashMap::new();
        let header_val = setting_str(&settings, "custom_header_value")
            .unwrap_or_else(|| "ok".to_string());
        headers_patch.insert("X-ADM-Wasm-Plugin".to_string(), header_val);

        let filename = setting_str(&settings, "filename_prefix")
            .map(|prefix| format!("{prefix}{}", req.filename));

        let resp = BeforeDownloadResponse {
            filename,
            headers_patch,
            remove_headers: setting_string_list(&settings, "remove_headers"),
            category: setting_str(&settings, "category"),
            subdirectory: setting_str(&settings, "subdirectory"),
        };
        serde_json::to_string(&resp)
            .map(Some)
            .map_err(|e| format!("serialize failed: {e}"))
    }

    fn after_download(request_json: String) -> Result<Option<String>, String> {
        let settings = read_settings();
        host::log("info", "wasm example after_download invoked");

        if setting_bool(&settings, "trigger_error", false) {
            return Err("wasm example intentional after_download failure".to_string());
        }

        let req: AfterDownloadRequest =
            serde_json::from_str(&request_json).map_err(|e| format!("invalid request JSON: {e}"))?;

        if let Some(read_path) = setting_str(&settings, "fs_read_path") {
            let _ = host::fs_read_text(&read_path)?;
        }

        if let Some(write_path) = setting_str(&settings, "fs_write_path") {
            host::fs_write_text(&write_path, "security-probe")?;
        }

        let mut artifacts_created = Vec::new();
        let meta_payload = serde_json::json!({
            "task_id": req.task_id,
            "url": req.url,
            "filename": req.filename,
            "output_path": req.output_path,
            "runtime": "wasm"
        });
        let meta_text = serde_json::to_string_pretty(&meta_payload)
            .map_err(|e| format!("meta serialize failed: {e}"))?;

        if setting_bool(&settings, "write_artifact_sidecar", true) {
            let sidecar_path = format!("{}.meta.json", req.output_path);
            host::fs_write_text(&sidecar_path, &meta_text)?;
            artifacts_created.push(sidecar_path);
        }

        if let Some(rel_data_file) = setting_str(&settings, "plugin_data_file") {
            host::fs_write_text(&rel_data_file, &meta_text)?;
            artifacts_created.push(rel_data_file);
        }

        let mut notes = "wasm after_download ok".to_string();
        if let Some(program) = setting_str(&settings, "run_program") {
            let mut args = setting_string_list(&settings, "run_args");
            if args.is_empty() {
                args.push(req.output_path.clone());
            }
            let proc_res = host::run_process(&program, &args)?;
            notes = format!(
                "process {} exited {} stdout={}",
                program,
                proc_res.exit_code,
                proc_res.stdout.trim()
            );
        }

        let resp = AfterDownloadResponse {
            notes: Some(notes),
            artifacts_created,
        };
        serde_json::to_string(&resp)
            .map(Some)
            .map_err(|e| format!("serialize failed: {e}"))
    }
}

export!(ExampleWasmPlugin);
