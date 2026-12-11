mod agent;
mod completion;
mod doctor;
mod guide;
mod input;
mod macro_cmd;
mod manage;
mod paths;
mod role;
mod session;
mod settings;
mod tools;
mod yaml_edit;

pub use self::agent::{
    complete_agent_variable_names, complete_agent_variables, list_agents, Agent, AgentVariables,
};
pub use self::completion::resolve_cli_completion;
pub use self::doctor::run_doctor;
pub use self::guide::{print_config_help, print_guide};
pub use self::input::{append_system_instruction, Input};
pub use self::macro_cmd::{macro_execute, Macro, MacroVariable};
pub use self::paths::load_env_file;
pub use self::role::{
    Role, RoleLike, CODE_ROLE, CREATE_TITLE_ROLE, EXPLAIN_SHELL_ROLE, SHELL_ROLE,
};
pub use self::session::{Session, SessionTurn};
pub use self::settings::{find_config_spec, CONFIG_SPECS};

use crate::client::{
    client_config_info, create_client_config, fetch_models_for_client, infer_model_data,
    list_all_models, list_client_names, list_client_types, list_models, ClientConfig,
    MessageContentToolCalls, Model, ModelType, ProviderModels, OPENAI_COMPATIBLE_PROVIDERS,
};
use crate::function::{Functions, ToolResult};
use crate::i18n::{
    has_cli_lang_override, localized_confirm, msg_required, normalize_lang_setting,
    resolve_lang_value, set_lang, tr, Lang,
};
use crate::picker::{run_picker, PickerItem, PickerOptions};
use crate::rag::Rag;
use crate::render::{MarkdownRender, RenderOptions};
use crate::repl::{run_repl_command, split_args_text};
use crate::utils::*;

use anyhow::{anyhow, bail, Context, Result};
use indexmap::IndexMap;
use inquire::{list_option::ListOption, validator::Validation, MultiSelect, Select, Text};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use serde_json::json;
use simplelog::LevelFilter;
use std::collections::{HashMap, HashSet};
use std::{
    env,
    fs::{
        create_dir_all, read_dir, read_to_string, remove_dir_all, remove_file, File, OpenOptions,
    },
    io::Write,
    path::{Path, PathBuf},
    process,
    sync::{Arc, LazyLock},
};
use syntect::highlighting::{Theme, ThemeSet};
use terminal_colorsaurus::{color_scheme, ColorScheme, QueryOptions};

pub const TEMP_ROLE_NAME: &str = "%%";
pub const TEMP_RAG_NAME: &str = "temp";
pub const TEMP_SESSION_NAME: &str = "temp";
pub const PICK_ACTION_NEW: &str = "__aichat_action_new__";
pub const PICK_ACTION_TEMP: &str = "__aichat_action_temp__";

/// Monokai Extended
const DARK_THEME: &[u8] = include_bytes!("../../assets/monokai-extended.theme.bin");
const LIGHT_THEME: &[u8] = include_bytes!("../../assets/monokai-extended-light.theme.bin");

static CACHED_DARK_THEME: LazyLock<Result<Arc<Theme>, String>> = LazyLock::new(|| {
    decode_bin::<Theme>(DARK_THEME)
        .map(Arc::new)
        .map_err(|err| format!("Invalid builtin dark theme: {err}"))
});

static CACHED_LIGHT_THEME: LazyLock<Result<Arc<Theme>, String>> = LazyLock::new(|| {
    decode_bin::<Theme>(LIGHT_THEME)
        .map(Arc::new)
        .map_err(|err| format!("Invalid builtin light theme: {err}"))
});

const CONFIG_FILE_NAME: &str = "config.yaml";
const ROLES_DIR_NAME: &str = "roles";
const MACROS_DIR_NAME: &str = "macros";
const ENV_FILE_NAME: &str = ".env";
const MESSAGES_FILE_NAME: &str = "messages.md";
const SESSIONS_DIR_NAME: &str = "sessions";
const RAGS_DIR_NAME: &str = "rags";
const FUNCTIONS_DIR_NAME: &str = "functions";
const FUNCTIONS_FILE_NAME: &str = "functions.json";
const FUNCTIONS_TOOLS_DIR_NAME: &str = "tools";
const FUNCTIONS_BIN_DIR_NAME: &str = "bin";
const AGENTS_DIR_NAME: &str = "agents";
const PRESETS_DIR_NAME: &str = "presets";

const CLIENTS_FIELD: &str = "clients";

const SERVE_ADDR: &str = "127.0.0.1:8000";

const SYNC_MODELS_URL: &str =
    "https://raw.githubusercontent.com/aslingguang/aichat-lg/refs/heads/main/models.yaml";

const SUMMARIZE_PROMPT: &str =
    "Summarize the discussion briefly in 200 words or less to use as a prompt for future context.";
const SUMMARY_PROMPT: &str = "This is a summary of the chat history as a recap: ";

const RAG_TEMPLATE: &str = r#"Answer the query based on the context while respecting the rules. (user query, some textual context and rules, all inside xml tags)

<context>
__CONTEXT__
</context>

<rules>
- If you don't know, just say so.
- If you are not sure, ask for clarification.
- Answer in the same language as the user query.
- If the context appears unreadable or of poor quality, tell the user then answer as best as you can.
- If the answer is not in the context but you think you know the answer, explain that to the user then answer with your own knowledge.
- Answer directly and without using xml tags.
</rules>

<user_query>
__INPUT__
</user_query>"#;

const LEFT_PROMPT: &str = "{color.green}{?session {?agent {agent}>}{session}{?role /}}{!session {?agent {agent}>}}{role}{?rag @{rag}}{color.cyan}{?session )}{!session >}{color.reset} ";
const RIGHT_PROMPT: &str = "{color.purple}{?session {?consume_tokens {consume_tokens}({consume_percent}%)}{!consume_tokens {consume_tokens}}}{color.reset}";

#[derive(Debug, Clone, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(rename(serialize = "model", deserialize = "model"))]
    #[serde(default)]
    pub model_id: String,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,

    pub dry_run: bool,
    pub stream: bool,
    pub save: bool,
    pub keybindings: String,
    pub editor: Option<String>,
    pub wrap: Option<String>,
    pub wrap_code: bool,

    pub function_calling: bool,
    pub mapping_tools: IndexMap<String, String>,
    pub use_tools: Option<String>,
    pub max_tool_rounds: usize,
    pub tool_timeout: u64,
    pub tool_error_feedback: bool,
    pub tool_fallback_stdout: bool,
    pub tool_concurrency: usize,

    pub repl_prelude: Option<String>,
    pub cmd_prelude: Option<String>,
    pub agent_prelude: Option<String>,

    pub save_session: Option<bool>,
    pub compress_threshold: usize,
    pub summarize_prompt: Option<String>,
    pub summary_prompt: Option<String>,

    pub rag_embedding_model: Option<String>,
    pub rag_reranker_model: Option<String>,
    pub rag_top_k: usize,
    pub rag_min_score: f32,
    pub rag_chunk_size: Option<usize>,
    pub rag_chunk_overlap: Option<usize>,
    pub rag_template: Option<String>,

    #[serde(default)]
    pub document_loaders: HashMap<String, String>,

    pub highlight: bool,
    pub theme: Option<String>,
    pub left_prompt: Option<String>,
    pub right_prompt: Option<String>,
    pub language: Option<String>,

    pub serve_addr: Option<String>,
    pub user_agent: Option<String>,
    pub save_shell_history: bool,
    pub sync_models_url: Option<String>,
    pub multi_level_completion: bool,
    pub completion_picker: String,
    pub retry_limit: u32,
    pub show_usage: bool,

    pub clients: Vec<ClientConfig>,

    #[serde(skip)]
    pub macro_flag: bool,
    #[serde(skip)]
    pub info_flag: bool,
    #[serde(skip)]
    pub agent_variables: Option<AgentVariables>,

    #[serde(skip)]
    pub model: Model,
    #[serde(skip)]
    pub functions: Functions,
    #[serde(skip)]
    pub functions_loaded: bool,
    #[serde(skip)]
    pub working_mode: WorkingMode,
    #[serde(skip)]
    pub last_message: Option<LastMessage>,

    #[serde(skip)]
    pub role: Option<Role>,
    #[serde(skip)]
    pub session: Option<Session>,
    #[serde(skip)]
    pub rag: Option<Arc<Rag>>,
    #[serde(skip)]
    pub agent: Option<Agent>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            model_id: Default::default(),
            temperature: None,
            top_p: None,

            dry_run: false,
            stream: true,
            save: false,
            keybindings: "emacs".into(),
            editor: None,
            wrap: None,
            wrap_code: false,

            function_calling: true,
            mapping_tools: Default::default(),
            use_tools: None,
            max_tool_rounds: 8,
            tool_timeout: 60,
            tool_error_feedback: true,
            tool_fallback_stdout: false,
            tool_concurrency: 1,

            repl_prelude: None,
            cmd_prelude: None,
            agent_prelude: None,

            save_session: None,
            compress_threshold: 4000,
            summarize_prompt: None,
            summary_prompt: None,

            rag_embedding_model: None,
            rag_reranker_model: None,
            rag_top_k: 5,
            rag_min_score: 0.0,
            rag_chunk_size: None,
            rag_chunk_overlap: None,
            rag_template: None,

            document_loaders: Default::default(),

            highlight: true,
            theme: None,
            left_prompt: None,
            right_prompt: None,
            language: None,

            serve_addr: None,
            user_agent: None,
            save_shell_history: true,
            sync_models_url: None,
            multi_level_completion: true,
            completion_picker: "auto".into(),
            retry_limit: 2,
            show_usage: false,

            clients: vec![],

            macro_flag: false,
            info_flag: false,
            agent_variables: None,

            model: Default::default(),
            functions: Default::default(),
            functions_loaded: false,
            working_mode: WorkingMode::Cmd,
            last_message: None,

            role: None,
            session: None,
            rag: None,
            agent: None,
        }
    }
}

pub type GlobalConfig = Arc<RwLock<Config>>;

impl Config {
    pub async fn init(working_mode: WorkingMode, info_flag: bool) -> Result<Self> {
        let config_path = Self::config_file();
        let mut config = if !config_path.exists() {
            match env::var(get_env_name("provider"))
                .ok()
                .or_else(|| env::var(get_env_name("platform")).ok())
            {
                Some(v) => Self::load_dynamic(&v)?,
                None => {
                    if *IS_STDOUT_TERMINAL {
                        create_config_file(&config_path).await?;
                    }
                    Self::load_from_file(&config_path)?
                }
            }
        } else {
            Self::load_from_file(&config_path)?
        };

        config.working_mode = working_mode;
        config.info_flag = info_flag;

        let setup = |config: &mut Self| -> Result<()> {
            config.load_envs();
            if !has_cli_lang_override() {
                if let Some(ref lang_val) = config.language {
                    match resolve_lang_value(lang_val) {
                        Ok(lang) => set_lang(lang),
                        Err(err) => warn!("{err}"),
                    }
                }
            }

            if let Some(wrap) = config.wrap.clone() {
                config.set_wrap(&wrap)?;
            }

            // On-demand tool loading: skip scanning `functions/tools/` on plain non-tool Cmd invocations.
            if config.working_mode.is_repl()
                || (config.function_calling && config.use_tools.is_some())
            {
                config.ensure_functions_loaded()?;
            }

            config.setup_model()?;
            config.setup_document_loaders();
            config.setup_user_agent();
            let unknown_clients = config
                .clients
                .iter()
                .filter(|c| matches!(c, ClientConfig::Unknown))
                .count();
            if unknown_clients > 0 {
                warn!(
                    "Ignored {unknown_clients} unrecognized entry(s) in config.yaml `clients` (check `type` and required fields; run `aichat-lg --doctor` for details)"
                );
            }
            Ok(())
        };
        let ret = setup(&mut config);
        if !info_flag {
            ret?;
        }
        Ok(config)
    }

    pub fn state(&self) -> StateFlags {
        let mut flags = StateFlags::empty();
        if let Some(session) = &self.session {
            if session.is_empty() {
                flags |= StateFlags::SESSION_EMPTY;
            } else {
                flags |= StateFlags::SESSION;
            }
            if session.role_name().is_some() {
                flags |= StateFlags::ROLE;
            }
        } else if self.role.is_some() {
            flags |= StateFlags::ROLE;
        }
        if self.agent.is_some() {
            flags |= StateFlags::AGENT;
        }
        if self.rag.is_some() {
            flags |= StateFlags::RAG;
        }
        flags
    }

    pub fn serve_addr(&self) -> String {
        self.serve_addr.clone().unwrap_or_else(|| SERVE_ADDR.into())
    }

    pub fn log_config(is_serve: bool) -> Result<(LevelFilter, Option<PathBuf>)> {
        let log_level = env::var(get_env_name("log_level"))
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(match cfg!(debug_assertions) {
                true => LevelFilter::Debug,
                false => {
                    if is_serve {
                        LevelFilter::Info
                    } else {
                        LevelFilter::Off
                    }
                }
            });
        if log_level == LevelFilter::Off {
            return Ok((log_level, None));
        }
        let log_path = match env::var(get_env_name("log_path")) {
            Ok(v) => Some(PathBuf::from(v)),
            Err(_) => match is_serve {
                true => None,
                false => Some(Config::local_path(&format!(
                    "{}.log",
                    env!("CARGO_PKG_NAME")
                ))),
            },
        };
        Ok((log_level, log_path))
    }

    pub fn edit_config(&self) -> Result<()> {
        let config_path = Self::config_file();
        let editor = self.editor()?;
        edit_file(&editor, &config_path)?;
        println!(
            "{} '{}' {}",
            tr("NOTE: Remember to restart", "提示：如果修改了配置文件"),
            config_path.display(),
            tr("if there are changes made.", "，请重启程序以使更改生效。"),
        );
        Ok(())
    }

    pub fn read_top_level_scalar(content: &str, key: &str) -> Option<String> {
        yaml_edit::read_top_level_scalar(content, key)
    }

    pub async fn update_models(
        config: &GlobalConfig,
        target_client: Option<&str>,
        update_all: bool,
        abort_signal: AbortSignal,
    ) -> Result<()> {
        let config_path = Self::config_file();
        if !config_path.exists() {
            bail!(
                "{} '{}'",
                tr("Config file not found at", "未找到配置文件"),
                config_path.display()
            );
        }

        let cfg_snapshot = config.read().clone();
        let mut all_clients: Vec<(usize, String, ClientConfig, Vec<String>, bool)> = Vec::new();

        for (idx, client_cfg) in cfg_snapshot.clients.iter().enumerate() {
            if let Some((name, is_default_target, existing_models)) = client_config_info(client_cfg)
            {
                all_clients.push((
                    idx,
                    name,
                    client_cfg.clone(),
                    existing_models,
                    is_default_target,
                ));
            }
        }

        if all_clients.is_empty() {
            bail!(
                "{}",
                tr(
                    "No providers configured in config.yaml.",
                    "config.yaml 中尚未配置任何模型供应商。"
                )
            );
        }

        let targets: Vec<(usize, String, ClientConfig, Vec<String>)> = if update_all {
            let defaults: Vec<_> = all_clients
                .iter()
                .filter(|(_, _, _, _, is_def)| *is_def)
                .map(|(idx, name, cfg, models, _)| {
                    (*idx, name.clone(), cfg.clone(), models.clone())
                })
                .collect();
            if defaults.is_empty() {
                all_clients
                    .iter()
                    .map(|(idx, name, cfg, models, _)| {
                        (*idx, name.clone(), cfg.clone(), models.clone())
                    })
                    .collect()
            } else {
                defaults
            }
        } else if let Some(target) = target_client {
            let matched: Vec<_> = all_clients
                .iter()
                .filter(|(_, name, _, _, _)| name == target)
                .map(|(idx, name, cfg, models, _)| {
                    (*idx, name.clone(), cfg.clone(), models.clone())
                })
                .collect();
            if matched.is_empty() {
                let all_names: Vec<_> = all_clients
                    .iter()
                    .map(|(_, n, _, _, _)| n.clone())
                    .collect();
                bail!(
                    "{} '{target}'. {}: {}",
                    tr(
                        "Provider not found in config.yaml:",
                        "config.yaml 中未找到供应商"
                    ),
                    tr("Configured providers", "已配置的供应商"),
                    all_names.join(", ")
                );
            }
            matched
        } else {
            if !*IS_STDOUT_TERMINAL {
                bail!(
                    "{}",
                    tr(
                        "Interactive provider selection requires a TTY. Use `--update-models <PROVIDER>` or `--update-all-models`.",
                        "交互式选择供应商需要终端 TTY。请使用 `--update-models <PROVIDER>` 或 `--update-all-models`。"
                    )
                );
            }
            let provider_names: Vec<String> = all_clients
                .iter()
                .map(|(_, n, _, _, _)| n.clone())
                .collect();
            let default_indices: Vec<usize> = all_clients
                .iter()
                .enumerate()
                .filter_map(|(i, (_, _, _, _, is_def))| if *is_def { Some(i) } else { None })
                .collect();
            let selected_names = MultiSelect::new(
                tr(
                    "Select provider(s) to update models (Space to toggle, Enter to confirm):",
                    "选择要更新模型的供应商（空格勾选/取消，回车确认）：",
                ),
                provider_names,
            )
            .with_default(&default_indices)
            .with_validator(|list: &[ListOption<&String>]| {
                if list.is_empty() {
                    Ok(Validation::Invalid(
                        tr(
                            "At least one provider must be selected",
                            "至少需要选择一个供应商",
                        )
                        .into(),
                    ))
                } else {
                    Ok(Validation::Valid)
                }
            })
            .prompt()?;
            let sel_set: HashSet<String> = selected_names.into_iter().collect();
            all_clients
                .into_iter()
                .filter(|(_, name, _, _, _)| sel_set.contains(name))
                .map(|(idx, name, cfg, models, _)| (idx, name, cfg, models))
                .collect()
        };

        let mut raw_content = read_to_string(&config_path)
            .with_context(|| format!("Failed to read '{}'", config_path.display()))?;
        let original_content = raw_content.clone();

        let single_target = !update_all && targets.len() == 1;
        let current_model_id = cfg_snapshot.model_id.clone();
        let mut updated_clients = 0usize;
        let mut failed_clients = 0usize;
        let mut any_default_removed = false;

        for (idx, client_name, client_cfg, _existing_models) in targets {
            let spinner_msg = format!(
                "{} [{client_name}]",
                tr("Fetching models for", "正在获取模型列表")
            );
            let fetched_res = abortable_run_with_spinner(
                fetch_models_for_client(&cfg_snapshot, &client_cfg),
                &spinner_msg,
                abort_signal.clone(),
            )
            .await;

            let fetched_models = match fetched_res {
                Ok(models) => models,
                Err(err) => {
                    failed_clients += 1;
                    if single_target {
                        return Err(err).with_context(|| {
                            format!(
                                "{} '{client_name}'",
                                tr(
                                    "Failed to fetch models for provider",
                                    "获取供应商模型列表失败"
                                )
                            )
                        });
                    }
                    eprintln!(
                        "✗ [{client_name}] {}: {err}",
                        tr("Fetch models failed", "获取模型列表失败")
                    );
                    continue;
                }
            };

            let selected_models = if *IS_STDOUT_TERMINAL {
                // Pre-select ALL fetched models by default; user may uncheck unwanted ones
                let defaults: Vec<usize> = (0..fetched_models.len()).collect();
                let prompt = format!(
                    "[{client_name}] {}",
                    tr(
                        "Select models to import (all selected by default; Space to uncheck, Enter to confirm):",
                        "勾选要导入的模型（默认全选，空格取消勾选，回车确认）："
                    )
                );
                let help = tr(
                    "Type to filter, Space to toggle, Enter to confirm",
                    "输入关键字筛选，空格勾选/取消，↑↓移动，回车确认",
                );
                MultiSelect::new(&prompt, fetched_models)
                    .with_default(&defaults)
                    .with_help_message(help)
                    .prompt()?
            } else {
                fetched_models
            };

            let (next_content, stats) = yaml_edit::update_client_models(
                &raw_content,
                idx,
                &client_name,
                &selected_models,
                infer_model_data,
            )?;
            raw_content = next_content;
            updated_clients += 1;

            if stats
                .removed
                .iter()
                .any(|m| format!("{client_name}:{m}") == current_model_id)
            {
                any_default_removed = true;
            }

            println!(
                "• [{client_name}] +{added} / -{removed} / ={kept}",
                added = stats.added.len(),
                removed = stats.removed.len(),
                kept = stats.kept.len()
            );
            if !stats.added.is_empty() {
                println!("  {}: {}", tr("Added", "新增"), stats.added.join(", "));
            }
            if !stats.removed.is_empty() {
                println!("  {}: {}", tr("Removed", "移除"), stats.removed.join(", "));
            }
        }

        if raw_content != original_content {
            yaml_edit::write_config_file(&config_path, &raw_content)?;
            println!("✓ {} '{}'", tr("Updated", "已更新"), config_path.display());
        } else if updated_clients > 0 {
            println!("{}", tr("No model changes.", "模型列表无变化。"));
        }

        if any_default_removed {
            println!(
                "{}",
                warning_text(&format!(
                    "⚠ {} '{}'. {}",
                    tr(
                        "Current default model was removed:",
                        "当前默认模型已被移除："
                    ),
                    current_model_id,
                    tr(
                        "Run `aichat-lg --set-default-model` to choose a new default model.",
                        "请运行 `aichat-lg --set-default-model` 重新设置默认模型。"
                    )
                ))
            );
        }

        if updated_clients == 0 && failed_clients > 0 {
            bail!(
                "{}",
                tr(
                    "Failed to update models for all target providers.",
                    "所有目标供应商的模型更新均失败。"
                )
            );
        }

        Ok(())
    }

    pub fn delete_models(config: &GlobalConfig, model_arg: Option<&str>) -> Result<()> {
        let config_path = Self::config_file();
        if !config_path.exists() {
            bail!(
                "{} '{}'",
                tr("Config file not found at", "未找到配置文件"),
                config_path.display()
            );
        }

        let cfg = config.read().clone();
        let mut explicit_entries: Vec<(usize, String, String, String)> = Vec::new();
        for (idx, client_cfg) in cfg.clients.iter().enumerate() {
            if let Some((client_name, _, models)) = client_config_info(client_cfg) {
                for m in models {
                    let full_id = format!("{client_name}:{m}");
                    explicit_entries.push((idx, client_name.clone(), m, full_id));
                }
            }
        }

        if explicit_entries.is_empty() {
            bail!(
                "{}",
                tr(
                    "No explicit models configured in config.yaml to delete.",
                    "config.yaml 中没有可删除的显式模型配置。"
                )
            );
        }

        let to_delete_ids: HashSet<String> = match model_arg {
            Some(target) => {
                let exact_matches: Vec<_> = explicit_entries
                    .iter()
                    .filter(|(_, _, m, id)| id == target || m == target)
                    .map(|(_, _, _, id)| id.clone())
                    .collect();
                if exact_matches.is_empty() {
                    bail!(
                        "{} '{target}'. {}",
                        tr(
                            "Model not found in config.yaml:",
                            "config.yaml 中未找到模型"
                        ),
                        tr(
                            "Run `aichat-lg --list-models` to see available models.",
                            "请运行 `aichat-lg --list-models` 查看可用模型。"
                        )
                    );
                }
                exact_matches.into_iter().collect()
            }
            None => {
                if !*IS_STDOUT_TERMINAL {
                    bail!(
                        "{}",
                        tr(
                            "Interactive model deletion requires a TTY. Pass `--delete-model <MODEL>`.",
                            "交互式删除模型需要终端 TTY。请使用 `--delete-model <MODEL>` 指定模型。"
                        )
                    );
                }
                let all_ids: Vec<String> = explicit_entries
                    .iter()
                    .map(|(_, _, _, id)| id.clone())
                    .collect();
                let selected = MultiSelect::new(
                    tr(
                        "Select model(s) to delete (Space to toggle, Enter to confirm):",
                        "选择要删除的模型（空格勾选，回车确认）：",
                    ),
                    all_ids,
                )
                .with_validator(|list: &[ListOption<&String>]| {
                    if list.is_empty() {
                        Ok(Validation::Invalid(
                            tr(
                                "At least one model must be selected",
                                "至少需要选择一个模型",
                            )
                            .into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?;
                if !manage::confirm_delete_interactive(tr("model(s)", "个模型"), &selected)? {
                    return Ok(());
                }
                selected.into_iter().collect()
            }
        };

        let mut raw_content = read_to_string(&config_path)?;
        let mut by_client: IndexMap<usize, (String, Vec<String>)> = IndexMap::new();
        for (idx, client_name, model_name, full_id) in &explicit_entries {
            let entry = by_client
                .entry(*idx)
                .or_insert_with(|| (client_name.clone(), Vec::new()));
            if !to_delete_ids.contains(full_id) {
                entry.1.push(model_name.clone());
            }
        }

        let mut deleted_count = 0usize;
        for (idx, (client_name, kept_models)) in by_client {
            let (next_content, stats) = yaml_edit::update_client_models(
                &raw_content,
                idx,
                &client_name,
                &kept_models,
                infer_model_data,
            )?;
            if !stats.removed.is_empty() {
                deleted_count += stats.removed.len();
                raw_content = next_content;
            }
        }

        if deleted_count > 0 {
            yaml_edit::write_config_file(&config_path, &raw_content)?;
            println!(
                "✓ {} {deleted_count} {}.",
                tr("Deleted", "已删除"),
                tr("model(s)", "个模型")
            );
            if to_delete_ids.contains(&cfg.model_id) {
                println!(
                    "{}",
                    warning_text(&format!(
                        "⚠ {} '{}'. {}",
                        tr(
                            "Current default model was deleted:",
                            "当前默认模型已被删除："
                        ),
                        cfg.model_id,
                        tr(
                            "Run `aichat-lg --set-default-model` to set a new one.",
                            "请运行 `aichat-lg --set-default-model` 设置新的默认模型。"
                        )
                    ))
                );
            }
        }

        Ok(())
    }

    pub fn set_default_model(config: &GlobalConfig, model_arg: Option<&str>) -> Result<()> {
        let config_path = Self::config_file();
        if !config_path.exists() {
            bail!(
                "{} '{}'",
                tr("Config file not found at", "未找到配置文件"),
                config_path.display()
            );
        }

        let fresh_cfg = Self::load_from_file(&config_path)?;
        let chat_models = list_models(&fresh_cfg, ModelType::Chat);
        if chat_models.is_empty() {
            bail!(
                "{}",
                tr(
                    "No available chat models found in config.yaml",
                    "config.yaml 中没有可用的对话模型"
                )
            );
        }

        let target_model_id = match model_arg {
            Some(input) => {
                if let Some(found) = chat_models.iter().find(|m| m.id() == input) {
                    found.id()
                } else if !input.contains(':') {
                    if let Some(found) = chat_models.iter().find(|m| m.client_name() == input) {
                        found.id()
                    } else {
                        bail!(
                            "{} '{input}'. {}",
                            tr("Unknown chat model", "未知的对话模型"),
                            tr(
                                "Run `aichat-lg --list-models` to see available models.",
                                "请运行 `aichat-lg --list-models` 查看可用模型。"
                            )
                        );
                    }
                } else {
                    let retrieved = Model::retrieve_model(&fresh_cfg, input, ModelType::Chat)?;
                    let client_has_models = list_all_models(&fresh_cfg)
                        .iter()
                        .any(|m| m.client_name() == retrieved.client_name());
                    if client_has_models {
                        bail!(
                            "{} '{input}'. {}",
                            tr("Unknown chat model", "未知的对话模型"),
                            tr(
                                "Run `aichat-lg --list-models` to see available models.",
                                "请运行 `aichat-lg --list-models` 查看可用模型。"
                            )
                        );
                    }
                    println!(
                        "{}",
                        warning_text(&format!(
                            "⚠ {} '{}'",
                            tr(
                                "Client has no explicit model list; setting model anyway:",
                                "该客户端未配置显式模型列表，仍将写入默认模型："
                            ),
                            retrieved.id()
                        ))
                    );
                    retrieved.id()
                }
            }
            None => {
                if !*IS_STDOUT_TERMINAL {
                    bail!(
                        "{}",
                        tr(
                            "Interactive model selection requires a TTY. Pass `--set-default-model <MODEL>`.",
                            "交互式选择默认模型需要终端 TTY。请使用 `--set-default-model <MODEL>` 指定模型。"
                        )
                    );
                }
                match fresh_cfg.pick_item("model", None)? {
                    Some(selected) => selected,
                    None => return Ok(()),
                }
            }
        };

        let raw_content = read_to_string(&config_path)
            .with_context(|| format!("Failed to read '{}'", config_path.display()))?;
        let updated = yaml_edit::set_top_level_scalar(&raw_content, "model", &target_model_id)?;
        yaml_edit::write_config_file(&config_path, &updated)?;

        {
            let mut guard = config.write();
            guard.model_id = target_model_id.clone();
            if let Ok(model) = Model::retrieve_model(&fresh_cfg, &target_model_id, ModelType::Chat)
            {
                guard.model = model;
            }
        }

        println!(
            "✓ {} '{target_model_id}'.",
            tr("Default model set to", "已将默认模型设置为")
        );

        let env_key = get_env_name("model");
        if env::var(&env_key).is_ok() {
            println!(
                "{}",
                warning_text(&format!(
                    "⚠ {} {env_key} {}",
                    tr("Note: environment variable", "提示：检测到环境变量"),
                    tr(
                        "is set and will override config.yaml.",
                        "已设置，运行时将优先于 config.yaml 中的默认模型。"
                    )
                ))
            );
        }

        Ok(())
    }

    pub fn set_default_language(lang_arg: Option<&str>) -> Result<()> {
        let setting = match lang_arg {
            Some(v) => normalize_lang_setting(v)?,
            None => {
                if !*IS_STDOUT_TERMINAL {
                    bail!(
                        "{}",
                        tr(
                            "Interactive language selection requires a TTY. Pass `--set-language <en|zh|auto>`.",
                            "交互式语言设置需要终端 TTY。请使用 `--set-language <en|zh|auto>`。"
                        )
                    );
                }
                let options = vec![
                    "en   - English",
                    "zh   - 简体中文",
                    "auto - Follow system locale / 跟随系统语言",
                ];
                let selected = Select::new(
                    tr("Select display language:", "选择默认显示语言："),
                    options,
                )
                .prompt()?;
                if selected.starts_with("zh") {
                    "zh"
                } else if selected.starts_with("auto") {
                    "auto"
                } else {
                    "en"
                }
            }
        };

        let resolved = resolve_lang_value(setting)?;
        set_lang(resolved);

        let config_path = Self::config_file();
        if !config_path.exists() {
            bail!(
                "{} '{}'",
                tr("Config file not found at", "未找到配置文件"),
                config_path.display()
            );
        }

        let raw_content = read_to_string(&config_path)
            .with_context(|| format!("Failed to read '{}'", config_path.display()))?;
        let updated = yaml_edit::set_top_level_scalar(&raw_content, "language", setting)?;
        yaml_edit::write_config_file(&config_path, &updated)?;

        println!(
            "✓ {} '{setting}'.",
            tr("Default language set to", "已将默认显示语言设置为")
        );

        let env_key = get_env_name("language");
        if env::var(&env_key).is_ok() {
            println!(
                "{}",
                warning_text(&format!(
                    "⚠ {} {env_key} {}",
                    tr("Note: environment variable", "提示：检测到环境变量"),
                    tr(
                        "is set and will override config.yaml.",
                        "已设置，运行时将优先于 config.yaml。"
                    )
                ))
            );
        }

        Ok(())
    }

    pub async fn add_provider(config: &GlobalConfig, provider_arg: Option<&str>) -> Result<()> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Adding a provider interactively requires a terminal (TTY).",
                    "交互式添加服务商需要终端 (TTY) 环境。"
                )
            );
        }

        let config_path = Self::config_file();
        if !config_path.exists() {
            create_config_file(&config_path).await?;
            return Ok(());
        }

        let available_types = list_client_types();
        let provider = match provider_arg {
            Some(p) => {
                if !available_types.contains(&p) {
                    bail!(
                        "{} '{p}'. {}: {}",
                        tr("Unknown provider type", "未知的服务商类型"),
                        tr("Supported types", "支持的类型"),
                        available_types.join(", ")
                    );
                }
                p
            }
            None => Select::new(
                tr("API Provider (required):", "选择 API 服务商（必选）："),
                available_types,
            )
            .prompt()?,
        };

        let (mut default_model, clients_json) = create_client_config(provider).await?;
        let mut client_obj = clients_json
            .as_array()
            .and_then(|arr| arr.first())
            .cloned()
            .ok_or_else(|| anyhow!("Failed to build client config"))?;

        let existing_names: HashSet<String> =
            list_client_names(&config.read()).into_iter().collect();
        let initial_name = client_obj
            .get("name")
            .and_then(|v| v.as_str())
            .or_else(|| client_obj.get("type").and_then(|v| v.as_str()))
            .unwrap_or(provider)
            .to_string();

        let final_name = if existing_names.contains(&initial_name) {
            println!(
                "{}",
                warning_text(&format!(
                    "⚠ {} '{initial_name}' {}",
                    tr("Client", "客户端"),
                    tr(
                        "already exists in config.yaml. Please enter a unique name.",
                        "已存在于 config.yaml 中，请输入一个新的唯一名称。"
                    )
                ))
            );
            let names_for_check = existing_names.clone();
            let unique_name = Text::new(tr(
                "Unique Provider Name (required):",
                "输入唯一服务商名称（必填）：",
            ))
            .with_validator(move |input: &str| {
                let trimmed = input.trim();
                if trimmed.is_empty() {
                    Ok(Validation::Invalid(
                        tr("This field is required", "此项为必填").into(),
                    ))
                } else if names_for_check.contains(trimmed) {
                    Ok(Validation::Invalid(
                        tr("This provider name already exists", "该名称已存在").into(),
                    ))
                } else {
                    Ok(Validation::Valid)
                }
            })
            .prompt()?;
            let unique_name = unique_name.trim().replace(' ', "-");
            client_obj["name"] = unique_name.clone().into();
            if let Some((_, model_part)) = default_model.split_once(':') {
                default_model = format!("{unique_name}:{model_part}");
            } else {
                default_model = unique_name.clone();
            }
            unique_name
        } else {
            initial_name
        };

        let raw_content = read_to_string(&config_path)
            .with_context(|| format!("Failed to read '{}'", config_path.display()))?;
        let updated = yaml_edit::append_client_config(&raw_content, &client_obj)?;
        yaml_edit::write_config_file(&config_path, &updated)?;

        println!(
            "✓ {} '{final_name}' -> '{}'.",
            tr("Added provider", "已添加服务商"),
            config_path.display()
        );

        let set_default_prompt = format!(
            "{} '{default_model}'?",
            tr(
                "Set the new model as your default chat model:",
                "是否将新模型设为默认对话模型："
            )
        );
        let set_default = localized_confirm(&set_default_prompt, false).prompt()?;
        if set_default {
            let fresh_raw = read_to_string(&config_path)?;
            let with_default =
                yaml_edit::set_top_level_scalar(&fresh_raw, "model", &default_model)?;
            yaml_edit::write_config_file(&config_path, &with_default)?;
            println!(
                "✓ {} '{default_model}'.",
                tr("Default model set to", "已将默认模型设置为")
            );
        }

        Ok(())
    }
    pub fn delete_provider(config: &GlobalConfig, provider_arg: Option<&str>) -> Result<()> {
        let config_path = Self::config_file();
        if !config_path.exists() {
            bail!(
                "{} '{}'",
                tr("Config file not found at", "未找到配置文件"),
                config_path.display()
            );
        }

        let cfg = config.read().clone();
        let clients: Vec<(usize, String)> = cfg
            .clients
            .iter()
            .enumerate()
            .filter_map(|(i, c)| client_config_info(c).map(|(n, _, _)| (i, n)))
            .collect();
        if clients.is_empty() {
            bail!(
                "{}",
                tr(
                    "No providers configured in config.yaml.",
                    "config.yaml 中尚未配置任何模型供应商。"
                )
            );
        }

        let selected: Vec<(usize, String)> = match provider_arg {
            Some(target) => {
                let found: Vec<_> = clients
                    .into_iter()
                    .filter(|(_, name)| name == target)
                    .collect();
                if found.is_empty() {
                    bail!(
                        "{} '{target}'",
                        tr(
                            "Provider not found in config.yaml:",
                            "config.yaml 中未找到供应商"
                        )
                    );
                }
                found
            }
            None => {
                if !*IS_STDOUT_TERMINAL {
                    bail!(
                        "{}",
                        tr(
                            "Interactive provider deletion requires a TTY. Pass `--delete-provider <PROVIDER>`.",
                            "交互式删除供应商需要终端 TTY。请使用 `--delete-provider <PROVIDER>` 指定。"
                        )
                    );
                }
                let names: Vec<String> = clients.iter().map(|(_, n)| n.clone()).collect();
                let picked = MultiSelect::new(
                    tr(
                        "Select provider(s) to delete (Space to toggle, Enter to confirm):",
                        "选择要删除的模型供应商（空格勾选，回车确认）：",
                    ),
                    names,
                )
                .with_validator(|list: &[ListOption<&String>]| {
                    if list.is_empty() {
                        Ok(Validation::Invalid(
                            tr(
                                "At least one provider must be selected",
                                "至少需要选择一个供应商",
                            )
                            .into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?;
                if !manage::confirm_delete_interactive(tr("provider(s)", "个供应商"), &picked)?
                {
                    return Ok(());
                }
                let set: HashSet<String> = picked.into_iter().collect();
                clients
                    .into_iter()
                    .filter(|(_, name)| set.contains(name))
                    .collect()
            }
        };

        let mut raw_content = read_to_string(&config_path)?;
        let mut deleted_names = Vec::new();
        // Delete from highest index down so earlier indices remain valid
        let mut sorted = selected;
        sorted.sort_by_key(|a| std::cmp::Reverse(a.0));
        for (idx, name) in sorted {
            raw_content = yaml_edit::delete_client_config(&raw_content, idx, &name)?;
            deleted_names.push(name);
        }
        deleted_names.reverse();
        yaml_edit::write_config_file(&config_path, &raw_content)?;

        println!(
            "✓ {}: {}",
            tr("Deleted provider(s)", "已删除模型供应商"),
            deleted_names.join(", ")
        );

        let default_prefix = cfg.model_id.split(':').next().unwrap_or("");
        if deleted_names.iter().any(|n| n == default_prefix) {
            println!(
                "{}",
                warning_text(&format!(
                    "⚠ {} '{}'. {}",
                    tr(
                        "Current default model belonged to a deleted provider:",
                        "当前默认模型所属的供应商已被删除："
                    ),
                    cfg.model_id,
                    tr(
                        "Run `aichat-lg --set-default-model` to set a new default model.",
                        "请运行 `aichat-lg --set-default-model` 重新设置默认模型。"
                    )
                ))
            );
        }

        Ok(())
    }

    pub fn delete_session(config: &GlobalConfig, name_arg: Option<&str>) -> Result<()> {
        let cfg = config.read();
        let names = match name_arg {
            Some(name) => {
                let path = cfg.session_file(name);
                if !path.exists() {
                    bail!("{} '{name}'", tr("Session not found:", "未找到会话："));
                }
                vec![name.to_string()]
            }
            None => {
                if !*IS_STDOUT_TERMINAL {
                    bail!(
                        "{}",
                        tr(
                            "Interactive session deletion requires a TTY. Pass `--delete-session <SESSION>`.",
                            "交互式删除会话需要终端 TTY。请使用 `--delete-session <SESSION>`。"
                        )
                    );
                }
                let all = cfg.list_all_session_names();
                if all.is_empty() {
                    bail!("{}", tr("No sessions to delete.", "没有可删除的会话。"));
                }
                let picked = MultiSelect::new(
                    tr(
                        "Select session(s) to delete (Space to toggle, Enter to confirm):",
                        "选择要删除的会话（空格勾选，回车确认）：",
                    ),
                    all,
                )
                .with_validator(|list: &[ListOption<&String>]| {
                    if list.is_empty() {
                        Ok(Validation::Invalid(
                            tr(
                                "At least one session must be selected",
                                "至少需要选择一个会话",
                            )
                            .into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?;
                if !manage::confirm_delete_interactive(tr("session(s)", "个会话"), &picked)? {
                    return Ok(());
                }
                picked
            }
        };

        for name in &names {
            let path = cfg.session_file(name);
            remove_file(&path)
                .with_context(|| format!("Failed to delete session '{}'", path.display()))?;
        }
        println!(
            "✓ {}: {}",
            tr("Deleted session(s)", "已删除会话"),
            names.join(", ")
        );
        Ok(())
    }

    pub fn add_role(name: &str, prompt_text: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name == TEMP_ROLE_NAME {
            bail!("{}", tr("Invalid role name.", "无效的角色名称。"));
        }
        let path = Self::role_file(name);
        if path.exists() {
            bail!(
                "{} '{name}' ({})",
                tr("Role already exists:", "角色已存在："),
                path.display()
            );
        }
        ensure_parent_exists(&path)?;
        std::fs::write(&path, format!("{prompt_text}\n"))
            .with_context(|| format!("Failed to write role to '{}'", path.display()))?;
        println!(
            "✓ {} '{name}' -> '{}'.",
            tr("Created role", "已创建角色"),
            path.display()
        );
        Ok(())
    }

    pub fn delete_role(name_arg: Option<&str>) -> Result<()> {
        let custom_roles = Self::list_roles(false);
        let names = match name_arg {
            Some(name) => {
                if !custom_roles.iter().any(|r| r == name) {
                    if Role::list_builtin_role_names().iter().any(|r| r == name) {
                        bail!(
                            "{} '{name}'",
                            tr("Cannot delete built-in role", "无法删除内置角色")
                        );
                    }
                    bail!(
                        "{} '{name}'",
                        tr("Custom role not found:", "未找到自定义角色：")
                    );
                }
                vec![name.to_string()]
            }
            None => {
                if !*IS_STDOUT_TERMINAL {
                    bail!(
                        "{}",
                        tr(
                            "Interactive role deletion requires a TTY. Pass `--delete-role <ROLE>`.",
                            "交互式删除角色需要终端 TTY。请使用 `--delete-role <ROLE>`。"
                        )
                    );
                }
                if custom_roles.is_empty() {
                    bail!(
                        "{}",
                        tr("No custom roles to delete.", "没有可删除的自定义角色。")
                    );
                }
                let picked = MultiSelect::new(
                    tr(
                        "Select custom role(s) to delete (Space to toggle, Enter to confirm):",
                        "选择要删除的自定义角色（空格勾选，回车确认）：",
                    ),
                    custom_roles,
                )
                .with_validator(|list: &[ListOption<&String>]| {
                    if list.is_empty() {
                        Ok(Validation::Invalid(
                            tr("At least one role must be selected", "至少需要选择一个角色").into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?;
                if !manage::confirm_delete_interactive(tr("role(s)", "个角色"), &picked)? {
                    return Ok(());
                }
                picked
            }
        };

        for name in &names {
            let path = Self::role_file(name);
            remove_file(&path)
                .with_context(|| format!("Failed to delete role '{}'", path.display()))?;
        }
        println!(
            "✓ {}: {}",
            tr("Deleted role(s)", "已删除角色"),
            names.join(", ")
        );
        Ok(())
    }

    pub fn delete_rag(name_arg: Option<&str>) -> Result<()> {
        Self::delete_named_items(
            Self::rags_dir(),
            Some(".yaml"),
            name_arg,
            tr("RAG", "RAG 知识库"),
            "--delete-rag <RAG>",
        )
    }

    pub fn delete_macro(name_arg: Option<&str>) -> Result<()> {
        Self::delete_named_items(
            Self::macros_dir(),
            Some(".yaml"),
            name_arg,
            tr("macro", "宏"),
            "--delete-macro <MACRO>",
        )
    }

    pub fn delete_agent(name_arg: Option<&str>) -> Result<()> {
        let agents = list_agents();
        if agents.is_empty() {
            bail!(
                "{}",
                tr("No agents found to delete.", "没有可删除的智能体。")
            );
        }
        let targets = match name_arg {
            Some(name) => {
                if !agents.iter().any(|a| a == name) {
                    bail!("{} '{name}'", tr("Agent not found:", "未找到智能体："));
                }
                vec![name.to_string()]
            }
            None => {
                if !*IS_STDOUT_TERMINAL {
                    bail!(
                        "{}",
                        tr(
                            "Interactive agent deletion requires a TTY. Pass `--delete-agent <AGENT>`.",
                            "交互式删除智能体需要终端 TTY。请使用 `--delete-agent <智能体名>`。"
                        )
                    );
                }
                let picked = crate::i18n::localized_multiselect(
                    tr("Select agent(s) to delete:", "选择要删除的智能体："),
                    agents,
                )
                .with_validator(|list: &[ListOption<&String>]| {
                    if list.is_empty() {
                        Ok(Validation::Invalid(
                            tr("At least one item must be selected", "至少需要选择一项").into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?;
                if !manage::confirm_delete_interactive(tr("agent(s)", "个智能体"), &picked)? {
                    return Ok(());
                }
                picked
            }
        };

        let mut also_delete_data = false;
        let has_any_data = targets
            .iter()
            .any(|name| Self::agent_data_dir(name).exists());
        if has_any_data && *IS_STDOUT_TERMINAL {
            also_delete_data = localized_confirm(
                tr(
                    "Also delete their runtime data (sessions, agent config, agent RAG)?",
                    "是否一并删除其运行数据（会话、config.yaml、专属 RAG）？",
                ),
                true,
            )
            .prompt()?;
        }

        let target_set: HashSet<&str> = targets.iter().map(|s| s.as_str()).collect();
        for name in &targets {
            let def_dir = Self::agent_functions_dir(name);
            if def_dir.exists() {
                remove_dir_all(&def_dir).with_context(|| {
                    format!("Failed to delete agent definition '{}'", def_dir.display())
                })?;
            }
            if also_delete_data {
                let data_dir = Self::agent_data_dir(name);
                if data_dir.exists() {
                    remove_dir_all(&data_dir).with_context(|| {
                        format!("Failed to delete agent data '{}'", data_dir.display())
                    })?;
                }
            }
        }

        // Remove deleted entries from functions/agents.txt if present
        let agents_txt = Self::functions_dir().join("agents.txt");
        if let Ok(contents) = read_to_string(&agents_txt) {
            let filtered: Vec<&str> = contents
                .lines()
                .filter(|line| !target_set.contains(line.trim()))
                .collect();
            let mut out = filtered.join("\n");
            if !out.is_empty() {
                out.push('\n');
            }
            let _ = write_file_atomic(&agents_txt, out.as_bytes(), false);
        }

        println!(
            "✓ {}: {}",
            tr("Deleted agent(s)", "已删除智能体"),
            targets.join(", ")
        );
        Ok(())
    }

    pub fn delete_agent_data(name_arg: Option<&str>) -> Result<()> {
        Self::delete_named_items(
            Self::agents_data_dir(),
            None,
            name_arg,
            tr("agent data", "智能体数据"),
            "--delete-agent-data <AGENT>",
        )
    }

    fn delete_named_items(
        dir: PathBuf,
        file_ext: Option<&str>,
        name_arg: Option<&str>,
        label: &str,
        flag_hint: &str,
    ) -> Result<()> {
        let mut available = Vec::new();
        if let Ok(rd) = read_dir(&dir) {
            for entry in rd.flatten() {
                let name = entry.file_name();
                match file_ext {
                    Some(ext) => {
                        if let Some(s) = name.to_string_lossy().strip_suffix(ext) {
                            available.push(s.to_string());
                        }
                    }
                    None => {
                        if entry.path().is_dir() {
                            available.push(name.to_string_lossy().to_string());
                        }
                    }
                }
            }
        }
        available.sort_unstable();

        let targets = match name_arg {
            Some(name) => {
                if !available.iter().any(|v| v == name) {
                    bail!("{} '{name}'", tr("Item not found:", "未找到目标项："));
                }
                vec![name.to_string()]
            }
            None => {
                if !*IS_STDOUT_TERMINAL {
                    bail!(
                        "{} `{flag_hint}`.",
                        tr(
                            "Interactive deletion requires a TTY. Pass",
                            "交互式删除需要终端 TTY。请指定"
                        )
                    );
                }
                if available.is_empty() {
                    bail!("{} {label}", tr("No items to delete for", "没有可删除的"));
                }
                let picked = MultiSelect::new(
                    &format!(
                        "{} {label}:",
                        tr("Select items to delete for", "选择要删除的")
                    ),
                    available,
                )
                .with_validator(|list: &[ListOption<&String>]| {
                    if list.is_empty() {
                        Ok(Validation::Invalid(
                            tr("At least one item must be selected", "至少需要选择一项").into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?;
                if !manage::confirm_delete_interactive(label, &picked)? {
                    return Ok(());
                }
                picked
            }
        };

        for name in &targets {
            match file_ext {
                Some(ext) => {
                    let path = dir.join(format!("{name}{ext}"));
                    remove_file(&path)?;
                }
                None => {
                    let path = dir.join(name);
                    remove_dir_all(&path)?;
                }
            }
        }
        println!(
            "✓ {} {label}: {}",
            tr("Deleted", "已删除"),
            targets.join(", ")
        );
        Ok(())
    }

    pub fn current_model(&self) -> &Model {
        if let Some(session) = self.session.as_ref() {
            session.model()
        } else if let Some(agent) = self.agent.as_ref() {
            agent.model()
        } else if let Some(role) = self.role.as_ref() {
            role.model()
        } else {
            &self.model
        }
    }

    pub fn role_like_mut(&mut self) -> Option<&mut dyn RoleLike> {
        if let Some(session) = self.session.as_mut() {
            Some(session)
        } else if let Some(agent) = self.agent.as_mut() {
            Some(agent)
        } else if let Some(role) = self.role.as_mut() {
            Some(role)
        } else {
            None
        }
    }

    pub fn extract_role(&self) -> Role {
        if let Some(session) = self.session.as_ref() {
            session.to_role()
        } else if let Some(agent) = self.agent.as_ref() {
            agent.to_role()
        } else if let Some(role) = self.role.as_ref() {
            role.clone()
        } else {
            let mut role = Role::default();
            role.batch_set(
                &self.model,
                self.temperature,
                self.top_p,
                self.use_tools.clone(),
            );
            role
        }
    }

    pub fn info(&self) -> Result<String> {
        if let Some(agent) = &self.agent {
            let output = agent.export()?;
            if let Some(session) = &self.session {
                let session = session
                    .export()?
                    .split('\n')
                    .map(|v| format!("  {v}"))
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(format!("{output}session:\n{session}"))
            } else {
                Ok(output)
            }
        } else if let Some(session) = &self.session {
            session.export()
        } else if let Some(role) = &self.role {
            Ok(role.export())
        } else if let Some(rag) = &self.rag {
            rag.export()
        } else {
            self.sysinfo()
        }
    }

    pub fn sysinfo(&self) -> Result<String> {
        let display_path = |path: &Path| path.display().to_string();
        let wrap = self
            .wrap
            .clone()
            .map_or_else(|| String::from("no"), |v| v.to_string());
        let (rag_reranker_model, rag_top_k) = match &self.rag {
            Some(rag) => rag.get_config(),
            None => (self.rag_reranker_model.clone(), self.rag_top_k),
        };
        let role = self.extract_role();
        let mut items = vec![
            ("model", role.model().id()),
            ("temperature", format_option_value(&role.temperature())),
            ("top_p", format_option_value(&role.top_p())),
            ("use_tools", format_option_value(&role.use_tools())),
            (
                "max_output_tokens",
                role.model()
                    .max_tokens_param()
                    .map(|v| format!("{v} (current model)"))
                    .unwrap_or_else(|| "null".into()),
            ),
            ("save_session", format_option_value(&self.save_session)),
            ("compress_threshold", self.compress_threshold.to_string()),
            (
                "rag_reranker_model",
                format_option_value(&rag_reranker_model),
            ),
            ("rag_top_k", rag_top_k.to_string()),
            ("dry_run", self.dry_run.to_string()),
            ("function_calling", self.function_calling.to_string()),
            ("stream", self.stream.to_string()),
            ("save", self.save.to_string()),
            ("keybindings", self.keybindings.clone()),
            ("wrap", wrap),
            ("wrap_code", self.wrap_code.to_string()),
            ("highlight", self.highlight.to_string()),
            ("theme", format_option_value(&self.theme)),
            ("language", format_option_value(&self.language)),
            ("config_file", display_path(&Self::config_file())),
            ("env_file", display_path(&Self::env_file())),
            ("roles_dir", display_path(&Self::roles_dir())),
            ("sessions_dir", display_path(&self.sessions_dir())),
            ("rags_dir", display_path(&Self::rags_dir())),
            ("macros_dir", display_path(&Self::macros_dir())),
            ("functions_dir", display_path(&Self::functions_dir())),
            ("messages_file", display_path(&self.messages_file())),
        ];
        if let Ok((_, Some(log_path))) = Self::log_config(self.working_mode.is_serve()) {
            items.push(("log_path", display_path(&log_path)));
        }
        let output = items
            .iter()
            .map(|(name, value)| format!("{name:<24}{value}\n"))
            .collect::<Vec<String>>()
            .join("");
        Ok(output)
    }

    pub fn delete(config: &GlobalConfig, kind: &str) -> Result<()> {
        if kind == "agent" {
            return Self::delete_agent(None);
        }
        if kind == "tool" || kind == "tools" {
            return Self::delete_tool(config, None);
        }
        let (dir, file_ext) = match kind {
            "role" => (Self::roles_dir(), Some(".md")),
            "session" => (config.read().sessions_dir(), Some(".yaml")),
            "rag" => (Self::rags_dir(), Some(".yaml")),
            "macro" => (Self::macros_dir(), Some(".yaml")),
            "agent-data" => (Self::agents_data_dir(), None),
            _ => bail!("Unknown kind '{kind}'"),
        };
        let names = if kind == "session" {
            config.read().list_all_session_names()
        } else {
            match read_dir(&dir) {
                Ok(rd) => {
                    let mut names = vec![];
                    for entry in rd.flatten() {
                        let name = entry.file_name();
                        match file_ext {
                            Some(file_ext) => {
                                if let Some(name) = name.to_string_lossy().strip_suffix(file_ext) {
                                    names.push(name.to_string());
                                }
                            }
                            None => {
                                if entry.path().is_dir() {
                                    names.push(name.to_string_lossy().to_string());
                                }
                            }
                        }
                    }
                    names.sort_unstable();
                    names
                }
                Err(_) => vec![],
            }
        };

        if names.is_empty() {
            bail!("{} {kind}", tr("No items to delete for", "没有可删除的"))
        }

        let prompt = format!(
            "{} {kind}:",
            tr("Select items to delete for", "选择要删除的")
        );
        let select_names = MultiSelect::new(&prompt, names)
            .with_validator(|list: &[ListOption<&String>]| {
                if list.is_empty() {
                    Ok(Validation::Invalid(
                        tr("At least one item must be selected", "至少需要选择一项").into(),
                    ))
                } else {
                    Ok(Validation::Valid)
                }
            })
            .prompt()?;
        if !manage::confirm_delete_interactive(kind, &select_names)? {
            return Ok(());
        }

        for name in select_names {
            if kind == "session" {
                let path = config.read().session_file_safe(&name)?;
                remove_file(&path)
                    .with_context(|| format!("Failed to delete {kind} at '{}'", path.display()))?;
                continue;
            }
            match file_ext {
                Some(ext) => {
                    let path = safe_join_named_file(&dir, &name, ext, false)?;
                    remove_file(&path).with_context(|| {
                        format!("Failed to delete {kind} at '{}'", path.display())
                    })?;
                }
                None => {
                    let path = safe_join_path(&dir, &name)
                        .ok_or_else(|| anyhow!("Invalid {kind} name '{name}'"))?;
                    remove_dir_all(&path).with_context(|| {
                        format!("Failed to delete {kind} at '{}'", path.display())
                    })?;
                }
            }
        }
        println!("✓ {} {kind}.", tr("Successfully deleted", "已成功删除"));
        Ok(())
    }

    pub fn set_temperature(&mut self, value: Option<f64>) {
        match self.role_like_mut() {
            Some(role_like) => role_like.set_temperature(value),
            None => self.temperature = value,
        }
    }

    pub fn set_top_p(&mut self, value: Option<f64>) {
        match self.role_like_mut() {
            Some(role_like) => role_like.set_top_p(value),
            None => self.top_p = value,
        }
    }

    pub fn set_use_tools(&mut self, value: Option<String>) {
        if value.is_some() {
            let _ = self.ensure_functions_loaded();
        }
        match self.role_like_mut() {
            Some(role_like) => role_like.set_use_tools(value),
            None => self.use_tools = value,
        }
    }

    pub fn set_save_session(&mut self, value: Option<bool>) {
        if let Some(session) = self.session.as_mut() {
            session.set_save_session(value);
        } else {
            self.save_session = value;
        }
    }

    pub fn set_compress_threshold(&mut self, value: Option<usize>) {
        if let Some(session) = self.session.as_mut() {
            session.set_compress_threshold(value);
        } else {
            self.compress_threshold = value.unwrap_or_default();
        }
    }

    pub fn set_rag_reranker_model(
        config: &GlobalConfig,
        value: Option<String>,
        persist: bool,
    ) -> Result<()> {
        if let Some(id) = &value {
            Model::retrieve_model(&config.read(), id, ModelType::Reranker)?;
        }
        let has_rag = config.read().rag.is_some();
        match has_rag {
            true => update_rag(config, |rag| {
                rag.set_reranker_model(value, persist)?;
                Ok(())
            })?,
            false => config.write().rag_reranker_model = value,
        }
        Ok(())
    }

    pub fn set_rag_top_k(config: &GlobalConfig, value: usize, persist: bool) -> Result<()> {
        let has_rag = config.read().rag.is_some();
        match has_rag {
            true => update_rag(config, |rag| {
                rag.set_top_k(value, persist)?;
                Ok(())
            })?,
            false => config.write().rag_top_k = value,
        }
        Ok(())
    }

    pub fn set_wrap(&mut self, value: &str) -> Result<()> {
        if value == "no" {
            self.wrap = None;
        } else if value == "auto" {
            self.wrap = Some(value.into());
        } else {
            value
                .parse::<u16>()
                .map_err(|_| anyhow!("Invalid wrap value"))?;
            self.wrap = Some(value.into())
        }
        Ok(())
    }

    pub fn set_max_output_tokens(&mut self, value: Option<isize>) {
        match self.role_like_mut() {
            Some(role_like) => {
                let mut model = role_like.model().clone();
                model.set_max_tokens(value, true);
                role_like.set_model(model);
            }
            None => {
                self.model.set_max_tokens(value, true);
            }
        };
    }

    pub fn set_model(&mut self, model_id: &str) -> Result<()> {
        let model = Model::retrieve_model(self, model_id, ModelType::Chat)?;
        match self.role_like_mut() {
            Some(role_like) => role_like.set_model(model),
            None => {
                self.model = model;
            }
        }
        Ok(())
    }

    pub fn use_prompt(&mut self, prompt: &str) -> Result<()> {
        let mut role = Role::new(TEMP_ROLE_NAME, prompt);
        role.set_model(self.current_model().clone());
        self.use_role_obj(role)
    }

    pub fn use_role(&mut self, name: &str) -> Result<()> {
        let role = self.retrieve_role(name)?;
        self.use_role_obj(role)
    }

    pub fn use_role_obj(&mut self, role: Role) -> Result<()> {
        if self.agent.is_some() {
            bail!("Cannot perform this operation because you are using a agent")
        }
        if let Some(session) = self.session.as_mut() {
            session.guard_empty()?;
            session.set_role(role);
        } else {
            self.role = Some(role);
        }
        Ok(())
    }

    pub fn role_info(&self) -> Result<String> {
        if let Some(session) = &self.session {
            if session.role_name().is_some() {
                let role = session.to_role();
                Ok(role.export())
            } else {
                bail!("No session role")
            }
        } else if let Some(role) = &self.role {
            Ok(role.export())
        } else {
            bail!("No role")
        }
    }

    pub fn exit_role(&mut self) -> Result<()> {
        if let Some(session) = self.session.as_mut() {
            session.guard_empty()?;
            session.clear_role();
        } else if self.role.is_some() {
            self.role = None;
        }
        Ok(())
    }

    pub fn retrieve_role(&self, name: &str) -> Result<Role> {
        let names = Self::list_roles(false);
        let mut role = if names.contains(&name.to_string()) {
            let path = Self::role_file(name);
            let content = read_to_string(&path)?;
            Role::new(name, &content)
        } else {
            Role::builtin(name)?
        };
        let current_model = self.current_model().clone();
        match role.model_id() {
            Some(model_id) => {
                if current_model.id() != model_id {
                    let model = Model::retrieve_model(self, model_id, ModelType::Chat)?;
                    role.set_model(model);
                } else {
                    role.set_model(current_model);
                }
            }
            None => {
                role.set_model(current_model);
                if role.temperature().is_none() {
                    role.set_temperature(self.temperature);
                }
                if role.top_p().is_none() {
                    role.set_top_p(self.top_p);
                }
            }
        }
        Ok(role)
    }

    pub fn new_role(&mut self, name: &str) -> Result<()> {
        if self.macro_flag {
            bail!("No role");
        }
        let ans = localized_confirm(tr("Create a new role?", "是否创建新角色？"), true).prompt()?;
        if ans {
            self.upsert_role(name)?;
        } else {
            bail!("No role");
        }
        Ok(())
    }

    pub fn edit_role(&mut self) -> Result<()> {
        let role_name;
        if let Some(session) = self.session.as_ref() {
            if let Some(name) = session.role_name().map(|v| v.to_string()) {
                if session.is_empty() {
                    role_name = Some(name);
                } else {
                    bail!("Cannot perform this operation because you are in a non-empty session")
                }
            } else {
                bail!("No role")
            }
        } else {
            role_name = self.role.as_ref().map(|v| v.name().to_string());
        }
        let name = role_name.ok_or_else(|| anyhow!("No role"))?;
        self.upsert_role(&name)?;
        self.use_role(&name)
    }

    pub fn upsert_role(&mut self, name: &str) -> Result<()> {
        let role_path = Self::role_file(name);
        ensure_parent_exists(&role_path)?;
        let editor = self.editor()?;
        edit_file(&editor, &role_path)?;
        if self.working_mode.is_repl() {
            println!("✓ Saved the role to '{}'.", role_path.display());
        }
        Ok(())
    }

    pub fn save_role(&mut self, name: Option<&str>) -> Result<()> {
        let mut role_name = match &self.role {
            Some(role) => {
                if role.has_args() {
                    bail!("Unable to save the role with arguments (whose name contains '#')")
                }
                match name {
                    Some(v) => v.to_string(),
                    None => role.name().to_string(),
                }
            }
            None => bail!("No role"),
        };
        if role_name == TEMP_ROLE_NAME {
            role_name = Text::new(tr("Role name:", "角色名称："))
                .with_validator(|input: &str| {
                    let input = input.trim();
                    if input.is_empty() {
                        Ok(Validation::Invalid(msg_required().into()))
                    } else if input == TEMP_ROLE_NAME {
                        Ok(Validation::Invalid(
                            tr("This name is reserved", "该名称为保留名称").into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?;
        }
        let role_path = Self::role_file(&role_name);
        if let Some(role) = self.role.as_mut() {
            role.save(&role_name, &role_path, self.working_mode.is_repl())?;
        }

        Ok(())
    }

    pub fn all_roles() -> Vec<Role> {
        let mut roles: HashMap<String, Role> = Role::list_builtin_roles()
            .iter()
            .map(|v| (v.name().to_string(), v.clone()))
            .collect();
        let names = Self::list_roles(false);
        for name in names {
            if let Ok(content) = read_to_string(Self::role_file(&name)) {
                let role = Role::new(&name, &content);
                roles.insert(name, role);
            }
        }
        let mut roles: Vec<_> = roles.into_values().collect();
        roles.sort_unstable_by(|a, b| a.name().cmp(b.name()));
        roles
    }

    pub fn list_roles(with_builtin: bool) -> Vec<String> {
        let mut names = HashSet::new();
        if let Ok(rd) = read_dir(Self::roles_dir()) {
            for entry in rd.flatten() {
                if let Some(name) = entry
                    .file_name()
                    .to_str()
                    .and_then(|v| v.strip_suffix(".md"))
                {
                    names.insert(name.to_string());
                }
            }
        }
        if with_builtin {
            names.extend(Role::list_builtin_role_names());
        }
        let mut names: Vec<_> = names.into_iter().collect();
        names.sort_unstable();
        names
    }

    pub fn has_role(name: &str) -> bool {
        let names = Self::list_roles(true);
        names.contains(&name.to_string())
    }

    pub fn use_session(&mut self, session_name: Option<&str>) -> Result<()> {
        if self.session.is_some() {
            bail!(
                "Already in a session, please run '.exit session' first to exit the current session."
            );
        }
        let mut session;
        match session_name {
            None | Some(TEMP_SESSION_NAME) => {
                let session_file = self.session_file(TEMP_SESSION_NAME);
                if session_file.exists() {
                    remove_file(session_file).with_context(|| {
                        format!("Failed to cleanup previous '{TEMP_SESSION_NAME}' session")
                    })?;
                }
                session = Some(Session::new(self, TEMP_SESSION_NAME));
            }
            Some(name) => {
                let session_path = self.session_file(name);
                if !session_path.exists() {
                    session = Some(Session::new(self, name));
                } else {
                    session = Some(Session::load(self, name, &session_path)?);
                }
            }
        }
        let mut new_session = false;
        if let Some(session) = session.as_mut() {
            if session.is_empty() {
                new_session = true;
                if let Some(LastMessage {
                    input,
                    output,
                    continuous,
                }) = &self.last_message
                {
                    if (*continuous && !output.is_empty())
                        && self.agent.is_some() == input.with_agent()
                    {
                        let ans = localized_confirm(
                            tr(
                                "Start a session that incorporates the last question and answer?",
                                "是否创建包含上一轮问答的会话？",
                            ),
                            false,
                        )
                        .prompt()?;
                        if ans {
                            session.add_message(input, output)?;
                        }
                    }
                }
            }
        }
        self.session = session;
        self.init_agent_session_variables(new_session)?;
        Ok(())
    }

    pub fn session_info(&self) -> Result<String> {
        if let Some(session) = &self.session {
            let render_options = self.render_options()?;
            let mut markdown_render = MarkdownRender::init(render_options)?;
            let agent_info: Option<(String, Vec<String>)> = self.agent.as_ref().map(|agent| {
                let functions = agent
                    .functions()
                    .declarations()
                    .iter()
                    .filter_map(|v| if v.agent { Some(v.name.clone()) } else { None })
                    .collect();
                (agent.name().to_string(), functions)
            });
            session.render(&mut markdown_render, &agent_info)
        } else {
            bail!("No session")
        }
    }

    pub fn exit_session(&mut self) -> Result<()> {
        if let Some(mut session) = self.session.take() {
            let sessions_dir = self.sessions_dir();
            session.exit(&sessions_dir, self.working_mode.is_repl())?;
            self.discontinuous_last_message();
        }
        Ok(())
    }

    pub fn save_session(&mut self, name: Option<&str>) -> Result<()> {
        let session_name = match &self.session {
            Some(session) => match name {
                Some(v) => v.to_string(),
                None => session
                    .autoname()
                    .unwrap_or_else(|| session.name())
                    .to_string(),
            },
            None => bail!("No session"),
        };
        let session_path = self.session_file(&session_name);
        if let Some(session) = self.session.as_mut() {
            session.save(&session_name, &session_path, self.working_mode.is_repl())?;
        }
        Ok(())
    }

    pub fn edit_session(&mut self) -> Result<()> {
        let name = match &self.session {
            Some(session) => session.name().to_string(),
            None => bail!("No session"),
        };
        let session_path = self.session_file(&name);
        self.save_session(Some(&name))?;
        let editor = self.editor()?;
        edit_file(&editor, &session_path).with_context(|| {
            format!(
                "Failed to edit '{}' with '{editor}'",
                session_path.display()
            )
        })?;
        self.session = Some(Session::load(self, &name, &session_path)?);
        self.discontinuous_last_message();
        Ok(())
    }

    pub fn empty_session(&mut self) -> Result<()> {
        if let Some(session) = self.session.as_mut() {
            if let Some(agent) = self.agent.as_ref() {
                session.sync_agent(agent);
            }
            session.clear_messages();
        } else {
            bail!("{}", tr("No session", "当前不在会话中"))
        }
        self.discontinuous_last_message();
        Ok(())
    }

    pub fn undo_session(&mut self) -> Result<String> {
        let question = if let Some(session) = self.session.as_mut() {
            session.undo_last_turn()?
        } else {
            bail!("{}", tr("No session", "当前不在会话中"))
        };
        self.discontinuous_last_message();
        Ok(question)
    }

    pub fn session_turns(&self) -> Result<Vec<SessionTurn>> {
        if let Some(session) = self.session.as_ref() {
            Ok(session.user_turns())
        } else {
            bail!("{}", tr("No session", "当前不在会话中"))
        }
    }

    pub fn rewind_session(&mut self, msg_idx: usize) -> Result<(String, usize)> {
        let res = if let Some(session) = self.session.as_mut() {
            session.rewind_to_turn(msg_idx)?
        } else {
            bail!("{}", tr("No session", "当前不在会话中"))
        };
        self.discontinuous_last_message();
        Ok(res)
    }

    pub fn set_save_session_this_time(&mut self) -> Result<()> {
        if let Some(session) = self.session.as_mut() {
            session.set_save_session_this_time();
        } else {
            bail!("No session")
        }
        Ok(())
    }

    pub fn list_sessions(&self) -> Vec<String> {
        list_file_names(self.sessions_dir(), ".yaml")
    }

    pub fn list_autoname_sessions(&self) -> Vec<String> {
        list_file_names(self.sessions_dir().join("_"), ".yaml")
    }

    pub fn list_all_session_names(&self) -> Vec<String> {
        let mut names = self.list_sessions();
        let mut autonames: Vec<String> = self
            .list_autoname_sessions()
            .into_iter()
            .rev()
            .map(|v| format!("_/{v}"))
            .collect();
        names.append(&mut autonames);
        names
    }

    pub fn build_session_picker_items(&self) -> Vec<PickerItem> {
        self.list_all_session_names()
            .into_iter()
            .map(|name| {
                let path = self.session_file(&name);
                let (model, turn_count, search_secondary, preview) = summarize_session_file(&path);
                let detail = if model.is_empty() {
                    format!("[{turn_count} {}]", tr("turns", "轮"))
                } else {
                    format!("[{model} | {turn_count} {}]", tr("turns", "轮"))
                };
                PickerItem {
                    value: name.clone(),
                    label: name,
                    search_secondary,
                    detail,
                    preview,
                }
            })
            .collect()
    }

    pub fn pick_item(&self, kind: &str, initial_query: Option<&str>) -> Result<Option<String>> {
        let initial_query = initial_query.unwrap_or_default().to_string();
        let (title, items, enable_search_modes, show_preview) = match kind {
            "session" => (
                tr("Select Session", "选择会话").to_string(),
                self.build_session_picker_items(),
                true,
                true,
            ),
            "model" => (
                tr("Select Model", "选择模型").to_string(),
                list_models(self, ModelType::Chat)
                    .into_iter()
                    .map(|m| PickerItem {
                        value: m.id(),
                        label: m.id(),
                        search_secondary: String::new(),
                        detail: m.description(),
                        preview: String::new(),
                    })
                    .collect(),
                false,
                false,
            ),
            "all-model" => (
                tr(
                    "Select Model (Chat / Embedding / Reranker)",
                    "选择模型（含对话/嵌入/重排）",
                )
                .to_string(),
                list_all_models(self)
                    .into_iter()
                    .map(|m| PickerItem {
                        value: m.id(),
                        label: m.id(),
                        search_secondary: m.model_type().to_string(),
                        detail: format!("[{}] {}", m.model_type(), m.description()),
                        preview: String::new(),
                    })
                    .collect(),
                false,
                false,
            ),
            "embedding-model" => (
                tr("Select Embedding Model", "选择 Embedding 嵌入模型").to_string(),
                list_models(self, ModelType::Embedding)
                    .into_iter()
                    .map(|m| PickerItem {
                        value: m.id(),
                        label: m.id(),
                        search_secondary: String::new(),
                        detail: m.description(),
                        preview: String::new(),
                    })
                    .collect(),
                false,
                false,
            ),
            "reranker-model" => (
                tr("Select Reranker Model", "选择 Reranker 重排序模型").to_string(),
                list_models(self, ModelType::Reranker)
                    .into_iter()
                    .map(|m| PickerItem {
                        value: m.id(),
                        label: m.id(),
                        search_secondary: String::new(),
                        detail: m.description(),
                        preview: String::new(),
                    })
                    .collect(),
                false,
                false,
            ),
            "config-key" => (
                tr("Select Config Key", "选择配置项").to_string(),
                CONFIG_SPECS
                    .iter()
                    .map(|spec| {
                        let current = self
                            .get_setting_display(spec.key)
                            .unwrap_or_else(|| "null".into());
                        let guidance_lines = guide::get_config_guidance(spec.key)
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
                        PickerItem {
                            value: spec.key.to_string(),
                            label: spec.key.to_string(),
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
                                guidance_lines
                            ),
                        }
                    })
                    .collect(),
                false,
                true,
            ),
            "role" => (
                tr("Select Role", "选择角色").to_string(),
                Self::list_roles(true)
                    .into_iter()
                    .map(|name| {
                        let preview = self
                            .retrieve_role(&name)
                            .map(|r| r.prompt().to_string())
                            .unwrap_or_default();
                        PickerItem {
                            value: name.clone(),
                            label: name,
                            search_secondary: preview.clone(),
                            detail: String::new(),
                            preview,
                        }
                    })
                    .collect(),
                false,
                true,
            ),
            "custom-role" => (
                tr("Select Custom Role", "选择自定义角色").to_string(),
                Self::list_roles(false)
                    .into_iter()
                    .map(|name| {
                        let preview = self
                            .retrieve_role(&name)
                            .map(|r| r.prompt().to_string())
                            .unwrap_or_default();
                        PickerItem {
                            value: name.clone(),
                            label: name,
                            search_secondary: preview.clone(),
                            detail: String::new(),
                            preview,
                        }
                    })
                    .collect(),
                false,
                true,
            ),
            "tool" => (
                tr("Select Tool", "选择工具").to_string(),
                self.functions
                    .declarations()
                    .iter()
                    .map(|d| {
                        let first_line = d.description.lines().next().unwrap_or("").trim();
                        PickerItem {
                            value: d.name.clone(),
                            label: d.name.clone(),
                            search_secondary: d.description.clone(),
                            detail: first_line.chars().take(48).collect(),
                            preview: serde_json::to_string_pretty(d).unwrap_or_default(),
                        }
                    })
                    .collect(),
                false,
                true,
            ),
            "use-tools" => {
                let mut items = vec![
                    PickerItem {
                        value: "all".into(),
                        label: "all".into(),
                        search_secondary: "all enable 全部 启用".into(),
                        detail: tr("Enable all declared tools", "启用全部已声明工具").into(),
                        preview: tr(
                            "Enable every declared tool for this run.",
                            "为本次对话启用全部已声明工具。",
                        )
                        .into(),
                    },
                    PickerItem {
                        value: "null".into(),
                        label: "null".into(),
                        search_secondary: "null none off disable 关闭 禁用".into(),
                        detail: tr("Disable tools", "关闭工具调用").into(),
                        preview: tr(
                            "Disable function calling for this run.",
                            "在本次对话中关闭工具调用。",
                        )
                        .into(),
                    },
                ];
                for (alias, targets) in &self.mapping_tools {
                    items.push(PickerItem {
                        value: alias.clone(),
                        label: alias.clone(),
                        search_secondary: format!("alias 别名 {targets}"),
                        detail: format!("[{}] {targets}", tr("alias", "别名")),
                        preview: format!(
                            "{}: {alias}\n{}: {targets}",
                            tr("Alias", "工具组别名"),
                            tr("Targets", "包含工具")
                        ),
                    });
                }
                for d in self.functions.declarations() {
                    let first_line = d.description.lines().next().unwrap_or("").trim();
                    items.push(PickerItem {
                        value: d.name.clone(),
                        label: d.name.clone(),
                        search_secondary: d.description.clone(),
                        detail: first_line.chars().take(48).collect(),
                        preview: serde_json::to_string_pretty(d).unwrap_or_default(),
                    });
                }
                (
                    tr("Select Tools / Alias", "选择工具或工具组别名").to_string(),
                    items,
                    false,
                    true,
                )
            }
            "agent" => (
                tr("Select Agent", "选择智能体").to_string(),
                Self::build_agent_picker_items(),
                false,
                true,
            ),
            "provider" => (
                tr("Select Provider", "选择服务商").to_string(),
                list_client_names(self)
                    .into_iter()
                    .map(|name| PickerItem {
                        value: name.clone(),
                        label: name,
                        search_secondary: String::new(),
                        detail: String::new(),
                        preview: String::new(),
                    })
                    .collect(),
                false,
                false,
            ),
            "provider-type" => (
                tr("Select Provider Type", "选择服务商类型").to_string(),
                list_client_types()
                    .into_iter()
                    .map(|name| PickerItem {
                        value: name.to_string(),
                        label: name.to_string(),
                        search_secondary: String::new(),
                        detail: String::new(),
                        preview: String::new(),
                    })
                    .collect(),
                false,
                false,
            ),
            "rag" => (
                tr("Select RAG", "选择 RAG 知识库").to_string(),
                Self::build_rag_picker_items(),
                false,
                true,
            ),
            "macro" => (
                tr("Select Macro", "选择宏").to_string(),
                Self::build_macro_picker_items(),
                false,
                true,
            ),
            "language" => (
                tr("Select Language", "选择语言").to_string(),
                vec![
                    PickerItem {
                        value: "en".into(),
                        label: "en".into(),
                        search_secondary: "english".into(),
                        detail: "English".into(),
                        preview: String::new(),
                    },
                    PickerItem {
                        value: "zh".into(),
                        label: "zh".into(),
                        search_secondary: "chinese 中文 简体中文".into(),
                        detail: "简体中文".into(),
                        preview: String::new(),
                    },
                    PickerItem {
                        value: "auto".into(),
                        label: "auto".into(),
                        search_secondary: "system locale 自动".into(),
                        detail: tr("Follow system locale", "跟随系统语言").into(),
                        preview: String::new(),
                    },
                ],
                false,
                false,
            ),
            other => match completion::build_extra_picker_items(self, other) {
                Some(tuple) => tuple,
                None => bail!("Unknown picker kind '{kind}'"),
            },
        };

        if items.is_empty() {
            return Ok(None);
        }

        run_picker(
            &items,
            PickerOptions {
                title,
                initial_query,
                enable_search_modes,
                show_preview,
            },
        )
    }

    fn build_rag_picker_items() -> Vec<PickerItem> {
        Self::list_rags()
            .into_iter()
            .map(|name| {
                let path = Self::rags_dir().join(format!("{name}.yaml"));
                let (detail, preview) = summarize_rag_file(&path);
                PickerItem {
                    value: name.clone(),
                    label: name,
                    search_secondary: preview.clone(),
                    detail,
                    preview,
                }
            })
            .collect()
    }

    fn build_agent_picker_items() -> Vec<PickerItem> {
        list_agents()
            .into_iter()
            .map(|name| {
                let index_path = Self::agent_functions_dir(&name).join("index.yaml");
                let (detail, preview) = summarize_agent_file(&index_path);
                PickerItem {
                    value: name.clone(),
                    label: name,
                    search_secondary: preview.clone(),
                    detail,
                    preview,
                }
            })
            .collect()
    }

    fn build_macro_picker_items() -> Vec<PickerItem> {
        Self::list_macros()
            .into_iter()
            .map(|name| {
                let (detail, preview) = match Self::load_macro(&name) {
                    Ok(m) => {
                        let usage = m.usage(&name);
                        let step_count = m.steps.len();
                        let detail = format!("[{step_count} {}]", tr("steps", "步"));
                        let steps_preview = m
                            .steps
                            .iter()
                            .enumerate()
                            .map(|(i, s)| format!("  {}. {s}", i + 1))
                            .collect::<Vec<_>>()
                            .join("\n");
                        let preview = format!(
                            "{}: {usage}\n{}:\n{steps_preview}",
                            tr("Usage", "用法"),
                            tr("Steps", "步骤")
                        );
                        (detail, preview)
                    }
                    Err(_) => (String::new(), String::new()),
                };
                PickerItem {
                    value: name.clone(),
                    label: name,
                    search_secondary: preview.clone(),
                    detail,
                    preview,
                }
            })
            .collect()
    }

    /// Interactive RAG selector that never exits silently when no RAG exists:
    /// offers existing RAGs (with metadata preview), `+ Create new RAG`, and `~ Temporary RAG`.
    pub fn pick_rag_or_action(&self) -> Result<Option<String>> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Interactive RAG selection requires a TTY. Pass `--rag <NAME>` or `--rag <NAME> --init-rag -f <PATH>`.",
                    "交互式选择 RAG 需要终端 (TTY)。非交互请使用 `--rag <名称>` 或 `--rag <名称> --init-rag -f <路径>`。"
                )
            );
        }
        let existing = Self::build_rag_picker_items();
        if existing.is_empty() {
            println!(
                "{}",
                dimmed_text(tr(
                    "No saved RAG knowledge bases yet. Create one now or press Enter for a temporary RAG.",
                    "暂无已保存的 RAG 知识库。现在新建一个，或直接回车启动临时知识库。"
                ))
            );
            let input = Text::new(tr(
                "Enter new RAG name (leave empty for temporary RAG):",
                "输入新 RAG 知识库名称（直接回车开启临时知识库）：",
            ))
            .prompt()?;
            let trimmed = input.trim();
            if trimmed.is_empty() || trimmed == TEMP_RAG_NAME {
                return Ok(Some(PICK_ACTION_TEMP.to_string()));
            }
            let _ = self.rag_file_safe(trimmed)?;
            return Ok(Some(trimmed.to_string()));
        }

        let mut items = Vec::with_capacity(existing.len() + 2);
        items.extend(existing);
        items.push(PickerItem {
            value: PICK_ACTION_NEW.to_string(),
            label: tr("+ Create new RAG knowledge base", "+ 新建持久化 RAG 知识库").to_string(),
            search_secondary: "new create add 新建 创建".into(),
            detail: tr("[wizard]", "[向导]").to_string(),
            preview: tr(
                "Index local files, directories, or URLs into a reusable named RAG.",
                "将本地文件、目录或网页切分向量化，保存为可反复使用的命名知识库。",
            )
            .to_string(),
        });
        items.push(PickerItem {
            value: PICK_ACTION_TEMP.to_string(),
            label: tr(
                "~ Start temporary RAG (not saved)",
                "~ 开启临时 RAG 知识库（退出不落盘）",
            )
            .to_string(),
            search_secondary: "temp temporary 临时".into(),
            detail: tr("[ephemeral]", "[临时]").to_string(),
            preview: tr(
                "Quickly index documents for this session only; discarded on exit.",
                "仅对本次对话临时建库检索，退出后不保存到磁盘。",
            )
            .to_string(),
        });

        run_picker(
            &items,
            PickerOptions {
                title: tr(
                    "Select RAG Knowledge Base (or create new)",
                    "选择 RAG 知识库（或新建）",
                )
                .to_string(),
                initial_query: String::new(),
                enable_search_modes: false,
                show_preview: true,
            },
        )
    }

    pub fn pick_agent_or_action(&self) -> Result<Option<String>> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Interactive Agent selection requires a TTY. Pass `-a <AGENT>`.",
                    "交互式选择智能体需要终端 (TTY)。请指定 `-a <智能体名>`。"
                )
            );
        }
        let existing = Self::build_agent_picker_items();
        if existing.is_empty() {
            println!(
                "{}",
                dimmed_text(tr(
                    "No agents installed yet. An Agent bundles custom instructions + optional tools + optional private RAG.",
                    "暂无可用智能体。智能体 = 专属人设指令 + 可选工具 + 可选专属知识库。"
                ))
            );
            let create_now = localized_confirm(
                tr(
                    "Create your first agent now?",
                    "是否立即向导式创建第一个智能体？",
                ),
                true,
            )
            .prompt()?;
            if create_now {
                return Ok(Some(PICK_ACTION_NEW.to_string()));
            }
            return Ok(None);
        }

        let mut items = Vec::with_capacity(existing.len() + 1);
        items.extend(existing);
        items.push(PickerItem {
            value: PICK_ACTION_NEW.to_string(),
            label: tr("+ Create new Agent", "+ 新建智能体 (Agent)").to_string(),
            search_secondary: "new create add 新建 创建".into(),
            detail: tr("[wizard]", "[向导]").to_string(),
            preview: tr(
                "Create a new agent with instructions, optional variables, starters, and documents.",
                "向导式创建新智能体（指令、变量、开场白与专属文档）。",
            )
            .to_string(),
        });

        run_picker(
            &items,
            PickerOptions {
                title: tr("Select Agent (or create new)", "选择智能体（或新建）").to_string(),
                initial_query: String::new(),
                enable_search_modes: false,
                show_preview: true,
            },
        )
    }

    pub fn pick_macro_or_action(&self) -> Result<Option<String>> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Interactive Macro selection requires a TTY. Pass `--macro <NAME>`.",
                    "交互式选择宏需要终端 (TTY)。请指定 `--macro <宏名>`。"
                )
            );
        }
        let existing = Self::build_macro_picker_items();
        if existing.is_empty() {
            println!(
                "{}",
                dimmed_text(tr(
                    "No macros saved yet. A Macro saves a reusable sequence of REPL commands & prompts.",
                    "暂无已保存的宏。宏可将多步 REPL 命令和常用提问模板固化为一键复用的命令。"
                ))
            );
            let create_now = localized_confirm(
                tr(
                    "Create your first macro now?",
                    "是否立即向导式创建第一个宏？",
                ),
                true,
            )
            .prompt()?;
            if create_now {
                return Ok(Some(PICK_ACTION_NEW.to_string()));
            }
            return Ok(None);
        }

        let mut items = Vec::with_capacity(existing.len() + 1);
        items.extend(existing);
        items.push(PickerItem {
            value: PICK_ACTION_NEW.to_string(),
            label: tr("+ Create new Macro", "+ 新建宏 (Macro)").to_string(),
            search_secondary: "new create add 新建 创建".into(),
            detail: tr("[wizard]", "[向导]").to_string(),
            preview: tr(
                "Create a reusable multi-step macro with variables and REPL steps.",
                "向导式创建包含参数变量与多步 REPL 命令的复用宏。",
            )
            .to_string(),
        });

        run_picker(
            &items,
            PickerOptions {
                title: tr("Select Macro (or create new)", "选择宏（或新建）").to_string(),
                initial_query: String::new(),
                enable_search_modes: false,
                show_preview: true,
            },
        )
    }

    pub fn maybe_compress_session(config: GlobalConfig) {
        let mut need_compress = false;
        {
            let mut config = config.write();
            let compress_threshold = config.compress_threshold;
            if let Some(session) = config.session.as_mut() {
                if session.need_compress(compress_threshold) {
                    session.set_compressing(true);
                    need_compress = true;
                }
            }
        };
        if !need_compress {
            return;
        }
        let color = if config.read().light_theme() {
            nu_ansi_term::Color::LightGray
        } else {
            nu_ansi_term::Color::DarkGray
        };
        print!(
            "\n📢 {}\n",
            color
                .italic()
                .paint(tr("Compressing the session.", "正在后台压缩会话上下文。")),
        );
        tokio::spawn(async move {
            if let Err(err) = Config::compress_session(&config).await {
                warn!("Failed to compress the session: {err}");
            }
            if let Some(session) = config.write().session.as_mut() {
                session.set_compressing(false);
            }
        });
    }

    pub async fn compress_session(config: &GlobalConfig) -> Result<()> {
        match config.read().session.as_ref() {
            Some(session) => {
                if !session.has_user_messages() {
                    bail!("No need to compress since there are no messages in the session")
                }
            }
            None => bail!("No session"),
        }

        let prompt = config
            .read()
            .summarize_prompt
            .clone()
            .unwrap_or_else(|| SUMMARIZE_PROMPT.into());
        let input = Input::from_str(config, &prompt, None);
        let summary = input.fetch_chat_text().await?;
        let summary_prompt = config
            .read()
            .summary_prompt
            .clone()
            .unwrap_or_else(|| SUMMARY_PROMPT.into());
        if let Some(session) = config.write().session.as_mut() {
            session.compress(format!("{summary_prompt}{summary}"));
        }
        config.write().discontinuous_last_message();
        Ok(())
    }

    pub fn is_compressing_session(&self) -> bool {
        self.session
            .as_ref()
            .map(|v| v.compressing())
            .unwrap_or_default()
    }

    pub fn maybe_autoname_session(config: GlobalConfig) {
        let mut need_autoname = false;
        if let Some(session) = config.write().session.as_mut() {
            if session.need_autoname() {
                session.set_autonaming(true);
                need_autoname = true;
            }
        }
        if !need_autoname {
            return;
        }
        let color = if config.read().light_theme() {
            nu_ansi_term::Color::LightGray
        } else {
            nu_ansi_term::Color::DarkGray
        };
        print!(
            "\n📢 {}\n",
            color
                .italic()
                .paint(tr("Autonaming the session.", "正在自动生成会话标题。")),
        );
        tokio::spawn(async move {
            if let Err(err) = Config::autoname_session(&config).await {
                warn!("Failed to autonaming the session: {err}");
            }
            if let Some(session) = config.write().session.as_mut() {
                session.set_autonaming(false);
            }
        });
    }

    pub async fn autoname_session(config: &GlobalConfig) -> Result<()> {
        let text = match config
            .read()
            .session
            .as_ref()
            .and_then(|v| v.chat_history_for_autonaming())
        {
            Some(v) => v,
            None => bail!("No chat history"),
        };
        let role = config.read().retrieve_role(CREATE_TITLE_ROLE)?;
        let input = Input::from_str(config, &text, Some(role));
        let text = input.fetch_chat_text().await?;
        if let Some(session) = config.write().session.as_mut() {
            session.set_autoname(&text);
        }
        Ok(())
    }

    pub async fn init_rag_noninteractive(
        config: &GlobalConfig,
        name: &str,
        doc_paths: &[String],
        abort_signal: AbortSignal,
    ) -> Result<()> {
        if config.read().agent.is_some() {
            bail!("Cannot perform this operation because you are using an agent")
        }
        let rag_path = config.read().rag_file_safe(name)?;
        let rag =
            Rag::init_with_options(config, name, &rag_path, doc_paths, false, abort_signal).await?;
        config.write().rag = Some(Arc::new(rag));
        Ok(())
    }

    pub async fn use_rag(
        config: &GlobalConfig,
        rag: Option<&str>,
        abort_signal: AbortSignal,
    ) -> Result<()> {
        if config.read().agent.is_some() {
            bail!(
                "{}",
                tr(
                    "Cannot use standalone RAG while inside an agent. Run `.exit agent` first.",
                    "当前处于智能体模式，无法切换独立 RAG，请先运行 `.exit agent`。"
                )
            )
        }
        let rag = match rag {
            None => {
                let rag_path = config.read().rag_file_safe(TEMP_RAG_NAME)?;
                if rag_path.exists() {
                    remove_file(&rag_path).with_context(|| {
                        format!("Failed to cleanup previous '{TEMP_RAG_NAME}' rag")
                    })?;
                }
                Rag::init(config, TEMP_RAG_NAME, &rag_path, &[], abort_signal).await?
            }
            Some(name) => {
                let rag_path = config.read().rag_file_safe(name)?;
                if !rag_path.exists() {
                    if config.read().working_mode.is_cmd() {
                        bail!(
                            "{} '{name}'. {}",
                            tr("Unknown RAG", "未找到 RAG 知识库"),
                            tr(
                                "Create it first via `aichat-lg --add-rag` or `aichat-lg --rag <NAME> --init-rag -f <PATH>`.",
                                "请先运行 `aichat-lg --add-rag` 或 `aichat-lg --rag <名称> --init-rag -f <路径>` 创建。"
                            )
                        )
                    }
                    Rag::init(config, name, &rag_path, &[], abort_signal).await?
                } else {
                    Rag::load(config, name, &rag_path)?
                }
            }
        };
        let summary = rag.summary_line();
        let is_repl = config.read().working_mode.is_repl();
        config.write().rag = Some(Arc::new(rag));
        if *IS_STDOUT_TERMINAL && is_repl {
            println!("✓ {summary}");
            println!(
                "{}",
                dimmed_text(tr(
                    "Tip: Ask questions directly | .sources rag (citations) | .edit rag-docs | .set rag_reranker_model <id> | .exit rag",
                    "提示：直接输入问题即可基于知识库问答 | .sources rag 查看引用 | .edit rag-docs 增删文档 | .set rag_reranker_model 切换重排 | .exit rag 退出"
                ))
            );
        }
        Ok(())
    }

    pub async fn edit_rag_docs(config: &GlobalConfig, abort_signal: AbortSignal) -> Result<()> {
        let mut rag = match config.read().rag.clone() {
            Some(v) => v.as_ref().clone(),
            None => bail!("No RAG"),
        };

        let document_paths = rag.document_paths();
        let temp_guard = TempFileGuard::new(temp_file(&format!("-rag-{}", rag.name()), ".txt"));
        tokio::fs::write(temp_guard.path(), &document_paths.join("\n"))
            .await
            .with_context(|| format!("Failed to write to '{}'", temp_guard.display()))?;
        let editor = config.read().editor()?;
        edit_file(&editor, temp_guard.path())?;
        let new_document_paths = tokio::fs::read_to_string(temp_guard.path())
            .await
            .with_context(|| format!("Failed to read '{}'", temp_guard.display()))?;
        let new_document_paths = new_document_paths
            .split('\n')
            .filter_map(|v| {
                let v = v.trim();
                if v.is_empty() {
                    None
                } else {
                    Some(v.to_string())
                }
            })
            .collect::<Vec<_>>();
        if new_document_paths.is_empty() || new_document_paths == document_paths {
            println!(
                "✓ {}",
                tr("No document changes detected.", "未检测到文档变更。")
            );
            return Ok(());
        }
        rag.refresh_document_paths(&new_document_paths, false, config, abort_signal)
            .await?;
        config.write().rag = Some(Arc::new(rag));
        Ok(())
    }

    pub async fn rebuild_rag(config: &GlobalConfig, abort_signal: AbortSignal) -> Result<()> {
        let mut rag = match config.read().rag.clone() {
            Some(v) => v.as_ref().clone(),
            None => bail!("No RAG"),
        };
        let document_paths = rag.document_paths().to_vec();
        rag.refresh_document_paths(&document_paths, true, config, abort_signal)
            .await?;
        config.write().rag = Some(Arc::new(rag));
        Ok(())
    }

    pub fn rag_sources(config: &GlobalConfig) -> Result<String> {
        match config.read().rag.as_ref() {
            Some(rag) => match rag.get_last_sources() {
                Some(v) => Ok(v),
                None => bail!("No sources"),
            },
            None => bail!("No RAG"),
        }
    }

    pub fn rag_info(&self) -> Result<String> {
        if let Some(rag) = &self.rag {
            rag.export()
        } else {
            bail!("No RAG")
        }
    }

    pub fn exit_rag(&mut self) -> Result<()> {
        self.rag.take();
        Ok(())
    }

    pub async fn search_rag(
        config: &GlobalConfig,
        rag: &Rag,
        text: &str,
        abort_signal: AbortSignal,
    ) -> Result<String> {
        let (reranker_model, top_k) = rag.get_config();
        let (embeddings, ids) = rag
            .search(text, top_k, reranker_model.as_deref(), abort_signal)
            .await?;
        let text = config.read().rag_template(&embeddings, text);
        rag.set_last_sources(&ids);
        Ok(text)
    }

    pub fn list_rags() -> Vec<String> {
        match read_dir(Self::rags_dir()) {
            Ok(rd) => {
                let mut names = vec![];
                for entry in rd.flatten() {
                    let name = entry.file_name();
                    if let Some(name) = name.to_string_lossy().strip_suffix(".yaml") {
                        names.push(name.to_string());
                    }
                }
                names.sort_unstable();
                names
            }
            Err(_) => vec![],
        }
    }

    pub fn rag_template(&self, embeddings: &str, text: &str) -> String {
        if embeddings.is_empty() {
            return text.to_string();
        }
        self.rag_template
            .as_deref()
            .unwrap_or(RAG_TEMPLATE)
            .replace("__CONTEXT__", embeddings)
            .replace("__INPUT__", text)
    }

    pub async fn use_agent(
        config: &GlobalConfig,
        agent_name: &str,
        session_name: Option<&str>,
        abort_signal: AbortSignal,
    ) -> Result<()> {
        if !config.read().function_calling {
            bail!(
                "{}",
                tr(
                    "Please enable function calling before using an agent (`aichat-lg --config set function_calling true`).",
                    "使用智能体前请先开启 function_calling（`aichat-lg --config set function_calling true`）。"
                )
            );
        }
        if config.read().agent.is_some() {
            bail!(
                "{}",
                tr(
                    "Already in an agent, please run '.exit agent' first to exit the current agent.",
                    "当前已在智能体模式中，请先运行 `.exit agent` 退出后再切换。"
                )
            );
        }
        let agent = Agent::init(config, agent_name, abort_signal).await?;
        let starters_count = agent.conversation_starters().len();
        let has_rag = agent.rag().is_some();
        let tool_count = agent.functions().declarations().len();
        let session = session_name.map(|v| v.to_string()).or_else(|| {
            if config.read().macro_flag {
                None
            } else {
                agent.agent_prelude().map(|v| v.to_string())
            }
        });
        config.write().rag = agent.rag();
        config.write().agent = Some(agent);
        if let Some(session) = session {
            config.write().use_session(Some(&session))?;
        } else {
            config.write().init_agent_shared_variables()?;
        }
        let is_repl = config.read().working_mode.is_repl();
        if *IS_STDOUT_TERMINAL && is_repl {
            println!(
                "✓ {} '{agent_name}' ({} {}, {}={}, {}={})",
                tr("Agent active:", "已进入智能体："),
                tool_count,
                tr("tool(s)", "个专用工具"),
                tr("RAG", "知识库"),
                if has_rag {
                    tr("on", "已挂载")
                } else {
                    tr("off", "无")
                },
                tr("starters", "开场白"),
                starters_count,
            );
            println!(
                "{}",
                dimmed_text(tr(
                    "Tip: .starter (quick prompts) | .info agent | .edit agent-config | .exit agent",
                    "提示：.starter 查看/使用开场白 | .info agent 查看详情 | .edit agent-config 编辑配置 | .exit agent 退出"
                ))
            );
        }
        Ok(())
    }

    pub fn agent_info(&self) -> Result<String> {
        if let Some(agent) = &self.agent {
            agent.export()
        } else {
            bail!("No agent")
        }
    }

    pub fn agent_banner(&self) -> Result<String> {
        if let Some(agent) = &self.agent {
            Ok(agent.banner())
        } else {
            bail!("No agent")
        }
    }

    pub fn edit_agent_config(&mut self) -> Result<()> {
        let agent_name = match &self.agent {
            Some(agent) => agent.name().to_string(),
            None => bail!("No agent"),
        };
        let agent_config_path = Config::agent_config_file(&agent_name);
        ensure_parent_exists(&agent_config_path)?;
        if !agent_config_path.exists() {
            std::fs::write(
                &agent_config_path,
                "# see https://github.com/aslingguang/aichat-lg/blob/main/config.agent.example.yaml\n",
            )
            .with_context(|| format!("Failed to write to '{}'", agent_config_path.display()))?;
        }
        let editor = self.editor()?;
        edit_file(&editor, &agent_config_path)?;

        let mut agent = self.agent.take().ok_or_else(|| anyhow!("No agent"))?;
        let reload_res = agent.reload_config(self);
        self.agent = Some(agent);
        match reload_res {
            Ok(()) => {
                println!(
                    "✓ {} '{}'.",
                    tr("Reloaded agent config from", "已自动重新加载智能体配置："),
                    agent_config_path.display()
                );
            }
            Err(err) => {
                println!(
                    "{}",
                    warning_text(&format!(
                        "⚠ {} '{}': {err:#}",
                        tr(
                            "Saved config file, but hot-reload failed (check syntax or restart agent)",
                            "配置已保存，但热重载失败（请检查语法或重新进入智能体）"
                        ),
                        agent_config_path.display()
                    ))
                );
            }
        }
        Ok(())
    }

    pub fn edit_agent_definition(&mut self) -> Result<()> {
        let agent_name = match &self.agent {
            Some(agent) => agent.name().to_string(),
            None => bail!("No agent"),
        };
        let index_path = Config::agent_functions_dir(&agent_name).join("index.yaml");
        let editor = self.editor()?;
        edit_file(&editor, &index_path)?;

        let mut agent = self.agent.take().ok_or_else(|| anyhow!("No agent"))?;
        let reload_res = agent.reload_definition();
        self.agent = Some(agent);
        match reload_res {
            Ok(()) => {
                println!(
                    "✓ {} '{}'.",
                    tr(
                        "Reloaded agent definition from",
                        "已自动重新加载智能体定义："
                    ),
                    index_path.display()
                );
            }
            Err(err) => {
                println!(
                    "{}",
                    warning_text(&format!(
                        "⚠ {} '{}': {err:#}",
                        tr(
                            "Saved index.yaml, but hot-reload failed (check YAML syntax)",
                            "index.yaml 已保存，但热重载失败（请检查 YAML 语法）"
                        ),
                        index_path.display()
                    ))
                );
            }
        }
        Ok(())
    }

    pub fn exit_agent(&mut self) -> Result<()> {
        self.exit_session()?;
        if self.agent.take().is_some() {
            self.rag.take();
            self.discontinuous_last_message();
        }
        Ok(())
    }

    pub fn exit_agent_session(&mut self) -> Result<()> {
        self.exit_session()?;
        if let Some(agent) = self.agent.as_mut() {
            agent.exit_session();
            if self.working_mode.is_repl() {
                self.init_agent_shared_variables()?;
            }
        }
        Ok(())
    }

    pub fn list_macros() -> Vec<String> {
        list_file_names(Self::macros_dir(), ".yaml")
    }

    pub fn load_macro(name: &str) -> Result<Macro> {
        let path = Self::macro_file_safe(name)?;
        let err = || format!("Failed to load macro '{name}' at '{}'", path.display());
        let content = read_to_string(&path).with_context(err)?;
        let value: Macro = serde_yaml::from_str(&content).with_context(err)?;
        Ok(value)
    }

    pub fn has_macro(name: &str) -> bool {
        let names = Self::list_macros();
        names.contains(&name.to_string())
    }

    pub fn macro_info(name: &str) -> Result<String> {
        let m = Self::load_macro(name)?;
        let path = Self::macro_file(name);
        let mut lines = vec![
            format!("{}: {name}", tr("Macro", "宏名称")),
            format!("{}: {}", tr("File", "文件路径"), path.display()),
            format!("{}: {}", tr("Usage", "用法"), m.usage(name)),
        ];
        if !m.variables.is_empty() {
            lines.push(format!("{}:", tr("Variables", "参数变量")));
            for v in &m.variables {
                let mut tags = Vec::new();
                if v.rest {
                    tags.push("rest");
                }
                if let Some(def) = &v.default {
                    lines.push(format!(
                        "  - {} ({}default={def})",
                        v.name,
                        if tags.is_empty() {
                            String::new()
                        } else {
                            format!("{}, ", tags.join(", "))
                        }
                    ));
                } else {
                    lines.push(format!(
                        "  - {} ({})",
                        v.name,
                        if tags.is_empty() {
                            tr("required", "必填").to_string()
                        } else {
                            format!("{}, {}", tags.join(", "), tr("required", "必填"))
                        }
                    ));
                }
            }
        }
        lines.push(format!("{} ({}):", tr("Steps", "执行步骤"), m.steps.len()));
        for (i, step) in m.steps.iter().enumerate() {
            lines.push(format!("  {}. {step}", i + 1));
        }
        Ok(lines.join("\n"))
    }

    pub fn new_macro(&mut self, name: &str) -> Result<()> {
        if self.macro_flag {
            bail!("No macro");
        }
        let ans = localized_confirm(
            &format!(
                "{} '{name}'?",
                tr(
                    "Macro not found. Create a new macro",
                    "未找到该宏，是否立即新建宏"
                )
            ),
            true,
        )
        .prompt()?;
        if ans {
            let _ = self.add_macro_returning_name(Some(name))?;
        } else {
            bail!("No macro");
        }
        Ok(())
    }

    pub fn apply_prelude(&mut self) -> Result<()> {
        if self.macro_flag || !self.state().is_empty() {
            return Ok(());
        }
        let prelude = match self.working_mode {
            WorkingMode::Repl => self.repl_prelude.as_ref(),
            WorkingMode::Cmd => self.cmd_prelude.as_ref(),
            WorkingMode::Serve => return Ok(()),
        };
        let prelude = match prelude {
            Some(v) => {
                if v.is_empty() {
                    return Ok(());
                }
                v.to_string()
            }
            None => return Ok(()),
        };

        let err_msg = || format!("Invalid prelude '{prelude}");
        match prelude.split_once(':') {
            Some(("role", name)) => {
                self.use_role(name).with_context(err_msg)?;
            }
            Some(("session", name)) => {
                self.use_session(Some(name)).with_context(err_msg)?;
            }
            Some((session_name, role_name)) => {
                self.use_session(Some(session_name)).with_context(err_msg)?;
                if let Some(true) = self.session.as_ref().map(|v| v.is_empty()) {
                    self.use_role(role_name).with_context(err_msg)?;
                }
            }
            _ => {
                bail!("{}", err_msg())
            }
        }
        Ok(())
    }

    pub fn editor(&self) -> Result<String> {
        let editor = self
            .editor
            .clone()
            .or_else(|| env::var("VISUAL").ok().or_else(|| env::var("EDITOR").ok()))
            .unwrap_or_else(|| {
                if cfg!(windows) {
                    "notepad".to_string()
                } else {
                    "nano".to_string()
                }
            });
        let (bin, _) = parse_editor_command(&editor)?;
        let bin_path = Path::new(&bin);
        let exists = if bin_path.components().count() > 1 {
            bin_path.exists()
        } else {
            which::which(&bin).is_ok()
        };
        if exists {
            Ok(editor)
        } else {
            bail!("Editor not found ('{editor}'). Please add the `editor` configuration or set the $EDITOR or $VISUAL environment variable.")
        }
    }

    pub fn repl_complete(
        &self,
        cmd: &str,
        args: &[&str],
        _line: &str,
    ) -> Vec<(String, Option<String>)> {
        let mut values: Vec<(String, Option<String>)> = vec![];
        let filter = args.last().unwrap_or(&"");
        if args.len() == 1 {
            values = match cmd {
                ".role" => map_completion_values(Self::list_roles(true)),
                ".model" => list_models(self, ModelType::Chat)
                    .into_iter()
                    .map(|v| (v.id(), Some(v.description())))
                    .collect(),
                ".session" => {
                    if args[0].starts_with("_/") {
                        map_completion_values(
                            self.list_autoname_sessions()
                                .iter()
                                .rev()
                                .map(|v| format!("_/{v}"))
                                .collect::<Vec<String>>(),
                        )
                    } else {
                        map_completion_values(self.list_sessions())
                    }
                }
                ".rag" => Self::list_rags()
                    .into_iter()
                    .map(|name| {
                        let path = Self::rags_dir().join(format!("{name}.yaml"));
                        let (detail, _) = summarize_rag_file(&path);
                        let desc = if detail.is_empty() {
                            None
                        } else {
                            Some(detail)
                        };
                        (name, desc)
                    })
                    .collect(),
                ".agent" => list_agents()
                    .into_iter()
                    .map(|name| {
                        let index_path = Self::agent_functions_dir(&name).join("index.yaml");
                        let (detail, _) = summarize_agent_file(&index_path);
                        let desc = if detail.is_empty() {
                            None
                        } else {
                            Some(detail)
                        };
                        (name, desc)
                    })
                    .collect(),
                ".macro" => Self::list_macros()
                    .into_iter()
                    .map(|name| {
                        let desc = Self::load_macro(&name).ok().map(|m| m.usage(&name));
                        (name, desc)
                    })
                    .collect(),
                ".info" => vec![
                    (
                        "role".into(),
                        Some(tr("Show role info", "显示当前角色信息").into()),
                    ),
                    (
                        "session".into(),
                        Some(tr("Show session info", "显示当前会话信息").into()),
                    ),
                    (
                        "rag".into(),
                        Some(tr("Show RAG info", "显示当前 RAG 信息").into()),
                    ),
                    (
                        "agent".into(),
                        Some(tr("Show agent info", "显示当前智能体信息").into()),
                    ),
                    (
                        "tools".into(),
                        Some(tr("Show tools status & list", "显示工具状态与清单").into()),
                    ),
                    (
                        "macro ".into(),
                        Some(tr("Inspect a saved macro", "查看指定宏的参数与步骤").into()),
                    ),
                ],
                ".starter" => match &self.agent {
                    Some(agent) => agent
                        .conversation_starters()
                        .iter()
                        .enumerate()
                        .map(|(i, v)| ((i + 1).to_string(), Some(v.to_string())))
                        .collect(),
                    None => vec![],
                },
                ".set" => self.complete_set_keys(),
                ".config" => {
                    let mut v = vec![
                        (
                            "help ".into(),
                            Some(
                                tr(
                                    "Show --config usage, effects & recommendations",
                                    "查看配置用法、效果说明与推荐设置",
                                )
                                .into(),
                            ),
                        ),
                        (
                            "preset ".into(),
                            Some(
                                tr(
                                    "Apply a built-in or custom preset",
                                    "应用内置或自定义推荐配置方案",
                                )
                                .into(),
                            ),
                        ),
                        (
                            "save-preset ".into(),
                            Some(
                                tr("Save current settings as a preset", "将当前配置保存为预设")
                                    .into(),
                            ),
                        ),
                        (
                            "delete-preset ".into(),
                            Some(tr("Delete custom preset(s)", "删除自定义预设").into()),
                        ),
                        (
                            "list ".into(),
                            Some(tr("List all settings", "列出全部配置项").into()),
                        ),
                        (
                            "get ".into(),
                            Some(tr("Get a setting value", "查看指定配置项").into()),
                        ),
                        (
                            "set ".into(),
                            Some(tr("Set and save a setting", "修改并保存配置项").into()),
                        ),
                        (
                            "unset ".into(),
                            Some(tr("Reset a setting to default", "重置配置项为默认值").into()),
                        ),
                    ];
                    v.extend(
                        self.complete_set_keys()
                            .into_iter()
                            .filter(|(k, _)| k != "--save "),
                    );
                    v
                }
                ".guide" => {
                    vec![
                        (
                            "quickstart".into(),
                            Some(
                                tr(
                                    "First-time setup & shell completions",
                                    "首次上手与 Shell 补全",
                                )
                                .into(),
                            ),
                        ),
                        (
                            "providers".into(),
                            Some(tr("Provider & model management", "供应商与模型管理").into()),
                        ),
                        (
                            "config".into(),
                            Some(tr("Configuration usage & presets", "配置中心与推荐预设").into()),
                        ),
                        (
                            "repl".into(),
                            Some(tr("REPL shortcuts & dot-commands", "REPL 快捷键与点命令").into()),
                        ),
                        (
                            "rag".into(),
                            Some(
                                tr(
                                    "RAG knowledge base walkthrough & reranker guide",
                                    "RAG 知识库上手教程与 Reranker 说明",
                                )
                                .into(),
                            ),
                        ),
                        (
                            "agent".into(),
                            Some(
                                tr(
                                    "AI Agent walkthrough (create, configure, run)",
                                    "智能体 (Agent) 创建、配置与使用教程",
                                )
                                .into(),
                            ),
                        ),
                        (
                            "macro".into(),
                            Some(
                                tr(
                                    "Macro workflow walkthrough & examples",
                                    "宏 (Macro) 工作流创建与复用示例",
                                )
                                .into(),
                            ),
                        ),
                        (
                            "tools".into(),
                            Some(
                                tr(
                                    "Function calling & tools guide (functions/tools/ zero-build workspace)",
                                    "工具/函数调用配置指南（functions/tools/ 零构建双轨工作区）",
                                )
                                .into(),
                            ),
                        ),
                        (
                            "workflows".into(),
                            Some(
                                tr(
                                    "Roles, sessions, RAG, macros & agents overview",
                                    "角色、会话、RAG、宏与智能体对比总览",
                                )
                                .into(),
                            ),
                        ),
                        (
                            "all".into(),
                            Some(tr("Full built-in handbook", "完整内置指南").into()),
                        ),
                    ]
                }
                ".tools" => {
                    if let Some((prefix_part, _)) = args[0].rsplit_once(',') {
                        let used: HashSet<&str> = prefix_part
                            .split(',')
                            .map(|s| s.trim())
                            .filter(|s| !s.is_empty())
                            .collect();
                        let prefix = format!("{prefix_part},");
                        let mut v = Vec::new();
                        for alias in self.mapping_tools.keys() {
                            if !used.contains(alias.as_str()) {
                                v.push((
                                    format!("{prefix}{alias}"),
                                    Some(tr("Tool alias", "工具组别名").into()),
                                ));
                            }
                        }
                        for d in self.functions.declarations() {
                            if !used.contains(d.name.as_str()) {
                                v.push((
                                    format!("{prefix}{}", d.name),
                                    Some(d.description.lines().next().unwrap_or("").to_string()),
                                ));
                            }
                        }
                        v
                    } else {
                        let mut v = vec![
                            (
                                "all".into(),
                                Some(tr("Enable all tools", "启用全部工具").into()),
                            ),
                            (
                                "null".into(),
                                Some(tr("Disable tools", "关闭工具调用").into()),
                            ),
                            (
                                "add".into(),
                                Some(
                                    tr(
                                        "Bind CLI (declarative JSON) or create `@tool` script",
                                        "绑定现成命令（声明式直调）或创建 `@tool` 脚本",
                                    )
                                    .into(),
                                ),
                            ),
                            (
                                "update ".into(),
                                Some(
                                    tr(
                                        "Edit tool script, declarative CLI config, or JSON",
                                        "编辑工具脚本、声明式配置或 JSON 声明",
                                    )
                                    .into(),
                                ),
                            ),
                            (
                                "inspect ".into(),
                                Some(
                                    tr(
                                        "Inspect tool source & parsed LLM JSON Schema",
                                        "查看工具来源与最终 JSON Schema",
                                    )
                                    .into(),
                                ),
                            ),
                            (
                                "test ".into(),
                                Some(tr("Test a tool locally", "本地测试工具").into()),
                            ),
                            (
                                "delete ".into(),
                                Some(tr("Delete tool(s)", "删除工具").into()),
                            ),
                            (
                                "dump".into(),
                                Some(
                                    tr(
                                        "Dump final merged LLM JSON declarations",
                                        "导出最终合并后的大模型 JSON 声明",
                                    )
                                    .into(),
                                ),
                            ),
                            (
                                "info".into(),
                                Some(tr("Show tool status", "查看工具状态与列表").into()),
                            ),
                        ];
                        for alias in self.mapping_tools.keys() {
                            v.push((alias.clone(), Some(tr("Tool alias", "工具组别名").into())));
                        }
                        for d in self.functions.declarations() {
                            v.push((
                                d.name.clone(),
                                Some(d.description.lines().next().unwrap_or("").to_string()),
                            ));
                        }
                        v
                    }
                }
                ".delete" => map_completion_values(vec![
                    "role",
                    "session",
                    "rag",
                    "macro",
                    "agent",
                    "agent-data",
                    "tool",
                ]),
                _ => vec![],
            };
        } else if cmd == ".set" && args.len() == 2 {
            if args[0] == "--save" || args[0] == "-s" {
                values = self
                    .complete_set_keys()
                    .into_iter()
                    .filter(|(k, _)| k != "--save ")
                    .collect();
            } else {
                values = self
                    .complete_set_values(args[0], args[1])
                    .into_iter()
                    .map(|v| (v, None))
                    .collect();
            }
        } else if cmd == ".set" && args.len() == 3 && (args[0] == "--save" || args[0] == "-s") {
            values = self
                .complete_set_values(args[1], args[2])
                .into_iter()
                .map(|v| (v, None))
                .collect();
        } else if cmd == ".config" && args.len() == 2 {
            if matches!(args[0], "get" | "set" | "unset" | "reset") {
                values = CONFIG_SPECS
                    .iter()
                    .map(|s| (format!("{} ", s.key), Some(s.desc().to_string())))
                    .collect();
            } else if args[0] == "help" {
                values.push((
                    "all".into(),
                    Some(tr("All 36 config keys", "全部 36 项配置说明").into()),
                ));
                for g in settings::ConfigGroup::ALL {
                    values.push((g.id().into(), Some(g.label().into())));
                }
                values.extend(
                    CONFIG_SPECS
                        .iter()
                        .map(|s| (s.key.into(), Some(s.desc().to_string()))),
                );
            } else if args[0] == "preset" || args[0] == "presets" {
                values = guide::list_all_presets()
                    .into_iter()
                    .map(|p| (p.id, Some(p.name)))
                    .collect();
            } else if args[0] == "delete-preset" {
                values = guide::list_all_presets()
                    .into_iter()
                    .filter(|p| !p.builtin)
                    .map(|p| (p.id, Some(p.summary)))
                    .collect();
            }
        } else if cmd == ".config" && args.len() == 3 && args[0] == "set" {
            values = self
                .complete_set_values(args[1], args[2])
                .into_iter()
                .map(|v| (v, None))
                .collect();
        } else if cmd == ".tools"
            && args.len() == 2
            && matches!(
                args[0],
                "update" | "edit" | "inspect" | "test" | "delete" | "rm"
            )
        {
            values = self
                .functions
                .declarations()
                .iter()
                .map(|d| {
                    (
                        d.name.clone(),
                        Some(d.description.lines().next().unwrap_or("").to_string()),
                    )
                })
                .collect();
        } else if cmd == ".info" && args.len() == 2 && args[0] == "macro" {
            values = Self::list_macros()
                .into_iter()
                .map(|name| {
                    let desc = Self::load_macro(&name).ok().map(|m| m.usage(&name));
                    (name, desc)
                })
                .collect();
        } else if cmd == ".agent" {
            if args.len() == 2 {
                let dir = Self::agent_data_dir(args[0]).join(SESSIONS_DIR_NAME);
                values = list_file_names(dir, ".yaml")
                    .into_iter()
                    .map(|v| (v, None))
                    .collect();
            }
            let used_keys: HashSet<&str> = args[1..args.len().saturating_sub(1)]
                .iter()
                .filter_map(|tok| tok.split_once('=').map(|(k, _)| k))
                .collect();
            values.extend(
                complete_agent_variables(args[0])
                    .into_iter()
                    .filter(|(k, _)| {
                        let name = k.trim_end_matches('=');
                        !used_keys.contains(name)
                    }),
            );
        };
        fuzzy_filter(values, |v| v.0.as_str(), filter)
    }

    pub fn sync_models_url(&self) -> String {
        self.sync_models_url
            .clone()
            .unwrap_or_else(|| SYNC_MODELS_URL.into())
    }

    pub async fn sync_models(url: &str, abort_signal: AbortSignal) -> Result<()> {
        let content = abortable_run_with_spinner(
            fetch(url),
            tr("Fetching models.yaml", "正在获取 models.yaml"),
            abort_signal,
        )
        .await
        .with_context(|| format!("Failed to fetch '{url}'"))?;
        println!("✓ {} '{url}'", tr("Fetched", "已获取"));
        let list = serde_yaml::from_str::<Vec<ProviderModels>>(&content)
            .with_context(|| "Failed to parse models.yaml")?;
        let models_override = ModelsOverride {
            version: env!("CARGO_PKG_VERSION").to_string(),
            list,
        };
        let models_override_data =
            serde_yaml::to_string(&models_override).with_context(|| "Failed to serde {}")?;

        let model_override_path = Self::models_override_file();
        ensure_parent_exists(&model_override_path)?;
        std::fs::write(&model_override_path, models_override_data)
            .with_context(|| format!("Failed to write to '{}'", model_override_path.display()))?;
        println!(
            "✓ {} '{}'",
            tr("Updated", "已更新"),
            model_override_path.display()
        );
        Ok(())
    }

    pub fn load_models_override() -> Result<Vec<ProviderModels>> {
        let model_override_path = Self::models_override_file();
        let err = || {
            format!(
                "Failed to load models at '{}'",
                model_override_path.display()
            )
        };
        let content = read_to_string(&model_override_path).with_context(err)?;
        let models_override: ModelsOverride = serde_yaml::from_str(&content).with_context(err)?;
        if models_override.version != env!("CARGO_PKG_VERSION") {
            bail!("Incompatible version")
        }
        Ok(models_override.list)
    }

    pub fn light_theme(&self) -> bool {
        matches!(self.theme.as_deref(), Some("light"))
    }

    pub fn render_options(&self) -> Result<RenderOptions> {
        let theme = if self.highlight {
            let theme_mode = if self.light_theme() { "light" } else { "dark" };
            let theme_filename = format!("{theme_mode}.tmTheme");
            let theme_path = Self::local_path(&theme_filename);
            if theme_path.exists() {
                let theme = ThemeSet::get_theme(&theme_path)
                    .with_context(|| format!("Invalid theme at '{}'", theme_path.display()))?;
                Some(Arc::new(theme))
            } else {
                let theme = if self.light_theme() {
                    CACHED_LIGHT_THEME
                        .as_ref()
                        .map_err(|err| anyhow!("{err}"))?
                        .clone()
                } else {
                    CACHED_DARK_THEME
                        .as_ref()
                        .map_err(|err| anyhow!("{err}"))?
                        .clone()
                };
                Some(theme)
            }
        } else {
            None
        };
        let wrap = if *IS_STDOUT_TERMINAL {
            self.wrap.clone()
        } else {
            None
        };
        let truecolor = matches!(
            env::var("COLORTERM").as_ref().map(|v| v.as_str()),
            Ok("truecolor")
        );
        Ok(RenderOptions::new(theme, wrap, self.wrap_code, truecolor))
    }

    pub fn render_prompt_left(&self) -> String {
        let variables = self.generate_prompt_context();
        let left_prompt = self.left_prompt.as_deref().unwrap_or(LEFT_PROMPT);
        render_prompt(left_prompt, &variables)
    }

    pub fn render_prompt_right(&self) -> String {
        let variables = self.generate_prompt_context();
        let right_prompt = self.right_prompt.as_deref().unwrap_or(RIGHT_PROMPT);
        render_prompt(right_prompt, &variables)
    }

    pub fn print_markdown(&self, text: &str) -> Result<()> {
        if *IS_STDOUT_TERMINAL {
            let render_options = self.render_options()?;
            let mut markdown_render = MarkdownRender::init(render_options)?;
            println!("{}", markdown_render.render(text));
        } else {
            println!("{text}");
        }
        Ok(())
    }

    fn generate_prompt_context(&self) -> HashMap<&str, String> {
        let mut output = HashMap::new();
        let role = self.extract_role();
        output.insert("model", role.model().id());
        output.insert("client_name", role.model().client_name().to_string());
        output.insert("model_name", role.model().name().to_string());
        output.insert(
            "max_input_tokens",
            role.model()
                .max_input_tokens()
                .unwrap_or_default()
                .to_string(),
        );
        if let Some(temperature) = role.temperature() {
            if temperature != 0.0 {
                output.insert("temperature", temperature.to_string());
            }
        }
        if let Some(top_p) = role.top_p() {
            if top_p != 0.0 {
                output.insert("top_p", top_p.to_string());
            }
        }
        if self.dry_run {
            output.insert("dry_run", "true".to_string());
        }
        if self.stream {
            output.insert("stream", "true".to_string());
        }
        if self.save {
            output.insert("save", "true".to_string());
        }
        if let Some(wrap) = &self.wrap {
            if wrap != "no" {
                output.insert("wrap", wrap.clone());
            }
        }
        if !role.is_derived() {
            output.insert("role", role.name().to_string());
        }
        if let Some(session) = &self.session {
            output.insert("session", session.name().to_string());
            if let Some(autoname) = session.autoname() {
                output.insert("session_autoname", autoname.to_string());
            }
            output.insert("dirty", session.dirty().to_string());
            let (tokens, percent) = session.tokens_usage();
            output.insert("consume_tokens", tokens.to_string());
            output.insert("consume_percent", percent.to_string());
            output.insert("user_messages_len", session.user_messages_len().to_string());
        }
        if let Some(rag) = &self.rag {
            output.insert("rag", rag.name().to_string());
        }
        if let Some(agent) = &self.agent {
            output.insert("agent", agent.name().to_string());
        }

        if self.highlight {
            output.insert("color.reset", "\u{1b}[0m".to_string());
            output.insert("color.black", "\u{1b}[30m".to_string());
            output.insert("color.dark_gray", "\u{1b}[90m".to_string());
            output.insert("color.red", "\u{1b}[31m".to_string());
            output.insert("color.light_red", "\u{1b}[91m".to_string());
            output.insert("color.green", "\u{1b}[32m".to_string());
            output.insert("color.light_green", "\u{1b}[92m".to_string());
            output.insert("color.yellow", "\u{1b}[33m".to_string());
            output.insert("color.light_yellow", "\u{1b}[93m".to_string());
            output.insert("color.blue", "\u{1b}[34m".to_string());
            output.insert("color.light_blue", "\u{1b}[94m".to_string());
            output.insert("color.purple", "\u{1b}[35m".to_string());
            output.insert("color.light_purple", "\u{1b}[95m".to_string());
            output.insert("color.magenta", "\u{1b}[35m".to_string());
            output.insert("color.light_magenta", "\u{1b}[95m".to_string());
            output.insert("color.cyan", "\u{1b}[36m".to_string());
            output.insert("color.light_cyan", "\u{1b}[96m".to_string());
            output.insert("color.white", "\u{1b}[37m".to_string());
            output.insert("color.light_gray", "\u{1b}[97m".to_string());
        }

        output
    }

    pub fn before_chat_completion(&mut self, input: &Input) -> Result<()> {
        if self.function_calling && input.role().use_tools().is_some() {
            self.ensure_functions_loaded()?;
        }
        self.last_message = Some(LastMessage::new(input.clone(), String::new()));
        Ok(())
    }

    pub fn after_chat_completion(
        &mut self,
        input: &Input,
        output: &str,
        tool_results: &[ToolResult],
    ) -> Result<()> {
        if !tool_results.is_empty() {
            return Ok(());
        }
        self.last_message = Some(LastMessage::new(input.clone(), output.to_string()));
        if !self.dry_run {
            self.save_message(input, output)?;
        }
        Ok(())
    }

    fn discontinuous_last_message(&mut self) {
        if let Some(last_message) = self.last_message.as_mut() {
            last_message.continuous = false;
        }
    }

    fn save_message(&mut self, input: &Input, output: &str) -> Result<()> {
        let mut input = input.clone();
        input.clear_patch();
        if let Some(session) = input.session_mut(&mut self.session) {
            session.add_message(&input, output)?;
            return Ok(());
        }

        if !self.save {
            return Ok(());
        }
        let mut file = self.open_message_file()?;
        if output.is_empty() && input.tool_calls().is_none() {
            return Ok(());
        }
        let now = now();
        let summary = input.summary();
        let raw_input = input.raw();
        let scope = if self.agent.is_none() {
            let role_name = if input.role().is_derived() {
                None
            } else {
                Some(input.role().name())
            };
            match (role_name, input.rag_name()) {
                (Some(role), Some(rag_name)) => format!(" ({role}#{rag_name})"),
                (Some(role), _) => format!(" ({role})"),
                (None, Some(rag_name)) => format!(" (#{rag_name})"),
                _ => String::new(),
            }
        } else {
            String::new()
        };
        let tool_calls = match input.tool_calls() {
            Some(MessageContentToolCalls {
                tool_results, text, ..
            }) => {
                let mut lines = vec!["<tool_calls>".to_string()];
                if !text.is_empty() {
                    lines.push(text.clone());
                }
                lines.push(serde_json::to_string(&tool_results).unwrap_or_default());
                lines.push("</tool_calls>\n".to_string());
                lines.join("\n")
            }
            None => String::new(),
        };
        let output = format!(
            "# CHAT: {summary} [{now}]{scope}\n{raw_input}\n--------\n{tool_calls}{output}\n--------\n\n",
        );
        file.write_all(output.as_bytes())
            .with_context(|| "Failed to save message")
    }

    fn init_agent_shared_variables(&mut self) -> Result<()> {
        let agent = match self.agent.as_mut() {
            Some(v) => v,
            None => return Ok(()),
        };
        if !agent.defined_variables().is_empty() && agent.shared_variables().is_empty() {
            let mut config_variables = agent.config_variables().clone();
            if let Some(v) = &self.agent_variables {
                config_variables.extend(v.clone());
            }
            let new_variables = Agent::init_agent_variables(
                agent.defined_variables(),
                &config_variables,
                self.info_flag,
            )?;
            agent.set_shared_variables(new_variables);
        }
        if !self.info_flag {
            agent.update_shared_dynamic_instructions(false)?;
        }
        Ok(())
    }

    fn init_agent_session_variables(&mut self, new_session: bool) -> Result<()> {
        let (agent, session) = match (self.agent.as_mut(), self.session.as_mut()) {
            (Some(agent), Some(session)) => (agent, session),
            _ => return Ok(()),
        };
        if new_session {
            let shared_variables = agent.shared_variables().clone();
            let session_variables =
                if !agent.defined_variables().is_empty() && shared_variables.is_empty() {
                    let mut config_variables = agent.config_variables().clone();
                    if let Some(v) = &self.agent_variables {
                        config_variables.extend(v.clone());
                    }
                    let new_variables = Agent::init_agent_variables(
                        agent.defined_variables(),
                        &config_variables,
                        self.info_flag,
                    )?;
                    agent.set_shared_variables(new_variables.clone());
                    new_variables
                } else {
                    shared_variables
                };
            agent.set_session_variables(session_variables);
            if !self.info_flag {
                agent.update_session_dynamic_instructions(None)?;
            }
            session.sync_agent(agent);
        } else {
            let variables = session.agent_variables();
            agent.set_session_variables(variables.clone());
            agent.update_session_dynamic_instructions(Some(
                session.agent_instructions().to_string(),
            ))?;
        }
        Ok(())
    }

    fn open_message_file(&self) -> Result<File> {
        let path = self.messages_file();
        ensure_parent_exists(&path)?;
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .with_context(|| format!("Failed to create/append {}", path.display()))
    }

    fn load_from_file(config_path: &Path) -> Result<Self> {
        let err = || format!("Failed to load config at '{}'", config_path.display());
        let content = read_to_string(config_path).with_context(err)?;
        let config: Self = serde_yaml::from_str(&content)
            .map_err(|err| {
                let err_msg = err.to_string();
                let err_msg = if err_msg.starts_with(&format!("{CLIENTS_FIELD}: ")) {
                    // location is incorrect, get rid of it
                    err_msg
                        .split_once(" at line")
                        .map(|(v, _)| {
                            format!("{v} (Sorry for being unable to provide an exact location)")
                        })
                        .unwrap_or_else(|| "clients: invalid value".into())
                } else {
                    err_msg
                };
                anyhow!("{err_msg}")
            })
            .with_context(err)?;

        Ok(config)
    }

    fn load_dynamic(model_id: &str) -> Result<Self> {
        let provider = match model_id.split_once(':') {
            Some((v, _)) => v,
            _ => model_id,
        };
        let is_openai_compatible = OPENAI_COMPATIBLE_PROVIDERS
            .into_iter()
            .any(|(name, _)| provider == name);
        let client = if is_openai_compatible {
            json!({ "type": "openai-compatible", "name": provider })
        } else {
            json!({ "type": provider })
        };
        let config = json!({
            "model": model_id.to_string(),
            "save": false,
            "clients": vec![client],
        });
        let config =
            serde_json::from_value(config).with_context(|| "Failed to load config from env")?;
        Ok(config)
    }

    fn load_envs(&mut self) {
        if let Ok(v) = env::var(get_env_name("model")) {
            self.model_id = v;
        }
        if let Some(v) = read_env_value::<f64>(&get_env_name("temperature")) {
            self.temperature = v;
        }
        if let Some(v) = read_env_value::<f64>(&get_env_name("top_p")) {
            self.top_p = v;
        }

        if let Some(Some(v)) = read_env_bool(&get_env_name("dry_run")) {
            self.dry_run = v;
        }
        if let Some(Some(v)) = read_env_bool(&get_env_name("stream")) {
            self.stream = v;
        }
        if let Some(Some(v)) = read_env_bool(&get_env_name("save")) {
            self.save = v;
        }
        if let Ok(v) = env::var(get_env_name("keybindings")) {
            if v == "vi" {
                self.keybindings = v;
            }
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("editor")) {
            self.editor = v;
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("wrap")) {
            self.wrap = v;
        }
        if let Some(Some(v)) = read_env_bool(&get_env_name("wrap_code")) {
            self.wrap_code = v;
        }

        if let Some(Some(v)) = read_env_bool(&get_env_name("function_calling")) {
            self.function_calling = v;
        }
        if let Ok(v) = env::var(get_env_name("mapping_tools")) {
            if let Ok(v) = serde_json::from_str(&v) {
                self.mapping_tools = v;
            }
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("use_tools")) {
            self.use_tools = v;
        }
        if let Some(Some(v)) = read_env_value::<usize>(&get_env_name("max_tool_rounds")) {
            self.max_tool_rounds = v;
        }
        if let Some(Some(v)) = read_env_value::<u64>(&get_env_name("tool_timeout")) {
            self.tool_timeout = v;
        }
        if let Some(Some(v)) = read_env_bool(&get_env_name("tool_error_feedback")) {
            self.tool_error_feedback = v;
        }
        if let Some(Some(v)) = read_env_bool(&get_env_name("tool_fallback_stdout")) {
            self.tool_fallback_stdout = v;
        }
        if let Some(Some(v)) = read_env_value::<usize>(&get_env_name("tool_concurrency")) {
            self.tool_concurrency = v.max(1);
        }

        if let Some(v) = read_env_value::<String>(&get_env_name("repl_prelude")) {
            self.repl_prelude = v;
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("cmd_prelude")) {
            self.cmd_prelude = v;
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("agent_prelude")) {
            self.agent_prelude = v;
        }

        if let Some(v) = read_env_bool(&get_env_name("save_session")) {
            self.save_session = v;
        }
        if let Some(Some(v)) = read_env_value::<usize>(&get_env_name("compress_threshold")) {
            self.compress_threshold = v;
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("summarize_prompt")) {
            self.summarize_prompt = v;
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("summary_prompt")) {
            self.summary_prompt = v;
        }

        if let Some(v) = read_env_value::<String>(&get_env_name("rag_embedding_model")) {
            self.rag_embedding_model = v;
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("rag_reranker_model")) {
            self.rag_reranker_model = v;
        }
        if let Some(Some(v)) = read_env_value::<usize>(&get_env_name("rag_top_k")) {
            self.rag_top_k = v;
        }
        if let Some(Some(v)) = read_env_value::<f32>(&get_env_name("rag_min_score")) {
            self.rag_min_score = v;
        }
        if let Some(v) = read_env_value::<usize>(&get_env_name("rag_chunk_size")) {
            self.rag_chunk_size = v;
        }
        if let Some(v) = read_env_value::<usize>(&get_env_name("rag_chunk_overlap")) {
            self.rag_chunk_overlap = v;
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("rag_template")) {
            self.rag_template = v;
        }

        if let Ok(v) = env::var(get_env_name("document_loaders")) {
            if let Ok(v) = serde_json::from_str(&v) {
                self.document_loaders = v;
            }
        }

        if let Some(Some(v)) = read_env_bool(&get_env_name("highlight")) {
            self.highlight = v;
        }
        if *NO_COLOR {
            self.highlight = false;
        }
        if self.highlight && self.theme.is_none() {
            if let Some(v) = read_env_value::<String>(&get_env_name("theme")) {
                self.theme = v;
            } else if *IS_STDOUT_TERMINAL {
                if let Ok(color_scheme) = color_scheme(QueryOptions::default()) {
                    let theme = match color_scheme {
                        ColorScheme::Dark => "dark",
                        ColorScheme::Light => "light",
                    };
                    self.theme = Some(theme.into());
                }
            }
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("left_prompt")) {
            self.left_prompt = v;
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("right_prompt")) {
            self.right_prompt = v;
        }

        if let Some(v) = read_env_value::<String>(&get_env_name("serve_addr")) {
            self.serve_addr = v;
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("user_agent")) {
            self.user_agent = v;
        }
        if let Some(Some(v)) = read_env_bool(&get_env_name("save_shell_history")) {
            self.save_shell_history = v;
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("sync_models_url")) {
            self.sync_models_url = v;
        }
        if let Some(Some(v)) = read_env_bool(&get_env_name("multi_level_completion")) {
            self.multi_level_completion = v;
        }
        if let Ok(v) = env::var(get_env_name("completion_picker")) {
            let lower = v.trim().to_ascii_lowercase();
            if matches!(lower.as_str(), "auto" | "always" | "never") {
                self.completion_picker = lower;
            }
        }
        if let Some(v) = read_env_value::<String>(&get_env_name("language")) {
            self.language = v;
        }
        if let Some(Some(v)) = read_env_value::<u32>(&get_env_name("retry_limit")) {
            self.retry_limit = v;
        }
        if let Some(Some(v)) = read_env_bool(&get_env_name("show_usage")) {
            self.show_usage = v;
        }
    }

    pub fn ensure_functions_loaded(&mut self) -> Result<()> {
        if !self.functions_loaded {
            self.reload_functions()?;
        }
        Ok(())
    }

    /// Load tool declarations silently (without printing parse warnings to stderr).
    /// Used by shell completion (`--complete`/`--complete-list`) and fuzzy pickers (`--pick`)
    /// so stderr output never corrupts the active terminal prompt line.
    pub fn ensure_functions_loaded_quiet(&mut self) -> Result<()> {
        if !self.functions_loaded {
            self.functions = Functions::init_dir(&Self::functions_dir())?;
            self.functions_loaded = true;
        }
        Ok(())
    }

    pub fn reload_functions(&mut self) -> Result<()> {
        self.functions = Functions::init_dir(&Self::functions_dir())?;
        self.functions.report_warnings_to_stderr();
        self.functions_loaded = true;
        Ok(())
    }

    fn setup_model(&mut self) -> Result<()> {
        let mut model_id = self.model_id.clone();
        if model_id.is_empty() {
            let models = list_models(self, ModelType::Chat);
            if models.is_empty() {
                bail!("No available model");
            }
            model_id = models[0].id()
        };
        self.set_model(&model_id)?;
        self.model_id = model_id;
        Ok(())
    }

    fn setup_document_loaders(&mut self) {
        [("pdf", "pdftotext $1 -"), ("docx", "pandoc --to plain $1")]
            .into_iter()
            .for_each(|(k, v)| {
                let (k, v) = (k.to_string(), v.to_string());
                self.document_loaders.entry(k).or_insert(v);
            });
    }

    fn setup_user_agent(&mut self) {
        if let Some("auto") = self.user_agent.as_deref() {
            self.user_agent = Some(format!(
                "{}/{}",
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION")
            ));
        }
        set_default_http_user_agent(self.user_agent.clone());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkingMode {
    Cmd,
    Repl,
    Serve,
}

impl WorkingMode {
    pub fn is_cmd(&self) -> bool {
        *self == WorkingMode::Cmd
    }
    pub fn is_repl(&self) -> bool {
        *self == WorkingMode::Repl
    }
    pub fn is_serve(&self) -> bool {
        *self == WorkingMode::Serve
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelsOverride {
    pub version: String,
    pub list: Vec<ProviderModels>,
}

#[derive(Debug, Clone)]
pub struct LastMessage {
    pub input: Input,
    pub output: String,
    pub continuous: bool,
}

impl LastMessage {
    pub fn new(input: Input, output: String) -> Self {
        Self {
            input,
            output,
            continuous: true,
        }
    }
}

bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    pub struct StateFlags: u32 {
        const ROLE = 1 << 0;
        const SESSION_EMPTY = 1 << 1;
        const SESSION = 1 << 2;
        const RAG = 1 << 3;
        const AGENT = 1 << 4;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssertState {
    True(StateFlags),
    False(StateFlags),
    TrueFalse(StateFlags, StateFlags),
    Equal(StateFlags),
}

impl AssertState {
    pub fn pass() -> Self {
        AssertState::False(StateFlags::empty())
    }

    pub fn bare() -> Self {
        AssertState::Equal(StateFlags::empty())
    }

    pub fn assert(self, flags: StateFlags) -> bool {
        match self {
            AssertState::True(true_flags) => true_flags & flags != StateFlags::empty(),
            AssertState::False(false_flags) => false_flags & flags == StateFlags::empty(),
            AssertState::TrueFalse(true_flags, false_flags) => {
                (true_flags & flags != StateFlags::empty())
                    && (false_flags & flags == StateFlags::empty())
            }
            AssertState::Equal(check_flags) => check_flags == flags,
        }
    }
}

async fn create_config_file(config_path: &Path) -> Result<()> {
    let ans = localized_confirm(
        tr(
            "No config file, create a new one?",
            "未找到配置文件，是否创建新配置文件？",
        ),
        true,
    )
    .prompt()?;
    if !ans {
        process::exit(0);
    }

    let client = Select::new(
        tr("API Provider (required):", "选择 API 服务商（必选）："),
        list_client_types(),
    )
    .prompt()?;

    let mut config = serde_json::json!({});
    let (model, clients_config) = create_client_config(client).await?;
    config["model"] = model.into();
    config[CLIENTS_FIELD] = clients_config;

    let config_data = serde_yaml::to_string(&config).with_context(|| "Failed to create config")?;
    let config_data = format!(
        "# see https://github.com/aslingguang/aichat-lg/blob/main/config.example.yaml\n\n{config_data}"
    );

    ensure_parent_exists(config_path)?;
    std::fs::write(config_path, config_data)
        .with_context(|| format!("Failed to write to '{}'", config_path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::prelude::PermissionsExt;
        let perms = std::fs::Permissions::from_mode(0o600);
        std::fs::set_permissions(config_path, perms)?;
    }

    println!(
        "✓ {} '{}'.\n",
        tr("Saved the config file to", "已保存配置文件到"),
        config_path.display()
    );

    if env::var(get_env_name("language")).is_err() {
        let lang_opts = vec![
            "auto - Follow system locale / 跟随系统语言",
            "zh   - 简体中文",
            "en   - English",
        ];
        if let Ok(picked) = Select::new(
            "Select default UI display language / 选择默认界面显示语言:",
            lang_opts,
        )
        .prompt()
        {
            let lang_code = if picked.starts_with("zh") {
                "zh"
            } else if picked.starts_with("en") {
                "en"
            } else {
                "auto"
            };
            if let Ok(resolved) = resolve_lang_value(lang_code) {
                set_lang(resolved);
            }
            if let Ok(raw) = read_to_string(config_path) {
                if let Ok(updated) = yaml_edit::set_top_level_value(
                    &raw,
                    "language",
                    &yaml_edit::YamlValue::Str(lang_code.to_string()),
                ) {
                    let _ = yaml_edit::write_config_file(config_path, &updated);
                }
            }
        }
    }

    if let Some(daily) = guide::find_config_preset("daily") {
        let apply_daily = localized_confirm(
            tr(
                "Apply recommended 'daily' terminal preset (streaming, auto theme, smart wrapping, message history)?",
                "是否立即应用 'daily' 日常终端推荐配置（流式输出、自动明暗主题、智能折行、保存对话记录）？",
            ),
            true,
        )
        .prompt()
        .unwrap_or(false);
        if apply_daily {
            if let Ok(mut raw) = read_to_string(config_path) {
                for &(k, v) in daily.settings {
                    let yval = match v {
                        "true" => yaml_edit::YamlValue::Bool(true),
                        "false" => yaml_edit::YamlValue::Bool(false),
                        "null" => yaml_edit::YamlValue::Null,
                        other => yaml_edit::YamlValue::Str(other.to_string()),
                    };
                    if let Ok(next) = yaml_edit::set_top_level_value(&raw, k, &yval) {
                        raw = next;
                    }
                }
                let _ = yaml_edit::write_config_file(config_path, &raw);
            }
            println!(
                "✓ {}",
                tr(
                    "Applied 'daily' recommended settings.",
                    "已应用 'daily' 日常终端推荐配置。"
                )
            );
        }
    }

    println!(
        "{}\n",
        dimmed_text(tr(
            "Tip: Run `aichat-lg --guide` anytime for a zero-doc quick handbook, or `aichat-lg --config` to tune settings.",
            "提示：随时运行 `aichat-lg --guide` 查看内置速查指南，或运行 `aichat-lg --config` 调整配置。"
        ))
    );

    Ok(())
}

pub(crate) fn ensure_parent_exists(path: &Path) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("Failed to write to '{}', No parent path", path.display()))?;
    if !parent.exists() {
        create_dir_all(parent).with_context(|| {
            format!(
                "Failed to write to '{}', Cannot create parent directory",
                path.display()
            )
        })?;
    }
    Ok(())
}

fn read_env_value<T>(key: &str) -> Option<Option<T>>
where
    T: std::str::FromStr,
{
    let value = env::var(key).ok()?;
    let value = parse_value(&value).ok()?;
    Some(value)
}

fn parse_value<T>(value: &str) -> Result<Option<T>>
where
    T: std::str::FromStr,
{
    let value = if value == "null" {
        None
    } else {
        let value = match value.parse() {
            Ok(value) => value,
            Err(_) => bail!("Invalid value '{}'", value),
        };
        Some(value)
    };
    Ok(value)
}

fn read_env_bool(key: &str) -> Option<Option<bool>> {
    let value = env::var(key).ok()?;
    Some(parse_bool(&value))
}

fn complete_bool(value: bool) -> Vec<String> {
    vec![(!value).to_string()]
}

fn complete_option_bool(value: Option<bool>) -> Vec<String> {
    match value {
        Some(true) => vec!["false".to_string(), "null".to_string()],
        Some(false) => vec!["true".to_string(), "null".to_string()],
        None => vec!["true".to_string(), "false".to_string()],
    }
}

fn map_completion_values<T: ToString>(value: Vec<T>) -> Vec<(String, Option<String>)> {
    value.into_iter().map(|v| (v.to_string(), None)).collect()
}

fn update_rag<F>(config: &GlobalConfig, f: F) -> Result<()>
where
    F: FnOnce(&mut Rag) -> Result<()>,
{
    let mut rag = match config.read().rag.clone() {
        Some(v) => v.as_ref().clone(),
        None => bail!("No RAG"),
    };
    f(&mut rag)?;
    config.write().rag = Some(Arc::new(rag));
    Ok(())
}

fn format_option_value<T>(value: &Option<T>) -> String
where
    T: std::fmt::Display,
{
    match value {
        Some(value) => value.to_string(),
        None => "null".to_string(),
    }
}

fn summarize_rag_file(path: &Path) -> (String, String) {
    let Ok(content) = read_to_string(path) else {
        return (String::new(), String::new());
    };
    let Ok(val) = serde_yaml::from_str::<serde_yaml::Value>(&content) else {
        return (String::new(), String::new());
    };
    let embed = val
        .get("embedding_model")
        .and_then(|v| v.as_str())
        .unwrap_or("-");
    let rerank = val
        .get("reranker_model")
        .and_then(|v| v.as_str())
        .unwrap_or("RRF");
    let top_k = val.get("top_k").and_then(|v| v.as_u64()).unwrap_or(5);
    let doc_paths: Vec<String> = val
        .get("document_paths")
        .and_then(|v| v.as_sequence())
        .map(|seq| {
            seq.iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default();
    let file_count = val
        .get("files")
        .and_then(|v| v.as_mapping())
        .map(|m| m.len())
        .unwrap_or(0);
    let detail = format!("[{file_count} {} | {rerank}]", tr("docs", "文档"));
    let docs_preview = if doc_paths.is_empty() {
        "-".to_string()
    } else {
        doc_paths
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n  - ")
    };
    let preview = format!(
        "{}: {embed}\n{}: {rerank}  |  top_k: {top_k}\n{} ({file_count}):\n  - {docs_preview}",
        tr("Embedding", "嵌入模型"),
        tr("Reranker", "重排模式"),
        tr("Documents", "文档来源")
    );
    (detail, preview)
}

fn summarize_agent_file(path: &Path) -> (String, String) {
    let Ok(content) = read_to_string(path) else {
        return (String::new(), String::new());
    };
    let Ok(val) = serde_yaml::from_str::<serde_yaml::Value>(&content) else {
        return (String::new(), String::new());
    };
    let desc = val
        .get("description")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let instr = val
        .get("instructions")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    let vars_len = val
        .get("variables")
        .and_then(|v| v.as_sequence())
        .map(|s| s.len())
        .unwrap_or(0);
    let docs_len = val
        .get("documents")
        .and_then(|v| v.as_sequence())
        .map(|s| s.len())
        .unwrap_or(0);
    let detail = if desc.is_empty() {
        format!(
            "[{vars_len} {}, {docs_len} {}]",
            tr("vars", "变量"),
            tr("docs", "文档")
        )
    } else {
        let short: String = desc.chars().take(36).collect();
        format!("[{short}]")
    };
    let instr_snippet: String = instr.chars().take(240).collect();
    let preview = format!(
        "{}: {}\n{}: {vars_len}  |  {}: {docs_len}\n{}:\n{instr_snippet}",
        tr("Description", "描述"),
        if desc.is_empty() { "-" } else { desc },
        tr("Variables", "变量数"),
        tr("Documents", "关联文档"),
        tr("Instructions", "系统指令")
    );
    (detail, preview)
}

fn summarize_session_file(path: &Path) -> (String, usize, String, String) {
    let Ok(content) = read_to_string(path) else {
        return (String::new(), 0, String::new(), String::new());
    };
    let Ok(val) = serde_yaml::from_str::<serde_yaml::Value>(&content) else {
        return (String::new(), 0, String::new(), String::new());
    };

    let model = val
        .get("model")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();

    let mut turn_count = 0usize;
    let mut search_chunks = Vec::new();
    let mut preview_lines = Vec::new();

    if let Some(messages) = val.get("messages").and_then(|v| v.as_sequence()) {
        for msg in messages {
            let role = msg.get("role").and_then(|v| v.as_str()).unwrap_or_default();
            let text = extract_session_msg_text(msg.get("content"));
            if role == "user" {
                turn_count += 1;
                if !text.is_empty() {
                    search_chunks.push(text.clone());
                    let single: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    let snippet: String = single.chars().take(120).collect();
                    preview_lines.push(format!("Q{turn_count}: {snippet}"));
                }
            } else if role == "assistant" && !text.is_empty() {
                search_chunks.push(text.clone());
                let single: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
                let snippet: String = single.chars().take(120).collect();
                preview_lines.push(format!("A{turn_count}: {snippet}"));
            }
        }
    }

    (
        model,
        turn_count,
        search_chunks.join("\n"),
        preview_lines.join("\n"),
    )
}

fn extract_session_msg_text(content: Option<&serde_yaml::Value>) -> String {
    let Some(content) = content else {
        return String::new();
    };
    if let Some(s) = content.as_str() {
        return s.to_string();
    }
    if let Some(arr) = content.as_sequence() {
        let mut parts = Vec::new();
        for item in arr {
            if let Some(text) = item.get("text").and_then(|v| v.as_str()) {
                parts.push(text.to_string());
            }
        }
        return parts.join("\n");
    }
    String::new()
}

fn mask_secret(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= 6 {
        "*".repeat(chars.len())
    } else {
        let head: String = chars[..3].iter().collect();
        let tail: String = chars[chars.len() - 3..].iter().collect();
        format!("{head}***{tail}")
    }
}
