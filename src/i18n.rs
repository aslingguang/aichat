use crate::config::Config;
use crate::utils::get_env_name;

use anyhow::{bail, Result};
use std::env;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En = 0,
    Zh = 1,
}

static CURRENT_LANG: AtomicU8 = AtomicU8::new(Lang::En as u8);

pub fn current_lang() -> Lang {
    match CURRENT_LANG.load(Ordering::Relaxed) {
        1 => Lang::Zh,
        _ => Lang::En,
    }
}

pub fn set_lang(lang: Lang) {
    CURRENT_LANG.store(lang as u8, Ordering::Relaxed);
}

pub fn tr(en: &'static str, zh: &'static str) -> &'static str {
    match current_lang() {
        Lang::En => en,
        Lang::Zh => zh,
    }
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
