use super::*;

impl Config {
    /// Resolve config directory without panicking when OS config dir is unavailable.
    pub fn config_dir_checked() -> Result<PathBuf> {
        if let Ok(v) = env::var(get_env_name("config_dir")) {
            return Ok(PathBuf::from(v));
        }
        if let Ok(v) = env::var("XDG_CONFIG_HOME") {
            return Ok(PathBuf::from(v).join(env!("CARGO_PKG_NAME")));
        }
        let dir = dirs::config_dir().ok_or_else(|| {
            anyhow!("Unable to determine user config directory; set AICHAT_LG_CONFIG_DIR or XDG_CONFIG_HOME")
        })?;
        Ok(dir.join(env!("CARGO_PKG_NAME")))
    }

    pub fn config_dir() -> PathBuf {
        Self::config_dir_checked().unwrap_or_else(|err| {
            warn!("{err}; falling back to temporary directory");
            env::temp_dir().join(env!("CARGO_PKG_NAME"))
        })
    }

    pub fn local_path(name: &str) -> PathBuf {
        Self::config_dir().join(name)
    }

    pub fn config_file() -> PathBuf {
        match env::var(get_env_name("config_file")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(CONFIG_FILE_NAME),
        }
    }

    pub fn roles_dir() -> PathBuf {
        match env::var(get_env_name("roles_dir")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(ROLES_DIR_NAME),
        }
    }

    pub fn role_file(name: &str) -> PathBuf {
        Self::role_file_safe(name).unwrap_or_else(|_| Self::roles_dir().join(format!("{name}.md")))
    }

    pub fn role_file_safe(name: &str) -> Result<PathBuf> {
        safe_join_named_file(&Self::roles_dir(), name, ".md", false)
    }

    pub fn macros_dir() -> PathBuf {
        match env::var(get_env_name("macros_dir")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(MACROS_DIR_NAME),
        }
    }

    pub fn macro_file(name: &str) -> PathBuf {
        Self::macro_file_safe(name)
            .unwrap_or_else(|_| Self::macros_dir().join(format!("{name}.yaml")))
    }

    pub fn macro_file_safe(name: &str) -> Result<PathBuf> {
        safe_join_named_file(&Self::macros_dir(), name, ".yaml", false)
    }

    pub fn presets_dir() -> PathBuf {
        match env::var(get_env_name("presets_dir")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(PRESETS_DIR_NAME),
        }
    }

    pub fn preset_file(name: &str) -> PathBuf {
        safe_join_named_file(&Self::presets_dir(), name, ".yaml", false)
            .unwrap_or_else(|_| Self::presets_dir().join(format!("{name}.yaml")))
    }

    pub fn env_file() -> PathBuf {
        match env::var(get_env_name("env_file")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(ENV_FILE_NAME),
        }
    }

    pub fn messages_file(&self) -> PathBuf {
        match &self.agent {
            None => match env::var(get_env_name("messages_file")) {
                Ok(value) => PathBuf::from(value),
                Err(_) => Self::local_path(MESSAGES_FILE_NAME),
            },
            Some(agent) => Self::agent_data_dir(agent.name()).join(MESSAGES_FILE_NAME),
        }
    }

    pub fn sessions_dir(&self) -> PathBuf {
        match &self.agent {
            None => match env::var(get_env_name("sessions_dir")) {
                Ok(value) => PathBuf::from(value),
                Err(_) => Self::local_path(SESSIONS_DIR_NAME),
            },
            Some(agent) => Self::agent_data_dir(agent.name()).join(SESSIONS_DIR_NAME),
        }
    }

    pub fn rags_dir() -> PathBuf {
        match env::var(get_env_name("rags_dir")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(RAGS_DIR_NAME),
        }
    }

    pub fn functions_dir() -> PathBuf {
        match env::var(get_env_name("functions_dir")) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::local_path(FUNCTIONS_DIR_NAME),
        }
    }

    pub fn functions_file() -> PathBuf {
        Self::functions_dir().join(FUNCTIONS_FILE_NAME)
    }

    pub fn functions_tools_dir() -> PathBuf {
        Self::functions_dir().join(FUNCTIONS_TOOLS_DIR_NAME)
    }

    pub fn tool_declaration_file(name: &str) -> PathBuf {
        safe_join_named_file(&Self::functions_tools_dir(), name, ".json", false)
            .unwrap_or_else(|_| Self::functions_tools_dir().join(format!("{name}.json")))
    }

    pub fn functions_bin_dir() -> PathBuf {
        Self::functions_dir().join(FUNCTIONS_BIN_DIR_NAME)
    }

    pub fn session_file(&self, name: &str) -> PathBuf {
        self.session_file_safe(name)
            .unwrap_or_else(|_| match name.split_once('/') {
                Some((dir, name)) => self.sessions_dir().join(dir).join(format!("{name}.yaml")),
                None => self.sessions_dir().join(format!("{name}.yaml")),
            })
    }

    pub fn session_file_safe(&self, name: &str) -> Result<PathBuf> {
        safe_join_named_file(&self.sessions_dir(), name, ".yaml", true)
    }

    pub fn rag_file_safe(&self, name: &str) -> Result<PathBuf> {
        match &self.agent {
            Some(agent) => {
                safe_join_named_file(&Self::agent_data_dir(agent.name()), name, ".yaml", false)
            }
            None => safe_join_named_file(&Self::rags_dir(), name, ".yaml", false),
        }
    }

    pub fn agents_data_dir() -> PathBuf {
        Self::local_path(AGENTS_DIR_NAME)
    }

    pub fn agent_data_dir(name: &str) -> PathBuf {
        match env::var(format!("{}_DATA_DIR", normalize_env_name(name))) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::agents_data_dir().join(name),
        }
    }

    pub fn agent_config_file(name: &str) -> PathBuf {
        match env::var(format!("{}_CONFIG_FILE", normalize_env_name(name))) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::agent_data_dir(name).join(CONFIG_FILE_NAME),
        }
    }

    pub fn agent_rag_file(agent_name: &str, rag_name: &str) -> PathBuf {
        safe_join_named_file(&Self::agent_data_dir(agent_name), rag_name, ".yaml", false)
            .unwrap_or_else(|_| Self::agent_data_dir(agent_name).join(format!("{rag_name}.yaml")))
    }

    pub fn agents_functions_dir() -> PathBuf {
        Self::functions_dir().join(AGENTS_DIR_NAME)
    }

    pub fn agent_functions_dir(name: &str) -> PathBuf {
        match env::var(format!("{}_FUNCTIONS_DIR", normalize_env_name(name))) {
            Ok(value) => PathBuf::from(value),
            Err(_) => Self::agents_functions_dir().join(name),
        }
    }

    pub fn models_override_file() -> PathBuf {
        Self::local_path("models-override.yaml")
    }
}

/// Parse a single `.env` line, supporting optional `export ` prefix, single/double quotes,
/// and inline `#` comments on unquoted values.
pub fn parse_env_line(raw_line: &str) -> Option<(String, String)> {
    let mut line = raw_line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    if let Some(rest) = line.strip_prefix("export ") {
        line = rest.trim_start();
    } else if let Some(rest) = line.strip_prefix("export\t") {
        line = rest.trim_start();
    }
    let (key, val_raw) = line.split_once('=')?;
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    let val_trimmed = val_raw.trim();
    let value = if val_trimmed.len() >= 2
        && ((val_trimmed.starts_with('"') && val_trimmed.ends_with('"'))
            || (val_trimmed.starts_with('\'') && val_trimmed.ends_with('\'')))
    {
        let inner = &val_trimmed[1..val_trimmed.len() - 1];
        if val_trimmed.starts_with('"') {
            inner
                .replace("\\n", "\n")
                .replace("\\r", "\r")
                .replace("\\t", "\t")
                .replace("\\\"", "\"")
                .replace("\\\\", "\\")
        } else {
            inner.to_string()
        }
    } else {
        // Strip inline `# comment` only when preceded by whitespace
        let mut end = val_trimmed.len();
        let bytes = val_trimmed.as_bytes();
        for i in 1..bytes.len() {
            if bytes[i] == b'#' && bytes[i - 1].is_ascii_whitespace() {
                end = i;
                break;
            }
        }
        val_trimmed[..end].trim_end().to_string()
    };
    Some((key.to_string(), value))
}

/// Load `.env` file without overriding variables already present in the process environment.
pub fn load_env_file() -> Result<()> {
    let env_file_path = Config::env_file();
    let contents = match read_to_string(&env_file_path) {
        Ok(v) => v,
        Err(_) => return Ok(()),
    };
    debug!("Use env file '{}'", env_file_path.display());
    for line in contents.lines() {
        if let Some((key, value)) = parse_env_line(line) {
            if env::var_os(&key).is_none() {
                env::set_var(key, value);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_env_line_variants() {
        assert_eq!(parse_env_line("# comment"), None);
        assert_eq!(parse_env_line("   "), None);
        assert_eq!(
            parse_env_line("FOO=bar"),
            Some(("FOO".into(), "bar".into()))
        );
        assert_eq!(
            parse_env_line("export API_KEY=\"secret value\""),
            Some(("API_KEY".into(), "secret value".into()))
        );
        assert_eq!(
            parse_env_line("export TOKEN='raw\\nvalue'"),
            Some(("TOKEN".into(), "raw\\nvalue".into()))
        );
        assert_eq!(
            parse_env_line("URL=https://example.com/a#frag # trailing comment"),
            Some(("URL".into(), "https://example.com/a#frag".into()))
        );
        assert_eq!(
            parse_env_line("MULTILINE=\"line1\\nline2\""),
            Some(("MULTILINE".into(), "line1\nline2".into()))
        );
    }

    #[test]
    fn test_safe_join_named_file_rejects_traversal() {
        let base = PathBuf::from("/tmp/aichat_test_base");
        assert!(safe_join_named_file(&base, "valid_name", ".yaml", false).is_ok());
        assert!(safe_join_named_file(&base, "../escape", ".yaml", false).is_err());
        assert!(safe_join_named_file(&base, "a/b", ".yaml", false).is_err());
        assert!(safe_join_named_file(&base, "_/auto_session", ".yaml", true).is_ok());
        assert!(safe_join_named_file(&base, "_/../escape", ".yaml", true).is_err());
        assert!(safe_join_named_file(&base, "a\\b", ".yaml", true).is_err());
        assert!(safe_join_named_file(&base, "/abs/path", ".yaml", true).is_err());
    }
}
