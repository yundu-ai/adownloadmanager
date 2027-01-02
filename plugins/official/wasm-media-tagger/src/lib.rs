use serde::Deserialize;

wit_bindgen::generate!({
    path: "wit/world.wit",
    world: "plugin",
});

#[derive(Deserialize, Default)]
struct TaggerSettings {
    #[serde(default = "default_true")]
    enable_faststart: bool,
    #[serde(default)]
    write_source_comment: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Deserialize)]
struct AfterDownloadRequest {
    output_path: String,
    #[serde(default)]
    source_url: Option<String>,
}

struct MediaTaggerPlugin;

impl exports::adm::plugin::hooks::Guest for MediaTaggerPlugin {
    fn on_capture_enrich(_request_json: String) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn on_resolve_url(_request_json: String) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn before_download(_request_json: String) -> Result<Option<String>, String> {
        Ok(None)
    }

    fn after_download(request_json: String) -> Result<Option<String>, String> {
        let req: AfterDownloadRequest =
            serde_json::from_str(&request_json).map_err(|e| format!("invalid hook payload: {e}"))?;
        if !req.output_path.to_ascii_lowercase().ends_with(".mp4") {
            return Ok(None);
        }
        let settings: TaggerSettings =
            serde_json::from_str(&adm::plugin::host::get_settings_json()).unwrap_or_default();
        if !settings.enable_faststart && !settings.write_source_comment {
            return Ok(None);
        }

        let tmp_output = format!("{}.faststart.mp4", req.output_path);
        let mut args = vec![
            "-y".to_string(),
            "-i".to_string(),
            req.output_path.clone(),
            "-c".to_string(),
            "copy".to_string(),
        ];
        if settings.enable_faststart {
            args.push("-movflags".to_string());
            args.push("+faststart".to_string());
        }
        if settings.write_source_comment {
            if let Some(src) = req.source_url.as_deref().filter(|s| !s.trim().is_empty()) {
                args.push("-metadata".to_string());
                args.push(format!("comment={src}"));
            }
        }
        args.push(tmp_output.clone());

        let res = adm::plugin::host::run_process("ffmpeg", &args)?;
        if res.exit_code != 0 {
            adm::plugin::host::log("warn", &format!("ffmpeg tagger exited with {}", res.exit_code));
            return Ok(None);
        }
        adm::plugin::host::log("info", &format!("tagged MP4 faststart output at {tmp_output}"));
        Ok(Some(serde_json::json!({ "tagged_path": tmp_output }).to_string()))
    }
}

export!(MediaTaggerPlugin);
