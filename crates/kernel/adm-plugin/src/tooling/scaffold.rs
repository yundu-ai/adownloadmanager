use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use adm_ipc::{PluginCapability, PluginRuntimeKind};
use serde_json::{json, Value};

use crate::manifest::is_valid_plugin_id;
use crate::{PluginError, Result};

const TPL_DECL_MANIFEST: &str =
    include_str!("../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/declarative/manifest.json");
const TPL_TS_MANIFEST: &str =
    include_str!("../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/ts/manifest.json");
const TPL_TS_ENTRY: &str =
    include_str!("../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/ts/plugin.ts");
const TPL_TS_DTS: &str = include_str!("../../../../../schemas/plugin/adm-plugin.d.ts");
const TPL_JS_MANIFEST: &str =
    include_str!("../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/js/manifest.json");
const TPL_JS_ENTRY: &str =
    include_str!("../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/js/plugin.js");
const TPL_WASM_MANIFEST: &str =
    include_str!("../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-rust/manifest.json");
const TPL_WASM_CARGO: &str =
    include_str!("../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-rust/Cargo.toml");
const TPL_WASM_LIB_RS: &str =
    include_str!("../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-rust/src/lib.rs");
const TPL_WASM_WIT: &str =
    include_str!("../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-rust/wit/world.wit");

const TPL_SIDECAR_MANIFEST: &str = include_str!(
    "../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/sidecar/manifest.json"
);
const TPL_SIDECAR_PY: &str = include_str!(
    "../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/sidecar/plugin.py"
);
const TPL_WASM_C_MANIFEST: &str = include_str!(
    "../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-c/manifest.json"
);
const TPL_WASM_C_CMAKE: &str = include_str!(
    "../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-c/CMakeLists.txt"
);
const TPL_WASM_C_SRC: &str = include_str!(
    "../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-c/plugin.c"
);
const TPL_WASM_CPP_MANIFEST: &str = include_str!(
    "../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-cpp/manifest.json"
);
const TPL_WASM_CPP_CMAKE: &str = include_str!(
    "../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-cpp/CMakeLists.txt"
);
const TPL_WASM_CPP_SRC: &str = include_str!(
    "../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-cpp/plugin.cpp"
);
const TPL_WASM_GO_MANIFEST: &str = include_str!(
    "../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-go/manifest.json"
);
const TPL_WASM_GO_MOD: &str = include_str!(
    "../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-go/go.mod"
);
const TPL_WASM_GO_MAIN: &str = include_str!(
    "../../../../../plugins/adm-plugin-authoring/skills/adm-plugin-authoring/assets/templates/wasm-go/main.go"
);
const TPL_WASM_WIT_V2: &str = include_str!("../../../../../wit/adm-plugin/v0.2/world.wit");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaffoldLanguage {
    Declarative,
    Ts,
    Js,
    Rust,
    C,
    Cpp,
    Go,
    Sidecar,
}

impl ScaffoldLanguage {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "declarative" | "json" => Ok(Self::Declarative),
            "ts" | "typescript" => Ok(Self::Ts),
            "js" | "javascript" => Ok(Self::Js),
            "rs" | "rust" | "wasm" | "wasm-rust" => Ok(Self::Rust),
            "c" | "wasm-c" => Ok(Self::C),
            "cpp" | "c++" | "cxx" | "wasm-cpp" => Ok(Self::Cpp),
            "go" | "tinygo" | "wasm-go" => Ok(Self::Go),
            "sidecar" | "python" | "py" => Ok(Self::Sidecar),
            other => Err(PluginError::InvalidPackage(format!(
                "Unsupported plugin language '{other}'. Expected: declarative, ts, js, rust, c, cpp, go, sidecar"
            ))),
        }
    }

    pub fn runtime_kind(self) -> PluginRuntimeKind {
        match self {
            Self::Declarative => PluginRuntimeKind::Declarative,
            Self::Ts => PluginRuntimeKind::Ts,
            Self::Js => PluginRuntimeKind::Js,
            Self::Rust | Self::C | Self::Cpp | Self::Go => PluginRuntimeKind::Wasm,
            Self::Sidecar => PluginRuntimeKind::Sidecar,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ScaffoldOptions {
    pub plugin_id: String,
    pub name: String,
    pub runtime: PluginRuntimeKind,
    pub language: Option<ScaffoldLanguage>,
    pub hosts: Vec<String>,
    pub capabilities: Vec<PluginCapability>,
    pub out_dir: PathBuf,
    pub description: Option<String>,
    pub author: Option<String>,
    pub force: bool,
}

#[derive(Debug, Clone)]
pub struct ScaffoldResult {
    pub target_dir: PathBuf,
    pub files_created: Vec<PathBuf>,
    pub wasm_lib_name: Option<String>,
}

/// Generate a validated ADM plugin starter directory from bundled official templates.
pub fn scaffold_plugin(opts: &ScaffoldOptions) -> Result<ScaffoldResult> {
    let plugin_id = opts.plugin_id.trim();
    let name = opts.name.trim();
    let hosts = dedup_non_empty(&opts.hosts);
    let capabilities = dedup_capabilities(&opts.capabilities);

    validate_scaffold_inputs(
        plugin_id,
        name,
        &hosts,
        &capabilities,
        opts.description.as_deref(),
        opts.author.as_deref(),
    )?;

    let target_dir = opts.out_dir.join(plugin_id);
    if target_dir.exists() {
        if !opts.force {
            return Err(PluginError::InvalidPackage(format!(
                "Target directory already exists: {} (pass --force to overwrite)",
                target_dir.display()
            )));
        }
        fs::remove_dir_all(&target_dir)?;
    }
    fs::create_dir_all(&target_dir)?;

    let mut files_created = Vec::new();
    let mut wasm_lib_name = None;

    let effective_lang = opts.language.unwrap_or(match opts.runtime {
        PluginRuntimeKind::Declarative => ScaffoldLanguage::Declarative,
        PluginRuntimeKind::Ts => ScaffoldLanguage::Ts,
        PluginRuntimeKind::Js => ScaffoldLanguage::Js,
        PluginRuntimeKind::Wasm => ScaffoldLanguage::Rust,
        PluginRuntimeKind::Sidecar => ScaffoldLanguage::Sidecar,
    });

    let raw_manifest = match effective_lang {
        ScaffoldLanguage::Declarative => TPL_DECL_MANIFEST,
        ScaffoldLanguage::Ts => {
            let mut ts_src = TPL_TS_ENTRY.to_string();
            append_optional_ts_stubs(&mut ts_src, &capabilities);
            write_relative(&target_dir, "plugin.ts", &ts_src, &mut files_created)?;
            write_relative(&target_dir, "adm-plugin.d.ts", TPL_TS_DTS, &mut files_created)?;
            TPL_TS_MANIFEST
        }
        ScaffoldLanguage::Js => {
            let mut js_src = TPL_JS_ENTRY.to_string();
            append_optional_js_stubs(&mut js_src, &capabilities);
            write_relative(&target_dir, "plugin.js", &js_src, &mut files_created)?;
            TPL_JS_MANIFEST
        }
        ScaffoldLanguage::Rust => {
            let crate_name = plugin_id.replace('.', "-");
            let lib_name = crate_name.replace('-', "_");
            let cargo = TPL_WASM_CARGO.replacen(
                r#"name = "community-example-wasm""#,
                &format!(r#"name = "{crate_name}""#),
                1,
            );
            write_relative(&target_dir, "Cargo.toml", &cargo, &mut files_created)?;
            write_relative(&target_dir, "src/lib.rs", TPL_WASM_LIB_RS, &mut files_created)?;
            write_relative(&target_dir, "wit/world.wit", TPL_WASM_WIT, &mut files_created)?;
            wasm_lib_name = Some(lib_name);
            TPL_WASM_MANIFEST
        }
        ScaffoldLanguage::C => {
            write_relative(&target_dir, "CMakeLists.txt", TPL_WASM_C_CMAKE, &mut files_created)?;
            write_relative(&target_dir, "plugin.c", TPL_WASM_C_SRC, &mut files_created)?;
            write_relative(&target_dir, "wit/world.wit", TPL_WASM_WIT_V2, &mut files_created)?;
            TPL_WASM_C_MANIFEST
        }
        ScaffoldLanguage::Cpp => {
            write_relative(&target_dir, "CMakeLists.txt", TPL_WASM_CPP_CMAKE, &mut files_created)?;
            write_relative(&target_dir, "plugin.cpp", TPL_WASM_CPP_SRC, &mut files_created)?;
            write_relative(&target_dir, "wit/world.wit", TPL_WASM_WIT_V2, &mut files_created)?;
            TPL_WASM_CPP_MANIFEST
        }
        ScaffoldLanguage::Go => {
            write_relative(&target_dir, "go.mod", TPL_WASM_GO_MOD, &mut files_created)?;
            write_relative(&target_dir, "main.go", TPL_WASM_GO_MAIN, &mut files_created)?;
            write_relative(&target_dir, "wit/world.wit", TPL_WASM_WIT_V2, &mut files_created)?;
            TPL_WASM_GO_MANIFEST
        }
        ScaffoldLanguage::Sidecar => {
            write_relative(&target_dir, "plugin.py", TPL_SIDECAR_PY, &mut files_created)?;
            TPL_SIDECAR_MANIFEST
        }
    };

    let manifest_json = render_manifest(
        raw_manifest,
        plugin_id,
        name,
        &hosts,
        &capabilities,
        opts.description.as_deref(),
        opts.author.as_deref(),
    )?;
    write_relative(&target_dir, "manifest.json", &manifest_json, &mut files_created)?;
    files_created.sort();

    Ok(ScaffoldResult {
        target_dir,
        files_created,
        wasm_lib_name,
    })
}

fn validate_scaffold_inputs(
    plugin_id: &str,
    name: &str,
    hosts: &[String],
    capabilities: &[PluginCapability],
    description: Option<&str>,
    author: Option<&str>,
) -> Result<()> {
    if !is_valid_plugin_id(plugin_id) {
        return Err(PluginError::InvalidPackage(format!(
            "Invalid --id '{plugin_id}'. Must be 3..128 chars matching ^[a-z][a-z0-9-]*(\\.[a-z0-9][a-z0-9-]*)+$ (e.g. community.my-site)."
        )));
    }
    if name.is_empty() || name.chars().count() > 120 {
        return Err(PluginError::InvalidPackage(
            "--name must be between 1 and 120 characters.".to_string(),
        ));
    }
    if hosts.is_empty() {
        return Err(PluginError::InvalidPackage(
            "--hosts must specify at least one non-empty domain pattern.".to_string(),
        ));
    }
    if capabilities.is_empty() {
        return Err(PluginError::InvalidPackage(
            "--capabilities must specify at least one capability.".to_string(),
        ));
    }
    if description.is_some_and(|d| d.chars().count() > 1000) {
        return Err(PluginError::InvalidPackage(
            "--description must be <= 1000 characters.".to_string(),
        ));
    }
    if author.is_some_and(|a| a.chars().count() > 160) {
        return Err(PluginError::InvalidPackage(
            "--author must be <= 160 characters.".to_string(),
        ));
    }
    Ok(())
}

fn render_manifest(
    raw_template: &str,
    plugin_id: &str,
    name: &str,
    hosts: &[String],
    capabilities: &[PluginCapability],
    description: Option<&str>,
    author: Option<&str>,
) -> Result<String> {
    let mut data: Value = serde_json::from_str(raw_template)?;
    let obj = data
        .as_object_mut()
        .ok_or_else(|| PluginError::InvalidPackage("Template manifest must be an object".into()))?;
    obj.insert("id".to_string(), json!(plugin_id));
    obj.insert("name".to_string(), json!(name));
    obj.insert("host_patterns".to_string(), json!(hosts));
    obj.insert("capabilities".to_string(), serde_json::to_value(capabilities)?);
    if let Some(desc) = description {
        obj.insert("description".to_string(), json!(desc));
    }
    if let Some(auth) = author {
        obj.insert("author".to_string(), json!(auth));
    }

    if capabilities.contains(&PluginCapability::Capture) {
        if let Some(capture) = obj.get_mut("capture").and_then(Value::as_object_mut) {
            capture.insert("host_patterns".to_string(), json!(hosts));
        }
    } else {
        obj.remove("capture");
    }

    let mut rendered = serde_json::to_string_pretty(&data)?;
    rendered.push('\n');
    Ok(rendered)
}

fn append_optional_js_stubs(src: &mut String, capabilities: &[PluginCapability]) {
    if capabilities.contains(&PluginCapability::ResolveUrl) {
        src.push_str(
            "\nfunction on_resolve_url(req) {\n\
             \x20\x20// Return { download_url, filename?, headers?, category?, subdirectory?, metadata? } or null.\n\
             \x20\x20return null;\n\
             }\n",
        );
    }
    if capabilities.contains(&PluginCapability::DownloadHooks) {
        src.push_str(
            "\nfunction before_download(req) {\n\
             \x20\x20// Return { filename?, headers_patch?, remove_headers?, category?, subdirectory? } or null.\n\
             \x20\x20return null;\n\
             }\n\n\
             function after_download(req) {\n\
             \x20\x20// Return { notes?, artifacts_created? } or null.\n\
             \x20\x20return null;\n\
             }\n",
        );
    }
}

fn append_optional_ts_stubs(src: &mut String, capabilities: &[PluginCapability]) {
    let mut extra_types: Vec<&str> = Vec::new();
    let mut extra_blocks = String::new();

    if capabilities.contains(&PluginCapability::ResolveUrl) {
        extra_types.extend(["ResolveUrlRequest", "ResolveUrlResponse"]);
        extra_blocks.push_str(
            "\nexport function on_resolve_url(_req: ResolveUrlRequest): ResolveUrlResponse | null {\n\
             \x20\x20// Return { download_url, filename?, headers?, category?, subdirectory?, metadata? } or null.\n\
             \x20\x20return null;\n\
             }\n",
        );
    }
    if capabilities.contains(&PluginCapability::DownloadHooks) {
        extra_types.extend([
            "BeforeDownloadRequest",
            "BeforeDownloadResponse",
            "AfterDownloadRequest",
            "AfterDownloadResponse",
        ]);
        extra_blocks.push_str(
            "\nexport function before_download(_req: BeforeDownloadRequest): BeforeDownloadResponse | null {\n\
             \x20\x20// Return { filename?, headers_patch?, remove_headers?, category?, subdirectory? } or null.\n\
             \x20\x20return null;\n\
             }\n\n\
             export function after_download(_req: AfterDownloadRequest): AfterDownloadResponse | null {\n\
             \x20\x20// Return { notes?, artifacts_created? } or null.\n\
             \x20\x20return null;\n\
             }\n",
        );
    }

    if !extra_types.is_empty() {
        let import_additions: String = extra_types.iter().map(|t| format!("  {t},\n")).collect();
        let needle = "  CaptureEnrichResponse,\n} from \"./adm-plugin\";";
        let replacement =
            format!("  CaptureEnrichResponse,\n{import_additions}}} from \"./adm-plugin\";");
        *src = src.replacen(needle, &replacement, 1);
    }
    src.push_str(&extra_blocks);
}

fn write_relative(
    root: &Path,
    rel: &str,
    content: &str,
    created: &mut Vec<PathBuf>,
) -> Result<()> {
    let full = root.join(rel);
    if let Some(parent) = full.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&full, content)?;
    created.push(PathBuf::from(rel));
    Ok(())
}

fn dedup_non_empty(items: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for raw in items {
        let cleaned = raw.trim();
        if !cleaned.is_empty() && seen.insert(cleaned.to_string()) {
            out.push(cleaned.to_string());
        }
    }
    out
}

fn dedup_capabilities(items: &[PluginCapability]) -> Vec<PluginCapability> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for &cap in items {
        if seen.insert(cap) {
            out.push(cap);
        }
    }
    out
}
