//! Lightweight zero-dependency JSON Schema validator & auto-repair prompt builder
//! for `twig exec --output-schema` and structured subagent contracts (inspired by `bb`).

use std::path::Path;

use serde_json::Value;

pub const MAX_REPAIR_ATTEMPTS: usize = 2;

/// Load a JSON Schema either from a file path or directly from an inline JSON string.
pub fn load_schema(raw_or_path: &str) -> Result<Value, String> {
    let trimmed = raw_or_path.trim();
    if trimmed.is_empty() {
        return Err("empty output schema".into());
    }
    if trimmed.starts_with('{') {
        return serde_json::from_str::<Value>(trimmed)
            .map_err(|e| format!("invalid inline --output-schema JSON: {e}"));
    }
    let path = Path::new(trimmed);
    let body = std::fs::read_to_string(path)
        .map_err(|e| format!("read --output-schema {}: {e}", path.display()))?;
    serde_json::from_str::<Value>(&body)
        .map_err(|e| format!("invalid JSON schema in {}: {e}", path.display()))
}

/// Extract a JSON value from either raw JSON text or a fenced ```` ```json ... ``` ```` block.
pub fn extract_json_value(text: &str) -> Result<Value, String> {
    let trimmed = text.trim();
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        return Ok(v);
    }
    let mut rest = trimmed;
    while let Some(idx) = rest.find("```") {
        let after = &rest[idx + 3..];
        let nl = after.find('\n').unwrap_or(0);
        let body_start = &after[nl..];
        if let Some(end) = body_start.find("```") {
            let candidate = body_start[..end].trim();
            if let Ok(v) = serde_json::from_str::<Value>(candidate) {
                return Ok(v);
            }
            rest = &body_start[end + 3..];
        } else {
            break;
        }
    }
    if let (Some(s), Some(e)) = (trimmed.find('{'), trimmed.rfind('}')) {
        if e > s {
            if let Ok(v) = serde_json::from_str::<Value>(&trimmed[s..=e]) {
                return Ok(v);
            }
        }
    }
    if let (Some(s), Some(e)) = (trimmed.find('['), trimmed.rfind(']')) {
        if e > s {
            if let Ok(v) = serde_json::from_str::<Value>(&trimmed[s..=e]) {
                return Ok(v);
            }
        }
    }
    Err("response does not contain valid JSON".into())
}

/// Validate `instance` against a JSON Schema subset (`type`, `required`, `properties`,
/// `additionalProperties`, `items`, `enum`, `const`, `minLength`, `maxLength`,
/// `minimum`, `maximum`, `minItems`, `maxItems`, `anyOf`, `oneOf`).
pub fn validate(schema: &Value, instance: &Value) -> Vec<String> {
    let mut errs = Vec::new();
    validate_at(schema, instance, "$", &mut errs);
    errs
}

fn matches_type(ty: &str, v: &Value) -> bool {
    match ty {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "boolean" => v.is_boolean(),
        "null" => v.is_null(),
        "integer" => v.is_i64() || v.is_u64(),
        "number" => v.is_number(),
        _ => true,
    }
}

fn validate_at(schema: &Value, val: &Value, path: &str, errs: &mut Vec<String>) {
    let Some(obj) = schema.as_object() else {
        return;
    };
    if let Some(expected) = obj.get("const") {
        if val != expected {
            errs.push(format!("{path}: expected constant {expected}"));
        }
    }
    if let Some(enum_arr) = obj.get("enum").and_then(Value::as_array) {
        if !enum_arr.iter().any(|cand| cand == val) {
            errs.push(format!("{path}: value must be one of {enum_arr:?}"));
        }
    }
    if let Some(ty) = obj.get("type") {
        let ok = match ty {
            Value::String(s) => matches_type(s, val),
            Value::Array(arr) => arr
                .iter()
                .filter_map(Value::as_str)
                .any(|s| matches_type(s, val)),
            _ => true,
        };
        if !ok {
            errs.push(format!("{path}: expected type {ty}"));
            return;
        }
    }
    if let Some(any_of) = obj.get("anyOf").and_then(Value::as_array) {
        if !any_of.iter().any(|sub| validate(sub, val).is_empty()) {
            errs.push(format!("{path}: did not match anyOf branches"));
        }
    }
    if let Some(one_of) = obj.get("oneOf").and_then(Value::as_array) {
        let hits = one_of.iter().filter(|sub| validate(sub, val).is_empty()).count();
        if hits != 1 {
            errs.push(format!("{path}: expected exactly 1 oneOf match, got {hits}"));
        }
    }
    if let Some(s) = val.as_str() {
        let len = s.chars().count();
        if let Some(min) = obj.get("minLength").and_then(Value::as_u64) {
            if (len as u64) < min {
                errs.push(format!("{path}: string length {len} < minLength {min}"));
            }
        }
        if let Some(max) = obj.get("maxLength").and_then(Value::as_u64) {
            if (len as u64) > max {
                errs.push(format!("{path}: string length {len} > maxLength {max}"));
            }
        }
    }
    if let Some(n) = val.as_f64() {
        if let Some(min) = obj.get("minimum").and_then(Value::as_f64) {
            if n < min {
                errs.push(format!("{path}: {n} < minimum {min}"));
            }
        }
        if let Some(max) = obj.get("maximum").and_then(Value::as_f64) {
            if n > max {
                errs.push(format!("{path}: {n} > maximum {max}"));
            }
        }
    }
    if let Some(map) = val.as_object() {
        if let Some(req) = obj.get("required").and_then(Value::as_array) {
            for key in req.iter().filter_map(Value::as_str) {
                if !map.contains_key(key) {
                    errs.push(format!("{path}: missing required property `{key}`"));
                }
            }
        }
        let props = obj.get("properties").and_then(Value::as_object);
        if let Some(props_map) = props {
            for (k, sub_schema) in props_map {
                if let Some(sub_val) = map.get(k) {
                    validate_at(sub_schema, sub_val, &format!("{path}.{k}"), errs);
                }
            }
        }
        if obj.get("additionalProperties").and_then(Value::as_bool) == Some(false) {
            for k in map.keys() {
                if !props.is_some_and(|p| p.contains_key(k)) {
                    errs.push(format!("{path}: unexpected additional property `{k}`"));
                }
            }
        }
    }
    if let Some(arr) = val.as_array() {
        if let Some(min) = obj.get("minItems").and_then(Value::as_u64) {
            if (arr.len() as u64) < min {
                errs.push(format!("{path}: array length {} < minItems {min}", arr.len()));
            }
        }
        if let Some(max) = obj.get("maxItems").and_then(Value::as_u64) {
            if (arr.len() as u64) > max {
                errs.push(format!("{path}: array length {} > maxItems {max}", arr.len()));
            }
        }
        if let Some(item_schema) = obj.get("items") {
            for (idx, item) in arr.iter().enumerate() {
                validate_at(item_schema, item, &format!("{path}[{idx}]"), errs);
            }
        }
    }
}

pub fn build_repair_prompt(schema: &Value, errors: &[String]) -> String {
    let bullet_list = errors
        .iter()
        .take(10)
        .map(|e| format!("- {e}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "Your previous final response failed JSON Schema validation:\n{bullet_list}\n\n\
         Required JSON Schema:\n```json\n{}\n```\n\
         Reply ONLY with a single valid JSON document matching this schema (no extra commentary).",
        serde_json::to_string_pretty(schema).unwrap_or_else(|_| schema.to_string())
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn validates_types_required_additional_props_and_extracts_fenced_json() {
        let schema = json!({
            "type": "object",
            "required": ["ok", "score", "tags"],
            "additionalProperties": false,
            "properties": {
                "ok": {"type": "boolean"},
                "score": {"type": "integer", "minimum": 0, "maximum": 100},
                "tags": {"type": "array", "minItems": 1, "items": {"type": "string", "minLength": 2}}
            }
        });
        let raw = "Here is the result:\n```json\n{\"ok\": true, \"score\": 95, \"tags\": [\"rust\"]}\n```";
        let val = extract_json_value(raw).unwrap();
        assert!(validate(&schema, &val).is_empty());

        let bad = json!({"ok": "yes", "score": 150, "tags": [], "extra": 1});
        let errs = validate(&schema, &bad);
        assert!(errs.len() >= 4, "{errs:?}");
        let prompt = build_repair_prompt(&schema, &errs);
        assert!(prompt.contains("unexpected additional property `extra`"));
    }
}
