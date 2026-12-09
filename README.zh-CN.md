# aichat-lg：全功能大语言模型命令行工具

[![CI](https://github.com/aslingguang/aichat-lg/actions/workflows/ci.yaml/badge.svg)](https://github.com/aslingguang/aichat-lg/actions/workflows/ci.yaml)
[![Crates](https://img.shields.io/crates/v/aichat-lg.svg)](https://crates.io/crates/aichat-lg)
[![Discord](https://img.shields.io/discord/1226737085453701222?label=Discord)](https://discord.gg/mr3ZZUB9hG)

[English](./README.md) | **简体中文**

`aichat-lg` 是一款增强型全功能 LLM 命令行工具，集成了 Shell 助手、CMD 与 REPL 模式、RAG、AI 工具与智能体、交互式配置中心、多级 Tab 自动补全与一键诊断等能力。

> **Fork 说明：** 本项目 fork 自 [sigoden/aichat](https://github.com/sigoden/aichat)。项目使用独立的包名与可执行文件名（`aichat-lg`）、独立配置目录（`~/.config/aichat-lg`）以及独立环境变量前缀（`AICHAT_LG_*`），支持直接通过 Cargo 安装并与原版 `aichat` 干净共存。

## 相对于原版 `aichat` 的核心改进

相较于上游 [sigoden/aichat](https://github.com/sigoden/aichat)，`aichat-lg` 围绕 **“不查外部文档、不手改 YAML 即可完整驾驭”** 做出了以下增强：

- **统一配置中心与自定义预设系统（`--config` / `.config`）**：内置涵盖全部 38 项顶层 `config.yaml` 配置的交互式配置中心（按 8 大分组浏览与全量模糊搜索），实时展示每项的效果说明、推荐设置与 `AICHAT_LG_*` 环境变量覆盖提醒；支持 `list`/`get`/`set`/`unset`（含 `mapping_tools` 与 `document_loaders` Map 项），内置 4 套推荐预设（`daily`、`coding`、`session`、`pipe`），并支持保存/管理自定义预设（`save-preset` / `delete-preset`，存放于 `presets/` 目录）。
- **注释保留的原子 YAML 编辑器与全量命令行增删改查**：供应商（`--add-provider`/`--update-provider`/`--delete-provider`/`--list-providers`）、模型（`--set-default-model`/`--update-models`/`--update-all-models`/`--update-model`/`--delete-model`）、角色（`--add-role`/`--update-role`/`--delete-role`）、会话（`--update-session`/`--delete-session`）、智能体配置（`--update-agent-config`/`--delete-agent-data`）、RAG 与宏（`--add-macro`/`--update-macro`/`--delete-macro`）全部支持命令行交互管理；写入为原子操作且**完整保留 YAML 注释**，交互式删除均带二次确认；拉取线上模型时智能合并并保留自定义元数据。
- **内置免查文档指南与一键诊断（`--guide` / `--doctor`）**：提供中英文内置手册（`--guide [topic]`、`.guide`、`--config help [分组|键|all]`），以及一键诊断命令 `--doctor`（检查 `config.yaml` 语法与结构、`AICHAT_LG_*` 环境变量覆盖、`pdftotext`/`pandoc`/编辑器/Shell 依赖可用性与默认模型连通性）。
- **内置零依赖模糊选择器与渐进式多级 Tab 补全**：内置带实时预览窗与名称/内容双搜索模式的终端模糊选择器，所有选择型参数（`-m`、`-r`、`-s`、`-a`、`--rag`、`--macro`、`--config`）及 REPL 点命令（`.model`、`.role`、`.agent`、`.macro`、`.set`）省略参数即自动唤起；统一重构 5 大 Shell（PowerShell、Bash、Zsh、Fish、Nushell）补全脚本，支持多级上下文补全并可通过 `multi_level_completion` 与 `completion_picker` 动态开关与路由。
- **REPL 交互与首次上手体验升级**：新增 `.undo`（撤销并回填提问）、`.rewind`（带预览可视化回退到任意轮）、`.retry`、`.set --save`（同步持久化且 `keybindings`/`editor` 即时热重建）、`.file` 跨平台本地路径 Tab 补全；首次建配置向导在添加供应商后自动衔接语言选择与 `daily` 推荐预设，开箱即用。
- **完整中英文双语与跨平台支持**：命令行分组帮助、REPL 命令、选择器与报错全量中英本地化（`--language`、`--set-language`、`.set language`、`AICHAT_LG_LANGUAGE=auto`）；修复 Windows 控制台 UTF-8 编码与补全乱码问题；新增 **Android Termux** 预编译构建支持（`aarch64-linux-android`、`armv7-linux-androideabi`、`x86_64-linux-android`）。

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
| `.macro [name] [text]` | 创建或执行宏（省略参数则模糊选择） |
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

命令行：`--rag [RAG]`、`--rebuild-rag`、`--delete-rag`、`--list-rags`。REPL：`.rag`、`.edit rag-docs`、`.rebuild rag`、`.sources rag`（查看上次回答引用的来源）。

### 函数调用（Function Calling）

函数调用让 LLM 连接外部工具与数据源，突破模型自身能力边界，处理更广泛的任务。

可搭配 [llm-functions](https://github.com/sigoden/llm-functions) 仓库使用以充分发挥该能力。

#### AI 工具

接入外部工具，在工作流中自动执行任务、获取信息、完成操作。工具调用具备去重与死循环保护，结果会自动回填到对话中继续推理。

![aichat-tool](https://github.com/user-attachments/assets/7459a111-7258-4ef0-a2dd-624d0f1b4f92)

#### AI 智能体（命令行版 OpenAI GPTs）

AI Agent = 指令（Prompt）+ 工具（Function Callings）+ 文档（RAG）。

![aichat-agent](https://github.com/user-attachments/assets/0b7e687d-e642-4e8a-b1c1-d2d9b2da2b6b)

命令行：`--agent/-a [AGENT]`、`--agent-variable <NAME> <VALUE>`、`--update-agent-config [AGENT]`、`--delete-agent-data [AGENT]`、`--list-agents`。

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
- **源码构建提示：** 请确保 `$PATH` 中的 `aichat-lg` 与 `--completions` 调用的是同一份最新编译产物。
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
| 智能体 | `-a/--agent`、`--agent-variable <NAME> <VALUE>`、`--update-agent-config`、`--delete-agent-data`、`--list-agents` |
| RAG | `--rag`、`--rebuild-rag`、`--delete-rag`、`--list-rags` |
| 宏 | `--macro`、`--add-macro`、`--update-macro`、`--delete-macro`、`--list-macros` |
| 通用 | `--config [ARGS]`、`--guide [TOPIC]`、`--doctor`、`--language`、`--set-language`、`--completions`、`--prompt`、`-f/--file`、`-e/--execute`、`-c/--code`、`-S/--no-stream`、`--dry-run`、`--info`、`--serve`、`-h/--help`、`-V/--version` |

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
