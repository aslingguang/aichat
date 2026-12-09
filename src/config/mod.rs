mod agent;
mod input;
mod role;
mod session;
mod yaml_edit;

pub use self::agent::{complete_agent_variables, list_agents, Agent, AgentVariables};
pub use self::input::Input;
pub use self::role::{
    Role, RoleLike, CODE_ROLE, CREATE_TITLE_ROLE, EXPLAIN_SHELL_ROLE, SHELL_ROLE,
};
pub use self::session::{Session, SessionTurn};

use crate::client::{
    client_config_info, create_client_config, fetch_models_for_client, infer_model_data,
    list_all_models, list_client_names, list_client_types, list_models, ClientConfig,
    MessageContentToolCalls, Model, ModelType, ProviderModels, OPENAI_COMPATIBLE_PROVIDERS,
};
use crate::function::{FunctionDeclaration, Functions, ToolResult};
use crate::i18n::{normalize_lang_setting, resolve_lang_value, set_lang, tr, Lang};
use crate::picker::{run_picker, PickerItem, PickerOptions};
use crate::rag::Rag;
use crate::render::{MarkdownRender, RenderOptions};
use crate::repl::{run_repl_command, split_args_text};
use crate::utils::*;

use anyhow::{anyhow, bail, Context, Result};
use indexmap::IndexMap;
use inquire::{list_option::ListOption, validator::Validation, Confirm, MultiSelect, Select, Text};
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
    sync::{Arc, OnceLock},
};
use syntect::highlighting::ThemeSet;
use terminal_colorsaurus::{color_scheme, ColorScheme, QueryOptions};

pub const TEMP_ROLE_NAME: &str = "%%";
pub const TEMP_RAG_NAME: &str = "temp";
pub const TEMP_SESSION_NAME: &str = "temp";

/// Monokai Extended
const DARK_THEME: &[u8] = include_bytes!("../../assets/monokai-extended.theme.bin");
const LIGHT_THEME: &[u8] = include_bytes!("../../assets/monokai-extended-light.theme.bin");

const CONFIG_FILE_NAME: &str = "config.yaml";
const ROLES_DIR_NAME: &str = "roles";
const MACROS_DIR_NAME: &str = "macros";
const ENV_FILE_NAME: &str = ".env";
const MESSAGES_FILE_NAME: &str = "messages.md";
const SESSIONS_DIR_NAME: &str = "sessions";
const RAGS_DIR_NAME: &str = "rags";
const FUNCTIONS_DIR_NAME: &str = "functions";
const FUNCTIONS_FILE_NAME: &str = "functions.json";
const FUNCTIONS_BIN_DIR_NAME: &str = "bin";
const AGENTS_DIR_NAME: &str = "agents";

const CLIENTS_FIELD: &str = "clients";

const SERVE_ADDR: &str = "127.0.0.1:8000";

const SYNC_MODELS_URL: &str =
    "https://raw.githubusercontent.com/aslingguang/aichat/refs/heads/main/models.yaml";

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

static EDITOR: OnceLock<Option<String>> = OnceLock::new();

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

            clients: vec![],

            macro_flag: false,
            info_flag: false,
            agent_variables: None,

            model: Default::default(),
            functions: Default::default(),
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
            if let Some(ref lang_val) = config.language {
                match resolve_lang_value(lang_val) {
                    Ok(lang) => set_lang(lang),
                    Err(err) => warn!("{err}"),
                }
            }

            if let Some(wrap) = config.wrap.clone() {
                config.set_wrap(&wrap)?;
            }

            config.load_functions()?;

            config.setup_model()?;
            config.setup_document_loaders();
            config.setup_user_agent();
            Ok(())
        };
        let ret = setup(&mut config);
        if !info_flag {
            ret?;
        }
        Ok(config)
    }

    pub fn config_dir() -> PathBuf {
        if let Ok(v) = env::var(get_env_name("config_dir")) {
            PathBuf::from(v)
        } else if let Ok(v) = env::var("XDG_CONFIG_HOME") {
            PathBuf::from(v).join(env!("CARGO_CRATE_NAME"))
        } else {
            let dir = dirs::config_dir().expect("No user's config directory");
            dir.join(env!("CARGO_CRATE_NAME"))
        }
    }

    pub fn local_path(name: &str) -> PathBuf {
        Self::config_dir().join(name)
    }

    pub fn config_file() -> PathBuf {
        match env::var(get_env_name("config_file")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(CONFIG_FILE_NAME),
        }
    }

    pub fn roles_dir() -> PathBuf {
        match env::var(get_env_name("roles_dir")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(ROLES_DIR_NAME),
        }
    }

    pub fn role_file(name: &str) -> PathBuf {
        Self::roles_dir().join(format!("{name}.md"))
    }

    pub fn macros_dir() -> PathBuf {
        match env::var(get_env_name("macros_dir")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(MACROS_DIR_NAME),
        }
    }

    pub fn macro_file(name: &str) -> PathBuf {
        Self::macros_dir().join(format!("{name}.yaml"))
    }

    pub fn env_file() -> PathBuf {
        match env::var(get_env_name("env_file")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(ENV_FILE_NAME),
        }
    }

    pub fn messages_file(&self) -> PathBuf {
        match &self.agent {
            None => match env::var(get_env_name("messages_file")) {
                Ok(value) => PathBuf::from(value),
                Err(_) => Self::local_path(MESSAGES_FILE_NAME),
            },
            Some(agent) => Self::agent_data_dir(agent.name()).join(MESSAGES_FILE_NAME),
        }
    }

    pub fn sessions_dir(&self) -> PathBuf {
        match &self.agent {
            None => match env::var(get_env_name("sessions_dir")) {
                Ok(value) => PathBuf::from(value),
                Err(_) => Self::local_path(SESSIONS_DIR_NAME),
            },
            Some(agent) => Self::agent_data_dir(agent.name()).join(SESSIONS_DIR_NAME),
        }
    }

    pub fn rags_dir() -> PathBuf {
        match env::var(get_env_name("rags_dir")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(RAGS_DIR_NAME),
        }
    }

    pub fn functions_dir() -> PathBuf {
        match env::var(get_env_name("functions_dir")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(FUNCTIONS_DIR_NAME),
        }
    }

    pub fn functions_file() -> PathBuf {
        Self::functions_dir().join(FUNCTIONS_FILE_NAME)
    }

    pub fn functions_bin_dir() -> PathBuf {
        Self::functions_dir().join(FUNCTIONS_BIN_DIR_NAME)
    }

    pub fn session_file(&self, name: &str) -> PathBuf {
        match name.split_once("/") {
            Some((dir, name)) => self.sessions_dir().join(dir).join(format!("{name}.yaml")),
            None => self.sessions_dir().join(format!("{name}.yaml")),
        }
    }

    pub fn rag_file(&self, name: &str) -> PathBuf {
        match &self.agent {
            Some(agent) => Self::agent_rag_file(agent.name(), name),
            None => Self::rags_dir().join(format!("{name}.yaml")),
        }
    }

    pub fn agents_data_dir() -> PathBuf {
        Self::local_path(AGENTS_DIR_NAME)
    }

    pub fn agent_data_dir(name: &str) -> PathBuf {
        match env::var(format!("{}_DATA_DIR", normalize_env_name(name))) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::agents_data_dir().join(name),
        }
    }

    pub fn agent_config_file(name: &str) -> PathBuf {
        match env::var(format!("{}_CONFIG_FILE", normalize_env_name(name))) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::agent_data_dir(name).join(CONFIG_FILE_NAME),
        }
    }

    pub fn agent_rag_file(agent_name: &str, rag_name: &str) -> PathBuf {
        Self::agent_data_dir(agent_name).join(format!("{rag_name}.yaml"))
    }

    pub fn agents_functions_dir() -> PathBuf {
        Self::functions_dir().join(AGENTS_DIR_NAME)
    }

    pub fn agent_functions_dir(name: &str) -> PathBuf {
        match env::var(format!("{}_FUNCTIONS_DIR", normalize_env_name(name))) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::agents_functions_dir().join(name),
        }
    }

    pub fn models_override_file() -> PathBuf {
        Self::local_path("models-override.yaml")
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
                    env!("CARGO_CRATE_NAME")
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
            tr(
                "if there are changes made.",
                "，请重启程序以使更改生效。"
            ),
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
                .map(|(idx, name, cfg, models, _)| (*idx, name.clone(), cfg.clone(), models.clone()))
                .collect();
            if defaults.is_empty() {
                all_clients
                    .iter()
                    .map(|(idx, name, cfg, models, _)| (*idx, name.clone(), cfg.clone(), models.clone()))
                    .collect()
            } else {
                defaults
            }
        } else if let Some(target) = target_client {
            let matched: Vec<_> = all_clients
                .iter()
                .filter(|(_, name, _, _, _)| name == target)
                .map(|(idx, name, cfg, models, _)| (*idx, name.clone(), cfg.clone(), models.clone()))
                .collect();
            if matched.is_empty() {
                let all_names: Vec<_> = all_clients.iter().map(|(_, n, _, _, _)| n.clone()).collect();
                bail!(
                    "{} '{target}'. {}: {}",
                    tr("Provider not found in config.yaml:", "config.yaml 中未找到供应商"),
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
            let provider_names: Vec<String> =
                all_clients.iter().map(|(_, n, _, _, _)| n.clone()).collect();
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
                        tr("At least one provider must be selected", "至少需要选择一个供应商")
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
            println!(
                "✓ {} '{}'",
                tr("Updated", "已更新"),
                config_path.display()
            );
        } else if updated_clients > 0 {
            println!("{}", tr("No model changes.", "模型列表无变化。"));
        }

        if any_default_removed {
            println!(
                "{}",
                warning_text(&format!(
                    "⚠ {} '{}'. {}",
                    tr("Current default model was removed:", "当前默认模型已被移除："),
                    current_model_id,
                    tr(
                        "Run `aichat --set-default-model` to choose a new default model.",
                        "请运行 `aichat --set-default-model` 重新设置默认模型。"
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
                        tr("Model not found in config.yaml:", "config.yaml 中未找到模型"),
                        tr(
                            "Run `aichat --list-models` to see available models.",
                            "请运行 `aichat --list-models` 查看可用模型。"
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
                let all_ids: Vec<String> =
                    explicit_entries.iter().map(|(_, _, _, id)| id.clone()).collect();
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
                            tr("At least one model must be selected", "至少需要选择一个模型")
                                .into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?;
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
                        tr("Current default model was deleted:", "当前默认模型已被删除："),
                        cfg.model_id,
                        tr(
                            "Run `aichat --set-default-model` to set a new one.",
                            "请运行 `aichat --set-default-model` 设置新的默认模型。"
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
                                "Run `aichat --list-models` to see available models.",
                                "请运行 `aichat --list-models` 查看可用模型。"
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
                                "Run `aichat --list-models` to see available models.",
                                "请运行 `aichat --list-models` 查看可用模型。"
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
            if let Ok(model) = Model::retrieve_model(&fresh_cfg, &target_model_id, ModelType::Chat) {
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
        let set_default = Confirm::new(&set_default_prompt)
            .with_default(false)
            .prompt()?;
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
                        tr("Provider not found in config.yaml:", "config.yaml 中未找到供应商")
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
                            tr("At least one provider must be selected", "至少需要选择一个供应商")
                                .into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?;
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
        sorted.sort_by(|a, b| b.0.cmp(&a.0));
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
                    tr("Current default model belonged to a deleted provider:", "当前默认模型所属的供应商已被删除："),
                    cfg.model_id,
                    tr(
                        "Run `aichat --set-default-model` to set a new default model.",
                        "请运行 `aichat --set-default-model` 重新设置默认模型。"
                    )
                ))
            );
        }

        Ok(())
    }

    pub async fn update_provider(
        config: &GlobalConfig,
        provider_arg: Option<&str>,
        abort_signal: AbortSignal,
    ) -> Result<()> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Updating provider interactively requires a terminal (TTY).",
                    "更新供应商配置需要交互终端 (TTY)。"
                )
            );
        }
        let config_path = Self::config_file();
        if !config_path.exists() {
            bail!(
                "{} '{}'",
                tr("Config file not found at", "未找到配置文件"),
                config_path.display()
            );
        }

        let cfg_snapshot = config.read().clone();
        let clients: Vec<(usize, String)> = cfg_snapshot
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

        let target_name = match provider_arg {
            Some(name) => {
                if !clients.iter().any(|(_, n)| n == name) {
                    bail!(
                        "{} '{name}'",
                        tr("Provider not found in config.yaml:", "config.yaml 中未找到供应商")
                    );
                }
                name.to_string()
            }
            None => match cfg_snapshot.pick_item("provider", None)? {
                Some(name) => name,
                None => return Ok(()),
            },
        };

        let (idx, _) = clients
            .iter()
            .find(|(_, n)| n == &target_name)
            .cloned()
            .unwrap();

        let raw_content = read_to_string(&config_path)?;
        let yaml_doc: serde_yaml::Value = serde_yaml::from_str(&raw_content)?;
        let client_val = yaml_doc
            .get("clients")
            .and_then(|v| v.as_sequence())
            .and_then(|seq| seq.get(idx));
        let cur_api_base = client_val
            .and_then(|v| v.get("api_base"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let cur_api_key = client_val
            .and_then(|v| v.get("api_key"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let other_names: HashSet<String> = clients
            .iter()
            .filter(|(_, n)| n != &target_name)
            .map(|(_, n)| n.clone())
            .collect();

        let new_name_input = Text::new(tr(
            "Provider name (Enter to keep unchanged):",
            "供应商名称（直接回车保持原状）：",
        ))
        .with_default(&target_name)
        .with_validator(move |input: &str| {
            let trimmed = input.trim();
            if trimmed.is_empty() {
                Ok(Validation::Invalid(
                    tr("Name cannot be empty", "名称不能为空").into(),
                ))
            } else if other_names.contains(trimmed) {
                Ok(Validation::Invalid(
                    tr("Another provider already uses this name", "已有其他供应商使用该名称")
                        .into(),
                ))
            } else {
                Ok(Validation::Valid)
            }
        })
        .prompt()?;
        let new_name_clean = new_name_input.trim().replace(' ', "-");
        let name_change = if new_name_clean != target_name {
            Some(new_name_clean.as_str())
        } else {
            None
        };

        let mut base_prompt = Text::new(tr(
            "API Base (Enter to keep unchanged):",
            "API 地址（直接回车保持原状）：",
        ));
        if !cur_api_base.is_empty() {
            base_prompt = base_prompt.with_default(&cur_api_base);
        }
        let new_api_base_input = base_prompt.prompt()?;
        let new_api_base_trimmed = new_api_base_input.trim().to_string();
        let api_base_change = if !new_api_base_trimmed.is_empty() && new_api_base_trimmed != cur_api_base
        {
            Some(new_api_base_trimmed.as_str())
        } else {
            None
        };

        let key_hint = if cur_api_key.is_empty() {
            tr("(not set; leave empty to keep)", "（未设置；留空保持不变）").to_string()
        } else {
            format!(
                "{} {}",
                tr("(currently set; press Enter to keep)", "（已设置；直接回车保持原状）"),
                mask_secret(&cur_api_key)
            )
        };
        let new_api_key_input = Text::new(&format!(
            "{} {key_hint}:",
            tr("New API Key", "新的 API Key")
        ))
        .prompt()?;
        let new_api_key_trimmed = new_api_key_input.trim().to_string();
        let api_key_change = if !new_api_key_trimmed.is_empty() && new_api_key_trimmed != cur_api_key {
            Some(new_api_key_trimmed.as_str())
        } else {
            None
        };

        let mut updated = yaml_edit::update_client_fields(
            &raw_content,
            idx,
            &target_name,
            name_change,
            api_base_change,
            api_key_change,
        )?;

        let final_name = name_change.unwrap_or(&target_name).to_string();
        if let Some(renamed) = name_change {
            if let Some((prefix, model_part)) = cfg_snapshot.model_id.split_once(':') {
                if prefix == target_name {
                    let new_default = format!("{renamed}:{model_part}");
                    updated = yaml_edit::set_top_level_scalar(&updated, "model", &new_default)?;
                }
            }
        }

        if updated != raw_content {
            yaml_edit::write_config_file(&config_path, &updated)?;
            println!(
                "✓ {} '{final_name}'.",
                tr("Updated provider configuration", "已更新供应商配置")
            );
        } else {
            println!(
                "{}",
                tr("Provider fields unchanged.", "供应商配置字段未修改。")
            );
        }

        let update_models_ans = Confirm::new(tr(
            "Fetch and update models for this provider now?",
            "是否立即拉取并更新该供应商的模型列表？",
        ))
        .with_default(false)
        .prompt()?;
        if update_models_ans {
            let reloaded = Self::init(WorkingMode::Cmd, true).await?;
            *config.write() = reloaded;
            Self::update_models(config, Some(&final_name), false, abort_signal).await?;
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
                MultiSelect::new(
                    tr(
                        "Select session(s) to delete (Space to toggle, Enter to confirm):",
                        "选择要删除的会话（空格勾选，回车确认）：",
                    ),
                    all,
                )
                .with_validator(|list: &[ListOption<&String>]| {
                    if list.is_empty() {
                        Ok(Validation::Invalid(
                            tr("At least one session must be selected", "至少需要选择一个会话")
                                .into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?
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

    pub fn update_session(config: &GlobalConfig, name_arg: Option<&str>) -> Result<()> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Updating session interactively requires a terminal (TTY).",
                    "更新会话需要交互终端 (TTY)。"
                )
            );
        }
        let cfg = config.read();
        let all_sessions = cfg.list_all_session_names();
        if all_sessions.is_empty() {
            bail!("{}", tr("No saved sessions found.", "没有找到已保存的会话。"));
        }

        let old_name = match name_arg {
            Some(name) => {
                let p = cfg.session_file(name);
                if !p.exists() {
                    bail!("{} '{name}'", tr("Session not found:", "未找到会话："));
                }
                name.to_string()
            }
            None => match cfg.pick_item("session", None)? {
                Some(name) => name,
                None => return Ok(()),
            },
        };

        let old_path = cfg.session_file(&old_name);
        let content = read_to_string(&old_path)?;
        let mut yaml_val: serde_yaml::Value = serde_yaml::from_str(&content)?;
        let cur_model = yaml_val
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let new_name_input = Text::new(tr(
            "New session name (Enter to keep unchanged):",
            "新会话名称（直接回车保持原状）：",
        ))
        .with_default(&old_name)
        .with_validator(|input: &str| {
            let t = input.trim();
            if t.is_empty() || t == TEMP_SESSION_NAME {
                Ok(Validation::Invalid(
                    tr("Invalid session name", "无效的会话名称").into(),
                ))
            } else {
                Ok(Validation::Valid)
            }
        })
        .prompt()?;
        let new_name = new_name_input.trim().to_string();

        if new_name != old_name && cfg.session_file(&new_name).exists() {
            bail!(
                "{} '{new_name}'",
                tr("A session already exists with name", "已存在同名会话")
            );
        }

        let new_model_input = Text::new(tr(
            "Session model (Enter to keep unchanged):",
            "会话模型（直接回车保持原状）：",
        ))
        .with_default(&cur_model)
        .prompt()?;
        let new_model = new_model_input.trim().to_string();
        if !new_model.is_empty() && new_model != cur_model {
            let validated = Model::retrieve_model(&cfg, &new_model, ModelType::Chat)?;
            if let Some(map) = yaml_val.as_mapping_mut() {
                map.insert(
                    serde_yaml::Value::String("model".into()),
                    serde_yaml::Value::String(validated.id()),
                );
            }
        }

        let new_path = cfg.session_file(&new_name);
        if let Some(map) = yaml_val.as_mapping_mut() {
            if map.contains_key(serde_yaml::Value::String("path".into())) {
                map.insert(
                    serde_yaml::Value::String("path".into()),
                    serde_yaml::Value::String(new_path.display().to_string()),
                );
            }
        }

        ensure_parent_exists(&new_path)?;
        let out_yaml = serde_yaml::to_string(&yaml_val)?;
        std::fs::write(&new_path, out_yaml)?;
        if new_path != old_path && old_path.exists() {
            let _ = remove_file(&old_path);
        }

        println!(
            "✓ {} '{new_name}'.",
            tr("Updated session", "已更新会话")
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
                    bail!("{} '{name}'", tr("Custom role not found:", "未找到自定义角色："));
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
                    bail!("{}", tr("No custom roles to delete.", "没有可删除的自定义角色。"));
                }
                MultiSelect::new(
                    tr(
                        "Select custom role(s) to delete (Space to toggle, Enter to confirm):",
                        "选择要删除的自定义角色（空格勾选，回车确认）：",
                    ),
                    custom_roles,
                )
                .with_validator(|list: &[ListOption<&String>]| {
                    if list.is_empty() {
                        Ok(Validation::Invalid(
                            tr("At least one role must be selected", "至少需要选择一个角色")
                                .into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?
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

    pub fn update_role(&self, name_arg: Option<&str>) -> Result<()> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Updating role interactively requires a terminal (TTY).",
                    "更新角色需要交互终端 (TTY)。"
                )
            );
        }
        let custom_roles = Self::list_roles(false);
        if custom_roles.is_empty() {
            bail!(
                "{}",
                tr("No custom roles found to update.", "没有可更新的自定义角色。")
            );
        }

        let old_name = match name_arg {
            Some(name) => {
                if !custom_roles.iter().any(|r| r == name) {
                    bail!(
                        "{} '{name}'",
                        tr("Custom role not found:", "未找到自定义角色：")
                    );
                }
                name.to_string()
            }
            None => {
                let items: Vec<PickerItem> = custom_roles
                    .iter()
                    .map(|name| {
                        let preview = read_to_string(Self::role_file(name)).unwrap_or_default();
                        PickerItem {
                            value: name.clone(),
                            label: name.clone(),
                            search_secondary: preview.clone(),
                            detail: String::new(),
                            preview,
                        }
                    })
                    .collect();
                match run_picker(
                    &items,
                    PickerOptions {
                        title: tr("Select Role to Update", "选择要更新的角色").to_string(),
                        initial_query: String::new(),
                        enable_search_modes: false,
                        show_preview: true,
                    },
                )? {
                    Some(v) => v,
                    None => return Ok(()),
                }
            }
        };

        let old_path = Self::role_file(&old_name);
        let old_content = read_to_string(&old_path)?;

        let new_name_input = Text::new(tr(
            "Role name (Enter to keep unchanged):",
            "角色名称（直接回车保持原状）：",
        ))
        .with_default(&old_name)
        .with_validator(|input: &str| {
            let t = input.trim();
            if t.is_empty() || t == TEMP_ROLE_NAME {
                Ok(Validation::Invalid(
                    tr("Invalid role name", "无效的角色名称").into(),
                ))
            } else {
                Ok(Validation::Valid)
            }
        })
        .prompt()?;
        let new_name = new_name_input.trim().to_string();
        if new_name != old_name && Self::role_file(&new_name).exists() {
            bail!(
                "{} '{new_name}'",
                tr("A role already exists with name", "已存在同名角色")
            );
        }

        let action_keep = tr("Keep prompt unchanged", "保持提示词内容不变");
        let action_edit_inline = tr("Enter new prompt text", "输入新的提示词文本");
        let action_edit_editor = tr("Open in external editor", "用外部编辑器编辑");
        let choice = Select::new(
            tr("How to update role prompt?", "如何更新角色提示词？"),
            vec![action_keep, action_edit_inline, action_edit_editor],
        )
        .prompt()?;

        let new_path = Self::role_file(&new_name);
        ensure_parent_exists(&new_path)?;

        if choice == action_edit_inline {
            let new_prompt = Text::new(tr("New prompt text:", "输入新的提示词："))
                .with_default(old_content.trim())
                .prompt()?;
            std::fs::write(&new_path, format!("{new_prompt}\n"))?;
            if new_path != old_path && old_path.exists() {
                let _ = remove_file(&old_path);
            }
        } else if choice == action_edit_editor {
            if new_path != old_path {
                std::fs::write(&new_path, &old_content)?;
                let _ = remove_file(&old_path);
            }
            let editor = self.editor()?;
            edit_file(&editor, &new_path)?;
        } else if new_path != old_path {
            std::fs::write(&new_path, &old_content)?;
            let _ = remove_file(&old_path);
        }

        println!("✓ {} '{new_name}'.", tr("Updated role", "已更新角色"));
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
                MultiSelect::new(
                    &format!("{} {label}:", tr("Select items to delete for", "选择要删除的")),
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
                .prompt()?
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

    pub fn update(config: &GlobalConfig, data: &str) -> Result<()> {
        let parts: Vec<&str> = data.split_whitespace().collect();
        if parts.len() != 2 {
            bail!("Usage: .set <key> <value>. If value is null, unset key.");
        }
        let key = parts[0];
        let value = parts[1];
        match key {
            "temperature" => {
                let value = parse_value(value)?;
                config.write().set_temperature(value);
            }
            "top_p" => {
                let value = parse_value(value)?;
                config.write().set_top_p(value);
            }
            "use_tools" => {
                let value = parse_value(value)?;
                config.write().set_use_tools(value);
            }
            "max_output_tokens" => {
                let value = parse_value(value)?;
                config.write().set_max_output_tokens(value);
            }
            "save_session" => {
                let value = parse_value(value)?;
                config.write().set_save_session(value);
            }
            "compress_threshold" => {
                let value = parse_value(value)?;
                config.write().set_compress_threshold(value);
            }
            "rag_reranker_model" => {
                let value = parse_value(value)?;
                Self::set_rag_reranker_model(config, value)?;
            }
            "rag_top_k" => {
                let value = value.parse().with_context(|| "Invalid value")?;
                Self::set_rag_top_k(config, value)?;
            }
            "dry_run" => {
                let value = value.parse().with_context(|| "Invalid value")?;
                config.write().dry_run = value;
            }
            "function_calling" => {
                let value = value.parse().with_context(|| "Invalid value")?;
                if value && config.write().functions.is_empty() {
                    bail!("Function calling cannot be enabled because no functions are installed.")
                }
                config.write().function_calling = value;
            }
            "stream" => {
                let value = value.parse().with_context(|| "Invalid value")?;
                config.write().stream = value;
            }
            "save" => {
                let value = value.parse().with_context(|| "Invalid value")?;
                config.write().save = value;
            }
            "highlight" => {
                let value = value.parse().with_context(|| "Invalid value")?;
                config.write().highlight = value;
            }
            "language" => {
                if value == "null" {
                    config.write().language = None;
                    set_lang(Lang::En);
                } else {
                    let normalized = normalize_lang_setting(value)?;
                    let resolved = resolve_lang_value(normalized)?;
                    config.write().language = Some(normalized.to_string());
                    set_lang(resolved);
                }
            }
            _ => bail!("Unknown key '{key}'"),
        }
        Ok(())
    }


    pub fn delete(config: &GlobalConfig, kind: &str) -> Result<()> {
        let (dir, file_ext) = match kind {
            "role" => (Self::roles_dir(), Some(".md")),
            "session" => (config.read().sessions_dir(), Some(".yaml")),
            "rag" => (Self::rags_dir(), Some(".yaml")),
            "macro" => (Self::macros_dir(), Some(".yaml")),
            "agent-data" => (Self::agents_data_dir(), None),
            _ => bail!("Unknown kind '{kind}'"),
        };
        let names = match read_dir(&dir) {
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
        };

        if names.is_empty() {
            bail!("{} {kind}", tr("No items to delete for", "没有可删除的"))
        }

        let prompt = format!("{} {kind}:", tr("Select items to delete for", "选择要删除的"));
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

        for name in select_names {
            match file_ext {
                Some(ext) => {
                    let path = dir.join(format!("{name}{ext}"));
                    remove_file(&path).with_context(|| {
                        format!("Failed to delete {kind} at '{}'", path.display())
                    })?;
                }
                None => {
                    let path = dir.join(name);
                    remove_dir_all(&path).with_context(|| {
                        format!("Failed to delete {kind} at '{}'", path.display())
                    })?;
                }
            }
        }
        println!(
            "✓ {} {kind}.",
            tr("Successfully deleted", "已成功删除")
        );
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

    pub fn set_rag_reranker_model(config: &GlobalConfig, value: Option<String>) -> Result<()> {
        if let Some(id) = &value {
            Model::retrieve_model(&config.read(), id, ModelType::Reranker)?;
        }
        let has_rag = config.read().rag.is_some();
        match has_rag {
            true => update_rag(config, |rag| {
                rag.set_reranker_model(value)?;
                Ok(())
            })?,
            false => config.write().rag_reranker_model = value,
        }
        Ok(())
    }


    pub fn set_rag_top_k(config: &GlobalConfig, value: usize) -> Result<()> {
        let has_rag = config.read().rag.is_some();
        match has_rag {
            true => update_rag(config, |rag| {
                rag.set_top_k(value)?;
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
        let ans = Confirm::new(tr("Create a new role?", "是否创建新角色？"))
            .with_default(true)
            .prompt()?;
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
            role_name = Text::new("Role name:")
                .with_validator(|input: &str| {
                    let input = input.trim();
                    if input.is_empty() {
                        Ok(Validation::Invalid("This name is required".into()))
                    } else if input == TEMP_ROLE_NAME {
                        Ok(Validation::Invalid("This name is reserved".into()))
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
                        let ans = Confirm::new(tr(
                            "Start a session that incorporates the last question and answer?",
                            "是否创建包含上一轮问答的会话？",
                        ))
                        .with_default(false)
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
                let (model, turn_count, search_secondary, preview) =
                    summarize_session_file(&path);
                let detail = if model.is_empty() {
                    format!(
                        "[{turn_count} {}]",
                        tr("turns", "轮")
                    )
                } else {
                    format!(
                        "[{model} | {turn_count} {}]",
                        tr("turns", "轮")
                    )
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
                tr(
                    "Select Session",
                    "选择会话",
                )
                .to_string(),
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
            "agent" => (
                tr("Select Agent", "选择智能体").to_string(),
                list_agents()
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
                Self::list_rags()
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
            "macro" => (
                tr("Select Macro", "选择宏").to_string(),
                Self::list_macros()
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
            _ => bail!("Unknown picker kind '{kind}'"),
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
            color.italic().paint("Compressing the session."),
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
        print!("\n📢 {}\n", color.italic().paint("Autonaming the session."),);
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


    pub async fn use_rag(
        config: &GlobalConfig,
        rag: Option<&str>,
        abort_signal: AbortSignal,
    ) -> Result<()> {
        if config.read().agent.is_some() {
            bail!("Cannot perform this operation because you are using a agent")
        }
        let rag = match rag {
            None => {
                let rag_path = config.read().rag_file(TEMP_RAG_NAME);
                if rag_path.exists() {
                    remove_file(&rag_path).with_context(|| {
                        format!("Failed to cleanup previous '{TEMP_RAG_NAME}' rag")
                    })?;
                }
                Rag::init(config, TEMP_RAG_NAME, &rag_path, &[], abort_signal).await?
            }
            Some(name) => {
                let rag_path = config.read().rag_file(name);
                if !rag_path.exists() {
                    if config.read().working_mode.is_cmd() {
                        bail!("Unknown RAG '{name}'")
                    }
                    Rag::init(config, name, &rag_path, &[], abort_signal).await?
                } else {
                    Rag::load(config, name, &rag_path)?
                }
            }
        };
        config.write().rag = Some(Arc::new(rag));
        Ok(())
    }


    pub async fn edit_rag_docs(config: &GlobalConfig, abort_signal: AbortSignal) -> Result<()> {
        let mut rag = match config.read().rag.clone() {
            Some(v) => v.as_ref().clone(),
            None => bail!("No RAG"),
        };

        let document_paths = rag.document_paths();
        let temp_file = temp_file(&format!("-rag-{}", rag.name()), ".txt");
        tokio::fs::write(&temp_file, &document_paths.join("\n"))
            .await
            .with_context(|| format!("Failed to write to '{}'", temp_file.display()))?;
        let editor = config.read().editor()?;
        edit_file(&editor, &temp_file)?;
        let new_document_paths = tokio::fs::read_to_string(&temp_file)
            .await
            .with_context(|| format!("Failed to read '{}'", temp_file.display()))?;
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
            bail!("No changes")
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
            bail!("Please enable function calling before using the agent.");
        }
        if config.read().agent.is_some() {
            bail!("Already in a agent, please run '.exit agent' first to exit the current agent.");
        }
        let agent = Agent::init(config, agent_name, abort_signal).await?;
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

    pub fn edit_agent_config(&self) -> Result<()> {
        let agent_name = match &self.agent {
            Some(agent) => agent.name(),
            None => bail!("No agent"),
        };
        let agent_config_path = Config::agent_config_file(agent_name);
        ensure_parent_exists(&agent_config_path)?;
        if !agent_config_path.exists() {
            std::fs::write(
                &agent_config_path,
                "# see https://github.com/aslingguang/aichat/blob/main/config.agent.example.yaml\n",
            )
            .with_context(|| format!("Failed to write to '{}'", agent_config_path.display()))?;
        }
        let editor = self.editor()?;
        edit_file(&editor, &agent_config_path)?;
        println!(
            "NOTE: Remember to reload the agent if there are changes made to '{}'",
            agent_config_path.display()
        );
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
        let path = Self::macro_file(name);
        let err = || format!("Failed to load macro '{name}' at '{}'", path.display());
        let content = read_to_string(&path).with_context(err)?;
        let value: Macro = serde_yaml::from_str(&content).with_context(err)?;
        Ok(value)
    }

    pub fn has_macro(name: &str) -> bool {
        let names = Self::list_macros();
        names.contains(&name.to_string())
    }

    pub fn new_macro(&mut self, name: &str) -> Result<()> {
        if self.macro_flag {
            bail!("No macro");
        }
        let ans = Confirm::new(tr("Create a new macro?", "是否创建新宏？"))
            .with_default(true)
            .prompt()?;
        if ans {
            let macro_path = Self::macro_file(name);
            ensure_parent_exists(&macro_path)?;
            let editor = self.editor()?;
            edit_file(&editor, &macro_path)?;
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


    pub fn select_functions(&self, role: &Role) -> Option<Vec<FunctionDeclaration>> {
        let mut functions = vec![];
        if self.function_calling {
            if let Some(use_tools) = role.use_tools() {
                let mut tool_names: HashSet<String> = Default::default();
                let declaration_names: HashSet<String> = self
                    .functions
                    .declarations()
                    .iter()
                    .map(|v| v.name.to_string())
                    .collect();
                if use_tools == "all" {
                    tool_names.extend(declaration_names);
                } else {
                    for item in use_tools.split(',') {
                        let item = item.trim();
                        if let Some(values) = self.mapping_tools.get(item) {
                            tool_names.extend(
                                values
                                    .split(',')
                                    .map(|v| v.to_string())
                                    .filter(|v| declaration_names.contains(v)),
                            )
                        } else if declaration_names.contains(item) {
                            tool_names.insert(item.to_string());
                        }
                    }
                }
                functions = self
                    .functions
                    .declarations()
                    .iter()
                    .filter_map(|v| {
                        if tool_names.contains(&v.name) {
                            Some(v.clone())
                        } else {
                            None
                        }
                    })
                    .collect();
            }

            if let Some(agent) = &self.agent {
                let mut agent_functions = agent.functions().declarations().to_vec();
                let tool_names: HashSet<String> = agent_functions
                    .iter()
                    .filter_map(|v| {
                        if v.agent {
                            None
                        } else {
                            Some(v.name.to_string())
                        }
                    })
                    .collect();
                agent_functions.extend(
                    functions
                        .into_iter()
                        .filter(|v| !tool_names.contains(&v.name)),
                );
                functions = agent_functions;
            }
        };
        if functions.is_empty() {
            None
        } else {
            Some(functions)
        }
    }

    pub fn editor(&self) -> Result<String> {
        EDITOR.get_or_init(move || {
            let editor = self.editor.clone()
                .or_else(|| env::var("VISUAL").ok().or_else(|| env::var("EDITOR").ok()))
                .unwrap_or_else(|| {
                    if cfg!(windows) {
                        "notepad".to_string()
                    } else {
                        "nano".to_string()
                    }
                });
            which::which(&editor).ok().map(|_| editor)
        })
        .clone()
        .ok_or_else(|| anyhow!("Editor not found. Please add the `editor` configuration or set the $EDITOR or $VISUAL environment variable."))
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
                ".rag" => map_completion_values(Self::list_rags()),
                ".agent" => map_completion_values(list_agents()),
                ".macro" => map_completion_values(Self::list_macros()),
                ".starter" => match &self.agent {
                    Some(agent) => agent
                        .conversation_staters()
                        .iter()
                        .enumerate()
                        .map(|(i, v)| ((i + 1).to_string(), Some(v.to_string())))
                        .collect(),
                    None => vec![],
                },
                ".set" => {
                    let mut values = vec![
                        "temperature",
                        "top_p",
                        "use_tools",
                        "save_session",
                        "compress_threshold",
                        "rag_reranker_model",
                        "rag_top_k",
                        "max_output_tokens",
                        "dry_run",
                        "function_calling",
                        "stream",
                        "save",
                        "highlight",
                        "language",
                    ];
                    values.sort_unstable();
                    values
                        .into_iter()
                        .map(|v| (format!("{v} "), None))
                        .collect()
                }
                ".delete" => {
                    map_completion_values(vec!["role", "session", "rag", "macro", "agent-data"])
                }
                _ => vec![],
            };
        } else if cmd == ".set" && args.len() == 2 {
            let candidates = match args[0] {
                "max_output_tokens" => match self.current_model().max_output_tokens() {
                    Some(v) => vec![v.to_string()],
                    None => vec![],
                },
                "dry_run" => complete_bool(self.dry_run),
                "stream" => complete_bool(self.stream),
                "save" => complete_bool(self.save),
                "function_calling" => complete_bool(self.function_calling),
                "use_tools" => {
                    let mut prefix = String::new();
                    let mut ignores = HashSet::new();
                    if let Some((v, _)) = args[1].rsplit_once(',') {
                        ignores = v.split(',').collect();
                        prefix = format!("{v},");
                    }
                    let mut values = vec![];
                    if prefix.is_empty() {
                        values.push("all".to_string());
                    }
                    values.extend(self.functions.declarations().iter().map(|v| v.name.clone()));
                    values.extend(self.mapping_tools.keys().map(|v| v.to_string()));
                    values
                        .into_iter()
                        .filter(|v| !ignores.contains(v.as_str()))
                        .map(|v| format!("{prefix}{v}"))
                        .collect()
                }
                "save_session" => {
                    let save_session = if let Some(session) = &self.session {
                        session.save_session()
                    } else {
                        self.save_session
                    };
                    complete_option_bool(save_session)
                }
                "rag_reranker_model" => list_models(self, ModelType::Reranker)
                    .iter()
                    .map(|v| v.id())
                    .collect(),
                "highlight" => complete_bool(self.highlight),
                "language" => vec!["en".into(), "zh".into(), "auto".into()],
                _ => vec![],
            };
            values = candidates.into_iter().map(|v| (v, None)).collect();
        } else if cmd == ".agent" {
            if args.len() == 2 {
                let dir = Self::agent_data_dir(args[0]).join(SESSIONS_DIR_NAME);
                values = list_file_names(dir, ".yaml")
                    .into_iter()
                    .map(|v| (v, None))
                    .collect();
            }
            values.extend(complete_agent_variables(args[0]));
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


    pub fn loal_models_override() -> Result<Vec<ProviderModels>> {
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
                Some(theme)
            } else {
                let theme = if self.light_theme() {
                    decode_bin(LIGHT_THEME).context("Invalid builtin light theme")?
                } else {
                    decode_bin(DARK_THEME).context("Invalid builtin dark theme")?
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
        if let Some(v) = read_env_value::<String>(&get_env_name("language")) {
            self.language = v;
        }
    }

    fn load_functions(&mut self) -> Result<()> {
        self.functions = Functions::init(&Self::functions_file())?;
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
                env!("CARGO_CRATE_NAME"),
                env!("CARGO_PKG_VERSION")
            ));
        }
    }
}

pub fn load_env_file() -> Result<()> {
    let env_file_path = Config::env_file();
    let contents = match read_to_string(&env_file_path) {
        Ok(v) => v,
        Err(_) => return Ok(()),
    };
    debug!("Use env file '{}'", env_file_path.display());
    for line in contents.lines() {
        let line = line.trim();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            env::set_var(key.trim(), value.trim());
        }
    }
    Ok(())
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

#[async_recursion::async_recursion]
pub async fn macro_execute(
    config: &GlobalConfig,
    name: &str,
    args: Option<&str>,
    abort_signal: AbortSignal,
) -> Result<()> {
    let macro_value = Config::load_macro(name)?;
    let (mut new_args, text) = split_args_text(args.unwrap_or_default(), cfg!(windows));
    if !text.is_empty() {
        new_args.push(text.to_string());
    }
    let variables = macro_value
        .resolve_variables(&new_args)
        .map_err(|err| anyhow!("{err}. Usage: {}", macro_value.usage(name)))?;
    let role = config.read().extract_role();
    let mut config = config.read().clone();
    config.temperature = role.temperature();
    config.top_p = role.top_p();
    config.use_tools = role.use_tools().clone();
    config.macro_flag = true;
    config.model = role.model().clone();
    config.role = None;
    config.session = None;
    config.rag = None;
    config.agent = None;
    config.discontinuous_last_message();
    let config = Arc::new(RwLock::new(config));
    config.write().macro_flag = true;
    for step in &macro_value.steps {
        let command = Macro::interpolate_command(step, &variables);
        println!(">> {}", multiline_text(&command));
        run_repl_command(&config, abort_signal.clone(), &command).await?;
    }
    Ok(())
}

#[derive(Debug, Clone, Deserialize)]
pub struct Macro {
    #[serde(default)]
    pub variables: Vec<MacroVariable>,
    pub steps: Vec<String>,
}

impl Macro {
    pub fn resolve_variables(&self, args: &[String]) -> Result<IndexMap<String, String>> {
        let mut output = IndexMap::new();
        for (i, variable) in self.variables.iter().enumerate() {
            let value = if variable.rest && i == self.variables.len() - 1 {
                if args.len() > i {
                    Some(args[i..].join(" "))
                } else {
                    variable.default.clone()
                }
            } else {
                args.get(i)
                    .map(|v| v.to_string())
                    .or_else(|| variable.default.clone())
            };
            let value =
                value.ok_or_else(|| anyhow!("Missing value for variable '{}'", variable.name))?;
            output.insert(variable.name.clone(), value);
        }
        Ok(output)
    }

    pub fn usage(&self, name: &str) -> String {
        let mut parts = vec![name.to_string()];
        for (i, variable) in self.variables.iter().enumerate() {
            let part = match (
                variable.rest && i == self.variables.len() - 1,
                variable.default.is_some(),
            ) {
                (true, true) => format!("[{}]...", variable.name),
                (true, false) => format!("<{}>...", variable.name),
                (false, true) => format!("[{}]", variable.name),
                (false, false) => format!("<{}>", variable.name),
            };
            parts.push(part);
        }
        parts.join(" ")
    }

    pub fn interpolate_command(command: &str, variables: &IndexMap<String, String>) -> String {
        let mut output = command.to_string();
        for (key, value) in variables {
            output = output.replace(&format!("{{{{{key}}}}}"), value);
        }
        output
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct MacroVariable {
    pub name: String,
    #[serde(default)]
    pub rest: bool,
    pub default: Option<String>,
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
    let ans = Confirm::new(tr(
        "No config file, create a new one?",
        "未找到配置文件，是否创建新配置文件？",
    ))
    .with_default(true)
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
        "# see https://github.com/aslingguang/aichat/blob/main/config.example.yaml\n\n{config_data}"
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
            let role = msg
                .get("role")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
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
