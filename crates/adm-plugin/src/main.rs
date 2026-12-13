use std::path::PathBuf;
use std::process::ExitCode;

use adm_ipc::{PluginCapability, PluginRuntimeKind};
use adm_plugin::tooling::scaffold::{scaffold_plugin, ScaffoldOptions};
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
        /// Plugin runtime: declarative, ts, js, or wasm.
        #[arg(long, value_enum)]
        runtime: RuntimeArg,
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
}

#[derive(Clone, Copy, ValueEnum)]
enum RuntimeArg {
    Declarative,
    Ts,
    Js,
    Wasm,
}

impl From<RuntimeArg> for PluginRuntimeKind {
    fn from(value: RuntimeArg) -> Self {
        match value {
            RuntimeArg::Declarative => Self::Declarative,
            RuntimeArg::Ts => Self::Ts,
            RuntimeArg::Js => Self::Js,
            RuntimeArg::Wasm => Self::Wasm,
        }
    }
}

fn runtime_label(rt: PluginRuntimeKind) -> &'static str {
    match rt {
        PluginRuntimeKind::Declarative => "declarative",
        PluginRuntimeKind::Js => "js",
        PluginRuntimeKind::Ts => "ts",
        PluginRuntimeKind::Wasm => "wasm",
    }
}

fn capability_label(cap: PluginCapability) -> &'static str {
    match cap {
        PluginCapability::Capture => "capture",
        PluginCapability::ResolveUrl => "resolve_url",
        PluginCapability::DownloadHooks => "download_hooks",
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
            "publish" => PluginCapability::Publish,
            "ui" => PluginCapability::Ui,
            other => {
                return Err(format!(
                    "Unsupported capability '{other}'. Allowed: capture, resolve_url, download_hooks, publish, ui."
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
            let rt: PluginRuntimeKind = runtime.into();
            let opts = ScaffoldOptions {
                plugin_id: id.clone(),
                name,
                runtime: rt,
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
    }
}
