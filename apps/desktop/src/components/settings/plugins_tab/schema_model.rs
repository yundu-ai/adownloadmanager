use serde_json::{Map, Number, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub enum SchemaFieldKind {
    Boolean,
    Enum(Vec<String>),
    String {
        min_length: Option<u64>,
        max_length: Option<u64>,
    },
    Integer {
        minimum: Option<i64>,
        maximum: Option<i64>,
    },
    Number {
        minimum: Option<f64>,
        maximum: Option<f64>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct SchemaFieldModel {
    pub key: String,
    pub title: String,
    pub description: Option<String>,
    pub kind: SchemaFieldKind,
    pub default_value: Value,
    pub current_value: Value,
    pub required: bool,
}

fn primary_schema_type(prop: &Value) -> Option<&str> {
    if let Some(ty) = prop.get("type").and_then(Value::as_str) {
        return Some(ty);
    }
    prop.get("type").and_then(Value::as_array).and_then(|arr| {
        arr.iter()
            .filter_map(Value::as_str)
            .find(|ty| *ty != "null")
    })
}

fn as_i64_lossy(v: &Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_u64().and_then(|u| i64::try_from(u).ok()))
        .or_else(|| v.as_f64().filter(|f| f.is_finite()).map(|f| f as i64))
}

fn fallback_default(kind: &SchemaFieldKind) -> Value {
    match kind {
        SchemaFieldKind::Boolean => Value::Bool(false),
        SchemaFieldKind::Enum(opts) => Value::String(opts.first().cloned().unwrap_or_default()),
        SchemaFieldKind::String { .. } => Value::String(String::new()),
        SchemaFieldKind::Integer { minimum, .. } => Value::from(minimum.unwrap_or(0)),
        SchemaFieldKind::Number { minimum, .. } => Number::from_f64(minimum.unwrap_or(0.0))
            .map(Value::Number)
            .unwrap_or_else(|| Value::from(0)),
    }
}

/// Extract declarative Draft 2020-12 form fields from an object `settings_schema` and current values.
pub fn extract_schema_fields(schema: &Value, current_settings: &Value) -> Vec<SchemaFieldModel> {
    let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    let required_set: HashSet<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|arr| arr.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();

    let mut fields = Vec::with_capacity(properties.len());
    for (key, prop) in properties {
        let Some(kind) = parse_field_kind(prop) else {
            continue;
        };
        let title = prop
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(key.as_str())
            .to_string();
        let description = prop
            .get("description")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        let default_value = prop
            .get("default")
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| fallback_default(&kind));
        let current_value = current_settings
            .get(key)
            .filter(|v| !v.is_null())
            .cloned()
            .unwrap_or_else(|| default_value.clone());

        fields.push(SchemaFieldModel {
            key: key.clone(),
            title,
            description,
            kind,
            default_value,
            current_value,
            required: required_set.contains(key.as_str()),
        });
    }
    fields
}

fn parse_field_kind(prop: &Value) -> Option<SchemaFieldKind> {
    let ty = primary_schema_type(prop);
    if let Some(enum_arr) = prop.get("enum").and_then(Value::as_array)
        && (ty.is_none() || ty == Some("string"))
    {
        let options: Vec<String> = enum_arr
            .iter()
            .filter_map(|v| v.as_str().map(ToOwned::to_owned))
            .collect();
        if !options.is_empty() {
            return Some(SchemaFieldKind::Enum(options));
        }
    }
    match ty {
        Some("boolean") => Some(SchemaFieldKind::Boolean),
        Some("string") => Some(SchemaFieldKind::String {
            min_length: prop.get("minLength").and_then(Value::as_u64),
            max_length: prop.get("maxLength").and_then(Value::as_u64),
        }),
        Some("integer") => Some(SchemaFieldKind::Integer {
            minimum: prop.get("minimum").and_then(as_i64_lossy),
            maximum: prop.get("maximum").and_then(as_i64_lossy),
        }),
        Some("number") => Some(SchemaFieldKind::Number {
            minimum: prop.get("minimum").and_then(Value::as_f64),
            maximum: prop.get("maximum").and_then(Value::as_f64),
        }),
        _ => None,
    }
}

/// Coerce raw string input into the field's JSON type and write into `settings`.
/// Returns `true` when coercion succeeded and `settings` was updated.
pub fn apply_field_change(settings: &mut Value, field: &SchemaFieldModel, raw_value: &str) -> bool {
    let coerced = match &field.kind {
        SchemaFieldKind::Boolean => match raw_value.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Some(Value::Bool(true)),
            "false" | "0" | "no" | "off" => Some(Value::Bool(false)),
            _ => None,
        },
        SchemaFieldKind::Enum(_) | SchemaFieldKind::String { .. } => {
            Some(Value::String(raw_value.to_string()))
        }
        SchemaFieldKind::Integer { .. } => raw_value.trim().parse::<i64>().ok().map(Value::from),
        SchemaFieldKind::Number { .. } => raw_value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .and_then(Number::from_f64)
            .map(Value::Number),
    };

    let Some(next_val) = coerced else {
        return false;
    };
    ensure_object_mut(settings).insert(field.key.clone(), next_val);
    true
}

/// Write a boolean toggle change directly into a settings JSON object.
pub fn apply_bool_change(settings: &mut Value, key: &str, checked: bool) {
    ensure_object_mut(settings).insert(key.to_string(), Value::Bool(checked));
}

/// Build a fresh settings JSON object populated with all schema default values.
pub fn reset_to_defaults(schema: &Value) -> Value {
    let fields = extract_schema_fields(schema, &Value::Object(Map::new()));
    let mut map = Map::new();
    for field in fields {
        map.insert(field.key, field.default_value);
    }
    Value::Object(map)
}

/// Filter server-returned Draft 2020-12 validation errors associated with a specific field key.
pub fn field_validation_errors<'a>(field_key: &str, errors: &'a [String]) -> Vec<&'a str> {
    let ptr_colon = format!("/{field_key}:");
    let ptr_slash = format!("/{field_key}/");
    let quoted_single = format!("'{field_key}'");
    let quoted_double = format!("\"{field_key}\"");
    errors
        .iter()
        .filter(|err| {
            err.starts_with(&ptr_colon)
                || err.starts_with(&ptr_slash)
                || err.contains(&quoted_single)
                || err.contains(&quoted_double)
        })
        .map(String::as_str)
        .collect()
}

pub(crate) fn merge_with_defaults(schema: &Value, current: &Value) -> Value {
    let mut out = reset_to_defaults(schema);
    if let (Some(base), Some(cur)) = (out.as_object_mut(), current.as_object()) {
        for (k, v) in cur {
            if !v.is_null() {
                base.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

pub(crate) fn value_to_text(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        _ => String::new(),
    }
}

pub(crate) fn build_raw_inputs(schema: &Value, settings: &Value) -> HashMap<String, String> {
    extract_schema_fields(schema, settings)
        .into_iter()
        .map(|f| (f.key, value_to_text(&f.current_value)))
        .collect()
}

fn ensure_object_mut(val: &mut Value) -> &mut Map<String, Value> {
    if !val.is_object() {
        *val = Value::Object(Map::new());
    }
    val.as_object_mut().expect("settings value is an object")
}
