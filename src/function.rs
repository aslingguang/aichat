use crate::{
    config::{Agent, Config, GlobalConfig},
    utils::*,
};

use anyhow::{anyhow, bail, Context, Result};
use futures_util::stream::{self, StreamExt};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::process::Command as TokioCommand;

#[cfg(windows)]
const PATH_SEP: &str = ";";
#[cfg(not(windows))]
const PATH_SEP: &str = ":";

/// Explicit tool invocation target, replacing implicit `cmd_args.len() > 1` checks.
#[derive(Debug, Clone)]
pub enum ToolInvocationKind {
    Global {
        bin_name: String,
    },
    Agent {
        agent_name: String,
        function_name: String,
    },
}

/// Execution context passed to a `ToolExecutor`.
#[derive(Debug, Clone)]
pub struct ToolExecContext {
    pub config: GlobalConfig,
    pub timeout_secs: u64,
    pub fallback_stdout: bool,
    pub error_feedback: bool,
    pub inherit_stdin: bool,
    pub abort_signal: AbortSignal,
}

/// Extension boundary for executing LLM tool calls (local process, MCP, HTTP, built-in, etc.).
#[async_trait::async_trait]
pub trait ToolExecutor: Send + Sync {
    async fn execute(&self, call: &ToolCall, ctx: &ToolExecContext) -> Result<Value>;
}

/// Default local process-based tool executor.
#[derive(Debug, Default)]
pub struct ProcessToolExecutor;

#[async_trait::async_trait]
impl ToolExecutor for ProcessToolExecutor {
    async fn execute(&self, call: &ToolCall, ctx: &ToolExecContext) -> Result<Value> {
        call.eval_with_context(ctx).await
    }
}

pub async fn eval_tool_calls(
    config: &GlobalConfig,
    mut calls: Vec<ToolCall>,
    abort_signal: AbortSignal,
) -> Result<Vec<ToolResult>> {
    let mut output = vec![];
    if calls.is_empty() {
        return Ok(output);
    }
    calls = ToolCall::dedup(calls);

    let (timeout_secs, fallback_stdout, error_feedback, concurrency) = {
        let cfg = config.read();
        (
            cfg.tool_timeout,
            cfg.tool_fallback_stdout,
            cfg.tool_error_feedback,
            cfg.tool_concurrency.max(1),
        )
    };
    let executor = ProcessToolExecutor;
    let is_parallel = calls.len() > 1 && concurrency > 1;
    let ctx = ToolExecContext {
        config: config.clone(),
        timeout_secs,
        fallback_stdout,
        error_feedback,
        inherit_stdin: !is_parallel,
        abort_signal: abort_signal.clone(),
    };

    let results: Vec<Result<(ToolCall, Value)>> = if is_parallel {
        stream::iter(calls.into_iter().map(|call| {
            let ctx = ctx.clone();
            let executor = &executor;
            async move {
                let value = execute_with_feedback(executor, &call, &ctx).await?;
                Ok((call, value))
            }
        }))
        .buffered(concurrency)
        .collect()
        .await
    } else {
        let mut sequential = Vec::with_capacity(calls.len());
        for call in calls {
            if abort_signal.aborted() {
                bail!("Aborted.");
            }
            let res = execute_with_feedback(&executor, &call, &ctx)
                .await
                .map(|value| (call, value));
            sequential.push(res);
        }
        sequential
    };

    let mut is_all_null = true;
    for res in results {
        let (call, mut result) = res?;
        if result.is_null() {
            result = json!("DONE");
        } else {
            is_all_null = false;
        }
        output.push(ToolResult::new(call, result));
    }
    if is_all_null {
        output = vec![];
    }
    Ok(output)
}

async fn execute_with_feedback(
    executor: &dyn ToolExecutor,
    call: &ToolCall,
    ctx: &ToolExecContext,
) -> Result<Value> {
    match executor.execute(call, ctx).await {
        Ok(val) => Ok(val),
        Err(err) => {
            if ctx.abort_signal.aborted() || !ctx.error_feedback {
                return Err(err);
            }
            let err_msg = format!("{err:#}");
            if *IS_STDOUT_TERMINAL {
                println!(
                    "{}",
                    warning_text(&format!("⚠ Tool '{}' failed: {err_msg}", call.name))
                );
            }
            Ok(json!({ "error": err_msg }))
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ToolResult {
    pub call: ToolCall,
    pub output: Value,
}

impl ToolResult {
    pub fn new(call: ToolCall, output: Value) -> Self {
        Self { call, output }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Functions {
    declarations: Vec<FunctionDeclaration>,
}

impl Functions {
    pub fn init(declarations_path: &Path) -> Result<Self> {
        let declarations: Vec<FunctionDeclaration> = if declarations_path.exists() {
            let ctx = || {
                format!(
                    "Failed to load functions at {}",
                    declarations_path.display()
                )
            };
            let content = fs::read_to_string(declarations_path).with_context(ctx)?;
            serde_json::from_str(&content).with_context(ctx)?
        } else {
            vec![]
        };

        Ok(Self { declarations })
    }

    pub fn find(&self, name: &str) -> Option<&FunctionDeclaration> {
        self.declarations.iter().find(|v| v.name == name)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.declarations.iter().any(|v| v.name == name)
    }

    pub fn declarations(&self) -> &[FunctionDeclaration] {
        &self.declarations
    }

    pub fn is_empty(&self) -> bool {
        self.declarations.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionDeclaration {
    pub name: String,
    pub description: String,
    pub parameters: JsonSchema,
    #[serde(skip_serializing, default)]
    pub agent: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonSchema {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub type_value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub properties: Option<IndexMap<String, JsonSchema>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Box<JsonSchema>>,
    #[serde(rename = "anyOf", skip_serializing_if = "Option::is_none")]
    pub any_of: Option<Vec<JsonSchema>>,
    #[serde(rename = "enum", skip_serializing_if = "Option::is_none")]
    pub enum_value: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub required: Option<Vec<String>>,
}

impl JsonSchema {
    pub fn is_empty_properties(&self) -> bool {
        match &self.properties {
            Some(v) => v.is_empty(),
            None => true,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct ToolCall {
    pub name: String,
    pub arguments: Value,
    pub id: Option<String>,
}

type CallConfig = (String, ToolInvocationKind, HashMap<String, String>);

impl ToolCall {
    pub fn dedup(calls: Vec<Self>) -> Vec<Self> {
        let mut new_calls = vec![];
        let mut seen_ids = HashSet::new();

        for call in calls.into_iter().rev() {
            if let Some(id) = &call.id {
                if !seen_ids.contains(id) {
                    seen_ids.insert(id.clone());
                    new_calls.push(call);
                }
            } else {
                new_calls.push(call);
            }
        }

        new_calls.reverse();
        new_calls
    }

    pub fn new(name: String, arguments: Value, id: Option<String>) -> Self {
        Self {
            name,
            arguments,
            id,
        }
    }

    pub async fn eval_with_context(&self, ctx: &ToolExecContext) -> Result<Value> {
        let (call_name, invocation, envs) = match &ctx.config.read().agent {
            Some(agent) => self.extract_call_config_from_agent(&ctx.config, agent)?,
            None => self.extract_call_config_from_config(&ctx.config)?,
        };

        let json_data = if self.arguments.is_object() {
            self.arguments.clone()
        } else if let Some(arguments) = self.arguments.as_str() {
            let arguments: Value = serde_json::from_str(arguments).map_err(|_| {
                anyhow!("The call '{call_name}' has invalid arguments: {arguments}")
            })?;
            arguments
        } else {
            bail!(
                "The call '{call_name}' has invalid arguments: {}",
                self.arguments
            );
        };

        let output = run_llm_function_async(
            invocation,
            json_data.to_string(),
            envs,
            ctx.timeout_secs,
            ctx.fallback_stdout,
            ctx.inherit_stdin,
            ctx.abort_signal.clone(),
        )
        .await?;

        let value = match output {
            Some(contents) => serde_json::from_str(&contents)
                .ok()
                .unwrap_or_else(|| json!({"output": contents})),
            None => Value::Null,
        };

        Ok(value)
    }

    fn extract_call_config_from_agent(
        &self,
        config: &GlobalConfig,
        agent: &Agent,
    ) -> Result<CallConfig> {
        let function_name = self.name.clone();
        match agent.functions().find(&function_name) {
            Some(function) => {
                let agent_name = agent.name().to_string();
                if function.agent {
                    Ok((
                        format!("{agent_name}-{function_name}"),
                        ToolInvocationKind::Agent {
                            agent_name,
                            function_name,
                        },
                        agent.variable_envs(),
                    ))
                } else {
                    Ok((
                        function_name.clone(),
                        ToolInvocationKind::Global {
                            bin_name: function_name,
                        },
                        Default::default(),
                    ))
                }
            }
            None => self.extract_call_config_from_config(config),
        }
    }

    fn extract_call_config_from_config(&self, config: &GlobalConfig) -> Result<CallConfig> {
        let function_name = self.name.clone();
        match config.read().functions.contains(&function_name) {
            true => Ok((
                function_name.clone(),
                ToolInvocationKind::Global {
                    bin_name: function_name,
                },
                Default::default(),
            )),
            false => bail!("Unexpected call: {function_name} {}", self.arguments),
        }
    }
}

pub fn sanitize_param_ident(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for (i, ch) in name.chars().enumerate() {
        if i == 0 && ch.is_ascii_digit() {
            out.push('_');
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "_arg".into()
    } else {
        out
    }
}

fn prepare_function_process(
    invocation: &ToolInvocationKind,
    json_arg: String,
    envs: &mut HashMap<String, String>,
) -> Result<(String, Vec<String>, TempFileGuard, String)> {
    envs.insert("LLM_ARGS".into(), json_arg.clone());
    #[cfg(windows)]
    {
        if std::env::var_os("PYTHONUTF8").is_none() {
            envs.entry("PYTHONUTF8".into())
                .or_insert_with(|| "1".into());
        }
        if std::env::var_os("PYTHONIOENCODING").is_none() {
            envs.entry("PYTHONIOENCODING".into())
                .or_insert_with(|| "utf-8".into());
        }
    }
    let (cmd_name_raw, raw_args, bin_dirs) = match invocation {
        ToolInvocationKind::Agent {
            agent_name,
            function_name,
        } => {
            let mut dirs = vec![];
            let dir = Config::agent_functions_dir(agent_name).join("bin");
            if dir.exists() {
                dirs.push(dir);
            }
            dirs.push(Config::functions_bin_dir());
            (
                agent_name.clone(),
                vec![function_name.clone(), json_arg],
                dirs,
            )
        }
        ToolInvocationKind::Global { bin_name } => (
            bin_name.clone(),
            vec![json_arg],
            vec![Config::functions_bin_dir()],
        ),
    };

    let prompt = format!("Call {cmd_name_raw} {}", raw_args.join(" "));
    let current_path = std::env::var("PATH").context("No PATH environment variable")?;
    let prepend_path = bin_dirs
        .iter()
        .map(|v| format!("{}{PATH_SEP}", v.display()))
        .collect::<Vec<_>>()
        .join("");
    envs.insert("PATH".into(), format!("{prepend_path}{current_path}"));

    let temp_guard = TempFileGuard::new(temp_file("-eval-", ""));
    envs.insert("LLM_OUTPUT".into(), temp_guard.display().to_string());

    let (cmd_name, cmd_args) = resolve_function_invocation(&cmd_name_raw, raw_args, &bin_dirs);

    Ok((cmd_name, cmd_args, temp_guard, prompt))
}

pub async fn run_llm_function_async(
    invocation: ToolInvocationKind,
    json_arg: String,
    mut envs: HashMap<String, String>,
    timeout_secs: u64,
    fallback_stdout: bool,
    inherit_stdin: bool,
    abort_signal: AbortSignal,
) -> Result<Option<String>> {
    let (cmd_name, cmd_args, temp_guard, prompt) =
        prepare_function_process(&invocation, json_arg, &mut envs)?;

    if *IS_STDOUT_TERMINAL {
        println!("{}", dimmed_text(&prompt));
    }

    let mut command = TokioCommand::new(&cmd_name);
    command
        .args(&cmd_args)
        .envs(envs)
        .kill_on_drop(true)
        .stdin(if inherit_stdin {
            Stdio::inherit()
        } else {
            Stdio::null()
        })
        .stderr(Stdio::piped());

    if fallback_stdout {
        command.stdout(Stdio::piped());
    } else {
        command.stdout(Stdio::inherit());
    }

    let child = command
        .spawn()
        .map_err(|err| anyhow!("Unable to run {cmd_name}, {err}"))?;

    let wait_fut = child.wait_with_output();
    let output_res = if timeout_secs > 0 {
        tokio::select! {
            res = tokio::time::timeout(Duration::from_secs(timeout_secs), wait_fut) => {
                match res {
                    Ok(inner) => inner.map_err(|err| anyhow!("Unable to run {cmd_name}, {err}"))?,
                    Err(_) => bail!("Tool call '{cmd_name}' timed out after {timeout_secs}s"),
                }
            }
            _ = wait_abort_signal(&abort_signal) => {
                bail!("Aborted.");
            }
        }
    } else {
        tokio::select! {
            res = wait_fut => res.map_err(|err| anyhow!("Unable to run {cmd_name}, {err}"))?,
            _ = wait_abort_signal(&abort_signal) => {
                bail!("Aborted.");
            }
        }
    };

    let exit_code = output_res.status.code().unwrap_or(-1);
    let stderr_text = String::from_utf8_lossy(&output_res.stderr)
        .trim()
        .to_string();
    if !stderr_text.is_empty() && *IS_STDOUT_TERMINAL {
        eprintln!("{stderr_text}");
    }
    if exit_code != 0 {
        if stderr_text.is_empty() {
            bail!("Tool call exit with {exit_code}");
        } else {
            bail!("Tool call exit with {exit_code}: {stderr_text}");
        }
    }

    let mut output = None;
    if temp_guard.path().exists() {
        let contents =
            fs::read_to_string(temp_guard.path()).context("Failed to retrieve tool call output")?;
        if !contents.is_empty() {
            output = Some(contents);
        }
    }
    if output.is_none() && fallback_stdout {
        let stdout_text = String::from_utf8_lossy(&output_res.stdout)
            .trim()
            .to_string();
        if !stdout_text.is_empty() {
            output = Some(stdout_text);
        }
    }
    Ok(output.map(|text| apply_tool_output_guard(&cmd_name, text)))
}

const TOOL_OUTPUT_WARN_CHARS: usize = 16_384;

fn apply_tool_output_guard(cmd_name: &str, text: String) -> String {
    let max_chars = std::env::var(get_env_name("tool_max_output_chars"))
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|&v| v > 0);
    apply_tool_output_guard_with_limit(cmd_name, text, max_chars)
}

fn apply_tool_output_guard_with_limit(
    cmd_name: &str,
    text: String,
    max_chars: Option<usize>,
) -> String {
    let char_count = text.chars().count();
    if let Some(limit) = max_chars {
        if char_count > limit {
            let truncated: String = text.chars().take(limit).collect();
            let dropped = char_count - limit;
            if *IS_STDOUT_TERMINAL {
                eprintln!(
                    "{}",
                    warning_text(&format!(
                        "⚠ Tool '{cmd_name}' output truncated from {char_count} to {limit} chars (dropped {dropped} chars via {}).",
                        get_env_name("tool_max_output_chars")
                    ))
                );
            }
            return format!(
                "{truncated}\n...[truncated {dropped} chars; raise {} if full output is needed]",
                get_env_name("tool_max_output_chars")
            );
        }
    } else if char_count > TOOL_OUTPUT_WARN_CHARS && *IS_STDOUT_TERMINAL {
        eprintln!(
            "{}",
            warning_text(&format!(
                "⚠ Tool '{cmd_name}' returned {char_count} chars; large tool outputs can slow down or overflow local LLM context (set {} to cap).",
                get_env_name("tool_max_output_chars")
            ))
        );
    }
    text
}

/// Synchronous runner for Agent `_instructions` dynamic hook.
pub fn run_llm_function_sync(
    invocation: ToolInvocationKind,
    json_arg: String,
    mut envs: HashMap<String, String>,
) -> Result<Option<String>> {
    let (cmd_name, cmd_args, temp_guard, prompt) =
        prepare_function_process(&invocation, json_arg, &mut envs)?;

    if *IS_STDOUT_TERMINAL {
        println!("{}", dimmed_text(&prompt));
    }
    let exit_code = run_command(&cmd_name, &cmd_args, Some(envs))
        .map_err(|err| anyhow!("Unable to run {cmd_name}, {err}"))?;
    if exit_code != 0 {
        bail!("Tool call exit with {exit_code}");
    }
    let mut output = None;
    if temp_guard.path().exists() {
        let contents =
            fs::read_to_string(temp_guard.path()).context("Failed to retrieve tool call output")?;
        if !contents.is_empty() {
            output = Some(contents);
        }
    }
    Ok(output)
}

const SCRIPT_EXTENSIONS: &[&str] = &[".py", ".ps1", ".sh", ".js", ".mjs", ".cjs"];

pub fn resolve_function_binary(cmd_name: &str, bin_dirs: &[PathBuf]) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Ok(exts) = std::env::var("PATHEXT") {
            for ext in exts.split(';') {
                if ext.is_empty() {
                    continue;
                }
                let candidate = format!("{cmd_name}{ext}");
                for dir in bin_dirs {
                    let path = dir.join(&candidate);
                    if path.is_file() {
                        return Some(path);
                    }
                }
            }
        }
    }
    for dir in bin_dirs {
        let path = dir.join(cmd_name);
        if path.is_file() {
            return Some(path);
        }
    }
    for ext in SCRIPT_EXTENSIONS {
        let candidate = format!("{cmd_name}{ext}");
        for dir in bin_dirs {
            let path = dir.join(&candidate);
            if path.is_file() {
                return Some(path);
            }
        }
    }
    None
}

fn resolve_function_invocation(
    cmd_name_raw: &str,
    cmd_args: Vec<String>,
    bin_dirs: &[PathBuf],
) -> (String, Vec<String>) {
    // 1. Native executables first (upstream aichat & llm-functions compatible)
    #[cfg(windows)]
    {
        if let Ok(exts) = std::env::var("PATHEXT") {
            for ext in exts.split(';') {
                if ext.is_empty() {
                    continue;
                }
                let candidate = format!("{cmd_name_raw}{ext}");
                for dir in bin_dirs {
                    if dir.join(&candidate).is_file() {
                        return (candidate, cmd_args);
                    }
                }
            }
        }
    }
    for dir in bin_dirs {
        if dir.join(cmd_name_raw).is_file() {
            return (cmd_name_raw.to_string(), cmd_args);
        }
    }

    // 2. Single-file script extensions dispatched automatically to their interpreter
    for ext in SCRIPT_EXTENSIONS {
        let candidate = format!("{cmd_name_raw}{ext}");
        for dir in bin_dirs {
            let script_path = dir.join(&candidate);
            if script_path.is_file() {
                let script_str = script_path.to_string_lossy().to_string();
                return build_script_interpreter_invocation(ext, script_str, cmd_args);
            }
        }
    }

    (cmd_name_raw.to_string(), cmd_args)
}

fn build_script_interpreter_invocation(
    ext: &str,
    script_path: String,
    cmd_args: Vec<String>,
) -> (String, Vec<String>) {
    match ext {
        ".py" => {
            #[cfg(windows)]
            let (prog, mut args) = if which::which("python").is_ok() {
                ("python".to_string(), vec![script_path])
            } else if which::which("py").is_ok() {
                ("py".to_string(), vec!["-3".to_string(), script_path])
            } else {
                ("python".to_string(), vec![script_path])
            };
            #[cfg(not(windows))]
            let (prog, mut args) = if which::which("python3").is_ok() {
                ("python3".to_string(), vec![script_path])
            } else {
                ("python".to_string(), vec![script_path])
            };
            args.extend(cmd_args);
            (prog, args)
        }
        ".ps1" => {
            let prog = if which::which("pwsh").is_ok() {
                "pwsh".to_string()
            } else {
                "powershell".to_string()
            };
            let mut args = vec![
                "-NoProfile".to_string(),
                "-ExecutionPolicy".to_string(),
                "Bypass".to_string(),
                "-File".to_string(),
                script_path,
            ];
            args.extend(cmd_args);
            (prog, args)
        }
        ".sh" => {
            let mut args = vec![script_path];
            args.extend(cmd_args);
            ("bash".to_string(), args)
        }
        ".js" | ".mjs" | ".cjs" => {
            let mut args = vec![script_path];
            args.extend(cmd_args);
            ("node".to_string(), args)
        }
        _ => (script_path, cmd_args),
    }
}

#[cfg(test)]
pub static TEST_FUNCTIONS_DIR_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::RwLock;
    use std::sync::Arc;

    struct FailingExecutor;

    #[async_trait::async_trait]
    impl ToolExecutor for FailingExecutor {
        async fn execute(&self, _call: &ToolCall, _ctx: &ToolExecContext) -> Result<Value> {
            bail!("exit with 1: permission denied")
        }
    }

    #[test]
    fn test_tool_call_dedup_preserves_last_id() {
        let calls = vec![
            ToolCall::new("a".into(), json!({"v": 1}), Some("id1".into())),
            ToolCall::new("b".into(), json!({"v": 2}), Some("id2".into())),
            ToolCall::new("a".into(), json!({"v": 3}), Some("id1".into())),
            ToolCall::new("c".into(), json!({"v": 4}), None),
        ];
        let deduped = ToolCall::dedup(calls);
        assert_eq!(deduped.len(), 3);
        assert_eq!(deduped[0].name, "b");
        assert_eq!(deduped[1].name, "a");
        assert_eq!(deduped[1].arguments, json!({"v": 3}));
        assert_eq!(deduped[2].name, "c");
    }

    #[tokio::test]
    async fn test_execute_with_feedback_returns_error_json_or_propagates() {
        let cfg = Arc::new(RwLock::new(Config::default()));
        let call = ToolCall::new("demo".into(), json!({}), Some("1".into()));

        let ctx_feedback = ToolExecContext {
            config: cfg.clone(),
            timeout_secs: 5,
            fallback_stdout: false,
            error_feedback: true,
            inherit_stdin: false,
            abort_signal: create_abort_signal(),
        };
        let res = execute_with_feedback(&FailingExecutor, &call, &ctx_feedback)
            .await
            .unwrap();
        assert!(res["error"].as_str().unwrap().contains("permission denied"));

        let ctx_strict = ToolExecContext {
            error_feedback: false,
            ..ctx_feedback
        };
        assert!(execute_with_feedback(&FailingExecutor, &call, &ctx_strict)
            .await
            .is_err());
    }

    #[test]
    fn test_temp_file_guard_cleans_up_on_drop() {
        let path = temp_file("-test-guard-", ".tmp");
        {
            let guard = TempFileGuard::new(path.clone());
            fs::write(guard.path(), "hello").unwrap();
            assert!(guard.path().exists());
        }
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn test_run_llm_function_passes_utf8_json_via_llm_args() {
        let _lock = TEST_FUNCTIONS_DIR_LOCK.lock().await;
        let tmp_dir =
            std::env::temp_dir().join(format!("aichat-lg-fn-test-{}", uuid::Uuid::new_v4()));
        let bin_dir = tmp_dir.join("bin");
        fs::create_dir_all(&bin_dir).unwrap();

        #[cfg(windows)]
        let script_path = bin_dir.join("echo_cn.cmd");
        #[cfg(not(windows))]
        let script_path = bin_dir.join("echo_cn");

        #[cfg(windows)]
        let script = "@echo off\r\nchcp 65001 >nul\r\npowershell -NoProfile -Command \"[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false); $a = $env:LLM_ARGS | ConvertFrom-Json; [System.IO.File]::WriteAllText($env:LLM_OUTPUT, ($a.location + ':' + $a.date), [System.Text.UTF8Encoding]::new($false))\"\r\n";
        #[cfg(not(windows))]
        let script = "#!/usr/bin/env bash\nset -euo pipefail\nprintf '%s' \"${LLM_ARGS:-$1}\" > \"$LLM_OUTPUT\"\n";

        fs::write(&script_path, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&script_path, fs::Permissions::from_mode(0o755));
        }

        let env_key = get_env_name("functions_dir");
        let prev = std::env::var(&env_key).ok();
        std::env::set_var(&env_key, &tmp_dir);

        let args_json = json!({"date": "2026-12-10", "location": "北京"}).to_string();
        let res = run_llm_function_async(
            ToolInvocationKind::Global {
                bin_name: "echo_cn".into(),
            },
            args_json,
            HashMap::new(),
            30,
            false,
            false,
            create_abort_signal(),
        )
        .await;

        match prev {
            Some(v) => std::env::set_var(&env_key, v),
            None => std::env::remove_var(&env_key),
        }
        let _ = fs::remove_dir_all(&tmp_dir);

        let out = res.unwrap().unwrap();
        assert!(out.contains("北京"));
        assert!(out.contains("2026-12-10"));
    }

    #[test]
    fn test_apply_tool_output_guard_truncates_utf8_safely() {
        let input = "北京天气晴朗".to_string();
        let kept = apply_tool_output_guard_with_limit("weather", input.clone(), Some(10));
        assert_eq!(kept, input);

        let cut = apply_tool_output_guard_with_limit("weather", input, Some(3));
        assert!(cut.starts_with("北京\n...[truncated 4 chars"));
    }
}
