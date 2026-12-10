use super::yaml_edit::{self, YamlValue};
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigGroup {
    Llm,
    Behavior,
    Appearance,
    Prelude,
    Session,
    Rag,
    Tools,
    Misc,
}

impl ConfigGroup {
    pub const ALL: [ConfigGroup; 8] = [
        ConfigGroup::Llm,
        ConfigGroup::Behavior,
        ConfigGroup::Appearance,
        ConfigGroup::Prelude,
        ConfigGroup::Session,
        ConfigGroup::Rag,
        ConfigGroup::Tools,
        ConfigGroup::Misc,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ConfigGroup::Llm => "llm",
            ConfigGroup::Behavior => "behavior",
            ConfigGroup::Appearance => "appearance",
            ConfigGroup::Prelude => "prelude",
            ConfigGroup::Session => "session",
            ConfigGroup::Rag => "rag",
            ConfigGroup::Tools => "tools",
            ConfigGroup::Misc => "misc",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ConfigGroup::Llm => tr("LLM Parameters", "LLM 默认参数"),
            ConfigGroup::Behavior => tr("Behavior & Editing", "基础行为与编辑"),
            ConfigGroup::Appearance => tr("Appearance & Prompts", "外观与提示符"),
            ConfigGroup::Prelude => tr("Startup Preludes", "启动预设 (Prelude)"),
            ConfigGroup::Session => tr("Session & Compression", "会话策略与压缩"),
            ConfigGroup::Rag => tr("RAG Knowledge Base", "RAG 知识库"),
            ConfigGroup::Tools => tr("Tools & Document Loaders", "工具与文档加载器"),
            ConfigGroup::Misc => tr("Server & Misc", "服务与杂项"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConfigValueKind {
    Model(ModelType),
    Float,
    Usize,
    Bool,
    OptionBool,
    Enum(&'static [&'static str]),
    Wrap,
    Prelude,
    String,
    Multiline,
    Map,
}

#[derive(Debug, Clone, Copy)]
pub struct ConfigSpec {
    pub key: &'static str,
    pub group: ConfigGroup,
    pub kind: ConfigValueKind,
    pub nullable: bool,
    pub desc_en: &'static str,
    pub desc_zh: &'static str,
    pub runtime_supported: bool,
    pub rebuild_editor: bool,
}

impl ConfigSpec {
    pub fn desc(&self) -> &'static str {
        tr(self.desc_en, self.desc_zh)
    }

    pub fn env_name(&self) -> String {
        get_env_name(self.key)
    }
}

pub const CONFIG_SPECS: &[ConfigSpec] = &[
    // ---- LLM ----
    ConfigSpec {
        key: "model",
        group: ConfigGroup::Llm,
        kind: ConfigValueKind::Model(ModelType::Chat),
        nullable: false,
        desc_en: "Default chat LLM model",
        desc_zh: "默认对话模型",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "temperature",
        group: ConfigGroup::Llm,
        kind: ConfigValueKind::Float,
        nullable: true,
        desc_en: "Default sampling temperature (e.g. 0.0 - 2.0)",
        desc_zh: "默认采样温度（如 0.0 - 2.0）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "top_p",
        group: ConfigGroup::Llm,
        kind: ConfigValueKind::Float,
        nullable: true,
        desc_en: "Default nucleus sampling top_p (0.0 - 1.0)",
        desc_zh: "默认核采样 top_p 参数（0.0 - 1.0）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    // ---- Behavior ----
    ConfigSpec {
        key: "stream",
        group: ConfigGroup::Behavior,
        kind: ConfigValueKind::Bool,
        nullable: false,
        desc_en: "Use streaming API responses",
        desc_zh: "启用流式输出",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "save",
        group: ConfigGroup::Behavior,
        kind: ConfigValueKind::Bool,
        nullable: false,
        desc_en: "Persist chat messages to messages.md",
        desc_zh: "将对话消息持久化到 messages.md",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "dry_run",
        group: ConfigGroup::Behavior,
        kind: ConfigValueKind::Bool,
        nullable: false,
        desc_en: "Echo request messages without calling API",
        desc_zh: "仅预览请求消息而不调用 API",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "keybindings",
        group: ConfigGroup::Behavior,
        kind: ConfigValueKind::Enum(&["emacs", "vi"]),
        nullable: false,
        desc_en: "REPL line editor keybinding style (emacs, vi)",
        desc_zh: "REPL 行编辑快捷键风格（emacs、vi）",
        runtime_supported: true,
        rebuild_editor: true,
    },
    ConfigSpec {
        key: "editor",
        group: ConfigGroup::Behavior,
        kind: ConfigValueKind::String,
        nullable: true,
        desc_en: "External editor command (e.g. vim, code -w, nano)",
        desc_zh: "外部编辑器命令（如 vim、code -w、nano）",
        runtime_supported: true,
        rebuild_editor: true,
    },
    ConfigSpec {
        key: "wrap",
        group: ConfigGroup::Behavior,
        kind: ConfigValueKind::Wrap,
        nullable: true,
        desc_en: "Text wrapping mode (no, auto, or column width)",
        desc_zh: "文本自动换行模式（no、auto 或最大列宽数字）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "wrap_code",
        group: ConfigGroup::Behavior,
        kind: ConfigValueKind::Bool,
        nullable: false,
        desc_en: "Wrap long lines inside code blocks",
        desc_zh: "对代码块中的长行自动换行",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "save_shell_history",
        group: ConfigGroup::Behavior,
        kind: ConfigValueKind::Bool,
        nullable: false,
        desc_en: "Save executed -e shell commands to shell history",
        desc_zh: "将 -e 执行的命令写入 Shell 历史记录",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "multi_level_completion",
        group: ConfigGroup::Behavior,
        kind: ConfigValueKind::Bool,
        nullable: false,
        desc_en: "Enable multi-level Tab completion for nested CLI subcommands (default: true)",
        desc_zh: "开启命令行多级参数 Tab 自动补全（默认开启）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "completion_picker",
        group: ConfigGroup::Behavior,
        kind: ConfigValueKind::Enum(&["auto", "always", "never"]),
        nullable: false,
        desc_en: "When Tab completion opens the fuzzy picker (auto, always, never)",
        desc_zh: "Tab 补全唤起模糊选择器策略（auto 智能路由、always 总是、never 仅行内）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    // ---- Appearance ----
    ConfigSpec {
        key: "language",
        group: ConfigGroup::Appearance,
        kind: ConfigValueKind::Enum(&["en", "zh", "auto"]),
        nullable: true,
        desc_en: "UI display language (en, zh, auto)",
        desc_zh: "界面显示语言（en、zh、auto）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "highlight",
        group: ConfigGroup::Appearance,
        kind: ConfigValueKind::Bool,
        nullable: false,
        desc_en: "Enable Markdown and code syntax highlighting",
        desc_zh: "启用 Markdown 与代码语法高亮",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "theme",
        group: ConfigGroup::Appearance,
        kind: ConfigValueKind::Enum(&["dark", "light", "auto"]),
        nullable: true,
        desc_en: "Color theme (dark, light, or auto/null)",
        desc_zh: "终端配色主题（dark、light 或 auto/null 自动检测）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "left_prompt",
        group: ConfigGroup::Appearance,
        kind: ConfigValueKind::String,
        nullable: true,
        desc_en: "Custom REPL left prompt template",
        desc_zh: "自定义 REPL 左侧提示符模板",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "right_prompt",
        group: ConfigGroup::Appearance,
        kind: ConfigValueKind::String,
        nullable: true,
        desc_en: "Custom REPL right prompt template",
        desc_zh: "自定义 REPL 右侧提示符模板",
        runtime_supported: true,
        rebuild_editor: false,
    },
    // ---- Prelude ----
    ConfigSpec {
        key: "repl_prelude",
        group: ConfigGroup::Prelude,
        kind: ConfigValueKind::Prelude,
        nullable: true,
        desc_en: "Default role/session on REPL start (role:<r>, session:<s>, <s>:<r>)",
        desc_zh: "REPL 启动默认角色/会话（role:<名>、session:<名>、<会话>:<角色>）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "cmd_prelude",
        group: ConfigGroup::Prelude,
        kind: ConfigValueKind::Prelude,
        nullable: true,
        desc_en: "Default role/session on CMD start (role:<r>, session:<s>, <s>:<r>)",
        desc_zh: "单次命令行模式默认角色/会话（role:<名>、session:<名>、<会话>:<角色>）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "agent_prelude",
        group: ConfigGroup::Prelude,
        kind: ConfigValueKind::String,
        nullable: true,
        desc_en: "Default session when starting an agent (e.g. temp, default)",
        desc_zh: "启动智能体时的默认会话名（如 temp、default）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    // ---- Session ----
    ConfigSpec {
        key: "save_session",
        group: ConfigGroup::Session,
        kind: ConfigValueKind::OptionBool,
        nullable: true,
        desc_en: "Session auto-save policy (true=auto, false=no, null=ask)",
        desc_zh: "会话保存策略（true=自动保存，false=不保存，null=退出询问）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "compress_threshold",
        group: ConfigGroup::Session,
        kind: ConfigValueKind::Usize,
        nullable: false,
        desc_en: "Token count threshold to trigger session compression (0 to disable)",
        desc_zh: "触发会话自动压缩的 Token 阈值（设为 0 可关闭）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "summarize_prompt",
        group: ConfigGroup::Session,
        kind: ConfigValueKind::String,
        nullable: true,
        desc_en: "Prompt used to summarize chat history during compression",
        desc_zh: "压缩会话时用于生成摘要的提示词",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "summary_prompt",
        group: ConfigGroup::Session,
        kind: ConfigValueKind::String,
        nullable: true,
        desc_en: "Prefix prompt prepended to the compressed session summary",
        desc_zh: "注入压缩摘要时附加在前面的引导提示词",
        runtime_supported: true,
        rebuild_editor: false,
    },
    // ---- RAG ----
    ConfigSpec {
        key: "rag_embedding_model",
        group: ConfigGroup::Rag,
        kind: ConfigValueKind::Model(ModelType::Embedding),
        nullable: true,
        desc_en: "Default embedding model for RAG",
        desc_zh: "RAG 默认向量嵌入 (Embedding) 模型",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "rag_reranker_model",
        group: ConfigGroup::Rag,
        kind: ConfigValueKind::Model(ModelType::Reranker),
        nullable: true,
        desc_en: "Default reranker model for RAG",
        desc_zh: "RAG 默认重排序 (Reranker) 模型",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "rag_top_k",
        group: ConfigGroup::Rag,
        kind: ConfigValueKind::Usize,
        nullable: false,
        desc_en: "Number of chunks retrieved per RAG query",
        desc_zh: "RAG 每次检索返回的文档块数量 (top_k)",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "rag_min_score",
        group: ConfigGroup::Rag,
        kind: ConfigValueKind::Float,
        nullable: false,
        desc_en: "Minimum similarity/BM25 score threshold for RAG hits (default: 0.0)",
        desc_zh: "RAG 检索最低相似度/得分过滤阈值（默认 0.0）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "rag_chunk_size",
        group: ConfigGroup::Rag,
        kind: ConfigValueKind::Usize,
        nullable: true,
        desc_en: "Chunk size in characters for RAG document splitting",
        desc_zh: "RAG 文档分块大小（字符数）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "rag_chunk_overlap",
        group: ConfigGroup::Rag,
        kind: ConfigValueKind::Usize,
        nullable: true,
        desc_en: "Chunk overlap in characters for RAG document splitting",
        desc_zh: "RAG 文档分块重叠大小（字符数）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "rag_template",
        group: ConfigGroup::Rag,
        kind: ConfigValueKind::Multiline,
        nullable: true,
        desc_en: "RAG prompt template containing __CONTEXT__ and __INPUT__",
        desc_zh: "RAG 提示词模板（需包含 __CONTEXT__ 与 __INPUT__）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    // ---- Tools & Loaders ----
    ConfigSpec {
        key: "function_calling",
        group: ConfigGroup::Tools,
        kind: ConfigValueKind::Bool,
        nullable: false,
        desc_en: "Enable or disable function calling globally",
        desc_zh: "全局启用或禁用函数调用 (Function Calling)",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "use_tools",
        group: ConfigGroup::Tools,
        kind: ConfigValueKind::String,
        nullable: true,
        desc_en: "Default enabled tools or aliases (e.g. fs,web_search or all)",
        desc_zh: "默认启用的工具或工具组别名（如 fs,web_search 或 all）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "max_tool_rounds",
        group: ConfigGroup::Tools,
        kind: ConfigValueKind::Usize,
        nullable: false,
        desc_en: "Maximum tool-calling recursion rounds per turn (0 = unlimited, default: 8)",
        desc_zh: "单轮对话最大工具调用递归次数（0 表示不限，默认 8）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "tool_timeout",
        group: ConfigGroup::Tools,
        kind: ConfigValueKind::Usize,
        nullable: false,
        desc_en: "Per-tool execution timeout in seconds (0 = no timeout, default: 60)",
        desc_zh: "单个工具执行超时秒数（0 表示不超时，默认 60）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "tool_error_feedback",
        group: ConfigGroup::Tools,
        kind: ConfigValueKind::Bool,
        nullable: false,
        desc_en: "Feed tool errors back to the model for self-correction instead of aborting",
        desc_zh: "工具执行失败时将错误信息回灌模型自纠，而非中断对话",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "tool_fallback_stdout",
        group: ConfigGroup::Tools,
        kind: ConfigValueKind::Bool,
        nullable: false,
        desc_en: "Fallback to tool stdout when $LLM_OUTPUT file is empty or absent",
        desc_zh: "$LLM_OUTPUT 未写入时回退读取工具标准输出 (stdout)",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "tool_concurrency",
        group: ConfigGroup::Tools,
        kind: ConfigValueKind::Usize,
        nullable: false,
        desc_en: "Max concurrent tool calls per turn (default: 1 for safe side-effect ordering)",
        desc_zh: "模型单次返回多个工具调用时的最大并发数（默认 1，保证副作用顺序与输出不交错）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "mapping_tools",
        group: ConfigGroup::Tools,
        kind: ConfigValueKind::Map,
        nullable: false,
        desc_en: "Tool alias mappings (alias -> comma-separated tool names)",
        desc_zh: "工具组别名映射（别名 -> 逗号分隔的工具名）",
        runtime_supported: false,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "document_loaders",
        group: ConfigGroup::Tools,
        kind: ConfigValueKind::Map,
        nullable: false,
        desc_en: "Custom file format loaders (ext -> shell command using $1/$2)",
        desc_zh: "自定义文档加载器（扩展名 -> 使用 $1/$2 的命令）",
        runtime_supported: false,
        rebuild_editor: false,
    },
    // ---- Misc ----
    ConfigSpec {
        key: "serve_addr",
        group: ConfigGroup::Misc,
        kind: ConfigValueKind::String,
        nullable: true,
        desc_en: "Default HTTP server listen address for --serve",
        desc_zh: "--serve 默认监听地址（如 127.0.0.1:8000）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "user_agent",
        group: ConfigGroup::Misc,
        kind: ConfigValueKind::String,
        nullable: true,
        desc_en: "Custom HTTP User-Agent header (use 'auto' for aichat-lg/<version>)",
        desc_zh: "自定义 HTTP User-Agent（填 auto 表示 aichat-lg/<版本>）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "sync_models_url",
        group: ConfigGroup::Misc,
        kind: ConfigValueKind::String,
        nullable: true,
        desc_en: "Remote models.yaml URL for --sync-models",
        desc_zh: "--sync-models 拉取远端 models.yaml 的 URL",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "retry_limit",
        group: ConfigGroup::Misc,
        kind: ConfigValueKind::Usize,
        nullable: false,
        desc_en: "Transient API error retry count (429/5xx, default: 2)",
        desc_zh: "瞬态网络/限流错误 (429/5xx) 自动重试次数（默认 2）",
        runtime_supported: true,
        rebuild_editor: false,
    },
    ConfigSpec {
        key: "show_usage",
        group: ConfigGroup::Misc,
        kind: ConfigValueKind::Bool,
        nullable: false,
        desc_en: "Display token usage and generation speed (tok/s) after each reply",
        desc_zh: "每轮回复后显示 Token 用量与生成速率 (tok/s)",
        runtime_supported: true,
        rebuild_editor: false,
    },
];

pub fn find_config_spec(key: &str) -> Option<&'static ConfigSpec> {
    CONFIG_SPECS.iter().find(|s| s.key == key)
}

fn parse_strict_bool(value: &str) -> Result<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => bail!(
            "{} '{value}' ({})",
            tr("Invalid boolean value", "无效的布尔值"),
            tr("expected true or false", "应为 true 或 false")
        ),
    }
}

fn is_null_str(value: &str) -> bool {
    matches!(value.trim().to_ascii_lowercase().as_str(), "null" | "~")
}

impl Config {
    pub fn get_setting_display(&self, key: &str) -> Option<String> {
        let role = self.extract_role();
        let (rag_reranker_model, rag_top_k) = match &self.rag {
            Some(rag) => rag.get_config(),
            None => (self.rag_reranker_model.clone(), self.rag_top_k),
        };
        let val = match key {
            "model" => role.model().id(),
            "temperature" => format_option_value(&role.temperature()),
            "top_p" => format_option_value(&role.top_p()),
            "max_output_tokens" => role
                .model()
                .max_tokens_param()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".into()),
            "dry_run" => self.dry_run.to_string(),
            "stream" => self.stream.to_string(),
            "save" => self.save.to_string(),
            "keybindings" => self.keybindings.clone(),
            "editor" => format_option_value(&self.editor),
            "wrap" => self.wrap.clone().unwrap_or_else(|| "no".into()),
            "wrap_code" => self.wrap_code.to_string(),
            "save_shell_history" => self.save_shell_history.to_string(),
            "language" => format_option_value(&self.language),
            "highlight" => self.highlight.to_string(),
            "theme" => format_option_value(&self.theme),
            "left_prompt" => format_option_value(&self.left_prompt),
            "right_prompt" => format_option_value(&self.right_prompt),
            "repl_prelude" => format_option_value(&self.repl_prelude),
            "cmd_prelude" => format_option_value(&self.cmd_prelude),
            "agent_prelude" => format_option_value(&self.agent_prelude),
            "save_session" => {
                let v = self
                    .session
                    .as_ref()
                    .map(|s| s.save_session())
                    .unwrap_or(self.save_session);
                format_option_value(&v)
            }
            "compress_threshold" => self.compress_threshold.to_string(),
            "summarize_prompt" => format_option_value(&self.summarize_prompt),
            "summary_prompt" => format_option_value(&self.summary_prompt),
            "rag_embedding_model" => format_option_value(&self.rag_embedding_model),
            "rag_reranker_model" => format_option_value(&rag_reranker_model),
            "rag_top_k" => rag_top_k.to_string(),
            "rag_min_score" => self.rag_min_score.to_string(),
            "rag_chunk_size" => format_option_value(&self.rag_chunk_size),
            "rag_chunk_overlap" => format_option_value(&self.rag_chunk_overlap),
            "rag_template" => match &self.rag_template {
                Some(t) => {
                    let single: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
                    let preview: String = single.chars().take(48).collect();
                    if single.chars().count() > 48 {
                        format!("{preview}...")
                    } else {
                        preview
                    }
                }
                None => "null (default)".into(),
            },
            "function_calling" => self.function_calling.to_string(),
            "use_tools" => format_option_value(&role.use_tools()),
            "max_tool_rounds" => self.max_tool_rounds.to_string(),
            "tool_timeout" => self.tool_timeout.to_string(),
            "tool_error_feedback" => self.tool_error_feedback.to_string(),
            "tool_fallback_stdout" => self.tool_fallback_stdout.to_string(),
            "tool_concurrency" => self.tool_concurrency.to_string(),
            "mapping_tools" => {
                if self.mapping_tools.is_empty() {
                    "{}".into()
                } else {
                    format!("{} {}", self.mapping_tools.len(), tr("entry(s)", "项"))
                }
            }
            "document_loaders" => {
                if self.document_loaders.is_empty() {
                    "{}".into()
                } else {
                    format!("{} {}", self.document_loaders.len(), tr("entry(s)", "项"))
                }
            }
            "serve_addr" => self
                .serve_addr
                .clone()
                .unwrap_or_else(|| format!("{SERVE_ADDR} (default)")),
            "user_agent" => format_option_value(&self.user_agent),
            "sync_models_url" => self
                .sync_models_url
                .clone()
                .unwrap_or_else(|| format!("{SYNC_MODELS_URL} (default)")),
            "multi_level_completion" => self.multi_level_completion.to_string(),
            "completion_picker" => self.completion_picker.clone(),
            "retry_limit" => self.retry_limit.to_string(),
            "show_usage" => self.show_usage.to_string(),
            _ => return None,
        };
        Some(val)
    }

    pub fn get_setting_raw_value(&self, key: &str) -> Option<String> {
        let val = match key {
            "model" => self.model_id.clone(),
            "temperature" => format_option_value(&self.temperature),
            "top_p" => format_option_value(&self.top_p),
            "dry_run" => self.dry_run.to_string(),
            "stream" => self.stream.to_string(),
            "save" => self.save.to_string(),
            "keybindings" => self.keybindings.clone(),
            "editor" => format_option_value(&self.editor),
            "wrap" => self.wrap.clone().unwrap_or_else(|| "no".into()),
            "wrap_code" => self.wrap_code.to_string(),
            "save_shell_history" => self.save_shell_history.to_string(),
            "multi_level_completion" => self.multi_level_completion.to_string(),
            "completion_picker" => self.completion_picker.clone(),
            "language" => format_option_value(&self.language),
            "highlight" => self.highlight.to_string(),
            "theme" => format_option_value(&self.theme),
            "left_prompt" => format_option_value(&self.left_prompt),
            "right_prompt" => format_option_value(&self.right_prompt),
            "repl_prelude" => format_option_value(&self.repl_prelude),
            "cmd_prelude" => format_option_value(&self.cmd_prelude),
            "agent_prelude" => format_option_value(&self.agent_prelude),
            "save_session" => format_option_value(&self.save_session),
            "compress_threshold" => self.compress_threshold.to_string(),
            "summarize_prompt" => format_option_value(&self.summarize_prompt),
            "summary_prompt" => format_option_value(&self.summary_prompt),
            "rag_embedding_model" => format_option_value(&self.rag_embedding_model),
            "rag_reranker_model" => format_option_value(&self.rag_reranker_model),
            "rag_top_k" => self.rag_top_k.to_string(),
            "rag_min_score" => self.rag_min_score.to_string(),
            "rag_chunk_size" => format_option_value(&self.rag_chunk_size),
            "rag_chunk_overlap" => format_option_value(&self.rag_chunk_overlap),
            "rag_template" => format_option_value(&self.rag_template),
            "function_calling" => self.function_calling.to_string(),
            "use_tools" => format_option_value(&self.use_tools),
            "max_tool_rounds" => self.max_tool_rounds.to_string(),
            "tool_timeout" => self.tool_timeout.to_string(),
            "tool_error_feedback" => self.tool_error_feedback.to_string(),
            "tool_fallback_stdout" => self.tool_fallback_stdout.to_string(),
            "tool_concurrency" => self.tool_concurrency.to_string(),
            "serve_addr" => format_option_value(&self.serve_addr),
            "user_agent" => format_option_value(&self.user_agent),
            "sync_models_url" => format_option_value(&self.sync_models_url),
            "retry_limit" => self.retry_limit.to_string(),
            "show_usage" => self.show_usage.to_string(),
            _ => return None,
        };
        Some(val)
    }

    pub fn config_command(config: &GlobalConfig, args: &[String]) -> Result<()> {
        if args.is_empty() {
            return Self::interactive_config_center(config);
        }

        let sub = args[0].as_str();
        match sub {
            "help" | "?" => {
                let target = args.get(1).map(|s| s.as_str());
                guide::print_config_help(&config.read(), target)
            }
            "preset" | "presets" => {
                let target = args.get(1).map(|s| s.as_str());
                guide::apply_config_preset(config, target)
            }
            "save-preset" => {
                let name = args.get(1).map(|s| s.as_str());
                let desc = if args.len() > 2 {
                    Some(args[2..].join(" "))
                } else {
                    None
                };
                guide::save_current_as_preset(config, name, desc.as_deref())
            }
            "delete-preset" => {
                let target = args.get(1).map(|s| s.as_str());
                guide::delete_config_preset(target)
            }
            "list" | "ls" => {
                let group_filter = args.get(1).map(|s| s.to_ascii_lowercase());
                let cfg = config.read();
                for group in ConfigGroup::ALL {
                    if let Some(ref filter) = group_filter {
                        if group.id() != filter {
                            continue;
                        }
                    }
                    println!("\n[{} - {}]", group.id(), group.label());
                    for spec in CONFIG_SPECS.iter().filter(|s| s.group == group) {
                        let val = cfg
                            .get_setting_display(spec.key)
                            .unwrap_or_else(|| "null".into());
                        let env_tag = if env::var(spec.env_name()).is_ok() {
                            format!(" [env: {}]", spec.env_name())
                        } else {
                            String::new()
                        };
                        println!("  {:<24} = {}{}", spec.key, val, env_tag);
                    }
                }
                Ok(())
            }
            "get" => {
                let Some(key) = args.get(1) else {
                    bail!(
                        "{}",
                        tr(
                            "Usage: aichat-lg --config get <key>",
                            "用法：aichat-lg --config get <配置键>"
                        )
                    );
                };
                Self::print_single_setting(&config.read(), key)
            }
            "set" => {
                if args.len() < 3 {
                    bail!(
                        "{}",
                        tr(
                            "Usage: aichat-lg --config set <key> <value> (or: set <map_key> <entry_key> <value>)",
                            "用法：aichat-lg --config set <配置键> <值>（Map 项支持：set <map键> <子键> <值>）"
                        )
                    );
                }
                let key = &args[1];
                if let Some((map_key, entry_key)) = key.split_once('.') {
                    let val = args[2..].join(" ");
                    return Self::persist_map_entry(config, map_key, entry_key, &val);
                }
                if let Some(spec) = find_config_spec(key) {
                    if spec.kind == ConfigValueKind::Map {
                        if args.len() < 4 {
                            bail!(
                                "{}",
                                tr(
                                    "Usage: aichat-lg --config set <mapping_tools|document_loaders> <entry_key> <value>",
                                    "用法：aichat-lg --config set <mapping_tools|document_loaders> <子键> <值>"
                                )
                            );
                        }
                        let entry_key = &args[2];
                        let val = args[3..].join(" ");
                        return Self::persist_map_entry(config, key, entry_key, &val);
                    }
                }
                let val = args[2..].join(" ");
                let _ = Self::apply_and_persist_setting(config, key, &val, true)?;
                Ok(())
            }
            "unset" | "reset" => {
                let Some(key) = args.get(1) else {
                    bail!(
                        "{}",
                        tr(
                            "Usage: aichat-lg --config unset <key> [entry_key]",
                            "用法：aichat-lg --config unset <配置键> [子键]"
                        )
                    );
                };
                if let Some((map_key, entry_key)) = key.split_once('.') {
                    return Self::remove_map_entry(config, map_key, entry_key);
                }
                if let Some(spec) = find_config_spec(key) {
                    if spec.kind == ConfigValueKind::Map {
                        let Some(entry_key) = args.get(2) else {
                            bail!(
                                "{}",
                                tr(
                                    "Specify an entry key to remove: aichat-lg --config unset <map_key> <entry_key>",
                                    "请指定要移除的条目键名：aichat-lg --config unset <map键> <子键>"
                                )
                            );
                        };
                        return Self::remove_map_entry(config, key, entry_key);
                    }
                    let default_val = default_reset_value_str(spec);
                    let _ = Self::apply_and_persist_setting(config, key, default_val, true)?;
                    return Ok(());
                }
                bail!("{} '{key}'", tr("Unknown config key", "未知的配置项"))
            }
            other => {
                // Shorthand: if user passes `<key>` -> get; if `<key> <value>` -> set
                if find_config_spec(other).is_some() || other.contains('.') {
                    if args.len() == 1 {
                        return Self::print_single_setting(&config.read(), other);
                    }
                    if let Some((map_key, entry_key)) = other.split_once('.') {
                        let val = args[1..].join(" ");
                        return Self::persist_map_entry(config, map_key, entry_key, &val);
                    }
                    let val = args[1..].join(" ");
                    let _ = Self::apply_and_persist_setting(config, other, &val, true)?;
                    return Ok(());
                }
                bail!(
                    "{} '{other}'. {}",
                    tr("Unknown --config action", "未知的 --config 子操作"),
                    tr(
                        "Use: help [group|key|all] | preset [name] | save-preset [name] | delete-preset [name] | list [group] | get <key> | set <key> <value> | unset <key>",
                        "支持：help [分组|键|all] | preset [方案名] | save-preset [方案名] | delete-preset [方案名] | list [分组] | get <键> | set <键> <值> | unset <键>"
                    )
                )
            }
        }
    }

    fn print_single_setting(&self, key: &str) -> Result<()> {
        if let Some((map_key, entry_key)) = key.split_once('.') {
            match map_key {
                "mapping_tools" => match self.mapping_tools.get(entry_key) {
                    Some(v) => println!("{v}"),
                    None => bail!(
                        "{} '{entry_key}'",
                        tr(
                            "Entry not found in mapping_tools:",
                            "mapping_tools 中未找到项："
                        )
                    ),
                },
                "document_loaders" => match self.document_loaders.get(entry_key) {
                    Some(v) => println!("{v}"),
                    None => bail!(
                        "{} '{entry_key}'",
                        tr(
                            "Entry not found in document_loaders:",
                            "document_loaders 中未找到项："
                        )
                    ),
                },
                _ => bail!("{} '{key}'", tr("Unknown config key", "未知的配置项")),
            }
            return Ok(());
        }

        match key {
            "mapping_tools" => {
                if self.mapping_tools.is_empty() {
                    println!("{{}}");
                } else {
                    for (k, v) in &self.mapping_tools {
                        println!("{k}: {v}");
                    }
                }
                return Ok(());
            }
            "document_loaders" => {
                if self.document_loaders.is_empty() {
                    println!("{{}}");
                } else {
                    let mut pairs: Vec<_> = self.document_loaders.iter().collect();
                    pairs.sort_by(|a, b| a.0.cmp(b.0));
                    for (k, v) in pairs {
                        println!("{k}: {v}");
                    }
                }
                return Ok(());
            }
            "rag_template" => {
                println!("{}", self.rag_template.as_deref().unwrap_or(RAG_TEMPLATE));
                return Ok(());
            }
            _ => {}
        }

        match self.get_setting_display(key) {
            Some(v) => {
                println!("{v}");
                Ok(())
            }
            None => bail!("{} '{key}'", tr("Unknown config key", "未知的配置项")),
        }
    }

    /// Unified handler for REPL `.set [--save|-s] <key> <value...>`
    /// Returns `Ok(true)` if the REPL editor needs to be rebuilt (e.g. keybindings/editor changed).
    pub fn set_runtime_or_save(config: &GlobalConfig, data: &str) -> Result<bool> {
        let trimmed = data.trim();
        let (persist, rest) = if let Some(r) = trimmed.strip_prefix("--save") {
            (true, r.trim_start())
        } else if let Some(r) = trimmed.strip_prefix("-s ") {
            (true, r.trim_start())
        } else {
            (false, trimmed)
        };

        let Some((key, value)) = rest.split_once(char::is_whitespace) else {
            bail!(
                "{}",
                tr(
                    "Usage: .set [--save] <key> <value>. Use 'null' to unset optional keys.",
                    "用法：.set [--save] <键> <值>。可选项填 null 可清除。"
                )
            );
        };
        let value = value.trim();
        if value.is_empty() {
            bail!(
                "{}",
                tr(
                    "Usage: .set [--save] <key> <value>",
                    "用法：.set [--save] <键> <值>"
                )
            );
        }

        if key == "max_output_tokens" {
            if persist {
                bail!(
                    "{}",
                    tr(
                        "`max_output_tokens` is a per-model setting. Use `aichat-lg --update-model` to persist it.",
                        "`max_output_tokens` 属于模型级属性，请使用 `aichat-lg --update-model` 持久化修改。"
                    )
                );
            }
            let parsed = parse_value(value)?;
            config.write().set_max_output_tokens(parsed);
            return Ok(false);
        }

        if let Some((map_key, entry_key)) = key.split_once('.') {
            if persist {
                Self::persist_map_entry(config, map_key, entry_key, value)?;
            } else {
                let mut cfg = config.write();
                match map_key {
                    "mapping_tools" => {
                        cfg.mapping_tools
                            .insert(entry_key.to_string(), value.to_string());
                    }
                    "document_loaders" => {
                        cfg.document_loaders
                            .insert(entry_key.to_string(), value.to_string());
                    }
                    _ => bail!("{} '{key}'", tr("Unknown key", "未知的配置键")),
                }
            }
            return Ok(false);
        }

        Self::apply_and_persist_setting(config, key, value, persist)
    }

    pub fn apply_and_persist_setting(
        config: &GlobalConfig,
        key: &str,
        raw_value: &str,
        persist: bool,
    ) -> Result<bool> {
        let Some(spec) = find_config_spec(key) else {
            bail!("{} '{key}'", tr("Unknown config key", "未知的配置键"));
        };
        if spec.kind == ConfigValueKind::Map {
            bail!(
                "{} '{key}'",
                tr(
                    "Use `<map_key>.<entry_key>` or `--config` interactive mode for map key",
                    "Map 类型配置请使用 `<键>.<子键>` 或运行 `--config` 交互模式编辑："
                )
            );
        }

        let yaml_val = validate_and_apply_runtime(config, spec, raw_value, persist)?;

        if persist {
            let config_path = Self::config_file();
            if !config_path.exists() {
                bail!(
                    "{} '{}'",
                    tr("Config file not found at", "未找到配置文件"),
                    config_path.display()
                );
            }
            let raw_content = read_to_string(&config_path)
                .with_context(|| format!("Failed to read '{}'", config_path.display()))?;
            let updated = yaml_edit::set_top_level_value(&raw_content, key, &yaml_val)?;
            yaml_edit::write_config_file(&config_path, &updated)?;
            println!(
                "✓ {} '{key}' = {}.",
                tr("Saved config", "已保存配置"),
                format_yaml_value_brief(&yaml_val)
            );
            warn_if_env_overrides(spec);
        }

        Ok(spec.rebuild_editor)
    }

    pub fn persist_map_entry(
        config: &GlobalConfig,
        map_key: &str,
        entry_key: &str,
        entry_val: &str,
    ) -> Result<()> {
        if map_key != "mapping_tools" && map_key != "document_loaders" {
            bail!(
                "{} '{map_key}'",
                tr("Not a map config key:", "不支持的 Map 配置项：")
            );
        }
        let entry_key = entry_key.trim();
        if entry_key.is_empty() {
            bail!("{}", tr("Entry key cannot be empty.", "条目键名不能为空。"));
        }

        let config_path = Self::config_file();
        if !config_path.exists() {
            bail!(
                "{} '{}'",
                tr("Config file not found at", "未找到配置文件"),
                config_path.display()
            );
        }
        let raw_content = read_to_string(&config_path)
            .with_context(|| format!("Failed to read '{}'", config_path.display()))?;
        let updated =
            yaml_edit::set_top_level_map_entry(&raw_content, map_key, entry_key, entry_val)?;
        yaml_edit::write_config_file(&config_path, &updated)?;

        {
            let mut cfg = config.write();
            if map_key == "mapping_tools" {
                cfg.mapping_tools
                    .insert(entry_key.to_string(), entry_val.to_string());
            } else {
                cfg.document_loaders
                    .insert(entry_key.to_string(), entry_val.to_string());
            }
        }

        println!(
            "✓ {} '{map_key}.{entry_key}' = '{entry_val}'.",
            tr("Saved", "已保存")
        );
        if let Some(spec) = find_config_spec(map_key) {
            warn_if_env_overrides(spec);
        }
        Ok(())
    }

    pub fn remove_map_entry(config: &GlobalConfig, map_key: &str, entry_key: &str) -> Result<()> {
        if map_key != "mapping_tools" && map_key != "document_loaders" {
            bail!(
                "{} '{map_key}'",
                tr("Not a map config key:", "不支持的 Map 配置项：")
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
        let raw_content = read_to_string(&config_path)
            .with_context(|| format!("Failed to read '{}'", config_path.display()))?;
        let (updated, removed) =
            yaml_edit::remove_top_level_map_entry(&raw_content, map_key, entry_key)?;
        if !removed {
            bail!(
                "{} '{map_key}.{entry_key}'",
                tr(
                    "Entry not found in config.yaml:",
                    "config.yaml 中未找到条目："
                )
            );
        }
        yaml_edit::write_config_file(&config_path, &updated)?;

        {
            let mut cfg = config.write();
            if map_key == "mapping_tools" {
                cfg.mapping_tools.shift_remove(entry_key);
            } else {
                cfg.document_loaders.remove(entry_key);
            }
        }

        println!("✓ {} '{map_key}.{entry_key}'.", tr("Removed", "已移除"));
        Ok(())
    }

    pub fn interactive_config_center(config: &GlobalConfig) -> Result<()> {
        if !*IS_STDOUT_TERMINAL {
            bail!(
                "{}",
                tr(
                    "Interactive configuration requires a terminal (TTY). Use `--config list|get|set|unset`.",
                    "交互式配置中心需要终端 (TTY)。非交互环境请使用 `--config list|get|set|unset`。"
                )
            );
        }

        loop {
            let search_all_label = tr(
                "🔍 Search all settings (fuzzy picker)",
                "🔍 模糊搜索全部配置项",
            )
            .to_string();
            let preset_label = tr(
                "✨ Apply a preset (built-in & custom)",
                "✨ 应用推荐配置方案（内置与自定义）",
            )
            .to_string();
            let save_preset_label = tr(
                "💾 Save current config as a preset",
                "💾 将当前配置保存为自定义预设",
            )
            .to_string();
            let delete_preset_label =
                tr("🗑️  Delete custom preset(s)", "🗑️  删除自定义预设方案").to_string();
            let help_label = tr(
                "📖 View config usage, effects & recommendations",
                "📖 查看配置用法、效果说明与推荐设置",
            )
            .to_string();
            let exit_label = tr("← Done / Exit", "← 完成并退出").to_string();

            let has_custom_presets = !guide::list_custom_presets().is_empty();
            let mut menu_items = vec![
                search_all_label.clone(),
                preset_label.clone(),
                save_preset_label.clone(),
            ];
            if has_custom_presets {
                menu_items.push(delete_preset_label.clone());
            }
            menu_items.push(help_label.clone());
            for group in ConfigGroup::ALL {
                let count = CONFIG_SPECS.iter().filter(|s| s.group == group).count();
                menu_items.push(format!("{} ({count})", group.label()));
            }
            menu_items.push(exit_label.clone());

            let choice = match Select::new(
                tr("Select a configuration category:", "选择要配置的分类："),
                menu_items,
            )
            .prompt()
            {
                Ok(v) => v,
                Err(inquire::InquireError::OperationCanceled)
                | Err(inquire::InquireError::OperationInterrupted) => break,
                Err(e) => return Err(e.into()),
            };

            if choice == exit_label {
                break;
            }

            if choice == search_all_label {
                if let Some(key) = Self::pick_config_key(&config.read())? {
                    if let Some(spec) = find_config_spec(&key) {
                        Self::edit_setting_interactively(config, spec)?;
                    }
                }
                continue;
            }

            if choice == preset_label {
                guide::apply_config_preset(config, None)?;
                continue;
            }

            if choice == save_preset_label {
                guide::save_current_as_preset(config, None, None)?;
                continue;
            }

            if choice == delete_preset_label {
                guide::delete_config_preset(None)?;
                continue;
            }

            if choice == help_label {
                guide::print_config_help(&config.read(), None)?;
                println!();
                continue;
            }

            let selected_group = ConfigGroup::ALL
                .iter()
                .copied()
                .find(|g| choice.starts_with(g.label()));
            if let Some(group) = selected_group {
                Self::interactive_group_menu(config, group)?;
            }
        }

        Ok(())
    }

    fn pick_config_key(&self) -> Result<Option<String>> {
        let items: Vec<PickerItem> = CONFIG_SPECS
            .iter()
            .map(|spec| {
                let current = self
                    .get_setting_display(spec.key)
                    .unwrap_or_else(|| "null".into());
                let env_note = if env::var(spec.env_name()).is_ok() {
                    format!("\nEnv override: {}", spec.env_name())
                } else {
                    String::new()
                };
                let guidance_note = guide::get_config_guidance(spec.key)
                    .map(|g| {
                        format!(
                            "\n{}: {}\n{}: {}",
                            tr("Effect", "效果"),
                            g.effect(),
                            tr("Recommended", "推荐"),
                            g.recommend()
                        )
                    })
                    .unwrap_or_default();
                PickerItem {
                    value: spec.key.to_string(),
                    label: spec.key.to_string(),
                    search_secondary: format!(
                        "{} {} {}",
                        spec.group.label(),
                        spec.desc_en,
                        spec.desc_zh
                    ),
                    detail: format!("[{current}]"),
                    preview: format!(
                        "{}: {}\n{}: {}\n{}: {}{}{}",
                        tr("Group", "分组"),
                        spec.group.label(),
                        tr("Current", "当前值"),
                        current,
                        tr("Description", "说明"),
                        spec.desc(),
                        guidance_note,
                        env_note
                    ),
                }
            })
            .collect();

        run_picker(
            &items,
            PickerOptions {
                title: tr("Select Setting to Configure", "选择要修改的配置项").to_string(),
                initial_query: String::new(),
                enable_search_modes: false,
                show_preview: true,
            },
        )
    }

    fn interactive_group_menu(config: &GlobalConfig, group: ConfigGroup) -> Result<()> {
        let specs: Vec<&'static ConfigSpec> =
            CONFIG_SPECS.iter().filter(|s| s.group == group).collect();

        loop {
            let back_label = tr("← Back to categories", "← 返回上一级分类").to_string();
            let mut options = Vec::with_capacity(specs.len() + 1);
            {
                let cfg = config.read();
                for spec in &specs {
                    let current = cfg
                        .get_setting_display(spec.key)
                        .unwrap_or_else(|| "null".into());
                    let env_mark = if env::var(spec.env_name()).is_ok() {
                        " [ENV]"
                    } else {
                        ""
                    };
                    options.push(format!(
                        "{:<22} = {}{}  — {}",
                        spec.key,
                        current,
                        env_mark,
                        spec.desc()
                    ));
                }
            }
            options.push(back_label.clone());

            let choice = match Select::new(
                &format!(
                    "[{}] {}",
                    group.label(),
                    tr("Select an item to edit:", "选择要修改的配置项：")
                ),
                options,
            )
            .prompt()
            {
                Ok(v) => v,
                Err(inquire::InquireError::OperationCanceled)
                | Err(inquire::InquireError::OperationInterrupted) => break,
                Err(e) => return Err(e.into()),
            };

            if choice == back_label {
                break;
            }

            let key = choice.split_whitespace().next().unwrap_or_default();
            if let Some(spec) = specs.iter().find(|s| s.key == key) {
                Self::edit_setting_interactively(config, spec)?;
            }
        }
        Ok(())
    }

    pub fn edit_setting_interactively(config: &GlobalConfig, spec: &ConfigSpec) -> Result<()> {
        let current = config
            .read()
            .get_setting_display(spec.key)
            .unwrap_or_else(|| "null".into());

        if let Some(g) = guide::get_config_guidance(spec.key) {
            println!(
                "\n{}",
                dimmed_text(&format!(
                    "[{}] {}: {} | {}: {}\n  {}: {}",
                    spec.key,
                    tr("Current", "当前"),
                    current,
                    tr("Effect", "效果"),
                    g.effect(),
                    tr("Recommended", "推荐"),
                    g.recommend()
                ))
            );
        }

        match spec.kind {
            ConfigValueKind::Bool => {
                let default_bool = current == "true";
                let ans =
                    localized_confirm(&format!("{} ({}):", spec.key, spec.desc()), default_bool)
                        .prompt()?;
                Self::apply_and_persist_setting(
                    config,
                    spec.key,
                    if ans { "true" } else { "false" },
                    true,
                )?;
            }
            ConfigValueKind::OptionBool => {
                let opts = vec![
                    tr("true  - Always enable", "true  - 总是自动保存"),
                    tr("false - Never enable", "false - 从不自动保存"),
                    tr("null  - Ask interactively", "null  - 退出时询问"),
                ];
                let picked =
                    Select::new(&format!("{} ({}):", spec.key, spec.desc()), opts).prompt()?;
                let val = picked.split_whitespace().next().unwrap_or("null");
                Self::apply_and_persist_setting(config, spec.key, val, true)?;
            }
            ConfigValueKind::Enum(choices) => {
                let mut opts: Vec<String> = choices.iter().map(|s| s.to_string()).collect();
                if spec.nullable && !opts.iter().any(|v| v == "null") {
                    opts.push("null".into());
                }
                let picked =
                    Select::new(&format!("{} ({}):", spec.key, spec.desc()), opts).prompt()?;
                Self::apply_and_persist_setting(config, spec.key, &picked, true)?;
            }
            ConfigValueKind::Model(model_type) => {
                let kind = match model_type {
                    ModelType::Chat => "model",
                    ModelType::Embedding => "embedding-model",
                    ModelType::Reranker => "reranker-model",
                };
                let mut actions = vec![
                    tr("Pick from configured models", "从已配置模型中选择"),
                    tr("Enter model ID manually", "手动输入模型 ID"),
                ];
                if spec.nullable {
                    actions.push(tr("Clear (set to null)", "清空（设为 null）"));
                }
                actions.push(tr("Cancel", "取消"));

                let action =
                    Select::new(&format!("{} [{}]:", spec.key, current), actions).prompt()?;

                if action == tr("Cancel", "取消") {
                    return Ok(());
                } else if action == tr("Clear (set to null)", "清空（设为 null）") {
                    Self::apply_and_persist_setting(config, spec.key, "null", true)?;
                } else if action == tr("Pick from configured models", "从已配置模型中选择")
                {
                    let picked = config.read().pick_item(kind, None)?;
                    if let Some(model_id) = picked {
                        Self::apply_and_persist_setting(config, spec.key, &model_id, true)?;
                    } else {
                        println!(
                            "{}",
                            warning_text(tr(
                                "No matching models available or selection canceled.",
                                "没有匹配类型的可用模型，或已取消选择。"
                            ))
                        );
                    }
                } else {
                    let input = Text::new(&format!("{} (client:model):", spec.key))
                        .with_default(if current == "null" { "" } else { &current })
                        .prompt()?;
                    let trimmed = input.trim();
                    if !trimmed.is_empty() {
                        Self::apply_and_persist_setting(config, spec.key, trimmed, true)?;
                    }
                }
            }
            ConfigValueKind::Wrap => {
                let opt_no = tr("no   - Disable wrapping", "no   - 不自动换行");
                let opt_auto = tr("auto - Wrap to terminal width", "auto - 按终端宽度自动换行");
                let opt_num = tr("Custom max column width...", "自定义最大列宽数字...");
                let choice = Select::new(
                    &format!("{} [{}]:", spec.key, current),
                    vec![opt_no, opt_auto, opt_num],
                )
                .prompt()?;
                let val = if choice == opt_no {
                    "no".to_string()
                } else if choice == opt_auto {
                    "auto".to_string()
                } else {
                    Text::new(tr("Max column width (e.g. 100):", "最大列宽（如 100）："))
                        .with_validator(|input: &str| match input.trim().parse::<u16>() {
                            Ok(n) if n > 0 => Ok(Validation::Valid),
                            _ => Ok(Validation::Invalid(
                                tr("Enter a positive integer", "请输入正整数").into(),
                            )),
                        })
                        .prompt()?
                        .trim()
                        .to_string()
                };
                Self::apply_and_persist_setting(config, spec.key, &val, true)?;
            }
            ConfigValueKind::Prelude => {
                let opt_null = tr("None (null)", "清空（设为 null）");
                let opt_role = tr("Default Role (role:<name>)", "默认角色（role:<角色名>）");
                let opt_sess = tr(
                    "Default Session (session:<name>)",
                    "默认会话（session:<会话名>）",
                );
                let opt_both = tr(
                    "Session + Role (<session>:<role>)",
                    "会话 + 角色（<会话名>:<角色名>）",
                );
                let opt_custom = tr("Enter custom string", "手动输入字符串");

                let choice = Select::new(
                    &format!("{} [{}]:", spec.key, current),
                    vec![opt_null, opt_role, opt_sess, opt_both, opt_custom],
                )
                .prompt()?;

                let next_val = if choice == opt_null {
                    Some("null".to_string())
                } else if choice == opt_role {
                    config
                        .read()
                        .pick_item("role", None)?
                        .map(|r| format!("role:{r}"))
                } else if choice == opt_sess {
                    let existing = config.read().pick_item("session", None)?;
                    let sess = match existing {
                        Some(s) => s,
                        None => Text::new(tr(
                            "Session name (e.g. default or temp):",
                            "输入会话名（如 default 或 temp）：",
                        ))
                        .prompt()?
                        .trim()
                        .to_string(),
                    };
                    if sess.is_empty() {
                        None
                    } else {
                        Some(format!("session:{sess}"))
                    }
                } else if choice == opt_both {
                    let sess = match config.read().pick_item("session", None)? {
                        Some(s) => s,
                        None => Text::new(tr("Session name:", "输入会话名："))
                            .prompt()?
                            .trim()
                            .to_string(),
                    };
                    let role = config.read().pick_item("role", None)?;
                    match (sess.is_empty(), role) {
                        (false, Some(r)) => Some(format!("{sess}:{r}")),
                        _ => None,
                    }
                } else {
                    let text = Text::new(&format!("{}:", spec.key))
                        .with_default(if current == "null" { "" } else { &current })
                        .prompt()?;
                    let t = text.trim();
                    if t.is_empty() {
                        None
                    } else {
                        Some(t.to_string())
                    }
                };

                if let Some(val) = next_val {
                    Self::apply_and_persist_setting(config, spec.key, &val, true)?;
                }
            }
            ConfigValueKind::Multiline => {
                let opt_editor = tr("Edit in external editor", "用外部编辑器编辑");
                let opt_inline = tr("Enter inline text", "直接输入单行文本");
                let opt_reset = tr(
                    "Reset to built-in default (null)",
                    "恢复内置默认（设为 null）",
                );
                let opt_cancel = tr("Cancel", "取消");

                let choice = Select::new(
                    &format!("{} ({}):", spec.key, spec.desc()),
                    vec![opt_editor, opt_inline, opt_reset, opt_cancel],
                )
                .prompt()?;

                if choice == opt_reset {
                    Self::apply_and_persist_setting(config, spec.key, "null", true)?;
                } else if choice == opt_inline {
                    let cur = config.read().rag_template.clone().unwrap_or_default();
                    let val = Text::new(&format!("{}:", spec.key))
                        .with_default(&cur)
                        .prompt()?;
                    if !val.trim().is_empty() {
                        Self::apply_and_persist_setting(config, spec.key, &val, true)?;
                    }
                } else if choice == opt_editor {
                    let editor = config.read().editor()?;
                    let initial = config
                        .read()
                        .rag_template
                        .clone()
                        .unwrap_or_else(|| RAG_TEMPLATE.to_string());
                    let tmp_guard =
                        TempFileGuard::new(temp_file(&format!("-config-{}-", spec.key), ".txt"));
                    std::fs::write(tmp_guard.path(), &initial)?;
                    edit_file(&editor, tmp_guard.path())?;
                    let edited = read_to_string(tmp_guard.path())?;
                    let trimmed = edited.trim();
                    if trimmed.is_empty() {
                        Self::apply_and_persist_setting(config, spec.key, "null", true)?;
                    } else if trimmed != initial.trim() {
                        Self::apply_and_persist_setting(config, spec.key, trimmed, true)?;
                    }
                }
            }
            ConfigValueKind::Map => {
                Self::interactive_map_editor(config, spec.key)?;
            }
            ConfigValueKind::Float => {
                let hint = if spec.nullable {
                    tr(
                        "Enter number or 'null' to clear:",
                        "输入小数，或输入 null 清空：",
                    )
                } else {
                    tr("Enter number:", "输入小数：")
                };
                let nullable = spec.nullable;
                let input = Text::new(&format!("{} — {hint}", spec.key))
                    .with_default(if current == "null" { "" } else { &current })
                    .with_validator(move |s: &str| {
                        let t = s.trim();
                        if t.is_empty() || is_null_str(t) {
                            if nullable {
                                return Ok(Validation::Valid);
                            }
                            return Ok(Validation::Invalid(
                                tr("Value is required", "此项不能为空").into(),
                            ));
                        }
                        match t.parse::<f64>() {
                            Ok(v) if v.is_finite() => Ok(Validation::Valid),
                            _ => Ok(Validation::Invalid(
                                tr("Must be a valid number", "请输入合法数字").into(),
                            )),
                        }
                    })
                    .prompt()?;
                let trimmed = input.trim();
                let val = if trimmed.is_empty() && spec.nullable {
                    "null"
                } else {
                    trimmed
                };
                Self::apply_and_persist_setting(config, spec.key, val, true)?;
            }
            ConfigValueKind::Usize => {
                let hint = if spec.nullable {
                    tr(
                        "Enter integer or 'null' to clear:",
                        "输入非负整数，或输入 null 清空：",
                    )
                } else {
                    tr("Enter non-negative integer:", "输入非负整数：")
                };
                let nullable = spec.nullable;
                let input = Text::new(&format!("{} — {hint}", spec.key))
                    .with_default(if current == "null" { "" } else { &current })
                    .with_validator(move |s: &str| {
                        let t = s.trim();
                        if t.is_empty() || is_null_str(t) {
                            if nullable {
                                return Ok(Validation::Valid);
                            }
                            return Ok(Validation::Invalid(
                                tr("Value is required", "此项不能为空").into(),
                            ));
                        }
                        match t.parse::<usize>() {
                            Ok(_) => Ok(Validation::Valid),
                            Err(_) => Ok(Validation::Invalid(
                                tr("Must be a non-negative integer", "请输入非负整数").into(),
                            )),
                        }
                    })
                    .prompt()?;
                let trimmed = input.trim();
                let val = if trimmed.is_empty() && spec.nullable {
                    "null"
                } else {
                    trimmed
                };
                Self::apply_and_persist_setting(config, spec.key, val, true)?;
            }
            ConfigValueKind::String => {
                let cur_raw = if current == "null" || current.ends_with(" (default)") {
                    String::new()
                } else {
                    current
                };
                let hint = if spec.nullable {
                    tr(
                        "Leave empty or enter 'null' to reset:",
                        "留空或输入 null 恢复默认：",
                    )
                } else {
                    tr("Enter value:", "输入新值：")
                };
                let input = Text::new(&format!("{} — {hint}", spec.key))
                    .with_default(&cur_raw)
                    .prompt()?;
                let trimmed = input.trim();
                let val = if trimmed.is_empty() && spec.nullable {
                    "null"
                } else {
                    trimmed
                };
                Self::apply_and_persist_setting(config, spec.key, val, true)?;
            }
        }
        Ok(())
    }

    fn interactive_map_editor(config: &GlobalConfig, map_key: &str) -> Result<()> {
        loop {
            let entries: Vec<(String, String)> = {
                let cfg = config.read();
                if map_key == "mapping_tools" {
                    cfg.mapping_tools
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect()
                } else {
                    let mut pairs: Vec<_> = cfg
                        .document_loaders
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect();
                    pairs.sort_by(|a, b| a.0.cmp(&b.0));
                    pairs
                }
            };

            println!("\n[{map_key}]");
            if entries.is_empty() {
                println!("  ({})", tr("empty", "空"));
            } else {
                for (k, v) in &entries {
                    println!("  {k}: {v}");
                }
            }

            let opt_add = tr("+ Add or update entry", "+ 添加或修改条目");
            let opt_rm = tr("- Remove entry", "- 删除条目");
            let opt_back = tr("← Back", "← 返回");
            let mut choices = vec![opt_add];
            if !entries.is_empty() {
                choices.push(opt_rm);
            }
            choices.push(opt_back);

            let action = Select::new(
                &format!("[{map_key}] {}", tr("Choose action:", "选择操作：")),
                choices,
            )
            .prompt()?;

            if action == opt_back {
                break;
            } else if action == opt_add {
                let key_prompt = if map_key == "document_loaders" {
                    tr(
                        "File extension (e.g. pdf, docx):",
                        "文件扩展名（如 pdf、docx）：",
                    )
                } else {
                    tr("Alias name (e.g. fs):", "工具组别名（如 fs）：")
                };
                let entry_key = Text::new(key_prompt)
                    .with_validator(|s: &str| {
                        if s.trim().is_empty() {
                            Ok(Validation::Invalid(
                                tr("Key cannot be empty", "键名不能为空").into(),
                            ))
                        } else {
                            Ok(Validation::Valid)
                        }
                    })
                    .prompt()?
                    .trim()
                    .to_string();

                let existing_val = entries
                    .iter()
                    .find(|(k, _)| k == &entry_key)
                    .map(|(_, v)| v.clone())
                    .unwrap_or_default();

                let val_prompt = if map_key == "document_loaders" {
                    tr(
                        "Loader command ($1 input, optional $2 output):",
                        "加载命令（$1 表示输入文件，可选 $2 表示输出文件）：",
                    )
                } else {
                    tr("Comma-separated tool names:", "逗号分隔的工具名列表：")
                };
                let entry_val = Text::new(val_prompt)
                    .with_default(&existing_val)
                    .with_validator(|s: &str| {
                        if s.trim().is_empty() {
                            Ok(Validation::Invalid(
                                tr("Value cannot be empty", "值不能为空").into(),
                            ))
                        } else {
                            Ok(Validation::Valid)
                        }
                    })
                    .prompt()?
                    .trim()
                    .to_string();

                Self::persist_map_entry(config, map_key, &entry_key, &entry_val)?;
            } else if action == opt_rm {
                let keys: Vec<String> = entries.iter().map(|(k, _)| k.clone()).collect();
                let picked = Select::new(tr("Select entry to remove:", "选择要删除的条目："), keys)
                    .prompt()?;
                Self::remove_map_entry(config, map_key, &picked)?;
            }
        }
        Ok(())
    }

    pub fn complete_set_keys(&self) -> Vec<(String, Option<String>)> {
        let mut keys: Vec<(String, Option<String>)> = CONFIG_SPECS
            .iter()
            .filter(|s| s.runtime_supported)
            .map(|s| (format!("{} ", s.key), Some(s.desc().to_string())))
            .collect();
        keys.push((
            "max_output_tokens ".into(),
            Some(
                tr(
                    "Max output tokens for current model",
                    "当前模型的最大输出 Token 数",
                )
                .into(),
            ),
        ));
        keys.push((
            "--save ".into(),
            Some(
                tr(
                    "Also save the setting to config.yaml",
                    "同时持久化保存到 config.yaml",
                )
                .into(),
            ),
        ));
        keys.sort_by(|a, b| a.0.cmp(&b.0));
        keys
    }

    pub fn complete_set_values(&self, key: &str, cur_val: &str) -> Vec<String> {
        match key {
            "model" => list_models(self, ModelType::Chat)
                .into_iter()
                .map(|m| m.id())
                .collect(),
            "max_output_tokens" => match self.current_model().max_output_tokens() {
                Some(v) => vec![v.to_string(), "null".into()],
                None => vec!["null".into()],
            },
            "dry_run" => complete_bool(self.dry_run),
            "stream" => complete_bool(self.stream),
            "save" => complete_bool(self.save),
            "wrap_code" => complete_bool(self.wrap_code),
            "save_shell_history" => complete_bool(self.save_shell_history),
            "multi_level_completion" => complete_bool(self.multi_level_completion),
            "completion_picker" => vec!["auto".into(), "always".into(), "never".into()],
            "function_calling" => complete_bool(self.function_calling),
            "tool_error_feedback" => complete_bool(self.tool_error_feedback),
            "tool_fallback_stdout" => complete_bool(self.tool_fallback_stdout),
            "show_usage" => complete_bool(self.show_usage),
            "highlight" => complete_bool(self.highlight),
            "keybindings" => vec!["emacs".into(), "vi".into()],
            "theme" => vec!["dark".into(), "light".into(), "auto".into()],
            "wrap" => vec![
                "no".into(),
                "auto".into(),
                "80".into(),
                "100".into(),
                "120".into(),
            ],
            "language" => vec!["en".into(), "zh".into(), "auto".into()],
            "save_session" => {
                let save_session = if let Some(session) = &self.session {
                    session.save_session()
                } else {
                    self.save_session
                };
                complete_option_bool(save_session)
            }
            "rag_embedding_model" => {
                let mut v: Vec<String> = list_models(self, ModelType::Embedding)
                    .iter()
                    .map(|m| m.id())
                    .collect();
                v.push("null".into());
                v
            }
            "rag_reranker_model" => {
                let mut v: Vec<String> = list_models(self, ModelType::Reranker)
                    .iter()
                    .map(|m| m.id())
                    .collect();
                v.push("null".into());
                v
            }
            "use_tools" => {
                let mut prefix = String::new();
                let mut ignores = HashSet::new();
                if let Some((v, _)) = cur_val.rsplit_once(',') {
                    ignores = v.split(',').collect();
                    prefix = format!("{v},");
                }
                let mut values = vec![];
                if prefix.is_empty() {
                    values.push("all".to_string());
                    values.push("null".to_string());
                }
                values.extend(self.functions.declarations().iter().map(|v| v.name.clone()));
                values.extend(self.mapping_tools.keys().map(|v| v.to_string()));
                values
                    .into_iter()
                    .filter(|v| !ignores.contains(v.as_str()))
                    .map(|v| format!("{prefix}{v}"))
                    .collect()
            }
            "repl_prelude" | "cmd_prelude" => {
                let mut v = vec!["null".into()];
                for r in Self::list_roles(true) {
                    v.push(format!("role:{r}"));
                }
                for s in self.list_sessions() {
                    v.push(format!("session:{s}"));
                }
                v
            }
            _ => {
                if let Some(spec) = find_config_spec(key) {
                    if spec.nullable {
                        return vec!["null".into()];
                    }
                }
                vec![]
            }
        }
    }
}

fn validate_and_apply_runtime(
    config: &GlobalConfig,
    spec: &ConfigSpec,
    raw_value: &str,
    persist: bool,
) -> Result<YamlValue> {
    let val = raw_value.trim();
    match spec.key {
        "model" => {
            let model_id = {
                let cfg = config.read();
                let retrieved = Model::retrieve_model(&cfg, val, ModelType::Chat)?;
                retrieved.id()
            };
            {
                let mut cfg = config.write();
                cfg.set_model(&model_id)?;
                cfg.model_id = model_id.clone();
            }
            Ok(YamlValue::Str(model_id))
        }
        "temperature" => {
            let parsed: Option<f64> = parse_value(val)?;
            config.write().set_temperature(parsed);
            Ok(parsed.map(YamlValue::Float).unwrap_or(YamlValue::Null))
        }
        "top_p" => {
            let parsed: Option<f64> = parse_value(val)?;
            config.write().set_top_p(parsed);
            Ok(parsed.map(YamlValue::Float).unwrap_or(YamlValue::Null))
        }
        "dry_run" => {
            let b = parse_strict_bool(val)?;
            config.write().dry_run = b;
            Ok(YamlValue::Bool(b))
        }
        "stream" => {
            let b = parse_strict_bool(val)?;
            config.write().stream = b;
            Ok(YamlValue::Bool(b))
        }
        "save" => {
            let b = parse_strict_bool(val)?;
            config.write().save = b;
            Ok(YamlValue::Bool(b))
        }
        "keybindings" => {
            let lower = val.to_ascii_lowercase();
            if lower != "emacs" && lower != "vi" {
                bail!(
                    "{} '{val}' ({})",
                    tr("Invalid keybindings", "无效的快捷键风格"),
                    tr("expected emacs or vi", "支持 emacs 或 vi")
                );
            }
            config.write().keybindings = lower.clone();
            Ok(YamlValue::Str(lower))
        }
        "editor" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(val.to_string())
            };
            config.write().editor = parsed.clone();
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        "wrap" => {
            let normalized = if is_null_str(val) { "no" } else { val };
            config.write().set_wrap(normalized)?;
            Ok(YamlValue::Str(normalized.to_string()))
        }
        "wrap_code" => {
            let b = parse_strict_bool(val)?;
            config.write().wrap_code = b;
            Ok(YamlValue::Bool(b))
        }
        "save_shell_history" => {
            let b = parse_strict_bool(val)?;
            config.write().save_shell_history = b;
            Ok(YamlValue::Bool(b))
        }
        "multi_level_completion" => {
            let b = parse_strict_bool(val)?;
            config.write().multi_level_completion = b;
            Ok(YamlValue::Bool(b))
        }
        "completion_picker" => {
            let lower = val.to_ascii_lowercase();
            if !matches!(lower.as_str(), "auto" | "always" | "never") {
                bail!(
                    "{} '{val}' ({})",
                    tr("Invalid completion_picker value", "无效的补全选择器模式"),
                    tr(
                        "expected auto, always, or never",
                        "支持 auto、always 或 never"
                    )
                );
            }
            config.write().completion_picker = lower.clone();
            Ok(YamlValue::Str(lower))
        }
        "language" => {
            if is_null_str(val) {
                config.write().language = None;
                set_lang(Lang::En);
                Ok(YamlValue::Null)
            } else {
                let normalized = normalize_lang_setting(val)?;
                let resolved = resolve_lang_value(normalized)?;
                config.write().language = Some(normalized.to_string());
                set_lang(resolved);
                Ok(YamlValue::Str(normalized.to_string()))
            }
        }
        "highlight" => {
            let b = parse_strict_bool(val)?;
            config.write().highlight = b;
            Ok(YamlValue::Bool(b))
        }
        "theme" => {
            let lower = val.to_ascii_lowercase();
            if lower == "null" || lower == "~" || lower == "auto" {
                config.write().theme = None;
                Ok(YamlValue::Null)
            } else if lower == "dark" || lower == "light" {
                config.write().theme = Some(lower.clone());
                Ok(YamlValue::Str(lower))
            } else {
                bail!(
                    "{} '{val}' ({})",
                    tr("Invalid theme", "无效的主题设置"),
                    tr(
                        "expected dark, light, or auto/null",
                        "支持 dark、light 或 auto/null"
                    )
                );
            }
        }
        "left_prompt" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(raw_value.to_string())
            };
            config.write().left_prompt = parsed.clone();
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        "right_prompt" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(raw_value.to_string())
            };
            config.write().right_prompt = parsed.clone();
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        "repl_prelude" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(val.to_string())
            };
            config.write().repl_prelude = parsed.clone();
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        "cmd_prelude" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(val.to_string())
            };
            config.write().cmd_prelude = parsed.clone();
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        "agent_prelude" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(val.to_string())
            };
            config.write().agent_prelude = parsed.clone();
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        "save_session" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(parse_strict_bool(val)?)
            };
            config.write().set_save_session(parsed);
            Ok(parsed.map(YamlValue::Bool).unwrap_or(YamlValue::Null))
        }
        "compress_threshold" => {
            let n: usize = if is_null_str(val) {
                0
            } else {
                val.parse().with_context(|| "Invalid integer value")?
            };
            config.write().set_compress_threshold(Some(n));
            Ok(YamlValue::Int(n as i64))
        }
        "summarize_prompt" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(raw_value.to_string())
            };
            config.write().summarize_prompt = parsed.clone();
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        "summary_prompt" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(raw_value.to_string())
            };
            config.write().summary_prompt = parsed.clone();
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        "rag_embedding_model" => {
            if is_null_str(val) {
                config.write().rag_embedding_model = None;
                Ok(YamlValue::Null)
            } else {
                let model = Model::retrieve_model(&config.read(), val, ModelType::Embedding)?;
                let id = model.id();
                config.write().rag_embedding_model = Some(id.clone());
                Ok(YamlValue::Str(id))
            }
        }
        "rag_reranker_model" => {
            if is_null_str(val) {
                Config::set_rag_reranker_model(config, None, persist)?;
                Ok(YamlValue::Null)
            } else {
                let model = Model::retrieve_model(&config.read(), val, ModelType::Reranker)?;
                let id = model.id();
                Config::set_rag_reranker_model(config, Some(id.clone()), persist)?;
                Ok(YamlValue::Str(id))
            }
        }
        "rag_top_k" => {
            let n: usize = val.parse().with_context(|| "Invalid integer value")?;
            if n == 0 {
                bail!("rag_top_k must be greater than 0");
            }
            Config::set_rag_top_k(config, n, persist)?;
            Ok(YamlValue::Int(n as i64))
        }
        "rag_min_score" => {
            let f: f32 = val.parse().with_context(|| "Invalid float value")?;
            config.write().rag_min_score = f;
            Ok(YamlValue::Float(f as f64))
        }
        "rag_chunk_size" => {
            let parsed: Option<usize> = parse_value(val)?;
            config.write().rag_chunk_size = parsed;
            Ok(parsed
                .map(|n| YamlValue::Int(n as i64))
                .unwrap_or(YamlValue::Null))
        }
        "rag_chunk_overlap" => {
            let parsed: Option<usize> = parse_value(val)?;
            config.write().rag_chunk_overlap = parsed;
            Ok(parsed
                .map(|n| YamlValue::Int(n as i64))
                .unwrap_or(YamlValue::Null))
        }
        "rag_template" => {
            if is_null_str(val) {
                config.write().rag_template = None;
                Ok(YamlValue::Null)
            } else {
                let text = raw_value.to_string();
                config.write().rag_template = Some(text.clone());
                if text.contains('\n') {
                    Ok(YamlValue::BlockStr(text))
                } else {
                    Ok(YamlValue::Str(text))
                }
            }
        }
        "function_calling" => {
            let b = parse_strict_bool(val)?;
            if b {
                let _ = config.write().ensure_functions_loaded();
            }
            if b && config.read().working_mode.is_repl() && config.read().functions.is_empty() {
                bail!(
                    "{}",
                    tr(
                        "Function calling cannot be enabled because no functions are installed.",
                        "尚未安装任何工具函数，无法在当前会话启用 function_calling。"
                    )
                );
            }
            config.write().function_calling = b;
            Ok(YamlValue::Bool(b))
        }
        "use_tools" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(val.to_string())
            };
            config.write().set_use_tools(parsed.clone());
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        "max_tool_rounds" => {
            let n: usize = val.parse().with_context(|| "Invalid integer value")?;
            config.write().max_tool_rounds = n;
            Ok(YamlValue::Int(n as i64))
        }
        "tool_timeout" => {
            let n: u64 = val.parse().with_context(|| "Invalid integer value")?;
            config.write().tool_timeout = n;
            Ok(YamlValue::Int(n as i64))
        }
        "tool_error_feedback" => {
            let b = parse_strict_bool(val)?;
            config.write().tool_error_feedback = b;
            Ok(YamlValue::Bool(b))
        }
        "tool_fallback_stdout" => {
            let b = parse_strict_bool(val)?;
            config.write().tool_fallback_stdout = b;
            Ok(YamlValue::Bool(b))
        }
        "tool_concurrency" => {
            let n: usize = val.parse().with_context(|| "Invalid integer value")?;
            if n == 0 {
                bail!("tool_concurrency must be greater than 0");
            }
            config.write().tool_concurrency = n;
            Ok(YamlValue::Int(n as i64))
        }
        "retry_limit" => {
            let n: u32 = val.parse().with_context(|| "Invalid integer value")?;
            config.write().retry_limit = n;
            Ok(YamlValue::Int(n as i64))
        }
        "show_usage" => {
            let b = parse_strict_bool(val)?;
            config.write().show_usage = b;
            Ok(YamlValue::Bool(b))
        }
        "serve_addr" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(val.to_string())
            };
            config.write().serve_addr = parsed.clone();
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        "user_agent" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(val.to_string())
            };
            {
                let mut cfg = config.write();
                cfg.user_agent = parsed.clone();
                cfg.setup_user_agent();
            }
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        "sync_models_url" => {
            let parsed = if is_null_str(val) {
                None
            } else {
                Some(val.to_string())
            };
            config.write().sync_models_url = parsed.clone();
            Ok(parsed.map(YamlValue::Str).unwrap_or(YamlValue::Null))
        }
        _ => bail!(
            "{} '{}'",
            tr("Unsupported config key", "不支持的配置项"),
            spec.key
        ),
    }
}

fn default_reset_value_str(spec: &ConfigSpec) -> &'static str {
    if spec.nullable {
        return "null";
    }
    match spec.key {
        "stream"
        | "highlight"
        | "function_calling"
        | "tool_error_feedback"
        | "save_shell_history"
        | "multi_level_completion" => "true",
        "save" | "dry_run" | "wrap_code" | "tool_fallback_stdout" | "show_usage" => "false",
        "keybindings" => "emacs",
        "completion_picker" => "auto",
        "compress_threshold" => "4000",
        "rag_top_k" => "5",
        "rag_min_score" => "0.0",
        "max_tool_rounds" => "8",
        "tool_timeout" => "60",
        "tool_concurrency" => "1",
        "retry_limit" => "2",
        _ => "null",
    }
}

fn format_yaml_value_brief(val: &YamlValue) -> String {
    match val {
        YamlValue::Null => "null".into(),
        YamlValue::Bool(b) => b.to_string(),
        YamlValue::Int(n) => n.to_string(),
        YamlValue::Float(f) => f.to_string(),
        YamlValue::Str(s) => format!("'{s}'"),
        YamlValue::BlockStr(_) => "<multiline text>".into(),
    }
}

fn warn_if_env_overrides(spec: &ConfigSpec) {
    let env_key = spec.env_name();
    if env::var(&env_key).is_ok() {
        println!(
            "{}",
            warning_text(&format!(
                "⚠ {} {env_key} {}",
                tr("Note: environment variable", "提示：检测到环境变量"),
                tr(
                    "is set and will override config.yaml at runtime.",
                    "已设置，运行时将优先于 config.yaml 中的配置。"
                )
            ))
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_specs_completeness_and_unique_keys() {
        let mut seen = HashSet::new();
        for spec in CONFIG_SPECS {
            assert!(
                seen.insert(spec.key),
                "Duplicate config key in CONFIG_SPECS: {}",
                spec.key
            );
        }
        for required in [
            "model",
            "temperature",
            "top_p",
            "stream",
            "save",
            "dry_run",
            "keybindings",
            "editor",
            "wrap",
            "wrap_code",
            "save_shell_history",
            "multi_level_completion",
            "completion_picker",
            "language",
            "highlight",
            "theme",
            "left_prompt",
            "right_prompt",
            "repl_prelude",
            "cmd_prelude",
            "agent_prelude",
            "save_session",
            "compress_threshold",
            "summarize_prompt",
            "summary_prompt",
            "rag_embedding_model",
            "rag_reranker_model",
            "rag_top_k",
            "rag_chunk_size",
            "rag_chunk_overlap",
            "rag_template",
            "function_calling",
            "use_tools",
            "mapping_tools",
            "document_loaders",
            "serve_addr",
            "user_agent",
            "sync_models_url",
        ] {
            assert!(
                find_config_spec(required).is_some(),
                "Missing spec for config key: {required}"
            );
        }
    }

    #[test]
    fn test_runtime_set_and_validation() {
        let cfg = Arc::new(RwLock::new(Config::default()));
        let rebuild = Config::set_runtime_or_save(&cfg, "temperature 0.6").unwrap();
        assert!(!rebuild);
        assert_eq!(cfg.read().temperature, Some(0.6));

        let rebuild = Config::set_runtime_or_save(&cfg, "theme light").unwrap();
        assert!(!rebuild);
        assert_eq!(cfg.read().theme.as_deref(), Some("light"));

        let rebuild = Config::set_runtime_or_save(&cfg, "theme auto").unwrap();
        assert!(!rebuild);
        assert_eq!(cfg.read().theme, None);

        let rebuild = Config::set_runtime_or_save(&cfg, "keybindings vi").unwrap();
        assert!(rebuild);
        assert_eq!(cfg.read().keybindings, "vi");

        let rebuild = Config::set_runtime_or_save(&cfg, "wrap 100").unwrap();
        assert!(!rebuild);
        assert_eq!(cfg.read().wrap.as_deref(), Some("100"));

        let rebuild = Config::set_runtime_or_save(&cfg, "wrap no").unwrap();
        assert!(!rebuild);
        assert_eq!(cfg.read().wrap, None);

        assert!(Config::set_runtime_or_save(&cfg, "theme rainbow").is_err());
        assert!(Config::set_runtime_or_save(&cfg, "keybindings nano").is_err());
    }
}
