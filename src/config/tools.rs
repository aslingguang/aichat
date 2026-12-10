use super::*;
use crate::function::{
    eval_tool_calls, resolve_function_binary, sanitize_param_ident, FunctionDeclaration,
    JsonSchema, ToolCall,
};
use crate::i18n::{localized_confirm, localized_multiselect, localized_select, msg_required, tr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum SkeletonLang {
    Python,
    PowerShell,
    Cmd,
    Bash,
}

#[derive(Debug, Clone)]
struct ParamMeta {
    name: String,
    json_type: String,
    description: String,
    required: bool,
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
            tr("declarations", "声明文件"),
            Self::functions_file().display()
        ));
        lines.push(format!(
            "{}: {}",
            tr("bin_dir", "可执行脚本目录"),
            Self::functions_bin_dir().display()
        ));

        let decls = self.functions.declarations();
        let bin_dirs = vec![Self::functions_bin_dir()];
        if decls.is_empty() {
            lines.push(format!(
                "\n{}",
                tr(
                    "(No tools declared yet. Run `aichat-lg --add-tool` to create functions.json entry and a parameter-extracting script skeleton in functions/bin/.)",
                    "（尚未配置任何工具。运行 `aichat-lg --add-tool` 填写参数，自动生成 functions.json 声明和 functions/bin/ 参数提取脚本骨架。）"
                )
            ));
        } else {
            lines.push(format!(
                "\n{} ({}):",
                tr("Declared Tools", "已声明工具"),
                decls.len()
            ));
            for decl in decls {
                let status = if resolve_function_binary(&decl.name, &bin_dirs).is_some() {
                    "✓"
                } else {
                    "✗"
                };
                let first_line = decl.description.lines().next().unwrap_or("").trim();
                lines.push(format!("  {status} {:<20} {first_line}", decl.name));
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

    /// Guide the user to define tool parameters, update `functions/functions.json`,
    /// and generate a clean executable script skeleton in `functions/bin/` that
    /// pre-extracts every declared parameter into local variables and writes back to `$LLM_OUTPUT`.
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

        let functions_file = Self::functions_file();
        let bin_dir = Self::functions_bin_dir();
        create_dir_all(&bin_dir)
            .with_context(|| format!("Failed to create '{}'", bin_dir.display()))?;

        let mut existing: Vec<FunctionDeclaration> = if functions_file.exists() {
            let content = read_to_string(&functions_file)?;
            serde_json::from_str(&content).unwrap_or_default()
        } else {
            vec![]
        };

        let tool_name = match name_arg {
            Some(n) => {
                let t = n.trim();
                if t.is_empty()
                    || !t
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
                    bail!(
                        "{}",
                        tr(
                            "Invalid tool name (use ASCII letters, digits, '_' or '-').",
                            "无效的工具名称（仅支持英文字母、数字、下划线或短横线）。"
                        )
                    );
                }
                t.to_string()
            }
            None => Text::new(tr(
                "Tool name (e.g. query_db, check_service):",
                "输入工具名称（仅限英文/数字/下划线，如 query_db、check_service）：",
            ))
            .with_validator(|s: &str| {
                let t = s.trim();
                if t.is_empty() {
                    Ok(Validation::Invalid(msg_required().into()))
                } else if !t
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                {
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
            .to_string(),
        };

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

        let mut props = IndexMap::new();
        let mut required_fields = Vec::new();
        let mut params_meta = Vec::new();

        while localized_confirm(
            if params_meta.is_empty() {
                tr(
                    "Add an input parameter for this tool?",
                    "是否为该工具添加一个输入参数？",
                )
            } else {
                tr(
                    "Add another input parameter?",
                    "是否继续添加下一个输入参数？",
                )
            },
            params_meta.is_empty(),
        )
        .prompt()?
        {
            let pname = Text::new(tr("Parameter name (ASCII):", "参数名（英文标识符）："))
                .with_validator(|s: &str| {
                    let t = s.trim();
                    if t.is_empty() {
                        Ok(Validation::Invalid(msg_required().into()))
                    } else if !t
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                    {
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
                .to_string();
            let ptype = localized_select(
                tr("Parameter JSON type:", "参数 JSON 类型："),
                vec!["string", "number", "integer", "boolean"],
            )
            .prompt()?;
            let pdesc = Text::new(tr("Parameter description:", "参数说明："))
                .with_default(&pname)
                .prompt()?
                .trim()
                .to_string();
            let is_req = localized_confirm(
                tr("Is this parameter required?", "该参数是否为必填？"),
                true,
            )
            .prompt()?;
            let cli_flag = prompt_param_cli_flag(&pname, ptype)?;

            props.insert(
                pname.clone(),
                JsonSchema {
                    type_value: Some(ptype.to_string()),
                    description: Some(pdesc.clone()),
                    properties: None,
                    items: None,
                    any_of: None,
                    enum_value: None,
                    default: None,
                    required: None,
                },
            );
            if is_req && !required_fields.contains(&pname) {
                required_fields.push(pname.clone());
            }
            params_meta.push(ParamMeta {
                name: pname,
                json_type: ptype.to_string(),
                description: pdesc,
                required: is_req,
                cli_flag,
            });
        }

        let target_cmd = prompt_target_command()?;
        let lang = pick_skeleton_language()?;

        let decl = FunctionDeclaration {
            name: tool_name.clone(),
            description,
            parameters: JsonSchema {
                type_value: Some("object".into()),
                description: None,
                properties: Some(props),
                items: None,
                any_of: None,
                enum_value: None,
                default: None,
                required: if required_fields.is_empty() {
                    None
                } else {
                    Some(required_fields)
                },
            },
            agent: false,
        };

        if let Some(pos) = existing.iter().position(|d| d.name == tool_name) {
            let overwrite = localized_confirm(
                &format!(
                    "{} '{tool_name}'?",
                    tr(
                        "Tool already exists. Overwrite declaration & skeleton script for",
                        "工具已存在，是否覆盖 functions.json 声明与脚本骨架："
                    )
                ),
                false,
            )
            .prompt()?;
            if !overwrite {
                println!("{}", tr("Canceled.", "已取消。"));
                return Ok(tool_name);
            }
            existing[pos] = decl;
        } else {
            existing.push(decl);
        }

        let json_out = serde_json::to_string_pretty(&existing)?;
        write_file_atomic(&functions_file, json_out.as_bytes(), false)?;

        let script_path = write_tool_skeleton(
            &bin_dir,
            &tool_name,
            &params_meta,
            target_cmd.as_deref(),
            lang,
        )?;

        let open_default = target_cmd.is_none();
        if localized_confirm(
            if target_cmd.is_some() {
                tr(
                    "Generated runnable script. Open it in your external editor to inspect/tweak?",
                    "已生成可直接运行的脚本，是否用外部编辑器打开查看或微调？",
                )
            } else {
                tr(
                    "Open the generated script skeleton in your external editor now?",
                    "是否立即用外部编辑器打开脚本骨架以填入实际工具路径？",
                )
            },
            open_default,
        )
        .prompt()?
        {
            if let Ok(editor) = config.read().editor() {
                edit_file(&editor, &script_path)?;
            }
        }

        config.write().functions = Functions::init(&functions_file)?;

        println!(
            "✓ {} '{tool_name}'\n  {}: {}\n  {}: {}",
            tr(
                "Generated tool declaration & skeleton",
                "已生成工具声明与单文件脚本骨架"
            ),
            tr("Declaration (functions.json)", "声明文件 (functions.json)"),
            functions_file.display(),
            tr(
                "Executable skeleton (edit this file)",
                "可执行脚本骨架（直接编辑此文件即可）"
            ),
            script_path.display()
        );
        println!(
            "  {}: aichat-lg --update-tool {tool_name}",
            tr(
                "Edit or regenerate skeleton anytime",
                "随时编辑或重新生成骨架"
            )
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
        let functions_file = Self::functions_file();
        let mut existing: Vec<FunctionDeclaration> = if functions_file.exists() {
            let content = read_to_string(&functions_file)
                .with_context(|| format!("Failed to read '{}'", functions_file.display()))?;
            serde_json::from_str(&content).with_context(|| {
                format!(
                    "{} '{}'",
                    tr(
                        "Invalid JSON in functions.json:",
                        "functions.json 语法解析失败："
                    ),
                    functions_file.display()
                )
            })?
        } else {
            vec![]
        };
        if existing.is_empty() {
            bail!(
                "{}",
                tr(
                    "No tools declared yet. Run `aichat-lg --add-tool` first.",
                    "尚未配置任何工具。请先运行 `aichat-lg --add-tool`。"
                )
            );
        }

        let bin_dir = Self::functions_bin_dir();
        let bin_dirs = vec![bin_dir.clone()];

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
                        let missing_tag = if resolve_function_binary(&d.name, &bin_dirs).is_none() {
                            tr(" [missing skeleton]", " [缺失骨架]")
                        } else {
                            ""
                        };
                        let desc = d.description.lines().next().unwrap_or("").trim();
                        if desc.is_empty() {
                            format!("{}{missing_tag}", d.name)
                        } else {
                            format!("{:<20}{missing_tag}  {desc}", d.name)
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

        let opt_script = tr(
            "Edit script skeleton in external editor",
            "用外部编辑器编辑工具脚本骨架",
        );
        let opt_regen = tr(
            "Regenerate script skeleton from functions.json",
            "根据 functions.json 重新生成脚本骨架",
        );
        let opt_desc = tr("Update tool description", "修改工具功能描述");
        let opt_schema = tr(
            "Edit functions.json declaration file",
            "用外部编辑器编辑 functions.json 声明",
        );
        let action = localized_select(
            &format!(
                "{} '{tool_name}':",
                tr("How to update tool", "如何修改工具")
            ),
            vec![opt_script, opt_regen, opt_desc, opt_schema],
        )
        .prompt()?;

        if action == opt_regen {
            let decl = existing
                .iter()
                .find(|d| d.name == tool_name)
                .ok_or_else(|| {
                    anyhow!("{} '{tool_name}'", tr("Tool not found:", "未找到工具："))
                })?;
            return regenerate_tool_skeleton(config, &functions_file, decl);
        }

        let editor = config.read().editor()?;
        if action == opt_script {
            let script_path = find_editable_tool_script(&bin_dir, &tool_name);
            edit_file(&editor, &script_path)?;
        } else if action == opt_desc {
            if let Some(decl) = existing.iter_mut().find(|d| d.name == tool_name) {
                let new_desc = Text::new(tr(
                    "New tool description (Enter to keep current):",
                    "输入新的工具功能描述（直接回车保留当前）：",
                ))
                .with_default(&decl.description)
                .prompt()?
                .trim()
                .to_string();
                if !new_desc.is_empty() {
                    decl.description = new_desc;
                    let json_out = serde_json::to_string_pretty(&existing)?;
                    write_file_atomic(&functions_file, json_out.as_bytes(), false)?;
                }
            }
        } else {
            edit_file(&editor, &functions_file)?;
            let updated_content = read_to_string(&functions_file)?;
            let updated_decls: Vec<FunctionDeclaration> = serde_json::from_str(&updated_content)
                .with_context(|| {
                    format!(
                        "{} '{}'",
                        tr(
                            "Invalid JSON in functions.json:",
                            "functions.json 语法解析失败："
                        ),
                        functions_file.display()
                    )
                })?;
            if let Some(decl) = updated_decls.iter().find(|d| d.name == tool_name) {
                if localized_confirm(
                    &format!(
                        "{} '{tool_name}'?",
                        tr(
                            "Regenerate script skeleton from the updated functions.json for",
                            "是否根据刚修改的 functions.json 重新生成脚本骨架："
                        )
                    ),
                    false,
                )
                .prompt()?
                {
                    return regenerate_tool_skeleton(config, &functions_file, decl);
                }
            }
        }

        config.write().functions = Functions::init(&functions_file)?;
        println!("✓ {} '{tool_name}'.", tr("Updated tool", "已更新工具"));
        Ok(())
    }

    pub fn delete_tool(config: &GlobalConfig, name_arg: Option<&str>) -> Result<()> {
        let functions_file = Self::functions_file();
        let mut existing: Vec<FunctionDeclaration> = if functions_file.exists() {
            let content = read_to_string(&functions_file)?;
            serde_json::from_str(&content).unwrap_or_default()
        } else {
            vec![]
        };
        if existing.is_empty() {
            bail!(
                "{}",
                tr(
                    "No tools declared to delete.",
                    "当前没有可删除的已声明工具。"
                )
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

        let target_set: HashSet<&str> = targets.iter().map(|s| s.as_str()).collect();
        existing.retain(|d| !target_set.contains(d.name.as_str()));
        let json_out = serde_json::to_string_pretty(&existing)?;
        write_file_atomic(&functions_file, json_out.as_bytes(), false)?;

        let bin_dir = Self::functions_bin_dir();
        for name in &targets {
            if let Some(bin_path) = resolve_function_binary(name, std::slice::from_ref(&bin_dir)) {
                let _ = remove_file(&bin_path);
            }
            for ext in [
                "", ".cmd", ".bat", ".ps1", ".py", ".sh", ".js", ".mjs", ".cjs",
            ] {
                let p = bin_dir.join(format!("{name}{ext}"));
                if p.exists() && p.is_file() {
                    let _ = remove_file(&p);
                }
            }
        }
        config.write().functions = Functions::init(&functions_file)?;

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
        let decls = config.read().functions.declarations().to_vec();
        if decls.is_empty() {
            bail!(
                "{}",
                tr(
                    "No tools declared yet. Run `aichat-lg --add-tool` first.",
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
                    let typ = schema.type_value.as_deref().unwrap_or("string");
                    let prompt_label = if desc.is_empty() {
                        format!("{pname} ({typ}):")
                    } else {
                        format!("{pname} ({typ} - {desc}):")
                    };
                    let mut p = Text::new(&prompt_label);
                    if is_req {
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
                        let json_val = match typ {
                            "integer" => trimmed
                                .parse::<i64>()
                                .map(serde_json::Value::from)
                                .unwrap_or_else(|_| serde_json::Value::from(trimmed)),
                            "number" => trimmed
                                .parse::<f64>()
                                .map(serde_json::Value::from)
                                .unwrap_or_else(|_| serde_json::Value::from(trimmed)),
                            "boolean" => trimmed
                                .parse::<bool>()
                                .map(serde_json::Value::from)
                                .unwrap_or_else(|_| serde_json::Value::from(trimmed)),
                            _ => serde_json::Value::from(trimmed),
                        };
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
        let decls = config.read().functions.declarations().to_vec();
        if decls.is_empty() {
            println!(
                "{}",
                dimmed_text(tr(
                    "No tools declared yet. Run `--add-tool` to generate functions.json and a script skeleton in functions/bin/.",
                    "尚未配置任何工具。可立即通过向导填写参数，自动生成 functions.json 和 functions/bin/ 脚本骨架。"
                ))
            );
            if localized_confirm(
                tr(
                    "Create your first tool skeleton now?",
                    "是否立即创建第一个工具骨架？",
                ),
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
            tr(
                "all — Enable all declared tools",
                "all — 启用全部已声明工具",
            )
            .to_string(),
            tr("null — Disable tools for now", "null — 暂时关闭工具调用").to_string(),
        ];
        for (alias, targets) in &config.read().mapping_tools {
            options.push(format!("{alias} — [{}] {targets}", tr("alias", "别名")));
        }
        for d in &decls {
            let desc = d.description.lines().next().unwrap_or("").trim();
            options.push(format!("{} — {desc}", d.name));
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

fn regenerate_tool_skeleton(
    config: &GlobalConfig,
    functions_file: &Path,
    decl: &FunctionDeclaration,
) -> Result<()> {
    let bin_dir = Config::functions_bin_dir();
    create_dir_all(&bin_dir)
        .with_context(|| format!("Failed to create '{}'", bin_dir.display()))?;
    let bin_dirs = vec![bin_dir.clone()];

    if let Some(existing_bin) = resolve_function_binary(&decl.name, &bin_dirs) {
        let ok = localized_confirm(
            &format!(
                "{} '{}' ({})?",
                tr(
                    "Overwrite existing script for",
                    "已有脚本文件，确认覆盖重新生成（原有自定义代码将被替换）："
                ),
                decl.name,
                existing_bin.display()
            ),
            false,
        )
        .prompt()?;
        if !ok {
            println!("{}", tr("Canceled.", "已取消。"));
            return Ok(());
        }
    }

    let mut params_meta = extract_params_from_declaration(decl);
    let mut target_cmd = None;
    if localized_confirm(
        tr(
            "Configure CLI options/flags for parameters and target tool path/command?",
            "是否为各参数配置命令行选项（如 -p）并绑定实际调用的工具路径/命令？",
        ),
        false,
    )
    .prompt()?
    {
        for p in &mut params_meta {
            p.cli_flag = prompt_param_cli_flag(&p.name, &p.json_type)?;
        }
        target_cmd = prompt_target_command()?;
    }

    let lang = pick_skeleton_language()?;
    let script_path = write_tool_skeleton(
        &bin_dir,
        &decl.name,
        &params_meta,
        target_cmd.as_deref(),
        lang,
    )?;
    config.write().functions = Functions::init(functions_file)?;

    println!(
        "✓ {} '{}' -> {}",
        tr("Regenerated script skeleton for", "已重新生成脚本骨架"),
        decl.name,
        script_path.display()
    );

    let open_default = target_cmd.is_none();
    if localized_confirm(
        if target_cmd.is_some() {
            tr(
                "Generated runnable script. Open it in your external editor to inspect/tweak?",
                "已生成可直接运行的脚本，是否用外部编辑器打开查看或微调？",
            )
        } else {
            tr(
                "Open the generated script skeleton in your external editor now?",
                "是否立即用外部编辑器打开刚生成的脚本骨架？",
            )
        },
        open_default,
    )
    .prompt()?
    {
        if let Ok(editor) = config.read().editor() {
            edit_file(&editor, &script_path)?;
        }
    }
    Ok(())
}

fn prompt_param_cli_flag(param_name: &str, json_type: &str) -> Result<Option<String>> {
    let prompt_msg = format!(
        "{} '{}' ({}):",
        tr("CLI option/flag for parameter", "参数对应的命令行选项"),
        param_name,
        tr(
            "e.g. -p, --days; Enter = none/positional",
            "如 -p、--days；直接回车默认无选项/位置参数"
        )
    );
    let help = if json_type == "boolean" {
        tr(
            "When true, appends this switch (e.g. --indices); leave empty to pass value positionally",
            "布尔参数为 true 时自动追加该开关（如 --indices）；直接回车按位置参数传入",
        )
    } else {
        tr(
            "e.g. `-p` -> passes `-p <value>` (`--k=` -> `--k=<value>`); leave empty -> positional `<value>`",
            "如填 `-p` 会生成 `-p <值>`（填 `--k=` 生成 `--k=<值>`）；直接回车则直接作为位置参数传 `<值>`",
        )
    };
    let raw = Text::new(&prompt_msg)
        .with_help_message(help)
        .prompt()?
        .trim()
        .to_string();
    if raw.is_empty() {
        Ok(None)
    } else {
        Ok(Some(raw))
    }
}

fn prompt_target_command() -> Result<Option<String>> {
    let raw = Text::new(tr(
        "Target tool/script path or command (Enter to leave placeholder):",
        "实际要调用的工具/脚本路径或命令（直接回车保留占位符，稍后手填）：",
    ))
    .with_help_message(tr(
        "e.g. D:\\tools\\weather.py, `python D:\\weather.py -f json`, or `curl -fsSL` (.py/.ps1/.sh/.js auto-detected)",
        "示例：D:\\tools\\weather.py 或 `python D:\\weather.py -f json`（自动识别 .py/.ps1/.sh/.js 并拼接完整可用命令）",
    ))
    .prompt()?
    .trim()
    .to_string();
    if raw.is_empty() {
        Ok(None)
    } else {
        Ok(Some(raw))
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
    let Some(props) = &decl.parameters.properties else {
        return vec![];
    };
    props
        .iter()
        .map(|(name, schema)| ParamMeta {
            name: name.clone(),
            json_type: schema.type_value.clone().unwrap_or_else(|| "string".into()),
            description: schema.description.clone().unwrap_or_default(),
            required: required_set.contains(name.as_str()),
            cli_flag: None,
        })
        .collect()
}

fn pick_skeleton_language() -> Result<SkeletonLang> {
    let has_py = which::which("python").is_ok()
        || which::which("python3").is_ok()
        || which::which("py").is_ok();
    let has_pwsh = which::which("pwsh").is_ok();
    let has_powershell = which::which("powershell").is_ok();

    let py_tag = if has_py {
        tr("[detected]", "[已检测到]")
    } else {
        tr("[not detected]", "[未检测到]")
    };

    #[cfg(windows)]
    let (options, langs) = {
        let ps_tag = if has_pwsh {
            tr("[detected pwsh]", "[已检测到 pwsh]")
        } else if has_powershell {
            tr("[detected powershell]", "[已检测到 powershell]")
        } else {
            tr("[not detected]", "[未检测到]")
        };
        let opt_py = format!(
            "{} {py_tag}",
            tr(
                "Python (.py) — best for complex JSON & cross-platform",
                "Python (.py) — 推荐，原生解析 JSON、跨平台且易扩展"
            )
        );
        let opt_ps = format!(
            "{} {ps_tag}",
            tr(
                "PowerShell (.ps1) — native JSON & Windows built-in",
                "PowerShell (.ps1) — Windows 自带，原生 ConvertFrom-Json"
            )
        );
        let opt_cmd = format!(
            "{} {}",
            tr(
                "CMD batch (.cmd) — extracts LLM_ARGS fields into %var%",
                "CMD 批处理 (.cmd) — 自动从 LLM_ARGS 提取字段到 %变量%"
            ),
            tr("[built-in]", "[系统自带]")
        );
        (
            vec![opt_py, opt_ps, opt_cmd],
            vec![
                SkeletonLang::Python,
                SkeletonLang::PowerShell,
                SkeletonLang::Cmd,
            ],
        )
    };

    #[cfg(not(windows))]
    let (options, langs) = {
        let has_bash = which::which("bash").is_ok();
        let sh_tag = if has_bash {
            tr("[detected]", "[已检测到]")
        } else {
            tr("[not detected]", "[未检测到]")
        };
        let opt_sh = format!(
            "{} {sh_tag}",
            tr(
                "Bash (.sh) — lightweight Unix shell script",
                "Bash (.sh) — 推荐，轻量级 Unix Shell 脚本"
            )
        );
        let opt_py = format!(
            "{} {py_tag}",
            tr(
                "Python (.py) — native JSON & complex logic",
                "Python (.py) — 原生解析 JSON、适合复杂逻辑"
            )
        );
        let mut opts = vec![opt_sh, opt_py];
        let mut lgs = vec![SkeletonLang::Bash, SkeletonLang::Python];
        if has_pwsh {
            opts.push(format!(
                "{} {}",
                tr("PowerShell (.ps1)", "PowerShell (.ps1)"),
                tr("[detected pwsh]", "[已检测到 pwsh]")
            ));
            lgs.push(SkeletonLang::PowerShell);
        }
        (opts, lgs)
    };

    let choice = localized_select(
        tr(
            "Choose skeleton file type (single file in functions/bin/):",
            "选择要生成的脚本骨架类型（在 functions/bin/ 下仅生成单个对应文件）：",
        ),
        options.clone(),
    )
    .prompt()?;

    let idx = options.iter().position(|o| o == &choice).unwrap_or(0);
    Ok(langs[idx])
}

fn find_editable_tool_script(bin_dir: &Path, tool_name: &str) -> PathBuf {
    if let Some(bin) =
        resolve_function_binary(tool_name, std::slice::from_ref(&bin_dir.to_path_buf()))
    {
        return bin;
    }
    for ext in [".py", ".ps1", ".cmd", ".sh", ".js"] {
        let p = bin_dir.join(format!("{tool_name}{ext}"));
        if p.exists() {
            return p;
        }
    }
    #[cfg(windows)]
    {
        bin_dir.join(format!("{tool_name}.py"))
    }
    #[cfg(not(windows))]
    {
        bin_dir.join(format!("{tool_name}.sh"))
    }
}

/// Returns `(local_var_name, was_renamed)` to avoid overwriting critical OS/runtime env vars.
fn safe_local_var(ident: &str, is_windows: bool) -> (String, bool) {
    let collides = if is_windows {
        matches!(
            ident.to_ascii_uppercase().as_str(),
            "PATH"
                | "PATHEXT"
                | "COMSPEC"
                | "SYSTEMROOT"
                | "WINDIR"
                | "TEMP"
                | "TMP"
                | "LLM_ARGS"
                | "LLM_OUTPUT"
                | "PYTHONUTF8"
                | "PYTHONIOENCODING"
        )
    } else {
        matches!(ident, "PATH" | "IFS" | "LLM_ARGS" | "LLM_OUTPUT")
    };
    if collides {
        (format!("arg_{ident}"), true)
    } else {
        (ident.to_string(), false)
    }
}

/// Parse user-supplied target command or script path into argument tokens without
/// mangling Windows backslashes. If the entire trimmed input points to an existing file,
/// it is kept as a single path token even when containing spaces.
fn parse_target_command(raw: &str) -> Vec<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return vec![];
    }
    let unquoted = trimmed.trim_matches('"').trim_matches('\'');
    if !unquoted.is_empty() && Path::new(unquoted).is_file() {
        return vec![unquoted.to_string()];
    }

    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for ch in trimmed.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None => match ch {
                '"' | '\'' => quote = Some(ch),
                c if c.is_whitespace() => {
                    if !current.is_empty() {
                        tokens.push(std::mem::take(&mut current));
                    }
                }
                c => current.push(c),
            },
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum TargetToken {
    PythonExe,
    Literal(String),
}

fn resolve_target_tokens(target_cmd: &str, lang: SkeletonLang) -> Vec<TargetToken> {
    let tokens = parse_target_command(target_cmd);
    if tokens.is_empty() {
        return vec![];
    }
    let first_lower = tokens[0].to_ascii_lowercase();
    let mut out = Vec::with_capacity(tokens.len() + 4);
    if first_lower.ends_with(".py") {
        match lang {
            SkeletonLang::Python => out.push(TargetToken::PythonExe),
            SkeletonLang::PowerShell | SkeletonLang::Cmd => {
                out.push(TargetToken::Literal("python".into()))
            }
            SkeletonLang::Bash => out.push(TargetToken::Literal("python3".into())),
        }
    } else if first_lower.ends_with(".ps1") {
        let ps = if which::which("pwsh").is_ok() {
            "pwsh"
        } else {
            "powershell"
        };
        out.push(TargetToken::Literal(ps.into()));
        out.push(TargetToken::Literal("-NoProfile".into()));
        out.push(TargetToken::Literal("-ExecutionPolicy".into()));
        out.push(TargetToken::Literal("Bypass".into()));
        out.push(TargetToken::Literal("-File".into()));
    } else if first_lower.ends_with(".js")
        || first_lower.ends_with(".mjs")
        || first_lower.ends_with(".cjs")
    {
        out.push(TargetToken::Literal("node".into()));
    } else if first_lower.ends_with(".sh") {
        out.push(TargetToken::Literal("bash".into()));
    }
    for tok in tokens {
        out.push(TargetToken::Literal(tok));
    }
    out
}

fn format_param_flag_note(p: &ParamMeta) -> String {
    match &p.cli_flag {
        Some(flag) if p.json_type == "boolean" => format!(", 开关 {flag}"),
        Some(flag) => format!(", 选项 {flag}"),
        None => ", 位置参数".to_string(),
    }
}

fn py_str_lit(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| format!("\"{}\"", s.replace('"', "\\\"")))
}

fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn sh_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

fn cmd_quote_token(s: &str) -> String {
    if s.is_empty()
        || s.chars().any(|c| {
            c.is_whitespace() || matches!(c, '&' | '|' | '<' | '>' | '^' | '(' | ')' | '%')
        })
        || s.contains('\\')
        || s.contains('/')
    {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Write a SINGLE self-contained script skeleton into `functions/bin/` in the user's chosen format.
/// Any previous sibling file with a different extension for the same tool is removed so `functions/bin/`
/// strictly keeps one file per tool.
fn write_tool_skeleton(
    bin_dir: &Path,
    tool_name: &str,
    params: &[ParamMeta],
    target_cmd: Option<&str>,
    lang: SkeletonLang,
) -> Result<PathBuf> {
    // Clean up any stale sibling files so switching skeleton types leaves strictly one file.
    for ext in [
        "", ".cmd", ".bat", ".ps1", ".py", ".sh", ".js", ".mjs", ".cjs",
    ] {
        let p = bin_dir.join(format!("{tool_name}{ext}"));
        if p.exists() && p.is_file() {
            let _ = remove_file(&p);
        }
    }

    match lang {
        SkeletonLang::Python => {
            let content = render_python_skeleton(tool_name, params, target_cmd);
            let path = bin_dir.join(format!("{tool_name}.py"));
            write_file_atomic(&path, content.as_bytes(), false)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
            }
            Ok(path)
        }
        SkeletonLang::PowerShell => {
            let content = render_powershell_skeleton(tool_name, params, target_cmd);
            let path = bin_dir.join(format!("{tool_name}.ps1"));
            // On Windows, prepend UTF-8 BOM so Windows PowerShell 5.1 reads Chinese comments/strings cleanly.
            #[cfg(windows)]
            let file_bytes: Vec<u8> = {
                let mut buf = Vec::with_capacity(3 + content.len());
                buf.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
                buf.extend_from_slice(content.as_bytes());
                buf
            };
            #[cfg(not(windows))]
            let file_bytes: Vec<u8> = content.into_bytes();
            write_file_atomic(&path, &file_bytes, false)?;
            Ok(path)
        }
        SkeletonLang::Cmd => {
            let content = render_windows_cmd_skeleton(tool_name, params, target_cmd);
            let path = bin_dir.join(format!("{tool_name}.cmd"));
            write_file_atomic(&path, content.as_bytes(), false)?;
            Ok(path)
        }
        SkeletonLang::Bash => {
            let content = render_unix_sh_skeleton(tool_name, params, target_cmd);
            let path = bin_dir.join(format!("{tool_name}.sh"));
            write_file_atomic(&path, content.as_bytes(), false)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755));
            }
            Ok(path)
        }
    }
}

fn render_python_skeleton(
    tool_name: &str,
    params: &[ParamMeta],
    target_cmd: Option<&str>,
) -> String {
    let target_tokens = target_cmd
        .map(|raw| resolve_target_tokens(raw, SkeletonLang::Python))
        .unwrap_or_default();
    let has_target = !target_tokens.is_empty();

    let mut lines = vec![
        "#!/usr/bin/env python3".to_string(),
        "# -*- coding: utf-8 -*-".to_string(),
        "import json".to_string(),
        "import os".to_string(),
        "import subprocess".to_string(),
        "import sys".to_string(),
        String::new(),
        format!("# Tool: {tool_name}"),
        "# 1. 自动从 LLM_ARGS / sys.argv[1] (JSON) 提取参数到对应变量（兼容原版 aichat 与 llm-functions）"
            .to_string(),
        "raw_args = os.environ.get(\"LLM_ARGS\") or (sys.argv[1] if len(sys.argv) > 1 else \"{}\")"
            .to_string(),
        "params = json.loads(raw_args)".to_string(),
        String::new(),
        "# 2. 已提取的参数变量（来自 functions.json）".to_string(),
    ];

    if params.is_empty() {
        lines.push("# (该工具无输入参数)".to_string());
    } else {
        for p in params {
            let ident = sanitize_param_ident(&p.name);
            let req_tag = if p.required { "必填" } else { "可选" };
            let flag_note = format_param_flag_note(p);
            lines.push(format!(
                "{ident} = params.get({})  # {} ({req_tag}{flag_note}): {}",
                py_str_lit(&p.name),
                p.json_type,
                p.description
            ));
        }
    }

    lines.push(String::new());
    if has_target {
        lines.push(
            "# 3. 自动按参数选项映射组装并执行命令（可按需微调参数顺序或补充固定参数）".to_string(),
        );
        let base_expr: Vec<String> = target_tokens
            .iter()
            .map(|t| match t {
                TargetToken::PythonExe => "sys.executable".to_string(),
                TargetToken::Literal(s) => py_str_lit(s),
            })
            .collect();
        lines.push(format!("cmd = [{}]", base_expr.join(", ")));
    } else {
        lines.push(
            "# 3. TODO: 填入你实际工具/脚本的路径（替换下方占位符并取消 subprocess.run 注释即可运行）"
                .to_string(),
        );
        lines.push("TARGET_CMD = [sys.executable, \"/path/to/your_tool.py\"]".to_string());
        lines.push("cmd = list(TARGET_CMD)".to_string());
    }

    for p in params {
        let ident = sanitize_param_ident(&p.name);
        match (&p.cli_flag, p.json_type.as_str()) {
            (Some(flag), "boolean") => {
                lines.push(format!("if {ident}:"));
                lines.push(format!("    cmd.append({})", py_str_lit(flag)));
            }
            (Some(flag), _) if flag.ends_with('=') => {
                lines.push(format!("if {ident} is not None and str({ident}) != \"\":"));
                lines.push(format!(
                    "    cmd.append({} + str({ident}))",
                    py_str_lit(flag)
                ));
            }
            (Some(flag), _) => {
                lines.push(format!("if {ident} is not None and str({ident}) != \"\":"));
                lines.push(format!("    cmd += [{}, str({ident})]", py_str_lit(flag)));
            }
            (None, _) => {
                lines.push(format!("if {ident} is not None and str({ident}) != \"\":"));
                lines.push(format!("    cmd.append(str({ident}))"));
            }
        }
    }

    lines.push(String::new());
    if has_target {
        lines.push(
            "res = subprocess.run(cmd, capture_output=True, text=True, encoding=\"utf-8\", errors=\"replace\")"
                .to_string(),
        );
        lines.push(
            "result = res.stdout.strip() if res.returncode == 0 else (res.stderr.strip() or res.stdout.strip() or f\"Command exited with {res.returncode}\")"
                .to_string(),
        );
    } else {
        lines.push(
            "# res = subprocess.run(cmd, capture_output=True, text=True, encoding=\"utf-8\", errors=\"replace\")"
                .to_string(),
        );
        lines.push(
            "# result = res.stdout.strip() if res.returncode == 0 else (res.stderr.strip() or res.stdout.strip() or f\"Command exited with {res.returncode}\")"
                .to_string(),
        );
        lines.push(format!(
            "result = f\"TODO: set TARGET_CMD in {{__file__}} ({tool_name}) -> cmd={{cmd}}\""
        ));
    }

    lines.push(String::new());
    lines.push("output_path = os.environ.get(\"LLM_OUTPUT\")".to_string());
    lines.push("if output_path:".to_string());
    lines.push("    with open(output_path, \"w\", encoding=\"utf-8\") as f:".to_string());
    lines.push("        f.write(str(result))".to_string());
    lines.push("else:".to_string());
    lines.push("    print(result)".to_string());

    format!("{}\n", lines.join("\n"))
}

fn render_powershell_skeleton(
    tool_name: &str,
    params: &[ParamMeta],
    target_cmd: Option<&str>,
) -> String {
    let target_tokens = target_cmd
        .map(|raw| resolve_target_tokens(raw, SkeletonLang::PowerShell))
        .unwrap_or_default();
    let has_target = !target_tokens.is_empty();

    let mut lines = vec![
        "$ErrorActionPreference = \"Stop\"".to_string(),
        "$OutputEncoding = [Console]::OutputEncoding = [System.Text.UTF8Encoding]::new($false)"
            .to_string(),
        String::new(),
        format!("# Tool: {tool_name}"),
        "# 1. 自动从 LLM_ARGS / $args[0] (JSON) 提取参数到对应变量（兼容原版 aichat 与 llm-functions）"
            .to_string(),
        "$rawArgs = if ($env:LLM_ARGS) { $env:LLM_ARGS } elseif ($args.Count -gt 0) { $args[0] } else { \"{}\" }"
            .to_string(),
        "$params = $rawArgs | ConvertFrom-Json".to_string(),
        String::new(),
        "# 2. 已提取的参数变量（来自 functions.json）".to_string(),
    ];

    if params.is_empty() {
        lines.push("# (该工具无输入参数)".to_string());
    } else {
        for p in params {
            let ident = sanitize_param_ident(&p.name);
            let req_tag = if p.required { "必填" } else { "可选" };
            let flag_note = format_param_flag_note(p);
            let prop_access = if p.name == ident {
                format!("$params.{ident}")
            } else {
                format!("$params.'{}'", p.name.replace('\'', "''"))
            };
            lines.push(format!(
                "${ident} = {prop_access}  # {} ({req_tag}{flag_note}): {}",
                p.json_type, p.description
            ));
        }
    }

    lines.push(String::new());
    if has_target {
        lines.push(
            "# 3. 自动按参数选项映射组装并执行命令（可按需微调参数顺序或补充固定参数）".to_string(),
        );
        let first = match &target_tokens[0] {
            TargetToken::PythonExe => "python".to_string(),
            TargetToken::Literal(s) => s.clone(),
        };
        let rest: Vec<String> = target_tokens[1..]
            .iter()
            .map(|t| match t {
                TargetToken::PythonExe => ps_single_quote("python"),
                TargetToken::Literal(s) => ps_single_quote(s),
            })
            .collect();
        lines.push(format!("$exe = {}", ps_single_quote(&first)));
        lines.push(format!("$cmdArgs = @({})", rest.join(", ")));
    } else {
        lines.push(
            "# 3. TODO: 填入你实际工具/脚本的路径（替换下方 $exe / $cmdArgs 并取消执行行注释即可运行）"
                .to_string(),
        );
        lines.push("$exe = 'python'".to_string());
        lines.push("$cmdArgs = @('D:\\path\\to\\your_tool.py')".to_string());
    }

    for p in params {
        let ident = sanitize_param_ident(&p.name);
        match (&p.cli_flag, p.json_type.as_str()) {
            (Some(flag), "boolean") => {
                lines.push(format!(
                    "if (${ident}) {{ $cmdArgs += {} }}",
                    ps_single_quote(flag)
                ));
            }
            (Some(flag), _) if flag.ends_with('=') => {
                lines.push(format!(
                    "if ($null -ne ${ident} -and \"${ident}\" -ne \"\") {{ $cmdArgs += ({} + \"${ident}\") }}",
                    ps_single_quote(flag)
                ));
            }
            (Some(flag), _) => {
                lines.push(format!(
                    "if ($null -ne ${ident} -and \"${ident}\" -ne \"\") {{ $cmdArgs += @({}, \"${ident}\") }}",
                    ps_single_quote(flag)
                ));
            }
            (None, _) => {
                lines.push(format!(
                    "if ($null -ne ${ident} -and \"${ident}\" -ne \"\") {{ $cmdArgs += \"${ident}\" }}"
                ));
            }
        }
    }

    lines.push(String::new());
    if has_target {
        lines.push("$ErrorActionPreference = \"Continue\"".to_string());
        lines.push("$result = (& $exe @cmdArgs 2>&1 | Out-String).Trim()".to_string());
    } else {
        lines.push("# $ErrorActionPreference = \"Continue\"".to_string());
        lines.push("# $result = (& $exe @cmdArgs 2>&1 | Out-String).Trim()".to_string());
        lines.push(format!(
            "$result = \"TODO: set `$exe/`$cmdArgs in $PSCommandPath ({tool_name}) -> $exe $($cmdArgs -join ' ')\""
        ));
    }

    lines.push(String::new());
    lines.push("if ($env:LLM_OUTPUT) {".to_string());
    lines.push(
        "    [System.IO.File]::WriteAllText($env:LLM_OUTPUT, [string]$result, [System.Text.UTF8Encoding]::new($false))"
            .to_string(),
    );
    lines.push("} else {".to_string());
    lines.push("    Write-Output $result".to_string());
    lines.push("}".to_string());

    #[cfg(windows)]
    let sep = "\r\n";
    #[cfg(not(windows))]
    let sep = "\n";
    format!("{}{sep}", lines.join(sep))
}

fn render_windows_cmd_skeleton(
    tool_name: &str,
    params: &[ParamMeta],
    target_cmd: Option<&str>,
) -> String {
    let target_tokens = target_cmd
        .map(|raw| resolve_target_tokens(raw, SkeletonLang::Cmd))
        .unwrap_or_default();
    let has_target = !target_tokens.is_empty();

    let mut lines = vec![
        "@echo off".to_string(),
        "setlocal EnableExtensions EnableDelayedExpansion".to_string(),
        "chcp 65001 >nul 2>&1".to_string(),
        String::new(),
        format!("REM Tool: {tool_name}"),
        "REM 1. 自动从 LLM_ARGS (JSON) 提取参数到对应变量（无需手动解析 JSON）".to_string(),
    ];

    let mut mapped_vars: Vec<(&ParamMeta, String)> = Vec::new();
    if params.is_empty() {
        lines.push("REM (该工具无输入参数)".to_string());
    } else {
        let mut ps_pairs = Vec::new();
        for p in params {
            let ident = sanitize_param_ident(&p.name);
            let (var, renamed) = safe_local_var(&ident, true);
            let req_tag = if p.required { "必填" } else { "可选" };
            let flag_note = format_param_flag_note(p);
            let rename_note = if renamed {
                format!(" [避免覆盖系统 %{ident}%，已重命名为 {var}]")
            } else {
                String::new()
            };
            lines.push(format!(
                "REM   {} ({}, {req_tag}{flag_note}): {}{rename_note}",
                p.name, p.json_type, p.description
            ));
            lines.push(format!("set \"{var}=\""));
            let k_escaped = p.name.replace('\'', "''");
            ps_pairs.push(format!("@{{k='{k_escaped}';v='{var}'}}"));
            mapped_vars.push((p, var));
        }
        let pairs_expr = ps_pairs.join(",");
        lines.push(format!(
            "for /f \"usebackq tokens=1* delims==\" %%A in (`powershell -NoProfile -Command \"[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); $raw=if($env:LLM_ARGS){{$env:LLM_ARGS}}else{{'{{}}'}}; $j=$raw|ConvertFrom-Json; foreach($kv in @({pairs_expr})){{$p=$j.PSObject.Properties[$kv.k];if($p -and $null -ne $p.Value){{$kv.v+'='+([string]$p.Value -replace '[\\r\\n]+',' ')}}}}\"`) do set \"%%A=%%B\""
        ));
    }

    lines.push(String::new());
    lines.push("REM 2. 自动按参数选项映射组装命令行参数".to_string());
    lines.push("set \"CMD_ARGS=\"".to_string());
    for (p, var) in &mapped_vars {
        match (&p.cli_flag, p.json_type.as_str()) {
            (Some(flag), "boolean") => {
                lines.push(format!(
                    "if /i \"!{var}!\"==\"true\" set \"CMD_ARGS=!CMD_ARGS! {flag}\""
                ));
            }
            (Some(flag), _) if flag.ends_with('=') => {
                lines.push(format!(
                    "if not \"!{var}!\"==\"\" set \"CMD_ARGS=!CMD_ARGS! \"{flag}!{var}!\"\""
                ));
            }
            (Some(flag), _) => {
                lines.push(format!(
                    "if not \"!{var}!\"==\"\" set \"CMD_ARGS=!CMD_ARGS! {flag} \"!{var}!\"\""
                ));
            }
            (None, _) => {
                lines.push(format!(
                    "if not \"!{var}!\"==\"\" set \"CMD_ARGS=!CMD_ARGS! \"!{var}!\"\""
                ));
            }
        }
    }

    lines.push(String::new());
    if has_target {
        let base_cmd = target_tokens
            .iter()
            .map(|t| match t {
                TargetToken::PythonExe => "python".to_string(),
                TargetToken::Literal(s) => cmd_quote_token(s),
            })
            .collect::<Vec<_>>()
            .join(" ");
        lines.push("REM 3. 执行实际工具并将输出写入 \"%LLM_OUTPUT%\"".to_string());
        lines.push(format!("{base_cmd} !CMD_ARGS! > \"%LLM_OUTPUT%\""));
    } else {
        lines.push(
            "REM 3. TODO: 填入实际工具路径后取消下一行注释（并删除最后的 echo 占位行）".to_string(),
        );
        lines.push(
            "REM python \"D:\\path\\to\\your_tool.py\" !CMD_ARGS! > \"%LLM_OUTPUT%\"".to_string(),
        );
        lines.push(format!(
            "> \"%LLM_OUTPUT%\" echo TODO: edit \"%~f0\" ({tool_name}) args:!CMD_ARGS!"
        ));
    }

    format!("{}\r\n", lines.join("\r\n"))
}

fn render_unix_sh_skeleton(
    tool_name: &str,
    params: &[ParamMeta],
    target_cmd: Option<&str>,
) -> String {
    let target_tokens = target_cmd
        .map(|raw| resolve_target_tokens(raw, SkeletonLang::Bash))
        .unwrap_or_default();
    let has_target = !target_tokens.is_empty();

    let mut lines = vec![
        "#!/usr/bin/env bash".to_string(),
        "set -euo pipefail".to_string(),
        String::new(),
        format!("# Tool: {tool_name}"),
        "# 1. 自动从 LLM_ARGS / $1 (JSON) 提取参数到对应变量（兼容原版 aichat 与 llm-functions）"
            .to_string(),
        "RAW_ARGS=\"${LLM_ARGS:-${1:-\\{\\}}}\"".to_string(),
        "export RAW_ARGS".to_string(),
        "extract_param() {".to_string(),
        "  if command -v python3 >/dev/null 2>&1; then".to_string(),
        "    python3 -c 'import json,os,sys; v=json.loads(os.environ[\"RAW_ARGS\"]).get(sys.argv[1]); print(\"\" if v is None else v)' \"$1\""
            .to_string(),
        "  elif command -v jq >/dev/null 2>&1; then".to_string(),
        "    printf '%s' \"$RAW_ARGS\" | jq -r --arg k \"$1\" '.[$k] // empty'".to_string(),
        "  else".to_string(),
        "    echo \"Error: python3 or jq is required to parse JSON arguments\" >&2".to_string(),
        "    exit 1".to_string(),
        "  fi".to_string(),
        "}".to_string(),
        String::new(),
        "# 2. 已提取的参数变量（来自 functions.json）".to_string(),
    ];

    let mut mapped_vars: Vec<(&ParamMeta, String)> = Vec::new();
    if params.is_empty() {
        lines.push("# (该工具无输入参数)".to_string());
    } else {
        for p in params {
            let ident = sanitize_param_ident(&p.name);
            let (var, renamed) = safe_local_var(&ident, false);
            let req_tag = if p.required { "必填" } else { "可选" };
            let flag_note = format_param_flag_note(p);
            let rename_note = if renamed {
                format!(" [避免覆盖系统 ${ident}，已重命名为 {var}]")
            } else {
                String::new()
            };
            lines.push(format!(
                "#   {} ({}, {req_tag}{flag_note}): {}{rename_note}",
                p.name, p.json_type, p.description
            ));
            lines.push(format!(
                "{var}=\"$(extract_param {})\"",
                sh_single_quote(&p.name)
            ));
            mapped_vars.push((p, var));
        }
    }

    lines.push(String::new());
    if has_target {
        lines.push("# 3. 自动按参数选项映射组装并执行命令".to_string());
        let base_expr: Vec<String> = target_tokens
            .iter()
            .map(|t| match t {
                TargetToken::PythonExe => sh_single_quote("python3"),
                TargetToken::Literal(s) => sh_single_quote(s),
            })
            .collect();
        lines.push(format!("cmd=({})", base_expr.join(" ")));
    } else {
        lines.push(
            "# 3. TODO: 填入你实际工具/脚本的路径（替换下方 cmd 数组并取消执行行注释即可运行）"
                .to_string(),
        );
        lines.push("cmd=(python3 '/path/to/your_tool.py')".to_string());
    }

    for (p, var) in &mapped_vars {
        match (&p.cli_flag, p.json_type.as_str()) {
            (Some(flag), "boolean") => {
                lines.push(format!(
                    "if [ \"${{{var}}}\" = \"true\" ] || [ \"${{{var}}}\" = \"True\" ]; then cmd+=({}); fi",
                    sh_single_quote(flag)
                ));
            }
            (Some(flag), _) if flag.ends_with('=') => {
                lines.push(format!(
                    "if [ -n \"${{{var}}}\" ]; then cmd+=({}\"${{{var}}}\"); fi",
                    sh_single_quote(flag)
                ));
            }
            (Some(flag), _) => {
                lines.push(format!(
                    "if [ -n \"${{{var}}}\" ]; then cmd+=({} \"${{{var}}}\"); fi",
                    sh_single_quote(flag)
                ));
            }
            (None, _) => {
                lines.push(format!(
                    "if [ -n \"${{{var}}}\" ]; then cmd+=(\"${{{var}}}\"); fi"
                ));
            }
        }
    }

    lines.push(String::new());
    if has_target {
        lines.push("\"${cmd[@]}\" > \"$LLM_OUTPUT\"".to_string());
    } else {
        lines.push("# \"${cmd[@]}\" > \"$LLM_OUTPUT\"".to_string());
        lines.push(format!(
            "printf 'TODO: edit %s ({tool_name}) -> %s\\n' \"$0\" \"${{cmd[*]}}\" > \"$LLM_OUTPUT\""
        ));
    }

    format!("{}\n", lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::function::{run_llm_function_async, ToolInvocationKind};

    #[test]
    fn test_parse_target_command_handles_windows_paths_and_fixed_flags() {
        assert_eq!(
            parse_target_command(r#"python "D:\My Tools\weather.py" -f json"#),
            vec!["python", r"D:\My Tools\weather.py", "-f", "json"]
        );
        let resolved = resolve_target_tokens(r#"D:\Code\weather.py -f json"#, SkeletonLang::Python);
        assert_eq!(
            resolved,
            vec![
                TargetToken::PythonExe,
                TargetToken::Literal(r"D:\Code\weather.py".into()),
                TargetToken::Literal("-f".into()),
                TargetToken::Literal("json".into()),
            ]
        );
        let resolved_cmd = resolve_target_tokens(r#"D:\Code\weather.py"#, SkeletonLang::Cmd);
        assert_eq!(
            resolved_cmd,
            vec![
                TargetToken::Literal("python".into()),
                TargetToken::Literal(r"D:\Code\weather.py".into()),
            ]
        );
    }

    #[tokio::test]
    async fn test_generated_tool_skeletons_extract_utf8_params_from_llm_args() {
        let _lock = crate::function::TEST_FUNCTIONS_DIR_LOCK.lock().await;
        let tmp_dir =
            std::env::temp_dir().join(format!("aichat-lg-skel-test-{}", uuid::Uuid::new_v4()));
        let bin_dir = tmp_dir.join("bin");
        create_dir_all(&bin_dir).unwrap();

        // Create a real local Python target script that echoes all received CLI arguments.
        let target_py = tmp_dir.join("echo_target.py");
        std::fs::write(
            &target_py,
            "import sys\nprint('GOT:' + '|'.join(sys.argv[1:]))\n",
        )
        .unwrap();
        let target_cmd_str = target_py.to_string_lossy().to_string();

        let params = vec![
            ParamMeta {
                name: "province".into(),
                json_type: "string".into(),
                description: "省份".into(),
                required: false,
                cli_flag: Some("-p".into()),
            },
            ParamMeta {
                name: "city".into(),
                json_type: "string".into(),
                description: "城市名".into(),
                required: true,
                cli_flag: None,
            },
            ParamMeta {
                name: "indices".into(),
                json_type: "boolean".into(),
                description: "生活指数".into(),
                required: false,
                cli_flag: Some("--indices".into()),
            },
            ParamMeta {
                name: "path".into(),
                json_type: "string".into(),
                description: "可选路径".into(),
                required: false,
                cli_flag: Some("--out".into()),
            },
        ];

        let env_key = get_env_name("functions_dir");
        let prev = env::var(&env_key).ok();
        env::set_var(&env_key, &tmp_dir);

        let args_json =
            json!({"province": "示例省", "city": "北京", "indices": true}).to_string();
        let has_py = which::which("python").is_ok() || which::which("python3").is_ok();

        // 1. Test Python (.py) with real target script bound -> auto-builds `-p 示例省 北京 --indices`
        let py_path = write_tool_skeleton(
            &bin_dir,
            "demo_query",
            &params,
            Some(&target_cmd_str),
            SkeletonLang::Python,
        )
        .unwrap();
        assert_eq!(
            py_path.file_name().unwrap().to_str().unwrap(),
            "demo_query.py"
        );
        assert_eq!(read_dir(&bin_dir).unwrap().flatten().count(), 1);
        let py_text = read_to_string(&py_path).unwrap();
        assert!(py_text.contains("cmd += [\"-p\", str(province)]"));
        assert!(py_text.contains("cmd.append(str(city))"));
        assert!(py_text.contains("cmd.append(\"--indices\")"));

        if has_py {
            let res = run_llm_function_async(
                ToolInvocationKind::Global {
                    bin_name: "demo_query".into(),
                },
                args_json.clone(),
                HashMap::new(),
                30,
                false,
                false,
                create_abort_signal(),
            )
            .await
            .unwrap()
            .unwrap();
            assert_eq!(res.trim(), "GOT:-p|示例省|北京|--indices");
        }

        // 2. Switching to PowerShell (.ps1) removes demo_query.py and invokes real target script
        #[cfg(windows)]
        {
            let ps_path = write_tool_skeleton(
                &bin_dir,
                "demo_query",
                &params,
                Some(&target_cmd_str),
                SkeletonLang::PowerShell,
            )
            .unwrap();
            assert_eq!(
                ps_path.file_name().unwrap().to_str().unwrap(),
                "demo_query.ps1"
            );
            assert_eq!(read_dir(&bin_dir).unwrap().flatten().count(), 1);
            let raw_bytes = std::fs::read(&ps_path).unwrap();
            assert!(
                raw_bytes.starts_with(&[0xEF, 0xBB, 0xBF]),
                "Windows .ps1 must include UTF-8 BOM"
            );
            if has_py {
                let res = run_llm_function_async(
                    ToolInvocationKind::Global {
                        bin_name: "demo_query".into(),
                    },
                    args_json.clone(),
                    HashMap::new(),
                    30,
                    false,
                    false,
                    create_abort_signal(),
                )
                .await
                .unwrap()
                .unwrap();
                assert_eq!(res.trim(), "GOT:-p|示例省|北京|--indices");
            }

            // 3. Switching to CMD (.cmd) removes demo_query.ps1 and invokes real target script
            let cmd_path = write_tool_skeleton(
                &bin_dir,
                "demo_query",
                &params,
                Some(&target_cmd_str),
                SkeletonLang::Cmd,
            )
            .unwrap();
            assert_eq!(
                cmd_path.file_name().unwrap().to_str().unwrap(),
                "demo_query.cmd"
            );
            assert_eq!(read_dir(&bin_dir).unwrap().flatten().count(), 1);
            let cmd_text = read_to_string(&cmd_path).unwrap();
            assert!(cmd_text.contains("set \"province=\""));
            assert!(cmd_text.contains("set \"arg_path=\""));
            if has_py {
                let res = run_llm_function_async(
                    ToolInvocationKind::Global {
                        bin_name: "demo_query".into(),
                    },
                    args_json,
                    HashMap::new(),
                    30,
                    false,
                    false,
                    create_abort_signal(),
                )
                .await
                .unwrap()
                .unwrap();
                assert_eq!(res.trim(), "GOT:-p|示例省|北京|--indices");
            }
        }

        // 2b. On non-Windows, switching to Bash (.sh) removes demo_query.py and invokes real target
        #[cfg(not(windows))]
        {
            let sh_path = write_tool_skeleton(
                &bin_dir,
                "demo_query",
                &params,
                Some(&target_cmd_str),
                SkeletonLang::Bash,
            )
            .unwrap();
            assert_eq!(
                sh_path.file_name().unwrap().to_str().unwrap(),
                "demo_query.sh"
            );
            assert_eq!(read_dir(&bin_dir).unwrap().flatten().count(), 1);
            if has_py {
                let res = run_llm_function_async(
                    ToolInvocationKind::Global {
                        bin_name: "demo_query".into(),
                    },
                    args_json,
                    HashMap::new(),
                    30,
                    false,
                    false,
                    create_abort_signal(),
                )
                .await
                .unwrap()
                .unwrap();
                assert_eq!(res.trim(), "GOT:-p|示例省|北京|--indices");
            }
        }

        match prev {
            Some(v) => env::set_var(&env_key, v),
            None => env::remove_var(&env_key),
        }
        let _ = remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_extract_params_from_declaration_preserves_order_and_required() {
        let decl: FunctionDeclaration = serde_json::from_value(json!({
            "name": "query_order",
            "description": "Query order details",
            "parameters": {
                "type": "object",
                "properties": {
                    "order_id": { "type": "string", "description": "Order ID" },
                    "verbose": { "type": "boolean", "description": "Include logs" }
                },
                "required": ["order_id"]
            }
        }))
        .unwrap();
        let params = extract_params_from_declaration(&decl);
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].name, "order_id");
        assert!(params[0].required);
        assert_eq!(params[1].name, "verbose");
        assert!(!params[1].required);
    }
}
