use crate::i18n::tr;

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
    /// Select a LLM model
    #[clap(short, long)]
    pub model: Option<String>,
    /// Use the system prompt
    #[clap(long)]
    pub prompt: Option<String>,
    /// Select a role
    #[clap(short, long)]
    pub role: Option<String>,
    /// Start or join a session
    #[clap(short = 's', long)]
    pub session: Option<Option<String>>,
    /// Ensure the session is empty
    #[clap(long)]
    pub empty_session: bool,
    /// Ensure the new conversation is saved to the session
    #[clap(long)]
    pub save_session: bool,
    /// Start a agent
    #[clap(short = 'a', long)]
    pub agent: Option<String>,
    /// Set agent variables
    #[clap(long, value_names = ["NAME", "VALUE"], num_args = 2)]
    pub agent_variable: Vec<String>,
    /// Start a RAG
    #[clap(long)]
    pub rag: Option<String>,
    /// Rebuild the RAG to sync document changes
    #[clap(long)]
    pub rebuild_rag: bool,
    /// Execute a macro
    #[clap(long = "macro", value_name = "MACRO")]
    pub macro_name: Option<String>,
    /// Serve the LLM API and WebAPP
    #[clap(long, value_name = "ADDRESS")]
    pub serve: Option<Option<String>>,
    /// Execute commands in natural language
    #[clap(short = 'e', long)]
    pub execute: bool,
    /// Output code only
    #[clap(short = 'c', long)]
    pub code: bool,
    /// Include files, directories, or URLs
    #[clap(short = 'f', long, value_name = "FILE")]
    pub file: Vec<String>,
    /// Turn off stream mode
    #[clap(short = 'S', long)]
    pub no_stream: bool,
    /// Display the message without sending it
    #[clap(long)]
    pub dry_run: bool,
    /// Display information
    #[clap(long)]
    pub info: bool,
    /// Sync models updates
    #[clap(long)]
    pub sync_models: bool,
    /// Update available models from configured APIs into config.yaml
    #[clap(long, value_name = "CLIENT")]
    pub update_models: Option<Option<String>>,
    /// Sync all fetched models without interactive selection (with --update-models)
    #[clap(long)]
    pub all: bool,
    /// Set and save the default chat model to config.yaml
    #[clap(long, value_name = "MODEL")]
    pub set_default_model: Option<Option<String>>,
    /// Temporarily set display language (en, zh, auto)
    #[clap(long, value_name = "LANG")]
    pub language: Option<String>,
    /// Set and save default display language (en, zh, auto) to config.yaml
    #[clap(long, value_name = "LANG")]
    pub set_language: Option<Option<String>>,
    /// List all available chat models
    #[clap(long)]
    pub list_models: bool,
    /// List all roles
    #[clap(long)]
    pub list_roles: bool,
    /// List all sessions
    #[clap(long)]
    pub list_sessions: bool,
    /// List all agents
    #[clap(long)]
    pub list_agents: bool,
    /// List all RAGs
    #[clap(long)]
    pub list_rags: bool,
    /// List all macros
    #[clap(long)]
    pub list_macros: bool,
    /// Input text
    #[clap(trailing_var_arg = true)]
    text: Vec<String>,
}

impl Cli {
    pub fn localized_command() -> Command {
        let mut cmd = Self::command()
            .about(tr(
                "All-in-one LLM CLI Tool",
                "全功能大语言模型命令行工具",
            ))
            .arg(
                Arg::new("help")
                    .short('h')
                    .long("help")
                    .global(true)
                    .action(ArgAction::Help)
                    .help(tr("Print help", "显示帮助信息")),
            )
            .arg(
                Arg::new("version")
                    .short('V')
                    .long("version")
                    .action(ArgAction::Version)
                    .help(tr("Print version", "显示版本信息")),
            );

        let help_map: &[(&str, &str, &str)] = &[
            ("model", "Select a LLM model", "指定本次使用的 LLM 模型"),
            ("prompt", "Use the system prompt", "指定临时系统提示词"),
            ("role", "Select a role", "选择一个角色"),
            ("session", "Start or join a session", "开启或加入会话"),
            ("empty_session", "Ensure the session is empty", "确保会话为空"),
            (
                "save_session",
                "Ensure the new conversation is saved to the session",
                "确保本次新对话保存到会话",
            ),
            ("agent", "Start an agent", "启动智能体 (Agent)"),
            (
                "agent_variable",
                "Set agent variables",
                "设置智能体变量",
            ),
            ("rag", "Start a RAG", "启用 RAG 知识库"),
            (
                "rebuild_rag",
                "Rebuild the RAG to sync document changes",
                "重建 RAG 索引以同步文档变更",
            ),
            ("macro_name", "Execute a macro", "执行宏命令"),
            (
                "serve",
                "Serve the LLM API and WebAPP",
                "启动兼容 LLM API 服务与 Web 界面",
            ),
            (
                "execute",
                "Execute commands in natural language",
                "用自然语言生成并执行终端命令",
            ),
            ("code", "Output code only", "仅输出代码块内容"),
            (
                "file",
                "Include files, directories, or URLs",
                "附加文件、目录或 URL 作为输入",
            ),
            ("no_stream", "Turn off stream mode", "关闭流式输出模式"),
            (
                "dry_run",
                "Display the message without sending it",
                "仅预览请求消息内容而不实际发送",
            ),
            ("info", "Display information", "显示当前配置或对象信息"),
            (
                "sync_models",
                "Sync built-in provider models from remote models.yaml",
                "从远端 models.yaml 同步内置服务商模型元数据",
            ),
            (
                "update_models",
                "Fetch and update live models from configured APIs into config.yaml",
                "从已配置的 API 拉取实时可用模型并更新到 config.yaml",
            ),
            (
                "all",
                "Sync all fetched models without interactive selection (with --update-models)",
                "配合 --update-models 使用，跳过交互勾选直接同步全部模型",
            ),
            (
                "set_default_model",
                "Set and save the default chat model to config.yaml",
                "设置并将默认对话模型保存到 config.yaml",
            ),
            (
                "language",
                "Temporarily set display language (en, zh, auto)",
                "临时指定界面显示语言（en、zh、auto）",
            ),
            (
                "set_language",
                "Set and save default display language (en, zh, auto) to config.yaml",
                "设置并将默认显示语言（en、zh、auto）保存到 config.yaml",
            ),
            (
                "list_models",
                "List all available chat models",
                "列出所有可用的对话模型",
            ),
            ("list_roles", "List all roles", "列出所有角色"),
            ("list_sessions", "List all sessions", "列出所有会话"),
            ("list_agents", "List all agents", "列出所有智能体"),
            ("list_rags", "List all RAGs", "列出所有 RAG 知识库"),
            ("list_macros", "List all macros", "列出所有宏"),
            ("text", "Input text", "输入文本内容"),
        ];

        for &(id, en, zh) in help_map {
            cmd = cmd.mut_arg(id, |arg| arg.help(tr(en, zh)));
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
    fn test_cli_localization_and_flags() {
        let prev = current_lang();

        set_lang(Lang::En);
        let help_en = Cli::localized_command().render_help().to_string();
        assert!(help_en.contains("--update-models"));
        assert!(help_en.contains("--all"));
        assert!(help_en.contains("--set-default-model"));
        assert!(help_en.contains("--language"));
        assert!(help_en.contains("--set-language"));

        set_lang(Lang::Zh);
        let help_zh = Cli::localized_command().render_help().to_string();
        assert!(help_zh.contains("拉取实时可用模型"));
        assert!(help_zh.contains("设置并将默认对话模型保存到"));
        assert!(help_zh.contains("设置并将默认显示语言"));

        let matches = Cli::localized_command()
            .try_get_matches_from([
                "aichat",
                "--update-models",
                "lmstudio",
                "--all",
                "--set-default-model",
                "lmstudio:qwen2.5",
                "--language",
                "zh",
            ])
            .unwrap();
        let cli = Cli::from_arg_matches(&matches).unwrap();
        assert_eq!(cli.update_models, Some(Some("lmstudio".to_string())));
        assert!(cli.all);
        assert_eq!(
            cli.set_default_model,
            Some(Some("lmstudio:qwen2.5".to_string()))
        );
        assert_eq!(cli.language, Some("zh".to_string()));

        let matches_bare = Cli::localized_command()
            .try_get_matches_from(["aichat", "--update-models", "--all"])
            .unwrap();
        let cli_bare = Cli::from_arg_matches(&matches_bare).unwrap();
        assert_eq!(cli_bare.update_models, Some(None));
        assert!(cli_bare.all);

        set_lang(prev);
    }
}
