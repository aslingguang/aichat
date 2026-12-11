mod cli;
mod client;
mod config;
mod function;
mod i18n;
mod picker;
mod rag;
mod render;
mod repl;
mod schema;
mod serve;
mod tool_script;
#[macro_use]
mod utils;

#[macro_use]
extern crate log;

use crate::cli::Cli;
use crate::client::{
    call_chat_completions, call_chat_completions_streaming, is_transient_error, list_client_names,
    list_models, Message, MessageContent, MessageRole, ModelType,
};
use crate::config::{
    ensure_parent_exists, list_agents, load_env_file, macro_execute, Config, GlobalConfig, Input,
    WorkingMode, CODE_ROLE, EXPLAIN_SHELL_ROLE, PICK_ACTION_NEW, PICK_ACTION_TEMP, SHELL_ROLE,
    TEMP_SESSION_NAME,
};
use crate::i18n::{localized_confirm, resolve_lang_value, set_lang, tr};
use crate::render::render_error;
use crate::repl::Repl;
use crate::schema::{parse_schema_spec, ResponseFormat};
use crate::utils::*;

use anyhow::{anyhow, bail, Result};
use inquire::Text;
use parking_lot::RwLock;
use simplelog::{format_description, ConfigBuilder, LevelFilter, SimpleLogger, WriteLogger};
use std::{env, process, sync::Arc};

#[cfg(windows)]
extern "system" {
    fn GetConsoleOutputCP() -> u32;
    fn SetConsoleOutputCP(code_page_id: u32) -> i32;
    fn GetConsoleCP() -> u32;
    fn SetConsoleCP(code_page_id: u32) -> i32;
}

/// Ensures Windows console uses UTF-8 (CP 65001) during interactive sessions so
/// CJK input/rendering and cursor positioning in Reedline & Inquire stay aligned.
struct ConsoleUtf8Guard {
    #[cfg(windows)]
    prev_out_cp: u32,
    #[cfg(windows)]
    prev_in_cp: u32,
}

impl ConsoleUtf8Guard {
    fn enter() -> Self {
        #[cfg(windows)]
        {
            if *IS_STDOUT_TERMINAL {
                unsafe {
                    let out_cp = GetConsoleOutputCP();
                    let in_cp = GetConsoleCP();
                    if out_cp != 65001 {
                        SetConsoleOutputCP(65001);
                    }
                    if in_cp != 65001 {
                        SetConsoleCP(65001);
                    }
                    return Self {
                        prev_out_cp: out_cp,
                        prev_in_cp: in_cp,
                    };
                }
            }
            Self {
                prev_out_cp: 0,
                prev_in_cp: 0,
            }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }
}

impl Drop for ConsoleUtf8Guard {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            if self.prev_out_cp != 0 && self.prev_out_cp != 65001 {
                SetConsoleOutputCP(self.prev_out_cp);
            }
            if self.prev_in_cp != 0 && self.prev_in_cp != 65001 {
                SetConsoleCP(self.prev_in_cp);
            }
        }
    }
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let _utf8_guard = ConsoleUtf8Guard::enter();
    let abort_signal = create_abort_signal();
    match run_cli(abort_signal.clone()).await {
        Ok(()) => AppExitCode::Ok.into_process_exit_code(),
        Err(err) => {
            let (code, silent) = classify_error(&err, Some(&abort_signal), is_transient_error);
            if !silent {
                render_error(err);
            }
            code.into_process_exit_code()
        }
    }
}

async fn run_cli(abort_signal: AbortSignal) -> Result<()> {
    load_env_file()?;
    i18n::init_startup_lang();
    let cli = Cli::parse_localized();
    if let Some(ref lang) = cli.language {
        let resolved =
            resolve_lang_value(lang).map_err(|err| coded_err(AppExitCode::InvalidInput, err))?;
        set_lang(resolved);
    }
    if let Some(shell) = &cli.completions {
        print_completions(shell).map_err(|err| coded_err(AppExitCode::InvalidInput, err))?;
        return Ok(());
    }
    if let Some(topic) = &cli.guide {
        crate::config::print_guide(topic.as_deref())?;
        return Ok(());
    }
    if cli.doctor {
        let _ctrlc_guard = spawn_ctrlc_listener(abort_signal.clone());
        crate::config::run_doctor(abort_signal).await?;
        return Ok(());
    }
    if (!cli.complete.is_empty() || !cli.complete_list.is_empty())
        && !Config::config_file().exists()
    {
        let mut fallback = Config::default();
        let _ = fallback.ensure_functions_loaded_quiet();
        handle_cli_completion(&fallback, &cli.complete, &cli.complete_list);
        return Ok(());
    }
    if let Some(config_args) = &cli.config {
        if matches!(config_args.first().map(|s| s.as_str()), Some("help" | "?"))
            && !Config::config_file().exists()
        {
            let target = config_args.get(1).map(|s| s.as_str());
            crate::config::print_config_help(&Config::default(), target)?;
            return Ok(());
        }
    }
    let info_flag = cli.info
        || cli.config.is_some()
        || cli.guide.is_some()
        || cli.doctor
        || cli.sync_models
        || cli.update_models.is_some()
        || cli.update_all_models
        || cli.update_model.is_some()
        || cli.delete_model.is_some()
        || cli.set_default_model.is_some()
        || cli.add_provider.is_some()
        || cli.update_provider.is_some()
        || cli.delete_provider.is_some()
        || cli.list_providers
        || cli.update_session.is_some()
        || cli.delete_session.is_some()
        || cli.add_role.is_some()
        || cli.update_role.is_some()
        || cli.delete_role.is_some()
        || cli.add_agent.is_some()
        || cli.update_agent.is_some()
        || cli.update_agent_config.is_some()
        || cli.delete_agent.is_some()
        || cli.delete_agent_data.is_some()
        || cli.add_tool.is_some()
        || cli.update_tool.is_some()
        || cli.inspect_tool.is_some()
        || cli.test_tool.is_some()
        || cli.delete_tool.is_some()
        || cli.add_rag.is_some()
        || cli.update_rag.is_some()
        || cli.delete_rag.is_some()
        || cli.add_macro.is_some()
        || cli.update_macro.is_some()
        || cli.delete_macro.is_some()
        || cli.set_language.is_some()
        || !cli.pick.is_empty()
        || !cli.complete.is_empty()
        || !cli.complete_list.is_empty()
        || cli.list_models
        || cli.list_roles
        || cli.list_agents
        || cli.list_tools
        || cli.dump_tools
        || cli.list_rags
        || cli.list_macros
        || cli.list_sessions;
    let text = if info_flag || cli.serve.is_some() {
        None
    } else {
        cli.text()?
    };
    let working_mode = if cli.serve.is_some() {
        WorkingMode::Serve
    } else if text.is_none() && cli.file.is_empty() {
        WorkingMode::Repl
    } else {
        WorkingMode::Cmd
    };
    setup_logger(working_mode.is_serve())?;
    let _ctrlc_guard =
        if matches!(working_mode, WorkingMode::Cmd) || (info_flag && !working_mode.is_serve()) {
            Some(spawn_ctrlc_listener(abort_signal.clone()))
        } else {
            None
        };
    let config = Arc::new(RwLock::new(Config::init(working_mode, info_flag).await?));
    if let Some(ref lang) = cli.language {
        let resolved =
            resolve_lang_value(lang).map_err(|err| coded_err(AppExitCode::InvalidInput, err))?;
        set_lang(resolved);
    }
    run(config, cli, text, abort_signal).await
}

async fn run(
    config: GlobalConfig,
    mut cli: Cli,
    text: Option<String>,
    abort_signal: AbortSignal,
) -> Result<()> {
    if !cli.complete.is_empty() || !cli.complete_list.is_empty() {
        let _ = config.write().ensure_functions_loaded_quiet();
        handle_cli_completion(&config.read(), &cli.complete, &cli.complete_list);
        return Ok(());
    }

    if !cli.pick.is_empty() {
        let kind = &cli.pick[0];
        if matches!(kind.as_str(), "tool" | "use-tools") {
            let _ = config.write().ensure_functions_loaded_quiet();
        }
        let query = cli.pick.get(1).map(|s| s.as_str());
        if let Some(value) = config.read().pick_item(kind, query)? {
            println!("{value}");
            return Ok(());
        }
        return Err(silent_exit_err(AppExitCode::Runtime));
    }

    if cli.sync_models {
        let url = config.read().sync_models_url();
        return Config::sync_models(&url, abort_signal.clone()).await;
    }

    if cli.list_providers {
        println!("{}", list_client_names(&config.read()).join("\n"));
        return Ok(());
    }

    let mut handled_management_cmd = false;
    let mut reload_config = false;

    if let Some(config_args) = &cli.config {
        Config::config_command(&config, config_args)?;
        handled_management_cmd = true;
    }
    if let Some(lang_arg) = &cli.set_language {
        Config::set_default_language(lang_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(provider_arg) = &cli.add_provider {
        Config::add_provider(&config, provider_arg.as_deref()).await?;
        reload_config = true;
        handled_management_cmd = true;
    }
    if let Some(provider_arg) = &cli.update_provider {
        Config::update_provider(&config, provider_arg.as_deref(), abort_signal.clone()).await?;
        reload_config = true;
        handled_management_cmd = true;
    }
    if let Some(provider_arg) = &cli.delete_provider {
        Config::delete_provider(&config, provider_arg.as_deref())?;
        reload_config = true;
        handled_management_cmd = true;
    }
    if cli.update_all_models || cli.update_models.is_some() {
        let target_client = cli.update_models.as_ref().and_then(|v| v.as_deref());
        Config::update_models(
            &config,
            target_client,
            cli.update_all_models,
            abort_signal.clone(),
        )
        .await?;
        reload_config = true;
        handled_management_cmd = true;
    }
    if let Some(model_arg) = &cli.update_model {
        Config::update_model(&config, model_arg.as_deref())?;
        reload_config = true;
        handled_management_cmd = true;
    }
    if let Some(model_arg) = &cli.delete_model {
        Config::delete_models(&config, model_arg.as_deref())?;
        reload_config = true;
        handled_management_cmd = true;
    }
    if reload_config {
        let refreshed = Config::init(WorkingMode::Cmd, true).await?;
        *config.write() = refreshed;
        if let Some(ref lang) = cli.language {
            set_lang(resolve_lang_value(lang)?);
        }
    }
    if let Some(model_arg) = &cli.set_default_model {
        Config::set_default_model(&config, model_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(session_arg) = &cli.delete_session {
        Config::delete_session(&config, session_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(session_arg) = &cli.update_session {
        Config::update_session(&config, session_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(role_args) = &cli.add_role {
        config.read().add_role_cli(role_args)?;
        handled_management_cmd = true;
    }
    if let Some(role_arg) = &cli.update_role {
        config.read().update_role(role_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(role_arg) = &cli.delete_role {
        Config::delete_role(role_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(agent_arg) = &cli.add_agent {
        let _ = config.read().add_agent(agent_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(agent_arg) = &cli.update_agent {
        Config::update_agent(&config, agent_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(agent_arg) = &cli.update_agent_config {
        Config::update_agent_config(&config, agent_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(agent_arg) = &cli.delete_agent {
        Config::delete_agent(agent_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(agent_arg) = &cli.delete_agent_data {
        Config::delete_agent_data(agent_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(tool_arg) = &cli.add_tool {
        let _ = Config::add_tool(&config, tool_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(tool_arg) = &cli.update_tool {
        Config::update_tool(&config, tool_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(tool_arg) = &cli.inspect_tool {
        Config::inspect_tool(&config, tool_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(tool_arg) = &cli.test_tool {
        Config::test_tool(&config, tool_arg.as_deref(), abort_signal.clone()).await?;
        handled_management_cmd = true;
    }
    if let Some(tool_arg) = &cli.delete_tool {
        Config::delete_tool(&config, tool_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(rag_arg) = &cli.add_rag {
        let _ =
            Config::add_rag(&config, rag_arg.as_deref(), &cli.file, abort_signal.clone()).await?;
        handled_management_cmd = true;
    }
    if let Some(rag_arg) = &cli.update_rag {
        Config::update_rag(&config, rag_arg.as_deref(), abort_signal.clone()).await?;
        handled_management_cmd = true;
    }
    if let Some(rag_arg) = &cli.delete_rag {
        Config::delete_rag(rag_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(macro_arg) = &cli.add_macro {
        config.read().add_macro(macro_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(macro_arg) = &cli.update_macro {
        config.read().update_macro(macro_arg.as_deref())?;
        handled_management_cmd = true;
    }
    if let Some(macro_arg) = &cli.delete_macro {
        Config::delete_macro(macro_arg.as_deref())?;
        handled_management_cmd = true;
    }

    if handled_management_cmd
        && !cli.list_models
        && !cli.list_roles
        && !cli.list_sessions
        && !cli.list_agents
        && !cli.list_tools
        && !cli.dump_tools
        && !cli.list_rags
        && !cli.list_macros
        && !cli.info
    {
        return Ok(());
    }

    if cli.list_models {
        for model in list_models(&config.read(), ModelType::Chat) {
            println!("{}", model.id());
        }
        return Ok(());
    }
    if cli.list_roles {
        let roles = Config::list_roles(true).join("\n");
        println!("{roles}");
        return Ok(());
    }
    if cli.list_sessions {
        let sessions = config.read().list_sessions().join("\n");
        println!("{sessions}");
        return Ok(());
    }
    if cli.list_agents {
        let agents = list_agents().join("\n");
        println!("{agents}");
        return Ok(());
    }
    if cli.list_tools {
        config.write().ensure_functions_loaded()?;
        let tools = config.read().list_tool_names().join("\n");
        println!("{tools}");
        return Ok(());
    }
    if cli.list_rags {
        let rags = Config::list_rags().join("\n");
        println!("{rags}");
        return Ok(());
    }
    if cli.list_macros {
        let macros = Config::list_macros().join("\n");
        println!("{macros}");
        return Ok(());
    }

    // Resolve no-arg flags into interactive picker selections
    if let Some(None) = &cli.model {
        match config.read().pick_item("model", None)? {
            Some(v) => cli.model = Some(Some(v)),
            None => return Ok(()),
        }
    }
    if let Some(None) = &cli.role {
        match config.read().pick_item("role", None)? {
            Some(v) => cli.role = Some(Some(v)),
            None => return Ok(()),
        }
    }
    if cli.temp_session {
        cli.session = Some(None);
    } else if let Some(None) = &cli.session {
        let has_sessions = !config.read().list_all_session_names().is_empty();
        if has_sessions {
            match config.read().pick_item("session", None)? {
                Some(v) => cli.session = Some(Some(v)),
                None => return Ok(()),
            }
        } else {
            if !*IS_STDOUT_TERMINAL {
                bail!(
                    "{}",
                    tr(
                        "No existing sessions. Pass `--session <NAME>` or `--temp-session`.",
                        "暂无已保存的会话。请指定 `--session <NAME>` 或使用 `--temp-session`。"
                    )
                );
            }
            let new_name = Text::new(tr(
                "No existing sessions. Enter new session name (leave empty for temp session):",
                "暂无历史会话，请输入新会话名称（直接回车开启临时会话）：",
            ))
            .prompt()?;
            let trimmed = new_name.trim();
            if trimmed.is_empty() {
                cli.session = Some(None);
            } else {
                cli.session = Some(Some(trimmed.to_string()));
            }
        }
    }
    if let Some(None) = &cli.agent {
        let picked = config.read().pick_agent_or_action()?;
        match picked {
            Some(v) if v == PICK_ACTION_NEW => {
                let created = config.read().add_agent(None)?;
                cli.agent = Some(Some(created));
            }
            Some(v) => cli.agent = Some(Some(v)),
            None => return Ok(()),
        }
    }
    if let Some(None) = &cli.rag {
        let picked = config.read().pick_rag_or_action()?;
        match picked {
            Some(v) if v == PICK_ACTION_TEMP => {
                Config::use_rag(&config, None, abort_signal.clone()).await?;
                cli.rag = None;
            }
            Some(v) if v == PICK_ACTION_NEW => {
                let _ = Config::add_rag(&config, None, &cli.file, abort_signal.clone()).await?;
                cli.rag = None;
            }
            Some(v) => cli.rag = Some(Some(v)),
            None => return Ok(()),
        }
    }
    if let Some(None) = &cli.macro_name {
        let picked = config.read().pick_macro_or_action()?;
        match picked {
            Some(v) if v == PICK_ACTION_NEW => {
                let created = config.read().add_macro_returning_name(None)?;
                let run_now = localized_confirm(
                    tr("Run this macro now?", "是否立即运行刚才创建的宏？"),
                    true,
                )
                .prompt()?;
                if run_now {
                    cli.macro_name = Some(Some(created));
                } else {
                    return Ok(());
                }
            }
            Some(v) => cli.macro_name = Some(Some(v)),
            None => return Ok(()),
        }
    }

    if let Some(None) = &cli.use_tools {
        match Config::pick_tools_interactive(&config)? {
            Some(v) => cli.use_tools = Some(Some(v)),
            None => return Ok(()),
        }
    }

    if cli.dry_run {
        config.write().dry_run = true;
    }

    if let Some(Some(agent)) = &cli.agent {
        let session = cli.session.as_ref().map(|v| match v {
            Some(v) => v.as_str(),
            None => TEMP_SESSION_NAME,
        });
        if !cli.agent_variable.is_empty() {
            config.write().agent_variables = Some(
                cli.agent_variable
                    .chunks(2)
                    .map(|v| (v[0].to_string(), v[1].to_string()))
                    .collect(),
            );
        }

        let ret = Config::use_agent(&config, agent, session, abort_signal.clone()).await;
        config.write().agent_variables = None;
        ret?;
    } else {
        if let Some(prompt) = &cli.prompt {
            config.write().use_prompt(prompt)?;
        } else if let Some(Some(name)) = &cli.role {
            config.write().use_role(name)?;
        } else if cli.execute {
            config.write().use_role(SHELL_ROLE)?;
        } else if cli.code {
            config.write().use_role(CODE_ROLE)?;
        }
        if let Some(session) = &cli.session {
            config
                .write()
                .use_session(session.as_ref().map(|v| v.as_str()))?;
        }
        if let Some(Some(rag)) = &cli.rag {
            if cli.init_rag {
                Config::init_rag_noninteractive(&config, rag, &cli.file, abort_signal.clone())
                    .await?;
                if text.is_none() {
                    return Ok(());
                }
            } else {
                Config::use_rag(&config, Some(rag), abort_signal.clone()).await?;
            }
        } else if cli.init_rag {
            bail!(
                "{}",
                tr(
                    "`--init-rag` requires `--rag <NAME>` and at least one `--file <PATH>`.",
                    "`--init-rag` 需要同时指定 `--rag <名称>` 与至少一个 `--file <路径>`。"
                )
            );
        }
    }
    if let Some(Some(model_id)) = &cli.model {
        config.write().set_model(model_id)?;
    }
    if let Some(Some(tools_spec)) = &cli.use_tools {
        let trimmed = tools_spec.trim();
        let mut cfg = config.write();
        if trimmed.eq_ignore_ascii_case("null") || trimmed.eq_ignore_ascii_case("none") {
            cfg.set_use_tools(None);
        } else {
            cfg.function_calling = true;
            cfg.set_use_tools(Some(trimmed.to_string()));
        }
    }
    if cli.no_stream {
        config.write().stream = false;
    }
    if cli.empty_session {
        config.write().empty_session()?;
    }
    if cli.save_session {
        config.write().set_save_session_this_time()?;
    }
    if cli.dump_tools {
        config.write().ensure_functions_loaded()?;
        let out = config.read().dump_tools_json()?;
        println!("{out}");
        return Ok(());
    }
    if cli.info {
        let info = config.read().info()?;
        println!("{info}");
        return Ok(());
    }
    if let Some(addr) = cli.serve {
        return serve::run(config, addr, cli.serve_api_key).await;
    }
    let is_repl = config.read().working_mode.is_repl();
    if cli.rebuild_rag {
        if config.read().rag.is_none() && *IS_STDOUT_TERMINAL {
            let rags = Config::list_rags();
            if rags.is_empty() {
                bail!(
                    "{}",
                    tr(
                        "No RAG knowledge bases found to rebuild. Run `aichat-lg --add-rag` first.",
                        "暂无可重建的 RAG 知识库，请先运行 `aichat-lg --add-rag`。"
                    )
                );
            }
            let picked = config.read().pick_item("rag", None)?;
            if let Some(picked) = picked {
                Config::use_rag(&config, Some(&picked), abort_signal.clone()).await?;
            } else {
                return Ok(());
            }
        }
        Config::rebuild_rag(&config, abort_signal.clone()).await?;
        if is_repl {
            return Ok(());
        }
    }
    if let Some(Some(name)) = &cli.macro_name {
        macro_execute(&config, name, text.as_deref(), abort_signal.clone()).await?;
        return Ok(());
    }
    if cli.execute && !is_repl {
        if cli.json || cli.schema.is_some() {
            return Err(coded_err(
                AppExitCode::InvalidInput,
                anyhow!(
                    "{}",
                    tr(
                        "`--json` and `--schema` cannot be combined with `-e/--execute`.",
                        "`--json` 与 `--schema` 不能与 `-e/--execute` 同时使用。"
                    )
                ),
            ));
        }
        let input = create_input(&config, text, &cli.file, abort_signal.clone()).await?;
        shell_execute(&config, &SHELL, input, abort_signal.clone()).await?;
        return Ok(());
    }
    let response_format = resolve_response_format(&cli, is_repl)?;
    config.write().apply_prelude()?;
    match is_repl {
        false => {
            let mut input = create_input(&config, text, &cli.file, abort_signal.clone()).await?;
            if response_format.is_some() {
                input.set_response_format(response_format);
            }
            input.use_embeddings(abort_signal.clone()).await?;
            let res = start_directive(
                &config,
                input,
                cli.code,
                cli.schema_retries,
                abort_signal,
                0,
            )
            .await;
            let _ = config.write().exit_session();
            res
        }
        true => {
            if !*IS_STDOUT_TERMINAL {
                bail!(
                    "{}",
                    tr(
                        "No TTY for REPL",
                        "当前环境没有交互终端 (TTY)，无法启动 REPL"
                    )
                )
            }
            start_interactive(&config).await
        }
    }
}

fn resolve_response_format(cli: &Cli, is_repl: bool) -> Result<Option<ResponseFormat>> {
    if cli.json && cli.schema.is_some() {
        return Err(coded_err(
            AppExitCode::InvalidInput,
            anyhow!(
                "{}",
                tr(
                    "`--json` and `--schema` are mutually exclusive; use `--schema` when providing a schema.",
                    "`--json` 与 `--schema` 互斥；提供 Schema 时请仅使用 `--schema`。"
                )
            ),
        ));
    }
    if (cli.json || cli.schema.is_some()) && is_repl {
        return Err(coded_err(
            AppExitCode::InvalidInput,
            anyhow!(
                "{}",
                tr(
                    "`--json` and `--schema` require command/pipe input and cannot be used in REPL mode.",
                    "`--json` 与 `--schema` 仅支持命令行或管道模式，不能用于交互式 REPL。"
                )
            ),
        ));
    }
    if let Some(spec) = &cli.schema {
        Ok(Some(parse_schema_spec(spec)?))
    } else if cli.json {
        Ok(Some(ResponseFormat::JsonObject))
    } else {
        Ok(None)
    }
}

#[async_recursion::async_recursion]
async fn start_directive(
    config: &GlobalConfig,
    mut input: Input,
    code_mode: bool,
    schema_retries: usize,
    abort_signal: AbortSignal,
    tool_round: usize,
) -> Result<()> {
    let client = input.create_client()?;
    let structured = input.response_format().cloned();
    let is_structured = structured.is_some();
    let extract_code = !is_structured && !*IS_STDOUT_TERMINAL && code_mode;
    config.write().before_chat_completion(&input)?;
    let (output, tool_results) = if is_structured {
        call_chat_completions(&input, false, false, client.as_ref(), abort_signal.clone()).await?
    } else if !input.stream() || extract_code {
        call_chat_completions(
            &input,
            true,
            extract_code,
            client.as_ref(),
            abort_signal.clone(),
        )
        .await?
    } else {
        call_chat_completions_streaming(&input, client.as_ref(), abort_signal.clone()).await?
    };

    if !tool_results.is_empty() {
        config
            .write()
            .after_chat_completion(&input, &output, &tool_results)?;
        let max_rounds = config.read().max_tool_rounds;
        if max_rounds > 0 && tool_round + 1 >= max_rounds {
            if is_structured {
                return Err(coded_err(
                    AppExitCode::ToolFailed,
                    anyhow!(
                        "{}",
                        tr(
                            "Reached max_tool_rounds limit before producing structured output.",
                            "在生成结构化输出前已达到最大工具调用轮数上限 (max_tool_rounds)。"
                        )
                    ),
                ));
            }
            eprintln!(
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
        // Bounded recursion note (R-6): normal tool rounds forward `schema_retries` unchanged,
        // so the worst-case request count across tool + schema retries is bounded by
        // `max_tool_rounds * (1 + schema_retries)` (finite, non-infinite). Tool calls triggered
        // inside a schema retry round instead decrement the shared remaining retry budget.
        return start_directive(
            config,
            input.merge_tool_results(output, tool_results),
            code_mode,
            schema_retries,
            abort_signal,
            tool_round + 1,
        )
        .await;
    }

    if let Some(rf) = structured {
        if config.read().dry_run {
            config.read().print_markdown(&output)?;
            config.write().after_chat_completion(&input, &output, &[])?;
            return Ok(());
        }
        let mut current_output = output;
        let mut attempt = 0usize;
        loop {
            match rf.validate_raw_output(&current_output) {
                Ok(validated) => {
                    let canonical = serde_json::to_string(&validated)?;
                    println!("{canonical}");
                    config
                        .write()
                        .after_chat_completion(&input, &canonical, &[])?;
                    return Ok(());
                }
                Err(errors) => {
                    if attempt < schema_retries {
                        attempt += 1;
                        eprintln!(
                            "{}",
                            warning_text(&format!(
                                "⚠ {} ({attempt}/{schema_retries}): {}",
                                tr(
                                    "Structured output validation failed, retrying",
                                    "结构化输出校验失败，正在重试"
                                ),
                                errors.join("; ")
                            ))
                        );
                        input.push_extra_messages(vec![
                            Message::new(
                                MessageRole::Assistant,
                                MessageContent::Text(current_output),
                            ),
                            Message::new(
                                MessageRole::User,
                                MessageContent::Text(rf.retry_instruction(&errors)),
                            ),
                        ]);
                        let (next_output, next_tools) = call_chat_completions(
                            &input,
                            false,
                            false,
                            client.as_ref(),
                            abort_signal.clone(),
                        )
                        .await?;
                        if !next_tools.is_empty() {
                            config.write().after_chat_completion(
                                &input,
                                &next_output,
                                &next_tools,
                            )?;
                            let max_rounds = config.read().max_tool_rounds;
                            if max_rounds > 0 && tool_round + 1 >= max_rounds {
                                return Err(coded_err(
                                    AppExitCode::ToolFailed,
                                    anyhow!(
                                        "{}",
                                        tr(
                                            "Reached max_tool_rounds limit before producing structured output.",
                                            "在生成结构化输出前已达到最大工具调用轮数上限 (max_tool_rounds)。"
                                        )
                                    ),
                                ));
                            }
                            let remaining_retries = schema_retries.saturating_sub(attempt);
                            return start_directive(
                                config,
                                input.merge_tool_results(next_output, next_tools),
                                code_mode,
                                remaining_retries,
                                abort_signal,
                                tool_round + 1,
                            )
                            .await;
                        }
                        current_output = next_output;
                    } else {
                        return Err(coded_err(
                            AppExitCode::SchemaValidation,
                            anyhow!(
                                "{}: {}",
                                tr(
                                    "Structured output failed validation after retries",
                                    "结构化输出在重试耗尽后仍未通过校验"
                                ),
                                errors.join("; ")
                            ),
                        ));
                    }
                }
            }
        }
    }

    config
        .write()
        .after_chat_completion(&input, &output, &tool_results)?;

    Ok(())
}

async fn start_interactive(config: &GlobalConfig) -> Result<()> {
    let mut repl: Repl = Repl::init(config)?;
    repl.run().await
}

#[async_recursion::async_recursion]
async fn shell_execute(
    config: &GlobalConfig,
    shell: &Shell,
    mut input: Input,
    abort_signal: AbortSignal,
) -> Result<()> {
    let client = input.create_client()?;
    config.write().before_chat_completion(&input)?;
    let (eval_str, _) =
        call_chat_completions(&input, false, true, client.as_ref(), abort_signal.clone()).await?;

    config
        .write()
        .after_chat_completion(&input, &eval_str, &[])?;
    if eval_str.is_empty() {
        bail!("No command generated");
    }
    if config.read().dry_run {
        config.read().print_markdown(&eval_str)?;
        return Ok(());
    }
    if *IS_STDOUT_TERMINAL {
        let options = [
            ('e', tr("execute", "e执行")),
            ('r', tr("revise", "r修改")),
            ('d', tr("describe", "d解释")),
            ('c', tr("copy", "c复制")),
            ('q', tr("quit", "q退出")),
        ];
        let command = color_text(eval_str.trim(), nu_ansi_term::Color::Rgb(255, 165, 0));
        let first_letter_color = nu_ansi_term::Color::Cyan;
        let prompt_text = options
            .iter()
            .map(|(_, label)| {
                let mut chars = label.chars();
                let first = chars.next().map(|c| c.to_string()).unwrap_or_default();
                let rest: String = chars.collect();
                format!("{}{}", color_text(&first, first_letter_color), rest)
            })
            .collect::<Vec<String>>()
            .join(&dimmed_text(" | "));
        loop {
            println!("{command}");
            let answer_char =
                read_single_key(&['e', 'r', 'd', 'c', 'q'], 'e', &format!("{prompt_text}: "))?;

            match answer_char {
                'e' => {
                    debug!("{} {:?}", shell.cmd, [&shell.arg, &eval_str]);
                    let code = run_command(&shell.cmd, &[&shell.arg, &eval_str], None)?;
                    if code == 0 && config.read().save_shell_history {
                        let _ = append_to_shell_history(&shell.name, &eval_str, code);
                    }
                    process::exit(code);
                }
                'r' => {
                    let revision =
                        Text::new(tr("Enter your revision:", "请输入修改要求：")).prompt()?;
                    let text = format!("{}\n{revision}", input.text());
                    input.set_text(text);
                    return shell_execute(config, shell, input, abort_signal.clone()).await;
                }
                'd' => {
                    let role = config.read().retrieve_role(EXPLAIN_SHELL_ROLE)?;
                    let input = Input::from_str(config, &eval_str, Some(role));
                    if input.stream() {
                        call_chat_completions_streaming(
                            &input,
                            client.as_ref(),
                            abort_signal.clone(),
                        )
                        .await?;
                    } else {
                        call_chat_completions(
                            &input,
                            true,
                            false,
                            client.as_ref(),
                            abort_signal.clone(),
                        )
                        .await?;
                    }
                    println!();
                    continue;
                }
                'c' => {
                    set_text(&eval_str)?;
                    println!(
                        "{}",
                        dimmed_text(&format!(
                            "✓ {}",
                            tr("Copied the command.", "已复制命令到剪贴板。")
                        ))
                    );
                }
                _ => {}
            }
            break;
        }
    } else {
        println!("{eval_str}");
    }
    Ok(())
}

async fn create_input(
    config: &GlobalConfig,
    text: Option<String>,
    file: &[String],
    abort_signal: AbortSignal,
) -> Result<Input> {
    let input = if file.is_empty() {
        Input::from_str(config, &text.unwrap_or_default(), None)
    } else {
        Input::from_files_with_spinner(
            config,
            &text.unwrap_or_default(),
            file.to_vec(),
            None,
            abort_signal,
        )
        .await?
    };
    if input.is_empty() {
        bail!("{}", tr("No input", "没有输入内容"));
    }
    Ok(input)
}

fn handle_cli_completion(config: &Config, complete_args: &[String], complete_list_args: &[String]) {
    if !complete_args.is_empty() {
        let (force_list, rest) = if complete_args[0] == "@list" {
            (true, &complete_args[1..])
        } else {
            (false, complete_args)
        };
        let Some(raw_cur) = rest.first() else {
            return;
        };
        let cur = raw_cur.strip_prefix("cur:").unwrap_or(raw_cur.as_str());
        let prev = &rest[1..];
        let outcome = crate::config::resolve_cli_completion(config, prev, cur, force_list);
        print!("{}", outcome.format_protocol());
    } else if let Some(raw_cur) = complete_list_args.first() {
        let cur = raw_cur.strip_prefix("cur:").unwrap_or(raw_cur.as_str());
        let prev = &complete_list_args[1..];
        let outcome = crate::config::resolve_cli_completion(config, prev, cur, true);
        let out = outcome.format_plain_values();
        if !out.is_empty() {
            println!("{out}");
        }
    }
}

fn print_completions(shell: &str) -> Result<()> {
    let script = match shell.to_ascii_lowercase().as_str() {
        "pwsh" | "powershell" => include_str!("../scripts/completions/aichat-lg.ps1"),
        "bash" => include_str!("../scripts/completions/aichat-lg.bash"),
        "zsh" => include_str!("../scripts/completions/aichat-lg.zsh"),
        "fish" => include_str!("../scripts/completions/aichat-lg.fish"),
        "nu" | "nushell" => include_str!("../scripts/completions/aichat-lg.nu"),
        _ => bail!(
            "{} '{shell}'. {}",
            tr("Unsupported shell", "不支持的 Shell 类型"),
            tr(
                "Supported: pwsh, bash, zsh, fish, nu",
                "支持：pwsh, bash, zsh, fish, nu"
            )
        ),
    };
    print!("{script}");
    Ok(())
}

fn setup_logger(is_serve: bool) -> Result<()> {
    let (log_level, log_path) = Config::log_config(is_serve)?;
    if log_level == LevelFilter::Off {
        return Ok(());
    }
    let crate_name = env!("CARGO_CRATE_NAME");
    let log_filter = match std::env::var(get_env_name("log_filter")) {
        Ok(v) => v,
        Err(_) => match is_serve {
            true => format!("{crate_name}::serve"),
            false => crate_name.into(),
        },
    };
    let config = ConfigBuilder::new()
        .add_filter_allow(log_filter)
        .set_time_format_custom(format_description!(
            "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z"
        ))
        .set_thread_level(LevelFilter::Off)
        .build();
    match log_path {
        None => {
            SimpleLogger::init(log_level, config)?;
        }
        Some(log_path) => {
            ensure_parent_exists(&log_path)?;
            let log_file = std::fs::File::create(log_path)?;
            WriteLogger::init(log_level, config, log_file)?;
        }
    }
    Ok(())
}
