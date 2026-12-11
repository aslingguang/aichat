use crate::i18n::tr;
use crate::tool_script::parse_type_spec_to_schema;
use crate::utils::{coded_err, strip_think_tag, warning_text, AppExitCode};

use anyhow::{anyhow, bail, Result};
use fancy_regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::path::Path;

const MAX_VALIDATION_DEPTH: usize = 32;
const DEFAULT_SCHEMA_NAME: &str = "response";

/// Structured output constraint passed to providers and enforced locally.
#[derive(Debug, Clone, PartialEq)]
pub enum ResponseFormat {
    /// Require any valid JSON object or array (`--json`).
    JsonObject,
    /// Require JSON conforming to a concrete JSON Schema (`--schema`).
    JsonSchema {
        name: String,
        schema: Value,
        strict: bool,
    },
}

impl ResponseFormat {
    /// Compact system/user instruction appended when native structured outputs
    /// are unavailable or deferred (e.g. tool-calling turns, Bedrock/Claude fallback).
    pub fn prompt_instruction(&self) -> String {
        match self {
            Self::JsonObject => {
                "Respond ONLY with valid JSON (no markdown fences, no commentary).".to_string()
            }
            Self::JsonSchema { schema, .. } => {
                let compact = serde_json::to_string(schema).unwrap_or_else(|_| "{}".to_string());
                format!(
                    "Respond ONLY with valid JSON matching this JSON Schema (no markdown fences, no extra text):\n{compact}"
                )
            }
        }
    }

    /// Build a focused self-correction prompt for `--schema-retries`.
    pub fn retry_instruction(&self, errors: &[String]) -> String {
        let mut lines = String::new();
        for (i, err) in errors.iter().take(10).enumerate() {
            lines.push_str(&format!("{}. {err}\n", i + 1));
        }
        match self {
            Self::JsonObject => format!(
                "Your previous output was not valid JSON:\n{lines}Return ONLY valid JSON without markdown code fences or explanations."
            ),
            Self::JsonSchema { schema, .. } => {
                let compact = serde_json::to_string(schema).unwrap_or_else(|_| "{}".to_string());
                format!(
                    "Your previous output failed JSON Schema validation:\n{lines}Expected JSON Schema:\n{compact}\nReturn ONLY the corrected JSON value with no markdown fences or extra text."
                )
            }
        }
    }

    /// Extract JSON from raw model text and validate it against this constraint.
    pub fn validate_raw_output(&self, raw: &str) -> std::result::Result<Value, Vec<String>> {
        let candidate = extract_json_candidate(raw);
        if candidate.is_empty() {
            return Err(vec!["output is empty; expected valid JSON".to_string()]);
        }
        let value: Value = serde_json::from_str(&candidate)
            .map_err(|err| vec![format!("invalid JSON syntax: {err}")])?;
        match self {
            Self::JsonObject => {
                if value.is_object() || value.is_array() {
                    Ok(value)
                } else {
                    Err(vec![format!(
                        "$: expected JSON object or array, got {}",
                        json_type_name(&value)
                    )])
                }
            }
            Self::JsonSchema { schema, .. } => {
                validate_json_value(&value, schema)?;
                Ok(value)
            }
        }
    }
}

/// Parse `--schema <SPEC>` into a [`ResponseFormat::JsonSchema`].
///
/// Resolution order:
/// 1. Inline JSON Schema object starting with `{`.
/// 2. Existing file path containing a JSON Schema object.
/// 3. Shorthand field list reusing `tool_script::parse_type_spec_to_schema()`
///    (e.g. `type:str, breaking:bool, severity:str[low|mid|high], files:str[], note?:str`).
pub fn parse_schema_spec(raw: &str) -> Result<ResponseFormat> {
    let rf =
        parse_schema_spec_inner(raw).map_err(|err| coded_err(AppExitCode::InvalidInput, err))?;
    if let ResponseFormat::JsonSchema { ref schema, .. } = rf {
        let unsupported = collect_unsupported_keywords(schema);
        if !unsupported.is_empty() {
            eprintln!(
                "{}",
                warning_text(&format!(
                    "⚠ {}: {}",
                    tr(
                        "Local JSON Schema validator does not enforce the following keywords (ignored)",
                        "本地 JSON Schema 校验器暂未强制校验以下关键字（已忽略）"
                    ),
                    unsupported.join(", ")
                ))
            );
        }
    }
    Ok(rf)
}

/// Known JSON Schema assertion/applicator keywords not enforced by the lightweight local validator.
/// Standard annotation/metadata keywords (`title`, `description`, `default`, `examples`, `$schema`,
/// `$defs`, `definitions`, `$id`, `$comment`, `readOnly`, `writeOnly`, `deprecated`) are silently ignored.
const UNSUPPORTED_ASSERTION_KEYWORDS: &[&str] = &[
    "format",
    "patternProperties",
    "dependentRequired",
    "dependentSchemas",
    "dependencies",
    "if",
    "then",
    "else",
    "propertyNames",
    "contains",
    "minContains",
    "maxContains",
    "prefixItems",
    "additionalItems",
    "multipleOf",
    "minProperties",
    "maxProperties",
    "contentEncoding",
    "contentMediaType",
    "unevaluatedProperties",
    "unevaluatedItems",
];

/// Collect deduplicated unsupported assertion keywords (and non-local `$ref`s) in a schema tree.
pub fn collect_unsupported_keywords(schema: &Value) -> Vec<String> {
    let mut found = BTreeSet::new();
    collect_unsupported_inner(schema, 0, &mut found);
    found.into_iter().collect()
}

fn collect_unsupported_inner(node: &Value, depth: usize, found: &mut BTreeSet<String>) {
    if depth > MAX_VALIDATION_DEPTH {
        return;
    }
    let Some(obj) = node.as_object() else {
        return;
    };
    for (k, v) in obj {
        if UNSUPPORTED_ASSERTION_KEYWORDS.contains(&k.as_str()) {
            found.insert(k.clone());
        }
        if k == "$ref" {
            if let Some(ref_str) = v.as_str() {
                if !ref_str.starts_with('#') {
                    found.insert(format!("$ref({ref_str})"));
                }
            }
        }
        match k.as_str() {
            "properties" | "$defs" | "definitions" | "patternProperties" => {
                if let Some(map) = v.as_object() {
                    for sub in map.values() {
                        collect_unsupported_inner(sub, depth + 1, found);
                    }
                }
            }
            "items" | "additionalProperties" | "not" | "if" | "then" | "else" | "contains" => {
                collect_unsupported_inner(v, depth + 1, found);
            }
            "allOf" | "anyOf" | "oneOf" | "prefixItems" => {
                if let Some(arr) = v.as_array() {
                    for sub in arr {
                        collect_unsupported_inner(sub, depth + 1, found);
                    }
                }
            }
            _ => {}
        }
    }
}

fn parse_schema_spec_inner(raw: &str) -> Result<ResponseFormat> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("--schema specification cannot be empty");
    }

    // 1. Inline JSON object
    if trimmed.starts_with('{') {
        let schema: Value = serde_json::from_str(trimmed)
            .map_err(|err| anyhow!("invalid inline JSON Schema: {err}"))?;
        validate_schema_root(&schema)?;
        let name = extract_schema_name(&schema, None);
        let strict = is_openai_strict_compatible(&schema);
        return Ok(ResponseFormat::JsonSchema {
            name,
            schema,
            strict,
        });
    }

    // 2. File path
    let path = Path::new(trimmed);
    if path.is_file() {
        let content = fs::read_to_string(path)
            .map_err(|err| anyhow!("failed to read schema file '{}': {err}", path.display()))?;
        let schema: Value = serde_json::from_str(&content)
            .map_err(|err| anyhow!("invalid JSON Schema in '{}': {err}", path.display()))?;
        validate_schema_root(&schema)?;
        let stem = path.file_stem().and_then(|s| s.to_str());
        let name = extract_schema_name(&schema, stem);
        let strict = is_openai_strict_compatible(&schema);
        return Ok(ResponseFormat::JsonSchema {
            name,
            schema,
            strict,
        });
    }

    // Guard against misspelled `.json` file path being misparsed as shorthand
    if !trimmed.contains(':')
        && (trimmed.ends_with(".json")
            || trimmed.ends_with(".schema")
            || trimmed.contains('/')
            || trimmed.contains('\\'))
    {
        bail!("schema file not found: '{trimmed}'");
    }

    // 3. Shorthand DSL
    parse_shorthand_schema(trimmed)
}

fn validate_schema_root(schema: &Value) -> Result<()> {
    if !schema.is_object() {
        bail!(
            "JSON Schema root must be an object, got {}",
            json_type_name(schema)
        );
    }
    Ok(())
}

fn extract_schema_name(schema: &Value, fallback: Option<&str>) -> String {
    let candidate = schema
        .get("title")
        .and_then(|v| v.as_str())
        .or(fallback)
        .unwrap_or(DEFAULT_SCHEMA_NAME);
    sanitize_schema_name(candidate)
}

fn sanitize_schema_name(raw: &str) -> String {
    let sanitized: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(64)
        .collect();
    let trimmed = sanitized.trim_matches('_');
    if trimmed.is_empty() {
        DEFAULT_SCHEMA_NAME.to_string()
    } else {
        trimmed.to_string()
    }
}

/// OpenAI `strict: true` requires `additionalProperties: false` and all object properties
/// listed in `required`. When a schema omits these (e.g. optional fields `?`), fall back
/// to `strict: false` so providers do not reject the request with 400.
fn is_openai_strict_compatible(schema: &Value) -> bool {
    let Some(obj) = schema.as_object() else {
        return false;
    };
    if obj.get("type").and_then(|v| v.as_str()) != Some("object") {
        return false;
    }
    if obj.get("additionalProperties") != Some(&Value::Bool(false)) {
        return false;
    }
    let Some(props) = obj.get("properties").and_then(|v| v.as_object()) else {
        return false;
    };
    let req_set: HashSet<&str> = obj
        .get("required")
        .and_then(|v| v.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    props.keys().all(|k| req_set.contains(k.as_str()))
}

/// Parse shorthand field list like:
/// `type:str, breaking:bool, severity:str[low|mid|high], files:str[], note?:str`
fn parse_shorthand_schema(spec: &str) -> Result<ResponseFormat> {
    let fields = split_top_level_commas(spec)?;
    if fields.is_empty() {
        bail!("shorthand schema must declare at least one field (e.g. `summary:str, ok:bool`)");
    }

    let mut properties = Map::new();
    let mut required = Vec::new();
    let mut has_optional = false;

    for raw_field in fields {
        let entry = raw_field.trim();
        if entry.is_empty() {
            continue;
        }
        let Some((raw_name, raw_type)) = entry.split_once(':') else {
            bail!(
                "invalid shorthand field '{entry}': expected `name:type` (e.g. `summary:str`, `files:str[]`, `note?:str`)"
            );
        };
        let raw_name = raw_name.trim();
        let (name, is_optional) = match raw_name.strip_suffix('?') {
            Some(stripped) => (stripped.trim(), true),
            None => (raw_name, false),
        };
        if name.is_empty() {
            bail!("shorthand field name cannot be empty in '{entry}'");
        }
        if name.chars().any(|c| c.is_whitespace()) {
            bail!("shorthand field name '{name}' cannot contain whitespace");
        }
        if properties.contains_key(name) {
            bail!("duplicate field '{name}' in shorthand schema");
        }

        let type_spec = raw_type.trim();
        if type_spec.is_empty() {
            bail!("missing type for field '{name}' in '{entry}'");
        }
        let field_schema = parse_type_spec_to_schema(type_spec)
            .map_err(|err| anyhow!("invalid type for field '{name}': {err}"))?;
        let field_value = serde_json::to_value(&field_schema)?;
        properties.insert(name.to_string(), field_value);
        if is_optional {
            has_optional = true;
        } else {
            required.push(Value::String(name.to_string()));
        }
    }

    if properties.is_empty() {
        bail!("shorthand schema must declare at least one field");
    }

    let mut root = Map::new();
    root.insert("type".to_string(), json!("object"));
    root.insert("properties".to_string(), Value::Object(properties));
    if !required.is_empty() {
        root.insert("required".to_string(), Value::Array(required));
    }
    root.insert("additionalProperties".to_string(), Value::Bool(false));

    let schema = Value::Object(root);
    Ok(ResponseFormat::JsonSchema {
        name: DEFAULT_SCHEMA_NAME.to_string(),
        schema,
        strict: !has_optional,
    })
}

fn split_top_level_commas(input: &str) -> Result<Vec<&str>> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut bracket_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut brace_depth = 0usize;
    let mut in_quote: Option<char> = None;
    let mut escaped = false;

    for (idx, ch) in input.char_indices() {
        if let Some(q) = in_quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                in_quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => in_quote = Some(ch),
            '[' => bracket_depth += 1,
            ']' => {
                if bracket_depth == 0 {
                    bail!("unmatched ']' in shorthand schema");
                }
                bracket_depth -= 1;
            }
            '(' => paren_depth += 1,
            ')' => {
                if paren_depth == 0 {
                    bail!("unmatched ')' in shorthand schema");
                }
                paren_depth -= 1;
            }
            '{' => brace_depth += 1,
            '}' => {
                if brace_depth == 0 {
                    bail!("unmatched '}}' in shorthand schema");
                }
                brace_depth -= 1;
            }
            ',' if bracket_depth == 0 && paren_depth == 0 && brace_depth == 0 => {
                parts.push(&input[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }

    if in_quote.is_some() || bracket_depth != 0 || paren_depth != 0 || brace_depth != 0 {
        bail!("unclosed bracket or quote in shorthand schema");
    }

    parts.push(&input[start..]);
    Ok(parts)
}

/// Strip `<think>` blocks, markdown code fences, and surrounding prose to recover
/// the JSON payload emitted by an LLM.
pub fn extract_json_candidate(raw: &str) -> String {
    let stripped = strip_think_tag(raw);
    let trimmed = stripped.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if serde_json::from_str::<Value>(trimmed).is_ok() {
        return trimmed.to_string();
    }

    // Try extracting fenced code block (```json ... ``` or ``` ... ```)
    if let Some(fenced) = extract_fenced_block(trimmed) {
        let inner = fenced.trim();
        if serde_json::from_str::<Value>(inner).is_ok() {
            return inner.to_string();
        }
        if let Some(balanced) = extract_first_balanced_json(inner) {
            return balanced.to_string();
        }
    }

    // Fallback: scan for the first balanced `{...}` or `[...]`
    if let Some(balanced) = extract_first_balanced_json(trimmed) {
        return balanced.to_string();
    }

    trimmed.to_string()
}

fn extract_fenced_block(text: &str) -> Option<&str> {
    let fence_start = text.find("```")?;
    let after_open = &text[fence_start + 3..];
    let newline_pos = after_open.find('\n')?;
    let body = &after_open[newline_pos + 1..];
    let fence_end = body.rfind("```")?;
    Some(&body[..fence_end])
}

fn extract_first_balanced_json(text: &str) -> Option<&str> {
    for (start_idx, ch) in text.char_indices() {
        let close_target = match ch {
            '{' => '}',
            '[' => ']',
            _ => continue,
        };
        let mut stack = vec![close_target];
        let mut in_string = false;
        let mut escaped = false;
        for (rel_idx, c) in text[start_idx + ch.len_utf8()..].char_indices() {
            let abs_idx = start_idx + ch.len_utf8() + rel_idx;
            if in_string {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == '"' {
                    in_string = false;
                }
                continue;
            }
            match c {
                '"' => in_string = true,
                '{' => stack.push('}'),
                '[' => stack.push(']'),
                '}' | ']' => {
                    if stack.last() == Some(&c) {
                        stack.pop();
                        if stack.is_empty() {
                            let slice = &text[start_idx..=abs_idx];
                            if serde_json::from_str::<Value>(slice).is_ok() {
                                return Some(slice);
                            }
                            break;
                        }
                    } else {
                        break;
                    }
                }
                _ => {}
            }
        }
    }
    None
}

/// Remove metadata keywords unsupported by Gemini's `responseJsonSchema` (such as `$schema`).
pub fn sanitize_schema_for_gemini(schema: &Value) -> Value {
    match schema {
        Value::Object(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                if k == "$schema" {
                    continue;
                }
                out.insert(k.clone(), sanitize_schema_for_gemini(v));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(sanitize_schema_for_gemini).collect()),
        other => other.clone(),
    }
}

/// Validate a parsed JSON value against a JSON Schema document without external validator crates.
/// Returns `Ok(())` when valid, or `Err(Vec<String>)` with JSONPath-prefixed diagnostics.
pub fn validate_json_value(value: &Value, schema: &Value) -> std::result::Result<(), Vec<String>> {
    let mut errors = Vec::new();
    validate_node(value, schema, schema, "$", 0, &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn validate_node(
    value: &Value,
    schema: &Value,
    root: &Value,
    path: &str,
    depth: usize,
    errors: &mut Vec<String>,
) {
    if depth > MAX_VALIDATION_DEPTH {
        errors.push(format!(
            "{path}: exceeded maximum schema validation depth ({MAX_VALIDATION_DEPTH})"
        ));
        return;
    }

    match schema {
        Value::Bool(true) => return,
        Value::Bool(false) => {
            errors.push(format!("{path}: value is disallowed by `false` schema"));
            return;
        }
        Value::Object(_) => {}
        _ => return,
    }
    let obj = schema.as_object().unwrap();

    // Resolve local `$ref` (`#/$defs/...` or `#/definitions/...`)
    if let Some(ref_str) = obj.get("$ref").and_then(|v| v.as_str()) {
        match resolve_local_ref(root, ref_str) {
            Some(target) => {
                validate_node(value, target, root, path, depth + 1, errors);
                return;
            }
            None => {
                errors.push(format!("{path}: unresolved $ref '{ref_str}'"));
                return;
            }
        }
    }

    // `const`
    if let Some(expected) = obj.get("const") {
        if value != expected {
            errors.push(format!(
                "{path}: expected constant value {expected}, got {value}"
            ));
        }
    }

    // `enum`
    if let Some(enum_vals) = obj.get("enum").and_then(|v| v.as_array()) {
        if !enum_vals.iter().any(|candidate| candidate == value) {
            let allowed = serde_json::to_string(enum_vals).unwrap_or_default();
            errors.push(format!(
                "{path}: value {value} is not in allowed enum {allowed}"
            ));
        }
    }

    // `type`
    if let Some(type_spec) = obj.get("type") {
        if !matches_json_type(value, type_spec) {
            errors.push(format!(
                "{path}: expected type {type_spec}, got {}",
                json_type_name(value)
            ));
            // Skip type-specific sub-checks when the primary type mismatches.
            return;
        }
    }

    // String constraints
    if let Some(s) = value.as_str() {
        let char_len = s.chars().count();
        if let Some(min_len) = obj.get("minLength").and_then(|v| v.as_u64()) {
            if (char_len as u64) < min_len {
                errors.push(format!(
                    "{path}: string length {char_len} is less than minLength {min_len}"
                ));
            }
        }
        if let Some(max_len) = obj.get("maxLength").and_then(|v| v.as_u64()) {
            if (char_len as u64) > max_len {
                errors.push(format!(
                    "{path}: string length {char_len} exceeds maxLength {max_len}"
                ));
            }
        }
        if let Some(pat) = obj.get("pattern").and_then(|v| v.as_str()) {
            match Regex::new(pat) {
                Ok(re) => {
                    if !matches!(re.is_match(s), Ok(true)) {
                        errors.push(format!(
                            "{path}: string {value} does not match pattern '{pat}'"
                        ));
                    }
                }
                Err(err) => {
                    errors.push(format!("{path}: invalid regex pattern '{pat}': {err}"));
                }
            }
        }
    }

    // Numeric constraints
    if let Some(n) = value.as_f64() {
        if let Some(min) = obj.get("minimum").and_then(|v| v.as_f64()) {
            if n < min {
                errors.push(format!("{path}: value {n} is less than minimum {min}"));
            }
        }
        if let Some(max) = obj.get("maximum").and_then(|v| v.as_f64()) {
            if n > max {
                errors.push(format!("{path}: value {n} exceeds maximum {max}"));
            }
        }
        if let Some(ex_min) = obj.get("exclusiveMinimum").and_then(|v| v.as_f64()) {
            if n <= ex_min {
                errors.push(format!(
                    "{path}: value {n} must be greater than exclusiveMinimum {ex_min}"
                ));
            }
        }
        if let Some(ex_max) = obj.get("exclusiveMaximum").and_then(|v| v.as_f64()) {
            if n >= ex_max {
                errors.push(format!(
                    "{path}: value {n} must be less than exclusiveMaximum {ex_max}"
                ));
            }
        }
    }

    // Array constraints
    if let Some(arr) = value.as_array() {
        if let Some(min_items) = obj.get("minItems").and_then(|v| v.as_u64()) {
            if (arr.len() as u64) < min_items {
                errors.push(format!(
                    "{path}: array has {} items, expected at least {min_items}",
                    arr.len()
                ));
            }
        }
        if let Some(max_items) = obj.get("maxItems").and_then(|v| v.as_u64()) {
            if (arr.len() as u64) > max_items {
                errors.push(format!(
                    "{path}: array has {} items, expected at most {max_items}",
                    arr.len()
                ));
            }
        }
        if obj.get("uniqueItems") == Some(&Value::Bool(true)) {
            'outer: for i in 0..arr.len() {
                for j in (i + 1)..arr.len() {
                    if arr[i] == arr[j] {
                        errors.push(format!(
                            "{path}: array contains duplicate item at indices {i} and {j}"
                        ));
                        break 'outer;
                    }
                }
            }
        }
        if let Some(item_schema) = obj.get("items") {
            for (idx, item) in arr.iter().enumerate() {
                let child_path = format!("{path}[{idx}]");
                validate_node(item, item_schema, root, &child_path, depth + 1, errors);
            }
        }
    }

    // Object constraints
    if let Some(map) = value.as_object() {
        if let Some(required) = obj.get("required").and_then(|v| v.as_array()) {
            for req in required.iter().filter_map(|v| v.as_str()) {
                if !map.contains_key(req) {
                    errors.push(format!("{path}: missing required property '{req}'"));
                }
            }
        }
        let props = obj.get("properties").and_then(|v| v.as_object());
        if let Some(props_map) = props {
            for (key, prop_schema) in props_map {
                if let Some(prop_val) = map.get(key) {
                    let child_path = format!("{path}.{key}");
                    validate_node(prop_val, prop_schema, root, &child_path, depth + 1, errors);
                }
            }
        }
        if let Some(add_props) = obj.get("additionalProperties") {
            for (key, prop_val) in map {
                let is_defined = props.is_some_and(|p| p.contains_key(key));
                if !is_defined {
                    let child_path = format!("{path}.{key}");
                    match add_props {
                        Value::Bool(false) => {
                            errors.push(format!(
                                "{child_path}: additional property '{key}' is not allowed"
                            ));
                        }
                        Value::Bool(true) => {}
                        sub_schema => {
                            validate_node(
                                prop_val,
                                sub_schema,
                                root,
                                &child_path,
                                depth + 1,
                                errors,
                            );
                        }
                    }
                }
            }
        }
    }

    // Combinators: `allOf`, `anyOf`, `oneOf`, `not`
    if let Some(all_of) = obj.get("allOf").and_then(|v| v.as_array()) {
        for sub in all_of {
            validate_node(value, sub, root, path, depth + 1, errors);
        }
    }
    if let Some(any_of) = obj.get("anyOf").and_then(|v| v.as_array()) {
        let mut matched = false;
        for sub in any_of {
            let mut sub_errors = Vec::new();
            validate_node(value, sub, root, path, depth + 1, &mut sub_errors);
            if sub_errors.is_empty() {
                matched = true;
                break;
            }
        }
        if !matched {
            errors.push(format!(
                "{path}: value does not match any schema in `anyOf`"
            ));
        }
    }
    if let Some(one_of) = obj.get("oneOf").and_then(|v| v.as_array()) {
        let mut match_count = 0usize;
        for sub in one_of {
            let mut sub_errors = Vec::new();
            validate_node(value, sub, root, path, depth + 1, &mut sub_errors);
            if sub_errors.is_empty() {
                match_count += 1;
            }
        }
        if match_count != 1 {
            errors.push(format!(
                "{path}: value must match exactly 1 schema in `oneOf`, matched {match_count}"
            ));
        }
    }
    if let Some(not_schema) = obj.get("not") {
        let mut sub_errors = Vec::new();
        validate_node(value, not_schema, root, path, depth + 1, &mut sub_errors);
        if sub_errors.is_empty() {
            errors.push(format!("{path}: value must not match schema in `not`"));
        }
    }
}

fn resolve_local_ref<'a>(root: &'a Value, ref_str: &str) -> Option<&'a Value> {
    if ref_str == "#" {
        return Some(root);
    }
    let pointer = ref_str.strip_prefix('#')?;
    if !pointer.starts_with('/') {
        return None;
    }
    let mut cur = root;
    for raw_seg in pointer[1..].split('/') {
        let seg = raw_seg.replace("~1", "/").replace("~0", "~");
        cur = match cur {
            Value::Object(map) => map.get(&seg)?,
            Value::Array(arr) => arr.get(seg.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn matches_json_type(value: &Value, type_spec: &Value) -> bool {
    match type_spec {
        Value::String(t) => matches_single_type(value, t),
        Value::Array(list) => list
            .iter()
            .filter_map(|v| v.as_str())
            .any(|t| matches_single_type(value, t)),
        _ => true,
    }
}

fn matches_single_type(value: &Value, expected: &str) -> bool {
    match expected {
        "null" => value.is_null(),
        "boolean" => value.is_boolean(),
        "string" => value.is_string(),
        "array" => value.is_array(),
        "object" => value.is_object(),
        "number" => value.is_number(),
        "integer" => {
            if value.is_i64() || value.is_u64() {
                true
            } else if let Some(f) = value.as_f64() {
                f.is_finite() && f.fract() == 0.0
            } else {
                false
            }
        }
        _ => true,
    }
}

fn json_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(n) if n.is_i64() || n.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::is_transient_error;
    use crate::utils::classify_error;

    #[test]
    fn test_parse_shorthand_schema_all_required_and_optional() {
        let rf = parse_schema_spec(
            "type:str, breaking:bool, severity:str[low|mid|high], files:str[], score:num",
        )
        .unwrap();
        let ResponseFormat::JsonSchema {
            name,
            schema,
            strict,
        } = rf
        else {
            panic!("expected JsonSchema");
        };
        assert_eq!(name, "response");
        assert!(strict);
        assert_eq!(schema["type"], "object");
        assert_eq!(schema["additionalProperties"], false);
        assert_eq!(schema["properties"]["type"]["type"], "string");
        assert_eq!(schema["properties"]["breaking"]["type"], "boolean");
        assert_eq!(
            schema["properties"]["severity"]["enum"],
            json!(["low", "mid", "high"])
        );
        assert_eq!(schema["properties"]["files"]["type"], "array");
        assert_eq!(schema["properties"]["files"]["items"]["type"], "string");
        assert_eq!(schema["properties"]["score"]["type"], "number");
        assert_eq!(schema["required"].as_array().unwrap().len(), 5);

        // Optional field disables OpenAI strict mode
        let rf_opt = parse_schema_spec("summary:str, note?:str").unwrap();
        let ResponseFormat::JsonSchema { schema, strict, .. } = rf_opt else {
            panic!("expected JsonSchema");
        };
        assert!(!strict);
        assert_eq!(schema["required"], json!(["summary"]));
    }

    #[test]
    fn test_parse_inline_and_file_schema_and_errors() {
        let inline = parse_schema_spec(
            r#"{"title":"Commit Check","type":"object","properties":{"ok":{"type":"boolean"}},"required":["ok"],"additionalProperties":false}"#,
        )
        .unwrap();
        let ResponseFormat::JsonSchema { name, strict, .. } = inline else {
            panic!("expected JsonSchema");
        };
        assert_eq!(name, "Commit_Check");
        assert!(strict);

        // Missing .json file should fail with InvalidInput (exit code 2)
        let err = parse_schema_spec("nonexistent_schema_file.json").unwrap_err();
        let (code, _) = classify_error(&err, None, is_transient_error);
        assert_eq!(code, AppExitCode::InvalidInput);

        // Duplicate shorthand field
        let dup = parse_schema_spec("a:str, a:int").unwrap_err();
        assert_eq!(
            classify_error(&dup, None, is_transient_error).0,
            AppExitCode::InvalidInput
        );
    }

    #[test]
    fn test_extract_json_candidate_strips_think_fences_and_prose() {
        let raw = "<think>reasoning here</think>\nHere is the result:\n```json\n{\"ok\": true, \"items\": [1, 2]}\n```\nHope that helps!";
        let extracted = extract_json_candidate(raw);
        let parsed: Value = serde_json::from_str(&extracted).unwrap();
        assert_eq!(parsed, json!({"ok": true, "items": [1, 2]}));

        let prose_only = "Sure! {\"msg\": \"hello } world\", \"n\": 3} done.";
        let extracted2 = extract_json_candidate(prose_only);
        assert_eq!(
            serde_json::from_str::<Value>(&extracted2).unwrap(),
            json!({"msg": "hello } world", "n": 3})
        );
    }

    #[test]
    fn test_validate_json_value_constraints_and_refs() {
        let schema = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "$defs": {
                "tag": { "type": "string", "minLength": 2, "pattern": "^[a-z-]+$" }
            },
            "type": "object",
            "properties": {
                "severity": { "type": "string", "enum": ["low", "mid", "high"] },
                "count": { "type": "integer", "minimum": 1, "maximum": 10 },
                "tags": { "type": "array", "items": { "$ref": "#/$defs/tag" }, "uniqueItems": true }
            },
            "required": ["severity", "count"],
            "additionalProperties": false
        });

        let ok_val = json!({"severity": "high", "count": 3, "tags": ["ci", "rust-cli"]});
        assert!(validate_json_value(&ok_val, &schema).is_ok());

        let bad_val = json!({
            "severity": "urgent",
            "count": 0,
            "tags": ["A", "A"],
            "extra": true
        });
        let errs = validate_json_value(&bad_val, &schema).unwrap_err();
        assert!(errs.iter().any(|e| e.contains("$.severity")));
        assert!(errs.iter().any(|e| e.contains("$.count")));
        assert!(errs.iter().any(|e| e.contains("$.tags")));
        assert!(errs.iter().any(|e| e.contains("$.extra")));

        // Gemini sanitizer strips `$schema`
        let gemini_schema = sanitize_schema_for_gemini(&schema);
        assert!(gemini_schema.get("$schema").is_none());
        assert!(gemini_schema.get("properties").is_some());
    }

    #[test]
    fn test_response_format_validate_raw_output() {
        let rf = parse_schema_spec("ok:bool, summary:str").unwrap();
        let valid = rf
            .validate_raw_output("```json\n{\"ok\": true, \"summary\": \"pass\"}\n```")
            .unwrap();
        assert_eq!(valid["ok"], true);

        let invalid = rf.validate_raw_output("{\"ok\": \"yes\"}").unwrap_err();
        assert!(invalid.iter().any(|e| e.contains("$.ok")));
        assert!(invalid
            .iter()
            .any(|e| e.contains("missing required property 'summary'")));

        assert!(ResponseFormat::JsonObject
            .validate_raw_output("{\"a\":1}")
            .is_ok());
        assert!(ResponseFormat::JsonObject
            .validate_raw_output("\"just a string\"")
            .is_err());
    }

    #[test]
    fn test_collect_unsupported_keywords_ignores_annotations_and_flags_assertions() {
        let schema = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "title": "User",
            "description": "Annotation only",
            "type": "object",
            "properties": {
                "email": { "type": "string", "format": "email" },
                "ext": { "$ref": "https://example.com/common.json" },
                "local": { "$ref": "#/$defs/name" }
            },
            "if": { "required": ["email"] },
            "then": { "minProperties": 1 },
            "$defs": {
                "name": { "type": "string" }
            }
        });
        let unsupported = collect_unsupported_keywords(&schema);
        assert!(unsupported.contains(&"format".to_string()));
        assert!(unsupported.contains(&"if".to_string()));
        assert!(unsupported.contains(&"then".to_string()));
        assert!(unsupported.contains(&"minProperties".to_string()));
        assert!(unsupported.contains(&"$ref(https://example.com/common.json)".to_string()));
        assert!(!unsupported.contains(&"title".to_string()));
        assert!(!unsupported.contains(&"description".to_string()));
        assert!(!unsupported.contains(&"$schema".to_string()));
    }

    #[test]
    fn test_is_response_format_unsupported_error_detects_lm_studio_and_others() {
        use crate::client::is_response_format_unsupported_error;
        let lm_studio = anyhow!("'response_format.type' must be 'json_schema' or 'text'");
        assert!(is_response_format_unsupported_error(&lm_studio));

        let gemini_err = anyhow!("Unknown name \"responseJsonSchema\" at 'generation_config'");
        assert!(is_response_format_unsupported_error(&gemini_err));

        let json_schema_err = anyhow!("json_schema is not supported by this model");
        assert!(is_response_format_unsupported_error(&json_schema_err));

        let unrelated = anyhow!("HTTP status: 429 too many requests");
        assert!(!is_response_format_unsupported_error(&unrelated));

        let transient_mentioning_rf =
            anyhow!("HTTP status: 503 temporarily unavailable while handling response_format");
        assert!(!is_response_format_unsupported_error(
            &transient_mentioning_rf
        ));
    }
}
