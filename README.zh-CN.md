# aichat-lg：自用离线 AI 管道算子

[![CI](https://github.com/aslingguang/aichat-lg/actions/workflows/ci.yaml/badge.svg)](https://github.com/aslingguang/aichat-lg/actions/workflows/ci.yaml)
[![Crates](https://img.shields.io/crates/v/aichat-lg.svg)](https://crates.io/crates/aichat-lg)
[![Discord](https://img.shields.io/discord/1226737085453701222?label=Discord)](https://discord.gg/mr3ZZUB9hG)

[English](./README.md) | **简体中文**

> **自用离线 AI 管道算子（AI 时代的 `jq`）：毫秒级冷启动、自动发现本地模型、零副作用的确定性命令行原语。**

`aichat-lg` 以单文件零依赖 Rust 二进制提供确定性结构化输出（`--schema` / `--json`）、纯净 `stdout`/`stderr` 分工与语义化退出码，同时内置 Shell 助手、CMD 与 REPL 模式、本地混合 RAG、单文件脚本工具、交互式配置中心与多级 Tab 补全。

> **Fork 说明：** 本项目 fork 自 [sigoden/aichat](https://github.com/sigoden/aichat)。项目使用独立的包名与可执行文件名（`aichat-lg`）、独立配置目录（`~/.config/aichat-lg`）以及独立环境变量前缀（`AICHAT_LG_*`），支持直接通过 Cargo 安装并与原版 `aichat` 干净共存。

## 相对于原版 `sigoden/aichat` 的核心改进

相较于上游 [sigoden/aichat](https://github.com/sigoden/aichat)（v0.30.0），`aichat-lg`（v0.35.0）围绕 **“确定性离线 AI 管道算子”** 与 **“免查文档、零构建工具调用、免手改 YAML”** 做了系统性增强：

- **确定性结构化输出与语义退出码（`--json` / `--schema` / `--schema-retries`）**：面向 Shell / PowerShell / CI 管道（`cmd | aichat-lg --schema ... | jq`）：
  - **三种 Schema 输入**：`--schema` 按顺序支持 JSON Schema 文件路径、内联 `{...}` JSON Schema 与速记语法（`type:str,breaking:bool,severity:str[low|mid|high],files:str[],note?:str`），复用 `@param` 类型 DSL。
  - **双层强制非流式与纯净 `stdout`**：入口与请求组装双层强制关闭流式，内存剥离 `<think>` 与 Markdown 围栏，本地校验失败自动回灌错误重试（`--schema-retries`，默认 `2`）；后端拒收原生 `response_format`（如 LM Studio）时自动降级为系统提示 + 本地校验；告警、报错与工具回显一律走 `stderr`，`stdout` 仅承载已校验的单行 JSON（失败时为空）。
  - **语义化退出码（`0/1/2/3/4/5/130`）**：精准区分参数/Schema 非法（`2`）、网络/429/5xx 瞬态错误（`3`）、校验重试耗尽（`4`）、工具失败/`max_tool_rounds` 耗尽（`5`）与 Ctrl+C 中断（`130`）。
- **零构建双轨工具调用系统（`functions/tools/`）**：彻底摆脱上游 `llm-functions` 依赖 `argc`、`jq`、Git Bash 与 `.cmd`/软链 shim 的繁琐构建流，收敛为单一零构建工作区：
  - **脚本优先轨（`functions/tools/<工具名>.<py|ps1|sh|js>`）**：直接把单文件脚本放进目录，顶部写 `# @tool` / `# @param` 注解（或 `/// aichat-tool` YAML 块）即可实时解析声明（仅读前 8 KiB 头部、无磁盘缓存失效问题、无需 build），按扩展名直调解释器且默认自动捕获 `stdout`（`@output auto`）。
  - **声明式直调轨（`functions/tools/<工具名>.json`）**：不懂代码的用户可直接通过 `x_tool.command`、显式 `interpreter`、`cwd`、`cli_flags`（支持选项、数组重复传参、`!--no-flag` 反义开关）与 `stdin_param` 绑定现成命令行工具或脚本，由 Rust `TokioCommand` 原生拼参执行，不生成中间包装脚本，且 `.py` 目标自动探测同级/上级 `.venv` 虚拟环境。
  - **多来源工具注册表与安全护栏**：`ToolSourceProvider` 可插拔合并管道（`ScriptDirProvider` < 可选 `functions.json` 覆写 < `tools/*.json`，全局与 Agent 作用域统一），无损 `JsonSchema`（`extra` + `raw_schema` 完整透传 `$ref`/`$defs`/`oneOf`/`format`/`additionalProperties`），解析失败启动即带 `文件:行号` 报错；内置 `--add-tool` / `--update-tool` / `--inspect-tool` / `--dump-tools` / `--test-tool` / `--delete-tool`，并配备 `max_tool_rounds`、`tool_timeout`、`tool_error_feedback`、`tool_concurrency: 1` 与输出截断护栏。
- **统一配置中心与自定义预设系统（`--config` / `.config`）**：内置涵盖全部 40+ 项顶层 `config.yaml` 配置的交互式配置中心（按 8 大分组浏览与全量模糊搜索），实时展示每项的效果说明、推荐设置与 `AICHAT_LG_*` 环境变量覆盖提醒；支持 `list`/`get`/`set`/`unset`（含 `mapping_tools` 与 `document_loaders` Map 项），内置 4 套推荐预设（`daily`、`coding`、`session`、`pipe`），并支持保存/管理自定义预设（`save-preset` / `delete-preset`，存放于 `presets/` 目录）。
- **注释保留的原子 YAML 编辑器与全量命令行 CRUD**：供应商、模型、角色、会话、智能体、RAG、宏与工具全部支持命令行交互式增删改查；写入为原子操作且**完整保留 YAML 注释**，交互式删除均带二次确认；包含线上模型拉取与智能合并（`--update-models`、`--update-all-models`）、单模型元数据微调（`--update-model`）、向导式 RAG 管理（`--add-rag`、`--update-rag`、`--init-rag`）与智能体向导热重载（`--add-agent`、`--update-agent`）。
- **内置免查文档指南与一键诊断（`--guide` / `--doctor`）**：提供中英文内置手册（`--guide [topic]`、`.guide`、`--config help [分组|键|all]`），以及一键诊断命令 `--doctor`（检查 `config.yaml` 语法与结构、`AICHAT_LG_*` 环境变量覆盖、外部依赖、工具目标可用性与声明解析错误、默认模型连通性）。
- **内置零依赖模糊选择器与渐进式多级 Tab 补全**：内置带实时预览窗与名称/内容双搜索模式的终端模糊选择器，所有选择型参数与 REPL 点命令省略参数即自动唤起；统一支持 PowerShell、Bash、Zsh、Fish、Nushell 5 大 Shell 多级上下文补全并可动态调节（`multi_level_completion`、`completion_picker`）。
- **REPL 增强、服务鉴权与跨平台打磨**：新增 `.undo`、`.rewind`（带预览可视化回退）、`.retry`、`.tools` 热管理、`.set --save` 热生效、`.file` 本地路径补全、`--serve-api-key` 鉴权、流式内联报错检测与重试、完整中英文双语界面（`--language`、`--set-language`）、Windows UTF-8 控制台修复，以及 **Android Termux** 预编译构建支持。

### 与上游 `sigoden/aichat` 核心差异一览

| 维度 | 上游 `sigoden/aichat`（v0.30.0） | `aichat-lg`（v0.35.0） |
| --- | --- | --- |
| **结构化输出与语义退出码** | 仅自由文本输出；错误统一返回 `1` | `--json`、`--schema`（文件/内联/速记）、`--schema-retries`、本地 JSON Schema 校验、原生 `response_format` 自动降级、纯净 `stdout`/`stderr`、语义退出码（`0/1/2/3/4/5/130`） |
| **工具声明与调度** | 依赖外部 `llm-functions` 仓库与 `argc`/`jq` 构建步骤在 `bin/` 生成 shim；仅支持 `functions.json` | 单一零构建 `functions/tools/` 工作区：支持 `@tool` / `/// aichat-tool` 脚本头实时解析 + Rust 原生声明式 CLI 直调（支持 `command`/`interpreter`/`cwd`/`stdin_param`/`.venv`）；同时向下兼容 `functions.json` 可选覆写与 `bin/` |
| **工具调试与护栏** | 无命令行工具创建/测试/检查命令；同步执行、无超时控制与错误回灌 | `--add-tool`/`--update-tool`/`--inspect-tool`/`--dump-tools`/`--test-tool`/`--delete-tool` 及 REPL `.tools`；异步执行器内置 `tool_timeout`（默认 60s）、`max_tool_rounds`、`tool_error_feedback`、`tool_concurrency`（默认 1）与大输出截断保护 |
| **无损工具 Schema** | 固定 8 字段 `JsonSchema`（未知字段被静默丢弃）；单文件 `Functions::init` | 无损 `JsonSchema`（`extra` + `raw_schema` 透传 `$ref`/`oneOf`/`format`/`additionalProperties`）+ 可插拔 `ToolSourceProvider` 多源合并架构 |
| **配置与资源管理** | 需手改 YAML 配置文件；命令行仅提供 `--list-*` 查询 | `--config` 配置中心 + 预设系统 + 注释保留原子 YAML 编辑；供应商/模型/角色/会话/智能体/RAG/宏/工具全量命令行 CRUD |
| **交互选择与补全** | 基础静态补全；参数值需手动输入准确名称 | 省略参数自动唤起内置带预览模糊选择器；5 大 Shell 渐进式多级 `<Tab>` 补全 |
| **文档、诊断与双语** | 仅英文界面，依赖外部 Wiki | 内置中英文 `--guide` 与 `--config help`；`--doctor` 一键体检；全界面中英文双语（`--language en\|zh\|auto`） |
| **REPL 与运行体验** | 基础 REPL，无对话回退与工具热管理 | 新增 `.undo`/`.rewind`/`.retry`/`.tools`/`.set --save` 热生效、`.file` 路径补全、`--serve-api-key` 鉴权、Windows UTF-8 修复与 Termux 预编译包 |

## 安装

### 通过 Cargo 安装（推荐）

```sh
cargo install aichat-lg
```

### 预编译二进制（macOS / Linux / Windows / Android Termux）

从 [GitHub Releases](https://github.com/aslingguang/aichat-lg/releases) 下载 macOS、Linux、Windows 及 Android Termux（`aarch64-linux-android`、`armv7-linux-androideabi`、`x86_64-linux-android`）预编译包，解压后将 `aichat-lg` 可执行文件加入 `$PATH`（Termux 下放入 `$PREFIX/bin/aichat-lg` 并执行 `chmod +x $PREFIX/bin/aichat-lg` 即可）。

### 从源码构建

```sh
git clone https://github.com/aslingguang/aichat-lg
cd aichat-lg
cargo build --release      # 产物：target/release/aichat-lg
```

## 快速开始

```sh
aichat-lg --guide               # 查看内置免查文档速查指南与推荐配置
aichat-lg --add-provider        # 交互式添加模型供应商及其模型
aichat-lg --set-default-model   # 交互式选择并保存默认对话模型
aichat-lg --config              # 打开交互式配置中心（带效果说明、推荐值与预设）
aichat-lg --config help         # 查看 --config 用法、各配置项效果与推荐设置
aichat-lg --doctor              # 一键诊断 config.yaml 语法、模型连通性、环境变量与外部依赖
aichat-lg --language zh         # 本次运行切换界面语言（en、zh、auto）
aichat-lg                       # 启动 Chat-REPL 交互模式
aichat-lg -e "找出大于 100MB 的文件"   # Shell 助手
aichat-lg -f src/ Cargo.toml -- "审查这个 crate"
git diff --staged | aichat-lg --schema 'type:str,breaking:bool,summary:str' | jq -e '.breaking == false'
cat app.log | aichat-lg --json "提取报错摘要"
```

所有选择型参数（`--model`、`--role`、`--session`、`--agent`、`--rag`、`--macro`、`--config`）在省略取值时都会进入交互式模糊选择器或配置菜单。

## 功能特性

### 多供应商支持

通过统一接口对接 20+ 家主流 LLM 供应商。

- **原生客户端：** `openai`、`openai-compatible`、`gemini`、`claude`、`cohere`、`azure-openai`、`vertexai`、`bedrock`
- **内置 OpenAI 兼容预设：** `ai21`、`cloudflare`、`deepinfra`、`deepseek`、`ernie`、`github`、`groq`、`hunyuan`、`minimax`、`mistral`、`moonshot`、`openrouter`、`perplexity`、`qianwen`、`xai`、`zhipuai`
- **RAG 专用预设：** `jina`、`voyageai`（向量与重排模型）
- **其他任意服务：** 任何 OpenAI 兼容接口（Ollama、LM Studio、vLLM 等）均可使用 `type: openai-compatible` 接入

### 中英文双语界面

命令行帮助、REPL 命令列表、选择器、交互提示与错误信息均已本地化。

| 方式 | 命令 | 作用范围 |
| --- | --- | --- |
| 临时切换 | `aichat-lg --language zh` | 仅本次运行 |
| 持久化 | `aichat-lg --set-language zh` | 写入 `config.yaml` |
| REPL 内实时切换 | `.set language zh` | 当前 REPL 会话 |
| 环境变量 | `AICHAT_LG_LANGUAGE=auto` | 跟随系统语言 |

优先级：`--language` > `AICHAT_LG_LANGUAGE` > `config.yaml` 中的 `language` > 英文。支持取值：`en`、`zh`、`auto`（以及 `zh-CN`、`English`、`中文` 等别名）。

### 内置模糊选择器与多级 Tab 补全

内置终端选择器（零外部依赖）与多级上下文补全引擎驱动所有交互选择：

- 支持名称模糊匹配、名称/内容搜索模式切换与实时预览面板
- 支持渐进式多级 `<Tab>` 补全（如 `aichat-lg --config help <Tab>`、`--config set <键> <Tab>`、`--config preset <Tab>`），默认按候选规模智能路由（短列表行内秒出、模型/配置项自动唤起带预览的模糊选择器）
- 可通过 `multi_level_completion`（`true`/`false`，默认开启）与 `completion_picker`（`auto`/`always`/`never`）随时动态调整

### 内置指南、诊断工具与统一配置中心

无需手改 `config.yaml`，也不必频繁翻查外部文档——命令行与 REPL 均内置了配置效果说明、推荐值、自定义预设与一键诊断。所有配置写入均为原子操作，并且**完整保留 YAML 注释**。

| 命令 | 说明 |
| --- | --- |
| `aichat-lg --guide [TOPIC]` | 内置免查文档速查手册（可选主题：`quickstart`、`providers`、`config`、`repl`、`workflows`、`all`） |
| `aichat-lg --doctor` | 一键诊断 `config.yaml` 语法、默认模型连通性、`AICHAT_LG_*` 环境变量覆盖与 `pdftotext`/`pandoc`/编辑器可用性 |
| `aichat-lg --config` | 交互式分类配置中心（模糊搜索、实时展示效果/推荐值、预设管理与 Map 编辑器） |
| `aichat-lg --config help [分组\|键\|all]` | 查看 `--config` 用法、推荐配置方案，或指定分组/单项的效果与推荐设置 |
| `aichat-lg --config preset [方案名]` | 预览并一键应用内置（`daily`、`coding`、`session`、`pipe`）或自定义预设方案 |
| `aichat-lg --config save-preset [方案名]` | 将当前配置（仅修改项、多选自定义或全量快照）保存为可复用的预设方案 |
| `aichat-lg --config delete-preset [方案名]` | 删除已保存的自定义预设方案 |
| `aichat-lg --config list [分组]` | 列出 8 大分组的当前配置值（自动标注被 `AICHAT_LG_*` 环境变量覆盖的项） |
| `aichat-lg --config get <键>` | 查看单个配置项（Map 支持 `<键>.<子键>`，如 `document_loaders.pdf`） |
| `aichat-lg --config set <键> <值>` | 持久化修改任意配置或 Map 条目（如 `--config set document_loaders.pdf 'pdftotext $1 -'`） |
| `aichat-lg --config unset <键>` | 将配置项恢复默认值 / `null`，或删除指定 Map 条目 |

### 供应商与模型管理

命令行即可完成全部增删改查，无需手改 YAML。交互式删除自带二次确认，所有配置写入均为原子操作，并且**保留 YAML 注释**。

| 命令 | 说明 |
| --- | --- |
| `--add-provider [TYPE]` | 添加供应商及其模型（交互式，可自动拉取模型列表） |
| `--update-provider [PROVIDER]` | 更新名称、`api_base`、`api_key`、代理/超时（`extra`）、平台专属字段（`organization_id`、Vertex AI、Bedrock）或模型 |
| `--delete-provider [PROVIDER]` | 删除供应商及其模型 |
| `--list-providers` | 列出已配置的供应商名称 |
| `--update-models [PROVIDER]` | 拉取指定供应商的线上模型并智能合并，保留自定义配置 |
| `--update-all-models` | 对所有已配置供应商执行同样操作 |
| `--update-model [MODEL]` | 微调单个模型元数据（`type`、`real_name`、上下文长度、最大输出、视觉、工具调用、价格） |
| `--delete-model [MODEL]` | 删除已配置的模型 |
| `--set-default-model [MODEL]` | 设置并保存默认对话模型 |
| `--list-models` | 列出所有可用对话模型 |
| `--sync-models` | 从远端 `models.yaml` 同步内置服务商模型元数据 |

### 结构化输出与语义退出码（`--json` / `--schema`）

将 `aichat-lg` 作为确定性管道算子直接接入 Shell、PowerShell 或 CI 流水线：

```sh
# 速记 Schema 直连 jq 门禁
git diff --staged | aichat-lg --schema 'type:str,breaking:bool,summary:str' | jq -e '.breaking == false'

# 支持可选字段（?）、枚举与数组速记
cat issue.txt | aichat-lg --schema 'severity:str[low|mid|high],tags:str[],note?:str'

# 使用本地 JSON Schema 文件或内联 JSON Schema，并调整重试次数
cat payload.txt | aichat-lg --schema ./schema.json --schema-retries 3

# 要求输出合法 JSON 对象/数组（后端拒收原生 response_format 时自动降级）
cat app.log | aichat-lg --json "提取报错信息"
```

- **`--json`**：要求输出合法 JSON 对象或数组；与 `--schema`、`-e/--execute` 及 REPL 模式互斥。
- **`--schema <PATH|INLINE_JSON|SHORTHAND>`**：按顺序解析：（1）现有可读文件路径，（2）以 `{` 开头的内联 JSON Schema，（3）速记语法 `field[?]:type`（复用 `@param` 类型：`str`、`int`、`num`、`bool`、`str[a|b]`、`T[]`）。遇到未强制校验的断言关键字（如 `format`、`if`/`then`/`else`）时向 `stderr` 输出一次去重警告。
- **`--schema-retries <N>`**（默认 `2`）：本地校验失败时将精确错误原因回灌模型自纠；重试耗尽仍未通过时，`stdout` 保持**为空**并以退出码 `4` 退出。
- **非流式与 `--dry-run` 口径**：`--json` / `--schema` 双层强制非流式，校验通过后一次性向 `stdout` 输出单行规范化 JSON（进度、告警、错误与工具回显一律走 `stderr`）。与 `--dry-run` 联用时跳过远端请求与本地校验，仅向 `stdout` 输出调试预览并 `exit=0`（仅限本地调试，不属于生产管道已校验 JSON 模式）。

**语义化退出码：**

| 退出码 | 语义 | 管道 / 脚本处理建议 |
| :---: | --- | --- |
| `0` | 成功（`--json`/`--schema` 正常模式下保证 `stdout` 为已校验单行 JSON；`--dry-run` 仅输出调试预览） | 直接进入下游 `jq` / PowerShell 流水线 |
| `1` | 通用运行时错误（或 `--pick` 交互取消） | 中断并告警 |
| `2` | CLI 参数非法、参数冲突或 Schema 定义无效 | 立即失败，不重试 |
| `3` | 网络超时、429 限流或 5xx 瞬态错误 | 外部脚本可退避重试 |
| `4` | 模型输出经重试后仍未通过 JSON / Schema 校验（`stdout` 为空） | 切换模型或人工复核 |
| `5` | 工具执行失败/超时或 `max_tool_rounds` 耗尽 | 按业务策略降级 |
| `130` | 用户中断（Ctrl+C / SIGINT；注：Windows 非交互控制台事件投递受操作系统限制） | 静默退出 |

### CMD 模式

在命令行中直接完成各类任务。

![aichat-cmd](https://github.com/user-attachments/assets/6c58c549-1564-43cf-b772-e1c9fe91d19c)

### REPL 模式

交互式 Chat-REPL：支持 Tab 自动补全（命令、模型、角色、会话、配置项与本地文件路径）、多行输入、历史搜索、可配置键位（emacs/vi）、外部编辑器（<kbd>Ctrl+O</kbd>）与自定义提示符。

![aichat-repl](https://github.com/user-attachments/assets/218fab08-cdae-4c3b-bcf8-39b6651f1362)

| 命令 | 说明 |
| --- | --- |
| `.help` / `.guide [主题]` / `.info` | 显示帮助 / 内置速查指南 / 系统与配置信息 |
| `.config [help\|preset\|save-preset\|delete-preset\|list\|get\|set\|unset]` | 打开交互式配置中心或直接读写持久化配置 |
| `.edit config` | 用外部编辑器修改配置文件 |
| `.model [name]` | 切换当前 LLM 模型（省略参数则弹出模糊选择器） |
| `.prompt <text>` / `.role [name]` | 设置临时角色 / 创建或切换角色（省略参数则模糊选择） |
| `.info role` `.edit role` `.save role` `.exit role` | 查看、编辑、保存、退出当前角色 |
| `.session [name]` | 开启或切换会话 |
| `.empty session` `.compress session` `.clear` | 清空、压缩、清空整个会话 |
| `.info session` `.edit session` `.save session` `.exit session` | 查看、编辑、保存、退出当前会话 |
| `.undo` | 撤销上一轮对话，并将问题填回编辑框 |
| `.rewind` | 回退到更早的某一轮对话（带预览的交互选择器） |
| `.continue` `.retry` | 继续生成 / 重新生成上一条回复 |
| `.agent [name] [session] [key=value]...` | 启用智能体（省略参数则模糊选择），可传入变量 |
| `.starter` `.edit agent-config` `.info agent` `.exit agent` | 智能体开场白、配置、信息与退出 |
| `.rag [name]` `.edit rag-docs` `.rebuild rag` `.sources rag` `.info rag` `.exit rag` | 管理 RAG 知识库 |
| `.macro [name] [text]` / `.info macro [name]` | 创建、查看或执行宏（省略参数则模糊选择） |
| `.tools [info\|add\|update\|inspect\|dump\|test\|delete\|off\|<spec>]` / `.info tools` | 在 REPL 内热重载、创建、检查、导出、测试或开关 AI 工具 |
| `.file <file\|dir\|url\|cmd\|loader:resource\|%%>... [-- text]` | 附加输入内容并直接提问 |
| `.copy` | 复制上一条回复到剪贴板 |
| `.set [--save] [key] [value]` | 修改运行时设置（支持 30+ 配置项；加 `--save` 同步保存到 `config.yaml`；省略参数进入模糊选择；`keybindings`/`editor` 即时热生效） |
| `.delete <role\|session\|rag\|macro\|agent-data>` | 删除已保存的数据（带二次确认） |
| `.exit` | 退出 REPL |

输入 `:::` 开始多行编辑，再次输入 `:::` 结束。

### Shell 助手

用自然语言描述任务，`aichat-lg` 会结合当前操作系统与 Shell 环境生成精准命令；生成结果可**执行、修改、解释、复制或放弃**。

![aichat-execute](https://github.com/user-attachments/assets/0c77e901-0da2-4151-aefc-a2af96bbb004)

```sh
aichat-lg -e "列出仓库中最大的 10 个文件"
```

引入 Shell 集成脚本即可将 <kbd>Alt+E</kbd> 绑定到助手（支持 bash、zsh、fish、PowerShell、Nushell）：

```sh
# bash
echo 'source /path/to/aichat-lg/scripts/shell-integration/integration.bash' >> ~/.bashrc
# PowerShell
# 将 scripts/shell-integration/integration.ps1 加入 $PROFILE
```

### 多种输入形式

支持标准输入、本地文件与目录、远程 URL 等多种输入形式。

| 输入 | CMD | REPL |
| --- | --- | --- |
| 命令行文本 | `aichat-lg hello` | |
| 标准输入 | `cat data.txt \| aichat-lg` | |
| 上一条回复 | | `.file %%` |
| 本地文件 | `aichat-lg -f image.png -f data.txt` | `.file image.png data.txt` |
| 本地目录 | `aichat-lg -f dir/` | `.file dir/` |
| 远程 URL | `aichat-lg -f https://example.com` | `.file https://example.com` |
| 外部命令 | ```aichat-lg -f '`git diff`'``` | ```.file `git diff` ``` |
| 文档加载器 | `aichat-lg -f jina:https://example.com` | `.file jina:https://example.com` |
| 组合输入 | `aichat-lg -f dir/ -f data.txt explain` | `.file dir/ data.txt -- explain` |

在 REPL 中，`.file` 支持本地路径 Tab 补全（相对路径、带空格路径与目录均可）。

### 角色（Role）

通过角色定制 LLM 行为，提升交互效率与生产力。

![aichat-role](https://github.com/user-attachments/assets/023df6d2-409c-40bd-ac93-4174fd72f030)

> 角色由提示词与模型配置组成。

命令行管理：`--role [ROLE]`、`--add-role [ROLE] [TEXT]`（省略参数进入交互式创建并支持配置元数据）、`--update-role [ROLE]`（支持编辑提示词与 frontmatter 元数据）、`--delete-role [ROLE]`、`--list-roles`。

### 会话（Session）

通过会话保持上下文，让多轮对话具备连续性。

![aichat-session](https://github.com/user-attachments/assets/56583566-0f43-435f-95b3-730ae55df031)

> 左侧使用会话，右侧未使用会话。

- **命令行：** `--session/-s [SESSION]`、`--temp-session`（别名 `--ts`）、`--empty-session`、`--save-session`、`--update-session`、`--delete-session`、`--list-sessions`
- **自动命名：** 新会话可根据首轮对话自动生成名称
- **自动压缩：** Token 数达到 `compress_threshold` 时后台生成摘要（也可手动执行 `.compress session`）
- **对话回退：** `.undo` 撤销上一轮，`.rewind` 通过带预览的选择器回退到任意一轮

### 宏（Macro）

将一系列 REPL 命令组合成自定义宏，简化重复任务。

![aichat-macro](https://github.com/user-attachments/assets/23c2a08f-5bd7-4bf3-817c-c484aa74a651)

命令行：`--macro [MACRO]`、`--add-macro [MACRO]`、`--update-macro [MACRO]`、`--delete-macro [MACRO]`、`--list-macros`。

### RAG 知识库

将外部文档接入对话，获得更准确、更贴合上下文的回答。

![aichat-rag](https://github.com/user-attachments/assets/359f0cb8-ee37-432f-a89f-96a2ebab01f6)

检索采用**混合检索**：HNSW 向量检索与 BM25 关键词检索并行执行，结果通过倒数排名融合（RRF）合并；若配置了 `rag_reranker_model`，则改由重排模型重新打分。

命令行：`--rag [RAG]`、`--add-rag [RAG]`、`--update-rag [RAG]`、`--init-rag`、`--rebuild-rag`、`--delete-rag [RAG]`、`--list-rags`。REPL：`.rag`、`.edit rag-docs`、`.rebuild rag`、`.sources rag`（查看上次回答引用的来源）。

### 函数调用（Function Calling）

函数调用让 LLM 连接外部工具与数据源，突破模型自身能力边界，处理更广泛的任务。

可搭配 [llm-functions](https://github.com/aslingguang/llm-functions) 仓库使用以充分发挥该能力。

#### AI 工具

接入外部工具，在工作流中自动执行任务、获取信息、完成操作。所有工具统一存放在零构建工作区 `functions/tools/` 下：

- **脚本优先工具（`functions/tools/<工具名>.<py|ps1|sh|js>`）：** 在脚本顶部添加 `# @tool` / `# @param` 注解（或 `/// aichat-tool` YAML 块），运行时实时提取声明，无需 build，且默认自动捕获 `stdout`（`@output auto`），直接 `print()` 即可回传结果。
- **声明式直调工具（`functions/tools/<工具名>.json`）：** 通过 `x_tool.command`、`interpreter`（显式解释器）、`cwd`、`cli_flags`（选项、数组重复传参、反义布尔开关 `!--no-flag`）与 `stdin_param` 绑定现成命令行工具或脚本，由 Rust 原生拼参直调，不生成中间包装脚本。
- **可选覆写与原版兼容：** `functions/functions.json` 作为可选覆写层（存在时按工具名覆盖扫描结果，不存在则纯扫描），同时完整兼容旧版 `sigoden/llm-functions` 的 `functions/bin/` 目录。

命令行：`--use-tools/--tools [TOOLS]`、`--add-tool [TOOL]`、`--update-tool [TOOL]`、`--inspect-tool [TOOL]`、`--dump-tools`（打印最终合并后发给大模型的纯 JSON 声明数组，支持叠加 `--agent` / `--use-tools`）、`--test-tool [TOOL]`、`--delete-tool [TOOL]`、`--list-tools`。

**工具调用安全护栏与配置项（`config.yaml`）：**

| 配置项 | 默认值 | 说明 |
| --- | --- | --- |
| `max_tool_rounds` | `8` | 单轮对话允许的最大工具调用递归轮数（`0` 表示不限制）。 |
| `tool_timeout` | `60` | 单个外部工具子进程的执行超时秒数（`0` 表示不超时）。**与原版 `aichat` 的行为差异：** 原版无超时限制；如使用 `web_search_tavily`、`execute_command` 等耗时较长的工具，超过 60 秒会被自动终止，请按需调大该值或设为 `0` 关闭超时。 |
| `tool_error_feedback` | `true` | 工具执行报错或超时时，将错误信息包装为 JSON 回灌模型自纠，而非直接中断对话。 |
| `tool_fallback_stdout` | `false` | 全局回退开关：当工具未写入 `$LLM_OUTPUT` 时回退读取 `stdout`（`@tool` 脚本与声明式直调工具默认已自动捕获 `stdout`）。 |
| `tool_concurrency` | `1` | 模型单次返回多个工具调用时的最大并发数。默认 `1`（严格串行）以保证读写等副作用顺序一致并避免终端输出交错；仅当全部为只读并行查询工具时建议调大至 `2–4`。 |

![aichat-tool](https://github.com/user-attachments/assets/7459a111-7258-4ef0-a2dd-624d0f1b4f92)

#### AI 智能体（命令行版 OpenAI GPTs）

AI Agent = 指令（Prompt）+ 工具（Function Callings）+ 文档（RAG）。

![aichat-agent](https://github.com/user-attachments/assets/0b7e687d-e642-4e8a-b1c1-d2d9b2da2b6b)

命令行：`--agent/-a [AGENT]`、`--add-agent [AGENT]`、`--agent-variable <NAME> <VALUE>`、`--update-agent [AGENT]`、`--update-agent-config [AGENT]`、`--delete-agent [AGENT]`、`--delete-agent-data [AGENT]`、`--list-agents`。

### 本地服务能力

`aichat-lg` 内置轻量 HTTP 服务，便于部署与集成。

```
$ aichat-lg --serve
Chat Completions API: http://127.0.0.1:8000/v1/chat/completions
Embeddings API:       http://127.0.0.1:8000/v1/embeddings
Rerank API:           http://127.0.0.1:8000/v1/rerank
LLM Playground:       http://127.0.0.1:8000/playground
LLM Arena:            http://127.0.0.1:8000/arena?num=2
```

`--serve [ADDRESS]` 支持端口（`--serve 9000`）、IP（`--serve 0.0.0.0`）或完整地址（`--serve 0.0.0.0:9000`）；默认取 `config.yaml` 中的 `serve_addr`。

其他端点：

| 端点 | 说明 |
| --- | --- |
| `GET /v1/models` | 列出所有可用模型（含 `default` 别名） |
| `GET /v1/roles` | 列出角色 |
| `GET /v1/rags` | 列出 RAG 知识库 |
| `POST /v1/rags/search` | 检索 RAG（`{"name": "...", "input": "..."}`） |

#### 代理 LLM API

使用 curl 测试：

```sh
curl -X POST -H "Content-Type: application/json" -d '{
  "model":"claude:claude-3-5-sonnet-20240620",
  "messages":[{"role":"user","content":"hello"}], 
  "stream":true
}' http://127.0.0.1:8000/v1/chat/completions
```

#### LLM Playground

在浏览器中直接与已配置的 LLM 交互的 Web 应用。

![aichat-llm-playground](https://github.com/user-attachments/assets/aab1e124-1274-4452-b703-ef15cda55439)

#### LLM Arena

并排对比不同 LLM 效果的 Web 平台。

![aichat-llm-arena](https://github.com/user-attachments/assets/edabba53-a1ef-4817-9153-38542ffbfec6)

## 自定义主题

`aichat-lg` 支持深色与浅色主题，用于高亮回复文本与代码块。

![aichat-themes](https://github.com/sigoden/aichat/assets/4012553/29fa8b79-031e-405d-9caa-70d24fa0acf8)

在 `config.yaml` 中设置 `theme: light` 或 `theme: dark`（也可用 `AICHAT_LG_THEME`）。未设置时会自动检测终端配色方案。将自定义的 `light.tmTheme` / `dark.tmTheme` 放入配置目录即可覆盖内置主题。

## Shell 自动补全

`aichat-lg --completions <shell>` 的作用是**向标准输出打印对应 Shell 的补全脚本代码**（不会自动修改你的系统配置文件，因此直接运行会在终端看到一段脚本源码）。将其通过 `eval` / `Invoke-Expression` 加载进 Shell 配置文件后，即可在命令行中启用 `<Tab>` 自动补全——支持**多级参数补全**（如 `aichat-lg --config help <Tab>`、`aichat-lg --config set <键> <Tab>`）与**内置模糊选择器联动**：

```powershell
# PowerShell（加入 $PROFILE；建议放在 PSReadLine / PSFzf 的 Tab 绑定之后）
Invoke-Expression (& aichat-lg --completions pwsh | Out-String)
```

```sh
# Bash（加入 ~/.bashrc）
eval "$(aichat-lg --completions bash)"

# Zsh（加入 ~/.zshrc）
eval "$(aichat-lg --completions zsh)"

# Fish（执行一次写入补全目录即可）
aichat-lg --completions fish > ~/.config/fish/completions/aichat-lg.fish

# Nushell（保存后在 config.nu 中 source）
aichat-lg --completions nu | save -f ~/.config/nushell/aichat-lg-completions.nu
```

- **PowerShell + `PSFzf` / `MenuComplete` 提示：** 将 `Invoke-Expression` 一行放在 `$PROFILE` 中其他 `Set-PSReadLineKeyHandler -Key Tab`（如 `PSFzf`）**之后**，即可在按 `<Tab>` 时直接唤起 `aichat-lg` 带实时预览的模糊选择器（其他命令会自动回退给 `Invoke-FzfTabCompletion` / `MenuComplete`）；即使放在前面，多级补全列表也会正常接入 `PSFzf` / `MenuComplete`。
- **源码构建提示：** 执行 `cargo build --release` 后请将最新二进制安装到 `$PATH`（如 `cargo install --path . --force`）并重新加载补全脚本，确保 `<Tab>` 补全与新增参数保持同步。
- **动态调整补全行为（无需重新加载补全脚本，改完即生效）：**
  - `aichat-lg --config set multi_level_completion true|false` — 开关多级 `<Tab>` 补全（默认 `true`）
  - `aichat-lg --config set completion_picker auto|always|never` — 切换模糊选择器策略：`auto` 智能路由 / `always` 优先选择器 / `never` 仅行内列表（默认 `auto`）

## 命令行参数速查

| 分组 | 参数 |
| --- | --- |
| 模型 | `-m/--model`、`--set-default-model`、`--update-models`、`--update-all-models`、`--update-model`、`--delete-model`、`--sync-models`、`--list-models` |
| 供应商 | `--add-provider`、`--update-provider`、`--delete-provider`、`--list-providers` |
| 会话 | `-s/--session`、`--temp-session`（`--ts`）、`--empty-session`、`--save-session`、`--update-session`、`--delete-session`、`--list-sessions` |
| 角色 | `-r/--role`、`--add-role [ROLE] [TEXT]`、`--update-role`、`--delete-role`、`--list-roles` |
| 智能体 | `-a/--agent`、`--add-agent`、`--agent-variable <NAME> <VALUE>`、`--update-agent`、`--update-agent-config`、`--delete-agent`、`--delete-agent-data`、`--list-agents` |
| 工具调用 | `--use-tools`/`--tools`、`--add-tool`、`--update-tool`、`--inspect-tool`、`--dump-tools`、`--test-tool`、`--delete-tool`、`--list-tools` |
| RAG | `--rag`、`--add-rag`、`--update-rag`、`--init-rag`、`--rebuild-rag`、`--delete-rag`、`--list-rags` |
| 宏 | `--macro`、`--add-macro`、`--update-macro`、`--delete-macro`、`--list-macros` |
| 通用 | `--json`、`--schema <SPEC>`、`--schema-retries <N>`、`--config [ARGS]`、`--guide [TOPIC]`、`--doctor`、`--language`、`--set-language`、`--completions`、`--prompt`、`-f/--file`、`-e/--execute`、`-c/--code`、`-S/--no-stream`、`--dry-run`、`--info`、`--serve`、`-h/--help`、`-V/--version` |

执行 `aichat-lg --help`（或 `aichat-lg --language zh --help`）查看分组后的本地化帮助，执行 `aichat-lg --guide` 查看内置速查手册，或执行 `aichat-lg --config help` 查看配置用法与推荐说明。

## 配置

- **首次初始化向导：** 当不存在 `config.yaml` 时，`aichat-lg` 会自动引导你添加首个供应商与模型，并顺带询问设置默认界面语言以及是否应用 `daily` 日常推荐预设，做到开箱即用。
- **配置文件：** `~/.config/aichat-lg/config.yaml`（可用 `AICHAT_LG_CONFIG_FILE` / `AICHAT_LG_CONFIG_DIR` 覆盖）；示例见 [`config.example.yaml`](./config.example.yaml) 与 [`config.agent.example.yaml`](./config.agent.example.yaml)。
- **环境变量：** 每个配置项都有对应的 `AICHAT_LG_<KEY>` 环境变量（如 `AICHAT_LG_MODEL`、`AICHAT_LG_LANGUAGE`、`AICHAT_LG_THEME`、`AICHAT_LG_SERVE_ADDR`），运行 `aichat-lg --doctor` 可一键检查当前生效的覆盖项。
- **其他目录：** 角色（`roles/`）、会话（`sessions/`）、RAG（`rags/`）、宏（`macros/`）、自定义预设（`presets/`）、智能体（`agents/`）与函数（`functions/`）各自存放在配置目录下的独立子目录中。
- **模型元数据：** `--sync-models` 可从 `sync_models_url` 刷新内置模型信息。

## 开发

```sh
cargo test --all                          # 单元测试
cargo clippy --all --all-targets -- -D warnings
cargo fmt --all --check
```

## 文档与致谢

本项目 fork 自 [sigoden/aichat](https://github.com/sigoden/aichat)。除内置的 `aichat-lg --guide` 与 `aichat-lg --config help` 外，也可参考上游核心概念文档：

- [上游 Wiki（sigoden/aichat）](https://github.com/sigoden/aichat/wiki)
- [Chat-REPL 指南](https://github.com/sigoden/aichat/wiki/Chat-REPL-Guide)
- [命令行指南](https://github.com/sigoden/aichat/wiki/Command-Line-Guide)
- [角色指南](https://github.com/sigoden/aichat/wiki/Role-Guide)
- [宏指南](https://github.com/sigoden/aichat/wiki/Macro-Guide)
- [RAG 指南](https://github.com/sigoden/aichat/wiki/RAG-Guide)
- [环境变量](https://github.com/sigoden/aichat/wiki/Environment-Variables)
- [配置指南](https://github.com/sigoden/aichat/wiki/Configuration-Guide)
- [自定义主题](https://github.com/sigoden/aichat/wiki/Custom-Theme)
- [自定义 REPL 提示符](https://github.com/sigoden/aichat/wiki/Custom-REPL-Prompt)
- [FAQ](https://github.com/sigoden/aichat/wiki/FAQ)

## 许可证

Copyright (c) 2023-2025 aichat-developers.

`aichat-lg` 基于 MIT 许可证或 Apache License 2.0 双许可发布，可任选其一。

详见 LICENSE-APACHE 与 LICENSE-MIT 文件。
