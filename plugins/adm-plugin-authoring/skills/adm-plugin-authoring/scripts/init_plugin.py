#!/usr/bin/env python3
"""Scaffold a valid ADM plugin directory (declarative, js, or wasm WIT)."""

from __future__ import annotations

import argparse
import json
import re
import shutil
import sys
from pathlib import Path
from typing import Any

PLUGIN_ID_RE = re.compile(r"^[a-z][a-z0-9-]*(\.[a-z0-9][a-z0-9-]*)+$")
VALID_RUNTIMES = ("declarative", "js", "wasm")
VALID_CAPABILITIES = ("capture", "resolve_url", "download_hooks", "publish", "ui")
TEMPLATE_MAP = {
    "declarative": "declarative",
    "js": "js",
    "wasm": "wasm-rust",
}


def parse_csv_unique(raw: str) -> list[str]:
    items: list[str] = []
    seen: set[str] = set()
    for part in raw.split(","):
        cleaned = part.strip()
        if cleaned and cleaned not in seen:
            seen.add(cleaned)
            items.append(cleaned)
    return items


def validate_inputs(
    plugin_id: str,
    name: str,
    runtime: str,
    hosts: list[str],
    capabilities: list[str],
    description: str | None,
    author: str | None,
) -> None:
    if not (3 <= len(plugin_id) <= 128) or not PLUGIN_ID_RE.match(plugin_id):
        raise ValueError(
            f"Invalid --id '{plugin_id}'. Must be 3..128 chars matching "
            "^[a-z][a-z0-9-]*(\\.[a-z0-9][a-z0-9-]*)+$ (e.g. community.my-site)."
        )
    if not (1 <= len(name) <= 120):
        raise ValueError("--name must be between 1 and 120 characters.")
    if runtime not in VALID_RUNTIMES:
        raise ValueError(f"--runtime must be one of: {', '.join(VALID_RUNTIMES)}.")
    if not hosts:
        raise ValueError("--hosts must specify at least one non-empty domain pattern.")
    if not capabilities:
        raise ValueError("--capabilities must specify at least one capability.")
    invalid_caps = [c for c in capabilities if c not in VALID_CAPABILITIES]
    if invalid_caps:
        raise ValueError(
            f"Unsupported capabilities: {', '.join(invalid_caps)}. "
            f"Allowed: {', '.join(VALID_CAPABILITIES)}."
        )
    if description is not None and len(description) > 1000:
        raise ValueError("--description must be <= 1000 characters.")
    if author is not None and len(author) > 160:
        raise ValueError("--author must be <= 160 characters.")


def append_optional_js_stubs(plugin_js: Path, capabilities: list[str]) -> None:
    extra_blocks: list[str] = []
    if "resolve_url" in capabilities:
        extra_blocks.append(
            "\nfunction on_resolve_url(req) {\n"
            "  // Return { download_url, filename?, headers?, category?, subdirectory?, metadata? } or null.\n"
            "  return null;\n"
            "}\n"
        )
    if "download_hooks" in capabilities:
        extra_blocks.append(
            "\nfunction before_download(req) {\n"
            "  // Return { filename?, headers_patch?, remove_headers?, category?, subdirectory? } or null.\n"
            "  return null;\n"
            "}\n\n"
            "function after_download(req) {\n"
            "  // Return { notes?, artifacts_created? } or null.\n"
            "  return null;\n"
            "}\n"
        )
    if extra_blocks:
        existing = plugin_js.read_text(encoding="utf-8")
        plugin_js.write_text(existing + "".join(extra_blocks), encoding="utf-8")


def render_manifest(
    manifest_path: Path,
    plugin_id: str,
    name: str,
    hosts: list[str],
    capabilities: list[str],
    description: str | None,
    author: str | None,
) -> None:
    data: dict[str, Any] = json.loads(manifest_path.read_text(encoding="utf-8"))
    data["id"] = plugin_id
    data["name"] = name
    data["host_patterns"] = hosts
    data["capabilities"] = capabilities
    if description is not None:
        data["description"] = description
    if author is not None:
        data["author"] = author

    if "capture" in data:
        if "capture" in capabilities:
            data["capture"]["host_patterns"] = list(hosts)
        else:
            del data["capture"]

    manifest_path.write_text(
        json.dumps(data, indent=2, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )


def render_wasm_cargo(cargo_path: Path, plugin_id: str) -> tuple[str, str]:
    crate_name = plugin_id.replace(".", "-")
    lib_name = crate_name.replace("-", "_")
    content = cargo_path.read_text(encoding="utf-8")
    updated = content.replace('name = "community-example-wasm"', f'name = "{crate_name}"', 1)
    cargo_path.write_text(updated, encoding="utf-8")
    return crate_name, lib_name


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Scaffold a valid ADM plugin directory from official templates."
    )
    parser.add_argument(
        "--id",
        required=True,
        dest="plugin_id",
        help="Unique dot-separated plugin ID (e.g. community.bilibili).",
    )
    parser.add_argument(
        "--name",
        required=True,
        help="Human-readable plugin display name.",
    )
    parser.add_argument(
        "--runtime",
        required=True,
        choices=VALID_RUNTIMES,
        help="Plugin runtime: declarative, js, or wasm.",
    )
    parser.add_argument(
        "--hosts",
        default="example.com,*.example.com",
        help="Comma-separated host patterns (exact, *.domain.com, or *).",
    )
    parser.add_argument(
        "--out",
        default=".",
        help="Parent output directory; creates <out>/<plugin-id>/ (default: current dir).",
    )
    parser.add_argument(
        "--capabilities",
        default="capture",
        help="Comma-separated capabilities (capture,resolve_url,download_hooks,publish,ui).",
    )
    parser.add_argument("--description", default=None, help="Optional plugin description.")
    parser.add_argument("--author", default=None, help="Optional author name.")
    parser.add_argument(
        "--force",
        action="store_true",
        help="Overwrite target directory if it already exists.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv if argv is not None else sys.argv[1:])
    plugin_id = args.plugin_id.strip()
    name = args.name.strip()
    hosts = parse_csv_unique(args.hosts)
    capabilities = parse_csv_unique(args.capabilities)

    try:
        validate_inputs(
            plugin_id=plugin_id,
            name=name,
            runtime=args.runtime,
            hosts=hosts,
            capabilities=capabilities,
            description=args.description,
            author=args.author,
        )
    except ValueError as exc:
        print(f"Error: {exc}", file=sys.stderr)
        return 1

    skill_root = Path(__file__).resolve().parent.parent
    template_dir = skill_root / "assets" / "templates" / TEMPLATE_MAP[args.runtime]
    if not template_dir.is_dir():
        print(f"Error: Template directory missing: {template_dir}", file=sys.stderr)
        return 1

    target_dir = Path(args.out).expanduser().resolve() / plugin_id
    if target_dir.exists():
        if not args.force:
            print(
                f"Error: Target directory already exists: {target_dir} (pass --force to overwrite)",
                file=sys.stderr,
            )
            return 1
        shutil.rmtree(target_dir)

    target_dir.parent.mkdir(parents=True, exist_ok=True)
    shutil.copytree(template_dir, target_dir)

    render_manifest(
        manifest_path=target_dir / "manifest.json",
        plugin_id=plugin_id,
        name=name,
        hosts=hosts,
        capabilities=capabilities,
        description=args.description,
        author=args.author,
    )

    wasm_lib_name = ""
    if args.runtime == "js":
        append_optional_js_stubs(target_dir / "plugin.js", capabilities)
    elif args.runtime == "wasm":
        _, wasm_lib_name = render_wasm_cargo(target_dir / "Cargo.toml", plugin_id)

    validator_script = skill_root / "scripts" / "validate_plugin.py"
    print(f"Scaffolded ADM {args.runtime} plugin '{plugin_id}' at: {target_dir}")
    print("Files created:")
    for path in sorted(p for p in target_dir.rglob("*") if p.is_file()):
        print(f"  - {path.relative_to(target_dir)}")
    print("\nNext steps:")
    if args.runtime == "wasm":
        print("  1. Edit manifest.json and src/lib.rs")
        print(f"  2. Build Wasm Component: cd {target_dir} && cargo build --target wasm32-wasip2 --release")
        print(f"  3. Stage entry artifact: cp target/wasm32-wasip2/release/{wasm_lib_name}.wasm plugin.wasm")
        print(f"  4. Validate: python3 {validator_script} --strict {target_dir}")
    else:
        print("  1. Customize manifest.json" + (" and plugin.js" if args.runtime == "js" else ""))
        print(f"  2. Validate: python3 {validator_script} {target_dir}")
        print(f"  3. Install into <data_dir>/plugins/{plugin_id}/ and click Reload Plugins in ADM Desktop")
    return 0


if __name__ == "__main__":
    sys.exit(main())
