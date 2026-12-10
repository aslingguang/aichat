use super::*;
use crate::i18n::{msg_required, tr};

#[async_recursion::async_recursion]
pub async fn macro_execute(
    config: &GlobalConfig,
    name: &str,
    args: Option<&str>,
    abort_signal: AbortSignal,
) -> Result<()> {
    let macro_value = Config::load_macro(name)?;
    let (mut new_args, text) = split_args_text(args.unwrap_or_default(), cfg!(windows));
    if !text.is_empty() {
        new_args.push(text.to_string());
    }
    let variables = match macro_value.resolve_variables(&new_args) {
        Ok(vars) => vars,
        Err(err) => {
            if *IS_STDOUT_TERMINAL && !config.read().macro_flag {
                prompt_missing_macro_variables(&macro_value, &new_args)?
            } else {
                bail!(
                    "{err}. {}: {}",
                    tr("Usage", "用法"),
                    macro_value.usage(name)
                );
            }
        }
    };

    if config.read().dry_run {
        println!(
            "{}",
            dimmed_text(&format!(
                "[dry-run] {} '{name}' ({} {}):",
                tr("Macro", "宏"),
                macro_value.steps.len(),
                tr("step(s)", "个步骤")
            ))
        );
        for (idx, step) in macro_value.steps.iter().enumerate() {
            let command = Macro::interpolate_command(step, &variables);
            println!("  {}. >> {}", idx + 1, multiline_text(&command));
        }
        return Ok(());
    }

    let role = config.read().extract_role();
    let mut cloned = config.read().clone();
    cloned.temperature = role.temperature();
    cloned.top_p = role.top_p();
    cloned.use_tools = role.use_tools().clone();
    cloned.macro_flag = true;
    cloned.model = role.model().clone();
    cloned.role = None;
    cloned.session = None;
    cloned.rag = None;
    cloned.agent = None;
    cloned.discontinuous_last_message();
    let sub_config = Arc::new(RwLock::new(cloned));
    for step in &macro_value.steps {
        let command = Macro::interpolate_command(step, &variables);
        println!(">> {}", multiline_text(&command));
        run_repl_command(&sub_config, abort_signal.clone(), &command).await?;
    }
    Ok(())
}

fn prompt_missing_macro_variables(
    macro_value: &Macro,
    provided_args: &[String],
) -> Result<IndexMap<String, String>> {
    let mut output = IndexMap::new();
    let mut printed_header = false;
    for (i, variable) in macro_value.variables.iter().enumerate() {
        let is_rest = variable.rest && i == macro_value.variables.len() - 1;
        let existing = if is_rest {
            if provided_args.len() > i {
                Some(provided_args[i..].join(" "))
            } else {
                None
            }
        } else {
            provided_args.get(i).cloned()
        };

        let value = match existing {
            Some(v) => v,
            None => {
                if !printed_header {
                    println!(
                        "{}",
                        dimmed_text(tr("⚙ Fill in macro parameters:", "⚙ 请填写宏参数："))
                    );
                    printed_header = true;
                }
                let label = if is_rest {
                    format!("{} ({}):", variable.name, tr("free text", "自由文本参数"))
                } else {
                    format!("{}:", variable.name)
                };
                let mut prompt = Text::new(&label);
                if let Some(def) = &variable.default {
                    prompt = prompt.with_default(def);
                } else {
                    prompt = prompt.with_validator(|input: &str| {
                        if input.trim().is_empty() {
                            Ok(Validation::Invalid(msg_required().into()))
                        } else {
                            Ok(Validation::Valid)
                        }
                    });
                }
                prompt.prompt()?
            }
        };
        output.insert(variable.name.clone(), value);
    }
    Ok(output)
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Macro {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<MacroVariable>,
    pub steps: Vec<String>,
}

impl Macro {
    pub fn resolve_variables(&self, args: &[String]) -> Result<IndexMap<String, String>> {
        let mut output = IndexMap::new();
        for (i, variable) in self.variables.iter().enumerate() {
            let value = if variable.rest && i == self.variables.len() - 1 {
                if args.len() > i {
                    Some(args[i..].join(" "))
                } else {
                    variable.default.clone()
                }
            } else {
                args.get(i)
                    .map(|v| v.to_string())
                    .or_else(|| variable.default.clone())
            };
            let value =
                value.ok_or_else(|| anyhow!("Missing value for variable '{}'", variable.name))?;
            output.insert(variable.name.clone(), value);
        }
        Ok(output)
    }

    pub fn usage(&self, name: &str) -> String {
        let mut parts = vec![name.to_string()];
        for (i, variable) in self.variables.iter().enumerate() {
            let part = match (
                variable.rest && i == self.variables.len() - 1,
                variable.default.is_some(),
            ) {
                (true, true) => format!("[{}]...", variable.name),
                (true, false) => format!("<{}>...", variable.name),
                (false, true) => format!("[{}]", variable.name),
                (false, false) => format!("<{}>", variable.name),
            };
            parts.push(part);
        }
        parts.join(" ")
    }

    /// Single-pass `{{key}}` interpolation so values containing `{{other}}` are never
    /// recursively expanded by subsequent variables.
    pub fn interpolate_command(command: &str, variables: &IndexMap<String, String>) -> String {
        let mut output = String::with_capacity(command.len());
        let mut rest = command;
        while let Some(open_idx) = rest.find("{{") {
            output.push_str(&rest[..open_idx]);
            let after_open = &rest[open_idx + 2..];
            if let Some(close_idx) = after_open.find("}}") {
                let key = &after_open[..close_idx];
                if let Some(val) = variables.get(key) {
                    output.push_str(val);
                } else {
                    output.push_str("{{");
                    output.push_str(key);
                    output.push_str("}}");
                }
                rest = &after_open[close_idx + 2..];
            } else {
                output.push_str(&rest[open_idx..]);
                return output;
            }
        }
        output.push_str(rest);
        output
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MacroVariable {
    pub name: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rest: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_macro_interpolate_single_pass_no_recursive_expansion() {
        let mut vars = IndexMap::new();
        vars.insert("a".into(), "{{b}}".into());
        vars.insert("b".into(), "INJECTED".into());
        let out = Macro::interpolate_command("first={{a}} second={{b}} keep={{unknown}}", &vars);
        assert_eq!(out, "first={{b}} second=INJECTED keep={{unknown}}");
    }

    #[test]
    fn test_macro_resolve_variables_with_rest_and_defaults() {
        let m = Macro {
            variables: vec![
                MacroVariable {
                    name: "lang".into(),
                    rest: false,
                    default: Some("zh".into()),
                },
                MacroVariable {
                    name: "text".into(),
                    rest: true,
                    default: None,
                },
            ],
            steps: vec![".set temperature 0.2".into()],
        };
        let resolved = m
            .resolve_variables(&["en".into(), "hello".into(), "world".into()])
            .unwrap();
        assert_eq!(resolved.get("lang").unwrap(), "en");
        assert_eq!(resolved.get("text").unwrap(), "hello world");
        assert!(m.resolve_variables(&["en".into()]).is_err());
        assert_eq!(m.usage("translate"), "translate [lang] <text>...");
    }
}
