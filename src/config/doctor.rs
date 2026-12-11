use super::*;
use crate::client::{
    client_config_info, fetch_models_for_client, list_client_names, Model, ModelType,
};
use crate::function::is_declaration_runnable;
use crate::i18n::{current_lang, tr, Lang};
use std::time::Duration;

#[derive(Default)]
struct DoctorStats {
    ok: usize,
    warn: usize,
    err: usize,
}

impl DoctorStats {
    fn pass(&mut self, msg: &str) {
        self.ok += 1;
        println!("  ✓ {msg}");
    }

    fn warn(&mut self, msg: &str) {
        self.warn += 1;
        println!("  {}", warning_text(&format!("⚠ {msg}")));
    }

    fn error(&mut self, msg: &str) {
        self.err += 1;
        println!(
            "  {}",
            color_text(&format!("✗ {msg}"), nu_ansi_term::Color::Red)
        );
    }
}

fn resolve_command_binary(cmd_line: &str) -> Option<(String, PathBuf)> {
    let parts = shell_words::split(cmd_line).ok()?;
    let bin = parts.first()?.trim();
    if bin.is_empty() {
        return None;
    }
    let bin_path = Path::new(bin);
    if bin_path.components().count() > 1 {
        if bin_path.exists() {
            return Some((bin.to_string(), bin_path.to_path_buf()));
        }
        return None;
    }
    which::which(bin).ok().map(|p| (bin.to_string(), p))
}

fn extract_binary_name(cmd_line: &str) -> String {
    shell_words::split(cmd_line)
        .ok()
        .and_then(|v| v.into_iter().next())
        .unwrap_or_else(|| cmd_line.split_whitespace().next().unwrap_or("").to_string())
}

fn is_sensitive_env_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    upper.contains("KEY")
        || upper.contains("TOKEN")
        || upper.contains("SECRET")
        || upper.contains("PASSWORD")
}

pub async fn run_doctor(abort_signal: AbortSignal) -> Result<()> {
    let mut stats = DoctorStats::default();

    println!(
        "{}\n",
        tr(
            "=== aichat-lg Diagnostic Report ===",
            "=== aichat-lg 环境与配置诊断报告 ==="
        )
    );

    // 1. System & Paths
    println!("{}", tr("1. System & Paths:", "1. 系统与路径信息："));
    let lang_label = match current_lang() {
        Lang::En => "en",
        Lang::Zh => "zh",
    };
    stats.pass(&format!(
        "{} v{} ({}-{}) | TTY={} | UI language={lang_label}",
        env!("CARGO_PKG_NAME"),
        env!("CARGO_PKG_VERSION"),
        env::consts::OS,
        env::consts::ARCH,
        *IS_STDOUT_TERMINAL
    ));

    let config_dir = Config::config_dir();
    let config_path = Config::config_file();
    let env_path = Config::env_file();
    println!(
        "    {:<16} {}",
        tr("Config dir:", "配置目录："),
        config_dir.display()
    );
    println!(
        "    {:<16} {}",
        tr("Config file:", "配置文件："),
        config_path.display()
    );
    if env_path.exists() {
        stats.pass(&format!(
            "{} '{}'",
            tr(".env file loaded from", "已加载 .env 文件："),
            env_path.display()
        ));
    }

    // 2. config.yaml Syntax & Schema
    println!(
        "\n{}",
        tr(
            "2. config.yaml Syntax & Model Validation:",
            "2. config.yaml 语法与模型校验："
        )
    );
    let loaded_cfg: Option<Config> = if !config_path.exists() {
        stats.warn(&format!(
            "{} '{}' — {}",
            tr("Config file does not exist at", "未找到配置文件"),
            config_path.display(),
            tr(
                "run `aichat-lg --add-provider` to initialize.",
                "请运行 `aichat-lg --add-provider` 完成初始化。"
            )
        ));
        None
    } else {
        match read_to_string(&config_path) {
            Err(err) => {
                stats.error(&format!(
                    "{} '{}': {err}",
                    tr("Failed to read", "读取配置文件失败"),
                    config_path.display()
                ));
                None
            }
            Ok(raw) => match serde_yaml::from_str::<serde_yaml::Value>(&raw) {
                Err(err) => {
                    stats.error(&format!(
                        "{}: {err}",
                        tr(
                            "YAML syntax error in config.yaml",
                            "config.yaml 存在 YAML 语法错误"
                        )
                    ));
                    None
                }
                Ok(_) => {
                    stats.pass(tr("YAML syntax is valid", "config.yaml 语法校验通过"));
                    match serde_yaml::from_str::<Config>(&raw) {
                        Err(err) => {
                            stats.error(&format!(
                                "{}: {err}",
                                tr("Config schema / field type error", "配置结构或字段类型错误")
                            ));
                            None
                        }
                        Ok(mut cfg) => {
                            cfg.load_envs();
                            cfg.setup_document_loaders();
                            cfg.setup_user_agent();
                            stats.pass(tr(
                                "Config schema deserialized cleanly",
                                "配置结构与字段类型校验通过",
                            ));
                            Some(cfg)
                        }
                    }
                }
            },
        }
    };

    // 3. Environment Variable Overrides
    println!(
        "\n{}",
        tr(
            "3. Active Environment Variable Overrides:",
            "3. 生效的环境变量覆盖："
        )
    );
    let prefix = format!("{}_", env!("CARGO_CRATE_NAME").to_ascii_uppercase());
    let mut env_entries: Vec<(String, String)> = env::vars()
        .filter(|(k, _)| {
            k.starts_with(&prefix)
                || matches!(
                    k.as_str(),
                    "NO_COLOR" | "EDITOR" | "VISUAL" | "HTTP_PROXY" | "HTTPS_PROXY" | "ALL_PROXY"
                )
        })
        .collect();
    env_entries.sort_by(|a, b| a.0.cmp(&b.0));
    if env_entries.is_empty() {
        println!(
            "    {}",
            tr(
                "(None detected — config.yaml values are active directly)",
                "（未检测到环境变量覆盖——当前直接使用 config.yaml 配置）"
            )
        );
    } else {
        for (k, v) in &env_entries {
            let display_v = if is_sensitive_env_key(k) {
                mask_secret(v)
            } else {
                v.clone()
            };
            if k.starts_with(&prefix) {
                stats.warn(&format!(
                    "{k}={display_v} ({})",
                    tr(
                        "overrides corresponding config.yaml setting",
                        "将覆盖 config.yaml 中的对应配置项"
                    )
                ));
            } else {
                println!("    • {k}={display_v}");
            }
        }
    }

    // 4. External Dependencies
    println!(
        "\n{}",
        tr(
            "4. External Dependencies (Editor, Loaders, Shell):",
            "4. 外部依赖可用性检查（编辑器、文档加载器、Shell）："
        )
    );
    let effective_cfg = loaded_cfg.clone().unwrap_or_else(|| {
        let mut c = Config::default();
        c.load_envs();
        c.setup_document_loaders();
        c
    });

    match effective_cfg.editor() {
        Ok(editor_cmd) => match resolve_command_binary(&editor_cmd) {
            Some((bin, path)) => {
                stats.pass(&format!(
                    "{}: '{bin}' -> {}",
                    tr("Editor available", "外部编辑器可用"),
                    path.display()
                ));
            }
            None => {
                stats.warn(&format!(
                    "{}: '{}' — {}",
                    tr(
                        "Configured editor not found in PATH",
                        "配置的编辑器未在 PATH 中找到"
                    ),
                    editor_cmd,
                    tr(
                        "update via `aichat-lg --config set editor <cmd>`.",
                        "可通过 `aichat-lg --config set editor <命令>` 修改。"
                    )
                ));
            }
        },
        Err(_) => {
            stats.warn(tr(
                "No external editor detected (Ctrl+O / .edit will fail until `editor` or $EDITOR is set)",
                "未检测到外部编辑器（设置 `editor` 或 $EDITOR 前无法使用 Ctrl+O / .edit）",
            ));
        }
    }

    let mut loaders: Vec<(String, String)> = effective_cfg
        .document_loaders
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    loaders.sort_by(|a, b| a.0.cmp(&b.0));
    for (ext, cmd_tmpl) in &loaders {
        let bin = extract_binary_name(cmd_tmpl);
        match resolve_command_binary(cmd_tmpl) {
            Some((_, path)) => {
                stats.pass(&format!(
                    "document_loaders.{ext} ('{bin}'): {}",
                    path.display()
                ));
            }
            None => {
                let install_hint = match bin.as_str() {
                    "pdftotext" => tr(
                        "install `poppler` to load .pdf files",
                        "安装 `poppler` 后可解析 .pdf 文件",
                    ),
                    "pandoc" => tr(
                        "install `pandoc` to load .docx files",
                        "安装 `pandoc` 后可解析 .docx 文件",
                    ),
                    _ => tr("command not found in PATH", "命令未在 PATH 中找到"),
                };
                stats.warn(&format!(
                    "document_loaders.{ext} ('{bin}'): {} ({install_hint})",
                    tr("not found", "不可用")
                ));
            }
        }
    }

    match which::which(&SHELL.cmd) {
        Ok(shell_path) => {
            stats.pass(&format!(
                "{} ({}): {}",
                tr("Shell assistant target", "Shell 助手目标终端"),
                SHELL.name,
                shell_path.display()
            ));
        }
        Err(_) => {
            stats.warn(&format!(
                "{}: '{}'",
                tr(
                    "Shell executable not found in PATH",
                    "Shell 可执行文件未在 PATH 中找到"
                ),
                SHELL.cmd
            ));
        }
    }

    // 5. Default Model & Provider Connectivity
    println!(
        "\n{}",
        tr(
            "5. Default Model & Provider Connectivity:",
            "5. 默认模型与供应商连通性检测："
        )
    );
    let Some(cfg) = loaded_cfg else {
        stats.warn(tr(
            "Skipped connectivity check because config.yaml is missing or invalid.",
            "由于 config.yaml 缺失或无效，已跳过模型连通性检测。",
        ));
        print_doctor_summary(&stats);
        return Ok(());
    };

    let unknown_count = cfg
        .clients
        .iter()
        .filter(|c| matches!(c, ClientConfig::Unknown))
        .count();
    if unknown_count > 0 {
        stats.error(&format!(
            "{} {unknown_count} {}",
            tr("Found", "检测到"),
            tr(
                "unrecognized client entry(s) in `clients` (check `type` and required fields).",
                "个无法识别的 `clients` 配置项（请检查 `type` 与必填字段）。"
            )
        ));
    }

    let client_names = list_client_names(&cfg);
    if client_names.is_empty() {
        stats.error(tr(
            "No valid providers configured in `clients`. Run `aichat-lg --add-provider`.",
            "`clients` 中没有有效的模型供应商。请运行 `aichat-lg --add-provider` 添加。",
        ));
        print_doctor_summary(&stats);
        return Ok(());
    }
    stats.pass(&format!(
        "{}: {} ({})",
        tr("Configured providers", "已配置供应商"),
        client_names.len(),
        client_names.join(", ")
    ));

    let target_model_id = if cfg.model_id.is_empty() {
        let models = list_models(&cfg, ModelType::Chat);
        match models.first() {
            Some(m) => m.id(),
            None => {
                stats.error(tr(
                    "No chat models available. Run `aichat-lg --update-models` or `aichat-lg --add-provider`.",
                    "没有可用的对话模型。请运行 `aichat-lg --update-models` 或 `aichat-lg --add-provider`。",
                ));
                print_doctor_summary(&stats);
                return Ok(());
            }
        }
    } else {
        cfg.model_id.clone()
    };

    let resolved_model = match Model::retrieve_model(&cfg, &target_model_id, ModelType::Chat) {
        Ok(m) => {
            stats.pass(&format!(
                "{}: {} (ctx={})",
                tr("Default chat model resolved", "默认对话模型解析成功"),
                m.id(),
                m.max_input_tokens()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "unknown".into())
            ));
            m
        }
        Err(err) => {
            stats.error(&format!(
                "{} '{target_model_id}': {err} — {}",
                tr("Failed to resolve default model", "默认模型解析失败"),
                tr(
                    "run `aichat-lg --set-default-model` to pick a valid model.",
                    "请运行 `aichat-lg --set-default-model` 重新选择。"
                )
            ));
            print_doctor_summary(&stats);
            return Ok(());
        }
    };

    if let Some(ref embed_id) = cfg.rag_embedding_model {
        match Model::retrieve_model(&cfg, embed_id, ModelType::Embedding) {
            Ok(m) => stats.pass(&format!("RAG embedding model: {}", m.id())),
            Err(err) => stats.warn(&format!("RAG embedding model '{embed_id}': {err}")),
        }
    }
    if let Some(ref rerank_id) = cfg.rag_reranker_model {
        match Model::retrieve_model(&cfg, rerank_id, ModelType::Reranker) {
            Ok(m) => stats.pass(&format!("RAG reranker model: {}", m.id())),
            Err(err) => stats.warn(&format!("RAG reranker model '{rerank_id}': {err}")),
        }
    }

    let client_cfg = cfg.clients.iter().find(|c| {
        client_config_info(c)
            .map(|(name, _, _)| name == resolved_model.client_name())
            .unwrap_or(false)
    });

    if let Some(client_cfg) = client_cfg {
        let spinner_msg = format!(
            "{} [{}]",
            tr("Probing provider connectivity", "正在检测供应商连通性"),
            resolved_model.client_name()
        );
        let probe = abortable_run_with_spinner(
            async {
                match tokio::time::timeout(
                    Duration::from_secs(8),
                    fetch_models_for_client(&cfg, client_cfg),
                )
                .await
                {
                    Ok(res) => Ok(Some(res)),
                    Err(_) => Ok(None),
                }
            },
            &spinner_msg,
            abort_signal,
        )
        .await;

        match probe {
            Ok(Some(Ok(live_models))) => {
                let model_name = resolved_model.real_name();
                let found = live_models
                    .iter()
                    .any(|m| m == model_name || m == resolved_model.name());
                if found {
                    stats.pass(&format!(
                        "{} [{}] ({} {}, '{}' {})",
                        tr("Provider reachable", "供应商连接正常"),
                        resolved_model.client_name(),
                        live_models.len(),
                        tr("models discovered", "个线上模型"),
                        resolved_model.name(),
                        tr("verified", "已验证存在")
                    ));
                } else {
                    stats.warn(&format!(
                        "{} [{}] ({} {}), {} '{}' {}",
                        tr("Provider reachable", "供应商连接正常"),
                        resolved_model.client_name(),
                        live_models.len(),
                        tr("models discovered", "个线上模型"),
                        tr("but default model", "但未在返回列表中找到当前模型"),
                        resolved_model.name(),
                        tr(
                            "(may still work if endpoint hides some models)",
                            "（部分中转/私有接口隐藏列表时仍可正常调用）"
                        )
                    ));
                }
            }
            Ok(Some(Err(err))) => {
                let err_str = err.to_string();
                if err_str.contains("not supported for") || err_str.contains("不支持自动拉取")
                {
                    stats.warn(&format!(
                        "{} [{}]: {}",
                        tr("Live /models probe skipped", "跳过线上 /models 探测"),
                        resolved_model.client_name(),
                        err_str
                    ));
                } else {
                    stats.error(&format!(
                        "{} [{}]: {err_str}\n    -> {}",
                        tr("Provider connectivity check failed", "供应商连通性检测失败"),
                        resolved_model.client_name(),
                        tr(
                            "Check `api_base`, `api_key`, or `extra.proxy` via `aichat-lg --update-provider`.",
                            "请检查 `api_base`、`api_key` 或代理设置（可运行 `aichat-lg --update-provider` 修改）。"
                        )
                    ));
                }
            }
            Ok(None) => {
                stats.error(&format!(
                    "{} [{}] (>8s) — {}",
                    tr("Provider probe timed out", "供应商连接超时"),
                    resolved_model.client_name(),
                    tr(
                        "check network or configure `extra.proxy` via `aichat-lg --update-provider`.",
                        "请检查网络或通过 `aichat-lg --update-provider` 配置代理 `extra.proxy`。"
                    )
                ));
            }
            Err(err) => {
                stats.warn(&format!(
                    "{}: {err}",
                    tr("Connectivity probe aborted", "连通性探测已中止")
                ));
            }
        }
    }

    // 6. Tools & Agents Health Check
    println!(
        "\n{}",
        tr(
            "6. Tools & Agents Health Check:",
            "6. 工具调用与智能体健康检查："
        )
    );
    let functions = Functions::init_dir(&Config::functions_dir()).unwrap_or_default();
    let decls = functions.declarations();
    let warnings = functions.warnings();
    let search_dirs = vec![Config::functions_tools_dir(), Config::functions_bin_dir()];
    for w in warnings {
        stats.error(&format!(
            "{}: {w}",
            tr(
                "Tool declaration / script header parse error",
                "工具声明或脚本头部注解解析失败"
            )
        ));
    }
    if decls.is_empty() {
        println!(
            "    {}",
            tr(
                "(No global tools found in functions/tools/ or legacy functions/functions.json)",
                "（functions/tools/ 与旧版 functions/functions.json 中均未发现全局工具）"
            )
        );
    } else {
        let mut missing_targets = vec![];
        for decl in decls {
            if !is_declaration_runnable(decl, &search_dirs) {
                missing_targets.push(format!("{} {}", decl.name, decl.source.badge()));
            }
        }
        if missing_targets.is_empty() {
            stats.pass(&format!(
                "{} {} {}",
                tr("All", "全部"),
                decls.len(),
                tr(
                    "tool(s) have runnable targets (functions/tools/ + legacy bin)",
                    "个工具的执行目标均已就绪（functions/tools/ 及旧版兼容层）"
                )
            ));
        } else {
            stats.warn(&format!(
                "{}: {}",
                tr(
                    "Tool(s) missing runnable target command/executable",
                    "以下工具缺少可执行目标命令或脚本"
                ),
                missing_targets.join(", ")
            ));
        }

        if cfg.function_calling
            && cfg.use_tools.is_some()
            && !resolved_model.supports_function_calling()
        {
            stats.warn(&format!(
                "{} '{}' {}",
                tr("Default model", "默认模型"),
                resolved_model.id(),
                tr(
                    "does not declare `supports_function_calling: true` (set via `aichat-lg --update-model` if supported).",
                    "未声明支持工具调用 (`supports_function_calling: true`)，如实际支持可通过 `aichat-lg --update-model` 开启。"
                )
            ));
        }

        let decl_names: HashSet<&str> = decls.iter().map(|d| d.name.as_str()).collect();
        for (alias, targets) in &cfg.mapping_tools {
            let unknown: Vec<&str> = targets
                .split(',')
                .map(|v| v.trim())
                .filter(|v| !v.is_empty() && !decl_names.contains(v))
                .collect();
            if !unknown.is_empty() {
                stats.warn(&format!(
                    "mapping_tools.{alias} {}: {}",
                    tr("references undeclared tool(s)", "引用了未声明的工具名"),
                    unknown.join(", ")
                ));
            }
        }
    }

    let agents = list_agents();
    if agents.is_empty() {
        println!(
            "    {}",
            tr(
                "(No agents discovered under functions/agents)",
                "（functions/agents 下未发现智能体）"
            )
        );
    } else {
        stats.pass(&format!(
            "{}: {} ({})",
            tr("Discovered agents", "已发现智能体"),
            agents.len(),
            agents.join(", ")
        ));
    }

    print_doctor_summary(&stats);
    Ok(())
}

fn print_doctor_summary(stats: &DoctorStats) {
    println!(
        "\n{}: {} {}, {} {}, {} {}",
        tr("Summary", "诊断汇总"),
        stats.ok,
        tr("passed", "项通过"),
        stats.warn,
        tr("warning(s)", "项警告"),
        stats.err,
        tr("error(s)", "项错误")
    );
}
