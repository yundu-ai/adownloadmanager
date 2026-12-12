#!/usr/bin/env python3
"""Offline validator for ADM plugin packages (Draft 2020-12 + stdlib fallback)."""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path
from typing import Any

SCRIPT_DIR = str(Path(__file__).resolve().parent)
if SCRIPT_DIR not in sys.path:
    sys.path.insert(0, SCRIPT_DIR)
sys.dont_write_bytecode = True

from stdlib_schema import ENTRY_RE, WIN_DRIVE_RE, validate_manifest_stdlib

MAX_PACKAGE_FILES = 256
MAX_PACKAGE_BYTES = 32 * 1024 * 1024


def find_repo_manifest_schema() -> Path | None:
    rel = Path("schemas") / "plugin" / "manifest.schema.json"
    seeds = [Path.cwd().resolve(), Path(__file__).resolve().parent]
    visited: set[Path] = set()
    for seed in seeds:
        for parent in (seed, *seed.parents):
            if parent in visited:
                continue
            visited.add(parent)
            candidate = parent / rel
            if candidate.is_file():
                return candidate
    return None


def validate_manifest_jsonschema(
    manifest: dict[str, Any], schema_path: Path, errors: list[str]
) -> str | None:
    try:
        from jsonschema import Draft202012Validator  # type: ignore[import-not-found]
        from jsonschema.exceptions import SchemaError  # type: ignore[import-not-found]
    except ImportError:
        return None

    schema_obj = json.loads(schema_path.read_text(encoding="utf-8"))
    validator = Draft202012Validator(schema_obj)
    for err in sorted(validator.iter_errors(manifest), key=lambda e: list(e.absolute_path)):
        loc = "/" + "/".join(str(p) for p in err.absolute_path) if err.absolute_path else "/"
        errors.append(f"{loc}: {err.message}")

    if "settings_schema" in manifest:
        settings_schema = manifest["settings_schema"]
        if not isinstance(settings_schema, dict):
            errors.append("/settings_schema: must be a JSON object")
        else:
            if settings_schema.get("type") not in (None, "object"):
                errors.append('/settings_schema/type: top-level type must be "object"')
            try:
                Draft202012Validator.check_schema(settings_schema)
                props = settings_schema.get("properties")
                if isinstance(props, dict):
                    defaults = {
                        k: v["default"]
                        for k, v in props.items()
                        if isinstance(v, dict) and "default" in v
                    }
                    if defaults:
                        s_validator = Draft202012Validator(settings_schema)
                        for serr in s_validator.iter_errors(defaults):
                            sloc = "/" + "/".join(str(p) for p in serr.absolute_path)
                            errors.append(f"/settings_schema defaults {sloc}: {serr.message}")
            except SchemaError as exc:
                errors.append(f"/settings_schema: invalid Draft 2020-12 schema: {exc.message}")

    return f"jsonschema Draft202012 ({schema_path})"


def validate_package_files_and_entry(
    plugin_dir: Path,
    manifest: dict[str, Any],
    strict: bool,
    errors: list[str],
    warnings: list[str],
) -> None:
    root = plugin_dir.resolve()
    has_cargo = (root / "Cargo.toml").is_file()
    file_count = 0
    total_bytes = 0

    for item in root.rglob("*"):
        rel = item.relative_to(root)
        if has_cargo and rel.parts and rel.parts[0] == "target":
            continue
        if item.is_symlink():
            errors.append(f"/{rel.as_posix()}: symlinks are forbidden inside ADM plugin packages")
            continue
        if item.is_file():
            file_count += 1
            total_bytes += item.stat().st_size

    if has_cargo and (root / "target").is_dir():
        warnings.append("Rust build directory 'target/' present; exclude it when packaging/zipping for ADM.")
    if file_count > MAX_PACKAGE_FILES:
        errors.append(f"package: file count {file_count} exceeds limit of {MAX_PACKAGE_FILES}")
    if total_bytes > MAX_PACKAGE_BYTES:
        errors.append(f"package: unpacked size {total_bytes} bytes exceeds 32 MiB limit")

    runtime = manifest.get("runtime")
    entry = manifest.get("entry")
    if runtime == "declarative":
        if entry:
            warnings.append(f"Declarative runtime ignores 'entry' ('{entry}').")
        return

    if not isinstance(entry, str) or not entry or "\\" in entry or WIN_DRIVE_RE.match(entry):
        return
    if not ENTRY_RE.match(entry):
        return

    entry_path = root / entry
    try:
        entry_path.resolve().relative_to(root)
    except (OSError, ValueError):
        errors.append(f"/entry: path '{entry}' escapes plugin directory")
        return

    if entry_path.is_symlink():
        errors.append(f"/entry: '{entry}' must not be a symlink")
        return

    if runtime == "js":
        if not entry_path.is_file():
            errors.append(f"/entry: JS entry file '{entry}' does not exist")
            return
        try:
            if not entry_path.read_text(encoding="utf-8").strip():
                warnings.append(f"JS entry '{entry}' is empty.")
        except UnicodeDecodeError as exc:
            errors.append(f"/entry: JS entry '{entry}' is not valid UTF-8: {exc}")
    elif runtime == "wasm":
        if not entry_path.is_file():
            if has_cargo and not strict:
                warnings.append(
                    f"Wasm entry '{entry}' is not compiled yet (Cargo.toml detected). "
                    "Run 'cargo build --target wasm32-wasip2 --release' and stage the .wasm binary "
                    "before installing into ADM (use --strict to fail on unbuilt Wasm)."
                )
            else:
                errors.append(f"/entry: Wasm entry file '{entry}' does not exist")
            return
        data = entry_path.read_bytes()
        if len(data) < 8 or data[:4] != b"\x00asm":
            errors.append(f"/entry: '{entry}' is not a valid WebAssembly binary (missing \\0asm magic)")
        elif data[4:8] == b"\x01\x00\x00\x00":
            errors.append(
                f"/entry: '{entry}' is a core Wasm module (version 1); ADM requires a WebAssembly "
                "Component Model binary (build with --target wasm32-wasip2)"
            )


def summarize_permissions(manifest: dict[str, Any]) -> list[str]:
    perms = manifest.get("permissions")
    if not isinstance(perms, dict):
        return []
    found: list[str] = []
    if isinstance(perms.get("network"), dict) and perms["network"].get("domains"):
        found.append(f"network({len(perms['network']['domains'])} domain(s))")
    fs = perms.get("fs")
    if isinstance(fs, dict) and (fs.get("plugin_data") or fs.get("download_artifacts")):
        found.append("fs")
    if isinstance(perms.get("process"), dict) and perms["process"].get("programs"):
        found.append(f"process({len(perms['process']['programs'])} program(s))")
    if isinstance(perms.get("publish"), dict) and perms["publish"].get("platforms"):
        found.append(f"publish({len(perms['publish']['platforms'])} platform(s))")
    return found


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Validate an ADM plugin package directory offline.")
    parser.add_argument("plugin_dir", help="Path to the plugin directory containing manifest.json.")
    parser.add_argument("--schema", default=None, help="Optional path to manifest.schema.json.")
    parser.add_argument(
        "--strict",
        action="store_true",
        help="Require compiled Wasm entry artifact even when Cargo.toml is present.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv if argv is not None else sys.argv[1:])
    plugin_dir = Path(args.plugin_dir).expanduser()
    if not plugin_dir.is_dir():
        print(f"ERROR: Plugin directory does not exist: {plugin_dir}", file=sys.stderr)
        return 1

    manifest_path = plugin_dir / "manifest.json"
    if not manifest_path.is_file() or manifest_path.is_symlink():
        print(f"ERROR: Missing regular file manifest.json in {plugin_dir}", file=sys.stderr)
        return 1

    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, UnicodeDecodeError, json.JSONDecodeError) as exc:
        print(f"ERROR: Failed to parse manifest.json: {exc}", file=sys.stderr)
        return 1

    if not isinstance(manifest, dict):
        print("ERROR: manifest.json root must be a JSON object", file=sys.stderr)
        return 1

    schema_path: Path | None = (
        Path(args.schema).expanduser().resolve() if args.schema else find_repo_manifest_schema()
    )
    if args.schema and (schema_path is None or not schema_path.is_file()):
        print(f"ERROR: Provided --schema file not found: {args.schema}", file=sys.stderr)
        return 1

    errors: list[str] = []
    warnings: list[str] = []

    engine_label: str | None = None
    if schema_path is not None:
        engine_label = validate_manifest_jsonschema(manifest, schema_path, errors)
    if engine_label is None:
        validate_manifest_stdlib(manifest, errors)
        engine_label = "stdlib Draft 2020-12 fallback"

    validate_package_files_and_entry(plugin_dir, manifest, args.strict, errors, warnings)

    if errors:
        print(f"INVALID ADM plugin package: {plugin_dir} [{engine_label}]", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        for warn in warnings:
            print(f"  [WARN] {warn}", file=sys.stderr)
        return 1

    sensitive = summarize_permissions(manifest)
    perm_note = ", ".join(sensitive) if sensitive else "none (auto-active)"
    print(f"VALID ADM plugin package: {manifest['id']} v{manifest['version']} ({manifest['runtime']})")
    print(f"  Validator : {engine_label}")
    print(f"  Path      : {plugin_dir.resolve()}")
    print(f"  Caps      : {', '.join(manifest.get('capabilities', []))}")
    print(f"  Sensitive : {perm_note}")
    for warn in warnings:
        print(f"  [WARN] {warn}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
