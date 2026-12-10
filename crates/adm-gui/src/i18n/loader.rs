use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tracing::warn;

use super::builtin::{
    BuiltinLocalePack, BUILTIN_LOCALES, DEFAULT_LOCALE_CODE, FALLBACK_LOCALE_CODE,
};
use super::schema::{LocaleMeta, Strings, MODULE_NAMES};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocaleInfo {
    pub code: String,
    pub display_name: String,
    pub is_external: bool,
}

pub struct LocaleEntry {
    pub info: LocaleInfo,
    pub strings: Arc<Strings>,
}

pub struct LocaleStore {
    entries: Vec<LocaleEntry>,
}

type ModuleMaps = BTreeMap<String, Map<String, Value>>;

impl LocaleStore {
    pub fn load(external_dir: Option<&Path>) -> Self {
        let mut builtin_raw: BTreeMap<String, (LocaleMeta, ModuleMaps)> = BTreeMap::new();
        for pack in BUILTIN_LOCALES {
            let meta = parse_builtin_meta(pack);
            let modules = parse_builtin_modules(pack);
            builtin_raw.insert(pack.code.to_string(), (meta, modules));
        }

        let external_dirs = external_dir
            .map(discover_external_locale_dirs)
            .unwrap_or_default();

        let mut builtin_overrides: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        let mut external_only: Vec<(String, PathBuf)> = Vec::new();

        for (dir_name, dir_path) in external_dirs {
            if let Some(builtin_code) = match_builtin_code(&dir_name) {
                builtin_overrides
                    .entry(builtin_code.to_string())
                    .or_default()
                    .push(dir_path);
            } else {
                external_only.push((dir_name, dir_path));
            }
        }

        let mut resolved_maps: BTreeMap<String, ModuleMaps> = BTreeMap::new();
        let mut entries: Vec<LocaleEntry> = Vec::new();

        // 1. Build built-in locales (with optional external overrides).
        for pack in BUILTIN_LOCALES {
            let (base_meta, base_modules) = builtin_raw
                .get(pack.code)
                .expect("builtin locale must be registered");
            let mut merged_modules = base_modules.clone();
            let mut display_name = base_meta
                .name
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| pack.code.to_string());
            let mut overridden = false;

            if let Some(dirs) = builtin_overrides.get(pack.code) {
                for dir in dirs {
                    if let Some(ext_meta) = read_external_meta(dir)
                        && let Some(name) = ext_meta.name.filter(|s| !s.trim().is_empty())
                    {
                        display_name = name;
                        overridden = true;
                    }
                    if overlay_external_modules(&mut merged_modules, dir) {
                        overridden = true;
                    }
                }
            }

            let strings = Arc::new(
                deserialize_strings(&merged_modules)
                    .expect("builtin locale pack must match Strings schema"),
            );
            resolved_maps.insert(pack.code.to_string(), merged_modules);
            entries.push(LocaleEntry {
                info: LocaleInfo {
                    code: pack.code.to_string(),
                    display_name,
                    is_external: overridden,
                },
                strings,
            });
        }

        // 2. Build external-only custom locales with fallback chain.
        let fallback_en = resolved_maps
            .get(FALLBACK_LOCALE_CODE)
            .expect("fallback en locale must exist")
            .clone();

        for (code, dir) in external_only {
            let meta = read_external_meta(&dir).unwrap_or_default();
            let display_name = meta
                .name
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| code.clone());

            let fallback_code = meta
                .fallback
                .as_deref()
                .and_then(match_builtin_code)
                .unwrap_or_else(|| {
                    if normalize_tag(&code).starts_with("zh") {
                        DEFAULT_LOCALE_CODE
                    } else {
                        FALLBACK_LOCALE_CODE
                    }
                });

            let mut merged_modules = resolved_maps
                .get(fallback_code)
                .cloned()
                .unwrap_or_else(|| fallback_en.clone());

            overlay_external_modules(&mut merged_modules, &dir);

            match deserialize_strings(&merged_modules) {
                Ok(strings) => {
                    entries.push(LocaleEntry {
                        info: LocaleInfo {
                            code,
                            display_name,
                            is_external: true,
                        },
                        strings: Arc::new(strings),
                    });
                }
                Err(e) => {
                    warn!(locale = %code, error = %e, "failed to load external locale pack");
                }
            }
        }

        Self { entries }
    }

    pub fn available_locales(&self) -> Vec<LocaleInfo> {
        self.entries.iter().map(|e| e.info.clone()).collect()
    }

    pub fn resolve_entry(&self, raw_code: &str) -> &LocaleEntry {
        let norm = normalize_tag(raw_code);
        if !norm.is_empty() {
            if let Some(entry) = self
                .entries
                .iter()
                .find(|e| normalize_tag(&e.info.code) == norm)
            {
                return entry;
            }
            let primary = primary_subtag(&norm);
            if let Some(entry) = self
                .entries
                .iter()
                .find(|e| normalize_tag(&e.info.code) == primary)
            {
                return entry;
            }
            if let Some(entry) = self
                .entries
                .iter()
                .find(|e| primary_subtag(&normalize_tag(&e.info.code)) == primary)
            {
                return entry;
            }
        }
        self.entries
            .iter()
            .find(|e| e.info.code == DEFAULT_LOCALE_CODE)
            .unwrap_or(&self.entries[0])
    }
}

pub fn normalize_tag(code: &str) -> String {
    code.trim().replace('_', "-").to_ascii_lowercase()
}

fn primary_subtag(norm: &str) -> &str {
    norm.split('-').next().unwrap_or(norm)
}

fn match_builtin_code(raw: &str) -> Option<&'static str> {
    let norm = normalize_tag(raw);
    BUILTIN_LOCALES
        .iter()
        .find(|p| normalize_tag(p.code) == norm)
        .map(|p| p.code)
}

fn parse_builtin_meta(pack: &BuiltinLocalePack) -> LocaleMeta {
    serde_json::from_str(pack.meta_json)
        .unwrap_or_else(|e| panic!("invalid builtin meta.json for {}: {e}", pack.code))
}

fn parse_builtin_modules(pack: &BuiltinLocalePack) -> ModuleMaps {
    let mut map = ModuleMaps::new();
    for &(module_name, raw_json) in pack.modules {
        let val: Value = serde_json::from_str(raw_json).unwrap_or_else(|e| {
            panic!("invalid builtin JSON for {}/{}.json: {e}", pack.code, module_name)
        });
        let obj = val.as_object().unwrap_or_else(|| {
            panic!(
                "builtin JSON {}/{}.json must be a JSON object",
                pack.code, module_name
            )
        });
        map.insert(module_name.to_string(), obj.clone());
    }
    map
}

fn discover_external_locale_dirs(root: &Path) -> Vec<(String, PathBuf)> {
    let Ok(read_dir) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name.starts_with('.') || name.trim().is_empty() {
            continue;
        }
        if has_locale_files(&path) {
            found.push((name, path));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

fn has_locale_files(dir: &Path) -> bool {
    if dir.join("meta.json").is_file() {
        return true;
    }
    MODULE_NAMES
        .iter()
        .any(|m| dir.join(format!("{m}.json")).is_file())
}

fn read_external_meta(dir: &Path) -> Option<LocaleMeta> {
    let path = dir.join("meta.json");
    if !path.is_file() {
        return None;
    }
    match fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<LocaleMeta>(&raw) {
            Ok(meta) => Some(meta),
            Err(e) => {
                warn!(path = %path.display(), error = %e, "ignoring malformed external meta.json");
                None
            }
        },
        Err(e) => {
            warn!(path = %path.display(), error = %e, "failed to read external meta.json");
            None
        }
    }
}

fn overlay_external_modules(target: &mut ModuleMaps, dir: &Path) -> bool {
    let mut changed = false;
    for &module_name in MODULE_NAMES {
        let path = dir.join(format!("{module_name}.json"));
        if !path.is_file() {
            continue;
        }
        let raw = match fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) => {
                warn!(path = %path.display(), error = %e, "failed to read external locale module");
                continue;
            }
        };
        let parsed: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => {
                warn!(path = %path.display(), error = %e, "ignoring malformed external locale JSON");
                continue;
            }
        };
        let Some(ext_obj) = parsed.as_object() else {
            warn!(path = %path.display(), "external locale module root must be a JSON object");
            continue;
        };
        let Some(base_obj) = target.get_mut(module_name) else {
            continue;
        };
        for (k, v) in ext_obj {
            if !base_obj.contains_key(k) {
                warn!(
                    path = %path.display(),
                    key = %k,
                    "ignoring unknown key in external locale module"
                );
                continue;
            }
            if v.is_string() {
                base_obj.insert(k.clone(), v.clone());
                changed = true;
            } else {
                warn!(
                    path = %path.display(),
                    key = %k,
                    "ignoring non-string value in external locale module"
                );
            }
        }
    }
    changed
}

pub fn deserialize_strings(modules: &ModuleMaps) -> Result<Strings, serde_json::Error> {
    let mut root = Map::with_capacity(modules.len());
    for (name, obj) in modules {
        root.insert(name.clone(), Value::Object(obj.clone()));
    }
    serde_json::from_value(Value::Object(root))
}
