"""Zero-dependency stdlib Draft 2020-12 fallback validator for ADM plugin manifests."""

from __future__ import annotations

import re
from typing import Any

PLUGIN_ID_RE = re.compile(r"^[a-z][a-z0-9-]*(\.[a-z0-9][a-z0-9-]*)+$")
SEMVER_RE = re.compile(r"^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$")
ENTRY_RE = re.compile(r"^(?!/)(?!.*\.\.).+$")
PROGRAM_RE = re.compile(r"^[A-Za-z0-9._-]+$")
WIN_DRIVE_RE = re.compile(r"^[A-Za-z]:")

ROOT_ALLOWED_KEYS = {
    "$schema",
    "schema_version",
    "id",
    "name",
    "version",
    "description",
    "author",
    "homepage",
    "runtime",
    "entry",
    "priority",
    "host_patterns",
    "capabilities",
    "permissions",
    "capture",
    "settings_schema",
}
REQUIRED_ROOT_KEYS = ("schema_version", "id", "name", "version", "runtime", "capabilities")
VALID_RUNTIMES = {"declarative", "js", "wasm"}
VALID_CAPABILITIES = {"capture", "resolve_url", "download_hooks", "publish", "ui"}
VALID_FIELD_KINDS = {"dom", "global", "response_json", "url_param", "url_regex", "meta"}
VALID_FIELD_SCOPES = {"active_media", "modal", "document"}
VALID_SUBTITLE_PROTOCOLS = {"generic", "youtube_timedtext", "bilibili_bcc"}
VALID_JSON_TYPES = {"string", "boolean", "integer", "number", "array", "object", "null"}


def is_strict_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def is_strict_number(value: Any) -> bool:
    return isinstance(value, (int, float)) and not isinstance(value, bool)


def check_string_array(
    value: Any,
    path: str,
    errors: list[str],
    *,
    min_items: int = 0,
    unique: bool = False,
    enum_values: set[str] | None = None,
    pattern: re.Pattern[str] | None = None,
) -> None:
    if not isinstance(value, list):
        errors.append(f"{path}: expected array of strings")
        return
    if len(value) < min_items:
        errors.append(f"{path}: must contain at least {min_items} item(s)")
    seen: set[str] = set()
    for idx, item in enumerate(value):
        item_path = f"{path}/{idx}"
        if not isinstance(item, str) or len(item) < 1:
            errors.append(f"{item_path}: expected non-empty string")
            continue
        if enum_values is not None and item not in enum_values:
            errors.append(f"{item_path}: '{item}' not in {sorted(enum_values)}")
        if pattern is not None and not pattern.match(item):
            errors.append(f"{item_path}: '{item}' does not match pattern {pattern.pattern}")
        if unique:
            if item in seen:
                errors.append(f"{item_path}: duplicate value '{item}'")
            seen.add(item)


def _check_single_array_perm(
    perms: dict[str, Any],
    section: str,
    field: str,
    errors: list[str],
    pattern: re.Pattern[str] | None = None,
) -> None:
    if section not in perms:
        return
    obj = perms[section]
    base = f"/permissions/{section}"
    if not isinstance(obj, dict):
        errors.append(f"{base}: expected object")
        return
    for key in obj:
        if key != field:
            errors.append(f"{base}/{key}: unexpected property")
    if field not in obj:
        errors.append(f"{base}: missing required property '{field}'")
    else:
        check_string_array(obj[field], f"{base}/{field}", errors, unique=True, pattern=pattern)


def validate_permissions_stdlib(perms: Any, errors: list[str]) -> None:
    if not isinstance(perms, dict):
        errors.append("/permissions: expected object")
        return
    for key in perms:
        if key not in {"network", "fs", "process", "publish"}:
            errors.append(f"/permissions/{key}: unexpected property")
    _check_single_array_perm(perms, "network", "domains", errors)
    _check_single_array_perm(perms, "process", "programs", errors, pattern=PROGRAM_RE)
    _check_single_array_perm(perms, "publish", "platforms", errors)
    if "fs" in perms:
        fs = perms["fs"]
        if not isinstance(fs, dict):
            errors.append("/permissions/fs: expected object")
        else:
            for key, val in fs.items():
                if key not in {"plugin_data", "download_artifacts"}:
                    errors.append(f"/permissions/fs/{key}: unexpected property")
                elif not isinstance(val, bool):
                    errors.append(f"/permissions/fs/{key}: expected boolean")


def validate_field_source_stdlib(src: Any, path: str, errors: list[str]) -> None:
    if not isinstance(src, dict):
        errors.append(f"{path}: expected object")
        return
    allowed = {
        "kind", "scope", "selectors", "attribute", "path", "url_decode", "parse_json",
        "url_patterns", "json_path", "match_key_path", "param", "regex", "group",
    }
    for key in src:
        if key not in allowed:
            errors.append(f"{path}/{key}: unexpected property")
    kind = src.get("kind")
    if not isinstance(kind, str) or kind not in VALID_FIELD_KINDS:
        errors.append(f"{path}/kind: required enum value in {sorted(VALID_FIELD_KINDS)}")
    if "scope" in src and (not isinstance(src["scope"], str) or src["scope"] not in VALID_FIELD_SCOPES):
        errors.append(f"{path}/scope: must be one of {sorted(VALID_FIELD_SCOPES)}")
    for arr_key in ("selectors", "url_patterns"):
        if arr_key in src:
            check_string_array(src[arr_key], f"{path}/{arr_key}", errors)
    for str_key in ("attribute", "path", "json_path", "match_key_path", "param", "regex"):
        if str_key in src and (not isinstance(src[str_key], str) or len(src[str_key]) < 1):
            errors.append(f"{path}/{str_key}: expected non-empty string")
    for bool_key in ("url_decode", "parse_json"):
        if bool_key in src and not isinstance(src[bool_key], bool):
            errors.append(f"{path}/{bool_key}: expected boolean")
    if "group" in src and (not is_strict_int(src["group"]) or src["group"] < 0):
        errors.append(f"{path}/group: expected integer >= 0")


def validate_capture_stdlib(capture: Any, errors: list[str]) -> None:
    if not isinstance(capture, dict):
        errors.append("/capture: expected object")
        return
    allowed = {
        "host_patterns", "title_selector", "active_media_scope", "fields",
        "response_url_patterns", "media_json_paths", "media_regexes",
        "subtitle_url_patterns", "subtitle_json_paths", "subtitle_regexes",
        "subtitle_protocol",
    }
    for key in capture:
        if key not in allowed:
            errors.append(f"/capture/{key}: unexpected property")
    for arr_key in (
        "host_patterns", "response_url_patterns", "media_json_paths", "media_regexes",
        "subtitle_url_patterns", "subtitle_json_paths", "subtitle_regexes",
    ):
        if arr_key in capture:
            check_string_array(capture[arr_key], f"/capture/{arr_key}", errors)
    if "title_selector" in capture and capture["title_selector"] is not None:
        if not isinstance(capture["title_selector"], str):
            errors.append("/capture/title_selector: expected string or null")
    if "active_media_scope" in capture:
        ams = capture["active_media_scope"]
        if not isinstance(ams, dict):
            errors.append("/capture/active_media_scope: expected object")
        else:
            for key in ams:
                if key not in {"container_selectors", "modal_selectors", "prefer_playing_video"}:
                    errors.append(f"/capture/active_media_scope/{key}: unexpected property")
            if "container_selectors" in ams:
                check_string_array(ams["container_selectors"], "/capture/active_media_scope/container_selectors", errors)
            if "modal_selectors" in ams:
                check_string_array(ams["modal_selectors"], "/capture/active_media_scope/modal_selectors", errors)
            if "prefer_playing_video" in ams and not isinstance(ams["prefer_playing_video"], bool):
                errors.append("/capture/active_media_scope/prefer_playing_video: expected boolean")
    if "fields" in capture:
        fields = capture["fields"]
        if not isinstance(fields, dict):
            errors.append("/capture/fields: expected object")
        else:
            for fname, sources in fields.items():
                if not isinstance(sources, list):
                    errors.append(f"/capture/fields/{fname}: expected array of field sources")
                    continue
                for idx, src in enumerate(sources):
                    validate_field_source_stdlib(src, f"/capture/fields/{fname}/{idx}", errors)
    if "subtitle_protocol" in capture:
        sp = capture["subtitle_protocol"]
        if not isinstance(sp, str) or sp not in VALID_SUBTITLE_PROTOCOLS:
            errors.append(f"/capture/subtitle_protocol: must be one of {sorted(VALID_SUBTITLE_PROTOCOLS)}")


def validate_settings_schema_stdlib(schema: Any, errors: list[str]) -> None:
    if not isinstance(schema, dict):
        errors.append("/settings_schema: must be a JSON object")
        return
    top_type = schema.get("type")
    if top_type is not None and top_type != "object":
        errors.append('/settings_schema/type: top-level type must be "object"')
    if "additionalProperties" in schema and not isinstance(schema["additionalProperties"], (bool, dict)):
        errors.append("/settings_schema/additionalProperties: expected boolean or object")
    if "properties" not in schema:
        return
    props = schema["properties"]
    if not isinstance(props, dict):
        errors.append("/settings_schema/properties: expected object")
        return
    for prop_name, prop_def in props.items():
        p_path = f"/settings_schema/properties/{prop_name}"
        if not isinstance(prop_def, dict):
            errors.append(f"{p_path}: expected schema object")
            continue
        ptype = prop_def.get("type")
        if ptype is not None:
            if isinstance(ptype, str):
                if ptype not in VALID_JSON_TYPES:
                    errors.append(f"{p_path}/type: invalid JSON Schema type '{ptype}'")
            elif isinstance(ptype, list):
                if not ptype or any(not isinstance(t, str) or t not in VALID_JSON_TYPES for t in ptype):
                    errors.append(f"{p_path}/type: invalid type array")
            else:
                errors.append(f"{p_path}/type: expected string or array of strings")
        if "default" in prop_def and isinstance(ptype, str):
            val = prop_def["default"]
            ok = (
                (ptype == "string" and isinstance(val, str))
                or (ptype == "boolean" and isinstance(val, bool))
                or (ptype == "integer" and is_strict_int(val))
                or (ptype == "number" and is_strict_number(val))
                or (ptype == "array" and isinstance(val, list))
                or (ptype == "object" and isinstance(val, dict))
                or (ptype == "null" and val is None)
            )
            if not ok:
                errors.append(f"{p_path}/default: default value does not match declared type '{ptype}'")


def validate_manifest_stdlib(manifest: dict[str, Any], errors: list[str]) -> None:
    for key in manifest:
        if key not in ROOT_ALLOWED_KEYS:
            errors.append(f"/{key}: unexpected top-level property")
    for req in REQUIRED_ROOT_KEYS:
        if req not in manifest:
            errors.append(f"/{req}: missing required property")

    if "schema_version" in manifest:
        sv = manifest["schema_version"]
        if not is_strict_int(sv) or sv != 1:
            errors.append("/schema_version: must be integer 1")
    if "id" in manifest:
        pid = manifest["id"]
        if not isinstance(pid, str) or not (3 <= len(pid) <= 128) or not PLUGIN_ID_RE.match(pid):
            errors.append("/id: must be 3..128 chars matching ^[a-z][a-z0-9-]*(\\.[a-z0-9][a-z0-9-]*)+$")
    if "name" in manifest:
        name = manifest["name"]
        if not isinstance(name, str) or not (1 <= len(name) <= 120):
            errors.append("/name: expected string with length 1..120")
    if "version" in manifest:
        ver = manifest["version"]
        if not isinstance(ver, str) or not SEMVER_RE.match(ver):
            errors.append("/version: must be a valid semantic version (e.g. 1.0.0)")
    for opt_key, max_len in (("$schema", 1024), ("description", 1000), ("author", 160), ("homepage", 512)):
        if opt_key in manifest:
            val = manifest[opt_key]
            if not isinstance(val, str) or len(val) > max_len:
                errors.append(f"/{opt_key}: expected string with maxLength {max_len}")

    runtime = manifest.get("runtime")
    if "runtime" in manifest and (not isinstance(runtime, str) or runtime not in VALID_RUNTIMES):
        errors.append(f"/runtime: must be one of {sorted(VALID_RUNTIMES)}")
    if runtime in {"js", "wasm"} and "entry" not in manifest:
        errors.append(f"/entry: required when runtime is '{runtime}'")
    if "entry" in manifest:
        entry = manifest["entry"]
        if (
            not isinstance(entry, str)
            or not (1 <= len(entry) <= 256)
            or not ENTRY_RE.match(entry)
            or "\\" in entry
            or WIN_DRIVE_RE.match(entry)
        ):
            errors.append("/entry: must be a safe relative path (1..256 chars, no leading '/' or '..')")
    if "priority" in manifest:
        prio = manifest["priority"]
        if not is_strict_int(prio) or not (-1000 <= prio <= 1000):
            errors.append("/priority: expected integer in range -1000..1000")
    if "host_patterns" in manifest:
        check_string_array(manifest["host_patterns"], "/host_patterns", errors)
    if "capabilities" in manifest:
        check_string_array(
            manifest["capabilities"],
            "/capabilities",
            errors,
            min_items=1,
            unique=True,
            enum_values=VALID_CAPABILITIES,
        )
    if "permissions" in manifest:
        validate_permissions_stdlib(manifest["permissions"], errors)
    if "capture" in manifest:
        validate_capture_stdlib(manifest["capture"], errors)
    if "settings_schema" in manifest:
        validate_settings_schema_stdlib(manifest["settings_schema"], errors)
