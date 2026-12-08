use crate::client::{ClientConfig, ModelData};
use crate::config::{ensure_parent_exists, Config};
use crate::i18n::tr;

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::process;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModelUpdateStats {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub kept: Vec<String>,
}

pub fn read_top_level_scalar(content: &str, key: &str) -> Option<String> {
    let mapping: serde_yaml::Mapping = serde_yaml::from_str(content).ok()?;
    let val = mapping.get(serde_yaml::Value::String(key.to_string()))?;
    match val {
        serde_yaml::Value::String(s) => Some(s.clone()),
        serde_yaml::Value::Bool(b) => Some(b.to_string()),
        serde_yaml::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

pub fn write_config_file(path: &Path, content: &str) -> Result<()> {
    serde_yaml::from_str::<Config>(content).with_context(|| {
        format!(
            "{} '{}'",
            tr(
                "Generated invalid YAML config, aborting write to",
                "生成的 YAML 配置无效，已中止写入"
            ),
            path.display()
        )
    })?;

    ensure_parent_exists(path)?;

    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("No parent directory for '{}'", path.display()))?;
    let file_name = path
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or("config.yaml");
    let temp_path = parent.join(format!(".{file_name}.tmp.{}", process::id()));

    std::fs::write(&temp_path, content)
        .with_context(|| format!("Failed to write temp config '{}'", temp_path.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::prelude::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o600);
        let _ = std::fs::set_permissions(&temp_path, perms);
    }

    if let Err(err) = std::fs::rename(&temp_path, path) {
        if let Err(write_err) = std::fs::write(path, content) {
            let _ = std::fs::remove_file(&temp_path);
            return Err(write_err).with_context(|| {
                format!(
                    "Failed to write config to '{}' (rename error: {err})",
                    path.display()
                )
            });
        }
        let _ = std::fs::remove_file(&temp_path);
    }

    Ok(())
}

pub fn set_top_level_scalar(content: &str, key: &str, value: &str) -> Result<String> {
    let (mut lines, line_ending, has_trailing_newline) = split_lines_preserving_style(content);
    let formatted = format_yaml_scalar(value);

    let mut found_idx = None;
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        if is_blank_or_comment(line) {
            i += 1;
            continue;
        }
        if leading_spaces(line) == 0 {
            let trimmed = line.trim_end();
            if trimmed == "---" || trimmed == "..." {
                i += 1;
                continue;
            }
            if let Some((parsed_key, rest)) = parse_mapping_key(line.trim_start()) {
                let (val_part, comment_part) = split_inline_comment(rest);
                if parsed_key == key {
                    found_idx = Some((i, val_part.to_string(), comment_part.to_string()));
                    break;
                }
                if is_block_scalar_indicator(val_part) {
                    i = skip_block_scalar(&lines, i, 0);
                    continue;
                }
            }
        }
        i += 1;
    }

    if let Some((idx, val_part, comment_part)) = found_idx {
        if is_block_scalar_indicator(&val_part) {
            let end_idx = skip_block_scalar(&lines, idx, 0);
            if end_idx > idx + 1 {
                lines.drain((idx + 1)..end_idx);
            }
        }
        lines[idx] = if comment_part.is_empty() {
            format!("{key}: {formatted}")
        } else {
            format!("{key}: {formatted}{comment_part}")
        };
    } else {
        let mut insert_idx = 0;
        if lines.get(0).map(|l| l.trim() == "---").unwrap_or(false) {
            insert_idx = 1;
        }
        while insert_idx < lines.len() {
            let trimmed = lines[insert_idx].trim();
            if trimmed.starts_with('#') {
                insert_idx += 1;
            } else {
                break;
            }
        }
        if insert_idx > 0
            && insert_idx < lines.len()
            && lines[insert_idx].trim().is_empty()
        {
            insert_idx += 1;
        }
        lines.insert(insert_idx, format!("{key}: {formatted}"));
    }

    let updated = join_lines_preserving_style(&lines, line_ending, has_trailing_newline);
    serde_yaml::from_str::<serde_yaml::Value>(&updated)
        .with_context(|| format!("Failed to validate YAML after setting '{key}'"))?;
    Ok(updated)
}

pub fn update_client_models<F>(
    content: &str,
    client_index: usize,
    expected_client_name: &str,
    selected_models: &[String],
    mut new_model_builder: F,
) -> Result<(String, ModelUpdateStats)>
where
    F: FnMut(&str) -> ModelData,
{
    let (mut lines, line_ending, has_trailing_newline) = split_lines_preserving_style(content);

    let clients_line = find_top_level_key(&lines, "clients")
        .ok_or_else(|| anyhow!("{}", tr("No 'clients' section found in config.yaml", "config.yaml 中未找到 'clients' 配置段")))?;

    let clients_block_end = find_top_level_block_end(&lines, clients_line + 1);
    let item_ranges = parse_sequence_item_ranges(&lines, clients_line + 1, clients_block_end)?;

    let (item_start, item_end) = *item_ranges.get(client_index).ok_or_else(|| {
        anyhow!(
            "Client index {client_index} ('{expected_client_name}') out of bounds in config.yaml"
        )
    })?;

    verify_client_slice(&lines[item_start..item_end], expected_client_name)?;

    let item_indent = leading_spaces(&lines[item_start]);
    let key_indent = detect_item_key_indent(&lines, item_start, item_end, item_indent)?;

    let models_line_opt = find_key_at_indent(&lines, item_start, item_end, key_indent, "models")?;

    let selected_set: HashSet<&str> = selected_models.iter().map(|s| s.as_str()).collect();
    let mut stats = ModelUpdateStats::default();

    if let Some(models_line) = models_line_opt {
        let (_, rest) = parse_mapping_key(lines[models_line].trim_start())
            .ok_or_else(|| anyhow!("Invalid 'models:' line at line {}", models_line + 1))?;
        let (val_part, inline_comment) = split_inline_comment(rest);
        let models_end = find_models_section_end(&lines, models_line, val_part, item_end, key_indent);

        let existing_parsed = parse_models_section(&lines[models_line..models_end], key_indent)?;
        let existing_map: HashMap<String, ModelData> = existing_parsed
            .iter()
            .map(|m| (m.name.clone(), m.clone()))
            .collect();

        let (leading_comments, raw_blocks, detected_model_indent) =
            extract_existing_model_blocks(&lines, models_line + 1, models_end, key_indent)?;
        let model_item_indent = detected_model_indent.unwrap_or(key_indent + 2);

        let mut raw_map: HashMap<String, Vec<String>> = HashMap::new();
        for (name, block_lines) in raw_blocks {
            raw_map.entry(name).or_insert(block_lines);
        }

        for existing in &existing_parsed {
            if !selected_set.contains(existing.name.as_str()) {
                stats.removed.push(existing.name.clone());
            }
        }

        let indent_prefix = " ".repeat(key_indent);
        let mut replacement = Vec::new();
        if selected_models.is_empty() {
            replacement.push(format!("{indent_prefix}models: []{inline_comment}"));
        } else {
            replacement.push(format!("{indent_prefix}models:{inline_comment}"));
            replacement.extend(leading_comments);
            for model_name in selected_models {
                if let Some(raw_lines) = raw_map.get(model_name) {
                    replacement.extend(raw_lines.iter().cloned());
                    stats.kept.push(model_name.clone());
                } else if let Some(existing_data) = existing_map.get(model_name) {
                    replacement.extend(format_model_data_yaml(existing_data, model_item_indent));
                    stats.kept.push(model_name.clone());
                } else {
                    let model_data = new_model_builder(model_name);
                    replacement.extend(format_model_data_yaml(&model_data, model_item_indent));
                    stats.added.push(model_name.clone());
                }
            }
        }

        lines.splice(models_line..models_end, replacement);
    } else if !selected_models.is_empty() {
        let indent_prefix = " ".repeat(key_indent);
        let model_item_indent = key_indent + 2;
        let mut inserted = Vec::new();
        inserted.push(format!("{indent_prefix}models:"));
        for model_name in selected_models {
            let model_data = new_model_builder(model_name);
            inserted.extend(format_model_data_yaml(&model_data, model_item_indent));
            stats.added.push(model_name.clone());
        }
        lines.splice(item_end..item_end, inserted);
    }

    let updated = join_lines_preserving_style(&lines, line_ending, has_trailing_newline);
    serde_yaml::from_str::<Config>(&updated).with_context(|| {
        format!(
            "Generated invalid config YAML while updating models for '{expected_client_name}'"
        )
    })?;

    Ok((updated, stats))
}

pub fn append_client_config(content: &str, client_obj: &serde_json::Value) -> Result<String> {
    let obj = client_obj
        .as_object()
        .ok_or_else(|| anyhow!("Client configuration must be a JSON object"))?;
    let (mut lines, line_ending, has_trailing_newline) = split_lines_preserving_style(content);

    if let Some(clients_line) = find_top_level_key(&lines, "clients") {
        let (_, rest) = parse_mapping_key(lines[clients_line].trim_start())
            .ok_or_else(|| anyhow!("Invalid 'clients:' line"))?;
        let (val_part, inline_comment) = split_inline_comment(rest);
        let val_trimmed = val_part.trim();
        let clients_block_end = if !val_trimmed.is_empty() {
            clients_line + 1
        } else {
            find_top_level_block_end(&lines, clients_line + 1)
        };
        let item_ranges = if !val_trimmed.is_empty() {
            Vec::new()
        } else {
            parse_sequence_item_ranges(&lines, clients_line + 1, clients_block_end)?
        };

        if item_ranges.is_empty() {
            lines[clients_line] = format!("clients:{inline_comment}");
            let item_lines = format_client_object_yaml(obj, 2)?;
            lines.splice((clients_line + 1)..clients_block_end, item_lines);
        } else {
            let item_indent = leading_spaces(&lines[item_ranges[0].0]);
            let (_, last_item_end) = *item_ranges.last().unwrap();
            let mut to_insert = vec![String::new()];
            to_insert.extend(format_client_object_yaml(obj, item_indent)?);
            lines.splice(last_item_end..last_item_end, to_insert);
        }
    } else {
        if !lines.is_empty() && !lines.last().unwrap().trim().is_empty() {
            lines.push(String::new());
        }
        lines.push("clients:".to_string());
        lines.extend(format_client_object_yaml(obj, 2)?);
    }

    let has_nl = if content.is_empty() {
        true
    } else {
        has_trailing_newline
    };
    let updated = join_lines_preserving_style(&lines, line_ending, has_nl);
    serde_yaml::from_str::<Config>(&updated)
        .with_context(|| "Generated invalid config YAML while appending provider")?;
    Ok(updated)
}

pub fn delete_client_config(
    content: &str,
    client_index: usize,
    expected_client_name: &str,
) -> Result<String> {
    let (mut lines, line_ending, has_trailing_newline) = split_lines_preserving_style(content);

    let clients_line = find_top_level_key(&lines, "clients").ok_or_else(|| {
        anyhow!(
            "{}",
            tr(
                "No 'clients' section found in config.yaml",
                "config.yaml 中未找到 'clients' 配置段"
            )
        )
    })?;
    let clients_block_end = find_top_level_block_end(&lines, clients_line + 1);
    let item_ranges = parse_sequence_item_ranges(&lines, clients_line + 1, clients_block_end)?;

    let (item_start, item_end) = *item_ranges.get(client_index).ok_or_else(|| {
        anyhow!("Client index {client_index} ('{expected_client_name}') out of bounds")
    })?;
    verify_client_slice(&lines[item_start..item_end], expected_client_name)?;

    if item_ranges.len() == 1 {
        let (_, rest) = parse_mapping_key(lines[clients_line].trim_start())
            .ok_or_else(|| anyhow!("Invalid 'clients:' line"))?;
        let (_, inline_comment) = split_inline_comment(rest);
        lines[clients_line] = format!("clients: []{inline_comment}");
        lines.drain((clients_line + 1)..clients_block_end);
    } else {
        let mut drain_end = item_end;
        if drain_end < clients_block_end && lines[drain_end].trim().is_empty() {
            drain_end += 1;
        }
        lines.drain(item_start..drain_end);
    }

    let updated = join_lines_preserving_style(&lines, line_ending, has_trailing_newline);
    serde_yaml::from_str::<Config>(&updated)
        .with_context(|| format!("Generated invalid config YAML while deleting '{expected_client_name}'"))?;
    Ok(updated)
}

pub fn update_client_fields(
    content: &str,
    client_index: usize,
    expected_client_name: &str,
    new_name: Option<&str>,
    new_api_base: Option<&str>,
    new_api_key: Option<&str>,
) -> Result<String> {
    let (mut lines, line_ending, has_trailing_newline) = split_lines_preserving_style(content);

    let clients_line = find_top_level_key(&lines, "clients").ok_or_else(|| {
        anyhow!(
            "{}",
            tr(
                "No 'clients' section found in config.yaml",
                "config.yaml 中未找到 'clients' 配置段"
            )
        )
    })?;
    let clients_block_end = find_top_level_block_end(&lines, clients_line + 1);
    let item_ranges = parse_sequence_item_ranges(&lines, clients_line + 1, clients_block_end)?;

    let (item_start, mut item_end) = *item_ranges.get(client_index).ok_or_else(|| {
        anyhow!("Client index {client_index} ('{expected_client_name}') out of bounds")
    })?;
    verify_client_slice(&lines[item_start..item_end], expected_client_name)?;

    let item_indent = leading_spaces(&lines[item_start]);
    let key_indent = detect_item_key_indent(&lines, item_start, item_end, item_indent)?;

    for (field, maybe_val) in [
        ("name", new_name),
        ("api_base", new_api_base),
        ("api_key", new_api_key),
    ] {
        let Some(new_val) = maybe_val else {
            continue;
        };
        let formatted = format_yaml_scalar(new_val);
        if let Some(line_idx) =
            find_key_at_indent_including_first(&lines, item_start, item_end, key_indent, field)
        {
            if line_idx == item_start {
                let dash_prefix = &lines[line_idx][..key_indent];
                let after_dash = &lines[line_idx][key_indent..];
                if let Some((k, rest)) = parse_mapping_key(after_dash) {
                    let (_, comment_part) = split_inline_comment(rest);
                    lines[line_idx] = format!("{dash_prefix}{k}: {formatted}{comment_part}");
                }
            } else {
                let indent_str = " ".repeat(key_indent);
                if let Some((k, rest)) = parse_mapping_key(lines[line_idx].trim_start()) {
                    let (_, comment_part) = split_inline_comment(rest);
                    lines[line_idx] = format!("{indent_str}{k}: {formatted}{comment_part}");
                }
            }
        } else {
            let insert_idx = find_key_at_indent(&lines, item_start, item_end, key_indent, "models")?
                .unwrap_or(item_end);
            let indent_str = " ".repeat(key_indent);
            lines.insert(insert_idx, format!("{indent_str}{field}: {formatted}"));
            item_end += 1;
        }
    }

    let updated = join_lines_preserving_style(&lines, line_ending, has_trailing_newline);
    serde_yaml::from_str::<Config>(&updated)
        .with_context(|| format!("Generated invalid config YAML while updating '{expected_client_name}'"))?;
    Ok(updated)
}

fn find_key_at_indent_including_first(
    lines: &[String],
    item_start: usize,
    item_end: usize,
    key_indent: usize,
    target_key: &str,
) -> Option<usize> {
    let item_indent = leading_spaces(&lines[item_start]);
    let first_after_dash = lines[item_start][item_indent + 1..].trim_start();
    if let Some((key, _)) = parse_mapping_key(first_after_dash) {
        if key == target_key {
            return Some(item_start);
        }
    }
    find_key_at_indent(lines, item_start, item_end, key_indent, target_key)
        .ok()
        .flatten()
}

fn format_client_object_yaml(
    obj: &serde_json::Map<String, serde_json::Value>,
    item_indent: usize,
) -> Result<Vec<String>> {
    let mut keys: Vec<String> = Vec::new();
    for preferred in ["type", "name", "api_base", "api_key"] {
        if obj.contains_key(preferred) {
            keys.push(preferred.to_string());
        }
    }
    for k in obj.keys() {
        if k != "models" && !keys.iter().any(|existing| existing == k) {
            keys.push(k.clone());
        }
    }
    if obj.contains_key("models") {
        keys.push("models".to_string());
    }

    if keys.is_empty() {
        bail!("Cannot format empty client object");
    }

    let dash_prefix = format!("{}- ", " ".repeat(item_indent));
    let field_prefix = " ".repeat(item_indent + 2);
    let mut out = Vec::new();

    for (idx, key) in keys.iter().enumerate() {
        let val = &obj[key];
        let prefix = if idx == 0 {
            dash_prefix.as_str()
        } else {
            field_prefix.as_str()
        };

        if key == "models" {
            let models: Vec<ModelData> = serde_json::from_value(val.clone())
                .with_context(|| "Invalid models list in new provider config")?;
            if models.is_empty() {
                out.push(format!("{prefix}models: []"));
            } else {
                out.push(format!("{prefix}models:"));
                for model in &models {
                    out.extend(format_model_data_yaml(model, item_indent + 4));
                }
            }
            continue;
        }

        match val {
            serde_json::Value::Null => out.push(format!("{prefix}{key}: null")),
            serde_json::Value::Bool(b) => out.push(format!("{prefix}{key}: {b}")),
            serde_json::Value::Number(n) => out.push(format!("{prefix}{key}: {n}")),
            serde_json::Value::String(s) => {
                out.push(format!("{prefix}{key}: {}", format_yaml_scalar(s)))
            }
            _ => {
                out.push(format!("{prefix}{key}:"));
                let nested = serde_yaml::to_string(val)?;
                let nested_indent = " ".repeat(item_indent + 4);
                for line in nested.lines() {
                    if line == "---" {
                        continue;
                    }
                    out.push(format!("{nested_indent}{line}"));
                }
            }
        }
    }

    Ok(out)
}

fn split_lines_preserving_style(content: &str) -> (Vec<String>, &'static str, bool) {
    let line_ending = if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let normalized = content.replace("\r\n", "\n");
    let has_trailing_newline = normalized.ends_with('\n');
    let body = normalized.strip_suffix('\n').unwrap_or(&normalized);
    let lines = if normalized.is_empty() {
        Vec::new()
    } else {
        body.split('\n').map(|s| s.to_string()).collect()
    };
    (lines, line_ending, has_trailing_newline)
}

fn join_lines_preserving_style(
    lines: &[String],
    line_ending: &str,
    has_trailing_newline: bool,
) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut out = lines.join(line_ending);
    if has_trailing_newline {
        out.push_str(line_ending);
    }
    out
}

fn leading_spaces(line: &str) -> usize {
    line.bytes().take_while(|b| *b == b' ').count()
}

fn is_blank_or_comment(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed.is_empty() || trimmed.starts_with('#')
}

fn is_sequence_dash(trimmed_start: &str) -> bool {
    trimmed_start == "-"
        || trimmed_start.starts_with("- ")
        || trimmed_start.starts_with("-\t")
}

fn split_inline_comment(rest: &str) -> (&str, &str) {
    let bytes = rest.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for (i, &b) in bytes.iter().enumerate() {
        if in_single {
            if b == b'\'' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    continue;
                }
                in_single = false;
            }
            continue;
        }
        if in_double {
            if escaped {
                escaped = false;
                continue;
            }
            if b == b'\\' {
                escaped = true;
                continue;
            }
            if b == b'"' {
                in_double = false;
            }
            continue;
        }
        match b {
            b'\'' => in_single = true,
            b'"' => in_double = true,
            b'#' => {
                if i == 0 || bytes[i - 1].is_ascii_whitespace() {
                    let val_end = rest[..i].trim_end().len();
                    return (&rest[..val_end], &rest[val_end..]);
                }
            }
            _ => {}
        }
    }
    (rest.trim_end(), "")
}

fn parse_mapping_key(trimmed: &str) -> Option<(&str, &str)> {
    if trimmed.is_empty() || trimmed.starts_with('#') || is_sequence_dash(trimmed) {
        return None;
    }
    let bytes = trimmed.as_bytes();
    if bytes[0] == b'"' || bytes[0] == b'\'' {
        let quote = bytes[0];
        let mut i = 1;
        while i < bytes.len() {
            if quote == b'"' && bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == quote {
                if quote == b'\'' && i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
                    i += 2;
                    continue;
                }
                let after_quote = &trimmed[i + 1..];
                let after_ws = after_quote.trim_start();
                if let Some(rest) = after_ws.strip_prefix(':') {
                    if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                        return Some((&trimmed[1..i], rest));
                    }
                }
                return None;
            }
            i += 1;
        }
        return None;
    }

    for (i, &b) in bytes.iter().enumerate() {
        if b == b':' {
            let rest = &trimmed[i + 1..];
            if rest.is_empty() || rest.starts_with(char::is_whitespace) {
                return Some((trimmed[..i].trim_end(), rest));
            }
        }
    }
    None
}

fn is_block_scalar_indicator(val_part: &str) -> bool {
    let v = val_part.trim();
    if !(v.starts_with('|') || v.starts_with('>')) {
        return false;
    }
    v[1..]
        .chars()
        .all(|c| c.is_ascii_digit() || c == '+' || c == '-')
}

fn skip_block_scalar(lines: &[String], header_idx: usize, header_indent: usize) -> usize {
    let mut i = header_idx + 1;
    while i < lines.len() {
        let line = &lines[i];
        if line.trim().is_empty() {
            i += 1;
            continue;
        }
        if leading_spaces(line) <= header_indent {
            break;
        }
        i += 1;
    }
    i
}

fn find_top_level_key(lines: &[String], target_key: &str) -> Option<usize> {
    let mut i = 0;
    while i < lines.len() {
        let line = &lines[i];
        if is_blank_or_comment(line) {
            i += 1;
            continue;
        }
        if leading_spaces(line) == 0 {
            let trimmed = line.trim_end();
            if trimmed == "---" || trimmed == "..." {
                i += 1;
                continue;
            }
            if let Some((key, rest)) = parse_mapping_key(line.trim_start()) {
                if key == target_key {
                    return Some(i);
                }
                let (val_part, _) = split_inline_comment(rest);
                if is_block_scalar_indicator(val_part) {
                    i = skip_block_scalar(lines, i, 0);
                    continue;
                }
            }
        }
        i += 1;
    }
    None
}

fn find_top_level_block_end(lines: &[String], start: usize) -> usize {
    let mut i = start;
    while i < lines.len() {
        let line = &lines[i];
        if !is_blank_or_comment(line) && leading_spaces(line) == 0 {
            let trimmed = line.trim();
            if trimmed == "---" || trimmed == "..." || parse_mapping_key(trimmed).is_some() {
                break;
            }
        }
        i += 1;
    }
    i
}

fn parse_sequence_item_ranges(
    lines: &[String],
    start: usize,
    end: usize,
) -> Result<Vec<(usize, usize)>> {
    let mut item_indent: Option<usize> = None;
    let mut item_starts = Vec::new();
    let mut i = start;

    while i < end {
        let line = &lines[i];
        if is_blank_or_comment(line) {
            i += 1;
            continue;
        }
        let indent = leading_spaces(line);
        let trimmed = &line[indent..];

        match item_indent {
            None => {
                if is_sequence_dash(trimmed) {
                    item_indent = Some(indent);
                    item_starts.push(i);
                } else {
                    break;
                }
            }
            Some(target_indent) => {
                if indent == target_indent && is_sequence_dash(trimmed) {
                    item_starts.push(i);
                } else if let Some((_, rest)) = parse_mapping_key(trimmed) {
                    let (val_part, _) = split_inline_comment(rest);
                    if is_block_scalar_indicator(val_part) {
                        i = skip_block_scalar(lines, i, indent);
                        continue;
                    }
                }
            }
        }
        i += 1;
    }

    let mut ranges = Vec::with_capacity(item_starts.len());
    for (idx, &item_start) in item_starts.iter().enumerate() {
        let mut item_end = item_starts.get(idx + 1).copied().unwrap_or(end);
        while item_end > item_start + 1 && is_blank_or_comment(&lines[item_end - 1]) {
            item_end -= 1;
        }
        ranges.push((item_start, item_end));
    }

    Ok(ranges)
}

fn verify_client_slice(slice: &[String], expected_client_name: &str) -> Result<()> {
    let snippet = slice.join("\n");
    let parsed: Vec<ClientConfig> = serde_yaml::from_str(&snippet).with_context(|| {
        format!("Failed to locate YAML block for client '{expected_client_name}'")
    })?;
    if parsed.len() != 1 {
        bail!(
            "Expected 1 client item for '{expected_client_name}', found {}",
            parsed.len()
        );
    }
    let actual_name = client_config_name(&parsed[0]);
    if actual_name.as_deref() != Some(expected_client_name) {
        bail!(
            "Client block mismatch: expected '{expected_client_name}', found '{}'",
            actual_name.unwrap_or_else(|| "unknown".into())
        );
    }
    Ok(())
}

fn client_config_name(client: &ClientConfig) -> Option<String> {
    match client {
        ClientConfig::OpenAIConfig(c) => Some(c.name.clone().unwrap_or_else(|| "openai".into())),
        ClientConfig::OpenAICompatibleConfig(c) => {
            Some(c.name.clone().unwrap_or_else(|| "openai-compatible".into()))
        }
        ClientConfig::GeminiConfig(c) => Some(c.name.clone().unwrap_or_else(|| "gemini".into())),
        ClientConfig::ClaudeConfig(c) => Some(c.name.clone().unwrap_or_else(|| "claude".into())),
        ClientConfig::CohereConfig(c) => Some(c.name.clone().unwrap_or_else(|| "cohere".into())),
        ClientConfig::AzureOpenAIConfig(c) => {
            Some(c.name.clone().unwrap_or_else(|| "azure-openai".into()))
        }
        ClientConfig::VertexAIConfig(c) => {
            Some(c.name.clone().unwrap_or_else(|| "vertexai".into()))
        }
        ClientConfig::BedrockConfig(c) => Some(c.name.clone().unwrap_or_else(|| "bedrock".into())),
        ClientConfig::Unknown => None,
    }
}

fn detect_item_key_indent(
    lines: &[String],
    item_start: usize,
    item_end: usize,
    item_indent: usize,
) -> Result<usize> {
    let first = &lines[item_start];
    let after_dash = &first[item_indent + 1..];
    let ws_after_dash = after_dash.bytes().take_while(|b| *b == b' ').count();
    let rest = &after_dash[ws_after_dash..];
    if !rest.is_empty() && !rest.starts_with('#') {
        return Ok(item_indent + 1 + ws_after_dash);
    }
    for line in &lines[(item_start + 1)..item_end] {
        if !is_blank_or_comment(line) {
            return Ok(leading_spaces(line));
        }
    }
    Ok(item_indent + 2)
}

fn find_key_at_indent(
    lines: &[String],
    item_start: usize,
    item_end: usize,
    key_indent: usize,
    target_key: &str,
) -> Result<Option<usize>> {
    let item_indent = leading_spaces(&lines[item_start]);
    let first_after_dash = lines[item_start][item_indent + 1..].trim_start();
    if let Some((key, _)) = parse_mapping_key(first_after_dash) {
        if key == target_key {
            bail!(
                "Unsupported YAML layout: '{target_key}:' appears directly on sequence '-' line"
            );
        }
    }

    let mut i = item_start + 1;
    while i < item_end {
        let line = &lines[i];
        if is_blank_or_comment(line) {
            i += 1;
            continue;
        }
        let indent = leading_spaces(line);
        if indent == key_indent {
            if let Some((key, rest)) = parse_mapping_key(line.trim_start()) {
                if key == target_key {
                    return Ok(Some(i));
                }
                let (val_part, _) = split_inline_comment(rest);
                if is_block_scalar_indicator(val_part) {
                    i = skip_block_scalar(lines, i, indent);
                    continue;
                }
            }
        }
        i += 1;
    }
    Ok(None)
}

fn find_models_section_end(
    lines: &[String],
    models_line: usize,
    val_part: &str,
    item_end: usize,
    key_indent: usize,
) -> usize {
    let val_trimmed = val_part.trim();
    if !val_trimmed.is_empty() {
        if val_trimmed.starts_with('[') && !val_trimmed.ends_with(']') {
            let mut j = models_line + 1;
            while j < item_end {
                let (vp, _) = split_inline_comment(&lines[j]);
                if vp.trim_end().ends_with(']') {
                    return j + 1;
                }
                j += 1;
            }
            return item_end;
        }
        return models_line + 1;
    }

    let mut j = models_line + 1;
    while j < item_end {
        let line = &lines[j];
        if !is_blank_or_comment(line) {
            let indent = leading_spaces(line);
            let trimmed = line.trim_start();
            if indent < key_indent || (indent == key_indent && !is_sequence_dash(trimmed)) {
                break;
            }
        }
        j += 1;
    }
    while j > models_line + 1 && is_blank_or_comment(&lines[j - 1]) {
        j -= 1;
    }
    j
}

#[derive(Deserialize)]
struct ModelsOnly {
    #[serde(default)]
    models: Option<Vec<ModelData>>,
}

fn parse_models_section(section_lines: &[String], key_indent: usize) -> Result<Vec<ModelData>> {
    if section_lines.is_empty() {
        return Ok(vec![]);
    }
    let mut normalized = Vec::with_capacity(section_lines.len());
    for line in section_lines {
        if line.len() >= key_indent && line[..key_indent].bytes().all(|b| b == b' ') {
            normalized.push(line[key_indent..].to_string());
        } else {
            normalized.push(line.clone());
        }
    }
    let parsed: ModelsOnly = serde_yaml::from_str(&normalized.join("\n"))
        .with_context(|| "Failed to parse existing 'models:' section")?;
    Ok(parsed.models.unwrap_or_default())
}

fn extract_existing_model_blocks(
    lines: &[String],
    body_start: usize,
    body_end: usize,
    key_indent: usize,
) -> Result<(Vec<String>, Vec<(String, Vec<String>)>, Option<usize>)> {
    let mut first_item_indent: Option<usize> = None;
    let mut item_starts = Vec::new();
    let mut i = body_start;

    while i < body_end {
        let line = &lines[i];
        if is_blank_or_comment(line) {
            i += 1;
            continue;
        }
        let indent = leading_spaces(line);
        let trimmed = &line[indent..];
        if indent < key_indent {
            break;
        }
        match first_item_indent {
            None => {
                if is_sequence_dash(trimmed) {
                    first_item_indent = Some(indent);
                    item_starts.push(i);
                } else {
                    return Ok((vec![], vec![], None));
                }
            }
            Some(target_indent) => {
                if indent == target_indent && is_sequence_dash(trimmed) {
                    item_starts.push(i);
                } else if let Some((_, rest)) = parse_mapping_key(trimmed) {
                    let (val_part, _) = split_inline_comment(rest);
                    if is_block_scalar_indicator(val_part) {
                        i = skip_block_scalar(lines, i, indent);
                        continue;
                    }
                }
            }
        }
        i += 1;
    }

    if item_starts.is_empty() {
        return Ok((vec![], vec![], first_item_indent));
    }

    let leading_comments = lines[body_start..item_starts[0]].to_vec();
    let mut blocks = Vec::with_capacity(item_starts.len());

    for (idx, &start) in item_starts.iter().enumerate() {
        let mut end = item_starts.get(idx + 1).copied().unwrap_or(body_end);
        while end > start + 1 && is_blank_or_comment(&lines[end - 1]) {
            end -= 1;
        }
        let entry_lines = lines[start..end].to_vec();
        let parsed: Vec<ModelData> = serde_yaml::from_str(&entry_lines.join("\n"))
            .with_context(|| format!("Failed to parse model entry at line {}", start + 1))?;
        if let Some(model) = parsed.into_iter().next() {
            blocks.push((model.name, entry_lines));
        }
    }

    Ok((leading_comments, blocks, first_item_indent))
}

pub fn format_model_data_yaml(model: &ModelData, item_indent: usize) -> Vec<String> {
    let dash_prefix = " ".repeat(item_indent);
    let field_prefix = " ".repeat(item_indent + 2);
    let mut lines = vec![format!(
        "{dash_prefix}- name: {}",
        format_yaml_scalar(&model.name)
    )];

    if model.model_type != "chat" {
        lines.push(format!(
            "{field_prefix}type: {}",
            format_yaml_scalar(&model.model_type)
        ));
    }
    if let Some(real_name) = &model.real_name {
        lines.push(format!(
            "{field_prefix}real_name: {}",
            format_yaml_scalar(real_name)
        ));
    }
    if let Some(v) = model.max_input_tokens {
        lines.push(format!("{field_prefix}max_input_tokens: {v}"));
    }
    if let Some(v) = model.max_output_tokens {
        lines.push(format!("{field_prefix}max_output_tokens: {v}"));
    }
    if let Some(v) = model.input_price {
        lines.push(format!("{field_prefix}input_price: {v}"));
    }
    if let Some(v) = model.output_price {
        lines.push(format!("{field_prefix}output_price: {v}"));
    }
    if model.require_max_tokens {
        lines.push(format!("{field_prefix}require_max_tokens: true"));
    }
    if model.supports_vision {
        lines.push(format!("{field_prefix}supports_vision: true"));
    }
    if model.supports_function_calling {
        lines.push(format!("{field_prefix}supports_function_calling: true"));
    }
    if let Some(v) = model.max_tokens_per_chunk {
        lines.push(format!("{field_prefix}max_tokens_per_chunk: {v}"));
    }
    if let Some(v) = model.default_chunk_size {
        lines.push(format!("{field_prefix}default_chunk_size: {v}"));
    }
    if let Some(v) = model.max_batch_size {
        lines.push(format!("{field_prefix}max_batch_size: {v}"));
    }
    if let Some(patch) = &model.patch {
        if let Ok(patch_yaml) = serde_yaml::to_string(patch) {
            lines.push(format!("{field_prefix}patch:"));
            let patch_indent = " ".repeat(item_indent + 4);
            for line in patch_yaml.lines() {
                if line == "---" {
                    continue;
                }
                lines.push(format!("{patch_indent}{line}"));
            }
        }
    }
    lines
}

pub fn format_yaml_scalar(value: &str) -> String {
    if is_safe_plain_yaml_scalar(value) {
        value.to_string()
    } else {
        format!("'{}'", value.replace('\'', "''"))
    }
}

fn is_safe_plain_yaml_scalar(value: &str) -> bool {
    if value.is_empty() || value.trim() != value {
        return false;
    }
    let lower = value.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "~"
    ) {
        return false;
    }
    if let Some(first) = value.chars().next() {
        if matches!(
            first,
            '-' | '?' | ':' | ',' | '[' | ']' | '{' | '}' | '#' | '&' | '*' | '!' | '|' | '>'
                | '\'' | '"' | '%' | '@' | '`'
        ) {
            return false;
        }
    }
    if value.contains(": ")
        || value.ends_with(':')
        || value.contains(" #")
        || value.contains('\n')
        || value.contains('\r')
        || value.contains('\t')
    {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_set_top_level_scalar_preserves_comments_and_ignores_nested() {
        let input = "\
# Global config header
# Keep this comment
model: openai:gpt-4o   # inline comment
temperature: null

clients:
  - type: openai
    model: should-not-match
";
        let updated = set_top_level_scalar(input, "model", "lmstudio:qwen2.5-coder").unwrap();
        assert_eq!(
            updated,
            "\
# Global config header
# Keep this comment
model: lmstudio:qwen2.5-coder   # inline comment
temperature: null

clients:
  - type: openai
    model: should-not-match
"
        );
    }

    #[test]
    fn test_set_top_level_scalar_inserts_when_missing_and_preserves_crlf() {
        let input = "# Header 1\r\n# Header 2\r\n\r\nclients:\r\n  - type: openai\r\n";
        let updated = set_top_level_scalar(input, "language", "zh").unwrap();
        assert_eq!(
            updated,
            "# Header 1\r\n# Header 2\r\n\r\nlanguage: zh\r\nclients:\r\n  - type: openai\r\n"
        );
    }

    #[test]
    fn test_update_client_models_preserves_comments_and_custom_metadata() {
        let input = "\
# Global header
model: lmstudio:qwen2.5-coder # default

clients:
  # OpenAI client
  - type: openai
    api_key: sk-test

  # Local LM Studio
  - type: openai-compatible
    name: lmstudio
    api_base: http://localhost:1234/v1
    models: # live models
      # Keep custom properties on this model
      - name: qwen2.5-coder
        max_input_tokens: 32768 # custom window
        supports_function_calling: true
      - name: old-removed-model
    patch:
      chat_completions:
        '.*':
          body:
            temperature: 0.2

  # Third client
  - type: openai-compatible
    name: ollama
    api_base: http://localhost:11434/v1
    models:
      - name: llama3.2
";

        let selected = vec![
            "qwen2.5-coder".to_string(),
            "nomic-embed-text".to_string(),
            "llama3.2-vision".to_string(),
        ];

        let (updated, stats) = update_client_models(input, 1, "lmstudio", &selected, |name| {
            let mut m = ModelData::new(name);
            if name.contains("embed") {
                m.model_type = "embedding".into();
                m.default_chunk_size = Some(1000);
                m.max_batch_size = Some(100);
            } else if name.contains("vision") {
                m.supports_vision = true;
            }
            m
        })
        .unwrap();

        assert_eq!(stats.kept, vec!["qwen2.5-coder"]);
        assert_eq!(stats.added, vec!["nomic-embed-text", "llama3.2-vision"]);
        assert_eq!(stats.removed, vec!["old-removed-model"]);

        assert!(updated.contains("# Global header"));
        assert!(updated.contains("model: lmstudio:qwen2.5-coder # default"));
        assert!(updated.contains("# OpenAI client"));
        assert!(updated.contains("# Local LM Studio"));
        assert!(updated.contains("models: # live models"));
        assert!(updated.contains("      # Keep custom properties on this model"));
        assert!(updated.contains("        max_input_tokens: 32768 # custom window"));
        assert!(updated.contains("        supports_function_calling: true"));
        assert!(!updated.contains("old-removed-model"));
        assert!(updated.contains("      - name: nomic-embed-text\n        type: embedding\n        default_chunk_size: 1000\n        max_batch_size: 100"));
        assert!(updated.contains("      - name: llama3.2-vision\n        supports_vision: true"));
        assert!(updated.contains("    patch:\n      chat_completions:"));
        assert!(updated.contains("# Third client"));
        assert!(updated.contains("      - name: llama3.2"));
    }

    #[test]
    fn test_update_client_models_when_models_missing_or_empty() {
        let input = "\
clients:
  # LM Studio
  - type: openai-compatible
    name: lmstudio
    api_base: http://localhost:1234/v1

  # Ollama
  - type: openai-compatible
    name: ollama
    api_base: http://localhost:11434/v1
    models: [] # empty initially
";
        let (updated1, stats1) = update_client_models(
            input,
            0,
            "lmstudio",
            &["deepseek-r1".to_string()],
            ModelData::new,
        )
        .unwrap();
        assert_eq!(stats1.added, vec!["deepseek-r1"]);
        assert!(updated1.contains("    api_base: http://localhost:1234/v1\n    models:\n      - name: deepseek-r1\n\n  # Ollama"));

        let (updated2, stats2) = update_client_models(
            &updated1,
            1,
            "ollama",
            &["qwen3:8b".to_string()],
            ModelData::new,
        )
        .unwrap();
        assert_eq!(stats2.added, vec!["qwen3:8b"]);
        assert!(updated2.contains("    models: # empty initially\n      - name: qwen3:8b\n"));
    }

    #[test]
    fn test_append_client_config_preserves_comments_and_formats_cleanly() {
        let input = "\
# Header comment
model: openai:gpt-4o

clients:
  # Existing OpenAI
  - type: openai
    api_key: sk-existing

# Footer comment
";
        let new_client = serde_json::json!({
            "type": "openai-compatible",
            "name": "lmstudio",
            "api_base": "http://localhost:1234/v1",
            "models": [
                { "name": "qwen2.5-coder" },
                { "name": "nomic-embed-text", "type": "embedding", "default_chunk_size": 1000, "max_batch_size": 100 }
            ]
        });

        let updated = append_client_config(input, &new_client).unwrap();
        assert!(updated.contains("# Header comment"));
        assert!(updated.contains("# Existing OpenAI"));
        assert!(updated.contains("# Footer comment"));
        assert!(updated.contains("  - type: openai-compatible\n    name: lmstudio\n    api_base: http://localhost:1234/v1\n    models:\n      - name: qwen2.5-coder\n      - name: nomic-embed-text\n        type: embedding\n        default_chunk_size: 1000\n        max_batch_size: 100"));
        assert!(updated.find("lmstudio").unwrap() < updated.find("# Footer comment").unwrap());
    }

    #[test]
    fn test_append_client_config_empty_and_missing_clients() {
        let empty_clients = "# Note\r\nclients: [] # empty\r\n";
        let new_client = serde_json::json!({
            "type": "openai",
            "api_key": "sk-test"
        });
        let updated = append_client_config(empty_clients, &new_client).unwrap();
        assert_eq!(
            updated,
            "# Note\r\nclients: # empty\r\n  - type: openai\r\n    api_key: sk-test\r\n"
        );

        let no_clients = "# Only header\nmodel: openai:gpt-4o\n";
        let updated2 = append_client_config(no_clients, &new_client).unwrap();
        assert!(updated2.contains("# Only header\nmodel: openai:gpt-4o\n\nclients:\n  - type: openai\n    api_key: sk-test\n"));
    }

    #[test]
    fn test_delete_and_update_client_config_preserves_comments() {
        let input = "\
# Global comment
model: lmstudio:qwen2.5

clients:
  # OpenAI
  - type: openai
    api_key: sk-old # inline key comment

  # Local LM Studio
  - type: openai-compatible
    name: lmstudio # inline name
    api_base: http://localhost:1234/v1
    models:
      - name: qwen2.5
";
        let updated = update_client_fields(
            input,
            1,
            "lmstudio",
            Some("lmstudio-local"),
            Some("http://127.0.0.1:1234/v1"),
            Some("sk-new"),
        )
        .unwrap();
        assert!(updated.contains("# Global comment"));
        assert!(updated.contains("# Local LM Studio"));
        assert!(updated.contains("name: lmstudio-local # inline name"));
        assert!(updated.contains("api_base: http://127.0.0.1:1234/v1"));
        assert!(updated.contains("api_key: sk-new"));
        assert!(updated.contains("models:\n      - name: qwen2.5"));

        let deleted = delete_client_config(&updated, 0, "openai").unwrap();
        assert!(deleted.contains("# Global comment"));
        assert!(!deleted.contains("sk-old"));
        assert!(deleted.contains("lmstudio-local"));

        let deleted_all = delete_client_config(&deleted, 0, "lmstudio-local").unwrap();
        assert!(deleted_all.contains("clients: []"));
    }
}
