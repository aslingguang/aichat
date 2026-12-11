use super::settings::{find_config_spec, ConfigGroup, ConfigSpec, ConfigValueKind, CONFIG_SPECS};
use super::*;

#[derive(Debug, Clone, Copy)]
pub struct ConfigGuidance {
    pub key: &'static str,
    pub effect_en: &'static str,
    pub effect_zh: &'static str,
    pub recommend_en: &'static str,
    pub recommend_zh: &'static str,
    pub example: &'static str,
}

impl ConfigGuidance {
    pub fn effect(&self) -> &'static str {
        tr(self.effect_en, self.effect_zh)
    }

    pub fn recommend(&self) -> &'static str {
        tr(self.recommend_en, self.recommend_zh)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ConfigPreset {
    pub id: &'static str,
    pub name_en: &'static str,
    pub name_zh: &'static str,
    pub summary_en: &'static str,
    pub summary_zh: &'static str,
    pub settings: &'static [(&'static str, &'static str)],
}

impl ConfigPreset {
    pub fn name(&self) -> &'static str {
        tr(self.name_en, self.name_zh)
    }

    pub fn summary(&self) -> &'static str {
        tr(self.summary_en, self.summary_zh)
    }
}

pub const CONFIG_PRESETS: &[ConfigPreset] = &[
    ConfigPreset {
        id: "daily",
        name_en: "Daily Terminal",
        name_zh: "日常终端推荐",
        summary_en: "Smooth streaming, auto dark/light theme, smart text wrapping without breaking code blocks, and message logging.",
        summary_zh: "流式输出、自动适配终端明暗主题、正文自动换行但代码块不折行（便于复制）、记录对话历史。",
        settings: &[
            ("stream", "true"),
            ("highlight", "true"),
            ("theme", "auto"),
            ("wrap", "auto"),
            ("wrap_code", "false"),
            ("save", "true"),
            ("save_shell_history", "true"),
        ],
    },
    ConfigPreset {
        id: "coding",
        name_en: "Coding & Precision",
        name_zh: "编程与精准问答",
        summary_en: "Low temperature (0.2) for deterministic code/debugging, highlighted output, and no wrapping so diffs/code stay copy-safe.",
        summary_zh: "低温度（0.2）减少幻觉、输出稳定确定，保留语法高亮，关闭自动换行确保复制代码与 diff 不断行。",
        settings: &[
            ("temperature", "0.2"),
            ("top_p", "null"),
            ("stream", "true"),
            ("highlight", "true"),
            ("wrap", "no"),
            ("wrap_code", "false"),
        ],
    },
    ConfigPreset {
        id: "session",
        name_en: "Long-Context Session",
        name_zh: "长对话记忆模式",
        summary_en: "Auto-joins 'default' session in REPL, auto-saves on exit, and raises auto-compression threshold to 8000 tokens.",
        summary_zh: "进入 REPL 自动接入 default 持久会话、退出自动保存，并将自动压缩摘要阈值提高到 8000 tokens。",
        settings: &[
            ("repl_prelude", "session:default"),
            ("save_session", "true"),
            ("compress_threshold", "8000"),
            ("save", "true"),
        ],
    },
    ConfigPreset {
        id: "pipe",
        name_en: "Script & Pipeline",
        name_zh: "脚本与管道模式",
        summary_en: "Clean plain-text output (no ANSI colors, no streaming flicker, no line wrapping, no message file writes) for shell scripts.",
        summary_zh: "纯净文本输出（关闭流式、关闭 ANSI 高亮、不换行、不写历史文件），适合 Shell 管道与自动化脚本。",
        settings: &[
            ("stream", "false"),
            ("highlight", "false"),
            ("wrap", "no"),
            ("save", "false"),
        ],
    },
];

pub const CONFIG_GUIDANCE: &[ConfigGuidance] = &[
    // ---- LLM ----
    ConfigGuidance {
        key: "model",
        effect_en: "Sets the default provider:model used whenever `-m/--model` is omitted.",
        effect_zh: "未传入 `-m/--model` 时默认使用的 `供应商:模型`。",
        recommend_en: "Pick your fastest daily driver via `aichat-lg --set-default-model`.",
        recommend_zh: "建议用 `aichat-lg --set-default-model` 交互选择日常主力模型。",
        example: "openai:gpt-4o",
    },
    ConfigGuidance {
        key: "temperature",
        effect_en: "Controls output randomness. Lower = deterministic & factual; higher = diverse & creative.",
        effect_zh: "控制生成随机性：越低越严谨确定，越高越发散有创意。",
        recommend_en: "null (model default) for general chat; 0.1–0.3 for coding/facts; 0.8–1.0 for creative writing.",
        recommend_zh: "日常建议 null（沿用模型默认）；编程/排错推荐 0.1–0.3；创意写作推荐 0.8–1.0。",
        example: "0.2",
    },
    ConfigGuidance {
        key: "top_p",
        effect_en: "Nucleus sampling cutoff (only samples from tokens whose cumulative probability <= top_p).",
        effect_zh: "核采样概率阈值，仅从累计概率不超过 top_p 的候选词中采样。",
        recommend_en: "Keep `null` unless tuning specifically; avoid changing both `temperature` and `top_p` together.",
        recommend_zh: "通常保持 null 即可；不建议同时大幅修改 temperature 与 top_p。",
        example: "0.9",
    },
    // ---- Behavior ----
    ConfigGuidance {
        key: "stream",
        effect_en: "Prints tokens incrementally as they arrive instead of waiting for the full response.",
        effect_zh: "开启后实时逐字流式输出；关闭则等待完整回复后一次性打印。",
        recommend_en: "`true` for interactive use (much faster perceived latency); `false` only for non-streaming endpoints or scripts.",
        recommend_zh: "日常强烈推荐 true（首字响应快）；仅在脚本抓取或不支持流式的接口时设 false。",
        example: "true",
    },
    ConfigGuidance {
        key: "save",
        effect_en: "Appends every Q&A exchange to `messages.md` in your config directory.",
        effect_zh: "是否将每次问答自动追加记录到配置目录下的 `messages.md`。",
        recommend_en: "`true` to keep a searchable local history log; `false` for ephemeral or privacy-sensitive use.",
        recommend_zh: "推荐 true 便于回溯历史记录；若不需要落盘日志或注重隐私则设 false。",
        example: "true",
    },
    ConfigGuidance {
        key: "dry_run",
        effect_en: "Prints the exact prompt/messages payload locally without making any API request or spending tokens.",
        effect_zh: "仅在本地打印即将发送的完整请求内容，不发网络请求、不消耗 Token。",
        recommend_en: "Keep `false` globally; use `--dry-run` flag or `.set dry_run true` temporarily when debugging prompts/files.",
        recommend_zh: "全局保持 false；调试提示词、RAG 或 `-f` 文件上下文时临时用 `--dry-run`。",
        example: "false",
    },
    ConfigGuidance {
        key: "keybindings",
        effect_en: "Switches REPL input line editing shortcuts between Emacs style (Ctrl+A/E/K) and Vi modal editing.",
        effect_zh: "切换 REPL 输入框快捷键风格：emacs（默认，Ctrl+A/E/K 等）或 vi（插入/普通双模式）。",
        recommend_en: "`emacs` for most users; `vi` if you already use Vim keybindings. Takes effect immediately in REPL.",
        recommend_zh: "大多数用户推荐 emacs；熟悉 Vim 键位可选 vi（在 REPL 修改后即时生效）。",
        example: "emacs",
    },
    ConfigGuidance {
        key: "editor",
        effect_en: "Command launched when pressing Ctrl+O in REPL or running `.edit` / `--update-role` external editing.",
        effect_zh: "在 REPL 按 Ctrl+O 或执行 `.edit` 等编辑命令时调用的外部编辑器。",
        recommend_en: "`null` to inherit `$EDITOR`/`$VISUAL`, or set `code -w`, `nvim`, `vim`, `nano`, `notepad`.",
        recommend_zh: "留空 null 自动沿用 `$EDITOR`/`$VISUAL`；也可显式指定如 `code -w`、`nvim`、`notepad`。",
        example: "nvim",
    },
    ConfigGuidance {
        key: "wrap",
        effect_en: "Wraps long output lines in terminal (`no` = raw lines, `auto` = terminal width, or integer like `100`).",
        effect_zh: "控制终端输出正文折行方式：`no` 不折行、`auto` 按终端宽度、或填具体列宽数字（如 100）。",
        recommend_en: "`auto` or `100` for comfortable reading; `no` if you frequently copy-paste long lines or URLs.",
        recommend_zh: "阅读长文推荐 auto 或 100；频繁复制长命令/链接/日志时推荐 no。",
        example: "auto",
    },
    ConfigGuidance {
        key: "wrap_code",
        effect_en: "Controls whether lines inside Markdown code blocks are also wrapped when `wrap` is enabled.",
        effect_zh: "当启用 `wrap` 时，是否连带对 Markdown 代码块内部的长行强制折行。",
        recommend_en: "`false` (strongly recommended) so copied code snippets and shell commands are never broken.",
        recommend_zh: "强烈推荐 false，避免代码块被强行截断导致复制粘贴执行出错。",
        example: "false",
    },
    ConfigGuidance {
        key: "save_shell_history",
        effect_en: "Appends commands executed via `aichat-lg -e` into your shell's history file for easy arrow-up recall.",
        effect_zh: "通过 `aichat-lg -e` 生成并执行的命令，执行成功后是否写入当前 Shell 的历史记录。",
        recommend_en: "`true` so you can re-run or tweak generated commands with Up Arrow later.",
        recommend_zh: "推荐 true，后续可直接在终端按方向键 ↑ 复用或微调执行过的命令。",
        example: "true",
    },
    // ---- Appearance ----
    ConfigGuidance {
        key: "language",
        effect_en: "Sets UI localization for CLI help, REPL commands, interactive pickers, and prompts.",
        effect_zh: "设置命令行帮助、REPL 命令提示、交互选择器与错误信息的界面语言。",
        recommend_en: "`auto` to follow your OS locale, or explicitly `zh` / `en`.",
        recommend_zh: "推荐 auto 自动跟随系统语言，或显式固定为 zh / en。",
        example: "auto",
    },
    ConfigGuidance {
        key: "highlight",
        effect_en: "Renders Markdown formatting and syntax-highlighted code blocks in terminal output.",
        effect_zh: "在终端中启用 Markdown 排版与代码块语法高亮着色。",
        recommend_en: "`true` for terminal reading; `false` when piping stdout into scripts or plain-text files.",
        recommend_zh: "交互终端推荐 true；需要纯文本无 ANSI 转义码输出给管道/脚本时设 false。",
        example: "true",
    },
    ConfigGuidance {
        key: "theme",
        effect_en: "Selects dark or light syntax highlighting palette (`auto`/null queries your terminal background).",
        effect_zh: "选择深色或浅色语法高亮配色方案（auto/null 会自动探测终端背景色）。",
        recommend_en: "`auto` (null) works in most modern terminals; set `dark` or `light` explicitly if auto-detect looks dim.",
        recommend_zh: "现代终端推荐 auto（null）；若自动探测配色对比度不佳，可手动固定 dark 或 light。",
        example: "dark",
    },
    ConfigGuidance {
        key: "left_prompt",
        effect_en: "Customizes the REPL left prompt template using placeholders like `{session}`, `{role}`, `{rag}`, `{color.green}`.",
        effect_zh: "自定义 REPL 左侧提示符模板，支持 `{session}`、`{role}`、`{rag}`、`{color.green}` 等变量。",
        recommend_en: "Keep `null` (built-in prompt already shows agent/session/role/rag cleanly) unless customizing.",
        recommend_zh: "一般保持 null（内置模板已清晰展示智能体/会话/角色/RAG 状态）。",
        example: "null",
    },
    ConfigGuidance {
        key: "right_prompt",
        effect_en: "Customizes the REPL right-side prompt template (default displays session token usage & percentage).",
        effect_zh: "自定义 REPL 右侧提示符模板（默认显示当前会话已消耗 Token 数及上下文占比）。",
        recommend_en: "Keep `null` to show live token consumption; set empty string or simpler template on narrow terminals.",
        recommend_zh: "建议保持 null 方便随时观察上下文用量；窄屏终端可简化或置空。",
        example: "null",
    },
    // ---- Prelude ----
    ConfigGuidance {
        key: "repl_prelude",
        effect_en: "Automatically activates a default role and/or session whenever you launch `aichat-lg` in REPL mode.",
        effect_zh: "每次启动 REPL 模式时自动载入的默认角色或会话（如 `session:default`、`role:coder`、`default:coder`）。",
        recommend_en: "`session:default` if you want REPL to always remember context, or `null` for a fresh stateless start.",
        recommend_zh: "希望每次进 REPL 自动延续上下文推荐 `session:default`；喜欢每次全新开始则留 null。",
        example: "session:default",
    },
    ConfigGuidance {
        key: "cmd_prelude",
        effect_en: "Automatically activates a default role and/or session for single-shot CMD queries (`aichat-lg \"...\"`).",
        effect_zh: "每次执行单次命令行提问（`aichat-lg \"...\"`）时自动应用的默认角色或会话。",
        recommend_en: "`null` (stateless & fast for one-off queries), or `role:<concise>` if you prefer brief terminal answers.",
        recommend_zh: "一般推荐 null 保持单次提问纯净高速；也可绑定自定义简答角色如 `role:concise`。",
        example: "role:concise",
    },
    ConfigGuidance {
        key: "agent_prelude",
        effect_en: "Default session name opened automatically when entering an Agent (`aichat-lg -a <name>`).",
        effect_zh: "启动智能体（`aichat-lg -a <名>`）时自动关联的默认会话名称。",
        recommend_en: "`temp` for clean per-run agent sessions, or `default` to resume agent history automatically.",
        recommend_zh: "每次任务独立推荐 `temp`；希望智能体自动延续上次会话推荐 `default`。",
        example: "temp",
    },
    // ---- Session ----
    ConfigGuidance {
        key: "save_session",
        effect_en: "Decides what happens to modified sessions on exit: `true` auto-saves, `false` discards, `null` prompts you.",
        effect_zh: "退出会话时的保存策略：`true` 自动保存、`false` 不保存、`null` 退出时询问确认。",
        recommend_en: "`null` (safe default) or `true` if you never want to lose conversation history.",
        recommend_zh: "推荐 null（退出询问，兼顾安全与整洁）；不想每次确认可直接设 true 自动保存。",
        example: "true",
    },
    ConfigGuidance {
        key: "compress_threshold",
        effect_en: "Automatically summarizes earlier session messages in the background once token count reaches this value (`0` disables).",
        effect_zh: "会话累计 Token 达到该阈值时后台自动生成摘要压缩上下文（设为 `0` 关闭自动压缩）。",
        recommend_en: "`4000`–`8000` for cost control; `16000`–`32000` or `0` for large-context / local models (e.g. 128k).",
        recommend_zh: "按量付费 API 推荐 4000–8000 节省费用；大上下文或本地大模型（如 128k）推荐 16000–32000 或 0。",
        example: "8000",
    },
    ConfigGuidance {
        key: "summarize_prompt",
        effect_en: "Custom system instruction sent to the LLM when compressing old session turns into a summary.",
        effect_zh: "触发会话压缩时，发给模型用来提炼历史摘要的指令提示词。",
        recommend_en: "Keep `null` (built-in 200-word summary prompt) unless you want summaries in a specific language or bullet format.",
        recommend_zh: "通常保持 null；若希望摘要固定用中文要点保留代码与结论，可自定义提示词。",
        example: "null",
    },
    ConfigGuidance {
        key: "summary_prompt",
        effect_en: "Prefix text placed before the compressed summary when injecting it back into conversation history.",
        effect_zh: "将压缩后的摘要重新注入上下文时，拼接在摘要前方的引导语。",
        recommend_en: "Keep `null` (built-in recap prefix) unless pairing with a custom `summarize_prompt`.",
        recommend_zh: "通常保持 null，仅在配合自定义 `summarize_prompt` 时调整。",
        example: "null",
    },
    // ---- RAG ----
    ConfigGuidance {
        key: "rag_embedding_model",
        effect_en: "Embedding model used to vectorize documents and queries when building or querying RAG knowledge bases.",
        effect_zh: "构建与检索 RAG 知识库时用于生成文本向量的 Embedding 模型。",
        recommend_en: "Set an explicit embedding model (e.g. `openai:text-embedding-3-small` or local `nomic-embed-text`) before creating RAGs.",
        recommend_zh: "使用 RAG 前建议先配置，如云端 `openai:text-embedding-3-small` 或本地 `ollama:nomic-embed-text`。",
        example: "ollama:nomic-embed-text",
    },
    ConfigGuidance {
        key: "rag_reranker_model",
        effect_en: "Optional reranker model that re-scores hybrid (HNSW + BM25) retrieval candidates for higher relevance.",
        effect_zh: "可选重排序模型，对混合检索（向量 + BM25）召回的候选片段二次精排，显著提升命中精度。",
        recommend_en: "`null` (uses fast RRF fusion) by default; configure `jina`/`cohere`/local reranker for large docs.",
        recommend_zh: "文档较少时保持 null（内置 RRF 融合已很快）；大型知识库推荐配置 Jina/Cohere/本地 Reranker。",
        example: "cohere:rerank-v3.5",
    },
    ConfigGuidance {
        key: "rag_top_k",
        effect_en: "Number of top matching document chunks injected into the LLM prompt per RAG query.",
        effect_zh: "每次 RAG 检索注入到提问上下文中的最相关文档片段数量。",
        recommend_en: "`5` (default) balances precision & tokens; raise to `8`–`10` for broad synthesis questions.",
        recommend_zh: "默认 5 兼顾准确度与上下文开销；跨文档综合问答可调至 8–10。",
        example: "5",
    },
    ConfigGuidance {
        key: "rag_min_score",
        effect_en: "Minimum similarity / BM25 score required for a retrieved RAG chunk to be kept.",
        effect_zh: "RAG 检索结果的最低相似度 / BM25 得分过滤阈值，低于此值的片段将被丢弃。",
        recommend_en: "`0.0` (default) keeps all top_k hits; raise to `0.2`–`0.4` to filter noisy irrelevant chunks.",
        recommend_zh: "默认 0.0 保留全部 top_k 命中；如噪声片段较多，可尝试设为 0.2–0.4。",
        example: "0.25",
    },
    ConfigGuidance {
        key: "rag_chunk_size",
        effect_en: "Maximum character length of each split document chunk when indexing a RAG knowledge base.",
        effect_zh: "RAG 切分文档时每个知识块的最大字符长度。",
        recommend_en: "`null` (uses embedding model default, ~1000–1500 chars); `800`–`1200` works well for technical docs.",
        recommend_zh: "保持 null 会自动采用嵌入模型默认值；技术文档/代码库通常 800–1200 字符效果较好。",
        example: "1000",
    },
    ConfigGuidance {
        key: "rag_chunk_overlap",
        effect_en: "Number of overlapping characters between adjacent RAG chunks to preserve cross-boundary context.",
        effect_zh: "相邻两个 RAG 文档块之间的重叠字符数，防止关键句子在边界被截断。",
        recommend_en: "`null` (auto ~1/20 of chunk size) or roughly 10%–15% of `rag_chunk_size` (e.g. `100`–`150`).",
        recommend_zh: "保持 null 自动计算，或设为 `rag_chunk_size` 的 10%–15%（如 100–150）。",
        example: "120",
    },
    ConfigGuidance {
        key: "rag_template",
        effect_en: "Prompt template wrapping retrieved `__CONTEXT__` and `__INPUT__` before sending to the chat model.",
        effect_zh: "将检索片段（`__CONTEXT__`）与用户问题（`__INPUT__`）组装给大模型的提示词模板。",
        recommend_en: "Keep `null` (built-in XML rules template); edit via `--config` external editor if you need stricter citation rules.",
        recommend_zh: "默认 null 内置模板已较完善；如需强制引用格式或领域约束，可通过 `--config` 调外部编辑器定制。",
        example: "null",
    },
    // ---- Tools & Loaders ----
    ConfigGuidance {
        key: "function_calling",
        effect_en: "Global master switch for LLM tool / function calling.",
        effect_zh: "全局 Function Calling（工具调用）总开关。",
        recommend_en: "`true` (only activates when tools are installed and selected via `use_tools` or an Agent).",
        recommend_zh: "推荐保持 true（仅在安装了工具且通过 `use_tools` 或智能体启用时才会实际触发）。",
        example: "true",
    },
    ConfigGuidance {
        key: "use_tools",
        effect_en: "Comma-separated list of tools or `mapping_tools` aliases enabled by default in chat (or `all`).",
        effect_zh: "普通对话中默认启用的工具名或 `mapping_tools` 别名（逗号分隔，填 `all` 表示全部）。",
        recommend_en: "`null` by default (saves prompt tokens); enable specific safe aliases like `web_search` or `fs` as needed.",
        recommend_zh: "日常建议留 null 节省工具描述 Token；有固定需求可按需开启如 `web_search` 或工具别名。",
        example: "fs,web_search",
    },
    ConfigGuidance {
        key: "max_tool_rounds",
        effect_en: "Maximum recursive tool-calling rounds per user turn (`0` disables the limit).",
        effect_zh: "单轮提问允许的最大工具调用递归轮数（设为 `0` 表示不限制），防止死循环消耗额度。",
        recommend_en: "`8` (default) handles multi-step workflows safely; raise to `16` for complex agents.",
        recommend_zh: "默认 8 足以覆盖大多数多步任务；复杂智能体可适当调至 16。",
        example: "8",
    },
    ConfigGuidance {
        key: "tool_timeout",
        effect_en: "Per-tool subprocess execution timeout in seconds (`0` disables timeout).",
        effect_zh: "单个外部工具子进程的最大执行超时秒数（`0` 表示不超时），超时自动终止并回收进程。",
        recommend_en: "`60` seconds (default) prevents hung scripts from blocking the session.",
        recommend_zh: "推荐默认 60 秒；如工具需要运行长构建脚本，可按需调大至 180–300。",
        example: "60",
    },
    ConfigGuidance {
        key: "tool_error_feedback",
        effect_en: "When a tool fails or times out, feeds the error JSON back to the LLM so it can self-correct instead of aborting the turn.",
        effect_zh: "工具执行报错或超时时，将错误信息包装为 JSON 回灌给模型自纠，而非直接中止整轮对话。",
        recommend_en: "`true` (default) improves agent resilience; set `false` for strict fail-fast automation.",
        recommend_zh: "推荐保持 true 提高智能体容错率；严格自动化脚本需遇错即停时可设为 false。",
        example: "true",
    },
    ConfigGuidance {
        key: "tool_fallback_stdout",
        effect_en: "Reads tool stdout as the tool result when `$LLM_OUTPUT` is not created or empty.",
        effect_zh: "当工具未写入 `$LLM_OUTPUT` 临时文件时，自动回退读取子进程的标准输出 (`stdout`) 作为结果。",
        recommend_en: "`false` (default) keeps strict `$LLM_OUTPUT` semantics; enable `true` for quick shell scripts.",
        recommend_zh: "默认 false 严格兼容 `$LLM_OUTPUT` 约定；希望直接把普通脚本 stdout 当结果时可开启 true。",
        example: "false",
    },
    ConfigGuidance {
        key: "tool_concurrency",
        effect_en: "Maximum number of independent tool calls executed concurrently within a single model turn (`1` = strictly sequential).",
        effect_zh: "模型单次返回多个工具调用时的最大并发执行数（`1` 表示严格串行）。",
        recommend_en: "`1` (default) prevents interleaved terminal output and side-effect races (e.g. write then read); raise to `2–4` only for read-only parallel lookups.",
        recommend_zh: "默认 1 可避免终端输出交错与文件读写等副作用竞态；仅当全部为只读查询工具时可调至 2–4。",
        example: "1",
    },
    ConfigGuidance {
        key: "mapping_tools",
        effect_en: "Defines shorthand group aliases (e.g. `fs: fs_cat,fs_ls,fs_write`) usable in `use_tools` and roles.",
        effect_zh: "定义工具组短别名（如 `fs: fs_cat,fs_ls,fs_write`），方便在 `use_tools` 或角色中一键引用。",
        recommend_en: "Group related tools by risk/domain (e.g. `fs_ro` for read-only vs `fs_rw` for write tools).",
        recommend_zh: "建议按用途或权限分组（例如区分只读 `fs_ro` 与读写 `fs_rw`）。",
        example: "fs 'fs_cat,fs_ls,fs_write'",
    },
    ConfigGuidance {
        key: "document_loaders",
        effect_en: "Maps file extensions or custom prefixes to shell commands (`$1` = input, optional `$2` = output) for `-f`/`.file`/RAG.",
        effect_zh: "将特定文件后缀或协议前缀映射为外部解析命令（`$1` 输入、可选 `$2` 输出），供 `-f`/`.file`/RAG 调用。",
        recommend_en: "`pdf` (`pdftotext $1 -`) and `docx` (`pandoc --to plain $1`) are built-in defaults; add custom loaders for `.xlsx`/`.epub`/URLs.",
        recommend_zh: "内置已默认支持 `pdf`（pdftotext）与 `docx`（pandoc）；可按需扩展 `.xlsx`、`.epub` 或网页抓取器。",
        example: "pdf 'pdftotext $1 -'",
    },
    // ---- Misc ----
    ConfigGuidance {
        key: "serve_addr",
        effect_en: "Default IP:port bound by `aichat-lg --serve` when no address argument is passed.",
        effect_zh: "运行 `aichat-lg --serve` 且未指定地址时默认监听的 IP 与端口。",
        recommend_en: "`127.0.0.1:8000` for local-only security; use `0.0.0.0:8000` only on trusted LANs.",
        recommend_zh: "本机使用推荐保持 `127.0.0.1:8000` 更安全；局域网共享时再设为 `0.0.0.0:8000`。",
        example: "127.0.0.1:8000",
    },
    ConfigGuidance {
        key: "user_agent",
        effect_en: "Customizes the HTTP `User-Agent` header sent to LLM providers and remote URLs (`auto` = `aichat-lg/<version>`).",
        effect_zh: "自定义发送给模型 API 和网页抓取请求的 HTTP `User-Agent`（填 `auto` 表示 `aichat-lg/<版本>`）。",
        recommend_en: "`null` normally; set `auto` or a custom string if a proxy/gateway requires a specific User-Agent.",
        recommend_zh: "一般留 null 即可；遇到需要特定 UA 的中转站或防火墙时设为 `auto` 或自定义字符串。",
        example: "auto",
    },
    ConfigGuidance {
        key: "sync_models_url",
        effect_en: "Remote `models.yaml` URL downloaded when running `aichat-lg --sync-models` to refresh built-in model metadata.",
        effect_zh: "运行 `aichat-lg --sync-models` 时用于同步内置模型元数据（上下文长度、价格等）的远端 URL。",
        recommend_en: "Keep `null` (official GitHub URL), or set a jsDelivr CDN mirror if GitHub raw is slow.",
        recommend_zh: "直连顺畅保持 null；国内若访问 GitHub raw 较慢，可替换为 jsDelivr 等镜像链接。",
        example: "https://cdn.jsdelivr.net/gh/aslingguang/aichat-lg@main/models.yaml",
    },
    ConfigGuidance {
        key: "multi_level_completion",
        effect_en: "Enables progressive multi-level Tab completion for nested subcommands (e.g. `--config help <group|key>`, `--config set <key> <value>`).",
        effect_zh: "是否开启命令行多级参数 Tab 自动补全（例如 `--config help <分组|键>`、`--config set <键> <值>`）。",
        recommend_en: "`true` (default) for full multi-level guidance; set `false` if you only want top-level flag completion.",
        recommend_zh: "默认推荐 true 开启多级补全；若仅希望按 Tab 补全一级选项，可设为 false。",
        example: "true",
    },
    ConfigGuidance {
        key: "completion_picker",
        effect_en: "Controls when Tab completion opens the full-screen fuzzy picker (`auto` = smart routing by list complexity, `always` = prefer picker, `never` = inline shell list only).",
        effect_zh: "控制按 Tab 补全时何时唤起全屏模糊选择器：`auto` 按候选复杂度智能路由、`always` 优先弹选择器、`never` 仅用行内列表。",
        recommend_en: "`auto` (default) gives fast inline lists for short options and rich preview pickers for models/settings.",
        recommend_zh: "默认推荐 auto：短选项秒出轻量行内列表，模型/配置项等复杂列表自动唤起带预览的模糊选择器。",
        example: "auto",
    },
    ConfigGuidance {
        key: "retry_limit",
        effect_en: "Number of automatic backoff retries on transient HTTP errors (429 rate limits, 5xx, connection resets).",
        effect_zh: "遇到 429 限流、5xx 服务端错误或连接重置等瞬态故障时的自动退避重试次数（流式仅首字节前重试）。",
        recommend_en: "`2` (default) smooths out momentary API hiccups; set `0` to disable retries.",
        recommend_zh: "推荐默认 2 次自动重试；需要立即暴露错误时可设为 0。",
        example: "2",
    },
    ConfigGuidance {
        key: "show_usage",
        effect_en: "Prints a dimmed footer line with input/output tokens, latency, and tok/s after each completion on a TTY.",
        effect_zh: "在终端每轮回复结束后以淡色小字显示输入/输出 Token 用量、耗时与生成速率 (tok/s)。",
        recommend_en: "`false` for minimal output; enable `true` when benchmarking local LLMs or monitoring API token spend.",
        recommend_zh: "追求极简输出保持 false；调优本地模型速度或关注 API Token 消耗时强烈建议开启 true。",
        example: "true",
    },
];

pub fn get_config_guidance(key: &str) -> Option<&'static ConfigGuidance> {
    CONFIG_GUIDANCE.iter().find(|g| g.key == key)
}

pub fn find_config_preset(id: &str) -> Option<&'static ConfigPreset> {
    let lower = id.trim().to_ascii_lowercase();
    CONFIG_PRESETS.iter().find(|p| p.id == lower)
}

fn kind_hint(spec: &ConfigSpec) -> String {
    let base = match spec.kind {
        ConfigValueKind::Model(ModelType::Chat) => "chat model (provider:model)".to_string(),
        ConfigValueKind::Model(ModelType::Embedding) => {
            "embedding model (provider:model)".to_string()
        }
        ConfigValueKind::Model(ModelType::Reranker) => {
            "reranker model (provider:model)".to_string()
        }
        ConfigValueKind::Float => "float".to_string(),
        ConfigValueKind::Usize => "integer (>= 0)".to_string(),
        ConfigValueKind::Bool => "true | false".to_string(),
        ConfigValueKind::OptionBool => "true | false | null".to_string(),
        ConfigValueKind::Enum(vals) => vals.join(" | "),
        ConfigValueKind::Wrap => "no | auto | <width>".to_string(),
        ConfigValueKind::Prelude => "role:<r> | session:<s> | <s>:<r>".to_string(),
        ConfigValueKind::String => "string".to_string(),
        ConfigValueKind::Multiline => "multiline text".to_string(),
        ConfigValueKind::Map => "map (<entry_key> <value>)".to_string(),
    };
    if spec.nullable && !base.contains("null") {
        format!("{base} | null")
    } else {
        base
    }
}

fn format_example_cmd(spec: &ConfigSpec, guidance: &ConfigGuidance) -> String {
    format!("aichat-lg --config set {} {}", spec.key, guidance.example)
}

pub fn print_config_help(config: &Config, target: Option<&str>) -> Result<()> {
    match target.map(|s| s.trim().to_ascii_lowercase()) {
        None => {
            print_config_help_overview();
            Ok(())
        }
        Some(ref t) if t == "all" || t == "full" => {
            println!(
                "{}\n{}",
                tr(
                    "=== aichat-lg Complete Configuration Reference ===",
                    "=== aichat-lg 完整配置项说明与推荐参考 ==="
                ),
                tr(
                    "Tip: Use `aichat-lg --config` for interactive editing, or `aichat-lg --config set <key> <value>`.",
                    "提示：直接运行 `aichat-lg --config` 进入交互配置中心，或用 `aichat-lg --config set <键> <值>` 写入。"
                )
            );
            for group in ConfigGroup::ALL {
                print_config_group_help(config, group);
            }
            Ok(())
        }
        Some(ref t) => {
            if let Some(group) = ConfigGroup::ALL.iter().copied().find(|g| g.id() == t) {
                print_config_group_help(config, group);
                return Ok(());
            }
            if let Some(spec) = find_config_spec(t) {
                print_config_key_help(config, spec);
                return Ok(());
            }
            let group_ids: Vec<&str> = ConfigGroup::ALL.iter().map(|g| g.id()).collect();
            bail!(
                "{} '{t}'.\n{}: {}\n{}",
                tr(
                    "Unknown config group or key:",
                    "未找到对应的配置分组或配置项："
                ),
                tr("Available groups", "可用分组"),
                group_ids.join(", "),
                tr(
                    "Run `aichat-lg --config help` for overview, `aichat-lg --config help all` for all keys, or `aichat-lg --config list`.",
                    "运行 `aichat-lg --config help` 查看总览，`aichat-lg --config help all` 查看全部说明，或 `aichat-lg --config list` 查看当前值。"
                )
            )
        }
    }
}

fn print_config_help_overview() {
    println!(
        "{}\n",
        tr(
            "=== aichat-lg `--config` Usage & Recommendations ===",
            "=== aichat-lg `--config` 使用说明与推荐配置 ==="
        )
    );
    println!("{}", tr("1. Commands:", "1. 常用命令："));
    println!(
        "  {:<44} {}",
        "aichat-lg --config",
        tr(
            "Open interactive config center (with live hints & presets)",
            "打开交互式配置中心（含效果说明、推荐值与一键预设）"
        )
    );
    println!(
        "  {:<44} {}",
        "aichat-lg --config help [group|key|all]",
        tr(
            "Show usage, setting effects & recommended values",
            "查看配置用法、指定分组/配置项的效果与推荐设置"
        )
    );
    println!(
        "  {:<44} {}",
        "aichat-lg --config preset [name]",
        tr(
            "View or one-click apply a built-in or custom preset",
            "查看或一键应用内置/自定义推荐配置方案"
        )
    );
    println!(
        "  {:<44} {}",
        "aichat-lg --config save-preset [name]",
        tr(
            "Save current settings as a reusable custom preset",
            "将当前配置保存为可复用的自定义预设"
        )
    );
    println!(
        "  {:<44} {}",
        "aichat-lg --config delete-preset [name]",
        tr("Delete custom preset(s)", "删除已保存的自定义预设")
    );
    println!(
        "  {:<44} {}",
        "aichat-lg --config list [group]",
        tr(
            "List current values (marks [env: ...] overrides)",
            "列出当前生效的配置值（自动标出环境变量覆盖）"
        )
    );
    println!(
        "  {:<44} {}",
        "aichat-lg --config get <key>",
        tr(
            "Read a single config key (supports map.subkey)",
            "查看单个配置项的值（Map 支持 <键>.<子键>）"
        )
    );
    println!(
        "  {:<44} {}",
        "aichat-lg --config set <key> <value>",
        tr(
            "Persist a setting to config.yaml (comments preserved)",
            "修改并持久化写入 config.yaml（保留注释）"
        )
    );
    println!(
        "  {:<44} {}",
        "aichat-lg --config unset <key>",
        tr(
            "Reset a setting back to default / null",
            "将配置项恢复默认值或设为 null"
        )
    );
    println!(
        "  {:<44} {}",
        "REPL: .config / .set --save <key> <val>",
        tr(
            "Same commands work inside REPL (keybindings/editor hot-reload)",
            "在 REPL 交互模式中同样可用（键位/编辑器修改即时生效）"
        )
    );

    println!(
        "\n{}",
        tr(
            "2. Recommended Presets (`aichat-lg --config preset <name>`):",
            "2. 推荐配置方案（可直接执行 `aichat-lg --config preset <方案名>` 一键应用）："
        )
    );
    for preset in CONFIG_PRESETS {
        let pairs: Vec<String> = preset
            .settings
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        println!("  • {:<10} ({})", preset.id, preset.name());
        println!("    {}: {}", tr("Effect", "效果"), preset.summary());
        println!("    {}: {}", tr("Sets", "包含"), pairs.join(", "));
    }

    println!(
        "\n{}",
        tr(
            "3. Config Groups (`aichat-lg --config help <group>` or `<key>` for details):",
            "3. 配置分组（执行 `aichat-lg --config help <分组名>` 或 `<配置键>` 查看推荐与效果）："
        )
    );
    for group in ConfigGroup::ALL {
        let keys: Vec<&str> = CONFIG_SPECS
            .iter()
            .filter(|s| s.group == group)
            .map(|s| s.key)
            .collect();
        println!("  [{:<10}] {}:", group.id(), group.label());
        println!("    {}", keys.join(", "));
    }

    println!("\n{}", tr("4. Quick Examples:", "4. 快捷示例："));
    println!(
        "  aichat-lg --config help llm                 # {}",
        tr(
            "View LLM settings, effects & recommendations",
            "查看 LLM 分组参数效果与推荐"
        )
    );
    println!(
        "  aichat-lg --config help temperature         # {}",
        tr(
            "View detail card for `temperature`",
            "查看 temperature 单项详细说明"
        )
    );
    println!(
        "  aichat-lg --config help all                 # {}",
        tr(
            "Print complete reference of all config keys",
            "打印全部配置项完整手册"
        )
    );
    println!(
        "  aichat-lg --config preset daily             # {}",
        tr(
            "Apply daily terminal recommended settings",
            "一键应用日常终端推荐配置"
        )
    );
    println!(
        "  aichat-lg --config set wrap auto            # {}",
        tr("Enable auto line wrapping", "开启终端宽度自适应换行")
    );
    println!("  aichat-lg --config set document_loaders.pdf 'pdftotext $1 -'");
    println!(
        "\n{}",
        tr(
            "Need a full zero-doc walkthrough (providers, models, REPL, workflows)? Run `aichat-lg --guide`.",
            "想不查文档直接上手全部功能（供应商、模型、REPL、工作流）？运行 `aichat-lg --guide`。"
        )
    );
}

fn print_config_group_help(config: &Config, group: ConfigGroup) {
    println!("\n[{} — {}]", group.id(), group.label());
    for spec in CONFIG_SPECS.iter().filter(|s| s.group == group) {
        let current = config
            .get_setting_display(spec.key)
            .unwrap_or_else(|| "null".into());
        let env_tag = if env::var(spec.env_name()).is_ok() {
            format!(" [env: {}]", spec.env_name())
        } else {
            String::new()
        };
        println!(
            "  • {}  ({})  {}: {}{}",
            spec.key,
            kind_hint(spec),
            tr("current", "当前"),
            current,
            env_tag
        );
        if let Some(g) = get_config_guidance(spec.key) {
            println!("    {}: {}", tr("Effect", "效果"), g.effect());
            println!("    {}: {}", tr("Recommend", "推荐"), g.recommend());
            println!(
                "    {}: {}",
                tr("Example", "示例"),
                format_example_cmd(spec, g)
            );
        } else {
            println!("    {}: {}", tr("Description", "说明"), spec.desc());
        }
    }
}

fn print_config_key_help(config: &Config, spec: &ConfigSpec) {
    let current = config
        .get_setting_display(spec.key)
        .unwrap_or_else(|| "null".into());
    let env_name = spec.env_name();
    let env_status = if env::var(&env_name).is_ok() {
        tr(
            "SET (overrides config.yaml)",
            "已设置（将覆盖 config.yaml）",
        )
    } else {
        tr("not set", "未设置")
    };

    println!("=== {} [{}] ===", spec.key, spec.group.label());
    println!("  {:<14} {}", tr("Summary:", "简介："), spec.desc());
    println!(
        "  {:<14} {}",
        tr("Type / Values:", "取值类型："),
        kind_hint(spec)
    );
    println!("  {:<14} {}", tr("Current:", "当前值："), current);
    println!(
        "  {:<14} {} ({})",
        tr("Env Var:", "环境变量："),
        env_name,
        env_status
    );
    if let Some(g) = get_config_guidance(spec.key) {
        println!("  {:<14} {}", tr("Effect:", "效果说明："), g.effect());
        println!(
            "  {:<14} {}",
            tr("Recommended:", "推荐设置："),
            g.recommend()
        );
        println!(
            "  {:<14} {}",
            tr("CLI Example:", "命令行示例："),
            format_example_cmd(spec, g)
        );
        if spec.runtime_supported {
            println!(
                "  {:<14} .set --save {} {}",
                tr("REPL Example:", "REPL 示例："),
                spec.key,
                g.example
            );
        }
    }
    println!(
        "  {:<14} aichat-lg --config unset {}",
        tr("Reset:", "恢复默认："),
        spec.key
    );
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CustomPreset {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub settings: IndexMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct PresetSummary {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub settings: Vec<(String, String)>,
    pub builtin: bool,
}

fn validate_preset_name(name: &str) -> Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains(':')
    {
        bail!(
            "{} '{name}'",
            tr("Invalid preset name:", "无效的预设名称：")
        );
    }
    Ok(trimmed.to_string())
}

pub fn list_custom_presets() -> Vec<(String, CustomPreset)> {
    let mut out = Vec::new();
    let Ok(rd) = read_dir(Config::presets_dir()) else {
        return out;
    };
    for entry in rd.flatten() {
        let file_name = entry.file_name();
        let Some(id) = file_name
            .to_string_lossy()
            .strip_suffix(".yaml")
            .map(|s| s.to_string())
        else {
            continue;
        };
        if find_config_preset(&id).is_some() {
            continue;
        }
        if let Ok(raw) = read_to_string(entry.path()) {
            if let Ok(preset) = serde_yaml::from_str::<CustomPreset>(&raw) {
                out.push((id, preset));
            }
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

pub fn list_all_presets() -> Vec<PresetSummary> {
    let mut out: Vec<PresetSummary> = CONFIG_PRESETS
        .iter()
        .map(|p| PresetSummary {
            id: p.id.to_string(),
            name: p.name().to_string(),
            summary: p.summary().to_string(),
            settings: p
                .settings
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            builtin: true,
        })
        .collect();
    for (id, custom) in list_custom_presets() {
        let summary = if custom.description.is_empty() {
            format!(
                "{} ({} {})",
                tr("Custom saved preset", "用户自定义预设"),
                custom.settings.len(),
                tr("setting(s)", "项配置")
            )
        } else {
            custom.description.clone()
        };
        out.push(PresetSummary {
            id: id.clone(),
            name: id,
            summary,
            settings: custom.settings.into_iter().collect(),
            builtin: false,
        });
    }
    out
}

fn find_any_preset(id: &str) -> Result<PresetSummary> {
    if let Some(p) = find_config_preset(id) {
        return Ok(PresetSummary {
            id: p.id.to_string(),
            name: p.name().to_string(),
            summary: p.summary().to_string(),
            settings: p
                .settings
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            builtin: true,
        });
    }
    let valid_id = validate_preset_name(id)?;
    let path = Config::preset_file(&valid_id);
    if path.exists() {
        let raw = read_to_string(&path)
            .with_context(|| format!("Failed to read preset '{}'", path.display()))?;
        let custom: CustomPreset = serde_yaml::from_str(&raw)
            .with_context(|| format!("Invalid preset YAML at '{}'", path.display()))?;
        let summary = if custom.description.is_empty() {
            tr("Custom saved preset", "用户自定义预设").to_string()
        } else {
            custom.description
        };
        return Ok(PresetSummary {
            id: valid_id.clone(),
            name: valid_id,
            summary,
            settings: custom.settings.into_iter().collect(),
            builtin: false,
        });
    }
    let ids: Vec<String> = list_all_presets().into_iter().map(|p| p.id).collect();
    bail!(
        "{} '{id}'. {}: {}",
        tr("Unknown preset:", "未知的预设方案："),
        tr("Available presets", "可用方案"),
        ids.join(", ")
    )
}

pub fn apply_config_preset(config: &GlobalConfig, preset_arg: Option<&str>) -> Result<()> {
    let all_presets = list_all_presets();
    let preset = match preset_arg {
        Some(name) => find_any_preset(name)?,
        None => {
            if !*IS_STDOUT_TERMINAL {
                println!(
                    "{}\n",
                    tr(
                        "Available presets (apply with `aichat-lg --config preset <name>`):",
                        "可用的配置预设方案（执行 `aichat-lg --config preset <方案名>` 一键应用）："
                    )
                );
                for p in &all_presets {
                    let tag = if p.builtin {
                        tr("built-in", "内置")
                    } else {
                        tr("custom", "自定义")
                    };
                    let pairs: Vec<String> =
                        p.settings.iter().map(|(k, v)| format!("{k}={v}")).collect();
                    println!("  • {:<12} [{tag}] ({})", p.id, p.name);
                    println!("    {}", p.summary);
                    println!("    {}\n", pairs.join(", "));
                }
                return Ok(());
            }

            let cancel_label = tr("← Cancel", "← 取消").to_string();
            let mut options: Vec<String> = all_presets
                .iter()
                .map(|p| {
                    let tag = if p.builtin {
                        tr("built-in", "内置")
                    } else {
                        tr("custom", "自定义")
                    };
                    format!("{:<12} [{}] — {} ({})", p.id, tag, p.name, p.summary)
                })
                .collect();
            options.push(cancel_label.clone());

            let choice = match Select::new(
                tr(
                    "Select a configuration preset to preview & apply:",
                    "选择一个配置预设方案（确认后自动写入 config.yaml）：",
                ),
                options,
            )
            .prompt()
            {
                Ok(v) => v,
                Err(inquire::InquireError::OperationCanceled)
                | Err(inquire::InquireError::OperationInterrupted) => return Ok(()),
                Err(e) => return Err(e.into()),
            };

            if choice == cancel_label {
                return Ok(());
            }

            let id = choice.split_whitespace().next().unwrap_or_default();
            find_any_preset(id)?
        }
    };

    if preset.settings.is_empty() {
        bail!(
            "{} '{}'",
            tr("Preset has no settings:", "该预设方案为空："),
            preset.id
        );
    }

    println!("\n[{} — {}]", preset.id, preset.name);
    println!("  {}: {}", tr("Effect", "效果"), preset.summary);
    println!("  {}:", tr("Changes to apply", "将写入以下配置"));
    {
        let cfg = config.read();
        for (k, v) in &preset.settings {
            let cur = cfg.get_setting_display(k).unwrap_or_else(|| "null".into());
            println!("    {k:<22} {cur} -> {v}");
        }
    }

    if preset_arg.is_none() && *IS_STDOUT_TERMINAL {
        let ok = localized_confirm(
            tr(
                "Apply and save these settings to config.yaml?",
                "确认应用并保存以上设置到 config.yaml？",
            ),
            true,
        )
        .prompt()?;
        if !ok {
            println!("{}", tr("Canceled.", "已取消。"));
            return Ok(());
        }
    }

    for (k, v) in &preset.settings {
        Config::apply_and_persist_setting(config, k, v, true)?;
    }

    println!(
        "✓ {} '{}' ({}).",
        tr("Applied preset", "已应用预设方案"),
        preset.id,
        preset.name
    );
    Ok(())
}

pub fn save_current_as_preset(
    config: &GlobalConfig,
    name_arg: Option<&str>,
    desc_arg: Option<&str>,
) -> Result<()> {
    let interactive = *IS_STDOUT_TERMINAL && (name_arg.is_none() || desc_arg.is_none());

    let name = match name_arg {
        Some(n) => {
            let valid = validate_preset_name(n)?;
            if find_config_preset(&valid).is_some() {
                bail!(
                    "{} '{valid}'",
                    tr(
                        "Cannot overwrite built-in preset name:",
                        "不能覆盖内置预设名称："
                    )
                );
            }
            valid
        }
        None => {
            if !*IS_STDOUT_TERMINAL {
                bail!(
                    "{}",
                    tr(
                        "Saving preset without a name requires a TTY. Pass `aichat-lg --config save-preset <NAME>`.",
                        "非交互环境请指定预设名称：`aichat-lg --config save-preset <方案名>`。"
                    )
                );
            }
            let input = Text::new(tr(
                "Preset name (e.g. work, local-llm, writing):",
                "输入预设方案名称（如 work、local-llm、writing）：",
            ))
            .with_validator(|s: &str| match validate_preset_name(s) {
                Err(_) => Ok(Validation::Invalid(
                    tr("Invalid preset name", "无效的预设名称").into(),
                )),
                Ok(valid) if find_config_preset(&valid).is_some() => Ok(Validation::Invalid(
                    tr("Reserved built-in preset name", "该名称为内置预设保留名").into(),
                )),
                Ok(_) => Ok(Validation::Valid),
            })
            .prompt()?;
            validate_preset_name(&input)?
        }
    };

    let preset_path = Config::preset_file(&name);
    if preset_path.exists() && interactive {
        let overwrite = localized_confirm(
            &format!(
                "{} '{name}'?",
                tr("Preset already exists. Overwrite", "预设已存在，是否覆盖")
            ),
            false,
        )
        .prompt()?;
        if !overwrite {
            println!("{}", tr("Canceled.", "已取消。"));
            return Ok(());
        }
    }

    let description = match desc_arg {
        Some(d) => d.trim().to_string(),
        None if interactive => Text::new(tr(
            "Short description (optional):",
            "简短说明（可选，直接回车跳过）：",
        ))
        .prompt()?
        .trim()
        .to_string(),
        None => String::new(),
    };

    let cfg = config.read().clone();
    let default_cfg = Config::default();
    let mut scalar_specs: Vec<&'static ConfigSpec> = Vec::new();
    let mut all_current: IndexMap<String, String> = IndexMap::new();
    let mut modified_only: IndexMap<String, String> = IndexMap::new();

    for spec in CONFIG_SPECS {
        if spec.kind == ConfigValueKind::Map {
            continue;
        }
        let Some(cur_val) = cfg.get_setting_raw_value(spec.key) else {
            continue;
        };
        if spec.key == "model" && cur_val.is_empty() {
            continue;
        }
        scalar_specs.push(spec);
        all_current.insert(spec.key.to_string(), cur_val.clone());

        let def_val = default_cfg
            .get_setting_raw_value(spec.key)
            .unwrap_or_default();
        // Treat auto-detected terminal theme or NO_COLOR-forced highlight=false as unmodified
        // when config.yaml has no explicit override for them.
        if spec.key == "theme" && cur_val != "null" && cur_val != "auto" {
            let explicit_theme = read_to_string(Config::config_file())
                .ok()
                .and_then(|raw| Config::read_top_level_scalar(&raw, "theme"));
            if explicit_theme.is_none() {
                continue;
            }
        }
        if spec.key == "highlight" && *NO_COLOR && cur_val == "false" {
            let explicit_hl = read_to_string(Config::config_file())
                .ok()
                .and_then(|raw| Config::read_top_level_scalar(&raw, "highlight"));
            if explicit_hl.is_none() {
                continue;
            }
        }
        if cur_val != def_val {
            modified_only.insert(spec.key.to_string(), cur_val);
        }
    }

    let selected_settings: IndexMap<String, String> = if interactive {
        let opt_modified = format!(
            "{} ({} {})",
            tr(
                "Modified settings only (recommended)",
                "仅保存与默认值不同的配置项（推荐）"
            ),
            modified_only.len(),
            tr("item(s)", "项")
        );
        let opt_pick = tr(
            "Choose specific settings (multi-select)",
            "自定义勾选要包含的配置项（多选）",
        )
        .to_string();
        let opt_all = format!(
            "{} ({} {})",
            tr("All scalar settings snapshot", "保存全部标量配置快照"),
            all_current.len(),
            tr("item(s)", "项")
        );

        let scope = Select::new(
            tr(
                "Which settings should be saved in this preset?",
                "选择要保存到预设的配置范围：",
            ),
            vec![opt_modified.clone(), opt_pick.clone(), opt_all],
        )
        .prompt()?;

        if scope == opt_modified {
            if modified_only.is_empty() {
                println!(
                    "{}",
                    warning_text(tr(
                        "No settings differ from defaults; falling back to multi-select.",
                        "当前没有修改过任何默认项，已切换到手动多选。"
                    ))
                );
                pick_preset_settings_multi(&scalar_specs, &all_current, &modified_only)?
            } else {
                modified_only
            }
        } else if scope == opt_pick {
            pick_preset_settings_multi(&scalar_specs, &all_current, &modified_only)?
        } else {
            all_current
        }
    } else if !modified_only.is_empty() {
        modified_only
    } else {
        all_current
    };

    if selected_settings.is_empty() {
        bail!(
            "{}",
            tr(
                "No settings selected; preset was not saved.",
                "未选择任何配置项，已取消保存预设。"
            )
        );
    }

    let custom_preset = CustomPreset {
        description,
        settings: selected_settings,
    };
    let yaml_text =
        serde_yaml::to_string(&custom_preset).with_context(|| "Failed to serialize preset YAML")?;
    ensure_parent_exists(&preset_path)?;
    std::fs::write(&preset_path, yaml_text)
        .with_context(|| format!("Failed to write preset to '{}'", preset_path.display()))?;

    println!(
        "✓ {} '{name}' ({} {}) -> '{}'.",
        tr("Saved preset", "已保存预设方案"),
        custom_preset.settings.len(),
        tr("setting(s)", "项配置"),
        preset_path.display()
    );
    println!(
        "  {}: aichat-lg --config preset {name}",
        tr("Apply anytime with", "随时一键应用")
    );
    Ok(())
}

fn pick_preset_settings_multi(
    scalar_specs: &[&'static ConfigSpec],
    all_current: &IndexMap<String, String>,
    modified_only: &IndexMap<String, String>,
) -> Result<IndexMap<String, String>> {
    let mut labels = Vec::new();
    let mut keys = Vec::new();
    let mut default_indices = Vec::new();

    for spec in scalar_specs {
        let Some(val) = all_current.get(spec.key) else {
            continue;
        };
        if modified_only.contains_key(spec.key) {
            default_indices.push(keys.len());
        }
        labels.push(format!("{:<22} = {}  — {}", spec.key, val, spec.desc()));
        keys.push(spec.key);
    }

    let picked = MultiSelect::new(
        tr(
            "Select settings to save (Space to toggle, Enter to confirm):",
            "勾选要保存到预设的配置项（空格勾选/取消，回车确认）：",
        ),
        labels.clone(),
    )
    .with_default(&default_indices)
    .with_validator(|list: &[ListOption<&String>]| {
        if list.is_empty() {
            Ok(Validation::Invalid(
                tr("Select at least one setting", "至少需要选择一项配置").into(),
            ))
        } else {
            Ok(Validation::Valid)
        }
    })
    .prompt()?;

    let picked_set: HashSet<String> = picked.into_iter().collect();
    let mut out = IndexMap::new();
    for (idx, label) in labels.iter().enumerate() {
        if picked_set.contains(label) {
            let k = keys[idx];
            if let Some(v) = all_current.get(k) {
                out.insert(k.to_string(), v.clone());
            }
        }
    }
    Ok(out)
}

pub fn delete_config_preset(preset_arg: Option<&str>) -> Result<()> {
    let custom = list_custom_presets();
    if custom.is_empty() {
        bail!(
            "{}",
            tr(
                "No custom presets found to delete.",
                "没有可删除的自定义预设方案。"
            )
        );
    }

    let targets: Vec<String> = match preset_arg {
        Some(name) => {
            if find_config_preset(name).is_some() {
                bail!(
                    "{} '{name}'",
                    tr("Cannot delete built-in preset:", "内置预设方案不可删除：")
                );
            }
            let valid = validate_preset_name(name)?;
            if !custom.iter().any(|(id, _)| id == &valid) {
                bail!(
                    "{} '{valid}'",
                    tr("Custom preset not found:", "未找到自定义预设：")
                );
            }
            vec![valid]
        }
        None => {
            if !*IS_STDOUT_TERMINAL {
                bail!(
                    "{}",
                    tr(
                        "Interactive preset deletion requires a TTY. Pass `aichat-lg --config delete-preset <NAME>`.",
                        "交互式删除预设需要终端 TTY，请使用 `aichat-lg --config delete-preset <方案名>`。"
                    )
                );
            }
            let ids: Vec<String> = custom.into_iter().map(|(id, _)| id).collect();
            let picked = MultiSelect::new(
                tr(
                    "Select custom preset(s) to delete (Space to toggle, Enter to confirm):",
                    "选择要删除的自定义预设（空格勾选，回车确认）：",
                ),
                ids,
            )
            .with_validator(|list: &[ListOption<&String>]| {
                if list.is_empty() {
                    Ok(Validation::Invalid(
                        tr("Select at least one preset", "至少需要选择一个预设").into(),
                    ))
                } else {
                    Ok(Validation::Valid)
                }
            })
            .prompt()?;
            if !super::manage::confirm_delete_interactive(tr("preset(s)", "个预设"), &picked)? {
                return Ok(());
            }
            picked
        }
    };

    for id in &targets {
        let path = Config::preset_file(id);
        remove_file(&path)
            .with_context(|| format!("Failed to delete preset '{}'", path.display()))?;
    }

    println!(
        "✓ {}: {}",
        tr("Deleted custom preset(s)", "已删除自定义预设"),
        targets.join(", ")
    );
    Ok(())
}

pub fn print_guide(topic: Option<&str>) -> Result<()> {
    match topic.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        None | Some("overview") => {
            print_guide_overview();
            Ok(())
        }
        Some("quickstart") | Some("start") => {
            print_guide_quickstart();
            Ok(())
        }
        Some("config") | Some("settings") => {
            print_config_help_overview();
            Ok(())
        }
        Some("providers") | Some("models") => {
            print_guide_providers();
            Ok(())
        }
        Some("repl") => {
            print_guide_repl();
            Ok(())
        }
        Some("rag") => {
            print_guide_rag();
            Ok(())
        }
        Some("agent") | Some("agents") => {
            print_guide_agent();
            Ok(())
        }
        Some("macro") | Some("macros") => {
            print_guide_macro();
            Ok(())
        }
        Some("tools") | Some("tool") | Some("functions") | Some("function") => {
            print_guide_tools();
            Ok(())
        }
        Some("workflows") | Some("workflow") => {
            print_guide_workflows();
            Ok(())
        }
        Some("all") | Some("full") => {
            print_guide_quickstart();
            println!();
            print_guide_providers();
            println!();
            print_config_help_overview();
            println!();
            print_guide_repl();
            println!();
            print_guide_rag();
            println!();
            print_guide_agent();
            println!();
            print_guide_macro();
            println!();
            print_guide_tools();
            println!();
            print_guide_workflows();
            Ok(())
        }
        Some(other) => bail!(
            "{} '{other}'. {}: quickstart, providers, config, repl, rag, agent, macro, tools, workflows, all",
            tr("Unknown guide topic:", "未知的指南主题："),
            tr("Supported topics", "支持主题")
        ),
    }
}

fn print_guide_overview() {
    println!(
        "{}\n",
        tr(
            "=== aichat-lg Built-in Guide (No External Docs Needed) ===",
            "=== aichat-lg 内置速查指南（免查文档快速上手） ==="
        )
    );
    println!("{}", tr("1. First-Time Setup:", "1. 首次使用 3 步上手："));
    println!(
        "  aichat-lg --add-provider           # {}",
        tr(
            "Add API provider & auto-fetch models",
            "交互式添加模型供应商并自动拉取模型"
        )
    );
    println!(
        "  aichat-lg --set-default-model      # {}",
        tr(
            "Pick & save your default chat model",
            "模糊选择并保存默认对话模型"
        )
    );
    println!(
        "  aichat-lg --config preset daily    # {}",
        tr(
            "Apply recommended terminal settings",
            "一键应用日常终端推荐配置"
        )
    );
    println!(
        "  aichat-lg --set-language zh        # {}",
        tr(
            "Persist UI language (en / zh / auto)",
            "持久化设置界面语言（en / zh / auto）"
        )
    );

    println!("\n{}", tr("2. Everyday Usage:", "2. 日常高频用法："));
    println!(
        "  aichat-lg                          # {}",
        tr("Enter interactive Chat-REPL", "进入交互式 Chat-REPL 对话")
    );
    println!(
        "  aichat-lg \"explain rust lifetimes\" # {}",
        tr("Single-shot CMD query", "单次命令行问答")
    );
    println!(
        "  git diff | aichat-lg \"review\"      # {}",
        tr("Pipe stdin directly into LLM", "通过标准输入管道直接提问")
    );
    println!(
        "  aichat-lg -f src/ -- \"summarize\"   # {}",
        tr(
            "Attach files, dirs, URLs, or `cmd`",
            "附加文件、目录、URL 或命令输出"
        )
    );
    println!(
        "  aichat-lg -e \"find >100MB files\"   # {}",
        tr(
            "Shell assistant (execute/revise/explain/copy)",
            "自然语言生成终端命令（可执行/修改/解释/复制）"
        )
    );
    println!(
        "  aichat-lg -c \"python quicksort\"    # {}",
        tr("Output pure code only", "仅输出纯代码块")
    );
    println!(
        "  git diff --staged | aichat-lg --schema 'type:str,breaking:bool,summary:str' # {}",
        tr(
            "Structured JSON output with local Schema validation",
            "结构化 JSON 输出与本地 Schema 校验（可直连 jq 管道）"
        )
    );
    println!(
        "  cat log.txt | aichat-lg --json \"extract errors\"                            # {}",
        tr(
            "Require valid JSON output (auto-fallback & self-correct)",
            "要求输出合法 JSON（自动降级与校验重试）"
        )
    );

    println!(
        "\n{}",
        tr(
            "3. Zero-Memorization Interactive Pickers:",
            "3. 省心技巧：省略参数即可模糊选择："
        )
    );
    println!(
        "  {}",
        tr(
            "Omit the value on `-m`, `-r`, `-s`, `-a`, `--rag`, `--macro`, or `--config` to open the built-in fuzzy picker:",
            "以下参数不填具体值时，会自动打开内置模糊选择器（支持实时搜索与内容预览）："
        )
    );
    println!(
        "  aichat-lg -m                       # {}",
        tr("Fuzzy-pick a model for this run", "模糊选择本次使用的模型")
    );
    println!(
        "  aichat-lg -s                       # {}",
        tr(
            "Fuzzy-pick a saved session (search name & content)",
            "模糊选择历史会话（支持按名称/内容搜索与预览）"
        )
    );
    println!(
        "  aichat-lg --ts                     # {}",
        tr("Start a temporary session", "快速开启临时会话")
    );
    println!(
        "  aichat-lg --config                 # {}",
        tr("Open interactive config center", "打开交互式配置中心")
    );

    println!(
        "\n{}",
        tr(
            "4. Deep-Dive Topics (`aichat-lg --guide <topic>`):",
            "4. 专题指南（按需查看详情）："
        )
    );
    println!(
        "  aichat-lg --guide quickstart       # {}",
        tr(
            "Setup, shell completions & first steps",
            "初始化、Shell 补全与基础用法"
        )
    );
    println!(
        "  aichat-lg --guide providers        # {}",
        tr(
            "Manage providers, live model sync & model metadata",
            "供应商管理、模型同步与单模型能力微调"
        )
    );
    println!(
        "  aichat-lg --guide config           # {}",
        tr(
            "`--config` commands, presets & recommendations",
            "`--config` 命令、推荐预设与分组总览"
        )
    );
    println!(
        "  aichat-lg --guide repl             # {}",
        tr(
            "REPL dot-commands, hotkeys, .undo/.rewind & .set --save",
            "REPL 点命令、快捷键、回退与持久化设置"
        )
    );
    println!(
        "  aichat-lg --guide rag              # {}",
        tr(
            "RAG knowledge base step-by-step & reranker vs RRF",
            "RAG 知识库手把手教程与 Reranker / RRF 说明"
        )
    );
    println!(
        "  aichat-lg --guide agent            # {}",
        tr(
            "AI Agent step-by-step (create, configure, variables & tools)",
            "智能体 (Agent) 创建、配置、变量与工具教程"
        )
    );
    println!(
        "  aichat-lg --guide macro            # {}",
        tr(
            "Macro step-by-step (reusable workflows & dry-run)",
            "宏 (Macro) 工作流编写、交互填参与预览教程"
        )
    );
    println!(
        "  aichat-lg --guide tools            # {}",
        tr(
            "Function calling & tools guide (functions/tools/ zero-build workspace)",
            "工具/函数调用配置指南（functions/tools/ 零构建双轨工作区）"
        )
    );
    println!(
        "  aichat-lg --guide workflows        # {}",
        tr(
            "When to use Role vs Session vs RAG vs Agent vs Macro",
            "Role / Session / RAG / Agent / Macro 选型对比与总览"
        )
    );
    println!(
        "  aichat-lg --guide all              # {}",
        tr("Print all guide sections at once", "一次性打印全部指南内容")
    );
    println!(
        "  aichat-lg --config help <key|grp>  # {}",
        tr(
            "Inspect effect & recommendation for any config key",
            "查看任意配置项或分组的效果与推荐值"
        )
    );
}

fn print_guide_quickstart() {
    println!(
        "{}\n",
        tr(
            "=== Quick Start & Shell Setup ===",
            "=== 快速开始与 Shell 集成 ==="
        )
    );
    println!(
        "  1) {}",
        tr(
            "Add a provider (OpenAI, Claude, Gemini, Ollama, LM Studio, DeepSeek, etc.):",
            "添加模型供应商（支持 OpenAI、Claude、Gemini、Ollama、LM Studio、DeepSeek 等）："
        )
    );
    println!("     aichat-lg --add-provider");
    println!(
        "  2) {}",
        tr("Choose your default model:", "设置默认模型：")
    );
    println!("     aichat-lg --set-default-model");
    println!(
        "  3) {}",
        tr(
            "Apply a curated config preset or open interactive config center:",
            "一键应用推荐配置，或打开交互式配置中心微调："
        )
    );
    println!("     aichat-lg --config preset daily");
    println!("     aichat-lg --config");
    println!(
        "  4) {}",
        tr(
            "Enable Tab completion (PowerShell & Zsh also trigger the fuzzy picker on Tab!):",
            "开启 Shell 自动补全（PowerShell 与 Zsh 按 Tab 可直接唤起模糊选择器）："
        )
    );
    println!("     aichat-lg --completions pwsh       # PowerShell");
    println!("     aichat-lg --completions bash       # Bash");
    println!("     aichat-lg --completions zsh        # Zsh");
    println!("     aichat-lg --completions fish       # Fish");
    println!("     aichat-lg --completions nu         # Nushell");
}

fn print_guide_providers() {
    println!(
        "{}\n",
        tr(
            "=== Provider & Model Management (No YAML Editing Needed) ===",
            "=== 供应商与模型管理（免手改 config.yaml） ==="
        )
    );
    println!(
        "  aichat-lg --add-provider [TYPE]        # {}",
        tr(
            "Add provider & pull live models",
            "添加新供应商并自动拉取可用模型"
        )
    );
    println!(
        "  aichat-lg --update-provider [NAME]     # {}",
        tr(
            "Edit API base/key, proxy, timeout, org/region",
            "修改地址、密钥、代理、超时及平台专属字段"
        )
    );
    println!(
        "  aichat-lg --delete-provider [NAME]     # {}",
        tr(
            "Delete provider(s) with confirmation",
            "交互多选删除供应商（带二次确认）"
        )
    );
    println!(
        "  aichat-lg --list-providers             # {}",
        tr("List configured provider names", "列出所有已配置供应商")
    );
    println!(
        "  aichat-lg --update-models [PROVIDER]   # {}",
        tr(
            "Fetch & merge live models (keeps custom metadata)",
            "拉取并智能合并远端模型（保留自定义元数据）"
        )
    );
    println!(
        "  aichat-lg --update-all-models          # {}",
        tr(
            "Refresh models across all configured providers",
            "批量拉取更新所有供应商模型"
        )
    );
    println!(
        "  aichat-lg --update-model [MODEL]       # {}",
        tr(
            "Tune context window, vision, function calling, type",
            "微调单个模型的上下文长度、视觉、工具调用、类型"
        )
    );
    println!(
        "  aichat-lg --delete-model [MODEL]       # {}",
        tr("Delete configured model(s)", "删除不再需要的模型")
    );
    println!(
        "  aichat-lg --set-default-model [MODEL]  # {}",
        tr("Persist default chat model", "设置并保存默认对话模型")
    );
    println!(
        "  aichat-lg --sync-models                # {}",
        tr(
            "Refresh built-in cloud model metadata from models.yaml",
            "从远端同步内置模型元数据"
        )
    );
    println!(
        "\n  {}",
        tr(
            "Note: Every write is atomic and preserves all comments in config.yaml.",
            "提示：所有配置写入均采用原子写入，完整保留 config.yaml 中的注释与格式。"
        )
    );
}

fn print_guide_repl() {
    println!(
        "{}\n",
        tr(
            "=== REPL Mode Shortcuts & Dot Commands ===",
            "=== REPL 交互模式快捷键与点命令 ==="
        )
    );
    println!("{}", tr("Shortcuts:", "常用快捷键："));
    println!(
        "  Tab / Shift+Tab   {}",
        tr(
            "Autocomplete commands, models, roles, sessions, config keys & local file paths",
            "自动补全命令、模型、角色、会话、配置项与本地文件路径"
        )
    );
    println!(
        "  Ctrl+J / Ctrl+Enter {}",
        tr("Insert newline in prompt", "在输入框内换行")
    );
    println!(
        "  ::: ... :::       {}",
        tr("Multi-line input block", "进入与结束多行输入模式")
    );
    println!(
        "  Ctrl+O            {}",
        tr(
            "Open current input buffer in external editor",
            "用外部编辑器编辑当前输入内容"
        )
    );
    println!(
        "  Ctrl+C / Ctrl+D   {}",
        tr(
            "Cancel streaming response / Exit REPL",
            "中断当前生成 / 退出 REPL"
        )
    );

    println!(
        "\n{}",
        tr(
            "High-Value Dot Commands (omit args to open fuzzy picker):",
            "高频点命令（多数支持省略参数直接弹出模糊选择器）："
        )
    );
    println!(
        "  .config [help|preset|list|set...]  # {}",
        tr(
            "Interactive config center or direct config commands",
            "交互式配置中心或直接读写持久化配置"
        )
    );
    println!(
        "  .guide [topic]                     # {}",
        tr(
            "Show this built-in guide inside REPL",
            "在 REPL 内随时查看本速查指南"
        )
    );
    println!(
        "  .set [--save] <key> <value>        # {}",
        tr(
            "Change runtime setting; add `--save` to persist to config.yaml",
            "修改当前设置；加 `--save` 同步保存到 config.yaml"
        )
    );
    println!(
        "  .set                               # {}",
        tr(
            "Fuzzy-pick any setting & edit with live guidance",
            "模糊选择任意配置项并带推荐提示交互修改"
        )
    );
    println!(
        "  .model [name]                      # {}",
        tr(
            "Switch model (fuzzy picker if omitted)",
            "切换模型（省略参数则模糊选择）"
        )
    );
    println!(
        "  .role [name] / .prompt <text>      # {}",
        tr(
            "Switch role or set temporary system prompt",
            "切换角色或设置临时系统提示词"
        )
    );
    println!(
        "  .session [name] / .save session    # {}",
        tr("Start/switch or save session", "开启/切换或保存会话")
    );
    println!(
        "  .undo / .rewind / .retry / .clear  # {}",
        tr(
            "Undo last turn, jump back to any turn, retry, or clear",
            "撤销上一轮、可视化回退到任意轮、重试或清空"
        )
    );
    println!(
        "  .file <path|url|`cmd`|%%> -- <q>   # {}",
        tr(
            "Attach files/URLs/command output/last reply (Tab completes paths)",
            "附加文件/URL/命令输出/上一条回复（支持路径补全）"
        )
    );
    println!(
        "  .copy / .info / .help / .exit      # {}",
        tr(
            "Copy last reply, inspect state, show help, exit",
            "复制上次回复、查看状态、帮助、退出"
        )
    );
}

fn print_guide_rag() {
    println!(
        "{}\n",
        tr(
            "=== RAG Knowledge Base Walkthrough (Chat with Local Docs & Web) ===",
            "=== RAG 知识库上手教程（基于本地文档/网页精准问答） ==="
        )
    );
    println!(
        "{}",
        tr(
            "What is RAG? It splits your files/URLs into chunks, embeds them locally into a reusable index, and retrieves relevant snippets before answering.",
            "什么是 RAG？把本地文件、目录或网页切分并向量化存档；提问时自动检索最相关片段再交给大模型回答，大幅减少幻觉。"
        )
    );
    println!(
        "\n{}",
        tr("1. Prerequisites (1-time):", "1. 前置准备（只需一次）：")
    );
    println!(
        "  • {}",
        tr(
            "Ensure at least one model has `type: embedding` (run `aichat-lg --update-models` or `--update-model`).",
            "确保已配置至少一个 `type: embedding` 嵌入模型（可运行 `aichat-lg --update-models` 自动识别或 `--update-model` 修改类型）。"
        )
    );
    println!(
        "  • {}",
        tr(
            "Optional Reranker: if you have a `type: reranker` model, RAG asks whether to enable it; otherwise Vector + CJK-aware BM25 RRF fusion is used automatically.",
            "可选 Reranker（重排模型）：若有 `type: reranker` 模型，建库向导会提示选择；未配置时自动采用「向量 + 中英文 BM25 的 RRF 混合融合」，无需强制配置。"
        )
    );
    println!("\n{}", tr("2. Quickest Way to Start:", "2. 3 步快速上手："));
    println!(
        "  aichat-lg --rag                        # {}",
        tr(
            "Pick an existing RAG, create a new named RAG, or start a temp RAG",
            "交互选择已有知识库、新建命名知识库，或开启临时知识库"
        )
    );
    println!(
        "  aichat-lg --add-rag [NAME]             # {}",
        tr(
            "Guided wizard to create & index a new named RAG",
            "向导式创建新的持久化 RAG 知识库"
        )
    );
    println!(
        "  aichat-lg --rag docs --init-rag -f ./docs  # {}",
        tr(
            "Non-interactive script/CI build from files or dirs",
            "非交互一键建库（适合脚本/自动化）"
        )
    );
    println!(
        "  aichat-lg --rag docs \"summarize API\"  # {}",
        tr(
            "Single-shot query against an existing RAG",
            "单次命令行基于已有知识库提问"
        )
    );
    println!(
        "\n{}",
        tr(
            "3. Useful Commands Inside RAG REPL:",
            "3. 进入 RAG 后的高频点命令："
        )
    );
    println!(
        "  .sources rag                           # {}",
        tr(
            "Inspect exact files/chunks cited in last answer",
            "查看上一条回答引用的具体文件与分块"
        )
    );
    println!(
        "  .edit rag-docs                         # {}",
        tr(
            "Add or remove source files/URLs and incrementally re-index",
            "增删文档/网址来源并增量更新索引"
        )
    );
    println!(
        "  .rebuild rag                           # {}",
        tr(
            "Full re-index after local files changed",
            "文档内容变更后强制全量重建索引"
        )
    );
    println!(
        "  .set rag_reranker_model <id|null>      # {}",
        tr(
            "Toggle reranker on/off at runtime (add `--save` to persist)",
            "运行时开启/关闭重排模型（加 `--save` 持久化）"
        )
    );
    println!(
        "  .set rag_top_k 8 / .set rag_min_score 0.2  # {}",
        tr(
            "Tune recall count and minimum relevance filter",
            "调整召回片段数与最低相关性过滤阈值"
        )
    );
    println!(
        "  .exit rag                              # {}",
        tr("Leave RAG mode", "退出 RAG 知识库模式")
    );
}

fn print_guide_agent() {
    println!(
        "{}\n",
        tr(
            "=== AI Agent Walkthrough (Instructions + Tools + Private RAG) ===",
            "=== 智能体 (Agent) 上手教程（专属人设 + 专用工具 + 专属知识库） ==="
        )
    );
    println!(
        "{}",
        tr(
            "What is an Agent? Unlike a simple Role (prompt only), an Agent bundles system instructions, optional template variables, conversation starters, private RAG docs, and isolated sessions/tools.",
            "什么是 Agent？相比普通 Role（仅提示词），Agent 把「系统指令 + 参数变量 + 开场白 + 专属工具 + 专属知识库 + 隔离会话」打包成独立可复用助手。"
        )
    );
    println!("\n{}", tr("1. Create & Launch:", "1. 创建与启动："));
    println!(
        "  aichat-lg --add-agent [NAME]           # {}",
        tr(
            "Interactive wizard: creates functions/agents/<name>/index.yaml",
            "向导式创建新智能体（自动生成 functions/agents/<名>/index.yaml）"
        )
    );
    println!(
        "  aichat-lg -a                           # {}",
        tr(
            "Fuzzy-pick an agent (guides creation if none exist yet)",
            "模糊选择并启动智能体（暂无时会引导创建第一个）"
        )
    );
    println!(
        "  aichat-lg -a coder -s proj1            # {}",
        tr(
            "Launch agent 'coder' with an isolated session 'proj1'",
            "启动智能体并挂载专属隔离会话"
        )
    );
    println!(
        "  aichat-lg --update-agent-config [NAME] # {}",
        tr(
            "Tune agent model, temperature, use_tools, prelude & default variables",
            "配置该智能体专属模型、温度、工具白名单、默认会话与默认变量"
        )
    );
    println!(
        "\n{}",
        tr(
            "2. Commands Inside Agent REPL:",
            "2. 进入智能体后的高频点命令："
        )
    );
    println!(
        "  .starter [N]                           # {}",
        tr(
            "List or run preset conversation starter #N",
            "查看或一键发送第 N 条预设开场白"
        )
    );
    println!(
        "  .info agent / .edit agent-config       # {}",
        tr(
            "Inspect agent config or edit its config.yaml",
            "查看智能体详情或编辑其 config.yaml"
        )
    );
    println!(
        "  .exit agent                            # {}",
        tr(
            "Leave agent mode (Agent is mutually exclusive with .role/.rag)",
            "退出智能体模式（智能体与普通角色/独立 RAG 互斥）"
        )
    );
}

fn print_guide_macro() {
    println!(
        "{}\n",
        tr(
            "=== Macro Walkthrough (Reusable Multi-Step Command Workflows) ===",
            "=== 宏 (Macro) 上手教程（固化多步命令与提问模板） ==="
        )
    );
    println!(
        "{}",
        tr(
            "What is a Macro? A named YAML script of REPL commands (`.set`, `.file`, `.role`, ...) and prompts with `{{var}}` placeholders. Great for repeatable tasks like code review or translation.",
            "什么是 Macro？把一串重复执行的 REPL 命令（如 `.set`、`.file`、提问文本）和 `{{变量}}` 参数保存成命名模板，随时一键复用。"
        )
    );
    println!("\n{}", tr("1. Create & Run:", "1. 创建与运行："));
    println!(
        "  aichat-lg --add-macro [NAME]           # {}",
        tr(
            "Guided wizard: define variables (`rest: true` captures trailing text) & steps",
            "向导式创建宏（定义参数变量与步骤命令，支持 `rest: true` 吸收剩余文本）"
        )
    );
    println!(
        "  aichat-lg --macro                      # {}",
        tr(
            "Fuzzy-pick a macro with step preview (missing variables prompt interactively!)",
            "模糊选择并预览步骤后执行（缺少必填变量会自动弹窗提示填写！）"
        )
    );
    println!(
        "  aichat-lg --macro translate zh \"hello\" # {}",
        tr(
            "Pass positional variables directly from CLI",
            "命令行直接按位置传入宏参数执行"
        )
    );
    println!(
        "  aichat-lg --dry-run --macro translate zh \"hi\"  # {}",
        tr(
            "Preview all interpolated steps without calling the LLM",
            "仅预览展开后的全部步骤，不真正调用模型或执行命令"
        )
    );
    println!(
        "  git diff | aichat-lg --macro review    # {}",
        tr(
            "Pipe stdin into the last macro variable",
            "通过管道把标准输入传给宏处理"
        )
    );
    println!(
        "\n{}",
        tr(
            "2. Minimal Example (`macros/translate.yaml`):",
            "2. 最小示例（`macros/translate.yaml`）："
        )
    );
    println!("  variables:");
    println!("    - name: lang");
    println!("      default: zh");
    println!("    - name: input");
    println!("      rest: true");
    println!("  steps:");
    println!("    - \".set temperature 0.2\"");
    println!("    - \"Translate the following into {{{{lang}}}}:\\n{{{{input}}}}\"");
}

fn print_guide_tools() {
    println!(
        "{}\n",
        tr(
            "=== Function Calling & AI Tools Guide ===",
            "=== 工具调用 / 函数调用 (Function Calling) 配置与使用指南 ==="
        )
    );
    println!(
        "{}",
        tr(
            "Unified zero-build workspace: place all tools inside `<config_dir>/functions/tools/` — one file per tool, live-parsed with zero build step:",
            "统一零构建工作区：所有工具直接放在 `<config_dir>/functions/tools/` 下，一工具一文件、实时解析、无需 build："
        )
    );
    println!(
        "  1) functions/tools/<name>.<py|ps1|sh|js>  — {}",
        tr(
            "[script] Script-first tool: add `# @tool` + `# @param` comments (or `/// aichat-tool` YAML block) at the top; schema is extracted automatically & stdout is captured by default (no JSON file needed).",
            "[script] 脚本优先工具：在脚本顶部写 `# @tool` + `# @param`（或 `/// aichat-tool` YAML 块），自动提取声明且默认捕获 stdout，免手写 JSON。"
        )
    );
    println!(
        "  2) functions/tools/<name>.json            — {}",
        tr(
            "[cli] Declarative CLI binding: declare params + `x_tool.command`/`cli_flags`/`cwd`/`stdin_param`; Rust invokes the target command natively with zero wrapper script.",
            "[cli] 声明式直调工具：面向现成命令行工具/脚本，填写参数与 `x_tool.command`/`cli_flags`/`cwd`/`stdin_param`，由 Rust 原生拼参直调，不生成包装脚本。"
        )
    );
    println!(
        "  3) functions/functions.json + bin/        — {}",
        tr(
            "[legacy] Read-only upstream compatibility layer for existing `sigoden/aichat` & `llm-functions` setups.",
            "[legacy] 静默只读兼容层，无缝兼容原版 `sigoden/aichat` 与 `llm-functions`。"
        )
    );
    println!(
        "\n{}",
        tr("1. Standard Workflow:", "1. 标准配置与使用流程：")
    );
    println!(
        "  Step 1) aichat-lg --add-tool [NAME]                   # {}",
        tr(
            "Choose either: (a) Bind existing CLI -> functions/tools/<name>.json, or (b) Create starter `@tool` script -> functions/tools/<name>.<ext>",
            "交互二选一：(a) 绑定现成命令 → 生成声明式 JSON；(b) 创建自定义脚本 → 生成带 `@tool` 头的单文件模板"
        )
    );
    println!(
        "  Step 2) aichat-lg --inspect-tool [NAME]               # {}",
        tr(
            "Verify tool provenance, target command/script, and the exact pure JSON Schema sent to the LLM",
            "检查工具来源、执行目标及最终发给大模型的纯 JSON Schema（不写盘）"
        )
    );
    println!(
        "  Step 3) aichat-lg --test-tool [NAME]                  # {}",
        tr(
            "Test locally with 0 tokens to verify argument mapping and returned output",
            "本地免费测试（0 Token），输入测试参数验证拼参执行与返回结果"
        )
    );
    println!(
        "  Step 4) aichat-lg --use-tools <NAME|all> \"question\"   # {}",
        tr(
            "Enable tool(s) for a single run (alias: `--tools`; omit value to pick interactively)",
            "命令行单次启用工具提问（别名 `--tools`；省略工具名则交互勾选）"
        )
    );
    println!(
        "          aichat-lg  ->  .tools  ->  ask naturally      # {}",
        tr(
            "Or manage live inside REPL (`.tools` / `.tools add` / `.tools inspect` / `.tools test` / `.tools off` / `.info tools`)",
            "或在 REPL 中用 `.tools`（/ `.tools add` / `.tools inspect` / `.tools test` / `.tools off` / `.info tools`）热重载管理"
        )
    );
    println!(
        "\n{}",
        tr(
            "2. Script Metadata Syntax (`@tool` / `/// aichat-tool`) & Runtime Contract:",
            "2. 脚本头部注解语法（`@tool` / `/// aichat-tool`）与运行契约："
        )
    );
    println!(
        "  • {}",
        tr(
            "Line-tag syntax (Python/PS1/Bash use `#`, JS uses `//`, CMD uses `REM`): `# @tool <desc>` + `# @param city: str! City` + `# @param days: int = 3 Days` + `# @param unit: str[c|f] = c Unit` + `# @param tags: list[str] Tags`.",
            "行标签语法（Python/PS1/Bash 用 `#`，JS 用 `//`，CMD 用 `REM`）：`# @tool <功能描述>` + `# @param city: str! 城市` + `# @param days: int = 3 天数` + `# @param unit: str[c|f] = c 单位` + `# @param tags: list[str] 标签`。"
        )
    );
    println!(
        "  • {}",
        tr(
            "Embedded YAML block (for complex schemas): wrap YAML between `# /// aichat-tool` and `# ///` with `description` & `parameters`.",
            "嵌入 YAML 块（适合复杂 Schema）：用 `# /// aichat-tool` 与 `# ///` 包裹 `description` 和 `parameters`。"
        )
    );
    println!(
        "  • {}",
        tr(
            "Opt-in safety: plain helper scripts without `@tool` or `/// aichat-tool` are ignored automatically. Precedence: `tools/*.json` > `@tool` scripts > legacy `functions.json`.",
            "防误扫机制：不带 `@tool` 或 `/// aichat-tool` 标记的辅助脚本会被自动忽略。优先级：`tools/*.json` > `@tool` 脚本 > 旧版 `functions.json`。"
        )
    );
    println!(
        "  • {}",
        tr(
            "Runtime I/O: `@tool` scripts receive JSON in `LLM_ARGS` (and `$1`) and can simply `print()` to stdout (or write `$LLM_OUTPUT`). `.py` targets automatically prefer sibling/parent `.venv` Python.",
            "运行输入输出：`@tool` 脚本从 `LLM_ARGS`（或 `$1`）读 JSON，直接 `print()` 输出到 stdout 即可回传（也兼容 `$LLM_OUTPUT`）；`.py` 目标自动优先使用同级/上级 `.venv` 虚拟环境。"
        )
    );
    println!(
        "\n{}",
        tr(
            "3. Management, Persistence & Troubleshooting:",
            "3. 日常管理、持久化与排错："
        )
    );
    println!(
        "  aichat-lg --dump-tools                                # {}",
        tr(
            "Print final merged LLM JSON declarations array (supports `--agent` / `--use-tools`; pipeable to `jq`)",
            "输出最终合并后发给大模型的纯 JSON 声明数组（支持配合 `--agent` / `--use-tools`，可直接管道给 `jq`）"
        )
    );
    println!(
        "  aichat-lg --list-tools / --update-tool / --delete-tool # {}",
        tr(
            "List, edit, or delete tools cleanly (one file per tool under functions/tools/)",
            "列出、编辑或删除工具（functions/tools/ 下单文件即增即删）"
        )
    );
    println!(
        "  aichat-lg --config set use_tools all                  # {}",
        tr(
            "Enable tools by default (or define group aliases via `mapping_tools`)",
            "持久化默认启用工具（也可用 `mapping_tools` 定义工具组别名）"
        )
    );
    println!(
        "  aichat-lg --doctor                                    # {}",
        tr(
            "Verify runnable targets, report script header parse warnings, and check `supports_function_calling`",
            "体检所有工具执行目标、定位脚本头部注解语法错误，并检查当前模型 `supports_function_calling`"
        )
    );
    println!(
        "  • {}",
        tr(
            "Guardrails: `max_tool_rounds` (default 8), `tool_timeout` (default 60s), `tool_error_feedback` (default true).",
            "安全护栏：`max_tool_rounds`（单轮最多 8 次调用）、`tool_timeout`（单工具 60 秒超时）、`tool_error_feedback`（报错回灌模型自纠）。"
        )
    );
}

fn print_guide_workflows() {
    println!(
        "{}\n",
        tr(
            "=== Choosing the Right Capability (Role / Session / RAG / Agent / Macro) ===",
            "=== 能力选型速查（Role / Session / RAG / Agent / Macro 怎么选？） ==="
        )
    );
    println!(
        "  • {:<10} {}",
        "Role",
        tr(
            "Reusable system prompt (+ optional model/temp/tools). Best for persona/style.",
            "复用系统提示词（+ 可选模型/温度/工具），适合固定人设或输出格式。"
        )
    );
    println!(
        "  • {:<10} {}",
        "Session",
        tr(
            "Multi-turn conversation memory with auto-compression & `.undo`/`.rewind`.",
            "多轮上下文记忆，支持自动摘要压缩与 `.undo`/`.rewind` 回退。"
        )
    );
    println!(
        "  • {:<10} {}",
        "RAG",
        tr(
            "Chat with local docs/dirs/websites via Vector + BM25 (+ optional Reranker). See `--guide rag`.",
            "挂载本地文档/目录/网页知识库问答（向量 + BM25 + 可选重排）。详见 `--guide rag`。"
        )
    );
    println!(
        "  • {:<10} {}",
        "Agent",
        tr(
            "Packaged assistant = instructions + variables + starters + tools + private RAG. See `--guide agent`.",
            "打包式专职助手 = 指令 + 变量 + 开场白 + 专用工具 + 专属知识库。详见 `--guide agent`。"
        )
    );
    println!(
        "  • {:<10} {}",
        "Macro",
        tr(
            "Repeatable multi-step REPL script with `{{var}}` arguments & `--dry-run`. See `--guide macro`.",
            "可复用多步骤 REPL 命令流，支持 `{{变量}}` 填参与 `--dry-run` 预览。详见 `--guide macro`。"
        )
    );
    println!(
        "  • {:<10} {}",
        "Tools",
        tr(
            "Single-file `@tool` scripts or declarative CLI `.json` bindings in `functions/tools/`. See `--guide tools`.",
            "在 `functions/tools/` 放带 `@tool` 头的单文件脚本或声明式直调 `.json`。详见 `--guide tools`。"
        )
    );

    println!("\n  {}", tr("Quick Commands:", "常用命令速查："));
    println!(
        "    aichat-lg --add-role [ROLE] [TEXT]     # {}",
        tr(
            "Create role (wizard or quick CLI)",
            "创建角色（向导或命令行双参快建）"
        )
    );
    println!(
        "    aichat-lg -s [NAME]                    # {}",
        tr(
            "Join/create session (fuzzy search name & content)",
            "进入或新建会话（按名称/内容模糊搜索）"
        )
    );
    println!(
        "    aichat-lg --rag / --add-rag            # {}",
        tr(
            "Pick, create, or start temp RAG (`--guide rag`)",
            "选择/新建/开启临时 RAG（详见 `--guide rag`）"
        )
    );
    println!(
        "    aichat-lg -a / --add-agent             # {}",
        tr(
            "Pick or create an Agent (`--guide agent`)",
            "选择或向导式创建智能体（详见 `--guide agent`）"
        )
    );
    println!(
        "    aichat-lg --macro / --add-macro        # {}",
        tr(
            "Pick, create, or run a Macro (`--guide macro`)",
            "选择、创建或运行宏（详见 `--guide macro`）"
        )
    );
    println!(
        "    aichat-lg --add-tool / --use-tools     # {}",
        tr(
            "Generate tool declaration & script skeleton, or enable tools (`--guide tools`)",
            "生成工具声明与脚本骨架，或启用工具调用（详见 `--guide tools`）"
        )
    );

    println!(
        "\n  {}",
        tr(
            "Structured Output & Pipeline Primitives (--json / --schema / --schema-retries):",
            "结构化输出与管道算子（--json / --schema / --schema-retries）："
        )
    );
    println!(
        "    aichat-lg --json \"...\"                 # {}",
        tr(
            "Force non-streaming valid JSON object/array on stdout (auto-fallback if native response_format is rejected)",
            "强制非流式输出合法 JSON 对象/数组到 stdout（后端拒收原生 response_format 时自动降级）"
        )
    );
    println!(
        "    aichat-lg --schema '<SPEC>' \"...\"      # {}",
        tr(
            "Validate output against file path, inline JSON Schema, or shorthand (e.g. 'type:str,breaking:bool,note?:str')",
            "按 JSON Schema 文件、内联 JSON 或速记语法（如 'type:str,breaking:bool,note?:str'）本地校验输出"
        )
    );
    println!(
        "    aichat-lg --schema-retries <N>         # {}",
        tr(
            "Max local validation self-correction retries (default: 2; errors/warnings always go to stderr)",
            "本地校验失败后的最大自纠重试次数（默认 2；告警与报错一律写入 stderr，不污染 stdout）"
        )
    );
    println!(
        "\n  {}",
        tr(
            "Semantic Exit Codes (for shell / PowerShell / CI pipelines):",
            "语义化退出码（面向 Shell / PowerShell / CI 管道）："
        )
    );
    println!(
        "    0   {}",
        tr(
            "Success (under --json/--schema, stdout is guaranteed validated single-line JSON; --dry-run prints debug preview only)",
            "成功（--json/--schema 正常模式下保证 stdout 为已校验单行 JSON；--dry-run 仅输出调试预览）"
        )
    );
    println!(
        "    1   {}",
        tr(
            "General runtime error (or --pick cancelled)",
            "通用运行时错误（或 --pick 交互取消）"
        )
    );
    println!(
        "    2   {}",
        tr(
            "Invalid CLI arguments, flag conflicts, or invalid Schema spec",
            "CLI 参数非法、参数冲突或 Schema 定义无效"
        )
    );
    println!(
        "    3   {}",
        tr(
            "Transient network / rate-limit / 5xx error (safe to backoff & retry)",
            "网络超时、429 限流或 5xx 瞬态错误（外部脚本可退避重试）"
        )
    );
    println!(
        "    4   {}",
        tr(
            "Model output failed JSON / Schema validation after retries (stdout stays empty)",
            "模型输出经重试后仍未通过 JSON / Schema 校验（stdout 保持为空）"
        )
    );
    println!(
        "    5   {}",
        tr(
            "Tool execution failed/timed out or max_tool_rounds exhausted",
            "工具执行失败/超时或触达 max_tool_rounds 上限"
        )
    );
    println!(
        "    130 {}",
        tr(
            "Interrupted by Ctrl+C / SIGINT",
            "用户中断（Ctrl+C / SIGINT）"
        )
    );

    println!(
        "\n  {}",
        tr(
            "Local OpenAI-Compatible API Server & Web UI:",
            "内置 OpenAI 兼容 API 服务与 Web 界面："
        )
    );
    println!(
        "    aichat-lg --serve [ADDR]               # {}",
        tr(
            "Serves /v1/chat/completions, /playground & /arena",
            "启动本地 API、Playground 与模型对比 Arena"
        )
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_every_config_spec_has_guidance() {
        for spec in CONFIG_SPECS {
            let g = get_config_guidance(spec.key);
            assert!(
                g.is_some(),
                "Missing ConfigGuidance entry for config key '{}'",
                spec.key
            );
            let g = g.unwrap();
            assert!(!g.effect_en.trim().is_empty());
            assert!(!g.effect_zh.trim().is_empty());
            assert!(!g.recommend_en.trim().is_empty());
            assert!(!g.recommend_zh.trim().is_empty());
            assert!(!g.example.trim().is_empty());
        }
    }

    #[test]
    fn test_presets_reference_valid_keys_and_values() {
        for preset in CONFIG_PRESETS {
            assert!(!preset.settings.is_empty());
            let cfg = Arc::new(RwLock::new(Config::default()));
            for &(key, val) in preset.settings {
                assert!(
                    find_config_spec(key).is_some(),
                    "Preset '{}' references unknown key '{key}'",
                    preset.id
                );
                Config::apply_and_persist_setting(&cfg, key, val, false).unwrap_or_else(|e| {
                    panic!(
                        "Preset '{}' setting '{key}={val}' failed runtime validation: {e}",
                        preset.id
                    )
                });
            }
        }
    }

    #[test]
    fn test_config_help_and_guide_dispatch() {
        let cfg = Config::default();
        assert!(print_config_help(&cfg, None).is_ok());
        assert!(print_config_help(&cfg, Some("llm")).is_ok());
        assert!(print_config_help(&cfg, Some("temperature")).is_ok());
        assert!(print_config_help(&cfg, Some("all")).is_ok());
        assert!(print_config_help(&cfg, Some("nonexistent_key_xyz")).is_err());

        for topic in [
            None,
            Some("quickstart"),
            Some("providers"),
            Some("config"),
            Some("repl"),
            Some("rag"),
            Some("agent"),
            Some("macro"),
            Some("tools"),
            Some("workflows"),
            Some("all"),
        ] {
            assert!(print_guide(topic).is_ok());
        }
        assert!(print_guide(Some("unknown_topic")).is_err());
    }

    #[test]
    fn test_custom_preset_save_and_delete_roundtrip() {
        let tmp_dir =
            std::env::temp_dir().join(format!("aichat-lg-preset-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&tmp_dir).unwrap();
        let env_key = get_env_name("config_dir");
        let prev_dir = env::var(&env_key).ok();
        env::set_var(&env_key, &tmp_dir);

        let cfg_val = Config {
            temperature: Some(0.35),
            wrap: Some("100".into()),
            ..Default::default()
        };
        let cfg = Arc::new(RwLock::new(cfg_val));

        // Built-in name is rejected
        assert!(save_current_as_preset(&cfg, Some("daily"), Some("desc")).is_err());

        // Save custom preset non-interactively with description
        save_current_as_preset(&cfg, Some("my-custom"), Some("My test preset")).unwrap();
        let all = list_all_presets();
        let found = all.iter().find(|p| p.id == "my-custom").unwrap();
        assert!(!found.builtin);
        assert_eq!(found.summary, "My test preset");
        assert!(found
            .settings
            .iter()
            .any(|(k, v)| k == "temperature" && v == "0.35"));
        assert!(found
            .settings
            .iter()
            .any(|(k, v)| k == "wrap" && v == "100"));

        delete_config_preset(Some("my-custom")).unwrap();
        assert!(!list_all_presets().iter().any(|p| p.id == "my-custom"));

        match prev_dir {
            Some(v) => env::set_var(&env_key, v),
            None => env::remove_var(&env_key),
        }
        let _ = remove_dir_all(&tmp_dir);
    }
}
