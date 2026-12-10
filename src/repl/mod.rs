mod completer;
mod highlighter;
mod prompt;

use self::completer::ReplCompleter;
use self::highlighter::ReplHighlighter;
use self::prompt::ReplPrompt;

use crate::client::{call_chat_completions, call_chat_completions_streaming};
use crate::config::{
    macro_execute, AgentVariables, AssertState, Config, GlobalConfig, Input, LastMessage,
    StateFlags, PICK_ACTION_NEW, PICK_ACTION_TEMP,
};
use crate::i18n::tr;
use crate::picker::{run_picker, PickerItem, PickerOptions};
use crate::render::render_error;
use crate::utils::{
    abortable_run_with_spinner, create_abort_signal, dimmed_text, parse_editor_command, set_text,
    spawn_spinner, temp_file, warning_text, AbortSignal, TempFileGuard,
};

use anyhow::{bail, Context, Result};
use crossterm::cursor::SetCursorStyle;
use fancy_regex::Regex;
use reedline::CursorConfig;
use reedline::{
    default_emacs_keybindings, default_vi_insert_keybindings, default_vi_normal_keybindings,
    ColumnarMenu, EditCommand, EditMode, Emacs, KeyCode, KeyModifiers, Keybindings, Reedline,
    ReedlineEvent, ReedlineMenu, ValidationResult, Validator, Vi,
};
use reedline::{MenuBuilder, Signal};
use std::sync::LazyLock;
use std::{env, process};

const MENU_NAME: &str = "completion_menu";

static REPL_COMMANDS: LazyLock<[ReplCommand; 45]> = LazyLock::new(|| {
    [
        ReplCommand::new(".help", "Show this help guide", "显示此帮助指南", AssertState::pass()),
        ReplCommand::new(
            ".guide",
            "Show built-in quick guide & recommendations",
            "查看内置免查文档速查指南与推荐配置",
            AssertState::pass(),
        ),
        ReplCommand::new(".info", "Show system info", "显示系统与配置信息", AssertState::pass()),
        ReplCommand::new(
            ".config",
            "Open interactive config center or help/preset/save-preset/delete-preset/list/get/set/unset",
            "打开交互式配置中心或执行 help/preset/save-preset/delete-preset/list/get/set/unset",
            AssertState::pass(),
        ),
        ReplCommand::new(
            ".edit config",
            "Modify configuration file",
            "编辑配置文件",
            AssertState::False(StateFlags::AGENT),
        ),
        ReplCommand::new(".model", "Switch LLM model", "切换当前 LLM 模型", AssertState::pass()),
        ReplCommand::new(
            ".prompt",
            "Set a temporary role using a prompt",
            "使用提示词设置临时角色",
            AssertState::False(StateFlags::SESSION | StateFlags::AGENT),
        ),
        ReplCommand::new(
            ".role",
            "Create or switch to a role",
            "创建或切换到指定角色",
            AssertState::False(StateFlags::SESSION | StateFlags::AGENT),
        ),
        ReplCommand::new(
            ".info role",
            "Show role info",
            "显示当前角色信息",
            AssertState::True(StateFlags::ROLE),
        ),
        ReplCommand::new(
            ".edit role",
            "Modify current role",
            "修改当前角色",
            AssertState::TrueFalse(StateFlags::ROLE, StateFlags::SESSION),
        ),
        ReplCommand::new(
            ".save role",
            "Save current role to file",
            "保存当前角色到文件",
            AssertState::TrueFalse(
                StateFlags::ROLE,
                StateFlags::SESSION_EMPTY | StateFlags::SESSION,
            ),
        ),
        ReplCommand::new(
            ".exit role",
            "Exit active role",
            "退出当前角色",
            AssertState::TrueFalse(StateFlags::ROLE, StateFlags::SESSION),
        ),
        ReplCommand::new(
            ".session",
            "Start or switch to a session",
            "开启或切换到会话",
            AssertState::False(StateFlags::SESSION_EMPTY | StateFlags::SESSION),
        ),
        ReplCommand::new(
            ".empty session",
            "Clear session messages",
            "清空当前会话消息",
            AssertState::True(StateFlags::SESSION),
        ),
        ReplCommand::new(
            ".compress session",
            "Compress session messages",
            "压缩当前会话消息",
            AssertState::True(StateFlags::SESSION),
        ),
        ReplCommand::new(
            ".info session",
            "Show session info",
            "显示当前会话信息",
            AssertState::True(StateFlags::SESSION_EMPTY | StateFlags::SESSION),
        ),
        ReplCommand::new(
            ".edit session",
            "Modify current session",
            "编辑当前会话",
            AssertState::True(StateFlags::SESSION_EMPTY | StateFlags::SESSION),
        ),
        ReplCommand::new(
            ".save session",
            "Save current session to file",
            "保存当前会话到文件",
            AssertState::True(StateFlags::SESSION_EMPTY | StateFlags::SESSION),
        ),
        ReplCommand::new(
            ".exit session",
            "Exit active session",
            "退出当前会话",
            AssertState::True(StateFlags::SESSION_EMPTY | StateFlags::SESSION),
        ),
        ReplCommand::new(".agent", "Use an agent", "启用智能体 (Agent)", AssertState::bare()),
        ReplCommand::new(
            ".starter",
            "Use a conversation starter",
            "使用预设对话开场白",
            AssertState::True(StateFlags::AGENT),
        ),
        ReplCommand::new(
            ".edit agent",
            "Modify agent definition (index.yaml)",
            "修改智能体定义文件 (index.yaml)",
            AssertState::True(StateFlags::AGENT),
        ),
        ReplCommand::new(
            ".edit agent-config",
            "Modify agent configuration file",
            "修改智能体配置文件",
            AssertState::True(StateFlags::AGENT),
        ),
        ReplCommand::new(
            ".info agent",
            "Show agent info",
            "显示当前智能体信息",
            AssertState::True(StateFlags::AGENT),
        ),
        ReplCommand::new(
            ".exit agent",
            "Leave agent",
            "退出当前智能体",
            AssertState::True(StateFlags::AGENT),
        ),
        ReplCommand::new(
            ".rag",
            "Initialize or access RAG",
            "初始化或进入 RAG 知识库",
            AssertState::False(StateFlags::AGENT),
        ),
        ReplCommand::new(
            ".edit rag-docs",
            "Add or remove documents from an existing RAG",
            "增删当前 RAG 中的文档",
            AssertState::TrueFalse(StateFlags::RAG, StateFlags::AGENT),
        ),
        ReplCommand::new(
            ".rebuild rag",
            "Rebuild RAG for document changes",
            "重建 RAG 索引以同步文档变更",
            AssertState::True(StateFlags::RAG),
        ),
        ReplCommand::new(
            ".sources rag",
            "Show citation sources used in last query",
            "显示上次查询引用的来源",
            AssertState::True(StateFlags::RAG),
        ),
        ReplCommand::new(
            ".info rag",
            "Show RAG info",
            "显示当前 RAG 信息",
            AssertState::True(StateFlags::RAG),
        ),
        ReplCommand::new(
            ".exit rag",
            "Leave RAG",
            "退出当前 RAG",
            AssertState::TrueFalse(StateFlags::RAG, StateFlags::AGENT),
        ),
        ReplCommand::new(".macro", "Execute a macro", "执行宏命令", AssertState::pass()),
        ReplCommand::new(
            ".info macro",
            "Inspect a saved macro's usage & steps",
            "查看指定宏的参数用法与执行步骤",
            AssertState::pass(),
        ),
        ReplCommand::new(
            ".tools",
            "Inspect, create, edit, test, or toggle AI tools (function calling)",
            "查看、创建骨架、编辑、测试或勾选启用 AI 工具（函数调用）",
            AssertState::pass(),
        ),
        ReplCommand::new(
            ".info tools",
            "Show declared tools & function calling status",
            "显示工具调用状态、目录路径与已声明工具清单",
            AssertState::pass(),
        ),
        ReplCommand::new(
            ".file",
            "Include files, directories, URLs or commands",
            "附加文件、目录、URL 或命令输出",
            AssertState::pass(),
        ),
        ReplCommand::new(
            ".continue",
            "Continue previous response",
            "继续生成上一条回复",
            AssertState::pass(),
        ),
        ReplCommand::new(
            ".retry",
            "Retry last response",
            "重新生成上一条回复",
            AssertState::pass(),
        ),
        ReplCommand::new(
            ".undo",
            "Undo last turn and edit its prompt",
            "撤销上一轮对话并将问题填回编辑框",
            AssertState::pass(),
        ),
        ReplCommand::new(
            ".rewind",
            "Rewind session to an earlier turn",
            "回退多轮对话（交互选择目标问题）",
            AssertState::pass(),
        ),
        ReplCommand::new(
            ".clear",
            "Clear entire session",
            "清空当前整个会话",
            AssertState::pass(),
        ),
        ReplCommand::new(".copy", "Copy last response", "复制上一条回复", AssertState::pass()),
        ReplCommand::new(
            ".set",
            "Modify runtime settings (add `--save` to persist)",
            "修改运行时设置（加 `--save` 持久化写入 config.yaml）",
            AssertState::pass(),
        ),
        ReplCommand::new(
            ".delete",
            "Delete roles, sessions, RAGs, macros, agents, or tools",
            "删除角色、会话、RAG、宏、智能体或工具",
            AssertState::pass(),
        ),
        ReplCommand::new(".exit", "Exit REPL", "退出交互模式", AssertState::pass()),
    ]
});
static COMMAND_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(\.\S*)\s*").unwrap());
static MULTILINE_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)^\s*:::\s*(.*)\s*:::\s*$").unwrap());

pub struct Repl {
    config: GlobalConfig,
    editor: Reedline,
    prompt: ReplPrompt,
    abort_signal: AbortSignal,
    _buffer_temp_file: Option<TempFileGuard>,
}

impl Repl {
    pub fn init(config: &GlobalConfig) -> Result<Self> {
        let (editor, buffer_temp_file) = Self::create_editor(config)?;

        let prompt = ReplPrompt::new(config);
        let abort_signal = create_abort_signal();

        Ok(Self {
            config: config.clone(),
            editor,
            prompt,
            abort_signal,
            _buffer_temp_file: buffer_temp_file,
        })
    }

    pub async fn run(&mut self) -> Result<()> {
        if AssertState::False(StateFlags::AGENT | StateFlags::RAG)
            .assert(self.config.read().state())
        {
            println!(
                "{} {} {}\n{}",
                tr("Welcome to", "欢迎使用"),
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
                tr(
                    r#"Type ".help" for commands, ".guide" for quick guide, ".config" for config center."#,
                    r#"输入 ".help" 查看命令，".guide" 查看速查指南，".config" 打开配置中心。"#
                )
            );
        }

        loop {
            if self.abort_signal.aborted_ctrld() {
                break;
            }
            let sig = self.editor.read_line(&self.prompt);
            match sig {
                Ok(Signal::Success(line)) => {
                    self.abort_signal.reset();
                    match run_repl_command(&self.config, self.abort_signal.clone(), &line).await {
                        Ok(ReplAction::Exit) => break,
                        Ok(ReplAction::Prefill(text)) => {
                            if !text.is_empty() {
                                self.editor
                                    .run_edit_commands(&[EditCommand::InsertString(text)]);
                            }
                        }
                        Ok(ReplAction::RebuildEditor) => {
                            let (editor, buffer_temp_file) = Self::create_editor(&self.config)?;
                            self.editor = editor;
                            self._buffer_temp_file = buffer_temp_file;
                        }
                        Ok(ReplAction::Continue) => {}
                        Err(err) => {
                            render_error(err);
                            println!()
                        }
                    }
                }
                Ok(Signal::CtrlC) => {
                    self.abort_signal.set_ctrlc();
                    println!(
                        "{}\n",
                        tr(
                            r#"(To exit, press Ctrl+D or enter ".exit")"#,
                            r#"（如需退出，请按 Ctrl+D 或输入 ".exit"）"#
                        )
                    );
                }
                Ok(Signal::CtrlD) => {
                    self.abort_signal.set_ctrld();
                    break;
                }
                _ => {}
            }
        }
        self.config.write().exit_session()?;
        Ok(())
    }

    fn create_editor(config: &GlobalConfig) -> Result<(Reedline, Option<TempFileGuard>)> {
        let completer = ReplCompleter::new(config);
        let highlighter = ReplHighlighter::new(config);
        let menu = Self::create_menu();
        let edit_mode = Self::create_edit_mode(config);
        let cursor_config = CursorConfig {
            vi_insert: Some(SetCursorStyle::BlinkingBar),
            vi_normal: Some(SetCursorStyle::SteadyBlock),
            emacs: None,
        };
        let mut editor = Reedline::create()
            .with_completer(Box::new(completer))
            .with_highlighter(Box::new(highlighter))
            .with_menu(menu)
            .with_edit_mode(edit_mode)
            .with_cursor_config(cursor_config)
            .with_quick_completions(false)
            .with_partial_completions(true)
            .use_bracketed_paste(true)
            .with_validator(Box::new(ReplValidator))
            .with_ansi_colors(true);

        let mut buffer_temp_file = None;
        if let Ok(cmd) = config.read().editor() {
            if let Ok((bin, args)) = parse_editor_command(&cmd) {
                let guard = TempFileGuard::new(temp_file("-repl-", ".md"));
                let mut command = process::Command::new(bin);
                command.args(args);
                editor = editor.with_buffer_editor(command, guard.path().to_path_buf());
                buffer_temp_file = Some(guard);
            }
        }

        Ok((editor, buffer_temp_file))
    }

    fn extra_keybindings(keybindings: &mut Keybindings) {
        keybindings.add_binding(
            KeyModifiers::NONE,
            KeyCode::Tab,
            ReedlineEvent::UntilFound(vec![
                ReedlineEvent::Menu(MENU_NAME.to_string()),
                ReedlineEvent::MenuNext,
            ]),
        );
        keybindings.add_binding(
            KeyModifiers::SHIFT,
            KeyCode::BackTab,
            ReedlineEvent::MenuPrevious,
        );
        keybindings.add_binding(
            KeyModifiers::CONTROL,
            KeyCode::Enter,
            ReedlineEvent::Edit(vec![EditCommand::InsertNewline]),
        );
        keybindings.add_binding(
            KeyModifiers::CONTROL,
            KeyCode::Char('j'),
            ReedlineEvent::Edit(vec![EditCommand::InsertNewline]),
        );
        keybindings.add_binding(
            KeyModifiers::NONE,
            KeyCode::Left,
            ReedlineEvent::UntilFound(vec![
                ReedlineEvent::MenuLeft,
                ReedlineEvent::Edit(vec![EditCommand::MoveLeft { select: false }]),
            ]),
        );
        keybindings.add_binding(
            KeyModifiers::NONE,
            KeyCode::Right,
            ReedlineEvent::UntilFound(vec![
                ReedlineEvent::MenuRight,
                ReedlineEvent::Edit(vec![EditCommand::MoveRight { select: false }]),
            ]),
        );
    }

    fn create_edit_mode(config: &GlobalConfig) -> Box<dyn EditMode> {
        let edit_mode: Box<dyn EditMode> = if config.read().keybindings == "vi" {
            let mut insert_keybindings = default_vi_insert_keybindings();
            Self::extra_keybindings(&mut insert_keybindings);
            Box::new(Vi::new(insert_keybindings, default_vi_normal_keybindings()))
        } else {
            let mut keybindings = default_emacs_keybindings();
            Self::extra_keybindings(&mut keybindings);
            Box::new(Emacs::new(keybindings))
        };
        edit_mode
    }

    fn create_menu() -> ReedlineMenu {
        let completion_menu = ColumnarMenu::default().with_name(MENU_NAME);
        ReedlineMenu::EngineCompleter(Box::new(completion_menu))
    }
}

#[derive(Debug, Clone)]
pub struct ReplCommand {
    name: &'static str,
    description_en: &'static str,
    description_zh: &'static str,
    state: AssertState,
}

impl ReplCommand {
    fn new(
        name: &'static str,
        desc_en: &'static str,
        desc_zh: &'static str,
        state: AssertState,
    ) -> Self {
        Self {
            name,
            description_en: desc_en,
            description_zh: desc_zh,
            state,
        }
    }

    pub fn description(&self) -> &'static str {
        tr(self.description_en, self.description_zh)
    }

    fn is_valid(&self, flags: StateFlags) -> bool {
        self.state.assert(flags)
    }
}

/// A default validator which checks for mismatched quotes and brackets
struct ReplValidator;

impl Validator for ReplValidator {
    fn validate(&self, line: &str) -> ValidationResult {
        let line = line.trim();
        if line.starts_with(r#":::"#) && !line[3..].ends_with(r#":::"#) {
            ValidationResult::Incomplete
        } else {
            ValidationResult::Complete
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplAction {
    Continue,
    Exit,
    Prefill(String),
    RebuildEditor,
}

pub async fn run_repl_command(
    config: &GlobalConfig,
    abort_signal: AbortSignal,
    mut line: &str,
) -> Result<ReplAction> {
    if let Ok(Some(captures)) = MULTILINE_RE.captures(line) {
        if let Some(text_match) = captures.get(1) {
            line = text_match.as_str();
        }
    }
    match parse_command(line) {
        Some((cmd, args)) => match cmd {
            ".help" => {
                dump_repl_help();
            }
            ".guide" => {
                crate::config::print_guide(args)?;
            }
            ".info" => match split_first_arg(args) {
                Some(("role", None)) => {
                    let info = config.read().role_info()?;
                    print!("{info}");
                }
                Some(("session", None)) => {
                    let info = config.read().session_info()?;
                    print!("{info}");
                }
                Some(("rag", None)) => {
                    let info = config.read().rag_info()?;
                    print!("{info}");
                }
                Some(("agent", None)) => {
                    let info = config.read().agent_info()?;
                    print!("{info}");
                }
                Some(("tools", None)) => {
                    let _ = config.write().reload_functions();
                    let info = config.read().tools_info();
                    println!("{info}");
                }
                Some(("macro", name_opt)) => {
                    let target = match name_opt {
                        Some(n) if !n.trim().is_empty() => Some(n.trim().to_string()),
                        _ => config.read().pick_item("macro", None)?,
                    };
                    if let Some(name) = target {
                        let info = Config::macro_info(&name)?;
                        println!("{info}");
                    }
                }
                Some(_) => unknown_command()?,
                None => {
                    let output = config.read().sysinfo()?;
                    print!("{output}");
                }
            },
            ".config" => {
                let prev_kb = config.read().keybindings.clone();
                let prev_editor = config.read().editor.clone();
                let cmd_args: Vec<String> = match args {
                    Some(raw) => {
                        let (mut words, trailing) = split_args_text(raw, cfg!(windows));
                        if !trailing.is_empty() {
                            words.push(trailing.to_string());
                        }
                        words
                    }
                    None => vec![],
                };
                Config::config_command(config, &cmd_args)?;
                let changed_editor =
                    config.read().keybindings != prev_kb || config.read().editor != prev_editor;
                if changed_editor {
                    if !config.read().macro_flag {
                        println!();
                    }
                    return Ok(ReplAction::RebuildEditor);
                }
            }
            ".model" => match args {
                Some(name) => {
                    config.write().set_model(name)?;
                }
                None => {
                    if let Some(name) = config.read().pick_item("model", None)? {
                        config.write().set_model(&name)?;
                    }
                }
            },
            ".prompt" => match args {
                Some(text) => {
                    config.write().use_prompt(text)?;
                }
                None => println!("{}", tr("Usage: .prompt <text>...", "用法：.prompt <临时系统提示词>...")),
            },
            ".role" => match args {
                Some(args) => match args.split_once(['\n', ' ']) {
                    Some((name, text)) => {
                        let role = config.read().retrieve_role(name.trim())?;
                        let input = Input::from_str(config, text, Some(role));
                        ask(config, abort_signal.clone(), input, false).await?;
                    }
                    None => {
                        let name = args;
                        if !Config::has_role(name) {
                            config.write().new_role(name)?;
                        }
                        config.write().use_role(name)?;
                    }
                },
                None => {
                    if let Some(name) = config.read().pick_item("role", None)? {
                        config.write().use_role(&name)?;
                    }
                }
            },
            ".session" => {
                config.write().use_session(args)?;
                Config::maybe_autoname_session(config.clone());
            }
            ".rag" => match args {
                Some(name) => {
                    Config::use_rag(config, Some(name), abort_signal.clone()).await?;
                }
                None => {
                    let picked = config.read().pick_rag_or_action()?;
                    match picked {
                        Some(v) if v == PICK_ACTION_TEMP => {
                            Config::use_rag(config, None, abort_signal.clone()).await?;
                        }
                        Some(v) if v == PICK_ACTION_NEW => {
                            let _ = Config::add_rag(config, None, &[], abort_signal.clone()).await?;
                        }
                        Some(name) => {
                            Config::use_rag(config, Some(&name), abort_signal.clone()).await?;
                        }
                        None => {}
                    }
                }
            },
            ".agent" => match split_first_arg(args) {
                Some((agent_name, args)) => {
                    let (new_args, _) = split_args_text(args.unwrap_or_default(), cfg!(windows));
                    let (session_name, variable_pairs) = match new_args.first() {
                        Some(name) if name.contains('=') => (None, new_args.as_slice()),
                        Some(name) => (Some(name.as_str()), &new_args[1..]),
                        None => (None, &[] as &[String]),
                    };
                    let variables: AgentVariables = variable_pairs
                        .iter()
                        .filter_map(|v| v.split_once('='))
                        .map(|(key, value)| (key.to_string(), value.to_string()))
                        .collect();
                    if variables.len() != variable_pairs.len() {
                        bail!(
                            "{}",
                            tr(
                                "Some variable values are not key=value pairs",
                                "部分变量参数格式无效，请使用 key=value 形式"
                            )
                        );
                    }
                    if !variables.is_empty() {
                        config.write().agent_variables = Some(variables);
                    }
                    let ret =
                        Config::use_agent(config, agent_name, session_name, abort_signal.clone())
                            .await;
                    config.write().agent_variables = None;
                    ret?;
                }
                None => {
                    let picked = config.read().pick_agent_or_action()?;
                    match picked {
                        Some(v) if v == PICK_ACTION_NEW => {
                            let created = config.read().add_agent(None)?;
                            Config::use_agent(config, &created, None, abort_signal.clone()).await?;
                        }
                        Some(agent_name) => {
                            Config::use_agent(config, &agent_name, None, abort_signal.clone())
                                .await?;
                        }
                        None => {}
                    }
                }
            },
            ".starter" => match args {
                Some(id) => {
                    let mut text = None;
                    if let Some(agent) = config.read().agent.as_ref() {
                        for (i, value) in agent.conversation_starters().iter().enumerate() {
                            if (i + 1).to_string() == id {
                                text = Some(value.clone());
                            }
                        }
                    }
                    match text {
                        Some(text) => {
                            println!("{}", dimmed_text(&format!(">> {text}")));
                            let input = Input::from_str(config, &text, None);
                            ask(config, abort_signal.clone(), input, true).await?;
                        }
                        None => {
                            bail!(
                                "{}",
                                tr(
                                    "Invalid starter index. Run `.starter` to list available starters.",
                                    "无效的开场白序号。输入 `.starter` 查看可用列表。"
                                )
                            );
                        }
                    }
                }
                None => {
                    let banner = config.read().agent_banner()?;
                    config.read().print_markdown(&banner)?;
                }
            },
            ".save" => match split_first_arg(args) {
                Some(("role", name)) => {
                    config.write().save_role(name)?;
                }
                Some(("session", name)) => {
                    config.write().save_session(name)?;
                }
                _ => {
                    println!(
                        "{}",
                        tr(
                            "Usage: .save <role|session> [name]",
                            "用法：.save <role|session> [名称]"
                        )
                    )
                }
            },
            ".edit" => {
                if config.read().macro_flag {
                    bail!(
                        "{}",
                        tr(
                            "Cannot perform this operation because you are in a macro",
                            "宏执行过程中不允许调用 .edit 命令"
                        )
                    )
                }
                match args {
                    Some("config") => {
                        config.read().edit_config()?;
                    }
                    Some("role") => {
                        config.write().edit_role()?;
                    }
                    Some("session") => {
                        config.write().edit_session()?;
                    }
                    Some("rag-docs") => {
                        Config::edit_rag_docs(config, abort_signal.clone()).await?;
                    }
                    Some("agent") => {
                        config.write().edit_agent_definition()?;
                    }
                    Some("agent-config") => {
                        config.write().edit_agent_config()?;
                    }
                    _ => {
                        println!(
                            "{}",
                            tr(
                                "Usage: .edit <config|role|session|rag-docs|agent|agent-config>",
                                "用法：.edit <config|role|session|rag-docs|agent|agent-config>"
                            )
                        )
                    }
                }
            }
            ".compress" => match args {
                Some("session") => {
                    abortable_run_with_spinner(
                        Config::compress_session(config),
                        tr("Compressing", "正在压缩会话"),
                        abort_signal.clone(),
                    )
                    .await?;
                    println!(
                        "✓ {}",
                        tr("Successfully compressed the session.", "已成功压缩会话。")
                    );
                }
                _ => {
                    println!(
                        "{}",
                        tr("Usage: .compress session", "用法：.compress session")
                    )
                }
            },
            ".empty" => match args {
                Some("session") => {
                    config.write().empty_session()?;
                }
                _ => {
                    println!("{}", tr("Usage: .empty session", "用法：.empty session"))
                }
            },
            ".rebuild" => match args {
                Some("rag") => {
                    Config::rebuild_rag(config, abort_signal.clone()).await?;
                }
                _ => {
                    println!("{}", tr("Usage: .rebuild rag", "用法：.rebuild rag"))
                }
            },
            ".sources" => match args {
                Some("rag") => {
                    let output = Config::rag_sources(config)?;
                    println!("{output}");
                }
                _ => {
                    println!("{}", tr("Usage: .sources rag", "用法：.sources rag"))
                }
            },
            ".macro" => match split_first_arg(args) {
                Some((name, extra)) => {
                    if !Config::has_macro(name) && extra.is_none() {
                        config.write().new_macro(name)?;
                    } else {
                        macro_execute(config, name, extra, abort_signal.clone()).await?;
                    }
                }
                None => {
                    let picked = config.read().pick_macro_or_action()?;
                    match picked {
                        Some(v) if v == PICK_ACTION_NEW => {
                            let _ = config.read().add_macro_returning_name(None)?;
                        }
                        Some(name) => {
                            macro_execute(config, &name, None, abort_signal.clone()).await?;
                        }
                        None => {}
                    }
                }
            },
            ".tools" => match split_first_arg(args) {
                Some(("info" | "list", _)) => {
                    let _ = config.write().reload_functions();
                    println!("{}", config.read().tools_info());
                }
                Some(("add", name)) => {
                    let _ = Config::add_tool(config, name)?;
                }
                Some(("update" | "edit", name)) => {
                    Config::update_tool(config, name)?;
                }
                Some(("inspect", name)) => {
                    Config::inspect_tool(config, name)?;
                }
                Some(("dump", _)) => {
                    let _ = config.write().reload_functions();
                    let out = config.read().dump_tools_json()?;
                    println!("{out}");
                }
                Some(("test", name)) => {
                    Config::test_tool(config, name, abort_signal.clone()).await?;
                }
                Some(("delete" | "rm", name)) => {
                    Config::delete_tool(config, name)?;
                }
                Some(("off" | "null" | "none", _)) => {
                    config.write().set_use_tools(None);
                    println!(
                        "✓ {}",
                        tr("Disabled tools for current session.", "已关闭当前会话的工具调用。")
                    );
                }
                Some(_) => {
                    let spec = args.unwrap_or_default().trim();
                    {
                        let mut cfg = config.write();
                        let _ = cfg.reload_functions();
                        cfg.function_calling = true;
                        cfg.set_use_tools(Some(spec.to_string()));
                    }
                    println!(
                        "✓ {} use_tools = {spec}",
                        tr("Enabled tools:", "已启用工具：")
                    );
                }
                None => {
                    if let Some(selected) = Config::pick_tools_interactive(config)? {
                        if selected == "null" {
                            config.write().set_use_tools(None);
                            println!(
                                "✓ {}",
                                tr("Disabled tools for current session.", "已关闭当前会话的工具调用。")
                            );
                        } else {
                            {
                                let mut cfg = config.write();
                                cfg.function_calling = true;
                                cfg.set_use_tools(Some(selected.clone()));
                            }
                            println!(
                                "✓ {} use_tools = {selected}",
                                tr("Enabled tools:", "已启用工具：")
                            );
                        }
                    }
                }
            },
            ".file" => match args {
                Some(args) => {
                    let (files, text) = split_args_text(args, cfg!(windows));
                    let input = Input::from_files_with_spinner(
                        config,
                        text,
                        files,
                        None,
                        abort_signal.clone(),
                    )
                    .await?;
                    ask(config, abort_signal.clone(), input, true).await?;
                }
                None => println!(
                    "{}",
                    tr(
                        "Usage: .file <file|dir|url|cmd|loader:resource|%%>... [-- <text>...]\n\n\
.file /tmp/file.txt\n\
.file src/ Cargo.toml -- analyze\n\
.file https://example.com/file.txt -- summarize\n\
.file https://example.com/image.png -- recognize text\n\
.file `git diff` -- Generate git commit message\n\
.file jina:https://example.com\n\
.file %% -- translate last reply to english",
                        "用法：.file <文件|目录|URL|`命令`|加载器:资源|%%>... [-- <提问文本>...]\n\n\
.file ./README.md\n\
.file src/ Cargo.toml -- 分析项目结构\n\
.file https://example.com/doc.txt -- 总结内容\n\
.file ./screenshot.png -- 识别图中文字\n\
.file `git diff` -- 生成 Git 提交信息\n\
.file %% -- 把上一条回复翻译成英文"
                    )
                ),
            },
            ".continue" => {
                let LastMessage {
                    mut input, output, ..
                } = match config
                    .read()
                    .last_message
                    .as_ref()
                    .filter(|v| v.continuous && !v.output.is_empty())
                    .cloned()
                {
                    Some(v) => v,
                    None => bail!(
                        "{}",
                        tr("Unable to continue the response", "无法继续生成上一条回复")
                    ),
                };
                input.set_continue_output(&output);
                ask(config, abort_signal.clone(), input, true).await?;
            }
            ".retry" | ".regenerate" => {
                let LastMessage { mut input, .. } = match config
                    .read()
                    .last_message
                    .as_ref()
                    .filter(|v| v.continuous)
                    .cloned()
                {
                    Some(v) => v,
                    None => bail!(
                        "{}",
                        tr("Unable to retry the response", "无法重新生成上一条回复")
                    ),
                };
                input.set_regenerate();
                ask(config, abort_signal.clone(), input, true).await?;
            }
            ".undo" => {
                let question = config.write().undo_session()?;
                println!(
                    "✓ {}",
                    tr(
                        "Undid the last turn; prompt restored to input box.",
                        "已撤销上一轮对话，问题已填入编辑框。"
                    )
                );
                if !config.read().macro_flag {
                    println!();
                }
                return Ok(ReplAction::Prefill(question));
            }
            ".rewind" => {
                let turns = config.read().session_turns()?;
                if turns.is_empty() {
                    bail!(
                        "{}",
                        tr(
                            "No turns to rewind in current session.",
                            "当前会话没有可回退的对话。"
                        )
                    );
                }
                let items: Vec<PickerItem> = turns
                    .iter()
                    .map(|t| {
                        let single: String =
                            t.question.split_whitespace().collect::<Vec<_>>().join(" ");
                        let snippet: String = single.chars().take(60).collect();
                        let ellipsis = if single.chars().count() > 60 {
                            "..."
                        } else {
                            ""
                        };
                        PickerItem {
                            value: t.msg_idx.to_string(),
                            label: format!("#{} {snippet}{ellipsis}", t.turn_number),
                            search_secondary: format!("{}\n{}", t.question, t.answer_preview),
                            detail: String::new(),
                            preview: format!(
                                "{}:\n{}\n\n{}:\n{}",
                                tr("Question", "问题"),
                                t.question,
                                tr("Answer", "回答"),
                                t.answer_preview
                            ),
                        }
                    })
                    .collect();

                let selected = run_picker(
                    &items,
                    PickerOptions {
                        title: tr(
                            "Select a turn to rewind to (this turn and later turns will be removed)",
                            "选择要回退到的提问（该轮及之后的对话将被移除）",
                        )
                        .to_string(),
                        initial_query: String::new(),
                        enable_search_modes: false,
                        show_preview: true,
                    },
                )?;

                if let Some(idx_str) = selected {
                    let msg_idx: usize = idx_str.parse()?;
                    let (question, removed) = config.write().rewind_session(msg_idx)?;
                    println!(
                        "✓ {} ({removed} {}).",
                        tr(
                            "Rewound session; prompt restored to input box",
                            "已回退会话，问题已填入编辑框"
                        ),
                        tr("turn(s) removed", "轮对话已移除")
                    );
                    if !config.read().macro_flag {
                        println!();
                    }
                    return Ok(ReplAction::Prefill(question));
                }
            }
            ".set" => match args {
                Some(args) => {
                    let rebuild = Config::set_runtime_or_save(config, args)?;
                    if rebuild {
                        if !config.read().macro_flag {
                            println!();
                        }
                        return Ok(ReplAction::RebuildEditor);
                    }
                }
                None => {
                    let prev_kb = config.read().keybindings.clone();
                    let prev_editor = config.read().editor.clone();
                    if let Some(key) = config.read().pick_item("config-key", None)? {
                        if let Some(spec) = crate::config::find_config_spec(&key) {
                            Config::edit_setting_interactively(config, spec)?;
                            if config.read().keybindings != prev_kb
                                || config.read().editor != prev_editor
                            {
                                if !config.read().macro_flag {
                                    println!();
                                }
                                return Ok(ReplAction::RebuildEditor);
                            }
                        }
                    }
                }
            },
            ".delete" => match args {
                Some(args) => {
                    Config::delete(config, args)?;
                }
                _ => {
                    println!(
                        "{}",
                        tr(
                            "Usage: .delete <role|session|rag|macro|agent|agent-data|tool>",
                            "用法：.delete <role|session|rag|macro|agent|agent-data|tool>"
                        )
                    )
                }
            },
            ".copy" => {
                let output = match config
                    .read()
                    .last_message
                    .as_ref()
                    .filter(|v| !v.output.is_empty())
                    .map(|v| v.output.clone())
                {
                    Some(v) => v,
                    None => bail!("No chat response to copy"),
                };
                set_text(&output).context("Failed to copy the last chat response")?;
            }
            ".exit" => match args {
                Some("role") => {
                    config.write().exit_role()?;
                }
                Some("session") => {
                    if config.read().agent.is_some() {
                        config.write().exit_agent_session()?;
                    } else {
                        config.write().exit_session()?;
                    }
                }
                Some("rag") => {
                    config.write().exit_rag()?;
                }
                Some("agent") => {
                    config.write().exit_agent()?;
                }
                Some(_) => unknown_command()?,
                None => {
                    return Ok(ReplAction::Exit);
                }
            },
            ".clear" => match args {
                None | Some("session") | Some("messages") => {
                    config.write().empty_session()?;
                    println!("✓ {}", tr("Session cleared.", "已清空当前会话。"));
                }
                _ => unknown_command()?,
            },
            _ => unknown_command()?,
        },
        None => {
            let input = Input::from_str(config, line, None);
            ask(config, abort_signal.clone(), input, true).await?;
        }
    }

    if !config.read().macro_flag {
        println!();
    }

    Ok(ReplAction::Continue)
}

async fn ask(
    config: &GlobalConfig,
    abort_signal: AbortSignal,
    input: Input,
    with_embeddings: bool,
) -> Result<()> {
    ask_with_round(config, abort_signal, input, with_embeddings, 0).await
}

#[async_recursion::async_recursion]
async fn ask_with_round(
    config: &GlobalConfig,
    abort_signal: AbortSignal,
    mut input: Input,
    with_embeddings: bool,
    tool_round: usize,
) -> Result<()> {
    if input.is_empty() {
        return Ok(());
    }
    if with_embeddings {
        input.use_embeddings(abort_signal.clone()).await?;
    }
    if config.read().is_compressing_session() {
        let spinner = spawn_spinner(tr(
            "Waiting for session compression",
            "正在等待后台会话压缩完成",
        ));
        while config.read().is_compressing_session() {
            if abort_signal.aborted() {
                spinner.stop();
                bail!("Aborted.");
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        spinner.stop();
    }

    let client = input.create_client()?;
    config.write().before_chat_completion(&input)?;
    let (output, tool_results) = if input.stream() {
        call_chat_completions_streaming(&input, client.as_ref(), abort_signal.clone()).await?
    } else {
        call_chat_completions(&input, true, false, client.as_ref(), abort_signal.clone()).await?
    };
    config
        .write()
        .after_chat_completion(&input, &output, &tool_results)?;
    if !tool_results.is_empty() {
        let max_rounds = config.read().max_tool_rounds;
        if max_rounds > 0 && tool_round + 1 >= max_rounds {
            println!(
                "{}",
                warning_text(&format!(
                    "⚠ {}",
                    tr(
                        "Reached max_tool_rounds limit; stopping further tool calls.",
                        "已达到最大工具调用轮数上限 (max_tool_rounds)，停止继续调用工具。"
                    )
                ))
            );
            return Ok(());
        }
        ask_with_round(
            config,
            abort_signal,
            input.merge_tool_results(output, tool_results),
            false,
            tool_round + 1,
        )
        .await
    } else {
        Config::maybe_autoname_session(config.clone());
        Config::maybe_compress_session(config.clone());
        Ok(())
    }
}

fn unknown_command() -> Result<()> {
    bail!(
        "{}",
        tr(
            r#"Unknown command. Type ".help" for additional help."#,
            r#"未知命令。输入 ".help" 查看更多帮助。"#
        )
    );
}

fn dump_repl_help() {
    let head = REPL_COMMANDS
        .iter()
        .map(|cmd| format!("{:<24} {}", cmd.name, cmd.description()))
        .collect::<Vec<String>>()
        .join("\n");
    println!(
        "{head}\n\n{}\n{}\n{}",
        tr(
            "Type ::: to start multi-line editing, type ::: to finish it.",
            "输入 ::: 开始多行编辑，再次输入 ::: 结束。"
        ),
        tr(
            "Press Ctrl+O to open an editor for editing the input buffer.",
            "按 Ctrl+O 打开外部编辑器编辑输入内容。"
        ),
        tr(
            "Press Ctrl+C to cancel the response, Ctrl+D to exit the REPL.",
            "按 Ctrl+C 取消当前回复，按 Ctrl+D 退出交互模式。"
        ),
    );
}

fn parse_command(line: &str) -> Option<(&str, Option<&str>)> {
    match COMMAND_RE.captures(line) {
        Ok(Some(captures)) => {
            let cmd = captures.get(1)?.as_str();
            let args = line[captures[0].len()..].trim();
            let args = if args.is_empty() { None } else { Some(args) };
            Some((cmd, args))
        }
        _ => None,
    }
}

fn split_first_arg(args: Option<&str>) -> Option<(&str, Option<&str>)> {
    args.map(|v| match v.split_once(' ') {
        Some((subcmd, args)) => (subcmd, Some(args.trim())),
        None => (v, None),
    })
}

pub fn split_args_text(line: &str, is_win: bool) -> (Vec<String>, &str) {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut unbalance: Option<char> = None;
    let mut prev_char: Option<char> = None;
    let mut text_starts_at = None;
    let unquote_word = |word: &str| {
        if ((word.starts_with('"') && word.ends_with('"'))
            || (word.starts_with('\'') && word.ends_with('\'')))
            && word.len() >= 2
        {
            word[1..word.len() - 1].to_string()
        } else {
            word.to_string()
        }
    };
    let chars: Vec<char> = line.chars().collect();

    for (i, char) in chars.iter().cloned().enumerate() {
        match unbalance {
            Some(ub_char) if ub_char == char => {
                word.push(char);
                unbalance = None;
            }
            Some(_) => {
                word.push(char);
            }
            None => match char {
                ' ' | '\t' | '\r' | '\n' => {
                    if char == '\r' && chars.get(i + 1) == Some(&'\n') {
                        continue;
                    }
                    if let Some('\\') = prev_char.filter(|_| !is_win) {
                        word.push(char);
                    } else if !word.is_empty() {
                        if word == "--" {
                            word.clear();
                            text_starts_at = Some(i + 1);
                            break;
                        }
                        words.push(unquote_word(&word));
                        word.clear();
                    }
                }
                '\'' | '"' | '`' => {
                    word.push(char);
                    unbalance = Some(char);
                }
                '\\' => {
                    if is_win || prev_char.map(|c| c == '\\').unwrap_or_default() {
                        word.push(char);
                    }
                }
                _ => {
                    word.push(char);
                }
            },
        }
        prev_char = Some(char);
    }

    if !word.is_empty() && word != "--" {
        words.push(unquote_word(&word));
    }
    let text = match text_starts_at {
        Some(start) => &line[start..],
        None => "",
    };

    (words, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_command_line() {
        assert_eq!(parse_command(" ."), Some((".", None)));
        assert_eq!(parse_command(" .role"), Some((".role", None)));
        assert_eq!(parse_command(" .role  "), Some((".role", None)));
        assert_eq!(
            parse_command(" .set dry_run true"),
            Some((".set", Some("dry_run true")))
        );
        assert_eq!(
            parse_command(" .set dry_run true  "),
            Some((".set", Some("dry_run true")))
        );
        assert_eq!(
            parse_command(".prompt \nabc\n"),
            Some((".prompt", Some("abc")))
        );
    }

    #[test]
    fn test_split_args_text() {
        assert_eq!(split_args_text("", false), (vec![], ""));
        assert_eq!(
            split_args_text("file.txt", false),
            (vec!["file.txt".into()], "")
        );
        assert_eq!(
            split_args_text("file.txt --", false),
            (vec!["file.txt".into()], "")
        );
        assert_eq!(
            split_args_text("file.txt -- hello", false),
            (vec!["file.txt".into()], "hello")
        );
        assert_eq!(
            split_args_text("file.txt -- \thello", false),
            (vec!["file.txt".into()], "\thello")
        );
        assert_eq!(
            split_args_text("file.txt --\nhello", false),
            (vec!["file.txt".into()], "hello")
        );
        assert_eq!(
            split_args_text("file.txt --\r\nhello", false),
            (vec!["file.txt".into()], "hello")
        );
        assert_eq!(
            split_args_text("file.txt --\rhello", false),
            (vec!["file.txt".into()], "hello")
        );
        assert_eq!(
            split_args_text(r#"file1.txt 'file2.txt' "file3.txt""#, false),
            (
                vec!["file1.txt".into(), "file2.txt".into(), "file3.txt".into()],
                ""
            )
        );
        assert_eq!(
            split_args_text(r#"./file1.txt 'file1 - Copy.txt' file\ 2.txt"#, false),
            (
                vec![
                    "./file1.txt".into(),
                    "file1 - Copy.txt".into(),
                    "file 2.txt".into()
                ],
                ""
            )
        );
        assert_eq!(
            split_args_text(r#".\file.txt C:\dir\file.txt"#, true),
            (vec![".\\file.txt".into(), "C:\\dir\\file.txt".into()], "")
        );
    }
}
