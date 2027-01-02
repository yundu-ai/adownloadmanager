use std::path::PathBuf;
use std::process::ExitCode;

use adm_ipc::{PluginCapability, PluginRuntimeKind};
use adm_plugin::supply_chain::{pack_admpkg, verify_admpkg, PackOptions, VerifyLimits};
use adm_plugin::tooling::harness::run_plugin_fixture;
use adm_plugin::tooling::scaffold::{scaffold_plugin, ScaffoldLanguage, ScaffoldOptions};
use adm_plugin::tooling::validate::validate_plugin_dir;
use clap::{Parser, Subcommand, ValueEnum};

#[derive(Parser)]
#[command(
    name = "adm-plugin",
    about = "Native Rust CLI for scaffolding and validating ADM plugin packages"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Scaffold a valid ADM plugin directory from official templates.
    Init {
        /// Unique dot-separated plugin ID (e.g. community.bilibili).
        #[arg(long)]
        id: String,
        /// Human-readable plugin display name.
        #[arg(long)]
        name: String,
        /// Plugin runtime: declarative, ts, js, wasm, or sidecar.
        #[arg(long, value_enum)]
        runtime: Option<RuntimeArg>,
        /// Target language template: declarative, ts, js, rust, c, cpp, go, or sidecar.
        #[arg(long)]
        lang: Option<String>,
        /// Comma-separated host patterns (exact, *.domain.com, or *).
        #[arg(long, default_value = "example.com,*.example.com")]
        hosts: String,
        /// Parent output directory; creates <out>/<plugin-id>/.
        #[arg(long, default_value = ".")]
        out: PathBuf,
        /// Comma-separated capabilities (capture,resolve_url,download_hooks,publish,ui).
        #[arg(long, default_value = "capture")]
        capabilities: String,
        /// Optional plugin description.
        #[arg(long)]
        description: Option<String>,
        /// Optional author name.
        #[arg(long)]
        author: Option<String>,
        /// Overwrite target directory if it already exists.
        #[arg(long)]
        force: bool,
    },
    /// Validate an ADM plugin directory offline using Draft 2020-12 Schema, Oxc, and Wasmtime.
    Validate {
        /// Path to the plugin directory containing manifest.json.
        plugin_dir: PathBuf,
        /// Require compiled Wasm entry artifact even when Cargo.toml is present.
        #[arg(long)]
        strict: bool,
    },
    /// Replay a JSON fixture against a plugin hook using the isolated mock host harness.
    Test {
        /// Path to the plugin directory containing manifest.json.
        plugin_dir: PathBuf,
        /// Hook name (on_capture_enrich, on_resolve_url, before_download, after_download, can_handle_transfer, on_subtitle_fetch).
        #[arg(long)]
        hook: String,
        /// Path to JSON request fixture file.
        #[arg(long)]
        fixture: PathBuf,
    },
    /// Package a validated plugin directory into a deterministic `.admpkg` archive with SPDX SBOM.
    Pack {
        /// Path to the plugin directory.
        plugin_dir: PathBuf,
        /// Output `.admpkg` archive path.
        #[arg(long)]
        out: PathBuf,
    },
    /// Verify a `.admpkg` archive's integrity, SPDX SBOM, and package safety bounds.
    VerifyPkg {
        /// Path to the `.admpkg` archive.
        package_path: PathBuf,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum RuntimeArg {
    Declarative,
    Ts,
    Js,
    Wasm,
    Sidecar,
}

impl From<RuntimeArg> for PluginRuntimeKind {
    fn from(value: RuntimeArg) -> Self {
        match value {
            RuntimeArg::Declarative => Self::Declarative,
            RuntimeArg::Ts => Self::Ts,
            RuntimeArg::Js => Self::Js,
            RuntimeArg::Wasm => Self::Wasm,
            RuntimeArg::Sidecar => Self::Sidecar,
        }
    }
}

fn runtime_label(rt: PluginRuntimeKind) -> &'static str {
    match rt {
        PluginRuntimeKind::Declarative => "declarative",
        PluginRuntimeKind::Js => "js",
        PluginRuntimeKind::Ts => "ts",
        PluginRuntimeKind::Wasm => "wasm",
        PluginRuntimeKind::Sidecar => "sidecar",
    }
}

fn capability_label(cap: PluginCapability) -> &'static str {
    match cap {
        PluginCapability::Capture => "capture",
        PluginCapability::ResolveUrl => "resolve_url",
        PluginCapability::DownloadHooks => "download_hooks",
        PluginCapability::TransferExecutor => "transfer_executor",
        PluginCapability::SubtitleProvider => "subtitle_provider",
        PluginCapability::Publish => "publish",
        PluginCapability::Ui => "ui",
    }
}

fn parse_capabilities(raw: &str) -> Result<Vec<PluginCapability>, String> {
    let mut caps = Vec::new();
    for part in raw.split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let cap = match trimmed {
            "capture" => PluginCapability::Capture,
            "resolve_url" => PluginCapability::ResolveUrl,
            "download_hooks" => PluginCapability::DownloadHooks,
            "transfer_executor" => PluginCapability::TransferExecutor,
            "subtitle_provider" => PluginCapability::SubtitleProvider,
            "publish" => PluginCapability::Publish,
            "ui" => PluginCapability::Ui,
            other => {
                return Err(format!(
                    "Unsupported capability '{other}'. Allowed: capture, resolve_url, download_hooks, transfer_executor, subtitle_provider, publish, ui."
                ));
            }
        };
        caps.push(cap);
    }
    Ok(caps)
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match cli.command {
        Commands::Init {
            id,
            name,
            runtime,
            lang,
            hosts,
            out,
            capabilities,
            description,
            author,
            force,
        } => {
            let parsed_caps = match parse_capabilities(&capabilities) {
                Ok(c) => c,
                Err(msg) => {
                    eprintln!("Error: {msg}");
                    return ExitCode::FAILURE;
                }
            };
            let parsed_lang = match lang.as_deref() {
                Some(raw) => match ScaffoldLanguage::parse(raw) {
                    Ok(l) => Some(l),
                    Err(e) => {
                        eprintln!("Error: {e}");
                        return ExitCode::FAILURE;
                    }
                },
                None => None,
            };
            let rt: PluginRuntimeKind = match (parsed_lang, runtime) {
                (Some(l), _) => l.runtime_kind(),
                (None, Some(r)) => r.into(),
                (None, None) => PluginRuntimeKind::Ts,
            };
            let opts = ScaffoldOptions {
                plugin_id: id.clone(),
                name,
                runtime: rt,
                language: parsed_lang,
                hosts: hosts.split(',').map(|s| s.trim().to_string()).collect(),
                capabilities: parsed_caps,
                out_dir: out,
                description,
                author,
                force,
            };
            match scaffold_plugin(&opts) {
                Ok(res) => {
                    println!(
                        "Scaffolded ADM {} plugin '{}' at: {}",
                        runtime_label(rt),
                        id.trim(),
                        res.target_dir.display()
                    );
                    println!("Files created:");
                    for file in &res.files_created {
                        println!("  - {}", file.display());
                    }
                    println!("\nNext steps:");
                    match rt {
                        PluginRuntimeKind::Wasm => {
                            let lib = res.wasm_lib_name.as_deref().unwrap_or("plugin");
                            println!("  1. Edit manifest.json and src/lib.rs");
                            println!(
                                "  2. Build Wasm Component: cd {} && cargo build --target wasm32-wasip2 --release",
                                res.target_dir.display()
                            );
                            println!(
                                "  3. Stage entry artifact: cp target/wasm32-wasip2/release/{lib}.wasm plugin.wasm"
                            );
                            println!(
                                "  4. Validate: cargo run -p adm-plugin -- validate --strict {}",
                                res.target_dir.display()
                            );
                        }
                        PluginRuntimeKind::Sidecar => {
                            println!("  1. Customize manifest.json and your sidecar executable/script");
                            println!(
                                "  2. Validate: cargo run -p adm-plugin -- validate {}",
                                res.target_dir.display()
                            );
                        }
                        PluginRuntimeKind::Ts | PluginRuntimeKind::Js | PluginRuntimeKind::Declarative => {
                            let suffix = match rt {
                                PluginRuntimeKind::Ts => " and plugin.ts",
                                PluginRuntimeKind::Js => " and plugin.js",
                                _ => "",
                            };
                            println!("  1. Customize manifest.json{suffix}");
                            println!(
                                "  2. Validate: cargo run -p adm-plugin -- validate {}",
                                res.target_dir.display()
                            );
                            println!(
                                "  3. Install into <data_dir>/plugins/{}/ and click Reload Plugins in ADM Desktop",
                                id.trim()
                            );
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("Error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Commands::Validate { plugin_dir, strict } => {
            let report = validate_plugin_dir(&plugin_dir, strict);
            if !report.is_valid() {
                eprintln!(
                    "INVALID ADM plugin package: {} [adm-plugin Draft 2020-12 + Oxc + Wasmtime]",
                    report.plugin_dir.display()
                );
                for err in &report.errors {
                    eprintln!("  - {err}");
                }
                for warn in &report.warnings {
                    eprintln!("  [WARN] {warn}");
                }
                return ExitCode::FAILURE;
            }

            let pid = report.plugin_id.as_deref().unwrap_or("unknown");
            let ver = report.version.as_deref().unwrap_or("0.0.0");
            let rt = report.runtime.map(runtime_label).unwrap_or("unknown");
            let caps = report
                .capabilities
                .iter()
                .map(|c| capability_label(*c))
                .collect::<Vec<_>>()
                .join(", ");
            let perm_note = if report.sensitive_permissions.is_empty() {
                "none (auto-active)".to_string()
            } else {
                report.sensitive_permissions.join(", ")
            };

            println!("VALID ADM plugin package: {pid} v{ver} ({rt})");
            println!("  Validator : adm-plugin native Rust (Draft 2020-12 + Oxc + Wasmtime)");
            println!("  Path      : {}", report.plugin_dir.display());
            println!("  Caps      : {caps}");
            println!("  Sensitive : {perm_note}");
            for warn in &report.warnings {
                println!("  [WARN] {warn}");
            }
            ExitCode::SUCCESS
        }
        Commands::Test {
            plugin_dir,
            hook,
            fixture,
        } => match run_plugin_fixture(&plugin_dir, &hook, &fixture, None) {
            Ok(report) => {
                println!(
                    "HARNESS OK: plugin='{}' hook='{}'",
                    report.plugin_id, report.hook
                );
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report.output)
                        .unwrap_or_else(|_| report.output.to_string())
                );
                for diag in &report.diagnostics {
                    eprintln!("  [DIAG] {diag}");
                }
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("HARNESS FAILED: {err}");
                ExitCode::FAILURE
            }
        },
        Commands::Pack { plugin_dir, out } => {
            let report = validate_plugin_dir(&plugin_dir, false);
            if !report.is_valid() {
                eprintln!("Cannot pack invalid plugin:");
                for err in &report.errors {
                    eprintln!("  - {err}");
                }
                return ExitCode::FAILURE;
            }
            match pack_admpkg(&plugin_dir, &out, &PackOptions::default()) {
                Ok(pack) => {
                    println!(
                        "PACKED .admpkg: {} ({} files, sha256={})",
                        pack.output_path.display(),
                        pack.file_count,
                        pack.package_sha256
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("PACK FAILED: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        Commands::VerifyPkg { package_path } => {
            match verify_admpkg(&package_path, &VerifyLimits::default()) {
                Ok(rep) => {
                    println!(
                        "VERIFIED .admpkg: {} v{} ({} files, sha256={})",
                        rep.plugin_id, rep.version, rep.file_count, rep.package_sha256
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("VERIFY FAILED: {err}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}
