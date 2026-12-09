use super::guide::{list_all_presets, CONFIG_PRESETS};
use super::settings::{find_config_spec, ConfigGroup, ConfigValueKind, CONFIG_SPECS};
use super::*;
use crate::client::{list_client_names, list_client_types, list_models, ModelType};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionOutcome {
    Picker { kind: String },
    List { items: Vec<(String, String)> },
    Files,
    None,
}

impl CompletionOutcome {
    pub fn format_protocol(&self) -> String {
        match self {
            CompletionOutcome::Picker { kind } => format!("picker:{kind}\n"),
            CompletionOutcome::List { items } => {
                let mut out = String::from("list\n");
                for (val, desc) in items {
                    let clean_desc = desc.replace(['\r', '\n', '\t'], " ");
                    out.push_str(&format!("{val}\t{clean_desc}\n"));
                }
                out
            }
            CompletionOutcome::Files => String::from("files\n"),
            CompletionOutcome::None => String::new(),
        }
    }

    pub fn format_plain_values(&self) -> String {
        match self {
            CompletionOutcome::List { items } => items
                .iter()
                .map(|(v, _)| v.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        }
    }
}

fn is_standalone_flag(tok: &str) -> bool {
    matches!(
        tok,
        "--update-all-models"
            | "--sync-models"
            | "--list-models"
            | "--list-providers"
            | "--temp-session"
            | "--ts"
            | "--empty-session"
            | "--save-session"
            | "--list-sessions"
            | "--list-roles"
            | "--list-agents"
            | "--rebuild-rag"
            | "--list-rags"
            | "--list-macros"
            | "-e"
            | "--execute"
            | "-c"
            | "--code"
            | "-S"
            | "--no-stream"
            | "--dry-run"
            | "--info"
            | "--doctor"
            | "-h"
            | "--help"
            | "-V"
            | "--version"
    )
}

fn flag_max_args(flag: &str) -> Option<usize> {
    match flag {
        "-m"
        | "--model"
        | "--set-default-model"
        | "--update-model"
        | "--delete-model"
        | "--update-models"
        | "--add-provider"
        | "--update-provider"
        | "--delete-provider"
        | "-s"
        | "--session"
        | "--update-session"
        | "--delete-session"
        | "-r"
        | "--role"
        | "--update-role"
        | "--delete-role"
        | "-a"
        | "--agent"
        | "--update-agent-config"
        | "--delete-agent-data"
        | "--rag"
        | "--delete-rag"
        | "--macro"
        | "--add-macro"
        | "--update-macro"
        | "--delete-macro"
        | "--guide"
        | "--language"
        | "--set-language"
        | "--completions"
        | "--prompt"
        | "--serve" => Some(1),
        "-f" | "--file" => Some(usize::MAX),
        "--add-role" | "--agent-variable" => Some(2),
        "--config" => Some(4),
        _ => None,
    }
}

/// Find the currently active option flag and the sub-arguments already entered after it.
fn active_flag_context<'a>(prev_words: &'a [String]) -> Option<(&'a str, &'a [String])> {
    let mut active_flag: Option<&'a str> = None;
    let mut sub_start = 0usize;
    let mut max_args = 0usize;

    for (i, word) in prev_words.iter().enumerate() {
        if word == "--" {
            return None;
        }
        if word.starts_with('-') {
            if is_standalone_flag(word) {
                active_flag = None;
                max_args = 0;
            } else if let Some(max) = flag_max_args(word) {
                active_flag = Some(word.as_str());
                sub_start = i + 1;
                max_args = max;
            } else {
                active_flag = None;
                max_args = 0;
            }
        } else if active_flag.is_some() {
            let count = i - sub_start + 1;
            if count >= max_args {
                active_flag = None;
                max_args = 0;
            }
        }
    }

    active_flag.map(|flag| (flag, &prev_words[sub_start..]))
}

pub fn resolve_cli_completion(
    config: &Config,
    prev_words: &[String],
    cur_word: &str,
    for_plain_list: bool,
) -> CompletionOutcome {
    if cur_word.starts_with('-') {
        return CompletionOutcome::None;
    }

    let Some((flag, sub_args)) = active_flag_context(prev_words) else {
        return CompletionOutcome::None;
    };

    let picker_mode = config.completion_picker.as_str();
    let allow_picker = !for_plain_list && picker_mode != "never";
    let force_picker = !for_plain_list && picker_mode == "always";

    match flag {
        "-m" | "--model" | "--set-default-model" | "--update-model" | "--delete-model" => {
            if allow_picker {
                CompletionOutcome::Picker {
                    kind: "model".into(),
                }
            } else {
                let items = list_models(config, ModelType::Chat)
                    .into_iter()
                    .map(|m| (m.id(), m.description()))
                    .collect();
                CompletionOutcome::List { items }
            }
        }
        "-s" | "--session" | "--update-session" | "--delete-session" => {
            if allow_picker {
                CompletionOutcome::Picker {
                    kind: "session".into(),
                }
            } else {
                let items = config
                    .list_sessions()
                    .into_iter()
                    .map(|s| (s, String::new()))
                    .collect();
                CompletionOutcome::List { items }
            }
        }
        "-r" | "--role" | "--update-role" | "--delete-role" => {
            if allow_picker {
                CompletionOutcome::Picker {
                    kind: "role".into(),
                }
            } else {
                let items = Config::list_roles(true)
                    .into_iter()
                    .map(|r| (r, String::new()))
                    .collect();
                CompletionOutcome::List { items }
            }
        }
        "-a" | "--agent" | "--update-agent-config" | "--delete-agent-data" => {
            if allow_picker {
                CompletionOutcome::Picker {
                    kind: "agent".into(),
                }
            } else {
                let items = list_agents()
                    .into_iter()
                    .map(|a| (a, String::new()))
                    .collect();
                CompletionOutcome::List { items }
            }
        }
        "--update-models" | "--update-provider" | "--delete-provider" => {
            if allow_picker {
                CompletionOutcome::Picker {
                    kind: "provider".into(),
                }
            } else {
                let items = list_client_names(config)
                    .into_iter()
                    .map(|p| (p, String::new()))
                    .collect();
                CompletionOutcome::List { items }
            }
        }
        "--add-provider" => {
            if allow_picker {
                CompletionOutcome::Picker {
                    kind: "provider-type".into(),
                }
            } else {
                let items = list_client_types()
                    .into_iter()
                    .map(|t| (t.to_string(), String::new()))
                    .collect();
                CompletionOutcome::List { items }
            }
        }
        "--rag" | "--delete-rag" => {
            if allow_picker {
                CompletionOutcome::Picker { kind: "rag".into() }
            } else {
                let items = Config::list_rags()
                    .into_iter()
                    .map(|r| (r, String::new()))
                    .collect();
                CompletionOutcome::List { items }
            }
        }
        "--macro" | "--update-macro" | "--delete-macro" => {
            if allow_picker {
                CompletionOutcome::Picker {
                    kind: "macro".into(),
                }
            } else {
                let items = Config::list_macros()
                    .into_iter()
                    .map(|m| (m, String::new()))
                    .collect();
                CompletionOutcome::List { items }
            }
        }
        "--language" | "--set-language" => {
            if force_picker {
                CompletionOutcome::Picker {
                    kind: "language".into(),
                }
            } else {
                CompletionOutcome::List {
                    items: vec![
                        ("en".into(), "English".into()),
                        ("zh".into(), "简体中文".into()),
                        (
                            "auto".into(),
                            tr("Follow system locale", "跟随系统语言").into(),
                        ),
                    ],
                }
            }
        }
        "--completions" => CompletionOutcome::List {
            items: vec![
                ("pwsh".into(), "PowerShell".into()),
                ("bash".into(), "Bash".into()),
                ("zsh".into(), "Zsh".into()),
                ("fish".into(), "Fish".into()),
                ("nu".into(), "Nushell".into()),
            ],
        },
        "--guide" => {
            if force_picker {
                CompletionOutcome::Picker {
                    kind: "guide-topic".into(),
                }
            } else {
                CompletionOutcome::List {
                    items: vec![
                        (
                            "quickstart".into(),
                            tr(
                                "First-time setup & shell completions",
                                "首次上手与 Shell 补全",
                            )
                            .into(),
                        ),
                        (
                            "providers".into(),
                            tr("Provider & model management", "供应商与模型管理").into(),
                        ),
                        (
                            "config".into(),
                            tr("Configuration usage & presets", "配置中心与推荐预设").into(),
                        ),
                        (
                            "repl".into(),
                            tr("REPL shortcuts & dot-commands", "REPL 快捷键与点命令").into(),
                        ),
                        (
                            "workflows".into(),
                            tr(
                                "Roles, sessions, RAG, macros & agents",
                                "角色、会话、RAG、宏与智能体",
                            )
                            .into(),
                        ),
                        (
                            "all".into(),
                            tr("Print complete built-in handbook", "完整内置指南").into(),
                        ),
                    ],
                }
            }
        }
        "-f" | "--file" | "--prompt" => CompletionOutcome::Files,
        "--config" => {
            resolve_config_sub_completion(config, sub_args, cur_word, allow_picker, force_picker)
        }
        _ => CompletionOutcome::None,
    }
}

fn resolve_config_sub_completion(
    config: &Config,
    sub_args: &[String],
    cur_word: &str,
    allow_picker: bool,
    force_picker: bool,
) -> CompletionOutcome {
    if sub_args.is_empty() {
        // Level 1: `--config <Tab>`
        if force_picker {
            return CompletionOutcome::Picker {
                kind: "config-action".into(),
            };
        }
        return CompletionOutcome::List {
            items: vec![
                (
                    "help".into(),
                    tr(
                        "Show --config usage, effects & recommendations",
                        "查看配置用法、效果说明与推荐设置",
                    )
                    .into(),
                ),
                (
                    "preset".into(),
                    tr(
                        "Apply a built-in or custom preset",
                        "应用内置或自定义推荐配置方案",
                    )
                    .into(),
                ),
                (
                    "save-preset".into(),
                    tr(
                        "Save current settings as a reusable preset",
                        "将当前配置保存为可复用预设",
                    )
                    .into(),
                ),
                (
                    "delete-preset".into(),
                    tr("Delete custom preset(s)", "删除自定义预设方案").into(),
                ),
                (
                    "list".into(),
                    tr("List all settings by group", "按分组列出当前配置值").into(),
                ),
                (
                    "get".into(),
                    tr("Read a single config key", "查看单个配置项的值").into(),
                ),
                (
                    "set".into(),
                    tr("Set and save a config key", "修改并持久化写入配置项").into(),
                ),
                (
                    "unset".into(),
                    tr("Reset a config key to default", "将配置项恢复默认值").into(),
                ),
            ],
        };
    }

    // Level 2+ requires `multi_level_completion` to be enabled!
    if !config.multi_level_completion {
        return CompletionOutcome::None;
    }

    let action = sub_args[0].as_str();
    match (action, sub_args.len()) {
        ("help" | "?", 1) => {
            if allow_picker {
                return CompletionOutcome::Picker {
                    kind: "config-help".into(),
                };
            }
            let mut items = vec![(
                "all".into(),
                tr("All config keys reference", "全部配置项完整参考").into(),
            )];
            for g in ConfigGroup::ALL {
                items.push((g.id().into(), g.label().into()));
            }
            for spec in CONFIG_SPECS {
                items.push((spec.key.into(), spec.desc().into()));
            }
            CompletionOutcome::List { items }
        }
        ("preset" | "presets", 1) => {
            let all = list_all_presets();
            if force_picker || (allow_picker && all.len() > 6) {
                return CompletionOutcome::Picker {
                    kind: "config-preset".into(),
                };
            }
            let items = all
                .into_iter()
                .map(|p| {
                    let tag = if p.builtin {
                        tr("built-in", "内置")
                    } else {
                        tr("custom", "自定义")
                    };
                    (p.id, format!("[{tag}] {}", p.summary))
                })
                .collect();
            CompletionOutcome::List { items }
        }
        ("delete-preset", 1) => {
            let custom: Vec<_> = list_all_presets()
                .into_iter()
                .filter(|p| !p.builtin)
                .collect();
            if custom.is_empty() {
                return CompletionOutcome::None;
            }
            if force_picker || (allow_picker && custom.len() > 6) {
                return CompletionOutcome::Picker {
                    kind: "config-custom-preset".into(),
                };
            }
            let items = custom.into_iter().map(|p| (p.id, p.summary)).collect();
            CompletionOutcome::List { items }
        }
        ("save-preset", 1) => {
            let custom: Vec<_> = list_all_presets()
                .into_iter()
                .filter(|p| !p.builtin)
                .map(|p| (p.id, p.summary))
                .collect();
            if custom.is_empty() {
                CompletionOutcome::None
            } else {
                CompletionOutcome::List { items: custom }
            }
        }
        ("list" | "ls", 1) => {
            if force_picker {
                return CompletionOutcome::Picker {
                    kind: "config-group".into(),
                };
            }
            let items = ConfigGroup::ALL
                .iter()
                .map(|g| (g.id().into(), g.label().into()))
                .collect();
            CompletionOutcome::List { items }
        }
        ("get" | "set" | "unset" | "reset", 1) => {
            if allow_picker {
                return CompletionOutcome::Picker {
                    kind: "config-key".into(),
                };
            }
            let items = CONFIG_SPECS
                .iter()
                .map(|s| (s.key.into(), s.desc().into()))
                .collect();
            CompletionOutcome::List { items }
        }
        ("set", 2) => {
            let key = sub_args[1].as_str();
            if let Some(spec) = find_config_spec(key) {
                if allow_picker {
                    match spec.kind {
                        ConfigValueKind::Model(ModelType::Chat) => {
                            return CompletionOutcome::Picker {
                                kind: "model".into(),
                            };
                        }
                        ConfigValueKind::Model(ModelType::Embedding) => {
                            return CompletionOutcome::Picker {
                                kind: "embedding-model".into(),
                            };
                        }
                        ConfigValueKind::Model(ModelType::Reranker) => {
                            return CompletionOutcome::Picker {
                                kind: "reranker-model".into(),
                            };
                        }
                        _ => {}
                    }
                }
                if spec.kind == ConfigValueKind::Map {
                    let items: Vec<(String, String)> = if key == "mapping_tools" {
                        config
                            .mapping_tools
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect()
                    } else {
                        config
                            .document_loaders
                            .iter()
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect()
                    };
                    return CompletionOutcome::List { items };
                }
            }
            let vals = config.complete_set_values(key, cur_word);
            if vals.is_empty() {
                CompletionOutcome::None
            } else {
                CompletionOutcome::List {
                    items: vals.into_iter().map(|v| (v, String::new())).collect(),
                }
            }
        }
        ("unset" | "reset", 2) => {
            let key = sub_args[1].as_str();
            if key == "mapping_tools" {
                let items = config
                    .mapping_tools
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                CompletionOutcome::List { items }
            } else if key == "document_loaders" {
                let items = config
                    .document_loaders
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                CompletionOutcome::List { items }
            } else {
                CompletionOutcome::None
            }
        }
        _ => CompletionOutcome::None,
    }
}

pub fn build_extra_picker_items(
    config: &Config,
    kind: &str,
) -> Option<(String, Vec<PickerItem>, bool, bool)> {
    match kind {
        "config-help" => {
            let mut items = vec![PickerItem {
                value: "all".into(),
                label: "all".into(),
                search_secondary: "all full complete reference 全部".into(),
                detail: tr("[All keys]", "[全部配置项]").into(),
                preview: tr(
                    "Print complete documentation, effects & recommendations for all configuration keys.",
                    "打印全部配置项的效果说明、推荐设置与命令行示例。",
                )
                .into(),
            }];
            for g in ConfigGroup::ALL {
                let keys: Vec<&str> = CONFIG_SPECS
                    .iter()
                    .filter(|s| s.group == g)
                    .map(|s| s.key)
                    .collect();
                items.push(PickerItem {
                    value: g.id().into(),
                    label: g.id().into(),
                    search_secondary: format!("{} {}", g.label(), keys.join(" ")),
                    detail: format!("[{}]", g.label()),
                    preview: format!(
                        "{}: {}\n{}: {}",
                        tr("Group", "分组"),
                        g.label(),
                        tr("Keys", "包含配置项"),
                        keys.join(", ")
                    ),
                });
            }
            for spec in CONFIG_SPECS {
                let current = config
                    .get_setting_display(spec.key)
                    .unwrap_or_else(|| "null".into());
                let guidance = guide::get_config_guidance(spec.key)
                    .map(|g| {
                        format!(
                            "\n{}: {}\n{}: {}",
                            tr("Effect", "效果"),
                            g.effect(),
                            tr("Recommended", "推荐"),
                            g.recommend()
                        )
                    })
                    .unwrap_or_default();
                items.push(PickerItem {
                    value: spec.key.into(),
                    label: spec.key.into(),
                    search_secondary: format!(
                        "{} {} {}",
                        spec.group.label(),
                        spec.desc_en,
                        spec.desc_zh
                    ),
                    detail: format!("[{current}]"),
                    preview: format!(
                        "{}: {}\n{}: {}\n{}: {}{}",
                        tr("Group", "分组"),
                        spec.group.label(),
                        tr("Current", "当前值"),
                        current,
                        tr("Description", "说明"),
                        spec.desc(),
                        guidance
                    ),
                });
            }
            Some((
                tr(
                    "Select Config Group or Key for Help",
                    "选择要查看说明的配置分组或配置项",
                )
                .into(),
                items,
                false,
                true,
            ))
        }
        "config-preset" => {
            let items = list_all_presets()
                .into_iter()
                .map(|p| {
                    let tag = if p.builtin {
                        tr("built-in", "内置")
                    } else {
                        tr("custom", "自定义")
                    };
                    let pairs: Vec<String> = p
                        .settings
                        .iter()
                        .map(|(k, v)| format!("{k} = {v}"))
                        .collect();
                    PickerItem {
                        value: p.id.clone(),
                        label: p.id,
                        search_secondary: format!("{} {}", p.name, p.summary),
                        detail: format!("[{tag}] {}", p.name),
                        preview: format!(
                            "{}\n\n{}:\n{}",
                            p.summary,
                            tr("Settings", "包含配置"),
                            pairs.join("\n")
                        ),
                    }
                })
                .collect();
            Some((
                tr("Select Configuration Preset", "选择配置预设方案").into(),
                items,
                false,
                true,
            ))
        }
        "config-custom-preset" => {
            let items = list_all_presets()
                .into_iter()
                .filter(|p| !p.builtin)
                .map(|p| {
                    let pairs: Vec<String> = p
                        .settings
                        .iter()
                        .map(|(k, v)| format!("{k} = {v}"))
                        .collect();
                    PickerItem {
                        value: p.id.clone(),
                        label: p.id,
                        search_secondary: p.summary.clone(),
                        detail: format!("({} keys)", p.settings.len()),
                        preview: format!("{}\n\n{}", p.summary, pairs.join("\n")),
                    }
                })
                .collect();
            Some((
                tr("Select Custom Preset", "选择自定义预设").into(),
                items,
                false,
                true,
            ))
        }
        "config-action" => {
            let mut items = vec![
                (
                    "help",
                    tr(
                        "Show --config usage, effects & recommendations",
                        "查看配置用法、效果说明与推荐设置",
                    ),
                ),
                (
                    "preset",
                    tr(
                        "Apply a built-in or custom preset",
                        "应用内置或自定义推荐配置方案",
                    ),
                ),
                (
                    "save-preset",
                    tr(
                        "Save current settings as a reusable preset",
                        "将当前配置保存为可复用预设",
                    ),
                ),
                (
                    "delete-preset",
                    tr("Delete custom preset(s)", "删除自定义预设方案"),
                ),
                (
                    "list",
                    tr("List all settings by group", "按分组列出当前配置值"),
                ),
                ("get", tr("Read a single config key", "查看单个配置项的值")),
                (
                    "set",
                    tr("Set and save a config key", "修改并持久化写入配置项"),
                ),
                (
                    "unset",
                    tr("Reset a config key to default", "将配置项恢复默认值"),
                ),
            ]
            .into_iter()
            .map(|(v, d)| PickerItem {
                value: v.into(),
                label: v.into(),
                search_secondary: d.into(),
                detail: d.into(),
                preview: String::new(),
            })
            .collect::<Vec<_>>();
            // Keep CONFIG_PRESETS referenced
            let _ = CONFIG_PRESETS.len();
            items.shrink_to_fit();
            Some((
                tr("Select --config Action", "选择 --config 子命令").into(),
                items,
                false,
                false,
            ))
        }
        "config-group" => {
            let items = ConfigGroup::ALL
                .iter()
                .map(|g| PickerItem {
                    value: g.id().into(),
                    label: g.id().into(),
                    search_secondary: g.label().into(),
                    detail: g.label().into(),
                    preview: String::new(),
                })
                .collect();
            Some((
                tr("Select Config Group", "选择配置分组").into(),
                items,
                false,
                false,
            ))
        }
        "guide-topic" => {
            let items = [
                (
                    "quickstart",
                    tr(
                        "First-time setup & shell completions",
                        "首次上手与 Shell 补全",
                    ),
                ),
                (
                    "providers",
                    tr("Provider & model management", "供应商与模型管理"),
                ),
                (
                    "config",
                    tr("Configuration usage & presets", "配置中心与推荐预设"),
                ),
                (
                    "repl",
                    tr("REPL shortcuts & dot-commands", "REPL 快捷键与点命令"),
                ),
                (
                    "workflows",
                    tr(
                        "Roles, sessions, RAG, macros & agents",
                        "角色、会话、RAG、宏与智能体",
                    ),
                ),
                ("all", tr("Complete built-in handbook", "完整内置指南")),
            ]
            .into_iter()
            .map(|(v, d)| PickerItem {
                value: v.into(),
                label: v.into(),
                search_secondary: d.into(),
                detail: d.into(),
                preview: String::new(),
            })
            .collect();
            Some((
                tr("Select Guide Topic", "选择指南专题").into(),
                items,
                false,
                false,
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn test_multi_level_tab_completion_routing() {
        let mut cfg = Config::default();

        // Level 1: `--config <Tab>` -> inline list in `auto` mode
        let out = resolve_cli_completion(&cfg, &words(&["--config"]), "", false);
        match out {
            CompletionOutcome::List { items } => {
                let keys: Vec<&str> = items.iter().map(|(k, _)| k.as_str()).collect();
                assert!(keys.contains(&"help"));
                assert!(keys.contains(&"preset"));
                assert!(keys.contains(&"save-preset"));
                assert!(keys.contains(&"set"));
            }
            other => panic!("Expected List for level-1 --config, got {other:?}"),
        }

        // Level 2: `--config help <Tab>` -> picker `config-help` in `auto` mode
        let out = resolve_cli_completion(&cfg, &words(&["--config", "help"]), "", false);
        assert_eq!(
            out,
            CompletionOutcome::Picker {
                kind: "config-help".into()
            }
        );

        // Level 2: `--config set <Tab>` -> picker `config-key` in `auto` mode
        let out = resolve_cli_completion(&cfg, &words(&["--config", "set"]), "", false);
        assert_eq!(
            out,
            CompletionOutcome::Picker {
                kind: "config-key".into()
            }
        );

        // Level 3: `--config set theme <Tab>` -> inline list [dark, light, auto] in `auto` mode
        let out = resolve_cli_completion(&cfg, &words(&["--config", "set", "theme"]), "", false);
        match out {
            CompletionOutcome::List { items } => {
                let vals: Vec<&str> = items.iter().map(|(k, _)| k.as_str()).collect();
                assert_eq!(vals, vec!["dark", "light", "auto"]);
            }
            other => panic!("Expected List for level-3 theme, got {other:?}"),
        }

        // Level 3: `--config set model <Tab>` -> picker `model`
        let out = resolve_cli_completion(&cfg, &words(&["--config", "set", "model"]), "", false);
        assert_eq!(
            out,
            CompletionOutcome::Picker {
                kind: "model".into()
            }
        );

        // Toggle `completion_picker = "never"` -> `--config help <Tab>` returns plain List instead of Picker
        cfg.completion_picker = "never".into();
        let out = resolve_cli_completion(&cfg, &words(&["--config", "help"]), "", false);
        match out {
            CompletionOutcome::List { items } => {
                let vals: Vec<&str> = items.iter().map(|(k, _)| k.as_str()).collect();
                assert!(vals.contains(&"all"));
                assert!(vals.contains(&"llm"));
                assert!(vals.contains(&"temperature"));
            }
            other => panic!("Expected List when completion_picker=never, got {other:?}"),
        }

        // Toggle `completion_picker = "always"` -> `--config <Tab>` opens Picker
        cfg.completion_picker = "always".into();
        let out = resolve_cli_completion(&cfg, &words(&["--config"]), "", false);
        assert_eq!(
            out,
            CompletionOutcome::Picker {
                kind: "config-action".into()
            }
        );

        // Toggle `multi_level_completion = false` -> level 2+ returns None
        cfg.multi_level_completion = false;
        let out = resolve_cli_completion(&cfg, &words(&["--config", "help"]), "", false);
        assert_eq!(out, CompletionOutcome::None);
        let out = resolve_cli_completion(&cfg, &words(&["--config", "set", "theme"]), "", false);
        assert_eq!(out, CompletionOutcome::None);
    }
}
