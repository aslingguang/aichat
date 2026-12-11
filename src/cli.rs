use crate::i18n::{is_zh, tr};

use anyhow::{Context, Result};
use clap::{Arg, ArgAction, Command, CommandFactory, FromArgMatches, Parser};
use is_terminal::IsTerminal;
use std::io::{stdin, Read};

#[derive(Parser, Debug)]
#[command(
    author,
    version,
    about,
    long_about = None,
    disable_help_flag = true,
    disable_version_flag = true
)]
pub struct Cli {
    // ---- Model Options ----
    /// Select a LLM model (interactive if omitted)
    #[clap(short, long, value_name = "MODEL")]
    pub model: Option<Option<String>>,
    /// Set and save the default chat model to config.yaml (interactive if omitted)
    #[clap(long, value_name = "MODEL")]
    pub set_default_model: Option<Option<String>>,
    /// Update live models for a provider (interactive multi-select if omitted)
    #[clap(long, value_name = "PROVIDER")]
    pub update_models: Option<Option<String>>,
    /// Update live models for all configured providers
    #[clap(long)]
    pub update_all_models: bool,
    /// Update metadata for a configured model (interactive if omitted)
    #[clap(long, value_name = "MODEL")]
    pub update_model: Option<Option<String>>,
    /// Delete configured model(s) from config.yaml (interactive if omitted)
    #[clap(long, value_name = "MODEL")]
    pub delete_model: Option<Option<String>>,
    /// Sync built-in provider models from remote models.yaml
    #[clap(long)]
    pub sync_models: bool,
    /// List all available chat models
    #[clap(long)]
    pub list_models: bool,

    // ---- Provider Options ----
    /// Add a new API provider and models to config.yaml (interactive if omitted)
    #[clap(long, value_name = "TYPE")]
    pub add_provider: Option<Option<String>>,
    /// Update an existing provider configuration (interactive if omitted)
    #[clap(long, value_name = "PROVIDER")]
    pub update_provider: Option<Option<String>>,
    /// Delete configured provider(s) from config.yaml (interactive if omitted)
    #[clap(long, value_name = "PROVIDER")]
    pub delete_provider: Option<Option<String>>,
    /// List all configured provider names
    #[clap(long)]
    pub list_providers: bool,

    // ---- Session Options ----
    /// Start or join a session (interactive if omitted)
    #[clap(short = 's', long, value_name = "SESSION")]
    pub session: Option<Option<String>>,
    /// Start a temporary session
    #[clap(long, alias = "ts")]
    pub temp_session: bool,
    /// Ensure the session is empty
    #[clap(long)]
    pub empty_session: bool,
    /// Ensure the new conversation is saved to the session
    #[clap(long)]
    pub save_session: bool,
    /// Update a session's name or model (interactive if omitted)
    #[clap(long, value_name = "SESSION")]
    pub update_session: Option<Option<String>>,
    /// Delete saved session(s) (interactive if omitted)
    #[clap(long, value_name = "SESSION")]
    pub delete_session: Option<Option<String>>,
    /// List all sessions
    #[clap(long)]
    pub list_sessions: bool,

    // ---- Role Options ----
    /// Select a role (interactive if omitted)
    #[clap(short, long, value_name = "ROLE")]
    pub role: Option<Option<String>>,
    /// Create a new role (interactive if omitted, or `--add-role <ROLE> <TEXT>`)
    #[clap(long, value_names = ["ROLE", "TEXT"], num_args = 0..=2)]
    pub add_role: Option<Vec<String>>,
    /// Update a role's name or prompt (interactive if omitted)
    #[clap(long, value_name = "ROLE")]
    pub update_role: Option<Option<String>>,
    /// Delete custom role(s) (interactive if omitted)
    #[clap(long, value_name = "ROLE")]
    pub delete_role: Option<Option<String>>,
    /// List all roles
    #[clap(long)]
    pub list_roles: bool,

    // ---- Agent Options ----
    /// Start an agent (interactive if omitted)
    #[clap(short = 'a', long, value_name = "AGENT")]
    pub agent: Option<Option<String>>,
    /// Create a new agent via interactive wizard (interactive if omitted)
    #[clap(long, value_name = "AGENT")]
    pub add_agent: Option<Option<String>>,
    /// Set agent variables
    #[clap(long, value_names = ["NAME", "VALUE"], num_args = 2)]
    pub agent_variable: Vec<String>,
    /// Update an agent's definition (index.yaml) or config.yaml (interactive if omitted)
    #[clap(long, value_name = "AGENT")]
    pub update_agent: Option<Option<String>>,
    /// Update agent configuration file (interactive if omitted)
    #[clap(long, value_name = "AGENT")]
    pub update_agent_config: Option<Option<String>>,
    /// Delete agent definition(s) and optionally their data (interactive if omitted)
    #[clap(long, value_name = "AGENT")]
    pub delete_agent: Option<Option<String>>,
    /// Delete agent data (interactive if omitted)
    #[clap(long, value_name = "AGENT")]
    pub delete_agent_data: Option<Option<String>>,
    /// List all agents
    #[clap(long)]
    pub list_agents: bool,

    // ---- Tool / Function Calling Options ----
    /// Enable tool(s)/aliases for this run (e.g. `all` or `tool1,tool2`; interactive if omitted)
    #[clap(long, alias = "tools", value_name = "TOOLS")]
    pub use_tools: Option<Option<String>>,
    /// Create a tool in functions/tools/: bind an existing CLI (declarative JSON) or scaffold an auto-declared `@tool` script
    #[clap(long, value_name = "TOOL")]
    pub add_tool: Option<Option<String>>,
    /// Edit a tool's script, declarative CLI config, or JSON declaration (interactive if omitted)
    #[clap(long, value_name = "TOOL")]
    pub update_tool: Option<Option<String>>,
    /// Inspect a tool's source, target command/script, and parsed LLM JSON Schema (no files written)
    #[clap(long, value_name = "TOOL")]
    pub inspect_tool: Option<Option<String>>,
    /// Dump the final merged tool declarations JSON array sent to the LLM (supports `--agent` / `--use-tools`)
    #[clap(long)]
    pub dump_tools: bool,
    /// Test a tool locally without calling an LLM
    #[clap(long, value_name = "TOOL")]
    pub test_tool: Option<Option<String>>,
    /// Delete tool(s) and their files (interactive if omitted)
    #[clap(long, value_name = "TOOL")]
    pub delete_tool: Option<Option<String>>,
    /// List all available tools (functions)
    #[clap(long)]
    pub list_tools: bool,

    // ---- RAG Options ----
    /// Start a RAG (interactive if omitted)
    #[clap(long, value_name = "RAG")]
    pub rag: Option<Option<String>>,
    /// Create a new RAG knowledge base via interactive wizard
    #[clap(long, value_name = "RAG")]
    pub add_rag: Option<Option<String>>,
    /// Update a RAG knowledge base (edit docs, reranker, top_k, or rebuild; interactive if omitted)
    #[clap(long, value_name = "RAG")]
    pub update_rag: Option<Option<String>>,
    /// Non-interactively initialize a RAG index from `--file` paths
    #[clap(long)]
    pub init_rag: bool,
    /// Rebuild the RAG to sync document changes
    #[clap(long)]
    pub rebuild_rag: bool,
    /// Delete RAG(s) (interactive if omitted)
    #[clap(long, value_name = "RAG")]
    pub delete_rag: Option<Option<String>>,
    /// List all RAGs
    #[clap(long)]
    pub list_rags: bool,

    // ---- Macro Options ----
    /// Execute a macro (interactive if omitted)
    #[clap(long = "macro", value_name = "MACRO")]
    pub macro_name: Option<Option<String>>,
    /// Create a new macro (interactive if omitted)
    #[clap(long, value_name = "MACRO")]
    pub add_macro: Option<Option<String>>,
    /// Update an existing macro (interactive if omitted)
    #[clap(long, value_name = "MACRO")]
    pub update_macro: Option<Option<String>>,
    /// Delete macro(s) (interactive if omitted)
    #[clap(long, value_name = "MACRO")]
    pub delete_macro: Option<Option<String>>,
    /// List all macros
    #[clap(long)]
    pub list_macros: bool,

    // ---- Language & General Options ----
    /// Interactive config center or `help|preset|save-preset|delete-preset|list|get|set|unset`
    #[clap(long, value_name = "ARGS", num_args = 0..=4)]
    pub config: Option<Vec<String>>,
    /// Built-in zero-doc handbook (optional topic: quickstart, providers, config, repl, rag, agent, macro, tools, workflows, all)
    #[clap(long, value_name = "TOPIC")]
    pub guide: Option<Option<String>>,
    /// Diagnose config.yaml syntax, model connectivity, env overrides & external dependencies
    #[clap(long)]
    pub doctor: bool,
    /// Temporarily set display language (en, zh, auto)
    #[clap(long, value_name = "LANG")]
    pub language: Option<String>,
    /// Set and save default display language (en, zh, auto) to config.yaml
    #[clap(long, value_name = "LANG")]
    pub set_language: Option<Option<String>>,
    /// Generate shell completion script (pwsh, bash, zsh, fish, nu)
    #[clap(long, value_name = "SHELL")]
    pub completions: Option<String>,
    /// Use the system prompt
    #[clap(long)]
    pub prompt: Option<String>,
    /// Include files, directories, or URLs
    #[clap(short = 'f', long, value_name = "FILE")]
    pub file: Vec<String>,
    /// Execute commands in natural language
    #[clap(short = 'e', long)]
    pub execute: bool,
    /// Output code only
    #[clap(short = 'c', long)]
    pub code: bool,
    /// Require valid JSON output (object or array)
    #[clap(long)]
    pub json: bool,
    /// Require JSON output matching a JSON Schema file, inline JSON, or shorthand (`a:str, b:bool`)
    #[clap(long, value_name = "SPEC")]
    pub schema: Option<String>,
    /// Maximum local validation retries for --json / --schema (default: 2)
    #[clap(long, value_name = "N", default_value_t = 2)]
    pub schema_retries: usize,
    /// Turn off stream mode
    #[clap(short = 'S', long)]
    pub no_stream: bool,
    /// Display the message without sending it
    #[clap(long)]
    pub dry_run: bool,
    /// Display information
    #[clap(long)]
    pub info: bool,
    /// Serve the LLM API and WebAPP
    #[clap(long, value_name = "ADDRESS")]
    pub serve: Option<Option<String>>,
    /// Optional Bearer API key required by --serve /v1/* endpoints
    #[clap(long, value_name = "KEY")]
    pub serve_api_key: Option<String>,

    /// Internal interactive fuzzy picker for shell completion
    #[clap(long, hide = true, value_names = ["KIND", "QUERY"], num_args = 1..=2, allow_hyphen_values = true)]
    pub pick: Vec<String>,
    /// Internal progressive multi-level tab completion resolver
    #[clap(long, hide = true, num_args = 1.., allow_hyphen_values = true)]
    pub complete: Vec<String>,
    /// Internal plain completion list resolver
    #[clap(long, hide = true, num_args = 1.., allow_hyphen_values = true)]
    pub complete_list: Vec<String>,

    /// Input text
    #[clap(trailing_var_arg = true)]
    text: Vec<String>,
}

impl Cli {
    pub fn localized_command() -> Command {
        let mut cmd = Self::command()
            .about(tr("All-in-one LLM CLI Tool", "全功能大语言模型命令行工具"))
            .override_usage(tr(
                "aichat-lg [OPTIONS] [TEXT]...",
                "aichat-lg [选项] [输入文本]...",
            ))
            .arg(
                Arg::new("help")
                    .short('h')
                    .long("help")
                    .global(true)
                    .action(ArgAction::Help)
                    .help_heading(tr("General Options", "通用选项"))
                    .help(tr("Print help", "显示帮助信息")),
            )
            .arg(
                Arg::new("version")
                    .short('V')
                    .long("version")
                    .action(ArgAction::Version)
                    .help_heading(tr("General Options", "通用选项"))
                    .help(tr("Print version", "显示版本信息")),
            );
        if is_zh() {
            cmd =
                cmd.help_template("{about-with-newline}\n用法：{usage}\n\n{all-args}{after-help}");
        }

        let model_h = ("Model Options", "模型选项");
        let provider_h = ("Provider Options", "供应商选项");
        let session_h = ("Session Options", "会话选项");
        let role_h = ("Role Options", "角色选项");
        let agent_h = ("Agent Options", "智能体选项");
        let tool_h = ("Tool Options", "工具调用选项");
        let rag_h = ("RAG Options", "RAG 知识库选项");
        let macro_h = ("Macro Options", "宏选项");
        let general_h = ("General Options", "通用选项");

        let help_map: &[(&str, (&str, &str), &str, &str)] = &[
            // Model
            (
                "model",
                model_h,
                "Select a LLM model (interactive if omitted)",
                "指定本次使用的 LLM 模型，未指定则进入交互选择",
            ),
            (
                "set_default_model",
                model_h,
                "Set and save default chat model to config.yaml (interactive if omitted)",
                "设置默认对话模型并保存到 config.yaml，未指定则交互选择",
            ),
            (
                "update_models",
                model_h,
                "Update live models for a provider (multi-select providers if omitted)",
                "更新指定供应商的可用模型，未指定则交互勾选要更新的供应商",
            ),
            (
                "update_all_models",
                model_h,
                "Update live models for all configured providers",
                "拉取并更新所有已配置供应商的可用模型（默认全选，可取消勾选）",
            ),
            (
                "update_model",
                model_h,
                "Update metadata for a configured model (interactive if omitted)",
                "编辑指定模型的上下文长度、视觉、工具调用等元数据，未指定则交互选择",
            ),
            (
                "delete_model",
                model_h,
                "Delete configured model(s) from config.yaml (interactive if omitted)",
                "删除指定模型，未指定则进入交互多选删除",
            ),
            (
                "sync_models",
                model_h,
                "Sync built-in provider models from remote models.yaml",
                "从远端 models.yaml 同步内置服务商模型元数据",
            ),
            (
                "list_models",
                model_h,
                "List all available chat models",
                "列出所有可用的对话模型",
            ),
            // Provider
            (
                "add_provider",
                provider_h,
                "Add a new API provider and models (interactive if omitted)",
                "添加新的模型供应商与模型，未指定类型则交互选择",
            ),
            (
                "update_provider",
                provider_h,
                "Update a provider's name, api_base, api_key, or models (interactive if omitted)",
                "更新供应商名称、API 地址/密钥及模型（直接回车保留原值），未指定则交互选择",
            ),
            (
                "delete_provider",
                provider_h,
                "Delete configured provider(s) from config.yaml (interactive if omitted)",
                "删除指定模型供应商及其模型，未指定则交互选择",
            ),
            (
                "list_providers",
                provider_h,
                "List all configured provider names",
                "列出所有已配置的模型供应商",
            ),
            // Session
            (
                "session",
                session_h,
                "Start or join a session (interactive if omitted; creates new if none exist)",
                "开启或加入会话，未指定则交互选择（无历史会话时引导新建）",
            ),
            (
                "temp_session",
                session_h,
                "Start a temporary session (alias: --ts)",
                "开启临时会话（别名：--ts）",
            ),
            (
                "empty_session",
                session_h,
                "Ensure the session is empty",
                "确保会话为空",
            ),
            (
                "save_session",
                session_h,
                "Ensure the new conversation is saved to the session",
                "确保本次新对话保存到会话",
            ),
            (
                "update_session",
                session_h,
                "Update a session's name or model (interactive if omitted)",
                "更新指定会话的名称或模型，未指定则交互选择",
            ),
            (
                "delete_session",
                session_h,
                "Delete saved session(s) (interactive if omitted)",
                "删除会话，未指定则交互多选删除",
            ),
            (
                "list_sessions",
                session_h,
                "List all sessions",
                "列出所有会话",
            ),
            // Role
            (
                "role",
                role_h,
                "Select a role (interactive if omitted)",
                "选择指定角色，未指定则交互选择",
            ),
            (
                "add_role",
                role_h,
                "Create a new role (interactive if omitted, or `--add-role <ROLE> <TEXT>`)",
                "创建新角色（未指定参数则进入交互式向导，或 `--add-role <角色名> <提示词>`）",
            ),
            (
                "update_role",
                role_h,
                "Update a role's name or prompt (interactive if omitted)",
                "更新指定角色名及提示词内容，未指定则交互选择",
            ),
            (
                "delete_role",
                role_h,
                "Delete custom role(s) (interactive if omitted)",
                "删除指定自定义角色，未指定则交互多选删除",
            ),
            (
                "list_roles",
                role_h,
                "List all roles",
                "列出所有角色",
            ),
            // Agent
            (
                "agent",
                agent_h,
                "Start an agent (interactive if omitted; guides creation if none exist)",
                "启动智能体 (Agent)，未指定则交互选择（暂无时引导新建）",
            ),
            (
                "add_agent",
                agent_h,
                "Create a new agent via interactive wizard (name, instructions, starters, docs)",
                "向导式创建新智能体（配置名称、提示词、开场白、变量与关联文档）",
            ),
            (
                "agent_variable",
                agent_h,
                "Set agent variables",
                "设置智能体变量",
            ),
            (
                "update_agent",
                agent_h,
                "Update an agent's definition (index.yaml) or runtime config.yaml (interactive if omitted)",
                "编辑智能体定义 (index.yaml) 或运行配置 (config.yaml)，未指定则交互选择",
            ),
            (
                "update_agent_config",
                agent_h,
                "Update an agent's config.yaml (interactive if omitted)",
                "交互式编辑智能体独立配置文件 (config.yaml)，未指定则交互选择",
            ),
            (
                "delete_agent",
                agent_h,
                "Delete agent definition(s) (and optionally their data; interactive if omitted)",
                "删除智能体定义（并可选清理其数据），未指定则交互选择",
            ),
            (
                "delete_agent_data",
                agent_h,
                "Delete agent runtime data only (sessions/RAG/config; interactive if omitted)",
                "仅删除智能体运行数据（会话/RAG/配置），未指定则交互选择",
            ),
            (
                "list_agents",
                agent_h,
                "List all agents",
                "列出所有智能体",
            ),
            // Tool / Function Calling
            (
                "use_tools",
                tool_h,
                "Enable tool(s) or aliases for this run (e.g. `all` or `tool1,tool2`; interactive if omitted; alias: --tools)",
                "本次对话启用指定工具或别名（如 `all`、`tool1,tool2`；省略则交互勾选，别名：--tools）",
            ),
            (
                "add_tool",
                tool_h,
                "Create a tool in functions/tools/: bind existing CLI (declarative JSON) or create `@tool` script",
                "在 functions/tools/ 创建工具：绑定现成命令（声明式直调 JSON）或新建带 `@tool` 头的单文件脚本",
            ),
            (
                "update_tool",
                tool_h,
                "Edit a tool's script, declarative CLI config, or JSON declaration (interactive if omitted)",
                "编辑工具脚本、声明式直调配置或 JSON 声明，未指定则交互选择",
            ),
            (
                "inspect_tool",
                tool_h,
                "Inspect a tool's source, target, and exact JSON Schema sent to the LLM (interactive if omitted)",
                "查看工具来源、执行目标及最终发给大模型的纯 JSON Schema（不写文件），未指定则交互选择",
            ),
            (
                "dump_tools",
                tool_h,
                "Print the final merged LLM tool declarations JSON array (supports `--agent` / `--use-tools`)",
                "打印最终合并后发给大模型的工具声明 JSON 数组（支持叠加 `--agent` / `--use-tools`）",
            ),
            (
                "test_tool",
                tool_h,
                "Run and test a tool locally (0 tokens)",
                "本地直接测试运行工具（不消耗 Token）",
            ),
            (
                "delete_tool",
                tool_h,
                "Delete tool(s) and their files (interactive if omitted)",
                "删除工具及其文件，未指定则交互选择",
            ),
            (
                "list_tools",
                tool_h,
                "List all available tools",
                "列出所有可用工具名称",
            ),
            // RAG
            (
                "rag",
                rag_h,
                "Start a RAG (interactive picker / quick-create if omitted)",
                "启用 RAG 知识库，未指定则交互选择或引导新建",
            ),
            (
                "add_rag",
                rag_h,
                "Create a new RAG knowledge base via interactive wizard",
                "向导式创建新的 RAG 知识库（选嵌入/重排模型、分块与文档）",
            ),
            (
                "update_rag",
                rag_h,
                "Update a RAG knowledge base (edit docs, reranker, top_k, or rebuild; interactive if omitted)",
                "更新指定 RAG 知识库（增删文档、切换重排模型、改 top_k 或重建索引），未指定则交互选择",
            ),
            (
                "init_rag",
                rag_h,
                "Non-interactively initialize the RAG specified by --rag using --file paths",
                "非交互模式初始化 --rag 指定的知识库（配合 --file 指定文档路径）",
            ),
            (
                "rebuild_rag",
                rag_h,
                "Rebuild the RAG to sync document changes",
                "重建 RAG 索引以同步文档变更",
            ),
            (
                "delete_rag",
                rag_h,
                "Delete RAG(s) (interactive if omitted)",
                "删除指定 RAG 知识库，未指定则交互选择",
            ),
            (
                "list_rags",
                rag_h,
                "List all RAGs",
                "列出所有 RAG 知识库",
            ),
            // Macro
            (
                "macro_name",
                macro_h,
                "Execute a macro (interactive if omitted)",
                "执行宏命令，未指定则交互选择",
            ),
            (
                "add_macro",
                macro_h,
                "Create a new macro (interactive if omitted)",
                "创建新宏命令（交互向导或外部编辑器），未指定名称则交互输入",
            ),
            (
                "update_macro",
                macro_h,
                "Update an existing macro (interactive if omitted)",
                "更新已有宏名称或内容，未指定则交互选择",
            ),
            (
                "delete_macro",
                macro_h,
                "Delete macro(s) (interactive if omitted)",
                "删除指定宏，未指定则交互选择",
            ),
            (
                "list_macros",
                macro_h,
                "List all macros",
                "列出所有宏",
            ),
            // General
            (
                "config",
                general_h,
                "Open interactive config center or run `help|preset|save-preset|delete-preset|list|get|set|unset`",
                "打开交互式配置中心，或运行 `help|preset|save-preset|delete-preset|list|get|set|unset`",
            ),
            (
                "guide",
                general_h,
                "Show built-in quick guide (topics: quickstart, providers, config, repl, rag, agent, macro, tools, workflows, all)",
                "查看内置免查文档速查指南（主题：quickstart、providers、config、repl、rag、agent、macro、tools、workflows、all）",
            ),
            (
                "doctor",
                general_h,
                "Diagnose config.yaml syntax, default model connectivity, env overrides & external tools",
                "一键诊断 config.yaml 语法、默认模型连通性、环境变量覆盖与外部依赖",
            ),
            (
                "language",
                general_h,
                "Temporarily set display language (en, zh, auto)",
                "临时指定界面显示语言（en、zh、auto）",
            ),
            (
                "set_language",
                general_h,
                "Set and save default display language (en, zh, auto) to config.yaml",
                "设置并将默认显示语言（en、zh、auto）保存到 config.yaml",
            ),
            (
                "completions",
                general_h,
                "Generate shell completion script (pwsh, bash, zsh, fish, nu)",
                "生成 Shell 自动补全脚本（pwsh、bash、zsh、fish、nu）",
            ),
            (
                "prompt",
                general_h,
                "Use the system prompt",
                "指定临时系统提示词",
            ),
            (
                "file",
                general_h,
                "Include files, directories, or URLs",
                "附加文件、目录或 URL 作为输入",
            ),
            (
                "execute",
                general_h,
                "Execute commands in natural language",
                "用自然语言生成并执行终端命令",
            ),
            (
                "code",
                general_h,
                "Output code only",
                "仅输出代码块内容",
            ),
            (
                "json",
                general_h,
                "Require valid JSON output (object or array); forces non-streaming stdout",
                "强制输出合法 JSON（对象或数组），自动关闭流式并保证 stdout 纯净",
            ),
            (
                "schema",
                general_h,
                "Require JSON matching a JSON Schema file, inline JSON, or shorthand (`a:str, b:bool`)",
                "按 JSON Schema 文件、内联 JSON 或速记语法（如 `a:str, b:bool`）约束并校验输出",
            ),
            (
                "schema_retries",
                general_h,
                "Max self-correction retries when --json / --schema validation fails (default: 2)",
                "--json / --schema 本地校验失败时的最大自纠重试次数（默认 2）",
            ),
            (
                "no_stream",
                general_h,
                "Turn off stream mode",
                "关闭流式输出模式",
            ),
            (
                "dry_run",
                general_h,
                "Display the message without sending it",
                "仅预览请求消息内容而不实际发送",
            ),
            (
                "info",
                general_h,
                "Display information",
                "显示当前配置或对象信息",
            ),
            (
                "serve",
                general_h,
                "Serve the LLM API and WebAPP",
                "启动兼容 LLM API 服务与 Web 界面",
            ),
            (
                "serve_api_key",
                general_h,
                "Bearer API key required for --serve /v1/* endpoints (or AICHAT_LG_SERVE_API_KEY)",
                "为 --serve 的 /v1/* 接口启用 Bearer API Key 鉴权（也可设 AICHAT_LG_SERVE_API_KEY）",
            ),
            ("text", general_h, "Input text", "输入文本内容"),
        ];

        for &(id, (h_en, h_zh), en, zh) in help_map {
            cmd = cmd.mut_arg(id, |arg| arg.help(tr(en, zh)).help_heading(tr(h_en, h_zh)));
        }

        cmd
    }

    pub fn parse_localized() -> Self {
        let matches = Self::localized_command().get_matches();
        Self::from_arg_matches(&matches).unwrap_or_else(|err| err.exit())
    }

    pub fn text(&self) -> Result<Option<String>> {
        let mut stdin_text = String::new();
        if !stdin().is_terminal() {
            let _ = stdin()
                .read_to_string(&mut stdin_text)
                .context("Invalid stdin pipe")?;
        };
        match self.text.is_empty() {
            true => {
                if stdin_text.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(stdin_text))
                }
            }
            false => {
                if self.macro_name.is_some() {
                    let text = self
                        .text
                        .iter()
                        .map(|v| shell_words::quote(v))
                        .collect::<Vec<_>>()
                        .join(" ");
                    if stdin_text.is_empty() {
                        Ok(Some(text))
                    } else {
                        Ok(Some(format!("{text} -- {stdin_text}")))
                    }
                } else {
                    let text = self.text.join(" ");
                    if stdin_text.is_empty() {
                        Ok(Some(text))
                    } else {
                        Ok(Some(format!("{text}\n{stdin_text}")))
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{current_lang, set_lang, Lang};

    #[test]
    fn test_cli_grouped_help_and_unified_flags() {
        let prev = current_lang();

        set_lang(Lang::En);
        let help_en = Cli::localized_command().render_help().to_string();
        assert!(help_en.contains("Model Options"));
        assert!(help_en.contains("Provider Options"));
        assert!(help_en.contains("Session Options"));
        assert!(help_en.contains("Role Options"));
        assert!(help_en.contains("--update-all-models"));
        assert!(help_en.contains("--delete-model"));
        assert!(help_en.contains("--update-provider"));
        assert!(help_en.contains("--delete-provider"));
        assert!(help_en.contains("--temp-session"));
        assert!(help_en.contains("--add-role"));
        assert!(!help_en.contains("--select-session"));
        assert!(!help_en.contains("--select-model"));

        set_lang(Lang::Zh);
        let help_zh = Cli::localized_command().render_help().to_string();
        assert!(help_zh.contains("模型选项"));
        assert!(help_zh.contains("供应商选项"));
        assert!(help_zh.contains("会话选项"));
        assert!(help_zh.contains("角色选项"));

        let matches = Cli::localized_command()
            .try_get_matches_from([
                "aichat-lg",
                "--model",
                "--session",
                "--ts",
                "--role",
                "--update-models",
                "lmstudio",
                "--update-all-models",
                "--add-role",
                "translator",
                "Translate into Chinese",
            ])
            .unwrap();
        let cli = Cli::from_arg_matches(&matches).unwrap();
        assert_eq!(cli.model, Some(None));
        assert_eq!(cli.session, Some(None));
        assert!(cli.temp_session);
        assert_eq!(cli.role, Some(None));
        assert_eq!(cli.update_models, Some(Some("lmstudio".to_string())));
        assert!(cli.update_all_models);
        assert_eq!(
            cli.add_role,
            Some(vec![
                "translator".to_string(),
                "Translate into Chinese".to_string()
            ])
        );

        let cfg_matches = Cli::localized_command()
            .try_get_matches_from(["aichat-lg", "--config", "set", "theme", "dark"])
            .unwrap();
        let cfg_cli = Cli::from_arg_matches(&cfg_matches).unwrap();
        assert_eq!(
            cfg_cli.config,
            Some(vec!["set".into(), "theme".into(), "dark".into()])
        );

        let empty_cfg = Cli::from_arg_matches(
            &Cli::localized_command()
                .try_get_matches_from(["aichat-lg", "--config"])
                .unwrap(),
        )
        .unwrap();
        assert_eq!(empty_cfg.config, Some(vec![]));

        let role_interactive = Cli::from_arg_matches(
            &Cli::localized_command()
                .try_get_matches_from(["aichat-lg", "--add-role"])
                .unwrap(),
        )
        .unwrap();
        assert_eq!(role_interactive.add_role, Some(vec![]));

        let guide_cli = Cli::from_arg_matches(
            &Cli::localized_command()
                .try_get_matches_from(["aichat-lg", "--guide", "config"])
                .unwrap(),
        )
        .unwrap();
        assert_eq!(guide_cli.guide, Some(Some("config".to_string())));

        let cfg_help = Cli::from_arg_matches(
            &Cli::localized_command()
                .try_get_matches_from(["aichat-lg", "--config", "help", "temperature"])
                .unwrap(),
        )
        .unwrap();
        assert_eq!(
            cfg_help.config,
            Some(vec!["help".into(), "temperature".into()])
        );

        let doctor_cli = Cli::from_arg_matches(
            &Cli::localized_command()
                .try_get_matches_from(["aichat-lg", "--doctor"])
                .unwrap(),
        )
        .unwrap();
        assert!(doctor_cli.doctor);

        let comp_cli = Cli::from_arg_matches(
            &Cli::localized_command()
                .try_get_matches_from(["aichat-lg", "--complete", "", "--config", "help"])
                .unwrap(),
        )
        .unwrap();
        assert_eq!(comp_cli.complete, vec!["", "--config", "help"]);

        let schema_cli = Cli::from_arg_matches(
            &Cli::localized_command()
                .try_get_matches_from([
                    "aichat-lg",
                    "--schema",
                    "ok:bool, summary:str",
                    "--schema-retries",
                    "3",
                    "check diff",
                ])
                .unwrap(),
        )
        .unwrap();
        assert_eq!(schema_cli.schema.as_deref(), Some("ok:bool, summary:str"));
        assert_eq!(schema_cli.schema_retries, 3);
        assert!(!schema_cli.json);

        let json_cli = Cli::from_arg_matches(
            &Cli::localized_command()
                .try_get_matches_from(["aichat-lg", "--json", "hello"])
                .unwrap(),
        )
        .unwrap();
        assert!(json_cli.json);
        assert_eq!(json_cli.schema_retries, 2);

        set_lang(prev);
    }

    #[test]
    fn test_completion_scripts_cover_all_cli_flags() {
        let scripts: &[(&str, &str)] = &[
            ("pwsh", include_str!("../scripts/completions/aichat-lg.ps1")),
            (
                "bash",
                include_str!("../scripts/completions/aichat-lg.bash"),
            ),
            ("zsh", include_str!("../scripts/completions/aichat-lg.zsh")),
            (
                "fish",
                include_str!("../scripts/completions/aichat-lg.fish"),
            ),
            ("nu", include_str!("../scripts/completions/aichat-lg.nu")),
        ];
        let cmd = Cli::localized_command();
        for arg in cmd.get_arguments() {
            if arg.is_hide_set() {
                continue;
            }
            if let Some(long_name) = arg.get_long() {
                let needle = format!("--{long_name}");
                for (shell, content) in scripts {
                    let found = if *shell == "fish" {
                        content.contains(&format!("-l {long_name}"))
                    } else {
                        content.contains(&needle)
                    };
                    assert!(
                        found,
                        "Completion script '{shell}' is missing CLI flag '{needle}'"
                    );
                }
            }
        }
    }
}
