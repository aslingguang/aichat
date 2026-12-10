use super::agent::{AgentConfig, AgentDefinition, AgentVariable};
use super::yaml_edit::{self, FieldEdit};
use super::*;
use crate::client::ModelData;
use crate::i18n::{localized_confirm, localized_select, msg_required};

pub(super) fn confirm_delete_interactive(label: &str, items: &[String]) -> Result<bool> {
    let preview = if items.len() <= 5 {
        items.join(", ")
    } else {
        format!("{} (+{} more)", items[..5].join(", "), items.len() - 5)
    };
    let prompt = format!(
        "{} {} {label} ({preview})?",
        tr("Confirm deleting", "确认删除"),
        items.len()
    );
    let confirmed = localized_confirm(&prompt, false).prompt()?;
    if !confirmed {
        println!("{}", tr("Deletion canceled.", "已取消删除。"));
    }
    Ok(confirmed)
}

enum OwnedFieldEdit {
    Keep,
    Set(String),
    Clear,
}

fn prompt_field_edit(label: &str, current: &str, is_secret: bool) -> Result<OwnedFieldEdit> {
    if is_secret {
        let hint = if current.is_empty() {
            tr("(not set; Enter to skip)", "（未设置；直接回车跳过）").to_string()
        } else {
            format!(
                "{} {}",
                tr(
                    "(Enter to keep, '-' to clear)",
                    "（回车保留，输入 '-' 清空）"
                ),
                mask_secret(current)
            )
        };
        let raw = Text::new(&format!("{label} {hint}:")).prompt()?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            Ok(OwnedFieldEdit::Keep)
        } else if trimmed == "-" || trimmed.eq_ignore_ascii_case("null") {
            if current.is_empty() {
                Ok(OwnedFieldEdit::Keep)
            } else {
                Ok(OwnedFieldEdit::Clear)
            }
        } else if trimmed != current {
            Ok(OwnedFieldEdit::Set(trimmed.to_string()))
        } else {
            Ok(OwnedFieldEdit::Keep)
        }
    } else {
        let hint = tr(
            "(Enter to keep, '-' to clear)",
            "（回车保留，输入 '-' 清空）",
        );
        let prompt_title = format!("{label} {hint}:");
        let mut p = Text::new(&prompt_title);
        if !current.is_empty() {
            p = p.with_default(current);
        }
        let raw = p.prompt()?;
        let trimmed = raw.trim();
        if trimmed == "-" || trimmed.eq_ignore_ascii_case("null") {
            if current.is_empty() {
                Ok(OwnedFieldEdit::Keep)
            } else {
                Ok(OwnedFieldEdit::Clear)
            }
        } else if trimmed.is_empty() || trimmed == current {
            Ok(OwnedFieldEdit::Keep)
        } else {
            Ok(OwnedFieldEdit::Set(trimmed.to_string()))
        }
    }
}

fn format_role_markdown(
    model_id: Option<&str>,
    temperature: Option<f64>,
    top_p: Option<f64>,
    use_tools: Option<&str>,
    prompt: &str,
) -> String {
    let mut meta = Vec::new();
    if let Some(m) = model_id {
        if !m.is_empty() {
            meta.push(format!("model: {m}"));
        }
    }
    if let Some(t) = temperature {
        meta.push(format!("temperature: {t}"));
    }
    if let Some(p) = top_p {
        meta.push(format!("top_p: {p}"));
    }
    if let Some(u) = use_tools {
        if !u.is_empty() {
            meta.push(format!("use_tools: {u}"));
        }
    }
    let body = prompt.trim();
    if meta.is_empty() {
        format!("{body}\n")
    } else if body.is_empty() {
        format!("---\n{}\n---\n", meta.join("\n"))
    } else {
        format!("---\n{}\n---\n\n{body}\n", meta.join("\n"))
    }
}

type RoleMetadata = (Option<String>, Option<f64>, Option<f64>, Option<String>);

fn prompt_role_metadata(
    config: &Config,
    cur_model: Option<String>,
    cur_temp: Option<f64>,
    cur_top_p: Option<f64>,
    cur_tools: Option<String>,
) -> Result<RoleMetadata> {
    let mut model_id = cur_model;
    let cur_model_label = model_id.as_deref().unwrap_or("null");
    let opt_keep = tr("Keep model unchanged", "保持模型不变");
    let opt_pick = tr("Pick model (fuzzy search)", "模糊选择模型");
    let opt_clear = tr("Clear model (use default)", "清空（跟随全局默认）");
    let model_choice = Select::new(
        &format!(
            "{} [{}]:",
            tr("Role model", "角色指定模型"),
            cur_model_label
        ),
        vec![opt_keep, opt_pick, opt_clear],
    )
    .prompt()?;
    if model_choice == opt_pick {
        if let Some(picked) = config.pick_item("model", None)? {
            model_id = Some(picked);
        }
    } else if model_choice == opt_clear {
        model_id = None;
    }

    let temp_default = cur_temp.map(|v| v.to_string()).unwrap_or_default();
    let temp_input = Text::new(tr(
        "Temperature (Enter to keep, '-' to clear):",
        "Temperature（回车保留，'-' 清空）：",
    ))
    .with_default(&temp_default)
    .prompt()?;
    let temperature = parse_opt_f64_edit(temp_input.trim(), cur_temp)?;

    let top_p_default = cur_top_p.map(|v| v.to_string()).unwrap_or_default();
    let top_p_input = Text::new(tr(
        "top_p (Enter to keep, '-' to clear):",
        "top_p（回车保留，'-' 清空）：",
    ))
    .with_default(&top_p_default)
    .prompt()?;
    let top_p = parse_opt_f64_edit(top_p_input.trim(), cur_top_p)?;

    let tools_default = cur_tools.clone().unwrap_or_default();
    let tools_input = Text::new(tr(
        "use_tools (e.g. fs,web_search; Enter to keep, '-' to clear):",
        "use_tools（如 fs,web_search；回车保留，'-' 清空）：",
    ))
    .with_default(&tools_default)
    .prompt()?;
    let tools_trimmed = tools_input.trim();
    let use_tools = if tools_trimmed == "-" || tools_trimmed.eq_ignore_ascii_case("null") {
        None
    } else if tools_trimmed.is_empty() {
        cur_tools
    } else {
        Some(tools_trimmed.to_string())
    };

    Ok((model_id, temperature, top_p, use_tools))
}

fn parse_opt_f64_edit(input: &str, current: Option<f64>) -> Result<Option<f64>> {
    if input == "-" || input.eq_ignore_ascii_case("null") {
        Ok(None)
    } else if input.is_empty() {
        Ok(current)
    } else {
        let v: f64 = input
            .parse()
            .with_context(|| format!("Invalid float value '{input}'"))?;
        Ok(Some(v))
    }
}

fn parse_opt_usize_edit(input: &str, current: Option<usize>) -> Result<Option<usize>> {
    if input == "-" || input.eq_ignore_ascii_case("null") {
        Ok(None)
    } else if input.is_empty() {
        Ok(current)
    } else {
        let v: usize = input
            .parse()
            .with_context(|| format!("Invalid integer value '{input}'"))?;
        Ok(Some(v))
    }
}

fn parse_opt_isize_edit(input: &str, current: Option<isize>) -> Result<Option<isize>> {
    if input == "-" || input.eq_ignore_ascii_case("null") {
        Ok(None)
    } else if input.is_empty() {
        Ok(current)
    } else {
        let v: isize = input
            .parse()
            .with_context(|| format!("Invalid integer value '{input}'"))?;
        Ok(Some(v))
    }
}

impl Config {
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
                        tr(
                            "Provider not found in config.yaml:",
                            "config.yaml 中未找到供应商"
                        )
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
        let client_type = client_val
            .and_then(|v| v.get("type"))
            .and_then(|v| v.as_str())
            .unwrap_or("openai-compatible")
            .to_string();

        let read_str_field = |field: &str| -> String {
            client_val
                .and_then(|v| v.get(field))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };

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
                    tr(
                        "Another provider already uses this name",
                        "已有其他供应商使用该名称",
                    )
                    .into(),
                ))
            } else {
                Ok(Validation::Valid)
            }
        })
        .prompt()?;
        let new_name_clean = new_name_input.trim().replace(' ', "-");

        let mut owned_edits: Vec<(&'static str, OwnedFieldEdit)> = Vec::new();
        let renamed_to = if new_name_clean != target_name {
            owned_edits.push(("name", OwnedFieldEdit::Set(new_name_clean.clone())));
            Some(new_name_clean.clone())
        } else {
            None
        };

        match client_type.as_str() {
            "vertexai" => {
                owned_edits.push((
                    "project_id",
                    prompt_field_edit("Project ID", &read_str_field("project_id"), false)?,
                ));
                owned_edits.push((
                    "location",
                    prompt_field_edit("Location", &read_str_field("location"), false)?,
                ));
                owned_edits.push((
                    "adc_file",
                    prompt_field_edit("ADC File Path", &read_str_field("adc_file"), false)?,
                ));
            }
            "bedrock" => {
                owned_edits.push((
                    "access_key_id",
                    prompt_field_edit(
                        "AWS Access Key ID",
                        &read_str_field("access_key_id"),
                        false,
                    )?,
                ));
                owned_edits.push((
                    "secret_access_key",
                    prompt_field_edit(
                        "AWS Secret Access Key",
                        &read_str_field("secret_access_key"),
                        true,
                    )?,
                ));
                owned_edits.push((
                    "region",
                    prompt_field_edit("AWS Region", &read_str_field("region"), false)?,
                ));
                owned_edits.push((
                    "session_token",
                    prompt_field_edit("AWS Session Token", &read_str_field("session_token"), true)?,
                ));
            }
            _ => {
                owned_edits.push((
                    "api_base",
                    prompt_field_edit(
                        tr("API Base", "API 地址"),
                        &read_str_field("api_base"),
                        false,
                    )?,
                ));
                owned_edits.push((
                    "api_key",
                    prompt_field_edit(tr("API Key", "API 密钥"), &read_str_field("api_key"), true)?,
                ));
                if client_type == "openai" {
                    owned_edits.push((
                        "organization_id",
                        prompt_field_edit(
                            "OpenAI Organization ID",
                            &read_str_field("organization_id"),
                            false,
                        )?,
                    ));
                }
            }
        }

        let borrowed_edits: Vec<(&str, FieldEdit<'_>)> = owned_edits
            .iter()
            .filter_map(|(k, edit)| match edit {
                OwnedFieldEdit::Keep => None,
                OwnedFieldEdit::Set(s) => Some((*k, FieldEdit::Set(s.as_str()))),
                OwnedFieldEdit::Clear => Some((*k, FieldEdit::Clear)),
            })
            .collect();

        let mut updated = yaml_edit::update_client_named_fields(
            &raw_content,
            idx,
            &target_name,
            &borrowed_edits,
        )?;

        let final_name = renamed_to.as_deref().unwrap_or(&target_name).to_string();

        // Optional network extra settings (proxy / connect_timeout)
        let extra_val = client_val.and_then(|v| v.get("extra"));
        let cur_proxy = extra_val
            .and_then(|v| v.get("proxy"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let cur_timeout = extra_val
            .and_then(|v| v.get("connect_timeout"))
            .and_then(|v| v.as_u64());

        let has_extra = !cur_proxy.is_empty() || cur_timeout.is_some();
        let extra_prompt = format!(
            "{} (proxy={}, timeout={})?",
            tr(
                "Configure network settings (proxy / connect_timeout)",
                "是否配置网络高级项（proxy 代理 / connect_timeout 超时）"
            ),
            if cur_proxy.is_empty() {
                "none"
            } else {
                &cur_proxy
            },
            cur_timeout
                .map(|t| format!("{t}s"))
                .unwrap_or_else(|| "default".into())
        );
        if localized_confirm(&extra_prompt, has_extra).prompt()? {
            let proxy_edit = prompt_field_edit(
                tr(
                    "Proxy URL (e.g. socks5://127.0.0.1:1080)",
                    "代理地址（如 socks5://127.0.0.1:1080）",
                ),
                &cur_proxy,
                false,
            )?;
            let timeout_default = cur_timeout.map(|v| v.to_string()).unwrap_or_default();
            let timeout_raw = Text::new(tr(
                "Connect timeout in seconds (Enter to keep, '-' to clear):",
                "连接超时秒数（回车保留，'-' 恢复默认）：",
            ))
            .with_default(&timeout_default)
            .prompt()?;
            let timeout_trimmed = timeout_raw.trim();
            let timeout_edit: Option<Option<u64>> =
                if timeout_trimmed == "-" || timeout_trimmed.eq_ignore_ascii_case("null") {
                    Some(None)
                } else if timeout_trimmed.is_empty() {
                    None
                } else {
                    let parsed: u64 = timeout_trimmed
                        .parse()
                        .with_context(|| format!("Invalid timeout '{timeout_trimmed}'"))?;
                    if Some(parsed) == cur_timeout {
                        None
                    } else {
                        Some(Some(parsed))
                    }
                };

            let proxy_param = match &proxy_edit {
                OwnedFieldEdit::Keep => None,
                OwnedFieldEdit::Set(s) => Some(FieldEdit::Set(s.as_str())),
                OwnedFieldEdit::Clear => Some(FieldEdit::Clear),
            };
            updated = yaml_edit::update_client_extra(
                &updated,
                idx,
                &final_name,
                proxy_param,
                timeout_edit,
            )?;
        }

        if let Some(renamed) = &renamed_to {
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

        let supports_discovery = !matches!(
            client_type.as_str(),
            "azure-openai" | "vertexai" | "bedrock"
        );
        if supports_discovery {
            let update_models_ans = localized_confirm(
                tr(
                    "Fetch and update models for this provider now?",
                    "是否立即拉取并更新该供应商的模型列表？",
                ),
                false,
            )
            .prompt()?;
            if update_models_ans {
                let reloaded = Self::init(WorkingMode::Cmd, true).await?;
                *config.write() = reloaded;
                Self::update_models(config, Some(&final_name), false, abort_signal).await?;
            }
        }

        Ok(())
    }

    pub fn update_model(config: &GlobalConfig, model_arg: Option<&str>) -> Result<()> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Updating model metadata interactively requires a terminal (TTY).",
                    "交互式编辑模型元数据需要终端 (TTY)。"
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

        let cfg = config.read().clone();
        let mut entries: Vec<(usize, String, ModelData, String)> = Vec::new();
        for (idx, client_cfg) in cfg.clients.iter().enumerate() {
            let Some((client_name, _, _)) = client_config_info(client_cfg) else {
                continue;
            };
            let models: &[ModelData] = match client_cfg {
                ClientConfig::OpenAIConfig(c) => &c.models,
                ClientConfig::OpenAICompatibleConfig(c) => &c.models,
                ClientConfig::GeminiConfig(c) => &c.models,
                ClientConfig::ClaudeConfig(c) => &c.models,
                ClientConfig::CohereConfig(c) => &c.models,
                ClientConfig::AzureOpenAIConfig(c) => &c.models,
                ClientConfig::VertexAIConfig(c) => &c.models,
                ClientConfig::BedrockConfig(c) => &c.models,
                ClientConfig::Unknown => &[],
            };
            for m in models {
                let full_id = format!("{client_name}:{}", m.name);
                entries.push((idx, client_name.clone(), m.clone(), full_id));
            }
        }

        if entries.is_empty() {
            bail!(
                "{}",
                tr(
                    "No explicit models configured in config.yaml to update.",
                    "config.yaml 中没有显式配置的模型可供修改。"
                )
            );
        }

        let chosen_idx = match model_arg {
            Some(target) => entries
                .iter()
                .position(|(_, _, m, id)| id == target || m.name == target)
                .ok_or_else(|| {
                    anyhow!(
                        "{} '{target}'",
                        tr(
                            "Model not found in config.yaml:",
                            "config.yaml 中未找到模型："
                        )
                    )
                })?,
            None => {
                let items: Vec<PickerItem> = entries
                    .iter()
                    .map(|(_, _, m, full_id)| {
                        let mut caps = Vec::new();
                        if m.supports_vision {
                            caps.push("vision");
                        }
                        if m.supports_function_calling {
                            caps.push("tools");
                        }
                        let detail = format!(
                            "[{}] ctx={} {}",
                            m.model_type,
                            m.max_input_tokens
                                .map(|v| v.to_string())
                                .unwrap_or_else(|| "-".into()),
                            caps.join(",")
                        );
                        PickerItem {
                            value: full_id.clone(),
                            label: full_id.clone(),
                            search_secondary: detail.clone(),
                            detail,
                            preview: format!(
                                "id: {full_id}\ntype: {}\nreal_name: {}\nmax_input_tokens: {}\nmax_output_tokens: {}\nsupports_vision: {}\nsupports_function_calling: {}",
                                m.model_type,
                                format_option_value(&m.real_name),
                                format_option_value(&m.max_input_tokens),
                                format_option_value(&m.max_output_tokens),
                                m.supports_vision,
                                m.supports_function_calling
                            ),
                        }
                    })
                    .collect();
                let Some(picked) = run_picker(
                    &items,
                    PickerOptions {
                        title: tr("Select Model to Update", "选择要修改属性的模型").to_string(),
                        initial_query: String::new(),
                        enable_search_modes: false,
                        show_preview: true,
                    },
                )?
                else {
                    return Ok(());
                };
                entries
                    .iter()
                    .position(|(_, _, _, id)| id == &picked)
                    .unwrap()
            }
        };

        let (client_idx, client_name, mut model, full_id) = entries[chosen_idx].clone();
        let original_name = model.name.clone();

        println!("{} {full_id}", tr("Editing model:", "正在编辑模型："));

        let types = vec!["chat", "embedding", "reranker"];
        let start_type_idx = types
            .iter()
            .position(|t| *t == model.model_type)
            .unwrap_or(0);
        model.model_type = Select::new(tr("Model type:", "模型类型："), types)
            .with_starting_cursor(start_type_idx)
            .prompt()?
            .to_string();

        let real_name_cur = model.real_name.clone().unwrap_or_default();
        let real_name_in = Text::new(tr(
            "real_name (optional alias sent to API; '-' to clear):",
            "real_name（发送给 API 的实际模型名，可选；'-' 清空）：",
        ))
        .with_default(&real_name_cur)
        .prompt()?;
        let rn = real_name_in.trim();
        model.real_name = if rn == "-" || rn.eq_ignore_ascii_case("null") || rn.is_empty() {
            None
        } else {
            Some(rn.to_string())
        };

        let ctx_cur = model
            .max_input_tokens
            .map(|v| v.to_string())
            .unwrap_or_default();
        let ctx_in = Text::new(tr(
            "max_input_tokens (context window; '-' to clear):",
            "max_input_tokens（上下文长度；'-' 清空）：",
        ))
        .with_default(&ctx_cur)
        .prompt()?;
        model.max_input_tokens = parse_opt_usize_edit(ctx_in.trim(), model.max_input_tokens)?;

        if model.model_type == "chat" {
            let out_cur = model
                .max_output_tokens
                .map(|v| v.to_string())
                .unwrap_or_default();
            let out_in = Text::new(tr(
                "max_output_tokens ('-' to clear):",
                "max_output_tokens（最大输出 Token；'-' 清空）：",
            ))
            .with_default(&out_cur)
            .prompt()?;
            model.max_output_tokens = parse_opt_isize_edit(out_in.trim(), model.max_output_tokens)?;

            model.require_max_tokens = localized_confirm(
                tr(
                    "require_max_tokens (always send max_tokens in request)?",
                    "require_max_tokens（请求时是否强制携带 max_tokens）？",
                ),
                model.require_max_tokens,
            )
            .prompt()?;

            model.supports_vision = localized_confirm(
                tr(
                    "supports_vision (image input)?",
                    "supports_vision（是否支持视觉/图片输入）？",
                ),
                model.supports_vision,
            )
            .prompt()?;

            model.supports_function_calling = localized_confirm(
                tr(
                    "supports_function_calling (tools)?",
                    "supports_function_calling（是否支持工具调用）？",
                ),
                model.supports_function_calling,
            )
            .prompt()?;
        } else if model.model_type == "embedding" {
            let chunk_cur = model
                .default_chunk_size
                .map(|v| v.to_string())
                .unwrap_or_default();
            let chunk_in = Text::new(tr(
                "default_chunk_size ('-' to clear):",
                "default_chunk_size（默认分块大小；'-' 清空）：",
            ))
            .with_default(&chunk_cur)
            .prompt()?;
            model.default_chunk_size =
                parse_opt_usize_edit(chunk_in.trim(), model.default_chunk_size)?;

            let batch_cur = model
                .max_batch_size
                .map(|v| v.to_string())
                .unwrap_or_default();
            let batch_in = Text::new(tr(
                "max_batch_size ('-' to clear):",
                "max_batch_size（单批最大条数；'-' 清空）：",
            ))
            .with_default(&batch_cur)
            .prompt()?;
            model.max_batch_size = parse_opt_usize_edit(batch_in.trim(), model.max_batch_size)?;

            let tpc_cur = model
                .max_tokens_per_chunk
                .map(|v| v.to_string())
                .unwrap_or_default();
            let tpc_in = Text::new(tr(
                "max_tokens_per_chunk ('-' to clear):",
                "max_tokens_per_chunk（单块最大 Token；'-' 清空）：",
            ))
            .with_default(&tpc_cur)
            .prompt()?;
            model.max_tokens_per_chunk =
                parse_opt_usize_edit(tpc_in.trim(), model.max_tokens_per_chunk)?;
        }

        if localized_confirm(
            tr(
                "Edit pricing metadata (input_price / output_price)?",
                "是否编辑价格元数据（input_price / output_price）？",
            ),
            false,
        )
        .prompt()?
        {
            let ip_cur = model.input_price.map(|v| v.to_string()).unwrap_or_default();
            let ip_in = Text::new(tr(
                "input_price (USD per 1M tokens; '-' to clear):",
                "input_price（每百万输入 Token 美元价格，'-' 清空）：",
            ))
            .with_default(&ip_cur)
            .prompt()?;
            model.input_price = parse_opt_f64_edit(ip_in.trim(), model.input_price)?;

            let op_cur = model
                .output_price
                .map(|v| v.to_string())
                .unwrap_or_default();
            let op_in = Text::new(tr(
                "output_price (USD per 1M tokens; '-' to clear):",
                "output_price（每百万输出 Token 美元价格，'-' 清空）：",
            ))
            .with_default(&op_cur)
            .prompt()?;
            model.output_price = parse_opt_f64_edit(op_in.trim(), model.output_price)?;
        }

        let raw_content = read_to_string(&config_path)?;
        let updated = yaml_edit::update_model_entry(
            &raw_content,
            client_idx,
            &client_name,
            &original_name,
            &model,
        )?;
        yaml_edit::write_config_file(&config_path, &updated)?;
        println!(
            "✓ {} '{full_id}'.",
            tr("Updated model configuration", "已更新模型配置")
        );
        Ok(())
    }

    pub fn add_role_cli(&self, args: &[String]) -> Result<()> {
        if args.len() == 2 {
            return Self::add_role(&args[0], &args[1]);
        }
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Interactive role creation requires a TTY. Pass `--add-role <ROLE> <TEXT>`.",
                    "交互式创建角色需要终端 TTY。非交互请使用 `--add-role <角色名> <提示词>`。"
                )
            );
        }

        let name = if let Some(first) = args.first() {
            let trimmed = first.trim();
            if trimmed.is_empty() || trimmed == TEMP_ROLE_NAME {
                bail!("{}", tr("Invalid role name.", "无效的角色名称。"));
            }
            trimmed.to_string()
        } else {
            Text::new(tr("New role name:", "输入新角色名称："))
                .with_validator(|s: &str| {
                    let t = s.trim();
                    if t.is_empty() || t == TEMP_ROLE_NAME {
                        Ok(Validation::Invalid(
                            tr("Invalid role name", "无效的角色名称").into(),
                        ))
                    } else if Self::role_file(t).exists() {
                        Ok(Validation::Invalid(
                            tr("Role already exists", "该角色已存在").into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?
                .trim()
                .to_string()
        };

        let path = Self::role_file(&name);
        if path.exists() {
            bail!(
                "{} '{name}' ({})",
                tr("Role already exists:", "角色已存在："),
                path.display()
            );
        }

        let opt_inline = tr("Enter prompt text inline", "直接输入提示词");
        let opt_editor = tr("Compose in external editor", "用外部编辑器编写");
        let mode = Select::new(
            tr("How to write the role prompt?", "如何编写角色提示词？"),
            vec![opt_inline, opt_editor],
        )
        .prompt()?;

        let prompt_text = if mode == opt_inline {
            Text::new(tr("Role prompt text:", "输入角色提示词："))
                .with_validator(|s: &str| {
                    if s.trim().is_empty() {
                        Ok(Validation::Invalid(
                            tr("Prompt cannot be empty", "提示词不能为空").into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?
        } else {
            let editor = self.editor()?;
            let tmp_guard = TempFileGuard::new(temp_file(&format!("-role-{name}-"), ".md"));
            std::fs::write(tmp_guard.path(), "")?;
            edit_file(&editor, tmp_guard.path())?;
            let content = read_to_string(tmp_guard.path())?;
            content
        };

        let (model_id, temperature, top_p, use_tools) = if localized_confirm(
            tr(
                "Configure optional role metadata (model / temperature / top_p / use_tools)?",
                "是否配置可选的角色元数据（模型 / temperature / top_p / use_tools）？",
            ),
            false,
        )
        .prompt()?
        {
            prompt_role_metadata(self, None, None, None, None)?
        } else {
            (None, None, None, None)
        };

        ensure_parent_exists(&path)?;
        let markdown = format_role_markdown(
            model_id.as_deref(),
            temperature,
            top_p,
            use_tools.as_deref(),
            &prompt_text,
        );
        std::fs::write(&path, markdown)
            .with_context(|| format!("Failed to write role to '{}'", path.display()))?;
        println!(
            "✓ {} '{name}' -> '{}'.",
            tr("Created role", "已创建角色"),
            path.display()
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
                tr(
                    "No custom roles found to update.",
                    "没有可更新的自定义角色。"
                )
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
        let parsed_role = Role::new(&old_name, &old_content);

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
        let action_edit_meta = tr(
            "Edit role metadata (model / temperature / top_p / use_tools)",
            "编辑角色元数据（模型 / temperature / top_p / use_tools）",
        );
        let action_edit_editor = tr(
            "Open full file in external editor",
            "用外部编辑器打开完整文件",
        );
        let choice = Select::new(
            tr("How to update this role?", "如何更新该角色？"),
            vec![
                action_keep,
                action_edit_inline,
                action_edit_meta,
                action_edit_editor,
            ],
        )
        .prompt()?;

        let new_path = Self::role_file(&new_name);
        ensure_parent_exists(&new_path)?;

        if choice == action_edit_inline {
            let new_prompt = Text::new(tr("New prompt text:", "输入新的提示词："))
                .with_default(parsed_role.prompt())
                .prompt()?;
            let markdown = format_role_markdown(
                parsed_role.model_id(),
                parsed_role.temperature(),
                parsed_role.top_p(),
                parsed_role.use_tools().as_deref(),
                &new_prompt,
            );
            std::fs::write(&new_path, markdown)?;
            if new_path != old_path && old_path.exists() {
                let _ = remove_file(&old_path);
            }
        } else if choice == action_edit_meta {
            let (model_id, temperature, top_p, use_tools) = prompt_role_metadata(
                self,
                parsed_role.model_id().map(|s| s.to_string()),
                parsed_role.temperature(),
                parsed_role.top_p(),
                parsed_role.use_tools(),
            )?;
            let markdown = format_role_markdown(
                model_id.as_deref(),
                temperature,
                top_p,
                use_tools.as_deref(),
                parsed_role.prompt(),
            );
            std::fs::write(&new_path, markdown)?;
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
            bail!(
                "{}",
                tr("No saved sessions found.", "没有找到已保存的会话。")
            );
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

        let opt_keep = tr("Keep current model", "保持当前模型不变");
        let opt_pick = tr("Pick a model (fuzzy search)", "模糊选择模型");
        let opt_manual = tr("Enter model ID manually", "手动输入模型 ID");
        let model_choice = Select::new(
            &format!(
                "{} [{}]:",
                tr("Session model", "会话模型"),
                if cur_model.is_empty() {
                    "none"
                } else {
                    &cur_model
                }
            ),
            vec![opt_keep, opt_pick, opt_manual],
        )
        .prompt()?;

        let chosen_model = if model_choice == opt_pick {
            cfg.pick_item("model", None)?
        } else if model_choice == opt_manual {
            let raw = Text::new(tr("Model ID:", "模型 ID："))
                .with_default(&cur_model)
                .prompt()?;
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed == cur_model {
                None
            } else {
                Some(trimmed.to_string())
            }
        } else {
            None
        };

        if let Some(new_model) = chosen_model {
            if new_model != cur_model {
                let validated = Model::retrieve_model(&cfg, &new_model, ModelType::Chat)?;
                if let Some(map) = yaml_val.as_mapping_mut() {
                    map.insert(
                        serde_yaml::Value::String("model".into()),
                        serde_yaml::Value::String(validated.id()),
                    );
                }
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

        println!("✓ {} '{new_name}'.", tr("Updated session", "已更新会话"));
        Ok(())
    }

    pub fn update_agent(config: &GlobalConfig, agent_arg: Option<&str>) -> Result<()> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Updating an agent interactively requires a terminal (TTY).",
                    "交互式编辑智能体需要终端 (TTY)。"
                )
            );
        }
        let agents = list_agents();
        if agents.is_empty() {
            bail!("{}", tr("No agents installed.", "未找到已安装的智能体。"));
        }

        let agent_name = match agent_arg {
            Some(name) => {
                if !agents.iter().any(|a| a == name) {
                    bail!("{} '{name}'", tr("Agent not found:", "未找到智能体："));
                }
                name.to_string()
            }
            None => match config.read().pick_item("agent", None)? {
                Some(name) => name,
                None => return Ok(()),
            },
        };

        let opt_def_wizard = tr(
            "Edit agent definition interactively (description, instructions, variables, starters, docs)",
            "向导式编辑智能体定义 (index.yaml：描述 / 指令 / 变量 / 开场白 / 文档)",
        );
        let opt_def_editor = tr(
            "Edit agent definition (index.yaml) in external editor",
            "用外部编辑器编辑智能体定义 (index.yaml)",
        );
        let opt_cfg = tr(
            "Edit agent runtime config (config.yaml: model, tools, prelude, variables)",
            "编辑智能体运行配置 (config.yaml：模型 / 工具 / 默认会话 / 变量)",
        );
        let choice = localized_select(
            &format!(
                "{} '{agent_name}':",
                tr("How to update agent", "如何修改智能体")
            ),
            vec![opt_def_wizard, opt_def_editor, opt_cfg],
        )
        .prompt()?;

        if choice == opt_cfg {
            return Self::update_agent_config(config, Some(&agent_name));
        }

        let index_path = Self::agent_functions_dir(&agent_name).join("index.yaml");
        if choice == opt_def_editor {
            let editor = config.read().editor()?;
            loop {
                edit_file(&editor, &index_path)?;
                match AgentDefinition::load(&index_path) {
                    Ok(_) => break,
                    Err(err) => {
                        println!(
                            "{}",
                            warning_text(&format!(
                                "⚠ {}: {err:#}",
                                tr("Invalid index.yaml syntax", "index.yaml 语法解析失败")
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
        } else {
            let mut def = AgentDefinition::load(&index_path)?;
            let new_desc = Text::new(tr(
                "Short description (Enter to keep current):",
                "一句话描述（直接回车保留当前）：",
            ))
            .with_default(&def.description)
            .prompt()?
            .trim()
            .to_string();
            def.description = new_desc;

            let opt_keep_ins = tr(
                "Keep current instructions unchanged",
                "保持当前系统指令不变",
            );
            let opt_inline_ins = tr("Type new instructions inline", "直接行内输入新系统指令");
            let opt_editor_ins = tr(
                "Edit instructions in external editor",
                "用外部编辑器修改系统指令",
            );
            let ins_mode = localized_select(
                tr(
                    "How to update agent instructions?",
                    "如何修改智能体系统指令？",
                ),
                vec![opt_keep_ins, opt_inline_ins, opt_editor_ins],
            )
            .prompt()?;
            if ins_mode == opt_inline_ins {
                def.instructions = Text::new(tr("Agent instructions:", "输入智能体系统指令："))
                    .with_default(&def.instructions)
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
            } else if ins_mode == opt_editor_ins {
                let editor = config.read().editor()?;
                let tmp_guard =
                    TempFileGuard::new(temp_file(&format!("-agent-{agent_name}-"), ".md"));
                std::fs::write(tmp_guard.path(), &def.instructions)?;
                edit_file(&editor, tmp_guard.path())?;
                def.instructions = read_to_string(tmp_guard.path())?.trim().to_string();
            }

            if localized_confirm(
                tr("Edit agent defined variables?", "是否编辑智能体变量定义？"),
                false,
            )
            .prompt()?
            {
                loop {
                    println!("\n[variables]");
                    if def.variables.is_empty() {
                        println!("  ({})", tr("empty", "空"));
                    } else {
                        for v in &def.variables {
                            let def_str = v
                                .default
                                .as_deref()
                                .map(|d| format!(" [default={d}]"))
                                .unwrap_or_default();
                            println!("  - {}: {}{def_str}", v.name, v.description);
                        }
                    }
                    let opt_set = tr("+ Add or update variable", "+ 添加/修改变量");
                    let opt_del = tr("- Remove variable", "- 删除变量");
                    let opt_done = tr("✓ Finish variables", "✓ 完成变量编辑");
                    let mut choices = vec![opt_set];
                    if !def.variables.is_empty() {
                        choices.push(opt_del);
                    }
                    choices.push(opt_done);
                    let act =
                        localized_select(tr("Variable action:", "选择操作："), choices).prompt()?;
                    if act == opt_done {
                        break;
                    } else if act == opt_set {
                        let vname = Text::new(tr("Variable name:", "变量名："))
                            .prompt()?
                            .trim()
                            .to_string();
                        if vname.is_empty() {
                            continue;
                        }
                        let prev = def.variables.iter().find(|v| v.name == vname).cloned();
                        let vdesc = Text::new(tr("Variable description:", "变量说明："))
                            .with_default(
                                prev.as_ref()
                                    .map(|p| p.description.as_str())
                                    .unwrap_or(&vname),
                            )
                            .prompt()?
                            .trim()
                            .to_string();
                        let vdef_init = prev
                            .as_ref()
                            .and_then(|p| p.default.as_deref())
                            .unwrap_or("");
                        let vdef = Text::new(tr(
                            "Default value (leave empty or '-' for required):",
                            "默认值（留空或输入 '-' 表示启动时必填）：",
                        ))
                        .with_default(vdef_init)
                        .prompt()?;
                        let vt = vdef.trim();
                        let default = if vt.is_empty() || vt == "-" {
                            None
                        } else {
                            Some(vt.to_string())
                        };
                        let item = AgentVariable {
                            name: vname.clone(),
                            description: vdesc,
                            default,
                            value: String::new(),
                        };
                        if let Some(pos) = def.variables.iter().position(|v| v.name == vname) {
                            def.variables[pos] = item;
                        } else {
                            def.variables.push(item);
                        }
                    } else if act == opt_del {
                        let keys: Vec<String> =
                            def.variables.iter().map(|v| v.name.clone()).collect();
                        let picked = localized_select(
                            tr("Select variable to remove:", "选择要删除的变量："),
                            keys,
                        )
                        .prompt()?;
                        def.variables.retain(|v| v.name != picked);
                    }
                }
            }

            if localized_confirm(
                tr("Edit conversation starters?", "是否编辑预设开场白？"),
                false,
            )
            .prompt()?
            {
                let cur_joined = def.conversation_starters.join("\n");
                let editor = config.read().editor()?;
                let tmp_guard =
                    TempFileGuard::new(temp_file(&format!("-starters-{agent_name}-"), ".txt"));
                std::fs::write(tmp_guard.path(), format!("{cur_joined}\n"))?;
                edit_file(&editor, tmp_guard.path())?;
                def.conversation_starters = read_to_string(tmp_guard.path())?
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
            }

            if localized_confirm(
                tr(
                    "Edit attached agent documents (for built-in RAG)?",
                    "是否编辑关联文档/网址列表（用于专属 RAG）？",
                ),
                false,
            )
            .prompt()?
            {
                let cur_docs = def.documents.join("; ");
                let raw = Text::new(tr(
                    "Document URLs or relative paths (separated by ';', '-' to clear):",
                    "输入网址或智能体目录下相对路径（用 `;` 分隔，'-' 清空）：",
                ))
                .with_default(&cur_docs)
                .prompt()?;
                let rt = raw.trim();
                if rt == "-" {
                    def.documents.clear();
                } else {
                    def.documents = rt
                        .split(';')
                        .map(|v| v.trim().trim_matches('"').trim_matches('\''))
                        .filter(|v| !v.is_empty())
                        .map(String::from)
                        .collect();
                }
            }

            let yaml = serde_yaml::to_string(&def)?;
            write_file_atomic(&index_path, yaml.as_bytes(), false)?;
        }

        // If currently running inside this agent in REPL, hot-reload definition
        {
            let mut cfg_w = config.write();
            if let Some(agent) = cfg_w.agent.as_mut() {
                if agent.name() == agent_name {
                    let _ = agent.reload_definition();
                }
            }
        }

        println!(
            "✓ {} '{agent_name}' -> '{}'.",
            tr("Updated agent definition", "已更新智能体定义"),
            index_path.display()
        );
        Ok(())
    }

    pub fn update_agent_config(config: &GlobalConfig, agent_arg: Option<&str>) -> Result<()> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Updating agent config interactively requires a terminal (TTY).",
                    "交互式编辑智能体配置需要终端 (TTY)。"
                )
            );
        }
        let agents = list_agents();
        if agents.is_empty() {
            bail!("{}", tr("No agents installed.", "未找到已安装的智能体。"));
        }

        let agent_name = match agent_arg {
            Some(name) => {
                if !agents.iter().any(|a| a == name) {
                    bail!("{} '{name}'", tr("Agent not found:", "未找到智能体："));
                }
                name.to_string()
            }
            None => match config.read().pick_item("agent", None)? {
                Some(name) => name,
                None => return Ok(()),
            },
        };

        let config_path = Self::agent_config_file(&agent_name);
        let mut agent_cfg = if config_path.exists() {
            AgentConfig::load(&config_path)?
        } else {
            AgentConfig::default()
        };

        println!(
            "{} '{}' ({})",
            tr("Configuring agent", "正在配置智能体"),
            agent_name,
            config_path.display()
        );

        let cur_model = agent_cfg.model_id.as_deref().unwrap_or("null");
        let opt_keep = tr("Keep model unchanged", "保持模型不变");
        let opt_pick = tr("Pick model (fuzzy search)", "模糊选择模型");
        let opt_clear = tr("Clear model (inherit global)", "清空（继承全局默认）");
        let model_action = localized_select(
            &format!("{} [{}]:", tr("Agent model", "智能体模型"), cur_model),
            vec![opt_keep, opt_pick, opt_clear],
        )
        .prompt()?;
        if model_action == opt_pick {
            if let Some(m) = config.read().pick_item("model", None)? {
                agent_cfg.model_id = Some(m);
            }
        } else if model_action == opt_clear {
            agent_cfg.model_id = None;
        }

        let temp_cur = agent_cfg
            .temperature
            .map(|v| v.to_string())
            .unwrap_or_default();
        let temp_in = Text::new(tr(
            "temperature (Enter to keep, '-' to clear):",
            "temperature（回车保留，'-' 清空）：",
        ))
        .with_default(&temp_cur)
        .prompt()?;
        agent_cfg.temperature = parse_opt_f64_edit(temp_in.trim(), agent_cfg.temperature)?;

        let top_p_cur = agent_cfg.top_p.map(|v| v.to_string()).unwrap_or_default();
        let top_p_in = Text::new(tr(
            "top_p (Enter to keep, '-' to clear):",
            "top_p（回车保留，'-' 清空）：",
        ))
        .with_default(&top_p_cur)
        .prompt()?;
        agent_cfg.top_p = parse_opt_f64_edit(top_p_in.trim(), agent_cfg.top_p)?;

        // use_tools (global tools shared with agent): support interactive picker or manual edit
        let cur_use_tools = agent_cfg.use_tools.as_deref().unwrap_or("null");
        let opt_t_keep = tr("Keep use_tools unchanged", "保持全局工具配置不变");
        let opt_t_pick = tr(
            "Pick global tools/aliases interactively",
            "交互勾选全局工具/别名",
        );
        let opt_t_manual = tr("Type use_tools manually", "手动输入 use_tools");
        let opt_t_clear = tr("Clear use_tools", "清空 use_tools");
        let tools_action = localized_select(
            &format!(
                "{} [{}]:",
                tr("Global tools (use_tools)", "全局共享工具 (use_tools)"),
                cur_use_tools
            ),
            vec![opt_t_keep, opt_t_pick, opt_t_manual, opt_t_clear],
        )
        .prompt()?;
        if tools_action == opt_t_pick {
            if let Some(picked) = Self::pick_tools_interactive(config)? {
                agent_cfg.use_tools = if picked == "null" { None } else { Some(picked) };
            }
        } else if tools_action == opt_t_manual {
            let tools_cur = agent_cfg.use_tools.clone().unwrap_or_default();
            let tools_in = Text::new(tr(
                "use_tools (e.g. all, tool1,tool2; '-' to clear):",
                "use_tools（如 all、tool1,tool2；'-' 清空）：",
            ))
            .with_default(&tools_cur)
            .prompt()?;
            let t = tools_in.trim();
            agent_cfg.use_tools = if t == "-" || t.eq_ignore_ascii_case("null") {
                None
            } else if t.is_empty() {
                agent_cfg.use_tools
            } else {
                Some(t.to_string())
            };
        } else if tools_action == opt_t_clear {
            agent_cfg.use_tools = None;
        }

        let agent_tools_cur = agent_cfg.agent_tools.clone().unwrap_or_default();
        let agent_tools_in = Text::new(tr(
            "agent_tools filter (e.g. all, none, fn1,fn2; Enter to keep, '-' to clear):",
            "agent_tools 专属工具过滤（如 all/none/fn1,fn2；回车保留，'-' 清空）：",
        ))
        .with_default(&agent_tools_cur)
        .prompt()?;
        let at = agent_tools_in.trim();
        agent_cfg.agent_tools = if at == "-" || at.eq_ignore_ascii_case("null") {
            None
        } else if at.is_empty() {
            agent_cfg.agent_tools
        } else {
            Some(at.to_string())
        };

        let prelude_cur = agent_cfg.agent_prelude.clone().unwrap_or_default();
        let prelude_in = Text::new(tr(
            "agent_prelude (e.g. temp, default; '-' to clear):",
            "agent_prelude（默认会话名，如 temp/default；'-' 清空）：",
        ))
        .with_default(&prelude_cur)
        .prompt()?;
        let p = prelude_in.trim();
        agent_cfg.agent_prelude = if p == "-" || p.eq_ignore_ascii_case("null") {
            None
        } else if p.is_empty() {
            agent_cfg.agent_prelude
        } else {
            Some(p.to_string())
        };

        let instr_cur = agent_cfg.instructions.clone().unwrap_or_default();
        let instr_in = Text::new(tr(
            "instructions override (Enter to keep, '-' to clear):",
            "instructions 覆盖提示词（回车保留，'-' 清空）：",
        ))
        .with_default(&instr_cur)
        .prompt()?;
        let ins = instr_in.trim();
        agent_cfg.instructions = if ins == "-" || ins.eq_ignore_ascii_case("null") {
            None
        } else if ins.is_empty() {
            agent_cfg.instructions
        } else {
            Some(ins.to_string())
        };

        if localized_confirm(
            tr(
                "Edit agent default variables?",
                "是否编辑智能体默认变量 (variables)？",
            ),
            false,
        )
        .prompt()?
        {
            loop {
                println!("\n[variables]");
                if agent_cfg.variables.is_empty() {
                    println!("  ({})", tr("empty", "空"));
                } else {
                    for (k, v) in &agent_cfg.variables {
                        println!("  {k}: {v}");
                    }
                }
                let opt_set = tr("+ Add or update variable", "+ 添加/修改变量");
                let opt_del = tr("- Remove variable", "- 删除变量");
                let opt_done = tr("✓ Finish variables", "✓ 完成变量编辑");
                let mut choices = vec![opt_set];
                if !agent_cfg.variables.is_empty() {
                    choices.push(opt_del);
                }
                choices.push(opt_done);
                let act = Select::new(tr("Variable action:", "选择操作："), choices).prompt()?;
                if act == opt_done {
                    break;
                } else if act == opt_set {
                    let k = Text::new(tr("Variable name:", "变量名："))
                        .prompt()?
                        .trim()
                        .to_string();
                    if !k.is_empty() {
                        let def = agent_cfg.variables.get(&k).cloned().unwrap_or_default();
                        let v = Text::new(tr("Variable value:", "变量值："))
                            .with_default(&def)
                            .prompt()?
                            .trim()
                            .to_string();
                        agent_cfg.variables.insert(k, v);
                    }
                } else if act == opt_del {
                    let keys: Vec<String> = agent_cfg.variables.keys().cloned().collect();
                    let picked =
                        Select::new(tr("Select variable to remove:", "选择要删除的变量："), keys)
                            .prompt()?;
                    agent_cfg.variables.shift_remove(&picked);
                }
            }
        }

        ensure_parent_exists(&config_path)?;
        let out_yaml = serde_yaml::to_string(&agent_cfg)?;
        std::fs::write(&config_path, out_yaml)?;

        // Hot-reload if this agent is currently active
        {
            let mut cfg_w = config.write();
            if let Some(mut agent) = cfg_w.agent.take() {
                if agent.name() == agent_name {
                    let _ = agent.reload_config(&cfg_w);
                }
                cfg_w.agent = Some(agent);
            }
        }

        println!(
            "✓ {} '{agent_name}' -> '{}'.",
            tr("Saved agent config", "已保存智能体配置"),
            config_path.display()
        );
        Ok(())
    }

    pub async fn update_rag(
        config: &GlobalConfig,
        rag_arg: Option<&str>,
        abort_signal: AbortSignal,
    ) -> Result<()> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Updating a RAG interactively requires a terminal (TTY).",
                    "交互式更新 RAG 需要终端 (TTY)。"
                )
            );
        }
        let rags = Self::list_rags();
        if rags.is_empty() {
            bail!(
                "{}",
                tr(
                    "No RAG knowledge bases found. Run `aichat-lg --add-rag` first.",
                    "暂无已保存的 RAG 知识库，请先运行 `aichat-lg --add-rag`。"
                )
            );
        }

        let name = match rag_arg {
            Some(n) => {
                if !rags.iter().any(|r| r == n) {
                    bail!("{} '{n}'", tr("RAG not found:", "未找到 RAG 知识库："));
                }
                n.to_string()
            }
            None => match config.read().pick_item("rag", None)? {
                Some(n) => n,
                None => return Ok(()),
            },
        };

        let rag_path = config.read().rag_file_safe(&name)?;
        let mut rag = Rag::load(config, &name, &rag_path)?;
        let (cur_reranker, cur_top_k) = rag.get_config();
        println!("{}", rag.summary_line());

        let opt_docs = tr(
            "Edit document paths (add/remove files, dirs, URLs)",
            "编辑文档路径列表（增删文件 / 目录 / URL）",
        );
        let opt_rebuild = tr(
            "Rebuild index to sync document changes",
            "重建索引以同步文档内容变更",
        );
        let opt_rerank = tr(
            "Change reranker model (or switch to RRF hybrid)",
            "切换重排 (Reranker) 模型（或改用 RRF 混合融合）",
        );
        let opt_topk = tr(
            "Change top_k (retrieved chunks count)",
            "修改 top_k（每次检索片段数）",
        );
        let action = localized_select(
            &format!(
                "{} '{name}':",
                tr("How to update RAG", "如何更新 RAG 知识库")
            ),
            vec![opt_docs, opt_rebuild, opt_rerank, opt_topk],
        )
        .prompt()?;

        if action == opt_docs {
            let document_paths = rag.document_paths().to_vec();
            let temp_guard = TempFileGuard::new(temp_file(&format!("-rag-{name}"), ".txt"));
            tokio::fs::write(temp_guard.path(), document_paths.join("\n"))
                .await
                .with_context(|| format!("Failed to write to '{}'", temp_guard.display()))?;
            let editor = config.read().editor()?;
            edit_file(&editor, temp_guard.path())?;
            let content = tokio::fs::read_to_string(temp_guard.path()).await?;
            let new_paths: Vec<String> = content
                .lines()
                .map(|l| l.trim().trim_matches('"').trim_matches('\''))
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect();
            if new_paths.is_empty() || new_paths == document_paths {
                println!(
                    "✓ {}",
                    tr("No document changes detected.", "未检测到文档变更。")
                );
                return Ok(());
            }
            rag.refresh_document_paths(&new_paths, false, config, abort_signal)
                .await?;
        } else if action == opt_rebuild {
            let doc_paths = rag.document_paths().to_vec();
            rag.refresh_document_paths(&doc_paths, true, config, abort_signal)
                .await?;
        } else if action == opt_rerank {
            let rerankers = list_models(&config.read(), ModelType::Reranker);
            let mut options = vec![tr(
                "None — use Vector + BM25 RRF hybrid fusion",
                "不使用（采用 向量 + BM25 RRF 混合融合）",
            )
            .to_string()];
            for m in &rerankers {
                options.push(m.id());
            }
            let cur_label = cur_reranker.as_deref().unwrap_or("None (RRF)");
            let picked = localized_select(
                &format!(
                    "{} [{cur_label}]:",
                    tr("Select reranker model", "选择重排模型")
                ),
                options.clone(),
            )
            .prompt()?;
            let new_reranker = if picked == options[0] {
                None
            } else {
                Some(picked)
            };
            rag.set_reranker_model(new_reranker, true)?;
            println!(
                "✓ {} '{name}'.",
                tr("Updated RAG reranker for", "已更新 RAG 重排模型")
            );
        } else if action == opt_topk {
            let raw = Text::new(tr(
                "Set top_k (positive integer):",
                "设置 top_k（正整数）：",
            ))
            .with_default(&cur_top_k.to_string())
            .with_validator(|s: &str| match s.trim().parse::<usize>() {
                Ok(v) if v > 0 => Ok(Validation::Valid),
                _ => Ok(Validation::Invalid(
                    tr("Must be an integer > 0", "必须为大于 0 的整数").into(),
                )),
            })
            .prompt()?;
            let new_top_k: usize = raw.trim().parse()?;
            rag.set_top_k(new_top_k, true)?;
            println!(
                "✓ {} '{name}' -> top_k={new_top_k}.",
                tr("Updated RAG", "已更新 RAG")
            );
        }

        // Sync active RAG in memory if currently loaded
        {
            let mut cfg_w = config.write();
            if cfg_w.rag.as_ref().map(|r| r.name()) == Some(name.as_str()) {
                cfg_w.rag = Some(Arc::new(rag));
            }
        }
        Ok(())
    }

    pub fn add_agent(&self, name_arg: Option<&str>) -> Result<String> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Creating an agent interactively requires a terminal (TTY).",
                    "交互式创建智能体需要终端 (TTY)。"
                )
            );
        }

        let name = match name_arg {
            Some(n) => {
                let t = n.trim();
                if t.is_empty() || t.contains('/') || t.contains('\\') || t == "." || t == ".." {
                    bail!("{}", tr("Invalid agent name.", "无效的智能体名称。"));
                }
                t.to_string()
            }
            None => Text::new(tr(
                "New agent name (e.g. coder, translator, docs-helper):",
                "输入新智能体名称（如 coder、translator、docs-helper）：",
            ))
            .with_validator(|s: &str| {
                let t = s.trim();
                if t.is_empty() || t.contains('/') || t.contains('\\') || t == "." || t == ".." {
                    Ok(Validation::Invalid(
                        tr("Invalid agent name", "无效的智能体名称").into(),
                    ))
                } else if Self::agent_functions_dir(t).join("index.yaml").exists() {
                    Ok(Validation::Invalid(
                        tr("Agent already exists", "该智能体已存在").into(),
                    ))
                } else {
                    Ok(Validation::Valid)
                }
            })
            .prompt()?
            .trim()
            .to_string(),
        };

        let agent_dir = Self::agent_functions_dir(&name);
        let index_path = agent_dir.join("index.yaml");
        if index_path.exists() {
            bail!(
                "{} '{name}' ({})",
                tr("Agent already exists:", "智能体已存在："),
                index_path.display()
            );
        }

        let description = Text::new(tr(
            "Short description (what does this agent do?):",
            "一句话描述（该智能体擅长做什么？）：",
        ))
        .with_default(&format!("{name} assistant"))
        .prompt()?
        .trim()
        .to_string();

        let opt_inline = tr(
            "Type instructions inline",
            "直接输入系统指令 (instructions)",
        );
        let opt_editor = tr(
            "Write instructions in external editor",
            "用外部编辑器编写详细指令",
        );
        let mode = localized_select(
            tr(
                "How to write agent instructions?",
                "如何编写智能体系统指令？",
            ),
            vec![opt_inline, opt_editor],
        )
        .prompt()?;

        let instructions = if mode == opt_editor {
            let editor = self.editor()?;
            let tmp_guard = TempFileGuard::new(temp_file(&format!("-agent-{name}-"), ".md"));
            std::fs::write(
                tmp_guard.path(),
                tr(
                    "You are a helpful specialist agent.\n",
                    "你是一位专业、严谨的智能体助手。\n",
                ),
            )?;
            edit_file(&editor, tmp_guard.path())?;
            read_to_string(tmp_guard.path())?.trim().to_string()
        } else {
            Text::new(tr("Agent instructions:", "输入智能体系统指令："))
                .with_validator(|s: &str| {
                    if s.trim().is_empty() {
                        Ok(Validation::Invalid(msg_required().into()))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?
                .trim()
                .to_string()
        };

        let mut variables = Vec::new();
        while localized_confirm(
            tr(
                "Add a custom variable (usable as {{var}} in instructions)?",
                "是否添加自定义变量（可在指令中用 {{变量名}} 引用）？",
            ),
            false,
        )
        .prompt()?
        {
            let vname = Text::new(tr("Variable name:", "变量名："))
                .prompt()?
                .trim()
                .to_string();
            if vname.is_empty() {
                continue;
            }
            let vdesc = Text::new(tr("Variable description:", "变量说明："))
                .with_default(&vname)
                .prompt()?
                .trim()
                .to_string();
            let vdef = Text::new(tr(
                "Default value (leave empty for required):",
                "默认值（留空表示启动时必填）：",
            ))
            .prompt()?;
            let default = if vdef.trim().is_empty() {
                None
            } else {
                Some(vdef.trim().to_string())
            };
            variables.push(AgentVariable {
                name: vname,
                description: vdesc,
                default,
                value: String::new(),
            });
        }

        let mut conversation_starters = Vec::new();
        if localized_confirm(
            tr(
                "Add conversation starters (quick prompts via `.starter`)?",
                "是否添加预设开场白（进入后可通过 `.starter` 一键提问）？",
            ),
            false,
        )
        .prompt()?
        {
            loop {
                let s = Text::new(&format!(
                    "{} #{} ({}):",
                    tr("Starter prompt", "开场白"),
                    conversation_starters.len() + 1,
                    tr("Enter empty to finish", "直接回车结束")
                ))
                .prompt()?;
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    break;
                }
                conversation_starters.push(trimmed.to_string());
            }
        }

        let mut documents = Vec::new();
        if localized_confirm(
            tr(
                "Attach URLs or agent-local docs for built-in RAG?",
                "是否为智能体绑定专属文档/网址（用于自动初始化 RAG）？",
            ),
            false,
        )
        .prompt()?
        {
            let raw = Text::new(tr(
                "Document URLs or relative paths under agent dir (separated by ';'):",
                "输入网址或智能体目录下的相对路径（多个用 `;` 分隔）：",
            ))
            .prompt()?;
            for item in raw.split(';').map(|v| v.trim()).filter(|v| !v.is_empty()) {
                documents.push(item.to_string());
            }
        }

        let def = AgentDefinition {
            name: name.clone(),
            description,
            version: "0.1.0".into(),
            instructions,
            dynamic_instructions: false,
            variables,
            conversation_starters,
            documents,
        };
        let yaml = serde_yaml::to_string(&def)?;
        write_file_atomic(&index_path, yaml.as_bytes(), false).with_context(|| {
            format!(
                "Failed to write agent definition to '{}'",
                index_path.display()
            )
        })?;

        println!(
            "✓ {} '{name}' -> '{}'.",
            tr("Created agent", "已创建智能体"),
            index_path.display()
        );
        println!(
            "  {}: aichat-lg -a {name}   ({})",
            tr("Start anytime with", "随时启动"),
            tr("or in REPL: .agent", "或在 REPL 中输入：.agent")
        );
        Ok(name)
    }

    pub async fn add_rag(
        config: &GlobalConfig,
        name_arg: Option<&str>,
        doc_paths: &[String],
        abort_signal: AbortSignal,
    ) -> Result<String> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Creating a RAG interactively requires a terminal (TTY). For scripts use `--rag <NAME> --init-rag -f <PATH>`.",
                    "交互式创建 RAG 需要终端 (TTY)。非交互脚本请使用 `--rag <名称> --init-rag -f <路径>`。"
                )
            );
        }
        if config.read().agent.is_some() {
            bail!(
                "{}",
                tr(
                    "Cannot create a standalone RAG while inside an agent. Run `.exit agent` first.",
                    "当前处于智能体模式，无法创建独立 RAG，请先执行 `.exit agent`。"
                )
            );
        }

        let name = match name_arg {
            Some(n) => {
                let t = n.trim();
                if t.is_empty() || t == TEMP_RAG_NAME {
                    bail!(
                        "{}",
                        tr(
                            "Invalid RAG name (cannot be empty or reserved 'temp').",
                            "无效的 RAG 名称（不能为空或使用保留名 'temp'）。"
                        )
                    );
                }
                let _ = config.read().rag_file_safe(t)?;
                t.to_string()
            }
            None => Text::new(tr(
                "New RAG knowledge base name (e.g. docs, rust-notes):",
                "输入新 RAG 知识库名称（如 docs、notes）：",
            ))
            .with_validator(|s: &str| {
                let t = s.trim();
                if t.is_empty() {
                    Ok(Validation::Invalid(
                        tr("RAG name cannot be empty", "RAG 名称不能为空").into(),
                    ))
                } else if t == TEMP_RAG_NAME {
                    Ok(Validation::Invalid(
                        tr(
                            "'temp' is reserved for temporary RAG",
                            "'temp' 为临时知识库保留名",
                        )
                        .into(),
                    ))
                } else if safe_join_named_file(&Self::rags_dir(), t, ".yaml", false).is_err() {
                    Ok(Validation::Invalid(
                        tr("Invalid RAG name", "名称包含非法字符").into(),
                    ))
                } else if Self::rags_dir().join(format!("{t}.yaml")).exists() {
                    Ok(Validation::Invalid(
                        tr("RAG already exists", "该 RAG 知识库已存在").into(),
                    ))
                } else {
                    Ok(Validation::Valid)
                }
            })
            .prompt()?
            .trim()
            .to_string(),
        };

        let rag_path = config.read().rag_file_safe(&name)?;
        if rag_path.exists() {
            bail!(
                "{} '{name}' ({})",
                tr("RAG already exists:", "RAG 知识库已存在："),
                rag_path.display()
            );
        }

        let rag = Rag::init(config, &name, &rag_path, doc_paths, abort_signal).await?;
        let summary = rag.summary_line();
        config.write().rag = Some(Arc::new(rag));
        println!("✓ {summary}");
        println!(
            "  {}: aichat-lg --rag {name}",
            tr("Reuse anytime with", "下次进入")
        );
        Ok(name)
    }

    pub fn add_macro(&self, name_arg: Option<&str>) -> Result<()> {
        let _ = self.add_macro_returning_name(name_arg)?;
        Ok(())
    }

    pub fn add_macro_returning_name(&self, name_arg: Option<&str>) -> Result<String> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Creating a macro interactively requires a terminal (TTY).",
                    "交互式创建宏需要终端 (TTY)。"
                )
            );
        }

        let name = match name_arg {
            Some(n) => {
                let t = n.trim();
                if t.is_empty() {
                    bail!("{}", tr("Invalid macro name.", "无效的宏名称。"));
                }
                t.to_string()
            }
            None => Text::new(tr("New macro name:", "输入新宏名称："))
                .with_validator(|s: &str| {
                    let t = s.trim();
                    if t.is_empty() {
                        Ok(Validation::Invalid(
                            tr("Macro name cannot be empty", "宏名称不能为空").into(),
                        ))
                    } else if Self::macro_file(t).exists() {
                        Ok(Validation::Invalid(
                            tr("Macro already exists", "该宏已存在").into(),
                        ))
                    } else {
                        Ok(Validation::Valid)
                    }
                })
                .prompt()?
                .trim()
                .to_string(),
        };

        let path = Self::macro_file(&name);
        if path.exists() {
            bail!(
                "{} '{name}' ({})",
                tr("Macro already exists:", "宏已存在："),
                path.display()
            );
        }

        let opt_guided = tr("Guided interactive wizard", "交互式向导创建");
        let opt_editor = tr("Open in external editor", "用外部编辑器编写");
        let mode = Select::new(
            tr("How to create this macro?", "如何创建该宏？"),
            vec![opt_guided, opt_editor],
        )
        .prompt()?;

        ensure_parent_exists(&path)?;
        if mode == opt_editor {
            let template =
                "variables:\n  - name: input\n    rest: true\nsteps:\n  - \"{{input}}\"\n";
            std::fs::write(&path, template)?;
            let editor = self.editor()?;
            edit_file(&editor, &path)?;
        } else {
            let mut variables = Vec::new();
            while localized_confirm(tr("Add a macro variable?", "是否添加一个宏变量？"), false)
                .prompt()?
            {
                let vname = Text::new(tr("Variable name:", "变量名："))
                    .prompt()?
                    .trim()
                    .to_string();
                if vname.is_empty() {
                    continue;
                }
                let rest = localized_confirm(
                    tr(
                        "Capture remaining arguments (rest: true)?",
                        "是否吸收剩余全部参数 (rest: true)？",
                    ),
                    false,
                )
                .prompt()?;
                let def = Text::new(tr(
                    "Default value (leave empty for required):",
                    "默认值（留空表示必填）：",
                ))
                .prompt()?;
                let default = if def.trim().is_empty() {
                    None
                } else {
                    Some(def.trim().to_string())
                };
                variables.push(MacroVariable {
                    name: vname,
                    rest,
                    default,
                });
            }

            let mut steps = Vec::new();
            loop {
                let step = Text::new(&format!(
                    "{} #{} ({}):",
                    tr("Step command", "步骤命令"),
                    steps.len() + 1,
                    tr("leave empty to finish", "直接回车结束添加")
                ))
                .prompt()?;
                let trimmed = step.trim();
                if trimmed.is_empty() {
                    if steps.is_empty() {
                        println!(
                            "{}",
                            warning_text(tr(
                                "At least one step is required.",
                                "至少需要添加一个步骤。"
                            ))
                        );
                        continue;
                    }
                    break;
                }
                steps.push(trimmed.to_string());
            }

            let macro_obj = Macro { variables, steps };
            let yaml = serde_yaml::to_string(&macro_obj)?;
            std::fs::write(&path, yaml)?;
        }

        println!(
            "✓ {} '{name}' -> '{}'.",
            tr("Created macro", "已创建宏"),
            path.display()
        );
        println!(
            "  {}: aichat-lg --macro {name}   ({})",
            tr("Run anytime with", "随时运行"),
            tr("or in REPL: .macro", "或在 REPL 中输入：.macro")
        );
        Ok(name)
    }

    pub fn update_macro(&self, name_arg: Option<&str>) -> Result<()> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Updating macro interactively requires a terminal (TTY).",
                    "交互式更新宏需要终端 (TTY)。"
                )
            );
        }
        let macros = Self::list_macros();
        if macros.is_empty() {
            bail!("{}", tr("No macros found to update.", "没有可更新的宏。"));
        }

        let old_name = match name_arg {
            Some(name) => {
                if !macros.iter().any(|m| m == name) {
                    bail!("{} '{name}'", tr("Macro not found:", "未找到宏："));
                }
                name.to_string()
            }
            None => match self.pick_item("macro", None)? {
                Some(name) => name,
                None => return Ok(()),
            },
        };

        let old_path = Self::macro_file(&old_name);
        let old_content = read_to_string(&old_path)?;

        let new_name = Text::new(tr(
            "Macro name (Enter to keep unchanged):",
            "宏名称（直接回车保持原状）：",
        ))
        .with_default(&old_name)
        .prompt()?
        .trim()
        .to_string();

        if new_name.is_empty() {
            bail!("{}", tr("Macro name cannot be empty.", "宏名称不能为空。"));
        }
        let new_path = Self::macro_file(&new_name);
        if new_name != old_name && new_path.exists() {
            bail!(
                "{} '{new_name}'",
                tr("A macro already exists with name", "已存在同名宏")
            );
        }

        let opt_edit = tr(
            "Edit macro file in external editor",
            "用外部编辑器编辑宏文件",
        );
        let opt_rename_only = tr("Keep content unchanged", "保持宏内容不变");
        let choice = Select::new(
            tr("How to update this macro?", "如何更新该宏？"),
            vec![opt_edit, opt_rename_only],
        )
        .prompt()?;

        ensure_parent_exists(&new_path)?;
        if new_path != old_path {
            std::fs::write(&new_path, &old_content)?;
            let _ = remove_file(&old_path);
        }
        if choice == opt_edit {
            let editor = self.editor()?;
            loop {
                edit_file(&editor, &new_path)?;
                let content = read_to_string(&new_path)?;
                match serde_yaml::from_str::<Macro>(&content) {
                    Ok(_) => break,
                    Err(err) => {
                        println!(
                            "{}",
                            warning_text(&format!(
                                "⚠ {}: {err}",
                                tr("Invalid macro YAML syntax", "宏文件 YAML 语法校验失败")
                            ))
                        );
                        if !localized_confirm(
                            tr("Re-open editor to fix?", "是否重新打开编辑器修正？"),
                            true,
                        )
                        .prompt()?
                        {
                            break;
                        }
                    }
                }
            }
        }

        println!("✓ {} '{new_name}'.", tr("Updated macro", "已更新宏"));
        Ok(())
    }
}
