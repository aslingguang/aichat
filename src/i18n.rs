use crate::config::Config;
use crate::utils::get_env_name;

use anyhow::{bail, Result};
use inquire::ui::{RenderConfig, Styled};
use inquire::{Confirm, MultiSelect, Select};
use std::env;
use std::fmt::Display;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En = 0,
    Zh = 1,
}

static CURRENT_LANG: AtomicU8 = AtomicU8::new(Lang::En as u8);
static CLI_LANG_OVERRIDE: AtomicBool = AtomicBool::new(false);

pub fn current_lang() -> Lang {
    match CURRENT_LANG.load(Ordering::Relaxed) {
        1 => Lang::Zh,
        _ => Lang::En,
    }
}

pub fn is_zh() -> bool {
    current_lang() == Lang::Zh
}

pub fn has_cli_lang_override() -> bool {
    CLI_LANG_OVERRIDE.load(Ordering::Relaxed)
}

pub fn set_lang(lang: Lang) {
    CURRENT_LANG.store(lang as u8, Ordering::Relaxed);
    sync_inquire_locale(lang);
}

fn sync_inquire_locale(lang: Lang) {
    let mut cfg = RenderConfig::default();
    if lang == Lang::Zh {
        cfg.canceled_prompt_indicator = Styled::new("<已取消>");
    }
    inquire::set_global_render_config(cfg);
}

pub fn tr(en: &'static str, zh: &'static str) -> &'static str {
    match current_lang() {
        Lang::En => en,
        Lang::Zh => zh,
    }
}

pub fn msg_required() -> &'static str {
    tr("This field is required", "此项为必填")
}

pub fn msg_must_be_int() -> &'static str {
    tr("Must be an integer", "请输入整数")
}

pub fn select_help() -> &'static str {
    tr(
        "↑↓ to move, Enter to select, type to filter",
        "↑↓ 移动，回车确认，输入关键词筛选",
    )
}

pub fn multiselect_help() -> &'static str {
    tr(
        "↑↓ to move, Space to toggle, → all, ← none, Enter to confirm",
        "↑↓ 移动，空格勾选，→ 全选，← 全不选，回车确认",
    )
}

pub fn confirm_help(default: bool) -> &'static str {
    if default {
        tr(
            "[default: Yes] Type y/n, or press Enter for Yes",
            "[默认：是 (Y)] 输入 y(是) / n(否)，直接回车采用【是】",
        )
    } else {
        tr(
            "[default: No] Type y/n, or press Enter for No",
            "[默认：否 (N)] 输入 y(是) / n(否)，直接回车采用【否】",
        )
    }
}

pub fn confirm_error() -> &'static str {
    tr("Please type 'y' or 'n'", "请输入 y（是）或 n（否）")
}

pub fn localized_select<'a, T: Display>(message: &'a str, options: Vec<T>) -> Select<'a, T> {
    Select::new(message, options).with_help_message(select_help())
}

pub fn localized_multiselect<'a, T: Display>(
    message: &'a str,
    options: Vec<T>,
) -> MultiSelect<'a, T> {
    MultiSelect::new(message, options).with_help_message(multiselect_help())
}

pub fn localized_confirm<'a>(message: &'a str, default: bool) -> Confirm<'a> {
    Confirm::new(message)
        .with_default(default)
        .with_default_value_formatter(&|ans| {
            if is_zh() {
                if ans {
                    "默认: 是 / Y/n".to_string()
                } else {
                    "默认: 否 / y/N".to_string()
                }
            } else if ans {
                "default: Yes / Y/n".to_string()
            } else {
                "default: No / y/N".to_string()
            }
        })
        .with_formatter(&|ans| {
            if is_zh() {
                if ans {
                    "是 (Yes)".to_string()
                } else {
                    "否 (No)".to_string()
                }
            } else if ans {
                "Yes".to_string()
            } else {
                "No".to_string()
            }
        })
        .with_help_message(confirm_help(default))
        .with_error_message(confirm_error())
}

pub fn detect_system_lang() -> Lang {
    if let Some(locale) = sys_locale::get_locale() {
        if locale.trim().to_ascii_lowercase().starts_with("zh") {
            return Lang::Zh;
        }
    }
    Lang::En
}

pub fn normalize_lang_setting(value: &str) -> Result<&'static str> {
    let trimmed = value.trim();
    if trimmed == "中文" {
        return Ok("zh");
    }
    match trimmed.to_ascii_lowercase().as_str() {
        "en" | "en-us" | "en_us" | "en-gb" | "en_gb" | "english" => Ok("en"),
        "zh" | "zh-cn" | "zh_cn" | "zh-hans" | "zh_hans" | "zh-tw" | "zh_tw" | "zh-hk"
        | "zh_hk" | "cn" | "chinese" => Ok("zh"),
        "auto" => Ok("auto"),
        _ => bail!(
            "{}",
            tr(
                "Invalid language '{value}'. Supported values: en, zh, auto.",
                "无效的语言设置 '{value}'。支持的值：en, zh, auto。"
            )
            .replace("{value}", trimmed)
        ),
    }
}

pub fn resolve_lang_value(value: &str) -> Result<Lang> {
    match normalize_lang_setting(value)? {
        "en" => Ok(Lang::En),
        "zh" => Ok(Lang::Zh),
        "auto" => Ok(detect_system_lang()),
        _ => Ok(Lang::En),
    }
}

pub fn init_startup_lang() {
    if let Some(cli_lang) = extract_cli_language_arg(env::args().skip(1)) {
        if let Ok(lang) = resolve_lang_value(&cli_lang) {
            CLI_LANG_OVERRIDE.store(true, Ordering::Relaxed);
            set_lang(lang);
            return;
        }
    }

    if let Ok(env_lang) = env::var(get_env_name("language")) {
        if let Ok(lang) = resolve_lang_value(&env_lang) {
            set_lang(lang);
            return;
        }
    }

    let config_path = Config::config_file();
    if config_path.exists() {
        if let Ok(content) = std::fs::read_to_string(&config_path) {
            if let Some(cfg_lang) = Config::read_top_level_scalar(&content, "language") {
                if let Ok(lang) = resolve_lang_value(&cfg_lang) {
                    set_lang(lang);
                    return;
                }
            }
        }
    }

    set_lang(Lang::En);
}

fn extract_cli_language_arg<I>(args: I) -> Option<String>
where
    I: IntoIterator<Item = String>,
{
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        if arg == "--" {
            break;
        }
        if arg == "--language" {
            return iter.next();
        }
        if let Some(val) = arg.strip_prefix("--language=") {
            return Some(val.to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_lang_setting() {
        assert_eq!(normalize_lang_setting("en").unwrap(), "en");
        assert_eq!(normalize_lang_setting("en-US").unwrap(), "en");
        assert_eq!(normalize_lang_setting("English").unwrap(), "en");
        assert_eq!(normalize_lang_setting("zh").unwrap(), "zh");
        assert_eq!(normalize_lang_setting("zh_CN").unwrap(), "zh");
        assert_eq!(normalize_lang_setting("中文").unwrap(), "zh");
        assert_eq!(normalize_lang_setting("AUTO").unwrap(), "auto");
        assert!(normalize_lang_setting("fr").is_err());
    }

    #[test]
    fn test_resolve_lang_value_and_tr() {
        let prev = current_lang();
        assert_eq!(resolve_lang_value("zh").unwrap(), Lang::Zh);
        assert_eq!(resolve_lang_value("en").unwrap(), Lang::En);

        set_lang(Lang::En);
        assert_eq!(tr("Hello", "你好"), "Hello");
        set_lang(Lang::Zh);
        assert_eq!(tr("Hello", "你好"), "你好");

        set_lang(prev);
    }

    #[test]
    fn test_extract_cli_language_arg() {
        assert_eq!(
            extract_cli_language_arg(vec!["--language".into(), "zh".into(), "--help".into()]),
            Some("zh".into())
        );
        assert_eq!(
            extract_cli_language_arg(vec!["--language=zh".into()]),
            Some("zh".into())
        );
        assert_eq!(
            extract_cli_language_arg(vec!["--".into(), "--language".into(), "zh".into()]),
            None
        );
    }
}
