use super::*;
use crate::function::{
    eval_tool_calls, is_declaration_runnable, resolve_function_binary, FunctionDeclaration,
    JsonSchema, StoredFunctionDeclaration, ToolBuildMeta, ToolCall, ToolOutputMode, ToolSource,
};
use crate::i18n::{localized_confirm, localized_multiselect, localized_select, msg_required, tr};
use crate::tool_script::{
    format_schema_type_compact, parse_type_spec_to_schema, parse_typed_default,
    validate_tool_ident, DISCOVERABLE_SCRIPT_EXTS,
};
use std::io::{self, Write};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScriptLang {
    Python,
    PowerShell,
    Bash,
    JavaScript,
}

impl ScriptLang {
    fn ext(self) -> &'static str {
        match self {
            Self::Python => "py",
            Self::PowerShell => "ps1",
            Self::Bash => "sh",
            Self::JavaScript => "js",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct ParamMeta {
    name: String,
    schema: JsonSchema,
    description: String,
    required: bool,
    default: Option<serde_json::Value>,
    cli_flag: Option<String>,
}

impl Config {
    pub fn select_functions(&self, role: &Role) -> Option<Vec<FunctionDeclaration>> {
        if !self.function_calling {
            return None;
        }
        let mut functions = vec![];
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
                    if item.is_empty() {
                        continue;
                    }
                    if let Some(values) = self.mapping_tools.get(item) {
                        for mapped in values
                            .split(',')
                            .map(|v| v.trim())
                            .filter(|v| !v.is_empty())
                        {
                            if declaration_names.contains(mapped) {
                                tool_names.insert(mapped.to_string());
                            } else {
                                warn!(
                                    "mapping_tools alias '{item}' references undeclared function '{mapped}'"
                                );
                            }
                        }
                    } else if declaration_names.contains(item) {
                        tool_names.insert(item.to_string());
                    } else {
                        warn!("use_tools references undeclared function or alias '{item}'");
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
            let mut agent_functions: Vec<FunctionDeclaration> =
                agent.functions().declarations().to_vec();
            if let Some(filter_spec) = agent.agent_tools() {
                let trimmed = filter_spec.trim();
                if trimmed.eq_ignore_ascii_case("none") {
                    agent_functions.clear();
                } else if !trimmed.is_empty() && trimmed != "all" {
                    let allowed: HashSet<&str> = trimmed
                        .split(',')
                        .map(|v| v.trim())
                        .filter(|v| !v.is_empty())
                        .collect();
                    agent_functions.retain(|f| allowed.contains(f.name.as_str()));
                }
            }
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

        if functions.is_empty() {
            return None;
        }
        if !role.model().supports_function_calling() {
            let has_declared_metadata = role.model().max_input_tokens().is_some()
                || role.model().data().input_price.is_some();
            if has_declared_metadata {
                warn!(
                    "Model '{}' does not support function calling; omitting {} tool declaration(s)",
                    role.model().id(),
                    functions.len()
                );
                return None;
            } else {
                warn!(
                    "Model '{}' does not declare `supports_function_calling: true`; sending tools anyway (set via `--update-model` if needed)",
                    role.model().id()
                );
            }
        }
        Some(functions)
    }

    pub fn list_tool_names(&self) -> Vec<String> {
        self.functions
            .declarations()
            .iter()
            .map(|d| d.name.clone())
            .collect()
    }

    pub fn tools_info(&self) -> String {
        let mut lines = Vec::new();
        let role = self.extract_role();
        let active_use_tools = role.use_tools().unwrap_or_else(|| "null".into());
        let model = role.model();
        lines.push(format!(
            "{}: {}  |  use_tools: {active_use_tools}  |  {}: {} ({})",
            tr("function_calling", "全局工具开关"),
            self.function_calling,
            tr("model", "当前模型"),
            model.id(),
            if model.supports_function_calling() {
                tr("supports tools ✓", "已声明支持工具 ✓")
            } else {
                tr("supports_function_calling=false", "未声明支持工具")
            }
        ));
        lines.push(format!(
            "{}: {}  |  {}: {}s  |  {}: {}  |  {}: {}",
            tr("max_tool_rounds", "最大轮数"),
            self.max_tool_rounds,
            tr("tool_timeout", "单工具超时"),
            self.tool_timeout,
            tr("error_feedback", "错回灌"),
            self.tool_error_feedback,
            tr("concurrency", "并发数"),
            self.tool_concurrency,
        ));
        lines.push(format!(
            "{}: {}",
            tr("tools_dir", "工具目录"),
            Self::functions_tools_dir().display()
        ));
        if Self::functions_file().exists() {
            lines.push(format!(
                "{}: {}",
                tr("legacy_functions_json", "兼容声明 (legacy)"),
                Self::functions_file().display()
            ));
        }
        if Self::functions_bin_dir().is_dir() {
            lines.push(format!(
                "{}: {}",
                tr("legacy_bin_dir", "兼容脚本目录 (legacy)"),
                Self::functions_bin_dir().display()
            ));
        }

        let decls = self.functions.declarations();
        let search_dirs = vec![Self::functions_tools_dir(), Self::functions_bin_dir()];
        if decls.is_empty() {
            lines.push(format!(
                "\n{}",
                tr(
                    "(No tools found yet. Run `aichat-lg --add-tool` to bind an existing CLI or create an auto-declared script in functions/tools/.)",
                    "（尚未发现任何工具。运行 `aichat-lg --add-tool` 绑定现成命令或创建带 `@tool` 头的单文件脚本到 functions/tools/。）"
                )
            ));
        } else {
            lines.push(format!(
                "\n{} ({}):",
                tr("Available Tools", "可用工具"),
                decls.len()
            ));
            for decl in decls {
                let ok = is_declaration_runnable(decl, &search_dirs);
                let status = if ok { "✓" } else { "✗" };
                let badge = decl.source.badge();
                let first_line = decl.description.lines().next().unwrap_or("").trim();
                lines.push(format!(
                    "  {status} {:<20} {:<13}  {first_line}",
                    decl.name, badge
                ));
            }
        }

        let warnings = self.functions.warnings();
        if !warnings.is_empty() {
            lines.push(format!(
                "\n{} ({}):",
                tr("Declaration / Script Parse Errors", "声明 / 脚本解析错误"),
                warnings.len()
            ));
            for w in warnings {
                lines.push(format!("  ✗ {w}"));
            }
        }

        if !self.mapping_tools.is_empty() {
            lines.push(format!(
                "\n{}:",
                tr("Tool Aliases (mapping_tools)", "工具组别名 (mapping_tools)")
            ));
            for (alias, targets) in &self.mapping_tools {
                lines.push(format!("  {alias:<20} -> {targets}"));
            }
        }
        lines.join("\n")
    }

    /// Return the final merged JSON declarations array (exact LLM API payload,
    /// without local `x_tool` metadata).
    /// When an agent or `use_tools` filter is active, dumps the exact merged set that
    /// would be sent to the model; otherwise dumps all loaded global declarations.
    pub fn dump_tools_json(&self) -> Result<String> {
        let role = self.extract_role();
        let decls: Vec<FunctionDeclaration> = if self.agent.is_some() || role.use_tools().is_some()
        {
            let mut merged = Vec::new();
            if let Some(use_tools) = role.use_tools() {
                let mut names: HashSet<String> = HashSet::new();
                let all_names: HashSet<String> = self
                    .functions
                    .declarations()
                    .iter()
                    .map(|d| d.name.clone())
                    .collect();
                if use_tools == "all" {
                    names.extend(all_names);
                } else {
                    for item in use_tools
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        if let Some(mapped) = self.mapping_tools.get(item) {
                            for target in mapped.split(',').map(str::trim).filter(|s| !s.is_empty())
                            {
                                if all_names.contains(target) {
                                    names.insert(target.to_string());
                                }
                            }
                        } else if all_names.contains(item) {
                            names.insert(item.to_string());
                        }
                    }
                }
                merged.extend(
                    self.functions
                        .declarations()
                        .iter()
                        .filter(|d| names.contains(&d.name))
                        .cloned(),
                );
            }
            if let Some(agent) = &self.agent {
                let mut agent_fns: Vec<FunctionDeclaration> =
                    agent.functions().declarations().to_vec();
                if let Some(filter_spec) = agent.agent_tools() {
                    let trimmed = filter_spec.trim();
                    if trimmed.eq_ignore_ascii_case("none") {
                        agent_fns.clear();
                    } else if !trimmed.is_empty() && trimmed != "all" {
                        let allowed: HashSet<&str> = trimmed
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .collect();
                        agent_fns.retain(|f| allowed.contains(f.name.as_str()));
                    }
                }
                let seen: HashSet<String> = agent_fns.iter().map(|d| d.name.clone()).collect();
                agent_fns.extend(merged.into_iter().filter(|d| !seen.contains(&d.name)));
                merged = agent_fns;
            }
            merged
        } else {
            self.functions.declarations().to_vec()
        };
        Ok(serde_json::to_string_pretty(&decls)?)
    }

    /// Inspect a tool's provenance, runtime target, and the exact pure JSON Schema sent to the LLM.
    /// Does not write any files to disk.
    pub fn inspect_tool(config: &GlobalConfig, name_arg: Option<&str>) -> Result<()> {
        config.write().reload_functions()?;
        let decls = config.read().functions.declarations().to_vec();
        if decls.is_empty() {
            bail!(
                "{}",
                tr(
                    "No tools found. Run `aichat-lg --add-tool` or place an `@tool` script in functions/tools/.",
                    "尚未发现任何工具。请运行 `aichat-lg --add-tool`，或直接将带 `@tool` 头的脚本放入 functions/tools/。"
                )
            );
        }

        let tool_name = match name_arg {
            Some(n) => n.trim().to_string(),
            None => {
                if !*IS_STDOUT_TERMINAL {
                    bail!(
                        "{}",
                        tr(
                            "Pass `--inspect-tool <NAME>` in non-interactive mode.",
                            "非交互模式下请指定 `--inspect-tool <工具名>`。"
                        )
                    );
                }
                let names: Vec<String> = decls.iter().map(|d| d.name.clone()).collect();
                localized_select(tr("Select tool to inspect:", "选择要检查的工具："), names)
                    .prompt()?
            }
        };

        let Some(decl) = decls.into_iter().find(|d| d.name == tool_name) else {
            bail!("{} '{tool_name}'", tr("Tool not found:", "未找到工具："));
        };

        let search_dirs = vec![Self::functions_tools_dir(), Self::functions_bin_dir()];
        let runnable = is_declaration_runnable(&decl, &search_dirs);
        println!(
            "{}: {}  {}  [{}]",
            tr("Tool", "工具"),
            decl.name,
            decl.source.badge(),
            if runnable {
                tr("ready ✓", "就绪 ✓")
            } else {
                tr("target missing ✗", "执行目标缺失 ✗")
            }
        );
        if let Some(p) = decl.source.path() {
            println!("{}: {}", tr("Source file", "来源文件"), p.display());
        } else {
            println!(
                "{}: {}",
                tr("Source file", "来源文件"),
                Self::functions_file().display()
            );
        }
        println!(
            "{}: {}",
            tr("Output mode", "输出模式"),
            decl.output_mode.as_str()
        );

        match &decl.source {
            ToolSource::DeclarativeCli { .. } => {
                if let Some(meta) = &decl.tool_meta {
                    if let Some(cmd) = meta.effective_command() {
                        println!("{}: {cmd}", tr("Command", "直调命令"));
                    }
                    if let Some(interp) = &meta.interpreter {
                        println!("{}: {interp}", tr("Interpreter", "显式解释器"));
                    }
                    if !meta.args.is_empty() {
                        println!("{}: {:?}", tr("Extra args", "固定参数"), meta.args);
                    }
                    if let Some(cwd) = &meta.cwd {
                        println!("{}: {cwd}", tr("Working dir", "工作目录"));
                    }
                    if let Some(stdin_p) = &meta.stdin_param {
                        println!("{}: {stdin_p}", tr("Stdin param", "标准输入参数"));
                    }
                    if !meta.cli_flags.is_empty() {
                        let pairs: Vec<String> = meta
                            .cli_flags
                            .iter()
                            .map(|(k, v)| format!("{k} -> {v}"))
                            .collect();
                        println!("{}: {}", tr("CLI flags", "参数选项映射"), pairs.join(", "));
                    }
                }
            }
            ToolSource::Script { path } => {
                println!("{}: {}", tr("Exec target", "执行脚本"), path.display());
            }
            ToolSource::ExplicitJson {
                override_script, ..
            } => {
                if let Some(script) = override_script {
                    println!(
                        "{}: {} ({})",
                        tr("Exec target", "执行脚本"),
                        script.display(),
                        tr("schema overridden by JSON", "声明已被同名 JSON 覆盖")
                    );
                } else if let Some(bin) = resolve_function_binary(&decl.name, &search_dirs) {
                    println!("{}: {}", tr("Exec target", "执行目标"), bin.display());
                }
            }
            ToolSource::LegacyJson => {
                let legacy_dirs = vec![Self::functions_bin_dir(), Self::functions_tools_dir()];
                if let Some(bin) = resolve_function_binary(&decl.name, &legacy_dirs) {
                    println!("{}: {}", tr("Exec target", "执行目标"), bin.display());
                }
            }
            ToolSource::External { provider } => {
                println!("{}: {provider}", tr("External provider", "外部提供方"));
            }
        }

        println!(
            "\n{}:",
            tr(
                "LLM API JSON Schema (exact payload sent to model)",
                "发送给大模型的纯 JSON Schema（不含本地 x_tool 配置）"
            )
        );
        println!("{}", serde_json::to_string_pretty(&decl)?);
        Ok(())
    }

    /// Dual-track interactive tool creation under the single `functions/tools/` workspace:
    /// - Track A (Declarative CLI): save `functions/tools/<name>.json` with native Rust command execution (zero wrapper script).
    /// - Track B (Script-First): create a minimal single-file starter script in `functions/tools/<name>.<ext>` with `@tool` header (zero JSON file).
    pub fn add_tool(config: &GlobalConfig, name_arg: Option<&str>) -> Result<String> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Creating a tool interactively requires a terminal (TTY).",
                    "交互式创建工具需要终端 (TTY)。"
                )
            );
        }

        let tools_dir = Self::functions_tools_dir();
        create_dir_all(&tools_dir)
            .with_context(|| format!("Failed to create '{}'", tools_dir.display()))?;

        config.write().reload_functions()?;
        let existing = config.read().functions.clone();

        let opt_cli = tr(
            "Bind existing CLI / script (Declarative JSON — no coding, no wrapper script)",
            "绑定现成命令行工具/脚本（声明式直调 JSON — 无需写代码、不生成包装脚本）",
        );
        let opt_script = tr(
            "Create custom script tool (Script-First — single file with @tool header, auto-declared)",
            "创建自定义脚本工具（脚本优先 — 单文件带 @tool 注释头，自动提取声明，免手写 JSON）",
        );
        let mode = localized_select(
            tr(
                "How do you want to create this tool?",
                "请选择工具创建方式：",
            ),
            vec![opt_cli, opt_script],
        )
        .prompt()?;

        let tool_name = prompt_tool_name(name_arg)?;

        if existing.contains(&tool_name) {
            let overwrite = localized_confirm(
                &format!(
                    "{} '{tool_name}'?",
                    tr(
                        "Tool already exists. Overwrite",
                        "同名工具已存在，是否覆盖："
                    )
                ),
                false,
            )
            .prompt()?;
            if !overwrite {
                println!("{}", tr("Canceled.", "已取消。"));
                return Ok(tool_name);
            }
        }

        let description = Text::new(tr(
            "Tool description (tells the LLM when to call this tool):",
            "工具功能描述（发送给模型，让模型知道何时调用该工具）：",
        ))
        .with_validator(|s: &str| {
            if s.trim().is_empty() {
                Ok(Validation::Invalid(msg_required().into()))
            } else {
                Ok(Validation::Valid)
            }
        })
        .prompt()?
        .trim()
        .to_string();

        if mode == opt_script {
            let lang = pick_script_language()?;
            // Remove stale companion files for the same tool name in tools/ so source stays single-file
            let script_path = write_starter_script(&tools_dir, &tool_name, &description, lang)?;

            if localized_confirm(
                tr(
                    "Open the new script in your external editor now?",
                    "是否立即用外部编辑器打开该脚本编写逻辑？",
                ),
                true,
            )
            .prompt()?
            {
                if let Ok(editor) = config.read().editor() {
                    edit_file(&editor, &script_path)?;
                }
            }

            config.write().reload_functions()?;
            println!(
                "✓ {} '{tool_name}'\n  {}: {}",
                tr(
                    "Created script tool (auto-declared)",
                    "已创建单文件脚本工具（自动提取声明）"
                ),
                tr("Script file", "脚本文件"),
                script_path.display()
            );
            print_tool_next_steps(&tool_name);
            return Ok(tool_name);
        }

        // Track B: Declarative CLI binding (Rust-native execution, zero wrapper scripts)
        let params_meta = prompt_params_bulk(None)?;
        let command = prompt_required_command(None)?;
        let interpreter = prompt_optional_interpreter(None)?;
        let cwd = prompt_optional_cwd(None)?;
        let stdin_param = prompt_optional_stdin_param(&params_meta, None)?;

        let decl = build_declarative_cli_declaration(
            &tool_name,
            &description,
            &params_meta,
            &command,
            interpreter.as_deref(),
            cwd.as_deref(),
            stdin_param.as_deref(),
            None,
        );
        let decl_path = save_split_tool_declaration(&decl)?;
        config.write().reload_functions()?;

        println!(
            "✓ {} '{tool_name}'\n  {}: {}\n  {}: {}",
            tr(
                "Created declarative CLI tool (Rust-native execution, no wrapper script)",
                "已创建声明式直调工具（Rust 原生执行，无中间包装脚本）"
            ),
            tr("Declaration", "声明文件"),
            decl_path.display(),
            tr("Command", "直调命令"),
            command
        );
        print_tool_next_steps(&tool_name);
        Ok(tool_name)
    }

    pub fn update_tool(config: &GlobalConfig, name_arg: Option<&str>) -> Result<()> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Updating a tool interactively requires a terminal (TTY).",
                    "交互式编辑工具需要终端 (TTY)。"
                )
            );
        }
        config.write().reload_functions()?;
        let existing = config.read().functions.declarations().to_vec();
        if existing.is_empty() {
            bail!(
                "{}",
                tr(
                    "No tools found yet. Run `aichat-lg --add-tool` first.",
                    "尚未配置任何工具。请先运行 `aichat-lg --add-tool`。"
                )
            );
        }

        let search_dirs = vec![Self::functions_tools_dir(), Self::functions_bin_dir()];
        let tool_name = match name_arg {
            Some(name) => {
                if !existing.iter().any(|d| d.name == name) {
                    bail!("{} '{name}'", tr("Tool not found:", "未找到工具："));
                }
                name.to_string()
            }
            None => {
                let labels: Vec<String> = existing
                    .iter()
                    .map(|d| {
                        let missing_tag = if !is_declaration_runnable(d, &search_dirs) {
                            tr(" [missing target]", " [目标缺失]")
                        } else {
                            ""
                        };
                        let desc = d.description.lines().next().unwrap_or("").trim();
                        let badge = d.source.badge();
                        if desc.is_empty() {
                            format!("{:<20} {badge}{missing_tag}", d.name)
                        } else {
                            format!("{:<20} {:<13}{missing_tag}  {desc}", d.name, badge)
                        }
                    })
                    .collect();
                let picked =
                    localized_select(tr("Select tool to update:", "选择要编辑的工具："), labels)
                        .prompt()?;
                picked
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .to_string()
            }
        };

        let decl = existing
            .iter()
            .find(|d| d.name == tool_name)
            .cloned()
            .ok_or_else(|| anyhow!("{} '{tool_name}'", tr("Tool not found:", "未找到工具：")))?;

        let editor = config.read().editor()?;

        match &decl.source {
            ToolSource::Script { path } => {
                let opt_edit_script = tr(
                    "Edit script in external editor (comments & code together)",
                    "用外部编辑器编辑脚本文件（注解与代码同文件修改，保存即生效）",
                );
                let opt_inspect = tr("Inspect parsed JSON Schema", "查看自动提取的 JSON Schema");
                let opt_override = tr(
                    "Export an explicit JSON override file (functions/tools/<name>.json)",
                    "导出同名 JSON 覆写文件（functions/tools/<name>.json，仅高级微调需要）",
                );
                let action = localized_select(
                    &format!(
                        "{} '{tool_name}' [script]:",
                        tr("How to update tool", "如何修改工具")
                    ),
                    vec![opt_edit_script, opt_inspect, opt_override],
                )
                .prompt()?;

                if action == opt_edit_script {
                    edit_file(&editor, path)?;
                } else if action == opt_inspect {
                    return Self::inspect_tool(config, Some(&tool_name));
                } else {
                    let out_path = save_split_tool_declaration(&decl)?;
                    println!(
                        "✓ {} -> {}",
                        tr("Exported JSON override", "已导出 JSON 覆写文件"),
                        out_path.display()
                    );
                    edit_file(&editor, &out_path)?;
                }
            }
            ToolSource::DeclarativeCli { json_path } => {
                let opt_edit_full = tr(
                    "Re-edit full declarative CLI config (description, params, command, cwd, stdin)",
                    "重新编辑完整声明式配置（描述 / 参数表 / 命令 / 工作目录 / stdin）",
                );
                let opt_desc = tr("Update tool description only", "仅修改工具功能描述");
                let opt_json = tr(
                    "Edit declaration JSON in external editor",
                    "用外部编辑器直接编辑声明 JSON 文件",
                );
                let opt_inspect = tr("Inspect final JSON Schema", "查看最终 JSON Schema");
                let action = localized_select(
                    &format!(
                        "{} '{tool_name}' [cli]:",
                        tr("How to update tool", "如何修改工具")
                    ),
                    vec![opt_edit_full, opt_desc, opt_json, opt_inspect],
                )
                .prompt()?;

                if action == opt_edit_full {
                    reedit_declarative_cli_tool(config, &decl)?;
                    return Ok(());
                } else if action == opt_desc {
                    update_json_description(&decl)?;
                } else if action == opt_json {
                    edit_file(&editor, json_path)?;
                } else {
                    return Self::inspect_tool(config, Some(&tool_name));
                }
            }
            ToolSource::ExplicitJson {
                json_path,
                override_script,
            } => {
                let opt_json = tr(
                    "Edit declaration JSON in external editor",
                    "用外部编辑器编辑声明 JSON 文件",
                );
                let opt_script = tr(
                    "Edit companion script in external editor",
                    "用外部编辑器编辑对应脚本文件",
                );
                let opt_bind_cli = tr(
                    "Configure as declarative CLI tool (bind command directly)",
                    "改为声明式直调工具（直接绑定命令，无需包装脚本）",
                );
                let opt_desc = tr("Update tool description only", "仅修改工具功能描述");

                let mut options = vec![opt_json, opt_desc, opt_bind_cli];
                let resolved_script = override_script
                    .clone()
                    .or_else(|| resolve_function_binary(&tool_name, &search_dirs));
                if resolved_script.is_some() {
                    options.insert(1, opt_script);
                }

                let action = localized_select(
                    &format!(
                        "{} '{tool_name}':",
                        tr("How to update tool", "如何修改工具")
                    ),
                    options,
                )
                .prompt()?;

                if action == opt_json {
                    edit_file(&editor, json_path)?;
                } else if action == opt_script {
                    if let Some(script_path) = resolved_script {
                        edit_file(&editor, &script_path)?;
                    }
                } else if action == opt_bind_cli {
                    reedit_declarative_cli_tool(config, &decl)?;
                    return Ok(());
                } else {
                    update_json_description(&decl)?;
                }
            }
            ToolSource::LegacyJson => {
                let opt_edit_legacy = tr(
                    "Edit legacy functions.json in external editor",
                    "用外部编辑器编辑旧版 functions.json",
                );
                let opt_migrate = tr(
                    "Migrate declaration into functions/tools/<name>.json",
                    "迁移该声明到独立文件 functions/tools/<name>.json",
                );
                let opt_script = tr(
                    "Edit executable/script in external editor",
                    "用外部编辑器编辑对应可执行脚本",
                );
                let legacy_dirs = vec![Self::functions_bin_dir(), Self::functions_tools_dir()];
                let resolved = resolve_function_binary(&tool_name, &legacy_dirs);
                let mut options = vec![opt_edit_legacy, opt_migrate];
                if resolved.is_some() {
                    options.push(opt_script);
                }
                let action = localized_select(
                    &format!(
                        "{} '{tool_name}' [legacy]:",
                        tr("How to update tool", "如何修改工具")
                    ),
                    options,
                )
                .prompt()?;
                if action == opt_edit_legacy {
                    edit_file(&editor, &Self::functions_file())?;
                } else if action == opt_migrate {
                    let p = save_split_tool_declaration(&decl)?;
                    println!("✓ {} -> {}", tr("Migrated to", "已迁移至"), p.display());
                } else if let Some(bin_path) = resolved {
                    edit_file(&editor, &bin_path)?;
                }
            }
            ToolSource::External { provider } => {
                bail!(
                    "{} '{tool_name}' ({provider})",
                    tr(
                        "Cannot edit external provider tool locally:",
                        "无法在本地直接编辑外部提供方工具："
                    )
                );
            }
        }

        config.write().reload_functions()?;
        println!("✓ {} '{tool_name}'.", tr("Updated tool", "已更新工具"));
        Ok(())
    }

    pub fn delete_tool(config: &GlobalConfig, name_arg: Option<&str>) -> Result<()> {
        config.write().reload_functions()?;
        let existing = config.read().functions.declarations().to_vec();
        if existing.is_empty() {
            bail!(
                "{}",
                tr("No tools found to delete.", "当前没有可删除的工具。")
            );
        }

        let targets = match name_arg {
            Some(name) => {
                if !existing.iter().any(|d| d.name == name) {
                    bail!("{} '{name}'", tr("Tool not found:", "未找到工具："));
                }
                vec![name.to_string()]
            }
            None => {
                if !*IS_STDOUT_TERMINAL {
                    bail!(
                        "{}",
                        tr(
                            "Interactive tool deletion requires a TTY. Pass `--delete-tool <NAME>`.",
                            "交互式删除工具需要终端 TTY，请使用 `--delete-tool <工具名>`。"
                        )
                    );
                }
                let names: Vec<String> = existing.iter().map(|d| d.name.clone()).collect();
                let picked = localized_multiselect(
                    tr("Select tool(s) to delete:", "选择要删除的工具："),
                    names,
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
                if !manage::confirm_delete_interactive(tr("tool(s)", "个工具"), &picked)? {
                    return Ok(());
                }
                picked
            }
        };

        // Delete exact source script paths (handles scripts using custom `@name`)
        for name in &targets {
            if let Some(decl) = existing.iter().find(|d| &d.name == name) {
                match &decl.source {
                    ToolSource::Script { path } => {
                        if path.is_file() {
                            let _ = remove_file(path);
                        }
                    }
                    ToolSource::DeclarativeCli { json_path } => {
                        if json_path != &Self::functions_file() && json_path.is_file() {
                            let _ = remove_file(json_path);
                        }
                    }
                    ToolSource::ExplicitJson {
                        json_path,
                        override_script,
                    } => {
                        if json_path.is_file() {
                            let _ = remove_file(json_path);
                        }
                        if let Some(sp) = override_script {
                            if sp.is_file() {
                                let _ = remove_file(sp);
                            }
                        }
                    }
                    ToolSource::LegacyJson | ToolSource::External { .. } => {}
                }
            }
        }

        remove_tool_declarations(&targets)?;

        // Clean up matching files in functions/tools/ and legacy functions/bin/
        let tools_dir = Self::functions_tools_dir();
        let bin_dir = Self::functions_bin_dir();
        for name in &targets {
            for ext in DISCOVERABLE_SCRIPT_EXTS {
                let p = tools_dir.join(format!("{name}{ext}"));
                if p.is_file() {
                    let _ = remove_file(&p);
                }
            }
            if bin_dir.is_dir() {
                if let Some(bin_path) =
                    resolve_function_binary(name, std::slice::from_ref(&bin_dir))
                {
                    let _ = remove_file(&bin_path);
                }
                for ext in [
                    "", ".cmd", ".bat", ".ps1", ".py", ".sh", ".js", ".mjs", ".cjs",
                ] {
                    let p = bin_dir.join(format!("{name}{ext}"));
                    if p.is_file() {
                        let _ = remove_file(&p);
                    }
                }
            }
        }

        config.write().reload_functions()?;
        println!(
            "✓ {}: {}",
            tr("Deleted tool(s)", "已删除工具"),
            targets.join(", ")
        );
        Ok(())
    }

    pub async fn test_tool(
        config: &GlobalConfig,
        name_arg: Option<&str>,
        abort_signal: AbortSignal,
    ) -> Result<()> {
        config.write().reload_functions()?;
        let decls = config.read().functions.declarations().to_vec();
        if decls.is_empty() {
            bail!(
                "{}",
                tr(
                    "No tools found yet. Run `aichat-lg --add-tool` first.",
                    "尚未配置任何工具。请先运行 `aichat-lg --add-tool` 创建工具。"
                )
            );
        }

        let tool_name = match name_arg {
            Some(n) => n.trim().to_string(),
            None => {
                if !*IS_STDOUT_TERMINAL {
                    bail!(
                        "{}",
                        tr(
                            "Pass `--test-tool <NAME>` in non-interactive mode.",
                            "非交互模式下请指定 `--test-tool <工具名>`。"
                        )
                    );
                }
                let names: Vec<String> = decls.iter().map(|d| d.name.clone()).collect();
                localized_select(tr("Select tool to test:", "选择要本地测试的工具："), names)
                    .prompt()?
            }
        };

        let Some(decl) = decls.into_iter().find(|d| d.name == tool_name) else {
            bail!("{} '{tool_name}'", tr("Tool not found:", "未找到工具："));
        };

        let mut args_map = serde_json::Map::new();
        if let Some(props) = &decl.parameters.properties {
            let req_set: HashSet<&str> = decl
                .parameters
                .required
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .map(|s| s.as_str())
                .collect();
            if !props.is_empty() && *IS_STDOUT_TERMINAL {
                println!(
                    "{}",
                    dimmed_text(&format!(
                        "{} '{tool_name}':",
                        tr("Enter test arguments for", "请输入测试参数：")
                    ))
                );
                for (pname, schema) in props {
                    let is_req = req_set.contains(pname.as_str());
                    let desc = schema.description.as_deref().unwrap_or("");
                    let typ = format_schema_type_compact(schema);
                    let default_str = schema.default.as_ref().map(format_param_default_value);
                    let prompt_label = if desc.is_empty() {
                        format!("{pname} ({typ}):")
                    } else {
                        format!("{pname} ({typ} - {desc}):")
                    };
                    let mut p = Text::new(&prompt_label);
                    if let Some(ref def) = default_str {
                        p = p.with_default(def);
                    }
                    if is_req && default_str.is_none() {
                        p = p.with_validator(|s: &str| {
                            if s.trim().is_empty() {
                                Ok(Validation::Invalid(msg_required().into()))
                            } else {
                                Ok(Validation::Valid)
                            }
                        });
                    }
                    let val = p.prompt()?;
                    let trimmed = val.trim();
                    if !trimmed.is_empty() {
                        let json_val = parse_typed_default(trimmed, schema)
                            .unwrap_or_else(|_| serde_json::Value::from(trimmed));
                        args_map.insert(pname.clone(), json_val);
                    }
                }
            }
        }

        let call = ToolCall::new(
            tool_name.clone(),
            serde_json::Value::Object(args_map),
            Some("test-call-1".into()),
        );
        let results = eval_tool_calls(config, vec![call], abort_signal).await?;
        if results.is_empty() {
            println!(
                "✓ {}",
                tr(
                    "Tool exited cleanly with empty output (DONE).",
                    "工具执行成功，未写入输出（返回 DONE）。"
                )
            );
        } else {
            println!(
                "✓ {}:\n{}",
                tr("Tool output", "工具返回结果"),
                serde_json::to_string_pretty(&results[0].output)?
            );
        }
        Ok(())
    }

    pub fn pick_tools_interactive(config: &GlobalConfig) -> Result<Option<String>> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Interactive tool selection requires a TTY. Pass `--use-tools <NAMES|all>`.",
                    "交互式选择工具需要终端 (TTY)。请使用 `--use-tools <工具名|all>`。"
                )
            );
        }
        config.write().reload_functions()?;
        let decls = config.read().functions.declarations().to_vec();
        if decls.is_empty() {
            println!(
                "{}",
                dimmed_text(tr(
                    "No tools found in functions/tools/. Run `--add-tool` to create one.",
                    "functions/tools/ 下尚未发现工具。可立即通过向导绑定现成命令或创建单文件脚本。"
                ))
            );
            if localized_confirm(
                tr("Create your first tool now?", "是否立即创建第一个工具？"),
                true,
            )
            .prompt()?
            {
                let created = Self::add_tool(config, None)?;
                return Ok(Some(created));
            }
            return Ok(None);
        }

        let mut options = vec![
            tr("all — Enable all tools", "all — 启用全部可用工具").to_string(),
            tr("null — Disable tools for now", "null — 暂时关闭工具调用").to_string(),
        ];
        for (alias, targets) in &config.read().mapping_tools {
            options.push(format!("{alias} — [{}] {targets}", tr("alias", "别名")));
        }
        for d in &decls {
            let desc = d.description.lines().next().unwrap_or("").trim();
            options.push(format!("{} — {} {desc}", d.name, d.source.badge()));
        }

        let picked = localized_multiselect(
            tr(
                "Select tools/aliases to enable (Space to toggle, Enter to confirm):",
                "勾选要启用的工具或别名（空格勾选，回车确认）：",
            ),
            options,
        )
        .prompt()?;

        if picked.is_empty() {
            return Ok(None);
        }
        let tokens: Vec<String> = picked
            .iter()
            .filter_map(|line| line.split_whitespace().next().map(|s| s.to_string()))
            .collect();
        if tokens.iter().any(|t| t == "null") {
            return Ok(Some("null".into()));
        }
        if tokens.iter().any(|t| t == "all") {
            return Ok(Some("all".into()));
        }
        Ok(Some(tokens.join(",")))
    }
}

fn print_tool_next_steps(tool_name: &str) {
    println!(
        "  {}: aichat-lg --inspect-tool {tool_name}",
        tr("Inspect schema", "查看解析结果与 Schema")
    );
    println!(
        "  {}: aichat-lg --test-tool {tool_name}",
        tr("Test locally (0 tokens)", "本地免费测试")
    );
    println!(
        "  {}: aichat-lg --use-tools {tool_name} \"...\"   ({})",
        tr("Use with LLM", "配合模型使用"),
        tr("or in REPL: .tools", "或在 REPL 中输入：.tools")
    );
}

fn prompt_tool_name(name_arg: Option<&str>) -> Result<String> {
    match name_arg {
        Some(n) => {
            let t = n.trim();
            validate_tool_ident(t).map_err(|_| {
                anyhow!(
                    "{}",
                    tr(
                        "Invalid tool name (use ASCII letters, digits, '_' or '-').",
                        "无效的工具名称（仅支持英文字母、数字、下划线或短横线）。"
                    )
                )
            })?;
            Ok(t.to_string())
        }
        None => Ok(Text::new(tr(
            "Tool name (e.g. query_db, weather):",
            "输入工具名称（仅限英文/数字/下划线，如 query_db、weather）：",
        ))
        .with_validator(|s: &str| {
            let t = s.trim();
            if t.is_empty() {
                Ok(Validation::Invalid(msg_required().into()))
            } else if validate_tool_ident(t).is_err() {
                Ok(Validation::Invalid(
                    tr(
                        "Use only ASCII letters, digits, '_' or '-'",
                        "仅支持英文字母、数字、下划线或短横线",
                    )
                    .into(),
                ))
            } else {
                Ok(Validation::Valid)
            }
        })
        .prompt()?
        .trim()
        .to_string()),
    }
}

#[allow(clippy::too_many_arguments)]
fn build_declarative_cli_declaration(
    tool_name: &str,
    description: &str,
    params: &[ParamMeta],
    command: &str,
    interpreter: Option<&str>,
    cwd: Option<&str>,
    stdin_param: Option<&str>,
    prev_meta: Option<&ToolBuildMeta>,
) -> FunctionDeclaration {
    let mut props = IndexMap::new();
    let mut required_fields = Vec::new();
    let mut cli_flags = IndexMap::new();

    for p in params {
        let mut schema = p.schema.clone();
        schema.description = Some(p.description.clone());
        schema.default = p.default.clone();
        props.insert(p.name.clone(), schema);

        if p.required && !required_fields.contains(&p.name) {
            required_fields.push(p.name.clone());
        }
        if let Some(flag) = &p.cli_flag {
            if !flag.trim().is_empty() {
                cli_flags.insert(p.name.clone(), flag.trim().to_string());
            }
        }
    }

    let meta = ToolBuildMeta {
        command: Some(command.trim().to_string()),
        target_cmd: None,
        interpreter: interpreter
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from),
        args: prev_meta.map(|m| m.args.clone()).unwrap_or_default(),
        cwd: cwd
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from),
        cli_flags,
        stdin_param: stdin_param
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from),
        env: prev_meta.map(|m| m.env.clone()).unwrap_or_default(),
        output: prev_meta.and_then(|m| m.output.clone()),
        skeleton_lang: None,
    };

    FunctionDeclaration {
        name: tool_name.to_string(),
        description: description.to_string(),
        parameters: JsonSchema {
            type_value: Some("object".into()),
            properties: Some(props),
            required: if required_fields.is_empty() {
                None
            } else {
                Some(required_fields)
            },
            ..Default::default()
        },
        agent: false,
        tool_meta: Some(meta),
        source: ToolSource::DeclarativeCli {
            json_path: Config::tool_declaration_file(tool_name),
        },
        output_mode: ToolOutputMode::Auto,
    }
}

fn save_split_tool_declaration(decl: &FunctionDeclaration) -> Result<PathBuf> {
    let tools_dir = Config::functions_tools_dir();
    create_dir_all(&tools_dir)
        .with_context(|| format!("Failed to create '{}'", tools_dir.display()))?;
    let decl_path = Config::tool_declaration_file(&decl.name);
    let stored = StoredFunctionDeclaration::from(decl);
    let json_out = serde_json::to_string_pretty(&stored)?;
    write_file_atomic(&decl_path, json_out.as_bytes(), false)?;

    // Cleanly remove duplicate entry from legacy `functions.json` if present
    let legacy_file = Config::functions_file();
    if legacy_file.exists() {
        if let Ok(content) = read_to_string(&legacy_file) {
            if let Ok(mut legacy_list) =
                serde_json::from_str::<Vec<StoredFunctionDeclaration>>(&content)
            {
                let before = legacy_list.len();
                legacy_list.retain(|d| d.name != decl.name);
                if legacy_list.len() != before {
                    let out = serde_json::to_string_pretty(&legacy_list)?;
                    let _ = write_file_atomic(&legacy_file, out.as_bytes(), false);
                }
            }
        }
    }
    Ok(decl_path)
}

fn remove_tool_declarations(targets: &[String]) -> Result<()> {
    let target_set: HashSet<&str> = targets.iter().map(|s| s.as_str()).collect();
    for name in targets {
        let p = Config::tool_declaration_file(name);
        if p.is_file() {
            let _ = remove_file(&p);
        }
    }
    let legacy_file = Config::functions_file();
    if legacy_file.exists() {
        if let Ok(content) = read_to_string(&legacy_file) {
            if let Ok(mut legacy_list) =
                serde_json::from_str::<Vec<StoredFunctionDeclaration>>(&content)
            {
                let before = legacy_list.len();
                legacy_list.retain(|d| !target_set.contains(d.name.as_str()));
                if legacy_list.len() != before {
                    let out = serde_json::to_string_pretty(&legacy_list)?;
                    write_file_atomic(&legacy_file, out.as_bytes(), false)?;
                }
            }
        }
    }
    Ok(())
}

fn update_json_description(decl: &FunctionDeclaration) -> Result<()> {
    let new_desc = Text::new(tr(
        "New tool description (Enter to keep current):",
        "输入新的工具功能描述（直接回车保留当前）：",
    ))
    .with_default(&decl.description)
    .prompt()?
    .trim()
    .to_string();
    if !new_desc.is_empty() && new_desc != decl.description {
        let mut updated = decl.clone();
        updated.description = new_desc;
        save_split_tool_declaration(&updated)?;
    }
    Ok(())
}

fn reedit_declarative_cli_tool(config: &GlobalConfig, decl: &FunctionDeclaration) -> Result<()> {
    let cur_params = extract_params_from_declaration(decl);
    let cur_meta = decl.tool_meta.clone().unwrap_or_default();

    let new_desc = Text::new(tr(
        "Tool description (Enter to keep current):",
        "工具功能描述（直接回车保留当前）：",
    ))
    .with_default(&decl.description)
    .with_validator(|s: &str| {
        if s.trim().is_empty() {
            Ok(Validation::Invalid(msg_required().into()))
        } else {
            Ok(Validation::Valid)
        }
    })
    .prompt()?
    .trim()
    .to_string();

    println!();
    print_params_preview(&cur_params);

    let opt_keep_params = tr("Keep current parameters unchanged", "保持当前参数不变");
    let opt_bulk_params = tr(
        "Re-enter parameters in `|` format (supports `:::` multi-line)",
        "使用 `|` 格式重新输入参数（支持 `:::` 多行批量编辑）",
    );
    let opt_editor_params = tr(
        "Edit parameters in external editor (`|` table format)",
        "用外部编辑器以 `|` 表格修改当前参数",
    );
    let param_choice = localized_select(
        tr("How to edit tool parameters?", "如何编辑工具参数？"),
        vec![opt_keep_params, opt_bulk_params, opt_editor_params],
    )
    .prompt()?;

    let new_params = if param_choice == opt_bulk_params {
        prompt_params_bulk(Some(&cur_params))?
    } else if param_choice == opt_editor_params {
        prompt_params_in_editor(config, &cur_params)?
    } else {
        cur_params
    };

    let new_command = prompt_required_command(cur_meta.effective_command())?;
    let new_interpreter = prompt_optional_interpreter(cur_meta.interpreter.as_deref())?;
    let new_cwd = prompt_optional_cwd(cur_meta.cwd.as_deref())?;
    let new_stdin = prompt_optional_stdin_param(&new_params, cur_meta.stdin_param.as_deref())?;

    let updated = build_declarative_cli_declaration(
        &decl.name,
        &new_desc,
        &new_params,
        &new_command,
        new_interpreter.as_deref(),
        new_cwd.as_deref(),
        new_stdin.as_deref(),
        Some(&cur_meta),
    );
    let decl_path = save_split_tool_declaration(&updated)?;
    config.write().reload_functions()?;

    println!(
        "✓ {} '{}' -> {}",
        tr("Saved declarative CLI tool", "已保存声明式直调工具"),
        decl.name,
        decl_path.display()
    );
    Ok(())
}

fn format_param_default_value(val: &serde_json::Value) -> String {
    match val {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Bool(b) => b.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        other => other.to_string(),
    }
}

fn parse_param_bool(raw: &str, default_val: bool) -> Result<bool> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(default_val);
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "true" | "t" | "1" | "y" | "yes" | "required" | "req" | "是" | "必填" => Ok(true),
        "false" | "f" | "0" | "n" | "no" | "optional" | "opt" | "否" | "可选" => Ok(false),
        other => bail!(
            "{} '{}' ({})",
            tr("Invalid boolean flag", "无效的布尔值"),
            other,
            tr(
                "use true/false, 1/0, y/n",
                "请填写 true/false、1/0、y/n 或 是/否"
            )
        ),
    }
}

fn is_header_line(cols: &[&str]) -> bool {
    if cols.len() < 2 {
        return false;
    }
    let c0 = cols[0].trim().to_ascii_lowercase();
    let c1 = cols[1].trim().to_ascii_lowercase();
    (c0 == "name" || c0 == "参数名称" || c0 == "参数名")
        && (c1 == "type" || c1 == "参数类型" || c1 == "类型")
}

/// Parse one or more pipe-delimited parameter definitions:
/// `name|type|required|default|desc|cli`
/// Note: supports `|` inside brackets like `str[a|b|c]` without breaking column splitting!
fn split_pipe_respecting_brackets(line: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (i, ch) in line.char_indices() {
        match ch {
            '[' => depth += 1,
            ']' => depth = depth.saturating_sub(1),
            '|' if depth == 0 => {
                parts.push(&line[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&line[start..]);
    parts
}

fn parse_tool_params_lines(raw: &str) -> Result<Vec<ParamMeta>> {
    let mut params = Vec::new();
    let mut seen_names = HashSet::new();

    for (idx, raw_line) in raw.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
            continue;
        }
        let cols = split_pipe_respecting_brackets(line);
        if is_header_line(&cols) {
            continue;
        }
        if cols.len() > 6 {
            bail!(
                "{} {line_no}: {} ({} > 6)",
                tr("Line", "第"),
                tr(
                    "too many '|' columns; expected at most 6: name|type|required|default|desc|cli",
                    "行包含过多 '|' 分隔列，最多 6 列：参数名称|参数类型|是否必填|默认值|说明|命令行选项"
                ),
                cols.len()
            );
        }

        let name = cols[0].trim();
        if validate_tool_ident(name).is_err() {
            bail!(
                "{} {line_no}: {} '{name}'",
                tr("Line", "第"),
                tr(
                    "invalid parameter name (use ASCII letters, digits, '_' or '-')",
                    "行参数名称无效（仅支持英文字母、数字、下划线或短横线）："
                )
            );
        }
        if !seen_names.insert(name.to_string()) {
            bail!(
                "{} {line_no}: {} '{name}'",
                tr("Line", "第"),
                tr("duplicate parameter name", "行存在重复的参数名称：")
            );
        }

        let raw_type = cols.get(1).copied().unwrap_or("");
        let schema = parse_type_spec_to_schema(raw_type)
            .with_context(|| format!("{} {line_no}", tr("Line", "第")))?;

        let raw_req = cols.get(2).copied().unwrap_or("");
        let required = parse_param_bool(raw_req, false)
            .with_context(|| format!("{} {line_no}", tr("Line", "第")))?;

        let raw_default = cols.get(3).copied().unwrap_or("").trim();
        let default = if raw_default.is_empty() {
            None
        } else {
            let unquoted = if ((raw_default.starts_with('"') && raw_default.ends_with('"'))
                || (raw_default.starts_with('\'') && raw_default.ends_with('\'')))
                && raw_default.len() >= 2
            {
                &raw_default[1..raw_default.len() - 1]
            } else {
                raw_default
            };
            Some(
                parse_typed_default(unquoted, &schema)
                    .with_context(|| format!("{} {line_no}", tr("Line", "第")))?,
            )
        };

        let raw_desc = cols.get(4).copied().unwrap_or("").trim();
        let description = if raw_desc.is_empty() {
            name.to_string()
        } else {
            raw_desc.to_string()
        };

        let raw_cli = cols.get(5).copied().unwrap_or("").trim();
        let cli_flag = if raw_cli.is_empty() {
            None
        } else {
            Some(raw_cli.to_string())
        };

        params.push(ParamMeta {
            name: name.to_string(),
            schema,
            description,
            required,
            default,
            cli_flag,
        });
    }

    Ok(params)
}

fn format_params_as_pipe_lines(params: &[ParamMeta]) -> String {
    params
        .iter()
        .map(|p| {
            let typ = format_schema_type_compact(&p.schema);
            let req = if p.required { "true" } else { "" };
            let def = p
                .default
                .as_ref()
                .map(format_param_default_value)
                .unwrap_or_default();
            let desc = if p.description == p.name {
                ""
            } else {
                p.description.as_str()
            };
            let cli = p.cli_flag.as_deref().unwrap_or("");
            format!("{}|{typ}|{req}|{def}|{desc}|{cli}", p.name)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn print_params_preview(params: &[ParamMeta]) {
    if params.is_empty() {
        println!("  {}", dimmed_text(tr("(no parameters)", "（无输入参数）")));
        return;
    }
    println!(
        "{}",
        dimmed_text(&format!(
            "{} ({}):",
            tr("Parsed parameters", "已识别参数"),
            params.len()
        ))
    );
    for (i, p) in params.iter().enumerate() {
        let req = if p.required {
            tr("required", "必填")
        } else {
            tr("optional", "可选")
        };
        let def_str = p
            .default
            .as_ref()
            .map(|d| {
                format!(
                    ", {}={}",
                    tr("default", "默认"),
                    format_param_default_value(d)
                )
            })
            .unwrap_or_default();
        let cli_str = match &p.cli_flag {
            Some(f) => format!(", cli={f}"),
            None => format!(", {}", tr("positional", "位置参数")),
        };
        println!(
            "  {}. {:<16} ({}, {req}{def_str}{cli_str})  {}",
            i + 1,
            p.name,
            format_schema_type_compact(&p.schema),
            p.description
        );
    }
}

fn print_param_input_guide() {
    println!();
    println!(
        "{}",
        tr(
            "Parameter definition format (separate fields with `|`; trailing empty fields can be omitted):",
            "参数批量配置格式（字段用 `|` 分隔，尾部置空字段可直接省略）："
        )
    );
    println!(
        "  {}",
        dimmed_text(tr(
            "name|type|required|default|desc|cli",
            "参数名称|参数类型|是否必填|默认值|说明|命令行选项  （英文：name|type|required|default|desc|cli）"
        ))
    );
    println!(
        "  {}",
        dimmed_text(tr(
            "• Types: str, int, num, bool, enum `str[a|b]`, array `list[str]` / `str[]`; cli supports `-p`, `--k=`, `!--no-flag` (negated bool)",
            "• 类型支持：str/int/num/bool、枚举 `str[a|b]`、数组 `list[str]`/`str[]`；cli 支持 `-p`、`--k=`、反义布尔开关 `!--no-cache`"
        ))
    );
    println!(
        "  {}",
        dimmed_text(tr(
            "• Input mode: enter 1 line directly, OR type `:::` + Enter for multi-line paste (end with `:::` + Enter), OR Enter for none",
            "• 录入方式：直接填 1 行即单参数；输入 `:::` 回车进入多行批量模式（再输入 `:::` 回车结束）；直接回车表示无参数"
        ))
    );
    println!(
        "  {}",
        dimmed_text(tr(
            "• Example:  city|str|true||City name|   /   days|int||3|Days|--days   /   unit|str[c|f]||c|Unit|-u",
            "• 填写示例：city|str|true||城市名称|   /   days|int||3|预报天数|--days   /   unit|str[c|f]||c|单位|-u"
        ))
    );
}

fn read_multiline_until_fence(initial_after_fence: &str) -> Result<String> {
    println!(
        "{}",
        dimmed_text(tr(
            "Multi-line mode active: enter/paste one parameter per line, then type `:::` on a new line and press Enter to finish.",
            "已进入多行编辑模式：每行一个参数（支持直接粘贴多行），最后新起一行输入 `:::` 回车结束。"
        ))
    );
    let mut lines = Vec::new();
    let trimmed_init = initial_after_fence.trim();
    if !trimmed_init.is_empty() {
        lines.push(trimmed_init.to_string());
    }
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    loop {
        print!("... ");
        let _ = stdout.flush();
        let mut buf = String::new();
        let n = stdin.read_line(&mut buf)?;
        if n == 0 {
            break;
        }
        let trimmed = buf.trim();
        if trimmed == ":::" {
            break;
        }
        if let Some(before_end) = trimmed.strip_suffix(":::") {
            let before_end = before_end.trim();
            if !before_end.is_empty() {
                lines.push(before_end.to_string());
            }
            break;
        }
        lines.push(buf.trim_end_matches(['\r', '\n']).to_string());
    }
    Ok(lines.join("\n"))
}

fn prompt_params_bulk(existing: Option<&[ParamMeta]>) -> Result<Vec<ParamMeta>> {
    print_param_input_guide();
    if let Some(prev) = existing {
        if !prev.is_empty() {
            println!(
                "\n{}:\n{}",
                dimmed_text(tr("Current parameters", "当前已配置参数")),
                format_params_as_pipe_lines(prev)
            );
        }
    }

    loop {
        let first_line = Text::new(tr(
            "Parameters (`:::` for multi-line, single `|` line, or Enter for none):",
            "输入参数（输入 `:::` 进入多行编辑，或单行 `|` 格式，直接回车表示无参数）：",
        ))
        .prompt()?;
        let trimmed = first_line.trim();
        if trimmed.is_empty() {
            return Ok(vec![]);
        }

        let raw_block = if let Some(after_start) = trimmed.strip_prefix(":::") {
            if let Some(inline_body) = after_start.trim().strip_suffix(":::") {
                inline_body.to_string()
            } else {
                read_multiline_until_fence(after_start)?
            }
        } else {
            trimmed.to_string()
        };

        match parse_tool_params_lines(&raw_block) {
            Ok(params) => {
                print_params_preview(&params);
                if localized_confirm(
                    tr("Confirm these parameters?", "确认使用以上参数配置？"),
                    true,
                )
                .prompt()?
                {
                    return Ok(params);
                }
            }
            Err(err) => {
                println!(
                    "{}",
                    warning_text(&format!(
                        "⚠ {}: {err:#}",
                        tr("Parameter parse error", "参数解析失败")
                    ))
                );
                println!(
                    "{}",
                    dimmed_text(tr("Please re-enter.", "请修正后重新输入。"))
                );
            }
        }
    }
}

fn prompt_params_in_editor(
    config: &GlobalConfig,
    existing: &[ParamMeta],
) -> Result<Vec<ParamMeta>> {
    let editor = config.read().editor()?;
    let tmp_guard = TempFileGuard::new(temp_file("-tool-params-", ".txt"));
    let header = tr(
        "# Format: name|type|required|default|desc|cli\n# Types: str, int, num, bool, str[a|b], list[str]\n# Lines starting with # are ignored.\n\n",
        "# 格式：参数名称|参数类型|是否必填|默认值|说明|命令行选项  （name|type|required|default|desc|cli）\n# 类型：str/int/num/bool、枚举 str[a|b]、数组 list[str]\n# 以 # 开头的行会被忽略。\n\n",
    );
    let initial = format!("{header}{}\n", format_params_as_pipe_lines(existing));
    std::fs::write(tmp_guard.path(), initial)?;

    loop {
        edit_file(&editor, tmp_guard.path())?;
        let content = read_to_string(tmp_guard.path())?;
        match parse_tool_params_lines(&content) {
            Ok(params) => {
                print_params_preview(&params);
                return Ok(params);
            }
            Err(err) => {
                println!(
                    "{}",
                    warning_text(&format!(
                        "⚠ {}: {err:#}",
                        tr("Parameter parse error", "参数解析失败")
                    ))
                );
                if !localized_confirm(
                    tr("Re-open editor to fix?", "是否重新打开编辑器修正？"),
                    true,
                )
                .prompt()?
                {
                    bail!("{}", tr("Canceled.", "已取消。"));
                }
            }
        }
    }
}

fn prompt_required_command(current: Option<&str>) -> Result<String> {
    let mut p = Text::new(tr(
        "Target CLI command or script path (executed natively by Rust):",
        "实际要直调的命令或脚本路径（由 Rust 原生拼参执行）：",
    ))
    .with_help_message(tr(
        "e.g. D:\\tools\\weather.py, `rg --color never`, or `curl -fsSL` (.py auto-detects local .venv)",
        "示例：D:\\tools\\weather.py 或 `rg --color never`（.py 自动识别同级 .venv 虚拟环境）",
    ))
    .with_validator(|s: &str| {
        if s.trim().is_empty() {
            Ok(Validation::Invalid(msg_required().into()))
        } else {
            Ok(Validation::Valid)
        }
    });
    if let Some(cur) = current {
        p = p.with_default(cur);
    }
    Ok(p.prompt()?.trim().to_string())
}

fn prompt_optional_interpreter(current: Option<&str>) -> Result<Option<String>> {
    let mut p = Text::new(tr(
        "Explicit interpreter path/command (optional, Enter for auto-detect / .venv, '-' to clear):",
        "显式解释器路径/命令（可选，回车自动探测或使用 .venv，输入 '-' 清空）：",
    ))
    .with_help_message(tr(
        "e.g. D:\\envs\\mytool\\.venv\\Scripts\\python.exe, `uv run python`, or `pwsh -NoProfile`",
        "示例：D:\\envs\\mytool\\.venv\\Scripts\\python.exe、`uv run python` 或 `pwsh -NoProfile`",
    ));
    if let Some(cur) = current {
        p = p.with_default(cur);
    }
    let raw = p.prompt()?.trim().to_string();
    if raw.is_empty() || raw == "-" {
        Ok(None)
    } else {
        Ok(Some(raw))
    }
}

fn prompt_optional_cwd(current: Option<&str>) -> Result<Option<String>> {
    let mut p = Text::new(tr(
        "Working directory (optional, Enter to inherit current dir, '-' to clear):",
        "运行工作目录（可选，回车沿用当前目录，输入 '-' 清空）：",
    ));
    if let Some(cur) = current {
        p = p.with_default(cur);
    }
    let raw = p.prompt()?.trim().to_string();
    if raw.is_empty() || raw == "-" {
        Ok(None)
    } else {
        Ok(Some(raw))
    }
}

fn prompt_optional_stdin_param(
    params: &[ParamMeta],
    current: Option<&str>,
) -> Result<Option<String>> {
    if params.is_empty() {
        return Ok(None);
    }
    let none_label = tr(
        "(none — pass all parameters via CLI args)",
        "（无 — 全部参数通过命令行传入）",
    );
    let mut options = vec![none_label.to_string()];
    let mut start_cursor = 0usize;
    for (idx, p) in params.iter().enumerate() {
        if current == Some(p.name.as_str()) {
            start_cursor = idx + 1;
        }
        options.push(format!("{} — {}", p.name, p.description));
    }
    let picked = localized_select(
        tr(
            "Pipe one parameter to process stdin instead of CLI args? (optional)",
            "是否将某个参数通过标准输入 (stdin) 喂给目标程序？（适合大段文本，可选）",
        ),
        options,
    )
    .with_starting_cursor(start_cursor)
    .prompt()?;
    if picked == none_label {
        Ok(None)
    } else {
        Ok(picked.split_whitespace().next().map(String::from))
    }
}

fn extract_params_from_declaration(decl: &FunctionDeclaration) -> Vec<ParamMeta> {
    let required_set: HashSet<&str> = decl
        .parameters
        .required
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(|s| s.as_str())
        .collect();
    let cli_map = decl.tool_meta.as_ref().map(|m| &m.cli_flags);
    let Some(props) = &decl.parameters.properties else {
        return vec![];
    };
    props
        .iter()
        .map(|(name, schema)| ParamMeta {
            name: name.clone(),
            schema: schema.clone(),
            description: schema.description.clone().unwrap_or_default(),
            required: required_set.contains(name.as_str()),
            default: schema.default.clone(),
            cli_flag: cli_map.and_then(|m| m.get(name).cloned()),
        })
        .collect()
}

fn pick_script_language() -> Result<ScriptLang> {
    let has_py = which::which("python").is_ok()
        || which::which("python3").is_ok()
        || which::which("py").is_ok();
    let has_pwsh = which::which("pwsh").is_ok() || which::which("powershell").is_ok();
    let has_bash = which::which("bash").is_ok();
    let has_node = which::which("node").is_ok();

    let tag = |ok: bool| {
        if ok {
            tr("[detected]", "[已检测到]")
        } else {
            tr("[not detected]", "[未检测到]")
        }
    };

    #[cfg(windows)]
    let (options, langs) = (
        vec![
            format!(
                "Python (.py) {} — {}",
                tag(has_py),
                tr("recommended, cross-platform", "推荐，原生 JSON 且跨平台")
            ),
            format!(
                "PowerShell (.ps1) {} — {}",
                tag(has_pwsh),
                tr("Windows built-in", "Windows 原生内置")
            ),
            format!(
                "Node.js (.js) {} — {}",
                tag(has_node),
                tr("JavaScript runtime", "JavaScript 运行时")
            ),
            format!(
                "Bash (.sh) {} — {}",
                tag(has_bash),
                tr("Unix / Git Bash", "Unix / Git Bash")
            ),
        ],
        vec![
            ScriptLang::Python,
            ScriptLang::PowerShell,
            ScriptLang::JavaScript,
            ScriptLang::Bash,
        ],
    );

    #[cfg(not(windows))]
    let (options, langs) = (
        vec![
            format!(
                "Python (.py) {} — {}",
                tag(has_py),
                tr(
                    "recommended, clean JSON parsing",
                    "推荐，原生 JSON 且易维护"
                )
            ),
            format!(
                "Bash (.sh) {} — {}",
                tag(has_bash),
                tr("lightweight Unix shell", "轻量级 Unix Shell 脚本")
            ),
            format!(
                "Node.js (.js) {} — {}",
                tag(has_node),
                tr("JavaScript runtime", "JavaScript 运行时")
            ),
            format!(
                "PowerShell (.ps1) {} — {}",
                tag(has_pwsh),
                tr("cross-platform pwsh", "跨平台 PowerShell")
            ),
        ],
        vec![
            ScriptLang::Python,
            ScriptLang::Bash,
            ScriptLang::JavaScript,
            ScriptLang::PowerShell,
        ],
    );

    let choice = localized_select(
        tr(
            "Choose script language (created directly in functions/tools/):",
            "选择脚本语言（直接创建单文件到 functions/tools/）：",
        ),
        options.clone(),
    )
    .prompt()?;
    let idx = options.iter().position(|o| o == &choice).unwrap_or(0);
    Ok(langs[idx])
}

/// Write a minimal ~20-line starter script carrying `@tool` metadata directly into `functions/tools/`.
/// No `.json` declaration file is generated — `Functions::init` parses the script header live.
fn write_starter_script(
    tools_dir: &Path,
    tool_name: &str,
    description: &str,
    lang: ScriptLang,
) -> Result<PathBuf> {
    let content = render_starter_script(tool_name, description, lang);
    let path = tools_dir.join(format!("{tool_name}.{}", lang.ext()));

    #[cfg(windows)]
    if lang == ScriptLang::PowerShell {
        let mut buf = Vec::with_capacity(3 + content.len());
        buf.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
        buf.extend_from_slice(content.as_bytes());
        write_file_atomic(&path, &buf, false)?;
        return Ok(path);
    }

    write_file_atomic(&path, content.as_bytes(), false)?;
    #[cfg(unix)]
    if matches!(lang, ScriptLang::Python | ScriptLang::Bash) {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
    }
    Ok(path)
}

fn render_starter_script(tool_name: &str, description: &str, lang: ScriptLang) -> String {
    let clean_desc = description.replace(['\r', '\n'], " ");
    match lang {
        ScriptLang::Python => format!(
            r#"#!/usr/bin/env python3
# -*- coding: utf-8 -*-
# @tool {clean_desc}
# @param input: str! 输入内容（按需增删 @param，支持 int/num/bool、str[a|b]、list[str]、= 默认值）
import json
import os
import sys

raw = os.environ.get("LLM_ARGS") or (sys.argv[1] if len(sys.argv) > 1 else "{{}}")
params = json.loads(raw)

# 直接 print 输出结果即可自动回传给大模型（也支持写入 $LLM_OUTPUT）
print(json.dumps({{"tool": "{tool_name}", "received": params}}, ensure_ascii=False))
"#
        ),
        ScriptLang::PowerShell => format!(
            r#"# @tool {clean_desc}
# @param input: str! 输入内容（按需增删 @param，支持 int/num/bool、str[a|b]、list[str]、= 默认值）
$ErrorActionPreference = "Stop"
$OutputEncoding = [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)

$raw = if ($env:LLM_ARGS) {{ $env:LLM_ARGS }} elseif ($args.Count -gt 0) {{ $args[0] }} else {{ "{{}}" }}
$params = $raw | ConvertFrom-Json

# 直接 Write-Output 即可自动回传给大模型
@{{ tool = "{tool_name}"; received = $params }} | ConvertTo-Json -Compress
"#
        ),
        ScriptLang::Bash => format!(
            r#"#!/usr/bin/env bash
# @tool {clean_desc}
# @param input: str! 输入内容（按需增删 @param，支持 int/num/bool、str[a|b]、list[str]、= 默认值）
set -euo pipefail

RAW_ARGS="${{LLM_ARGS:-${{1:-{{}}}}}}"
# 直接输出到 stdout 即可自动回传给大模型
printf '%s\n' "$RAW_ARGS"
"#
        ),
        ScriptLang::JavaScript => format!(
            r#"#!/usr/bin/env node
// @tool {clean_desc}
// @param input: str! 输入内容（按需增删 @param，支持 int/num/bool、str[a|b]、list[str]、= 默认值）
const raw = process.env.LLM_ARGS || process.argv[2] || "{{}}";
const params = JSON.parse(raw);

// 直接 console.log 输出即可自动回传给大模型
console.log(JSON.stringify({{ tool: "{tool_name}", received: params }}));
"#
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool_script::{parse_script_header, ScriptParseOutcome};

    #[test]
    fn test_starter_scripts_are_all_auto_discoverable() {
        for lang in [
            ScriptLang::Python,
            ScriptLang::PowerShell,
            ScriptLang::Bash,
            ScriptLang::JavaScript,
        ] {
            let content = render_starter_script("demo_tool", "Demo tool description", lang);
            let path = PathBuf::from(format!("functions/tools/demo_tool.{}", lang.ext()));
            let outcome = parse_script_header(&content, &path, "demo_tool", lang.ext());
            match outcome {
                ScriptParseOutcome::Parsed(decl) => {
                    assert_eq!(decl.name, "demo_tool");
                    assert_eq!(decl.description, "Demo tool description");
                    assert_eq!(decl.output_mode, ToolOutputMode::Auto);
                    assert!(decl
                        .parameters
                        .properties
                        .as_ref()
                        .unwrap()
                        .contains_key("input"));
                }
                other => panic!("starter script for {lang:?} failed to parse: {other:?}"),
            }
        }
    }

    #[test]
    fn test_extract_params_from_declaration_preserves_order_required_default_and_cli() {
        let decl: FunctionDeclaration = serde_json::from_value(json!({
            "name": "query_order",
            "description": "Query order details",
            "parameters": {
                "type": "object",
                "properties": {
                    "order_id": { "type": "string", "description": "Order ID" },
                    "limit": { "type": "integer", "description": "Max rows", "default": 20 },
                    "verbose": { "type": "boolean", "description": "Include logs" }
                },
                "required": ["order_id"]
            },
            "x_tool": {
                "command": "D:\\tools\\order.py",
                "cli_flags": { "limit": "--limit", "verbose": "-v" }
            }
        }))
        .unwrap();
        let params = extract_params_from_declaration(&decl);
        assert_eq!(params.len(), 3);
        assert_eq!(params[0].name, "order_id");
        assert!(params[0].required);
        assert_eq!(params[0].cli_flag, None);
        assert_eq!(params[1].name, "limit");
        assert!(!params[1].required);
        assert_eq!(params[1].default, Some(json!(20)));
        assert_eq!(params[1].cli_flag.as_deref(), Some("--limit"));
        assert_eq!(params[2].name, "verbose");
        assert_eq!(params[2].cli_flag.as_deref(), Some("-v"));
    }

    #[test]
    fn test_parse_tool_params_lines_supports_enum_array_defaults_and_roundtrip() {
        let raw = r#"
# header and comments should be ignored
参数名称|参数类型|是否必填|默认值|说明|命令行选项
city|str|true||城市名称|
days|int||3|预报天数|--days
ratio|num||0.75|置信度|--ratio=
indices|bool|否|true|输出生活指数|--indices
unit|str[celsius|fahrenheit]||celsius|温度单位|-u
tags|list[str]|||过滤标签|-t
tag
"#;
        let params = parse_tool_params_lines(raw).unwrap();
        assert_eq!(params.len(), 7);

        assert_eq!(params[0].name, "city");
        assert_eq!(params[0].schema.type_value.as_deref(), Some("string"));
        assert!(params[0].required);

        assert_eq!(params[1].name, "days");
        assert_eq!(params[1].schema.type_value.as_deref(), Some("integer"));
        assert_eq!(params[1].default, Some(json!(3)));
        assert_eq!(params[1].cli_flag.as_deref(), Some("--days"));

        assert_eq!(params[4].name, "unit");
        assert_eq!(
            params[4].schema.enum_value.as_ref().unwrap(),
            &vec!["celsius".to_string(), "fahrenheit".to_string()]
        );
        assert_eq!(params[4].default, Some(json!("celsius")));
        assert_eq!(params[4].cli_flag.as_deref(), Some("-u"));

        assert_eq!(params[5].name, "tags");
        assert_eq!(params[5].schema.type_value.as_deref(), Some("array"));
        assert_eq!(
            params[5]
                .schema
                .items
                .as_ref()
                .unwrap()
                .type_value
                .as_deref(),
            Some("string")
        );
        assert_eq!(params[5].cli_flag.as_deref(), Some("-t"));

        assert_eq!(params[6].name, "tag");
        assert_eq!(params[6].description, "tag");

        // Roundtrip formatting -> parsing
        let formatted = format_params_as_pipe_lines(&params);
        let reparsed = parse_tool_params_lines(&formatted).unwrap();
        assert_eq!(reparsed.len(), params.len());
        for (a, b) in reparsed.iter().zip(params.iter()) {
            assert_eq!(a.name, b.name);
            assert_eq!(a.required, b.required);
            assert_eq!(a.default, b.default);
            assert_eq!(a.cli_flag, b.cli_flag);
            assert_eq!(
                format_schema_type_compact(&a.schema),
                format_schema_type_compact(&b.schema)
            );
        }

        // Error cases
        assert!(parse_tool_params_lines("bad name|str").is_err());
        assert!(parse_tool_params_lines("days|int||not_an_int").is_err());
        assert!(parse_tool_params_lines("x|unknown_type").is_err());
        assert!(parse_tool_params_lines("a|str\na|int").is_err());
        assert!(parse_tool_params_lines("u|str[a|b]||invalid").is_err());
    }
}
