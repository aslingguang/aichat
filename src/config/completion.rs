use super::guide::{list_all_presets, CONFIG_PRESETS};
use super::settings::{find_config_spec, ConfigGroup, ConfigValueKind, CONFIG_SPECS};
use super::*;
use crate::client::{list_client_names, list_client_types, list_models, ModelType};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionOutcome {
    Picker { kind: String },
    List { items: Vec<(String, String)> },
    Files,
    Empty,
    None,
}

impl CompletionOutcome {
    pub fn format_protocol(&self) -> String {
        match self {
            CompletionOutcome::Picker { kind } => format!("picker:{kind}\n"),
            CompletionOutcome::List { items } => {
                if items.is_empty() {
                    return String::from("empty\n");
                }
                let mut out = String::from("list\n");
                for (val, desc) in items {
                    let clean_desc = desc.replace(['\r', '\n', '\t'], " ");
                    out.push_str(&format!("{val}\t{clean_desc}\n"));
                }
                out
            }
            CompletionOutcome::Files => String::from("files\n"),
            CompletionOutcome::Empty => String::from("empty\n"),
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
            | "--list-tools"
            | "--dump-tools"
            | "--init-rag"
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
        | "--add-agent"
        | "--update-agent"
        | "--update-agent-config"
        | "--delete-agent"
        | "--delete-agent-data"
        | "--use-tools"
        | "--tools"
        | "--add-tool"
        | "--update-tool"
        | "--inspect-tool"
        | "--test-tool"
        | "--delete-tool"
        | "--rag"
        | "--add-rag"
        | "--update-rag"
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
        | "--serve"
        | "--serve-api-key" => Some(1),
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
        "-m" | "--model" | "--set-default-model" => {
            let models = list_models(config, ModelType::Chat);
            if models.is_empty() {
                CompletionOutcome::Empty
            } else if allow_picker {
                CompletionOutcome::Picker {
                    kind: "model".into(),
                }
            } else {
                let items = models
                    .into_iter()
                    .map(|m| (m.id(), m.description()))
                    .collect();
                CompletionOutcome::List { items }
            }
        }
        "--update-model" | "--delete-model" => {
            let models = list_all_models(config);
            if models.is_empty() {
                CompletionOutcome::Empty
            } else if allow_picker {
                CompletionOutcome::Picker {
                    kind: "all-model".into(),
                }
            } else {
                let items = models
                    .into_iter()
                    .map(|m| (m.id(), format!("[{}] {}", m.model_type(), m.description())))
                    .collect();
                CompletionOutcome::List { items }
            }
        }
        "-s" | "--session" | "--update-session" | "--delete-session" => {
            let sessions = config.list_all_session_names();
            if sessions.is_empty() {
                CompletionOutcome::Empty
            } else if allow_picker {
                CompletionOutcome::Picker {
                    kind: "session".into(),
                }
            } else {
                let items = sessions.into_iter().map(|s| (s, String::new())).collect();
                CompletionOutcome::List { items }
            }
        }
        "-r" | "--role" => {
            let roles = Config::list_roles(true);
            if roles.is_empty() {
                CompletionOutcome::Empty
            } else if allow_picker {
                CompletionOutcome::Picker {
                    kind: "role".into(),
                }
            } else {
                let items = roles.into_iter().map(|r| (r, String::new())).collect();
                CompletionOutcome::List { items }
            }
        }
        "--update-role" | "--delete-role" => {
            let roles = Config::list_roles(false);
            if roles.is_empty() {
                CompletionOutcome::Empty
            } else if force_picker || (allow_picker && roles.len() > 6) {
                CompletionOutcome::Picker {
                    kind: "custom-role".into(),
                }
            } else {
                let items = roles.into_iter().map(|r| (r, String::new())).collect();
                CompletionOutcome::List { items }
            }
        }
        "-a" | "--agent" | "--update-agent" | "--update-agent-config" | "--delete-agent" => {
            let agents = list_agents();
            if agents.is_empty() {
                CompletionOutcome::Empty
            } else if force_picker || (allow_picker && agents.len() > 6) {
                CompletionOutcome::Picker {
                    kind: "agent".into(),
                }
            } else {
                let items = agents.into_iter().map(|a| (a, String::new())).collect();
                CompletionOutcome::List { items }
            }
        }
        "--delete-agent-data" => {
            let mut dirs = Vec::new();
            if let Ok(rd) = std::fs::read_dir(Config::agents_data_dir()) {
                for entry in rd.flatten() {
                    if entry.path().is_dir() {
                        dirs.push(entry.file_name().to_string_lossy().to_string());
                    }
                }
            }
            dirs.sort_unstable();
            if dirs.is_empty() {
                CompletionOutcome::Empty
            } else {
                CompletionOutcome::List {
                    items: dirs.into_iter().map(|d| (d, String::new())).collect(),
                }
            }
        }
        "--agent-variable" => {
            if sub_args.is_empty() {
                let mut agent_name: Option<&str> = None;
                let mut i = 0;
                while i + 1 < prev_words.len() {
                    if prev_words[i] == "-a" || prev_words[i] == "--agent" {
                        agent_name = Some(prev_words[i + 1].as_str());
                    }
                    i += 1;
                }
                if let Some(name) = agent_name {
                    let vars = complete_agent_variable_names(name);
                    if !vars.is_empty() {
                        return CompletionOutcome::List {
                            items: vars
                                .into_iter()
                                .map(|(k, d)| (k, d.unwrap_or_default()))
                                .collect(),
                        };
                    }
                }
            }
            CompletionOutcome::Empty
        }
        "--use-tools" | "--tools" => {
            if let Some((prefix_part, _)) = cur_word.rsplit_once(',') {
                let used: HashSet<&str> = prefix_part
                    .split(',')
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
                    .collect();
                let prefix = format!("{prefix_part},");
                let mut items = Vec::new();
                for (alias, targets) in &config.mapping_tools {
                    if !used.contains(alias.as_str()) {
                        items.push((
                            format!("{prefix}{alias}"),
                            format!("[{}] {targets}", tr("alias", "别名")),
                        ));
                    }
                }
                for d in config.functions.declarations() {
                    if !used.contains(d.name.as_str()) {
                        let desc = compact_completion_desc(&d.description, 80);
                        items.push((format!("{prefix}{}", d.name), desc));
                    }
                }
                if items.is_empty() {
                    CompletionOutcome::Empty
                } else {
                    CompletionOutcome::List { items }
                }
            } else {
                let mut items = vec![
                    (
                        "all".into(),
                        tr("Enable all declared tools", "启用全部已声明工具").into(),
                    ),
                    ("null".into(), tr("Disable tools", "关闭工具调用").into()),
                ];
                for (alias, targets) in &config.mapping_tools {
                    items.push((
                        alias.clone(),
                        format!("[{}] {targets}", tr("alias", "别名")),
                    ));
                }
                for d in config.functions.declarations() {
                    let desc = compact_completion_desc(&d.description, 80);
                    items.push((d.name.clone(), desc));
                }
                if force_picker || (allow_picker && items.len() > 8) {
                    CompletionOutcome::Picker {
                        kind: "use-tools".into(),
                    }
                } else {
                    CompletionOutcome::List { items }
                }
            }
        }
        "--add-tool" => CompletionOutcome::Empty,
        "--update-tool" | "--inspect-tool" | "--test-tool" | "--delete-tool" => {
            let decls = config.functions.declarations();
            if decls.is_empty() {
                CompletionOutcome::Empty
            } else if force_picker || (allow_picker && decls.len() > 6) {
                CompletionOutcome::Picker {
                    kind: "tool".into(),
                }
            } else {
                let items = decls
                    .iter()
                    .map(|d| (d.name.clone(), compact_completion_desc(&d.description, 80)))
                    .collect();
                CompletionOutcome::List { items }
            }
        }
        "--update-models" | "--update-provider" | "--delete-provider" => {
            let providers = list_client_names(config);
            if providers.is_empty() {
                CompletionOutcome::Empty
            } else if force_picker || (allow_picker && providers.len() > 6) {
                CompletionOutcome::Picker {
                    kind: "provider".into(),
                }
            } else {
                let items = providers.into_iter().map(|p| (p, String::new())).collect();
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
        "--rag" | "--update-rag" | "--delete-rag" => {
            let rags = Config::list_rags();
            if rags.is_empty() {
                CompletionOutcome::Empty
            } else if force_picker || (allow_picker && rags.len() > 6) {
                CompletionOutcome::Picker { kind: "rag".into() }
            } else {
                let items = rags.into_iter().map(|r| (r, String::new())).collect();
                CompletionOutcome::List { items }
            }
        }
        "--macro" | "--update-macro" | "--delete-macro" => {
            let macros = Config::list_macros();
            if macros.is_empty() {
                CompletionOutcome::Empty
            } else if force_picker || (allow_picker && macros.len() > 6) {
                CompletionOutcome::Picker {
                    kind: "macro".into(),
                }
            } else {
                let items = macros
                    .into_iter()
                    .map(|m| {
                        let desc = Config::load_macro(&m)
                            .map(|mc| mc.usage(&m))
                            .unwrap_or_default();
                        (m, desc)
                    })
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
                            "rag".into(),
                            tr(
                                "RAG knowledge base walkthrough & reranker guide",
                                "RAG 知识库上手教程与 Reranker 说明",
                            )
                            .into(),
                        ),
                        (
                            "agent".into(),
                            tr(
                                "AI Agent walkthrough (create, configure, run)",
                                "智能体 (Agent) 创建、配置与使用教程",
                            )
                            .into(),
                        ),
                        (
                            "macro".into(),
                            tr(
                                "Macro workflow walkthrough & examples",
                                "宏 (Macro) 工作流创建与复用示例",
                            )
                            .into(),
                        ),
                        (
                            "tools".into(),
                            tr(
                                "Function calling & tools guide (functions/tools/ zero-build workspace)",
                                "工具/函数调用配置指南（functions/tools/ 零构建双轨工作区）",
                            )
                            .into(),
                        ),
                        (
                            "workflows".into(),
                            tr(
                                "Roles, sessions, RAG, macros & agents overview",
                                "角色、会话、RAG、宏与智能体对比总览",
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
        "-f" | "--file" => CompletionOutcome::Files,
        "--prompt" | "--add-agent" | "--add-rag" | "--add-macro" | "--add-role" | "--serve"
        | "--serve-api-key" => CompletionOutcome::Empty,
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
                    "rag",
                    tr(
                        "RAG knowledge base walkthrough & reranker guide",
                        "RAG 知识库上手教程与 Reranker 说明",
                    ),
                ),
                (
                    "agent",
                    tr(
                        "AI Agent walkthrough (create, configure, run)",
                        "智能体 (Agent) 创建、配置与使用教程",
                    ),
                ),
                (
                    "macro",
                    tr(
                        "Macro workflow walkthrough & examples",
                        "宏 (Macro) 工作流创建与复用示例",
                    ),
                ),
                (
                    "tools",
                    tr(
                        "Function calling & tools guide (functions/tools/ zero-build workspace)",
                        "工具/函数调用配置指南（functions/tools/ 零构建双轨工作区）",
                    ),
                ),
                (
                    "workflows",
                    tr(
                        "Roles, sessions, RAG, macros & agents overview",
                        "角色、会话、RAG、宏与智能体对比总览",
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

fn compact_completion_desc(raw: &str, max_chars: usize) -> String {
    let first = raw.lines().next().unwrap_or("").trim();
    let count = first.chars().count();
    if count <= max_chars {
        first.to_string()
    } else {
        let mut s: String = first.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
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

    #[test]
    fn test_use_tools_comma_completion_and_picker_kind() {
        let mut cfg = Config::default();
        cfg.mapping_tools
            .insert("web".into(), "search,fetch".into());
        cfg.mapping_tools.insert("fs".into(), "read_file".into());

        // Comma continuation filters out already selected alias and omits all/null
        let out = resolve_cli_completion(&cfg, &words(&["--use-tools"]), "web,", false);
        match out {
            CompletionOutcome::List { items } => {
                let vals: Vec<&str> = items.iter().map(|(k, _)| k.as_str()).collect();
                assert_eq!(vals, vec!["web,fs"]);
            }
            other => panic!("Expected List for comma-appended --use-tools, got {other:?}"),
        }

        // Force picker on --use-tools uses `use-tools` picker (includes all/null/aliases)
        cfg.completion_picker = "always".into();
        let out = resolve_cli_completion(&cfg, &words(&["--use-tools"]), "", false);
        assert_eq!(
            out,
            CompletionOutcome::Picker {
                kind: "use-tools".into()
            }
        );
    }

    #[test]
    fn test_tool_management_flags_completion_lists_loaded_tools() {
        let mut cfg = Config::default();
        cfg.functions.merge(crate::function::ToolLoadBatch {
            declarations: vec![crate::function::FunctionDeclaration {
                name: "get_weather".into(),
                description: "Query weather forecast".into(),
                parameters: crate::function::JsonSchema::default(),
                agent: false,
                tool_meta: None,
                source: crate::function::ToolSource::LegacyJson,
                output_mode: crate::function::ToolOutputMode::Auto,
            }],
            warnings: vec![],
        });

        // --use-tools includes all, null, and loaded tools
        let out = resolve_cli_completion(&cfg, &words(&["--use-tools"]), "", false);
        match out {
            CompletionOutcome::List { items } => {
                let vals: Vec<&str> = items.iter().map(|(k, _)| k.as_str()).collect();
                assert!(vals.contains(&"all"));
                assert!(vals.contains(&"null"));
                assert!(vals.contains(&"get_weather"));
            }
            other => panic!("Expected List for --use-tools, got {other:?}"),
        }

        // --update-tool / --delete-tool / --inspect-tool / --test-tool all return loaded tools
        for flag in [
            "--update-tool",
            "--delete-tool",
            "--inspect-tool",
            "--test-tool",
        ] {
            let out = resolve_cli_completion(&cfg, &words(&[flag]), "", false);
            match out {
                CompletionOutcome::List { items } => {
                    let vals: Vec<&str> = items.iter().map(|(k, _)| k.as_str()).collect();
                    assert_eq!(vals, vec!["get_weather"], "failed for {flag}");
                }
                other => panic!("Expected List for {flag}, got {other:?}"),
            }
        }
    }
}
