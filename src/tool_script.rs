use crate::function::{FunctionDeclaration, JsonSchema, ToolBuildMeta, ToolOutputMode, ToolSource};

use anyhow::{anyhow, bail, Context, Result};
use indexmap::IndexMap;
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
};

/// Maximum bytes read from the top of a script file when scanning for tool metadata.
/// Keeps startup scanning strictly bounded without needing any on-disk cache.
pub const SCRIPT_HEADER_MAX_BYTES: usize = 8 * 1024;

/// Script extensions auto-discovered under `functions/tools/` when carrying `@tool` or `/// aichat-tool`.
pub const DISCOVERABLE_SCRIPT_EXTS: &[&str] =
    &[".py", ".ps1", ".sh", ".js", ".mjs", ".cjs", ".cmd", ".bat"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolLoadWarning {
    pub path: PathBuf,
    pub line: Option<usize>,
    pub message: String,
}

impl std::fmt::Display for ToolLoadWarning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(l) => write!(f, "{}:{}: {}", self.path.display(), l, self.message),
            None => write!(f, "{}: {}", self.path.display(), self.message),
        }
    }
}

#[derive(Debug)]
pub enum ScriptParseOutcome {
    /// File does not carry an explicit `@tool` or `/// aichat-tool` opt-in marker; skip silently.
    NotATool,
    /// Successfully parsed into a `FunctionDeclaration`.
    Parsed(Box<FunctionDeclaration>),
    /// Opt-in marker was present, but metadata had a syntax/schema error.
    Invalid(ToolLoadWarning),
}

#[derive(Debug, Clone)]
pub struct DeclarativeInvocation {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    pub extra_envs: HashMap<String, String>,
    pub stdin_data: Option<String>,
    pub output_mode: ToolOutputMode,
}

pub fn is_discoverable_script_path(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let dot_ext = format!(".{}", ext.to_ascii_lowercase());
    DISCOVERABLE_SCRIPT_EXTS.contains(&dot_ext.as_str())
}

/// Read at most `SCRIPT_HEADER_MAX_BYTES` from a script file and attempt to parse
/// its embedded `@tool` line tags or `/// aichat-tool` YAML block.
pub fn parse_script_file(path: &Path) -> ScriptParseOutcome {
    let file = match File::open(path) {
        Ok(f) => f,
        Err(err) => {
            return ScriptParseOutcome::Invalid(ToolLoadWarning {
                path: path.to_path_buf(),
                line: None,
                message: format!("Failed to read script: {err}"),
            });
        }
    };
    let mut buf = Vec::with_capacity(2048);
    if let Err(err) = file
        .take(SCRIPT_HEADER_MAX_BYTES as u64)
        .read_to_end(&mut buf)
    {
        return ScriptParseOutcome::Invalid(ToolLoadWarning {
            path: path.to_path_buf(),
            line: None,
            message: format!("Failed to read script header: {err}"),
        });
    }
    let header = String::from_utf8_lossy(&buf);
    let default_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("tool")
        .to_string();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    parse_script_header(&header, path, &default_name, &ext)
}

/// Pure text header parser for script tools (unit-testable without disk I/O).
pub fn parse_script_header(
    header: &str,
    path: &Path,
    default_name: &str,
    ext: &str,
) -> ScriptParseOutcome {
    let content = header.strip_prefix('\u{FEFF}').unwrap_or(header);

    // 1. Try PEP 723-style embedded YAML block: `/// aichat-tool` ... `///`
    if let Some(res) = try_parse_yaml_block(content, path, default_name, ext) {
        return res;
    }

    // 2. Try unified line-tag style: `@tool` + `@describe` + `@param` + `@output`
    try_parse_line_tags(content, path, default_name, ext)
}

/// Strip a leading comment marker appropriate for the script extension.
/// Returns `Some(comment_body)` if the line is a comment, or `None` if it is code/blank.
fn strip_comment_prefix<'a>(line: &'a str, ext: &str) -> Option<&'a str> {
    let trimmed = line.trim_start();
    match ext {
        "js" | "mjs" | "cjs" => trimmed
            .strip_prefix("//")
            .map(|s| s.strip_prefix(' ').unwrap_or(s)),
        "cmd" | "bat" => {
            if let Some(rest) = trimmed.strip_prefix("::") {
                return Some(rest.strip_prefix(' ').unwrap_or(rest));
            }
            if trimmed.len() >= 3 && trimmed[..3].eq_ignore_ascii_case("rem") {
                let rest = &trimmed[3..];
                if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                    return Some(rest.trim_start());
                }
            }
            None
        }
        _ => trimmed
            .strip_prefix('#')
            .map(|s| s.strip_prefix(' ').unwrap_or(s)),
    }
}

fn is_skippable_preamble(line: &str, ext: &str) -> bool {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return true;
    }
    if trimmed.starts_with("#!") {
        return true;
    }
    if matches!(ext, "cmd" | "bat") {
        let lower = trimmed.to_ascii_lowercase();
        if lower == "@echo off"
            || lower == "echo off"
            || lower.starts_with("setlocal")
            || lower.starts_with("chcp ")
        {
            return true;
        }
    }
    false
}

fn try_parse_yaml_block(
    content: &str,
    path: &Path,
    default_name: &str,
    ext: &str,
) -> Option<ScriptParseOutcome> {
    let mut start_line: Option<usize> = None;
    let mut yaml_lines: Vec<String> = Vec::new();
    let mut closed = false;

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        if start_line.is_none() {
            if let Some(body) = strip_comment_prefix(raw_line, ext) {
                let marker = body.trim();
                if marker == "/// aichat-tool" || marker == "/// aichat" {
                    start_line = Some(line_no);
                }
            } else if !is_skippable_preamble(raw_line, ext) {
                // Reached executable code before any YAML block
                break;
            }
        } else if let Some(body) = strip_comment_prefix(raw_line, ext) {
            if body.trim() == "///" {
                closed = true;
                break;
            }
            yaml_lines.push(body.to_string());
        } else {
            return Some(ScriptParseOutcome::Invalid(ToolLoadWarning {
                path: path.to_path_buf(),
                line: Some(line_no),
                message: "Unclosed `/// aichat-tool` block (expected closing `///` comment)".into(),
            }));
        }
    }

    let start = start_line?;
    if !closed {
        return Some(ScriptParseOutcome::Invalid(ToolLoadWarning {
            path: path.to_path_buf(),
            line: Some(start),
            message: "Unclosed `/// aichat-tool` block (missing closing `///` within header)"
                .into(),
        }));
    }

    let yaml_src = yaml_lines.join("\n");
    let raw_val: Value = match serde_yaml::from_str(&yaml_src) {
        Ok(v) => v,
        Err(err) => {
            return Some(ScriptParseOutcome::Invalid(ToolLoadWarning {
                path: path.to_path_buf(),
                line: Some(start),
                message: format!("Invalid YAML in `/// aichat-tool` block: {err}"),
            }));
        }
    };

    match build_decl_from_yaml_value(raw_val, path, default_name) {
        Ok(decl) => Some(ScriptParseOutcome::Parsed(Box::new(decl))),
        Err(err) => Some(ScriptParseOutcome::Invalid(ToolLoadWarning {
            path: path.to_path_buf(),
            line: Some(start),
            message: format!("{err:#}"),
        })),
    }
}

fn build_decl_from_yaml_value(
    val: Value,
    path: &Path,
    default_name: &str,
) -> Result<FunctionDeclaration> {
    let obj = val
        .as_object()
        .ok_or_else(|| anyhow!("`/// aichat-tool` block must be a YAML mapping"))?;

    let name = obj
        .get("name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(default_name)
        .to_string();
    validate_tool_ident(&name)?;

    let description = obj
        .get("description")
        .or_else(|| obj.get("describe"))
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow!("Missing required `description` in `/// aichat-tool` block"))?
        .to_string();

    let output_mode = obj
        .get("output")
        .and_then(|v| v.as_str())
        .map(parse_output_mode)
        .transpose()?
        .unwrap_or(ToolOutputMode::Auto);

    let parameters = match obj.get("parameters") {
        None | Some(Value::Null) => JsonSchema {
            type_value: Some("object".into()),
            properties: Some(IndexMap::new()),
            ..Default::default()
        },
        Some(p_val) => parse_yaml_parameters(p_val)?,
    };

    Ok(FunctionDeclaration {
        name,
        description,
        parameters,
        agent: false,
        tool_meta: None,
        source: ToolSource::Script {
            path: path.to_path_buf(),
        },
        output_mode,
    })
}

fn parse_yaml_parameters(val: &Value) -> Result<JsonSchema> {
    let obj = val
        .as_object()
        .ok_or_else(|| anyhow!("`parameters` must be a mapping"))?;

    // Full JSON Schema form: `{ type: object, properties: { ... }, required: [...] }`
    if obj.get("properties").is_some()
        && obj
            .get("type")
            .and_then(|v| v.as_str())
            .map(|t| t == "object")
            .unwrap_or(true)
    {
        let mut schema: JsonSchema =
            serde_json::from_value(val.clone()).context("Invalid JSON Schema in `parameters`")?;
        if schema.type_value.is_none() {
            schema.type_value = Some("object".into());
        }
        return Ok(schema);
    }

    // Concise shorthand map:
    // parameters:
    //   city: { type: string, required: true, description: "City name" }
    //   days: { type: integer, default: 3 }
    let mut properties = IndexMap::new();
    let mut required = Vec::new();
    for (pname, pspec) in obj {
        validate_tool_ident(pname)?;
        match pspec {
            Value::String(desc) => {
                properties.insert(
                    pname.clone(),
                    JsonSchema {
                        type_value: Some("string".into()),
                        description: Some(desc.clone()),
                        ..Default::default()
                    },
                );
            }
            Value::Object(map) => {
                let raw_type = map.get("type").and_then(|v| v.as_str()).unwrap_or("string");
                let mut schema = parse_type_spec_to_schema(raw_type)?;
                if let Some(desc) = map.get("description").and_then(|v| v.as_str()) {
                    schema.description = Some(desc.to_string());
                }
                if let Some(def) = map.get("default") {
                    if !def.is_null() {
                        schema.default = Some(def.clone());
                    }
                }
                if let Some(enum_arr) = map.get("enum").and_then(|v| v.as_array()) {
                    let vals: Vec<String> = enum_arr
                        .iter()
                        .map(|v| match v {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        })
                        .collect();
                    if !vals.is_empty() {
                        schema.enum_value = Some(vals);
                    }
                }
                if let Some(items_val) = map.get("items") {
                    let item_schema: JsonSchema = serde_json::from_value(items_val.clone())
                        .with_context(|| {
                            format!("Invalid `items` schema for parameter '{pname}'")
                        })?;
                    schema.items = Some(Box::new(item_schema));
                }
                if map
                    .get("required")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    required.push(pname.clone());
                }
                properties.insert(pname.clone(), schema);
            }
            _ => bail!("Parameter '{pname}' must be a mapping or description string"),
        }
    }

    Ok(JsonSchema {
        type_value: Some("object".into()),
        properties: Some(properties),
        required: if required.is_empty() {
            None
        } else {
            Some(required)
        },
        ..Default::default()
    })
}

fn try_parse_line_tags(
    content: &str,
    path: &Path,
    default_name: &str,
    ext: &str,
) -> ScriptParseOutcome {
    let mut has_tool_marker = false;
    let mut tool_marker_line: Option<usize> = None;
    let mut name = default_name.to_string();
    let mut description_lines: Vec<String> = Vec::new();
    let mut output_mode = ToolOutputMode::Auto;
    let mut properties: IndexMap<String, JsonSchema> = IndexMap::new();
    let mut required: Vec<String> = Vec::new();

    for (idx, raw_line) in content.lines().enumerate() {
        let line_no = idx + 1;
        let Some(body) = strip_comment_prefix(raw_line, ext) else {
            if is_skippable_preamble(raw_line, ext) {
                continue;
            }
            // Stop scanning once real executable code starts
            break;
        };

        let trimmed = body.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(rest) = strip_tag(trimmed, "@tool") {
            has_tool_marker = true;
            if tool_marker_line.is_none() {
                tool_marker_line = Some(line_no);
            }
            if !rest.is_empty() {
                description_lines.push(rest.to_string());
            }
            continue;
        }

        if !has_tool_marker {
            // Keep scanning header comments until we find `@tool` or hit code
            continue;
        }

        if let Some(rest) = strip_tag(trimmed, "@name") {
            if rest.is_empty() {
                return ScriptParseOutcome::Invalid(ToolLoadWarning {
                    path: path.to_path_buf(),
                    line: Some(line_no),
                    message: "@name requires a tool name".into(),
                });
            }
            if let Err(err) = validate_tool_ident(rest) {
                return ScriptParseOutcome::Invalid(ToolLoadWarning {
                    path: path.to_path_buf(),
                    line: Some(line_no),
                    message: format!("Invalid @name '{rest}': {err}"),
                });
            }
            name = rest.to_string();
        } else if let Some(rest) =
            strip_tag(trimmed, "@describe").or_else(|| strip_tag(trimmed, "@description"))
        {
            if !rest.is_empty() {
                description_lines.push(rest.to_string());
            }
        } else if let Some(rest) = strip_tag(trimmed, "@output") {
            match parse_output_mode(rest) {
                Ok(mode) => output_mode = mode,
                Err(err) => {
                    return ScriptParseOutcome::Invalid(ToolLoadWarning {
                        path: path.to_path_buf(),
                        line: Some(line_no),
                        message: format!("{err}"),
                    });
                }
            }
        } else if let Some(rest) = strip_tag(trimmed, "@param") {
            match parse_param_tag_line(rest) {
                Ok((pname, schema, is_req)) => {
                    if properties.contains_key(&pname) {
                        return ScriptParseOutcome::Invalid(ToolLoadWarning {
                            path: path.to_path_buf(),
                            line: Some(line_no),
                            message: format!("Duplicate @param '{pname}'"),
                        });
                    }
                    properties.insert(pname.clone(), schema);
                    if is_req {
                        required.push(pname);
                    }
                }
                Err(err) => {
                    return ScriptParseOutcome::Invalid(ToolLoadWarning {
                        path: path.to_path_buf(),
                        line: Some(line_no),
                        message: format!("Invalid @param: {err}"),
                    });
                }
            }
        }
    }

    if !has_tool_marker {
        return ScriptParseOutcome::NotATool;
    }

    let description = description_lines.join("\n").trim().to_string();
    if description.is_empty() {
        return ScriptParseOutcome::Invalid(ToolLoadWarning {
            path: path.to_path_buf(),
            line: tool_marker_line,
            message: "Found `@tool` marker but description is empty (use `@tool <desc>` or `@describe <desc>`)".into(),
        });
    }

    if let Err(err) = validate_tool_ident(&name) {
        return ScriptParseOutcome::Invalid(ToolLoadWarning {
            path: path.to_path_buf(),
            line: tool_marker_line,
            message: format!("Invalid tool name '{name}': {err}"),
        });
    }

    ScriptParseOutcome::Parsed(Box::new(FunctionDeclaration {
        name,
        description,
        parameters: JsonSchema {
            type_value: Some("object".into()),
            properties: Some(properties),
            required: if required.is_empty() {
                None
            } else {
                Some(required)
            },
            ..Default::default()
        },
        agent: false,
        tool_meta: None,
        source: ToolSource::Script {
            path: path.to_path_buf(),
        },
        output_mode,
    }))
}

fn strip_tag<'a>(trimmed: &'a str, tag: &str) -> Option<&'a str> {
    let rest = trimmed.strip_prefix(tag)?;
    if rest.is_empty() {
        Some("")
    } else if rest.starts_with(char::is_whitespace) || rest.starts_with(':') {
        let rest = rest.trim_start();
        let rest = rest.strip_prefix(':').map(str::trim_start).unwrap_or(rest);
        Some(rest)
    } else {
        None
    }
}

pub fn validate_tool_ident(name: &str) -> Result<()> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        bail!("use only ASCII letters, digits, '_' or '-'");
    }
    Ok(())
}

pub fn parse_output_mode(raw: &str) -> Result<ToolOutputMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "auto" => Ok(ToolOutputMode::Auto),
        "stdout" => Ok(ToolOutputMode::Stdout),
        "file" | "llm_output" => Ok(ToolOutputMode::File),
        other => bail!("unsupported output mode '{other}' (expected: auto, stdout, file)"),
    }
}

/// Parse a type specification string into a `JsonSchema`.
/// Supports:
/// - `str` / `string`
/// - `int` / `integer`
/// - `num` / `number` / `float` / `double`
/// - `bool` / `boolean`
/// - `str[a|b|c]` / `string[a|b|c]` / `[a|b|c]` (string enum)
/// - `list[str]` / `list[int]` / `list[num]` / `list[bool]` / `str[]` / `int[]` / `array`
pub fn parse_type_spec_to_schema(raw: &str) -> Result<JsonSchema> {
    let t = raw.trim();
    if t.is_empty() {
        return Ok(scalar_schema("string"));
    }

    // Enum: `[a|b|c]` or `str[a|b|c]` or `string[a|b|c]`
    if let Some(bracket_start) = t.find('[') {
        if t.ends_with(']') {
            let prefix = t[..bracket_start].trim().to_ascii_lowercase();
            let inner = t[bracket_start + 1..t.len() - 1].trim();

            if prefix == "list" || prefix == "array" {
                let item_type = if inner.is_empty() { "string" } else { inner };
                let item_schema = parse_type_spec_to_schema(item_type)?;
                return Ok(JsonSchema {
                    type_value: Some("array".into()),
                    items: Some(Box::new(item_schema)),
                    ..Default::default()
                });
            }

            if inner.is_empty() {
                // `str[]`, `int[]`, `num[]`, `bool[]`
                let item_schema = parse_type_spec_to_schema(&prefix)?;
                return Ok(JsonSchema {
                    type_value: Some("array".into()),
                    items: Some(Box::new(item_schema)),
                    ..Default::default()
                });
            }

            if prefix.is_empty() || prefix == "str" || prefix == "string" || prefix == "enum" {
                let vals: Vec<String> = inner
                    .split('|')
                    .map(|v| v.trim().trim_matches('\'').trim_matches('"').to_string())
                    .filter(|v| !v.is_empty())
                    .collect();
                if vals.is_empty() {
                    bail!("enum type '{t}' must contain at least one value");
                }
                return Ok(JsonSchema {
                    type_value: Some("string".into()),
                    enum_value: Some(vals),
                    ..Default::default()
                });
            }
        }
    }

    match t.to_ascii_lowercase().as_str() {
        "str" | "s" | "string" => Ok(scalar_schema("string")),
        "int" | "i" | "integer" => Ok(scalar_schema("integer")),
        "num" | "n" | "f" | "float" | "double" | "number" => Ok(scalar_schema("number")),
        "bool" | "b" | "boolean" => Ok(scalar_schema("boolean")),
        "array" | "list" => Ok(JsonSchema {
            type_value: Some("array".into()),
            items: Some(Box::new(scalar_schema("string"))),
            ..Default::default()
        }),
        other => bail!(
            "unsupported type '{other}' (supported: str/int/num/bool, str[a|b], list[str], str[])"
        ),
    }
}

fn scalar_schema(ty: &str) -> JsonSchema {
    JsonSchema {
        type_value: Some(ty.to_string()),
        ..Default::default()
    }
}

/// Format a `JsonSchema` back into compact notation (e.g. `str`, `int`, `str[a|b]`, `list[str]`).
pub fn format_schema_type_compact(schema: &JsonSchema) -> String {
    if let Some(vals) = &schema.enum_value {
        if !vals.is_empty() {
            return format!("str[{}]", vals.join("|"));
        }
    }
    match schema.type_value.as_deref().unwrap_or("string") {
        "string" => "str".into(),
        "integer" => "int".into(),
        "number" => "num".into(),
        "boolean" => "bool".into(),
        "array" => {
            let inner = schema
                .items
                .as_deref()
                .map(format_schema_type_compact)
                .unwrap_or_else(|| "str".into());
            format!("list[{inner}]")
        }
        other => other.to_string(),
    }
}

/// Parse one `@param` line (after stripping `@param`):
/// Examples:
/// - `city: str! 城市名称`
/// - `city!: str 城市名称`
/// - `days: int = 3 预报天数`
/// - `unit: str[celsius|fahrenheit] = celsius 温度单位`
/// - `tags: list[str] 过滤标签`
/// - `verbose: bool = false 输出详情`
/// - `query! 搜索关键词`
fn parse_param_tag_line(raw: &str) -> Result<(String, JsonSchema, bool)> {
    let s = raw.trim();
    if s.is_empty() {
        bail!("expected parameter name");
    }

    // 1. Read parameter name (up to whitespace, `:`, or `!`)
    let mut name_end = 0;
    for (i, ch) in s.char_indices() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            name_end = i + ch.len_utf8();
        } else {
            break;
        }
    }
    if name_end == 0 {
        bail!("invalid parameter name in '{s}'");
    }
    let name = s[..name_end].to_string();
    validate_tool_ident(&name)?;
    let mut rest = &s[name_end..];
    let mut required = false;

    if let Some(after_bang) = rest.strip_prefix('!') {
        required = true;
        rest = after_bang;
    }

    // 2. Optional `: <type_spec>[!]`
    let mut rest_trimmed = rest.trim_start();
    let mut schema = if let Some(after_colon) = rest_trimmed.strip_prefix(':') {
        let after_colon = after_colon.trim_start();
        let (type_tok, remainder) = take_type_token(after_colon);
        if type_tok.is_empty() {
            bail!("missing type after ':' for parameter '{name}'");
        }
        let (clean_type, type_req) = if let Some(stripped) = type_tok.strip_suffix('!') {
            (stripped, true)
        } else {
            (type_tok, false)
        };
        if type_req {
            required = true;
        }
        rest_trimmed = remainder.trim_start();
        parse_type_spec_to_schema(clean_type)?
    } else {
        scalar_schema("string")
    };

    // 3. Optional `= <default>`
    if let Some(after_eq) = rest_trimmed.strip_prefix('=') {
        let after_eq = after_eq.trim_start();
        let (default_tok, remainder) = take_default_token(after_eq)?;
        let default_val = parse_typed_default(&default_tok, &schema)?;
        schema.default = Some(default_val);
        rest_trimmed = remainder.trim_start();
    }

    // 4. Optional description
    let desc = rest_trimmed.trim();
    schema.description = Some(if desc.is_empty() {
        name.clone()
    } else {
        desc.to_string()
    });

    Ok((name, schema, required))
}

fn take_type_token(s: &str) -> (&str, &str) {
    let mut depth = 0usize;
    let mut end = s.len();
    for (i, ch) in s.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            c if c.is_whitespace() && depth == 0 => {
                end = i;
                break;
            }
            '=' if depth == 0 => {
                end = i;
                break;
            }
            _ => {}
        }
    }
    (&s[..end], &s[end..])
}

fn take_default_token(s: &str) -> Result<(String, &str)> {
    if s.is_empty() {
        bail!("expected default value after '='");
    }
    let first = s.chars().next().unwrap();
    if first == '"' || first == '\'' {
        let mut out = String::new();
        let mut escaped = false;
        for (i, ch) in s[1..].char_indices() {
            if escaped {
                out.push(ch);
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == first {
                return Ok((out, &s[1 + i + ch.len_utf8()..]));
            } else {
                out.push(ch);
            }
        }
        bail!("unterminated quoted default value");
    }
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    Ok((s[..end].to_string(), &s[end..]))
}

pub fn parse_typed_default(raw: &str, schema: &JsonSchema) -> Result<Value> {
    let trimmed = raw.trim();
    match schema.type_value.as_deref().unwrap_or("string") {
        "integer" => {
            let v: i64 = trimmed
                .parse()
                .map_err(|_| anyhow!("default value '{trimmed}' must be an integer"))?;
            Ok(json!(v))
        }
        "number" => {
            let v: f64 = trimmed
                .parse()
                .map_err(|_| anyhow!("default value '{trimmed}' must be a number"))?;
            if !v.is_finite() {
                bail!("default number must be finite");
            }
            Ok(json!(v))
        }
        "boolean" => match trimmed.to_ascii_lowercase().as_str() {
            "true" | "t" | "1" | "y" | "yes" | "是" => Ok(Value::Bool(true)),
            "false" | "f" | "0" | "n" | "no" | "否" => Ok(Value::Bool(false)),
            _ => bail!("default value '{trimmed}' must be a boolean (true/false)"),
        },
        "array" => {
            if trimmed.starts_with('[') {
                let v: Value = serde_json::from_str(trimmed)
                    .map_err(|_| anyhow!("invalid JSON array default '{trimmed}'"))?;
                if !v.is_array() {
                    bail!("default value '{trimmed}' must be a JSON array");
                }
                Ok(v)
            } else {
                let items: Vec<Value> = trimmed
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .map(|s| Value::String(s.to_string()))
                    .collect();
                Ok(Value::Array(items))
            }
        }
        _ => {
            if let Some(vals) = &schema.enum_value {
                if !vals.iter().any(|v| v == trimmed) {
                    bail!(
                        "default value '{trimmed}' is not in enum [{}]",
                        vals.join("|")
                    );
                }
            }
            Ok(Value::String(trimmed.to_string()))
        }
    }
}

// =============================================================================
// Rust-Native Declarative CLI Resolution & Execution
// =============================================================================

/// Parse a user-supplied command line into argv tokens without mangling Windows backslashes.
/// If the entire trimmed input points to an existing file (even with spaces), keeps it as one token.
pub fn parse_command_tokens(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return vec![];
    }
    let unquoted = trimmed.trim_matches('"').trim_matches('\'');
    if !unquoted.is_empty() && Path::new(unquoted).is_file() {
        return vec![unquoted.to_string()];
    }

    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in trimmed.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None => match ch {
                '"' | '\'' => quote = Some(ch),
                c if c.is_whitespace() => {
                    if !current.is_empty() {
                        tokens.push(std::mem::take(&mut current));
                    }
                }
                c => current.push(c),
            },
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// Prefer a project-local `.venv`/`venv` Python interpreter near `script_path` before falling back
/// to the system `python`/`python3` on PATH.
pub fn detect_python_for_script(script_path: &Path) -> String {
    if let Some(dir) = script_path.parent() {
        let mut search_dirs = vec![dir.to_path_buf()];
        if let Some(parent) = dir.parent() {
            search_dirs.push(parent.to_path_buf());
        }
        for base in search_dirs {
            for venv in [".venv", "venv"] {
                #[cfg(windows)]
                let candidate = base.join(venv).join("Scripts").join("python.exe");
                #[cfg(not(windows))]
                let candidate = base.join(venv).join("bin").join("python");
                if candidate.is_file() {
                    return candidate.to_string_lossy().to_string();
                }
                #[cfg(not(windows))]
                {
                    let candidate3 = base.join(venv).join("bin").join("python3");
                    if candidate3.is_file() {
                        return candidate3.to_string_lossy().to_string();
                    }
                }
            }
        }
    }

    #[cfg(windows)]
    {
        if which::which("python").is_ok() {
            "python".into()
        } else if which::which("py").is_ok() {
            "py".into()
        } else {
            "python".into()
        }
    }
    #[cfg(not(windows))]
    {
        if which::which("python3").is_ok() {
            "python3".into()
        } else {
            "python".into()
        }
    }
}

/// Resolve a declarative CLI `command` string into `(program, initial_args)`.
/// If `interpreter` is explicitly provided (e.g. `D:\envs\tool\.venv\Scripts\python.exe`),
/// it is prepended directly instead of guessing an interpreter by extension.
pub fn resolve_command_program(
    raw_cmd: &str,
    interpreter: Option<&str>,
    base_dir: Option<&Path>,
) -> Result<(String, Vec<String>)> {
    let mut tokens = parse_command_tokens(raw_cmd);
    if tokens.is_empty() {
        bail!("Declarative CLI tool has empty `command`");
    }

    // If token[0] is a relative file path that exists relative to `base_dir`, resolve it.
    if let Some(dir) = base_dir {
        let first_path = Path::new(&tokens[0]);
        if first_path.is_relative() && first_path.components().count() > 1 {
            let joined = dir.join(first_path);
            if joined.is_file() {
                tokens[0] = joined.to_string_lossy().to_string();
            }
        }
    }

    if let Some(raw_interp) = interpreter.map(str::trim).filter(|s| !s.is_empty()) {
        let mut interp_tokens = parse_command_tokens(raw_interp);
        if !interp_tokens.is_empty() {
            if let Some(dir) = base_dir {
                let ip = Path::new(&interp_tokens[0]);
                if ip.is_relative() && ip.components().count() > 1 {
                    let joined = dir.join(ip);
                    if joined.is_file() {
                        interp_tokens[0] = joined.to_string_lossy().to_string();
                    }
                }
            }
            let program = interp_tokens.remove(0);
            let mut args = interp_tokens;
            args.extend(tokens);
            return Ok((program, args));
        }
    }

    let first = tokens[0].clone();
    let rest: Vec<String> = tokens.into_iter().skip(1).collect();
    let lower = first.to_ascii_lowercase();

    if lower.ends_with(".py") {
        let py = detect_python_for_script(Path::new(&first));
        let mut args = Vec::with_capacity(rest.len() + 2);
        if py == "py" {
            args.push("-3".into());
        }
        args.push(first);
        args.extend(rest);
        Ok((py, args))
    } else if lower.ends_with(".ps1") {
        let ps = if which::which("pwsh").is_ok() {
            "pwsh"
        } else {
            "powershell"
        };
        let mut args = vec![
            "-NoProfile".into(),
            "-ExecutionPolicy".into(),
            "Bypass".into(),
            "-File".into(),
            first,
        ];
        args.extend(rest);
        Ok((ps.into(), args))
    } else if lower.ends_with(".sh") {
        let mut args = vec![first];
        args.extend(rest);
        Ok(("bash".into(), args))
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") || lower.ends_with(".cjs") {
        let mut args = vec![first];
        args.extend(rest);
        Ok(("node".into(), args))
    } else if lower.ends_with(".cmd") || lower.ends_with(".bat") {
        #[cfg(windows)]
        {
            let mut args = vec!["/C".into(), first];
            args.extend(rest);
            Ok(("cmd".into(), args))
        }
        #[cfg(not(windows))]
        {
            Ok((first, rest))
        }
    } else {
        Ok((first, rest))
    }
}

fn check_token_available(tok: &str, base_dir: Option<&Path>) -> bool {
    let p = Path::new(tok);
    if p.components().count() > 1 || tok.contains('\\') || tok.contains('/') {
        if p.is_file() {
            return true;
        }
        if let Some(dir) = base_dir {
            if dir.join(p).is_file() {
                return true;
            }
        }
        return false;
    }
    which::which(tok).is_ok()
}

/// Check whether a declarative CLI tool's target command (and optional explicit interpreter)
/// appears available on this machine.
pub fn check_declarative_command_available(
    raw_cmd: &str,
    interpreter: Option<&str>,
    base_dir: Option<&Path>,
) -> bool {
    let tokens = parse_command_tokens(raw_cmd);
    let Some(first) = tokens.first() else {
        return false;
    };
    if let Some(raw_interp) = interpreter.map(str::trim).filter(|s| !s.is_empty()) {
        let interp_tokens = parse_command_tokens(raw_interp);
        let Some(interp_bin) = interp_tokens.first() else {
            return false;
        };
        if !check_token_available(interp_bin, base_dir) {
            return false;
        }
        // When interpreter is specified, `command`'s first token is usually a script path.
        let p = Path::new(first);
        if p.components().count() > 1 || first.contains('\\') || first.contains('/') {
            return p.is_file() || base_dir.map(|d| d.join(p).is_file()).unwrap_or(false);
        }
        return true;
    }
    check_token_available(first, base_dir)
}

/// Build the complete argv, cwd, env, and optional stdin payload for a declarative CLI tool.
pub fn build_declarative_cli_invocation(
    decl: &FunctionDeclaration,
    meta: &ToolBuildMeta,
    args_obj: &serde_json::Map<String, Value>,
    base_dir: Option<&Path>,
) -> Result<DeclarativeInvocation> {
    let raw_cmd = meta
        .effective_command()
        .ok_or_else(|| anyhow!("Tool '{}' has no `command` configured", decl.name))?;

    let (program, mut args) =
        resolve_command_program(raw_cmd, meta.interpreter.as_deref(), base_dir)?;
    args.extend(meta.args.iter().cloned());

    let mut stdin_data: Option<String> = None;

    if let Some(props) = &decl.parameters.properties {
        for (pname, schema) in props {
            let val = args_obj
                .get(pname)
                .filter(|v| !v.is_null())
                .or(schema.default.as_ref());

            let Some(val) = val else {
                continue;
            };

            if meta.stdin_param.as_deref() == Some(pname.as_str()) {
                stdin_data = Some(json_value_to_cli_string(val));
                continue;
            }

            let cli_flag = meta
                .cli_flags
                .get(pname)
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());

            let is_bool = schema.type_value.as_deref() == Some("boolean") || val.is_boolean();

            if is_bool {
                let b = match val {
                    Value::Bool(b) => *b,
                    Value::String(s) => matches!(
                        s.trim().to_ascii_lowercase().as_str(),
                        "true" | "1" | "yes" | "y"
                    ),
                    Value::Number(n) => n.as_i64().unwrap_or(0) != 0,
                    _ => false,
                };
                match cli_flag {
                    Some(flag) if flag.starts_with('!') => {
                        if !b {
                            let actual = flag.trim_start_matches('!').trim();
                            if !actual.is_empty() {
                                args.push(actual.to_string());
                            }
                        }
                    }
                    Some(flag) => {
                        if b {
                            args.push(flag.to_string());
                        }
                    }
                    None => {
                        args.push(if b { "true".into() } else { "false".into() });
                    }
                }
            } else if let Some(arr) = val.as_array() {
                for item in arr {
                    if item.is_null() {
                        continue;
                    }
                    let s = json_value_to_cli_string(item);
                    if s.is_empty() {
                        continue;
                    }
                    push_mapped_arg(&mut args, cli_flag, s);
                }
            } else {
                let s = json_value_to_cli_string(val);
                if !s.is_empty() {
                    push_mapped_arg(&mut args, cli_flag, s);
                }
            }
        }
    }

    let cwd = meta
        .cwd
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|raw_cwd| {
            let p = PathBuf::from(raw_cwd);
            if p.is_relative() {
                if let Some(dir) = base_dir {
                    return dir.join(p);
                }
            }
            p
        });

    let extra_envs: HashMap<String, String> = meta
        .env
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();

    let output_mode = meta
        .output
        .as_deref()
        .and_then(|s| parse_output_mode(s).ok())
        .unwrap_or(ToolOutputMode::Auto);

    Ok(DeclarativeInvocation {
        program,
        args,
        cwd,
        extra_envs,
        stdin_data,
        output_mode,
    })
}

fn push_mapped_arg(args: &mut Vec<String>, cli_flag: Option<&str>, val: String) {
    match cli_flag {
        Some(flag) if flag.ends_with('=') => {
            args.push(format!("{flag}{val}"));
        }
        Some(flag) => {
            args.push(flag.to_string());
            args.push(val);
        }
        None => {
            args.push(val);
        }
    }
}

fn json_value_to_cli_string(val: &Value) -> String {
    match val {
        Value::String(s) => s.clone(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_parse_line_tag_script_supports_enum_array_defaults_and_required() {
        let script = r#"#!/usr/bin/env python3
# -*- coding: utf-8 -*-
# @tool 查询指定城市的天气预报
# @param city: str! 城市名称
# @param days: int = 3 预报天数
# @param unit: str[celsius|fahrenheit] = celsius 温度单位
# @param tags: list[str] 附加过滤标签
# @param indices!: bool 输出生活指数
import os, json
print("hello")
"#;
        let path = PathBuf::from("functions/tools/weather.py");
        let outcome = parse_script_header(script, &path, "weather", "py");
        let ScriptParseOutcome::Parsed(decl) = outcome else {
            panic!("expected Parsed, got {outcome:?}");
        };
        assert_eq!(decl.name, "weather");
        assert_eq!(decl.description, "查询指定城市的天气预报");
        assert_eq!(decl.output_mode, ToolOutputMode::Auto);
        let props = decl.parameters.properties.as_ref().unwrap();
        assert_eq!(props.len(), 5);
        assert_eq!(props["city"].type_value.as_deref(), Some("string"));
        assert_eq!(props["days"].type_value.as_deref(), Some("integer"));
        assert_eq!(props["days"].default, Some(json!(3)));
        assert_eq!(
            props["unit"].enum_value.as_ref().unwrap(),
            &vec!["celsius".to_string(), "fahrenheit".to_string()]
        );
        assert_eq!(props["unit"].default, Some(json!("celsius")));
        assert_eq!(props["tags"].type_value.as_deref(), Some("array"));
        assert_eq!(
            props["tags"].items.as_ref().unwrap().type_value.as_deref(),
            Some("string")
        );
        let req = decl.parameters.required.as_ref().unwrap();
        assert_eq!(req, &vec!["city".to_string(), "indices".to_string()]);
    }

    #[test]
    fn test_parse_yaml_block_script_header() {
        let script = r#"#!/usr/bin/env bash
# /// aichat-tool
# name: git_recent
# description: Show recent git commits
# output: stdout
# parameters:
#   limit: { type: int, default: 10, description: "Max commit count" }
#   branch: { type: str, required: true, description: "Branch name" }
#   format: { type: str, enum: [oneline, short, full], default: oneline }
# ///
git log -n 10
"#;
        let path = PathBuf::from("functions/tools/git_log.sh");
        let ScriptParseOutcome::Parsed(decl) = parse_script_header(script, &path, "git_log", "sh")
        else {
            panic!("expected Parsed");
        };
        assert_eq!(decl.name, "git_recent");
        assert_eq!(decl.description, "Show recent git commits");
        assert_eq!(decl.output_mode, ToolOutputMode::Stdout);
        let props = decl.parameters.properties.as_ref().unwrap();
        assert_eq!(props["limit"].type_value.as_deref(), Some("integer"));
        assert_eq!(props["limit"].default, Some(json!(10)));
        assert_eq!(
            props["format"].enum_value.as_ref().unwrap(),
            &vec![
                "oneline".to_string(),
                "short".to_string(),
                "full".to_string()
            ]
        );
        assert_eq!(
            decl.parameters.required.as_ref().unwrap(),
            &vec!["branch".to_string()]
        );
    }

    #[test]
    fn test_unmarked_or_upstream_argc_scripts_are_ignored() {
        // Upstream llm-functions script uses `# @describe` without `@tool` -> must NOT be auto-registered.
        let upstream_sh = r#"#!/usr/bin/env bash
# @describe Demonstrate upstream llm-functions script
# @option --city! City name
echo "hi"
"#;
        let outcome = parse_script_header(
            upstream_sh,
            Path::new("functions/tools/demo_sh.sh"),
            "demo_sh",
            "sh",
        );
        assert!(matches!(outcome, ScriptParseOutcome::NotATool));

        // Plain helper script -> must NOT be auto-registered.
        let helper_py = "def helper(x):\n    return x + 1\n";
        let outcome2 = parse_script_header(
            helper_py,
            Path::new("functions/tools/utils.py"),
            "utils",
            "py",
        );
        assert!(matches!(outcome2, ScriptParseOutcome::NotATool));
    }

    #[test]
    fn test_invalid_tool_header_returns_warning_with_line_number() {
        let broken = "#!/usr/bin/env python3\n# @tool Broken tool\n# @param x: badtype desc\n";
        let outcome = parse_script_header(
            broken,
            Path::new("functions/tools/broken.py"),
            "broken",
            "py",
        );
        match outcome {
            ScriptParseOutcome::Invalid(w) => {
                assert_eq!(w.line, Some(3));
                assert!(w.message.contains("badtype"));
            }
            other => panic!("expected Invalid, got {other:?}"),
        }
    }

    #[test]
    fn test_js_and_cmd_comment_prefixes() {
        let js = "// @tool Sum two numbers\n// @param a: num! First\n// @param b: num! Second\nconsole.log(1);\n";
        let ScriptParseOutcome::Parsed(decl) =
            parse_script_header(js, Path::new("sum.js"), "sum", "js")
        else {
            panic!("expected js Parsed");
        };
        assert_eq!(decl.name, "sum");
        assert_eq!(decl.parameters.properties.as_ref().unwrap().len(), 2);

        let cmd = "@echo off\r\nREM @tool Check status\r\nREM @param host: str! Target host\r\necho ok\r\n";
        let ScriptParseOutcome::Parsed(decl2) =
            parse_script_header(cmd, Path::new("chk.cmd"), "chk", "cmd")
        else {
            panic!("expected cmd Parsed");
        };
        assert_eq!(decl2.name, "chk");
        assert_eq!(decl2.parameters.properties.as_ref().unwrap().len(), 1);
    }

    #[test]
    fn test_declarative_cli_invocation_flags_arrays_negated_bool_and_stdin() {
        let decl: FunctionDeclaration = serde_json::from_value(json!({
            "name": "grep_tool",
            "description": "Search text",
            "parameters": {
                "type": "object",
                "properties": {
                    "pattern": { "type": "string", "description": "Regex" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "cache": { "type": "boolean", "default": true },
                    "ratio": { "type": "number", "default": 0.5 },
                    "body": { "type": "string" }
                },
                "required": ["pattern"]
            },
            "x_tool": {
                "command": "rg --color never",
                "args": ["-n"],
                "cli_flags": {
                    "tags": "-g",
                    "cache": "!--no-cache",
                    "ratio": "--ratio="
                },
                "stdin_param": "body",
                "cwd": "subdir"
            }
        }))
        .unwrap();

        let meta = decl.tool_meta.as_ref().unwrap();
        let args_val = json!({
            "pattern": "TODO",
            "tags": ["*.rs", "*.toml"],
            "cache": false,
            "body": "line1\nline2"
        });
        let inv = build_declarative_cli_invocation(
            &decl,
            meta,
            args_val.as_object().unwrap(),
            Some(Path::new("/work")),
        )
        .unwrap();

        assert_eq!(inv.program, "rg");
        assert_eq!(
            inv.args,
            vec![
                "--color",
                "never",
                "-n",
                "TODO",
                "-g",
                "*.rs",
                "-g",
                "*.toml",
                "--no-cache",
                "--ratio=0.5"
            ]
        );
        assert_eq!(inv.stdin_data.as_deref(), Some("line1\nline2"));
        assert_eq!(inv.cwd, Some(PathBuf::from("/work").join("subdir")));
        assert_eq!(inv.output_mode, ToolOutputMode::Auto);
    }

    #[test]
    fn test_declarative_cli_explicit_interpreter_overrides_auto_detection() {
        let (prog, args) = resolve_command_program(
            "scripts/run.py --mode fast",
            Some("/custom/venv/bin/python -u"),
            Some(Path::new("/proj")),
        )
        .unwrap();
        assert_eq!(prog, "/custom/venv/bin/python");
        assert_eq!(args, vec!["-u", "scripts/run.py", "--mode", "fast"]);
    }

    #[test]
    fn test_detect_python_prefers_local_venv() {
        let tmp = std::env::temp_dir().join(format!("aichat-venv-test-{}", uuid::Uuid::new_v4()));
        let script = tmp.join("weather.py");
        fs::create_dir_all(&tmp).unwrap();
        fs::write(&script, "print('ok')\n").unwrap();

        #[cfg(windows)]
        let venv_py = tmp.join(".venv").join("Scripts").join("python.exe");
        #[cfg(not(windows))]
        let venv_py = tmp.join(".venv").join("bin").join("python");

        fs::create_dir_all(venv_py.parent().unwrap()).unwrap();
        fs::write(&venv_py, "").unwrap();

        let detected = detect_python_for_script(&script);
        assert_eq!(PathBuf::from(detected), venv_py);

        let _ = fs::remove_dir_all(&tmp);
    }
}
