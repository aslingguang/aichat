use crate::{
    config::{Agent, Config, GlobalConfig},
    tool_script::{
        build_declarative_cli_invocation, check_declarative_command_available,
        detect_python_for_script, is_discoverable_script_path, parse_output_mode,
        parse_script_file, ScriptParseOutcome, ToolLoadWarning,
    },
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
    pin::Pin,
    process::Stdio,
    time::Duration,
};
use tokio::{io::AsyncWrite, process::Command as TokioCommand};

#[cfg(windows)]
const PATH_SEP: &str = ";";
#[cfg(not(windows))]
const PATH_SEP: &str = ":";

/// Output capture policy for a tool.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ToolOutputMode {
    /// Prefer `$LLM_OUTPUT` file; if not written/empty, fall back to captured `stdout`.
    Auto,
    /// Capture `stdout` (still honors `$LLM_OUTPUT` if explicitly written).
    Stdout,
    /// Legacy contract: only read `$LLM_OUTPUT` unless global `tool_fallback_stdout` is enabled.
    #[default]
    File,
}

impl ToolOutputMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Stdout => "stdout",
            Self::File => "file",
        }
    }

    pub fn allows_stdout_fallback(self, global_fallback: bool) -> bool {
        global_fallback || matches!(self, Self::Auto | Self::Stdout)
    }
}

/// Provenance of a loaded tool declaration, binding each declaration directly to its runtime target.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ToolSource {
    /// Auto-discovered script in `functions/tools/` carrying `@tool` or `/// aichat-tool`.
    Script { path: PathBuf },
    /// Pure declarative CLI binding in `functions/tools/<name>.json` with `x_tool.command` (no wrapper script).
    DeclarativeCli { json_path: PathBuf },
    /// Explicit JSON declaration in `functions/tools/<name>.json` without `command`.
    /// When a same-named script exists in `tools/`, `override_script` records it so execution still hits that script.
    ExplicitJson {
        json_path: PathBuf,
        override_script: Option<PathBuf>,
    },
    /// Legacy declaration loaded from `functions/functions.json` (read-only compatibility layer).
    #[default]
    LegacyJson,
    /// External runtime provider (e.g., MCP server).
    #[allow(dead_code)]
    External { provider: String },
}

impl ToolSource {
    pub fn badge(&self) -> String {
        match self {
            Self::Script { path } => {
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| format!(".{e}"))
                    .unwrap_or_default();
                format!("[script {ext}]")
            }
            Self::DeclarativeCli { .. } => "[cli]".into(),
            Self::ExplicitJson {
                override_script: Some(_),
                ..
            } => "[override]".into(),
            Self::ExplicitJson {
                override_script: None,
                ..
            } => "[json]".into(),
            Self::LegacyJson => "[legacy]".into(),
            Self::External { provider } => format!("[{provider}]"),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Script { path } => Some(path.as_path()),
            Self::DeclarativeCli { json_path } => Some(json_path.as_path()),
            Self::ExplicitJson { json_path, .. } => Some(json_path.as_path()),
            Self::LegacyJson | Self::External { .. } => None,
        }
    }
}

/// Explicit tool invocation target, replacing implicit `cmd_args.len() > 1` checks.
#[derive(Debug, Clone)]
pub enum ToolInvocationKind {
    Global {
        bin_name: String,
        script_path: Option<PathBuf>,
        prefer_tools_dir: bool,
        output_mode: ToolOutputMode,
    },
    DeclarativeCli {
        decl: Box<FunctionDeclaration>,
        meta: Box<ToolBuildMeta>,
        base_dir: Option<PathBuf>,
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
            if ctx.abort_signal.aborted() {
                return Err(err);
            }
            if !ctx.error_feedback {
                return Err(coded_err(AppExitCode::ToolFailed, err));
            }
            let err_msg = format!("{err:#}");
            if *IS_STDOUT_TERMINAL {
                eprintln!(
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

/// Output of a single `ToolSourceProvider` (declarations + non-fatal parse diagnostics).
#[derive(Debug, Clone, Default)]
pub struct ToolLoadBatch {
    pub declarations: Vec<FunctionDeclaration>,
    pub warnings: Vec<ToolLoadWarning>,
}

/// Pluggable declaration source (script scan, optional `functions.json` override,
/// per-tool `tools/*.json`, MCP servers, etc.).
pub trait ToolSourceProvider: Send + Sync {
    #[allow(dead_code)]
    fn source_name(&self) -> &str;
    fn load(&self) -> ToolLoadBatch;
}

/// Provider 1 (base layer): scans annotated scripts under `<root>/tools/`.
pub struct ScriptDirProvider {
    pub dir: PathBuf,
}

impl ToolSourceProvider for ScriptDirProvider {
    fn source_name(&self) -> &str {
        "script_dir"
    }

    fn load(&self) -> ToolLoadBatch {
        let mut batch = ToolLoadBatch::default();
        if !self.dir.is_dir() {
            return batch;
        }
        let entries = match fs::read_dir(&self.dir) {
            Ok(rd) => rd,
            Err(err) => {
                batch.warnings.push(ToolLoadWarning {
                    path: self.dir.clone(),
                    line: None,
                    message: format!("Failed to read tools dir: {err}"),
                });
                return batch;
            }
        };
        let mut script_paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_discoverable_script_path(p))
            .collect();
        script_paths.sort();

        for path in script_paths {
            match parse_script_file(&path) {
                ScriptParseOutcome::NotATool => {}
                ScriptParseOutcome::Invalid(w) => {
                    warn!("Invalid script tool declaration: {w}");
                    batch.warnings.push(w);
                }
                ScriptParseOutcome::Parsed(decl) => {
                    batch.declarations.push(*decl);
                }
            }
        }
        batch
    }
}

/// Provider 2 (optional override): `<root>/functions.json`.
/// If absent, produces an empty batch (pure scan). If present, overlays by tool name.
pub struct OverrideJsonFileProvider {
    pub path: PathBuf,
}

impl ToolSourceProvider for OverrideJsonFileProvider {
    fn source_name(&self) -> &str {
        "override_json_file"
    }

    fn load(&self) -> ToolLoadBatch {
        let mut batch = ToolLoadBatch::default();
        if !self.path.exists() {
            return batch;
        }
        let content = match fs::read_to_string(&self.path) {
            Ok(c) => c,
            Err(err) => {
                batch.warnings.push(ToolLoadWarning {
                    path: self.path.clone(),
                    line: None,
                    message: format!("Failed to read functions file: {err}"),
                });
                return batch;
            }
        };
        let trimmed = content.trim();
        if trimmed.is_empty() {
            return batch;
        }
        let parsed: Vec<FunctionDeclaration> = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(err) => {
                let w = ToolLoadWarning {
                    path: self.path.clone(),
                    line: Some(err.line()),
                    message: format!("Invalid JSON declaration: {err}"),
                };
                warn!("Invalid JSON declaration: {w}");
                batch.warnings.push(w);
                return batch;
            }
        };
        for mut decl in parsed {
            let explicit_output = decl
                .tool_meta
                .as_ref()
                .and_then(|m| m.output.as_deref())
                .and_then(|s| parse_output_mode(s).ok());
            if decl
                .tool_meta
                .as_ref()
                .and_then(|m| m.effective_command())
                .is_some()
            {
                decl.source = ToolSource::DeclarativeCli {
                    json_path: self.path.clone(),
                };
                decl.output_mode = explicit_output.unwrap_or(ToolOutputMode::Auto);
            } else {
                decl.source = ToolSource::LegacyJson;
                decl.output_mode = explicit_output.unwrap_or(ToolOutputMode::File);
            }
            batch.declarations.push(decl);
        }
        batch
    }
}

/// Provider 3 (highest local priority): per-tool `<root>/tools/*.json` files.
pub struct SplitJsonDirProvider {
    pub dir: PathBuf,
}

impl ToolSourceProvider for SplitJsonDirProvider {
    fn source_name(&self) -> &str {
        "split_json_dir"
    }

    fn load(&self) -> ToolLoadBatch {
        let mut batch = ToolLoadBatch::default();
        if !self.dir.is_dir() {
            return batch;
        }
        let entries = match fs::read_dir(&self.dir) {
            Ok(rd) => rd,
            Err(err) => {
                batch.warnings.push(ToolLoadWarning {
                    path: self.dir.clone(),
                    line: None,
                    message: format!("Failed to read tools dir: {err}"),
                });
                return batch;
            }
        };
        let mut json_paths: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|ext| ext.to_str())
                        .map(|ext| ext.eq_ignore_ascii_case("json"))
                        .unwrap_or(false)
            })
            .collect();
        json_paths.sort();

        for path in json_paths {
            let content = match fs::read_to_string(&path) {
                Ok(c) => c,
                Err(err) => {
                    batch.warnings.push(ToolLoadWarning {
                        path: path.clone(),
                        line: None,
                        message: format!("Failed to read tool declaration: {err}"),
                    });
                    continue;
                }
            };
            let trimmed = content.trim();
            if trimmed.is_empty() {
                continue;
            }
            let parsed_res: std::result::Result<Vec<FunctionDeclaration>, serde_json::Error> =
                if trimmed.starts_with('[') {
                    serde_json::from_str(trimmed)
                } else {
                    serde_json::from_str(trimmed).map(|single| vec![single])
                };
            let loaded = match parsed_res {
                Ok(v) => v,
                Err(err) => {
                    let w = ToolLoadWarning {
                        path: path.clone(),
                        line: Some(err.line()),
                        message: format!("Invalid JSON declaration: {err}"),
                    };
                    warn!("Invalid JSON declaration: {w}");
                    batch.warnings.push(w);
                    continue;
                }
            };
            for mut decl in loaded {
                let explicit_output = decl
                    .tool_meta
                    .as_ref()
                    .and_then(|m| m.output.as_deref())
                    .and_then(|s| parse_output_mode(s).ok());
                if decl
                    .tool_meta
                    .as_ref()
                    .and_then(|m| m.effective_command())
                    .is_some()
                {
                    decl.source = ToolSource::DeclarativeCli {
                        json_path: path.clone(),
                    };
                    decl.output_mode = explicit_output.unwrap_or(ToolOutputMode::Auto);
                } else {
                    let companion = find_companion_script(&self.dir, &decl.name);
                    let default_mode = if companion.is_some() {
                        ToolOutputMode::Auto
                    } else {
                        ToolOutputMode::File
                    };
                    decl.source = ToolSource::ExplicitJson {
                        json_path: path.clone(),
                        override_script: companion,
                    };
                    decl.output_mode = explicit_output.unwrap_or(default_mode);
                }
                batch.declarations.push(decl);
            }
        }
        batch
    }
}

#[derive(Debug, Clone, Default)]
pub struct Functions {
    declarations: Vec<FunctionDeclaration>,
    warnings: Vec<ToolLoadWarning>,
}

impl Functions {
    /// Merge declarations from an ordered list of providers (later providers override earlier ones by `name`).
    pub fn from_providers(providers: &[&dyn ToolSourceProvider]) -> Self {
        let mut funcs = Self::default();
        for provider in providers {
            funcs.merge(provider.load());
        }
        funcs
    }

    /// Merge another `ToolLoadBatch` (e.g., an MCP server or agent-scoped provider) on top of this registry.
    /// When a JSON override replaces a scanned script of the same name without specifying `x_tool.command`,
    /// it inherits the script's path so execution continues to invoke that script.
    pub fn merge(&mut self, batch: ToolLoadBatch) {
        self.warnings.extend(batch.warnings);
        for mut decl in batch.declarations {
            if let Some(pos) = self.declarations.iter().position(|d| d.name == decl.name) {
                let prev_script = match &self.declarations[pos].source {
                    ToolSource::Script { path } => Some(path.clone()),
                    ToolSource::ExplicitJson {
                        override_script: Some(path),
                        ..
                    } => Some(path.clone()),
                    _ => None,
                };
                if let Some(script_path) = prev_script {
                    match &mut decl.source {
                        ToolSource::ExplicitJson {
                            override_script, ..
                        } => {
                            if override_script.is_none() {
                                *override_script = Some(script_path);
                                if decl
                                    .tool_meta
                                    .as_ref()
                                    .and_then(|m| m.output.as_deref())
                                    .is_none()
                                {
                                    decl.output_mode = ToolOutputMode::Auto;
                                }
                            }
                        }
                        ToolSource::LegacyJson => {
                            let json_path = self.declarations[pos]
                                .source
                                .path()
                                .and_then(|p| p.parent())
                                .and_then(|p| p.parent())
                                .map(|root| root.join("functions.json"))
                                .unwrap_or_else(|| PathBuf::from("functions.json"));
                            decl.source = ToolSource::ExplicitJson {
                                json_path,
                                override_script: Some(script_path),
                            };
                            if decl
                                .tool_meta
                                .as_ref()
                                .and_then(|m| m.output.as_deref())
                                .is_none()
                            {
                                decl.output_mode = ToolOutputMode::Auto;
                            }
                        }
                        _ => {}
                    }
                }
                self.declarations[pos] = decl;
            } else {
                self.declarations.push(decl);
            }
        }
    }

    /// Load a functions scope directory (`<dir>/tools/` scripts + optional `<dir>/functions.json`
    /// override + `<dir>/tools/*.json` overrides). Used identically for global & agent scopes.
    pub fn init_dir(functions_dir: &Path) -> Result<Self> {
        let tools_dir = functions_dir.join("tools");
        let override_file = functions_dir.join("functions.json");
        let p_scripts = ScriptDirProvider {
            dir: tools_dir.clone(),
        };
        let p_override = OverrideJsonFileProvider {
            path: override_file,
        };
        let p_split = SplitJsonDirProvider { dir: tools_dir };
        Ok(Self::from_providers(&[&p_scripts, &p_override, &p_split]))
    }

    /// Load tool declarations given a `functions.json` path (and its sibling `tools/` directory).
    /// Precedence (highest wins):
    /// 1. `<parent>/tools/*.json` (declarative CLI bindings or per-tool overrides)
    /// 2. `<declarations_path>` (`functions.json`, optional override / upstream legacy)
    /// 3. `<parent>/tools/*.{py,ps1,sh,js,mjs,cjs,cmd,bat}` carrying `@tool` or `/// aichat-tool`
    #[allow(dead_code)]
    pub fn init(declarations_path: &Path) -> Result<Self> {
        let tools_dir = declarations_path
            .parent()
            .map(|p| p.join("tools"))
            .unwrap_or_else(|| PathBuf::from("tools"));
        let p_scripts = ScriptDirProvider {
            dir: tools_dir.clone(),
        };
        let p_override = OverrideJsonFileProvider {
            path: declarations_path.to_path_buf(),
        };
        let p_split = SplitJsonDirProvider { dir: tools_dir };
        Ok(Self::from_providers(&[&p_scripts, &p_override, &p_split]))
    }

    /// Print any declaration/script header parse errors to `stderr` immediately on load so
    /// broken tools never vanish silently.
    pub fn report_warnings_to_stderr(&self) {
        for w in &self.warnings {
            eprintln!(
                "{}",
                warning_text(&format!("✗ Tool declaration parse error: {w}"))
            );
        }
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

    pub fn warnings(&self) -> &[ToolLoadWarning] {
        &self.warnings
    }

    pub fn is_empty(&self) -> bool {
        self.declarations.is_empty()
    }
}

fn find_companion_script(tools_dir: &Path, name: &str) -> Option<PathBuf> {
    for ext in crate::tool_script::DISCOVERABLE_SCRIPT_EXTS {
        let p = tools_dir.join(format!("{name}{ext}"));
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Declarative CLI execution metadata persisted alongside a tool declaration under `x_tool`.
/// Never serialized into LLM API payloads (`FunctionDeclaration::tool_meta` uses `skip_serializing`).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolBuildMeta {
    /// Target executable or script command (e.g. `D:\tools\weather.py`, `rg --color never`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Legacy alias for `command` (read transparently for backward compatibility).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_cmd: Option<String>,
    /// Optional explicit interpreter binary/command prepended before `command`
    /// (e.g. `D:\envs\mytool\.venv\Scripts\python.exe` or `pwsh -NoProfile`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interpreter: Option<String>,
    /// Extra fixed arguments appended after `command` before mapped parameters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// Optional working directory (absolute or relative to the tool JSON file directory).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// Parameter name -> CLI option/flag mapping (e.g. `-p`, `--days`, `--k=`, `!--no-cache`).
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub cli_flags: IndexMap<String, String>,
    /// Optional parameter name whose value is piped to process `stdin` instead of argv.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdin_param: Option<String>,
    /// Optional static environment variables injected into the child process.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub env: IndexMap<String, String>,
    /// Optional output mode: `auto` (default), `stdout`, or `file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Legacy field kept for lossless deserialization of older declarations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skeleton_lang: Option<String>,
}

impl ToolBuildMeta {
    pub fn effective_command(&self) -> Option<&str> {
        self.command
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                self.target_cmd
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
    }

    pub fn is_empty(&self) -> bool {
        self.effective_command().is_none()
            && self.interpreter.is_none()
            && self.args.is_empty()
            && self.cwd.is_none()
            && self.cli_flags.is_empty()
            && self.stdin_param.is_none()
            && self.env.is_empty()
            && self.output.is_none()
            && self.skeleton_lang.is_none()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionDeclaration {
    pub name: String,
    pub description: String,
    pub parameters: JsonSchema,
    #[serde(skip_serializing, default)]
    pub agent: bool,
    #[serde(rename = "x_tool", default, skip_serializing)]
    pub tool_meta: Option<ToolBuildMeta>,
    #[serde(skip)]
    pub source: ToolSource,
    #[serde(skip)]
    pub output_mode: ToolOutputMode,
}

/// On-disk representation used when writing per-tool declaration files (`functions/tools/<name>.json`)
/// or updating legacy `functions.json`, preserving `x_tool` while keeping LLM request payloads clean.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredFunctionDeclaration {
    pub name: String,
    pub description: String,
    pub parameters: JsonSchema,
    #[serde(rename = "x_tool", default, skip_serializing_if = "Option::is_none")]
    pub tool_meta: Option<ToolBuildMeta>,
}

impl From<&FunctionDeclaration> for StoredFunctionDeclaration {
    fn from(d: &FunctionDeclaration) -> Self {
        let tool_meta = d.tool_meta.clone().filter(|m| !m.is_empty());
        Self {
            name: d.name.clone(),
            description: d.description.clone(),
            parameters: d.parameters.clone(),
            tool_meta,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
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
    /// Lossless passthrough for arbitrary JSON Schema keywords (`$ref`, `$defs`,
    /// `additionalProperties`, `format`, `oneOf`, `allOf`, `pattern`, etc.).
    #[serde(flatten, default, skip_serializing_if = "IndexMap::is_empty")]
    pub extra: IndexMap<String, Value>,
    /// Verbatim raw JSON Schema passthrough (e.g. MCP `inputSchema`).
    /// When present, serialization emits this value unchanged instead of structured fields.
    #[serde(skip)]
    pub raw_schema: Option<Value>,
}

impl Serialize for JsonSchema {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        if let Some(raw) = &self.raw_schema {
            return raw.serialize(serializer);
        }
        #[derive(Serialize)]
        struct JsonSchemaFields<'a> {
            #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
            type_value: &'a Option<String>,
            #[serde(skip_serializing_if = "Option::is_none")]
            description: &'a Option<String>,
            #[serde(skip_serializing_if = "Option::is_none")]
            properties: &'a Option<IndexMap<String, JsonSchema>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            items: &'a Option<Box<JsonSchema>>,
            #[serde(rename = "anyOf", skip_serializing_if = "Option::is_none")]
            any_of: &'a Option<Vec<JsonSchema>>,
            #[serde(rename = "enum", skip_serializing_if = "Option::is_none")]
            enum_value: &'a Option<Vec<String>>,
            #[serde(skip_serializing_if = "Option::is_none")]
            default: &'a Option<Value>,
            #[serde(skip_serializing_if = "Option::is_none")]
            required: &'a Option<Vec<String>>,
            #[serde(flatten)]
            extra: &'a IndexMap<String, Value>,
        }
        let fields = JsonSchemaFields {
            type_value: &self.type_value,
            description: &self.description,
            properties: &self.properties,
            items: &self.items,
            any_of: &self.any_of,
            enum_value: &self.enum_value,
            default: &self.default,
            required: &self.required,
            extra: &self.extra,
        };
        fields.serialize(serializer)
    }
}

impl JsonSchema {
    /// Construct a `JsonSchema` from an arbitrary raw JSON Schema (such as an MCP tool's
    /// `inputSchema`), preserving the exact original JSON value for lossless LLM emission while
    /// still parsing structured fields when possible for local inspection/testing.
    #[allow(dead_code)]
    pub fn from_raw_schema(raw: Value) -> Self {
        let mut schema = serde_json::from_value::<JsonSchema>(raw.clone()).unwrap_or_default();
        schema.raw_schema = Some(raw);
        schema
    }

    pub fn is_empty_properties(&self) -> bool {
        if let Some(raw) = &self.raw_schema {
            if let Some(obj) = raw.as_object() {
                if obj.contains_key("$ref")
                    || obj.contains_key("oneOf")
                    || obj.contains_key("allOf")
                    || obj.contains_key("anyOf")
                {
                    return false;
                }
                return obj
                    .get("properties")
                    .and_then(|v| v.as_object())
                    .map(|m| m.is_empty())
                    .unwrap_or(true);
            }
            return false;
        }
        if self.any_of.is_some()
            || self.extra.contains_key("$ref")
            || self.extra.contains_key("oneOf")
            || self.extra.contains_key("allOf")
        {
            return false;
        }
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
                        invocation_from_declaration(function),
                        agent.variable_envs(),
                    ))
                }
            }
            None => self.extract_call_config_from_config(config),
        }
    }

    fn extract_call_config_from_config(&self, config: &GlobalConfig) -> Result<CallConfig> {
        let function_name = self.name.clone();
        let cfg = config.read();
        match cfg.functions.find(&function_name) {
            Some(function) => Ok((
                function_name,
                invocation_from_declaration(function),
                Default::default(),
            )),
            None => bail!("Unexpected call: {function_name} {}", self.arguments),
        }
    }
}

fn invocation_from_declaration(decl: &FunctionDeclaration) -> ToolInvocationKind {
    match &decl.source {
        ToolSource::DeclarativeCli { json_path } => {
            if let Some(meta) = decl.tool_meta.clone() {
                return ToolInvocationKind::DeclarativeCli {
                    decl: Box::new(decl.clone()),
                    meta: Box::new(meta),
                    base_dir: json_path.parent().map(Path::to_path_buf),
                };
            }
            ToolInvocationKind::Global {
                bin_name: decl.name.clone(),
                script_path: None,
                prefer_tools_dir: true,
                output_mode: decl.output_mode,
            }
        }
        ToolSource::Script { path } => ToolInvocationKind::Global {
            bin_name: decl.name.clone(),
            script_path: Some(path.clone()),
            prefer_tools_dir: true,
            output_mode: decl.output_mode,
        },
        ToolSource::ExplicitJson {
            override_script, ..
        } => ToolInvocationKind::Global {
            bin_name: decl.name.clone(),
            script_path: override_script.clone(),
            prefer_tools_dir: true,
            output_mode: decl.output_mode,
        },
        ToolSource::LegacyJson | ToolSource::External { .. } => ToolInvocationKind::Global {
            bin_name: decl.name.clone(),
            script_path: None,
            prefer_tools_dir: false,
            output_mode: decl.output_mode,
        },
    }
}

#[allow(dead_code)]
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

fn inject_common_envs(envs: &mut HashMap<String, String>, json_arg: &str) -> TempFileGuard {
    envs.insert("LLM_ARGS".into(), json_arg.to_string());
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
    let temp_guard = TempFileGuard::new(temp_file("-eval-", ""));
    envs.insert("LLM_OUTPUT".into(), temp_guard.display().to_string());
    temp_guard
}

fn prepare_function_process(
    invocation: &ToolInvocationKind,
    json_arg: String,
    envs: &mut HashMap<String, String>,
) -> Result<(String, Vec<String>, TempFileGuard, String, ToolOutputMode)> {
    let temp_guard = inject_common_envs(envs, &json_arg);
    let (cmd_name_raw, raw_args, bin_dirs, direct_script, output_mode) = match invocation {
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
                None,
                ToolOutputMode::File,
            )
        }
        ToolInvocationKind::Global {
            bin_name,
            script_path,
            prefer_tools_dir,
            output_mode,
        } => {
            let dirs = if *prefer_tools_dir {
                vec![Config::functions_tools_dir(), Config::functions_bin_dir()]
            } else {
                vec![Config::functions_bin_dir(), Config::functions_tools_dir()]
            };
            (
                bin_name.clone(),
                vec![json_arg],
                dirs,
                script_path.clone(),
                *output_mode,
            )
        }
        ToolInvocationKind::DeclarativeCli { .. } => {
            bail!("DeclarativeCli tools must be executed via run_llm_function_async")
        }
    };

    let prompt = format!("Call {cmd_name_raw} {}", raw_args.join(" "));
    let current_path = std::env::var("PATH").context("No PATH environment variable")?;
    let prepend_path = bin_dirs
        .iter()
        .map(|v| format!("{}{PATH_SEP}", v.display()))
        .collect::<Vec<_>>()
        .join("");
    envs.insert("PATH".into(), format!("{prepend_path}{current_path}"));

    let (cmd_name, cmd_args) = if let Some(script) = direct_script {
        build_direct_script_invocation(&script, raw_args)
    } else {
        resolve_function_invocation(&cmd_name_raw, raw_args, &bin_dirs)
    };

    Ok((cmd_name, cmd_args, temp_guard, prompt, output_mode))
}

async fn write_stdin_bytes(
    mut stdin: tokio::process::ChildStdin,
    bytes: &[u8],
) -> std::io::Result<()> {
    let mut written = 0;
    while written < bytes.len() {
        let n = std::future::poll_fn(|cx| Pin::new(&mut stdin).poll_write(cx, &bytes[written..]))
            .await?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "failed to write full stdin payload",
            ));
        }
        written += n;
    }
    std::future::poll_fn(|cx| Pin::new(&mut stdin).poll_shutdown(cx)).await
}

#[allow(clippy::too_many_arguments)]
async fn run_declarative_cli_async(
    decl: &FunctionDeclaration,
    meta: &ToolBuildMeta,
    base_dir: Option<&Path>,
    json_arg: String,
    mut envs: HashMap<String, String>,
    timeout_secs: u64,
    global_fallback_stdout: bool,
    inherit_stdin: bool,
    abort_signal: AbortSignal,
) -> Result<Option<String>> {
    let args_val: Value = serde_json::from_str(&json_arg)
        .with_context(|| format!("Invalid JSON arguments for '{}'", decl.name))?;
    let empty_map = serde_json::Map::new();
    let args_obj = args_val.as_object().unwrap_or(&empty_map);

    let inv = build_declarative_cli_invocation(decl, meta, args_obj, base_dir)?;
    let temp_guard = inject_common_envs(&mut envs, &json_arg);
    for (k, v) in inv.extra_envs {
        envs.insert(k, v);
    }

    let prompt = format!("Call {} {}", decl.name, json_arg);
    if *IS_STDOUT_TERMINAL {
        eprintln!("{}", dimmed_text(&prompt));
    }

    let effective_fallback_stdout = inv
        .output_mode
        .allows_stdout_fallback(global_fallback_stdout);

    let mut command = TokioCommand::new(&inv.program);
    command
        .args(&inv.args)
        .envs(envs)
        .kill_on_drop(true)
        .stderr(Stdio::piped());

    if let Some(ref cwd) = inv.cwd {
        command.current_dir(cwd);
    }
    if inv.stdin_data.is_some() {
        command.stdin(Stdio::piped());
    } else if inherit_stdin {
        command.stdin(Stdio::inherit());
    } else {
        command.stdin(Stdio::null());
    }
    if effective_fallback_stdout {
        command.stdout(Stdio::piped());
    } else {
        command.stdout(Stdio::inherit());
    }

    let mut child = command.spawn().map_err(|err| {
        anyhow!(
            "Unable to run {} (tool '{}'): {err}",
            inv.program,
            decl.name
        )
    })?;

    if let Some(stdin_payload) = inv.stdin_data {
        if let Some(stdin) = child.stdin.take() {
            let _ = write_stdin_bytes(stdin, stdin_payload.as_bytes()).await;
        }
    }

    collect_child_output(
        &decl.name,
        child,
        &temp_guard,
        timeout_secs,
        effective_fallback_stdout,
        abort_signal,
    )
    .await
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
    if let ToolInvocationKind::DeclarativeCli {
        decl,
        meta,
        base_dir,
    } = invocation
    {
        return run_declarative_cli_async(
            &decl,
            &meta,
            base_dir.as_deref(),
            json_arg,
            envs,
            timeout_secs,
            fallback_stdout,
            inherit_stdin,
            abort_signal,
        )
        .await;
    }

    let (cmd_name, cmd_args, temp_guard, prompt, output_mode) =
        prepare_function_process(&invocation, json_arg, &mut envs)?;

    if *IS_STDOUT_TERMINAL {
        eprintln!("{}", dimmed_text(&prompt));
    }

    let effective_fallback_stdout = output_mode.allows_stdout_fallback(fallback_stdout);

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

    if effective_fallback_stdout {
        command.stdout(Stdio::piped());
    } else {
        command.stdout(Stdio::inherit());
    }

    let child = command
        .spawn()
        .map_err(|err| anyhow!("Unable to run {cmd_name}, {err}"))?;

    collect_child_output(
        &cmd_name,
        child,
        &temp_guard,
        timeout_secs,
        effective_fallback_stdout,
        abort_signal,
    )
    .await
}

async fn collect_child_output(
    label: &str,
    child: tokio::process::Child,
    temp_guard: &TempFileGuard,
    timeout_secs: u64,
    fallback_stdout: bool,
    abort_signal: AbortSignal,
) -> Result<Option<String>> {
    let wait_fut = child.wait_with_output();
    let output_res = if timeout_secs > 0 {
        tokio::select! {
            res = tokio::time::timeout(Duration::from_secs(timeout_secs), wait_fut) => {
                match res {
                    Ok(inner) => inner.map_err(|err| anyhow!("Unable to run {label}, {err}"))?,
                    Err(_) => bail!("Tool call '{label}' timed out after {timeout_secs}s"),
                }
            }
            _ = wait_abort_signal(&abort_signal) => {
                bail!("Aborted.");
            }
        }
    } else {
        tokio::select! {
            res = wait_fut => res.map_err(|err| anyhow!("Unable to run {label}, {err}"))?,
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
    Ok(output.map(|text| apply_tool_output_guard(label, text)))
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
    let (cmd_name, cmd_args, temp_guard, prompt, _) =
        prepare_function_process(&invocation, json_arg, &mut envs)?;

    if *IS_STDOUT_TERMINAL {
        eprintln!("{}", dimmed_text(&prompt));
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

/// Check whether a loaded `FunctionDeclaration` has a runnable execution target.
pub fn is_declaration_runnable(decl: &FunctionDeclaration, search_dirs: &[PathBuf]) -> bool {
    match &decl.source {
        ToolSource::DeclarativeCli { json_path } => decl
            .tool_meta
            .as_ref()
            .and_then(|m| {
                m.effective_command().map(|cmd| {
                    check_declarative_command_available(
                        cmd,
                        m.interpreter.as_deref(),
                        json_path.parent(),
                    )
                })
            })
            .unwrap_or(false),
        ToolSource::Script { path } => path.is_file(),
        ToolSource::ExplicitJson {
            override_script: Some(path),
            ..
        } => path.is_file(),
        ToolSource::ExplicitJson {
            override_script: None,
            ..
        }
        | ToolSource::LegacyJson => resolve_function_binary(&decl.name, search_dirs).is_some(),
        ToolSource::External { .. } => true,
    }
}

fn build_direct_script_invocation(
    script_path: &Path,
    cmd_args: Vec<String>,
) -> (String, Vec<String>) {
    let ext = script_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{}", e.to_ascii_lowercase()))
        .unwrap_or_default();
    let script_str = script_path.to_string_lossy().to_string();
    if ext == ".cmd" || ext == ".bat" {
        #[cfg(windows)]
        {
            let mut args = vec!["/C".to_string(), script_str];
            args.extend(cmd_args);
            return ("cmd".to_string(), args);
        }
        #[cfg(not(windows))]
        {
            return (script_str, cmd_args);
        }
    }
    if SCRIPT_EXTENSIONS.contains(&ext.as_str()) {
        return build_script_interpreter_invocation(&ext, script_str, cmd_args);
    }
    (script_str, cmd_args)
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
            let py = detect_python_for_script(Path::new(&script_path));
            let mut args = Vec::with_capacity(cmd_args.len() + 2);
            if py == "py" {
                args.push("-3".to_string());
            }
            args.push(script_path);
            args.extend(cmd_args);
            (py, args)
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
        let err = execute_with_feedback(&FailingExecutor, &call, &ctx_strict)
            .await
            .unwrap_err();
        let (code, _) = classify_error(&err, None, crate::client::is_transient_error);
        assert_eq!(code, AppExitCode::ToolFailed);
    }

    #[tokio::test]
    async fn test_tool_error_feedback_false_maps_to_exit_code_5_with_negative_controls() {
        let cfg = Arc::new(RwLock::new(Config::default()));
        let call = ToolCall::new("demo_tool".into(), json!({}), Some("call_1".into()));

        // Positive case: `tool_error_feedback = false` propagates an error mapped to exit code 5.
        let ctx_strict = ToolExecContext {
            config: cfg.clone(),
            timeout_secs: 5,
            fallback_stdout: false,
            error_feedback: false,
            inherit_stdin: false,
            abort_signal: create_abort_signal(),
        };
        let strict_err = execute_with_feedback(&FailingExecutor, &call, &ctx_strict)
            .await
            .unwrap_err();
        let (strict_code, silent) =
            classify_error(&strict_err, None, crate::client::is_transient_error);
        assert_eq!(strict_code, AppExitCode::ToolFailed);
        assert_eq!(strict_code.as_u8(), 5);
        assert!(!silent);

        // Negative control 1: `tool_error_feedback = true` returns JSON error payload instead of exit code 5.
        let ctx_feedback = ToolExecContext {
            error_feedback: true,
            ..ctx_strict.clone()
        };
        let feedback_res = execute_with_feedback(&FailingExecutor, &call, &ctx_feedback).await;
        assert!(
            feedback_res.is_ok(),
            "error_feedback=true must not fail with exit code 5"
        );
        assert!(feedback_res.unwrap()["error"]
            .as_str()
            .unwrap()
            .contains("permission denied"));

        // Negative control 2: when aborted (Ctrl+C), exit code 130 takes precedence over exit code 5.
        let aborted_signal = create_abort_signal();
        aborted_signal.set_ctrlc();
        let ctx_aborted = ToolExecContext {
            abort_signal: aborted_signal.clone(),
            ..ctx_strict
        };
        let aborted_err = execute_with_feedback(&FailingExecutor, &call, &ctx_aborted)
            .await
            .unwrap_err();
        let (aborted_code, _) = classify_error(
            &aborted_err,
            Some(&aborted_signal),
            crate::client::is_transient_error,
        );
        assert_eq!(aborted_code, AppExitCode::Interrupted);
        assert_eq!(aborted_code.as_u8(), 130);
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
                script_path: None,
                prefer_tools_dir: false,
                output_mode: ToolOutputMode::File,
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
        let input = "北京市天气晴朗".to_string();
        let kept = apply_tool_output_guard_with_limit("weather", input.clone(), Some(10));
        assert_eq!(kept, input);

        let cut = apply_tool_output_guard_with_limit("weather", input, Some(3));
        assert!(cut.starts_with("北京市\n...[truncated 4 chars"));
    }

    #[test]
    fn test_functions_init_precedence_and_no_x_tool_leak() {
        let tmp_dir =
            std::env::temp_dir().join(format!("aichat-lg-split-fn-{}", uuid::Uuid::new_v4()));
        let tools_dir = tmp_dir.join("tools");
        fs::create_dir_all(&tools_dir).unwrap();
        let legacy_path = tmp_dir.join("functions.json");

        // Layer 1: Legacy functions.json
        fs::write(
            &legacy_path,
            serde_json::to_string_pretty(&json!([
                {
                    "name": "legacy_only",
                    "description": "from legacy",
                    "parameters": { "type": "object", "properties": {} }
                },
                {
                    "name": "weather",
                    "description": "old weather",
                    "parameters": { "type": "object", "properties": {} }
                }
            ]))
            .unwrap(),
        )
        .unwrap();

        // Layer 2: Auto-discovered @tool scripts + unmarked helper + invalid @tool
        fs::write(
            tools_dir.join("ping_script.py"),
            "#!/usr/bin/env python3\n# @tool Ping a host\n# @param host: str! Hostname\nprint('ok')\n",
        )
        .unwrap();
        fs::write(
            tools_dir.join("helper_not_tool.py"),
            "def add(a, b): return a + b\n",
        )
        .unwrap();
        fs::write(
            tools_dir.join("bad_header.py"),
            "# @tool\n# @param x: nope invalid\n",
        )
        .unwrap();

        // Layer 3: Explicit JSON (declarative CLI overrides legacy `weather`)
        fs::write(
            tools_dir.join("weather.json"),
            serde_json::to_string_pretty(&json!({
                "name": "weather",
                "description": "new weather",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "city": { "type": "string", "description": "City" },
                        "days": { "type": "integer", "description": "Days", "default": 3 }
                    },
                    "required": ["city"]
                },
                "x_tool": {
                    "command": "D:\\tools\\weather.py",
                    "cli_flags": { "days": "--days" }
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let funcs = Functions::init(&legacy_path).unwrap();
        assert_eq!(funcs.declarations().len(), 3);
        assert_eq!(funcs.warnings().len(), 1);
        assert!(funcs.find("helper_not_tool").is_none());

        let legacy = funcs.find("legacy_only").unwrap();
        assert_eq!(legacy.source, ToolSource::LegacyJson);

        let script = funcs.find("ping_script").unwrap();
        assert!(matches!(script.source, ToolSource::Script { .. }));
        assert_eq!(script.output_mode, ToolOutputMode::Auto);

        let weather = funcs.find("weather").unwrap();
        assert_eq!(weather.description, "new weather");
        assert!(matches!(weather.source, ToolSource::DeclarativeCli { .. }));
        let meta = weather.tool_meta.as_ref().unwrap();
        assert_eq!(meta.effective_command(), Some("D:\\tools\\weather.py"));

        // Serializing FunctionDeclaration for LLM API MUST NOT include x_tool
        let api_payload = serde_json::to_value(weather).unwrap();
        assert!(api_payload.get("x_tool").is_none());
        assert_eq!(
            api_payload["parameters"]["properties"]["days"]["default"],
            3
        );

        // Serializing StoredFunctionDeclaration for disk MUST include x_tool
        let stored = StoredFunctionDeclaration::from(weather);
        let disk_payload = serde_json::to_value(&stored).unwrap();
        assert_eq!(
            disk_payload["x_tool"]["command"].as_str(),
            Some("D:\\tools\\weather.py")
        );

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[tokio::test]
    async fn test_declarative_cli_and_annotated_script_execute_end_to_end() {
        let has_py = which::which("python").is_ok() || which::which("python3").is_ok();
        if !has_py {
            return;
        }
        let _lock = TEST_FUNCTIONS_DIR_LOCK.lock().await;
        let tmp_dir =
            std::env::temp_dir().join(format!("aichat-lg-e2e-tool-{}", uuid::Uuid::new_v4()));
        let tools_dir = tmp_dir.join("tools");
        fs::create_dir_all(&tools_dir).unwrap();

        // 1. Standalone annotated script using plain print() (zero LLM_OUTPUT boilerplate!)
        let script_path = tools_dir.join("greet.py");
        fs::write(
            &script_path,
            "#!/usr/bin/env python3\n# @tool Greet user\n# @param name: str! User name\nimport json, os\np = json.loads(os.environ['LLM_ARGS'])\nprint('HI:' + p['name'])\n",
        )
        .unwrap();

        // 2. Native declarative CLI tool calling an external target script with flags + stdin_param + cwd
        let work_subdir = tmp_dir.join("work");
        fs::create_dir_all(&work_subdir).unwrap();
        let target_py = tmp_dir.join("echo_cli.py");
        fs::write(
            &target_py,
            "import os, sys\nbody = sys.stdin.read().strip()\nprint('CLI:' + '|'.join(sys.argv[1:]) + '|BODY=' + body + '|CWD=' + os.path.basename(os.getcwd()))\n",
        )
        .unwrap();

        fs::write(
            tools_dir.join("echo_cli.json"),
            serde_json::to_string_pretty(&json!({
                "name": "echo_cli",
                "description": "Echo args and stdin",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "province": { "type": "string", "description": "Province" },
                        "city": { "type": "string", "description": "City" },
                        "days": { "type": "integer", "default": 3 },
                        "indices": { "type": "boolean" },
                        "payload": { "type": "string" }
                    },
                    "required": ["city"]
                },
                "x_tool": {
                    "command": target_py.to_string_lossy().to_string(),
                    "cwd": work_subdir.to_string_lossy().to_string(),
                    "cli_flags": {
                        "province": "-p",
                        "days": "--days",
                        "indices": "--indices"
                    },
                    "stdin_param": "payload"
                }
            }))
            .unwrap(),
        )
        .unwrap();

        let funcs = Functions::init(&tmp_dir.join("functions.json")).unwrap();
        assert_eq!(funcs.declarations().len(), 2);

        // Execute annotated script
        let greet_decl = funcs.find("greet").unwrap();
        let greet_out = run_llm_function_async(
            invocation_from_declaration(greet_decl),
            json!({"name": "示例市"}).to_string(),
            HashMap::new(),
            30,
            false,
            false,
            create_abort_signal(),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(greet_out.trim(), "HI:示例市");

        // Execute declarative CLI tool
        let cli_decl = funcs.find("echo_cli").unwrap();
        let cli_out = run_llm_function_async(
            invocation_from_declaration(cli_decl),
            json!({
                "province": "示例省",
                "city": "示例市",
                "indices": true,
                "payload": "hello stdin"
            })
            .to_string(),
            HashMap::new(),
            30,
            false,
            false,
            create_abort_signal(),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(
            cli_out.trim(),
            "CLI:-p|示例省|示例市|--days|3|--indices|BODY=hello stdin|CWD=work"
        );

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_json_schema_preserves_mcp_keywords_and_raw_schema() {
        // 1. Deserialize/serialize roundtrip preserves $defs, $ref, additionalProperties, format, oneOf
        let mcp_json = json!({
            "type": "object",
            "$defs": {
                "Filter": { "type": "string", "format": "uri" }
            },
            "properties": {
                "target": { "$ref": "#/$defs/Filter" },
                "mode": {
                    "oneOf": [
                        { "type": "string", "format": "date-time" },
                        { "type": "integer", "minimum": 0 }
                    ]
                }
            },
            "additionalProperties": false,
            "required": ["target"]
        });
        let parsed: JsonSchema = serde_json::from_value(mcp_json.clone()).unwrap();
        assert!(!parsed.is_empty_properties());
        let reserialized = serde_json::to_value(&parsed).unwrap();
        assert_eq!(reserialized["$defs"], mcp_json["$defs"]);
        assert_eq!(reserialized["additionalProperties"], json!(false));
        assert_eq!(
            reserialized["properties"]["target"]["$ref"],
            json!("#/$defs/Filter")
        );
        assert_eq!(
            reserialized["properties"]["mode"]["oneOf"],
            mcp_json["properties"]["mode"]["oneOf"]
        );

        // 2. raw_schema passthrough emits verbatim JSON even for top-level oneOf / $ref without properties
        let raw_top = json!({
            "oneOf": [
                { "type": "object", "properties": { "a": { "type": "string" } } },
                { "type": "object", "properties": { "b": { "type": "integer" } } }
            ]
        });
        let raw_schema = JsonSchema::from_raw_schema(raw_top.clone());
        assert!(!raw_schema.is_empty_properties());
        assert_eq!(serde_json::to_value(&raw_schema).unwrap(), raw_top);
    }

    #[test]
    fn test_multi_source_providers_override_order_and_json_parse_warnings() {
        let tmp_dir =
            std::env::temp_dir().join(format!("aichat-lg-provider-{}", uuid::Uuid::new_v4()));
        let tools_dir = tmp_dir.join("tools");
        fs::create_dir_all(&tools_dir).unwrap();

        // Layer 1: Script in tools/
        fs::write(
            tools_dir.join("lookup.py"),
            "# @tool From script\n# @param q: str! Query\nprint('ok')\n",
        )
        .unwrap();
        // Broken JSON in tools/ -> must produce warning with line number, NOT crash startup
        fs::write(
            tools_dir.join("broken.json"),
            "{\n  \"name\": \"broken\",\n  bad json\n}",
        )
        .unwrap();

        // Layer 2: Optional functions.json overrides `lookup` by name, inheriting `tools/lookup.py`
        fs::write(
            tmp_dir.join("functions.json"),
            serde_json::to_string_pretty(&json!([
                {
                    "name": "lookup",
                    "description": "Overridden by functions.json",
                    "parameters": { "type": "object", "properties": { "q": { "type": "string" } } }
                }
            ]))
            .unwrap(),
        )
        .unwrap();

        let mut funcs = Functions::init_dir(&tmp_dir).unwrap();
        assert_eq!(funcs.warnings().len(), 1);
        assert_eq!(funcs.warnings()[0].line, Some(3));
        let lookup = funcs.find("lookup").unwrap();
        assert_eq!(lookup.description, "Overridden by functions.json");
        assert!(matches!(
            &lookup.source,
            ToolSource::ExplicitJson { override_script: Some(p), .. } if p.ends_with("lookup.py")
        ));

        // Simulate adding an MCP provider via `Functions::merge` without touching loading logic
        struct MockMcpProvider;
        impl ToolSourceProvider for MockMcpProvider {
            fn source_name(&self) -> &str {
                "mcp:github"
            }
            fn load(&self) -> ToolLoadBatch {
                ToolLoadBatch {
                    declarations: vec![FunctionDeclaration {
                        name: "mcp_search".into(),
                        description: "Search via MCP".into(),
                        parameters: JsonSchema::from_raw_schema(json!({
                            "type": "object",
                            "properties": { "query": { "type": "string", "format": "regex" } },
                            "additionalProperties": false
                        })),
                        agent: false,
                        tool_meta: None,
                        source: ToolSource::External {
                            provider: "mcp:github".into(),
                        },
                        output_mode: ToolOutputMode::Auto,
                    }],
                    warnings: vec![],
                }
            }
        }
        funcs.merge(MockMcpProvider.load());
        let mcp = funcs.find("mcp_search").unwrap();
        assert_eq!(mcp.source.badge(), "[mcp:github]");
        assert_eq!(
            serde_json::to_value(mcp).unwrap()["parameters"]["additionalProperties"],
            json!(false)
        );

        let _ = fs::remove_dir_all(&tmp_dir);
    }
}
