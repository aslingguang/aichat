use super::{ReplCommand, REPL_COMMANDS};

use crate::{config::GlobalConfig, i18n::tr, utils::fuzzy_filter};

use dirs::home_dir;
use reedline::{Completer, Span, Suggestion};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

impl Completer for ReplCompleter {
    fn complete(&mut self, line: &str, pos: usize) -> Vec<Suggestion> {
        let mut suggestions = vec![];
        let line = &line[0..pos];
        let mut parts = split_line(line);
        if parts.is_empty() {
            return suggestions;
        }
        if parts[0].0 == r#":::"# {
            parts.remove(0);
        }

        let parts_len = parts.len();
        if parts_len == 0 {
            return suggestions;
        }
        let (cmd, cmd_start) = parts[0];

        if !cmd.starts_with('.') {
            return suggestions;
        }

        let state = self.config.read().state();

        let command_filter = parts
            .iter()
            .take(2)
            .map(|(v, _)| *v)
            .collect::<Vec<&str>>()
            .join(" ");
        let prefix_two: String = command_filter.chars().take(2).collect();
        let commands: Vec<_> = self
            .commands
            .iter()
            .filter(|cmd| {
                cmd.is_valid(state)
                    && (command_filter.chars().count() <= 1 || cmd.name.starts_with(&prefix_two))
            })
            .collect();
        let commands = fuzzy_filter(commands, |v| v.name, &command_filter);

        if parts_len > 1 {
            let span = Span::new(parts[parts_len - 1].1, pos);
            let cur_token = parts[parts_len - 1].0;
            let has_separator = parts[1..parts_len - 1].iter().any(|(v, _)| *v == "--");

            let suppress_path_first_arg = parts_len == 2
                && matches!(
                    cmd,
                    ".model" | ".role" | ".session" | ".agent" | ".rag" | ".macro" | ".tools"
                );
            let should_complete_path = (cmd == ".file" && !has_separator)
                || (!suppress_path_first_arg && looks_like_path(cur_token));

            if should_complete_path && !is_non_path_resource(cur_token) {
                return complete_path(cur_token, span);
            }

            let args_line = &line[parts[1].1..];
            let args: Vec<&str> = parts.iter().skip(1).map(|(v, _)| *v).collect();
            suggestions.extend(
                self.config
                    .read()
                    .repl_complete(cmd, &args, args_line)
                    .iter()
                    .map(|(value, description)| {
                        let description = description.as_deref().unwrap_or_default();
                        create_suggestion(value, description, span)
                    }),
            )
        }

        if suggestions.is_empty() {
            let span = Span::new(cmd_start, pos);
            suggestions.extend(commands.iter().map(|cmd| {
                let name = cmd.name;
                let description = cmd.description();
                let has_group = self.groups.get(name).map(|v| *v > 1).unwrap_or_default();
                let name = if has_group {
                    name.to_string()
                } else {
                    format!("{name} ")
                };
                create_suggestion(&name, description, span)
            }))
        }
        suggestions
    }
}

pub struct ReplCompleter {
    config: GlobalConfig,
    commands: Vec<ReplCommand>,
    groups: HashMap<&'static str, usize>,
}

impl ReplCompleter {
    pub fn new(config: &GlobalConfig) -> Self {
        let mut groups = HashMap::new();

        let commands: Vec<ReplCommand> = REPL_COMMANDS.to_vec();

        for cmd in REPL_COMMANDS.iter() {
            let name = cmd.name;
            if let Some(count) = groups.get(name) {
                groups.insert(name, count + 1);
            } else {
                groups.insert(name, 1);
            }
        }

        Self {
            config: config.clone(),
            commands,
            groups,
        }
    }
}

fn create_suggestion(value: &str, description: &str, span: Span) -> Suggestion {
    let description = if description.is_empty() {
        None
    } else {
        Some(description.to_string())
    };
    Suggestion {
        value: value.to_string(),
        description,
        style: None,
        extra: None,
        span,
        append_whitespace: false,
    }
}

fn is_non_path_resource(token: &str) -> bool {
    let unquoted = token.trim_matches(|c| c == '"' || c == '\'');
    unquoted == "%%"
        || unquoted.starts_with("http://")
        || unquoted.starts_with("https://")
        || unquoted.starts_with("`")
}

fn looks_like_path(token: &str) -> bool {
    let tok = token.trim_start_matches(['"', '\'']);
    if tok.starts_with("./")
        || tok.starts_with("../")
        || tok.starts_with(".\\")
        || tok.starts_with("..\\")
        || tok.starts_with('/')
        || tok.starts_with("~/")
        || tok.starts_with("~\\")
        || tok == "~"
        || tok == "."
        || tok == ".."
    {
        return true;
    }
    let bytes = tok.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'/' || bytes[2] == b'\\')
}

fn complete_path(raw_token: &str, span: Span) -> Vec<Suggestion> {
    let (quote_char, mut inner) = if let Some(rest) = raw_token.strip_prefix('"') {
        (Some('"'), rest)
    } else if let Some(rest) = raw_token.strip_prefix('\'') {
        (Some('\''), rest)
    } else {
        (None, raw_token)
    };
    if let Some(q) = quote_char {
        inner = inner.strip_suffix(q).unwrap_or(inner);
    }

    let expanded = if inner == "~" {
        if let Some(home) = home_dir() {
            format!("{}{}", home.display(), std::path::MAIN_SEPARATOR)
        } else {
            inner.to_string()
        }
    } else if inner.starts_with("~/") || inner.starts_with("~\\") {
        if let Some(home) = home_dir() {
            format!("{}{}", home.display(), &inner[1..])
        } else {
            inner.to_string()
        }
    } else {
        inner.to_string()
    };

    let (dir_to_read, display_prefix, filter, sep_char) =
        if let Some(sep_idx) = expanded.rfind(['/', '\\']) {
            let dir_part = &expanded[..=sep_idx];
            let filter_part = &expanded[sep_idx + 1..];
            let sep = expanded.as_bytes()[sep_idx] as char;
            (
                PathBuf::from(dir_part),
                dir_part.to_string(),
                filter_part,
                sep,
            )
        } else {
            (
                PathBuf::from("."),
                String::new(),
                expanded.as_str(),
                std::path::MAIN_SEPARATOR,
            )
        };

    complete_path_in_dir(
        &dir_to_read,
        &display_prefix,
        filter,
        sep_char,
        quote_char,
        span,
    )
}

fn complete_path_in_dir(
    dir_to_read: &Path,
    display_prefix: &str,
    filter: &str,
    sep_char: char,
    quote_char: Option<char>,
    span: Span,
) -> Vec<Suggestion> {
    let Ok(rd) = std::fs::read_dir(dir_to_read) else {
        return Vec::new();
    };

    let include_hidden = filter.starts_with('.');
    let mut entries: Vec<(String, bool)> = rd
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            if !include_hidden && name.starts_with('.') {
                return None;
            }
            let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
            Some((name, is_dir))
        })
        .collect();

    if filter.is_empty() {
        entries.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
        });
    } else {
        entries = fuzzy_filter(entries, |e| e.0.as_str(), filter);
    }

    let dir_desc = tr("dir", "目录");
    entries
        .into_iter()
        .map(|(name, is_dir)| {
            let mut full = format!("{display_prefix}{name}");
            if is_dir {
                full.push(sep_char);
            }
            let value = if full.contains(' ') || quote_char.is_some() {
                let q = quote_char.unwrap_or('"');
                format!("{q}{full}{q}")
            } else {
                full
            };
            let desc = if is_dir { dir_desc } else { "" };
            create_suggestion(&value, desc, span)
        })
        .collect()
}

fn split_line(line: &str) -> Vec<(&str, usize)> {
    let mut parts = vec![];
    let mut part_start = None;
    let mut quote: Option<char> = None;

    for (i, ch) in line.char_indices() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                }
            }
            None => {
                if ch == ' ' {
                    if let Some(s) = part_start {
                        parts.push((&line[s..i], s));
                        part_start = None;
                    }
                } else {
                    if part_start.is_none() {
                        part_start = Some(i);
                    }
                    if ch == '"' || ch == '\'' {
                        quote = Some(ch);
                    }
                }
            }
        }
    }
    if let Some(s) = part_start {
        parts.push((&line[s..], s));
    } else {
        parts.push(("", line.len()))
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_split_line() {
        assert_eq!(split_line(".role coder"), vec![(".role", 0), ("coder", 6)]);
        assert_eq!(
            split_line(" .role   coder"),
            vec![(".role", 1), ("coder", 9)]
        );
        assert_eq!(
            split_line(".set highlight "),
            vec![(".set", 0), ("highlight", 5), ("", 15)]
        );
        assert_eq!(
            split_line(".set highlight t"),
            vec![(".set", 0), ("highlight", 5), ("t", 15)]
        );
        assert_eq!(
            split_line(".file \"my folder/te"),
            vec![(".file", 0), ("\"my folder/te", 6)]
        );
    }

    #[test]
    fn test_looks_like_path() {
        assert!(looks_like_path("./src"));
        assert!(looks_like_path("../a"));
        assert!(looks_like_path(r".\src"));
        assert!(looks_like_path(r"..\a"));
        assert!(looks_like_path("~/docs"));
        assert!(looks_like_path(r"C:\Users"));
        assert!(looks_like_path("D:/Code"));
        assert!(!looks_like_path("gpt-4o"));
    }

    #[test]
    fn test_complete_path_in_temp_dir() {
        let dir = std::env::temp_dir().join(format!("aichat_comp_test_{}", std::process::id()));
        let sub = dir.join("subdir");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(dir.join("notes.txt"), "hi").unwrap();
        std::fs::write(dir.join(".hidden"), "h").unwrap();

        let prefix = format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR);
        let res = complete_path(&prefix, Span::new(0, prefix.len()));
        let vals: Vec<_> = res.iter().map(|s| s.value.as_str()).collect();
        assert!(vals
            .iter()
            .any(|v| v.ends_with("subdir\\") || v.ends_with("subdir/")));
        assert!(vals.iter().any(|v| v.ends_with("notes.txt")));
        assert!(!vals.iter().any(|v| v.contains(".hidden")));

        let res_filtered = complete_path(&format!("{prefix}not"), Span::new(0, 0));
        assert_eq!(res_filtered.len(), 1);
        assert!(res_filtered[0].value.ends_with("notes.txt"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_repl_commands_tab_completion_includes_clear_undo_rewind_retry() {
        let cfg = std::sync::Arc::new(parking_lot::RwLock::new(crate::config::Config::default()));
        let mut completer = ReplCompleter::new(&cfg);

        for (input, expected) in [
            (".cl", ".clear "),
            (".un", ".undo "),
            (".rew", ".rewind "),
            (".ret", ".retry "),
        ] {
            let suggestions = completer.complete(input, input.len());
            assert!(
                suggestions.iter().any(|s| s.value == expected),
                "Expected '{expected}' in completions for '{input}', got {:?}",
                suggestions.iter().map(|s| &s.value).collect::<Vec<_>>()
            );
        }
    }
}
