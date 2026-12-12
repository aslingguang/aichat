# aichat-lg: Personal Offline AI Pipeline Operator

[![CI](https://github.com/aslingguang/aichat-lg/actions/workflows/ci.yaml/badge.svg)](https://github.com/aslingguang/aichat-lg/actions/workflows/ci.yaml)
[![Crates](https://img.shields.io/crates/v/aichat-lg.svg)](https://crates.io/crates/aichat-lg)
[![Discord](https://img.shields.io/discord/1226737085453701222?label=Discord)](https://discord.gg/mr3ZZUB9hG)

**English** | [简体中文](./README.zh-CN.md)

> **Personal offline AI pipeline operator (`jq` for the AI era):** millisecond cold start, zero-dependency single binary, auto-discovered local models, deterministic structured output (`--schema` / `--json`), clean `stdout`/`stderr` separation, and semantic exit codes.

`aichat-lg` also includes Shell Assistant, CMD & REPL modes, built-in hybrid RAG, local script tools, an interactive Configuration Center, and progressive multi-level Tab completion.

> **Fork Notice:** This project is forked from [sigoden/aichat](https://github.com/sigoden/aichat). It uses an independent package/binary name (`aichat-lg`), config directory (`~/.config/aichat-lg`), and environment variable prefix (`AICHAT_LG_*`), so it can coexist cleanly with upstream `aichat` or be installed directly via Cargo.

## Key Improvements over Upstream `sigoden/aichat`

Compared to upstream [sigoden/aichat](https://github.com/sigoden/aichat) (v0.30.0), `aichat-lg` (v0.35.0) focuses on **deterministic offline AI pipelines** and a **zero-doc, zero-build, zero-manual-YAML** terminal workflow:

- **Deterministic Structured Output & Semantic Exit Codes (`--json` / `--schema` / `--schema-retries`)**: Built for shell, PowerShell, and CI pipelines (`cmd | aichat-lg --schema ... | jq`):
  - **Three Schema inputs**: `--schema` accepts a JSON Schema file path, inline `{...}` JSON Schema, or concise shorthand (`type:str,breaking:bool,severity:str[low|mid|high],files:str[],note?:str`) reusing the `@param` type DSL.
  - **Double-layer non-streaming & clean `stdout`**: Forces non-streaming at both CLI and request layers, strips `<think>` tags and Markdown fences, validates locally with self-correction retries (`--schema-retries`, default `2`), automatically falls back to prompt-guided JSON when a provider rejects native `response_format` (e.g. LM Studio), and writes warnings/errors/tool echoes strictly to `stderr` so `stdout` carries only validated single-line JSON (or stays empty on failure).
  - **Semantic exit codes (`0/1/2/3/4/5/130`)**: Distinguishes invalid arguments/schemas (`2`), transient network/429/5xx errors (`3`), schema validation exhaustion (`4`), tool failure/`max_tool_rounds` exhaustion (`5`), and Ctrl+C interruption (`130`).
- **Zero-Build Dual-Track Function Calling & Tool Runtime (`functions/tools/`)**: Replaces upstream's external `argc` + `jq` + shim build toolchain (`llm-functions`) with a single zero-build workspace:
  - **Script-first track (`functions/tools/<name>.<py|ps1|sh|js>`)**: Drop any standalone script carrying `# @tool` / `# @param` tags (or a `/// aichat-tool` YAML block); declarations are statically parsed live (< 8 KiB header read, no disk cache, no subprocesses), dispatched directly by file extension, and capture `stdout` automatically (`@output auto`).
  - **Declarative CLI track (`functions/tools/<name>.json`)**: Non-programmers can bind existing CLI tools or scripts via `x_tool.command`, explicit `interpreter`, `cwd`, `cli_flags` (flags, arrays, negated booleans `!--no-flag`), and `stdin_param` — executed natively by Rust `TokioCommand` with zero wrapper scripts and automatic `.venv` detection for `.py` targets.
  - **Multi-source tool registry & safety guardrails**: Multi-source `ToolSourceProvider` registry (`ScriptDirProvider` < optional `functions.json` override < `tools/*.json`, unified for global and agent scopes), lossless `JsonSchema` (`extra` + `raw_schema` preserving `$ref`/`$defs`/`oneOf`/`format`/`additionalProperties`), immediate parse error reporting with `file:line`, plus `--add-tool`, `--update-tool`, `--inspect-tool`, `--dump-tools`, `--test-tool`, `--delete-tool`, and guardrails (`max_tool_rounds`, `tool_timeout`, `tool_error_feedback`, `tool_concurrency: 1`).
- **Unified Configuration Center & Custom Presets (`--config` / `.config`)**: Interactive categorized configuration center covering all 40+ top-level `config.yaml` options with fuzzy search, live effect & recommendation hints, `AICHAT_LG_*` env-override warnings, `list`/`get`/`set`/`unset` commands (including `mapping_tools` & `document_loaders` map entries), 4 built-in presets (`daily`, `coding`, `session`, `pipe`), and custom user presets (`save-preset` / `delete-preset` in `presets/`).
- **Comment-Preserving Atomic YAML Editor & Full CLI CRUD**: Every provider, model, role, session, agent, RAG, macro, and tool can be added, updated, or deleted from the CLI without editing YAML by hand — writes are atomic and **preserve all YAML comments**. Includes live model discovery & smart merging (`--update-models`, `--update-all-models`), per-model metadata editing (`--update-model`), interactive RAG creation/editing (`--add-rag`, `--update-rag`, `--init-rag`), agent wizards with hot-reload (`--add-agent`, `--update-agent`), and confirmation prompts for interactive deletions.
- **Built-in Zero-Doc Handbook & Health Diagnostics (`--guide` / `--doctor`)**: Built-in bilingual manual (`--guide [topic]`, `.guide`, `--config help [group|key|all]`) and one-command environment diagnostics (`--doctor`) checking `config.yaml` syntax/schema, active env overrides, external dependencies, tool target availability & declaration parse errors, and default model connectivity.
- **Built-in Fuzzy Picker & Progressive Multi-Level Tab Completion**: Zero-dependency terminal fuzzy picker with preview pane and name/content search modes (opens automatically when selection flags or REPL dot-commands omit arguments); unified multi-level `<Tab>` completion across PowerShell, Bash, Zsh, Fish, and Nushell with runtime toggles (`multi_level_completion`, `completion_picker`).
- **Enhanced REPL, Server Auth & Cross-Platform Polish**: Adds `.undo`, `.rewind` (interactive preview picker), `.retry`, `.tools`, `.set --save` with hot-reload for `keybindings`/`editor`, local file path Tab completion for `.file`, Bearer token auth for `--serve` (`--serve-api-key`), streaming inline error detection & retry, full English/Chinese UI (`--language`, `--set-language`), Windows UTF-8 console fixes, and pre-built **Android Termux** binaries (`aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android`).

### At-a-Glance Comparison: Upstream `aichat` vs `aichat-lg`

| Area | Upstream `sigoden/aichat` (v0.30.0) | `aichat-lg` (v0.35.0) |
| --- | --- | --- |
| **Structured Output & Exit Codes** | Free-form text only; generic exit code `1` for errors | `--json`, `--schema` (file/inline/shorthand), `--schema-retries`, local JSON Schema validation, native `response_format` fallback, clean `stdout`/`stderr`, semantic exit codes (`0/1/2/3/4/5/130`) |
| **Tool Declaration & Dispatch** | External `llm-functions` repo + `argc`/`jq` build step generating `.cmd`/symlink shims into `bin/`; `functions.json` only | Unified zero-build `functions/tools/` workspace: live `@tool` / `/// aichat-tool` script header parsing + Rust-native declarative CLI binding (`.json` with `command`/`interpreter`/`cwd`/`stdin_param`/`.venv`); optional `functions.json` override & `bin/` compatible |
| **Tool Debugging & Guardrails** | No built-in CLI tool CRUD/test/inspect; synchronous execution with no timeout or error feedback | `--add-tool`/`--update-tool`/`--inspect-tool`/`--dump-tools`/`--test-tool`/`--delete-tool`, REPL `.tools`; async executor with `tool_timeout` (default `60s`), `max_tool_rounds`, `tool_error_feedback`, `tool_concurrency` (default `1`), output truncation guard |
| **Lossless Tool Schema** | Fixed 8-field `JsonSchema` struct (unknown keywords dropped); single-file `Functions::init` | Lossless `JsonSchema` (`extra` + `raw_schema` passthrough for `$ref`/`oneOf`/`format`/`additionalProperties`) + pluggable `ToolSourceProvider` merge pipeline |
| **Config & Resource CRUD** | Manual YAML editing; only `--list-*` flags | `--config` center + presets + comment-preserving atomic YAML editor; full `--add-*`/`--update-*`/`--delete-*` for providers, models, roles, sessions, agents, RAGs, macros, tools |
| **Interactive Selection & Completion** | Basic static shell completions; flags require exact argument values | Omitting values opens built-in fuzzy picker with preview; progressive multi-level `<Tab>` completion across pwsh/bash/zsh/fish/nu |
| **Docs, Diagnostics & i18n** | External wiki only; English-only UI | Built-in bilingual `--guide` & `--config help`; `--doctor` health check; full English/Chinese UI (`--language en\|zh\|auto`) |
| **REPL & Runtime** | Basic REPL without turn rollback or inline tool management | `.undo`, `.rewind`, `.retry`, `.tools`, `.set --save` hot-reload, `.file` path completion, `--serve-api-key`, Windows UTF-8 & Termux builds |

## Install

### With Cargo (Recommended for Rust users)

```sh
cargo install aichat-lg
```

### Pre-built Binaries (macOS / Linux / Windows / Android Termux)

Download pre-built binaries for macOS, Linux, Windows, and Android Termux (`aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android`) from [GitHub Releases](https://github.com/aslingguang/aichat-lg/releases), extract them, and add the `aichat-lg` binary to your `$PATH` (on Termux, place it in `$PREFIX/bin/aichat-lg` and run `chmod +x $PREFIX/bin/aichat-lg`).

### Build from Source

```sh
git clone https://github.com/aslingguang/aichat-lg
cd aichat-lg
cargo build --release      # binary: target/release/aichat-lg
```

## Quick Start

```sh
aichat-lg --guide               # built-in zero-doc quick guide & recommendations
aichat-lg --add-provider        # interactive: add an API provider and its models
aichat-lg --set-default-model   # interactive: pick and persist the default chat model
aichat-lg --config              # interactive: config center (with live hints & presets)
aichat-lg --config help         # view --config usage, setting effects & recommendations
aichat-lg --doctor              # diagnose config syntax, model connectivity, env & tools
aichat-lg --language zh         # switch the UI language for this run (en, zh, auto)
aichat-lg                       # start the Chat-REPL
aichat-lg -e "find files larger than 100MB"   # Shell Assistant
aichat-lg -f src/ Cargo.toml -- "review this crate"
git diff --staged | aichat-lg --schema 'type:str,breaking:bool,summary:str' | jq -e '.breaking == false'
cat app.log | aichat-lg --json "extract error summary"
```

Every selection flag (`--model`, `--role`, `--session`, `--agent`, `--rag`, `--macro`, `--config`) opens an interactive fuzzy picker or menu when its value is omitted.

## Features

### Multi-Providers

Talk to 20+ LLM providers through one unified interface.

- **Native clients:** `openai`, `openai-compatible`, `gemini`, `claude`, `cohere`, `azure-openai`, `vertexai`, `bedrock`
- **Built-in OpenAI-compatible presets:** `ai21`, `cloudflare`, `deepinfra`, `deepseek`, `ernie`, `github`, `groq`, `hunyuan`, `minimax`, `mistral`, `moonshot`, `openrouter`, `perplexity`, `qianwen`, `xai`, `zhipuai`
- **RAG-dedicated presets:** `jina`, `voyageai` (embeddings and rerankers)
- **Anything else:** any OpenAI-compatible endpoint (Ollama, LM Studio, vLLM, ...) via `type: openai-compatible`

### Bilingual UI (English / 中文)

The whole interface — CLI help, REPL command list, pickers, prompts and error messages — is localized.

| How | Command | Scope |
| --- | --- | --- |
| Temporary | `aichat-lg --language zh` | This run only |
| Persistent | `aichat-lg --set-language zh` | Saved to `config.yaml` |
| Live in REPL | `.set language zh` | Current REPL session |
| Environment | `AICHAT_LG_LANGUAGE=auto` | Follows the system locale |

Resolution order: `--language` > `AICHAT_LG_LANGUAGE` > `language` in `config.yaml` > English. Accepted values: `en`, `zh`, `auto` (plus aliases such as `zh-CN`, `English`, `中文`).

### Interactive Fuzzy Picker & Progressive Tab Completion

A built-in terminal picker (no external dependency) and multi-level Tab completion engine power interactive selection:

- Fuzzy matching over names, plus name/content search modes and a preview pane
- Progressive multi-level `<Tab>` completion (`aichat-lg --config help <Tab>`, `--config set <key> <Tab>`, `--config preset <Tab>`) with smart routing (`auto` shows inline lists for short options and preview pickers for large/complex lists)
- Toggleable at runtime via `multi_level_completion` (`true`/`false`, default `true`) and `completion_picker` (`auto`/`always`/`never`)

### Built-in Guide, Diagnostics & Unified Configuration Center

Manage every `config.yaml` option from the CLI or REPL — with built-in effect explanations, recommended values, custom presets, and one-command diagnostics. All writes are atomic and **preserve YAML comments**.

| Command | Description |
| --- | --- |
| `aichat-lg --guide [TOPIC]` | Built-in zero-doc handbook (`quickstart`, `providers`, `config`, `repl`, `workflows`, `all`) |
| `aichat-lg --doctor` | One-command health check (`config.yaml` syntax, default model connectivity, `AICHAT_LG_*` env overrides, `pdftotext`/`pandoc`/editor) |
| `aichat-lg --config` | Interactive categorized config center (fuzzy search, live effect/recommendation hints, presets & map editor) |
| `aichat-lg --config help [GROUP\|KEY\|all]` | Show `--config` usage, recommended presets, or detailed effect & recommendation for any group/key |
| `aichat-lg --config preset [NAME]` | Preview and one-click apply built-in (`daily`, `coding`, `session`, `pipe`) or custom presets |
| `aichat-lg --config save-preset [NAME]` | Save your current settings (modified-only, multi-select, or full snapshot) as a reusable preset |
| `aichat-lg --config delete-preset [NAME]` | Delete saved custom preset(s) |
| `aichat-lg --config list [GROUP]` | List current values across all 8 groups (highlights active `AICHAT_LG_*` env overrides) |
| `aichat-lg --config get <KEY>` | Read a single setting (supports `<map>.<subkey>`, e.g. `document_loaders.pdf`) |
| `aichat-lg --config set <KEY> <VALUE>` | Persist any scalar or map entry (`--config set document_loaders.pdf 'pdftotext $1 -'`) |
| `aichat-lg --config unset <KEY>` | Reset a setting back to default / `null` or remove a map entry |

### Provider & Model Management

Full CRUD from the command line — no manual YAML editing required. Interactive deletions include a confirmation prompt, and all config writes are atomic and **preserve your YAML comments**.

| Command | Description |
| --- | --- |
| `--add-provider [TYPE]` | Add a provider and its models (interactive; can fetch live model lists) |
| `--update-provider [PROVIDER]` | Update name, `api_base`, `api_key`, proxy/timeout (`extra`), platform fields (`organization_id`, Vertex AI, Bedrock) or models |
| `--delete-provider [PROVIDER]` | Delete provider(s) and their models |
| `--list-providers` | List configured provider names |
| `--update-models [PROVIDER]` | Pull live models for a provider and merge them, keeping custom settings |
| `--update-all-models` | Same, for every configured provider |
| `--update-model [MODEL]` | Edit per-model metadata (`type`, `real_name`, `max_input_tokens`, `max_output_tokens`, vision, function calling, pricing) |
| `--delete-model [MODEL]` | Delete configured model(s) |
| `--set-default-model [MODEL]` | Set and save the default chat model |
| `--list-models` | List all available chat models |
| `--sync-models` | Sync built-in provider model metadata from the remote `models.yaml` |

### Structured Output & Semantic Exit Codes (`--json` / `--schema`)

Use `aichat-lg` as a deterministic pipeline operator in Shell, PowerShell, or CI scripts:

```sh
# Shorthand schema piped directly into jq
git diff --staged | aichat-lg --schema 'type:str,breaking:bool,summary:str' | jq -e '.breaking == false'

# Optional field, enum, and array shorthand
cat issue.txt | aichat-lg --schema 'severity:str[low|mid|high],tags:str[],note?:str'

# Inline JSON Schema or existing .json schema file
cat payload.txt | aichat-lg --schema ./schema.json --schema-retries 3

# Any valid JSON object/array (auto-falls back if backend rejects native response_format)
cat app.log | aichat-lg --json "extract errors"
```

- **`--json`**: Requires a valid JSON object or array on `stdout`. Mutually exclusive with `--schema`, `-e/--execute`, and REPL mode.
- **`--schema <PATH|INLINE_JSON|SHORTHAND>`**: Resolves in order: (1) readable file path, (2) inline JSON starting with `{`, (3) shorthand `field[?]:type` (reusing `@param` types: `str`, `int`, `num`, `bool`, `str[a|b]`, `T[]`). Unenforced JSON Schema assertion keywords (e.g. `format`, `if`/`then`/`else`) emit a deduplicated warning to `stderr`.
- **`--schema-retries <N>`** (default `2`): Feeds exact validation errors back to the model for self-correction. If retries are exhausted, `stdout` stays **empty** and the process exits with code `4`.
- **Non-streaming & `--dry-run` note**: `--json` / `--schema` always force non-streaming and emit validated single-line JSON to `stdout` (progress, warnings, and tool echoes go to `stderr`). Combining `--json`/`--schema` with `--dry-run` skips remote calls and validation to print a debug preview (`exit=0`) — intended for local debugging only, not production JSON pipelines.

**Semantic Exit Codes:**

| Exit Code | Meaning | Pipeline Handling |
| :---: | --- | --- |
| `0` | Success (validated single-line JSON on `stdout` under `--json`/`--schema`; debug preview under `--dry-run`) | Pass to `jq` / downstream |
| `1` | General runtime error (or `--pick` cancelled) | Abort and alert |
| `2` | Invalid CLI arguments, flag conflicts, or invalid Schema spec | Fail fast (do not retry) |
| `3` | Transient network / 429 rate-limit / 5xx error | Safe to backoff & retry |
| `4` | Model output failed JSON / Schema validation after retries (`stdout` is empty) | Switch model or review |
| `5` | Tool execution failed/timed out or `max_tool_rounds` exhausted | Fallback per workflow |
| `130` | Interrupted by Ctrl+C / SIGINT (note: non-interactive Windows console event delivery is OS-limited) | Exit cleanly |

### CMD Mode

Explore powerful command-line functionalities with CMD mode.

![aichat-cmd](https://github.com/user-attachments/assets/6c58c549-1564-43cf-b772-e1c9fe91d19c)

### REPL Mode

An interactive Chat-REPL with tab autocompletion (commands, models, roles, sessions, config keys and local file paths), multi-line input, history search, configurable keybindings (emacs/vi), an external editor (<kbd>Ctrl+O</kbd>) and custom prompts.

![aichat-repl](https://github.com/user-attachments/assets/218fab08-cdae-4c3b-bcf8-39b6651f1362)

| Command | Description |
| --- | --- |
| `.help` / `.guide [topic]` / `.info` | Show help / built-in quick guide / system and config info |
| `.config [help\|preset\|save-preset\|delete-preset\|list\|get\|set\|unset]` | Interactive config center or direct persistent config commands |
| `.edit config` | Open the configuration file in your editor |
| `.model [name]` | Switch the LLM model (opens fuzzy picker if omitted) |
| `.prompt <text>` / `.role [name]` | Set a temporary role / create or switch role (picker if omitted) |
| `.info role` `.edit role` `.save role` `.exit role` | Inspect, edit, save or leave the active role |
| `.session [name]` | Start or switch to a session |
| `.empty session` `.compress session` `.clear` | Clear, summarize or wipe session messages |
| `.info session` `.edit session` `.save session` `.exit session` | Inspect, edit, save or leave the session |
| `.undo` | Undo the last turn and put its prompt back into the input box |
| `.rewind` | Rewind the session to an earlier turn (interactive picker with preview) |
| `.continue` `.retry` | Continue or regenerate the last response |
| `.agent [name] [session] [key=value]...` | Use an agent (picker if omitted), optionally with variables |
| `.starter` `.edit agent-config` `.info agent` `.exit agent` | Agent starters, config, info and exit |
| `.rag [name]` `.edit rag-docs` `.rebuild rag` `.sources rag` `.info rag` `.exit rag` | Manage the RAG knowledge base |
| `.macro [name] [text]` / `.info macro [name]` | Create, inspect or execute a macro (picker if omitted) |
| `.tools [info\|add\|update\|inspect\|dump\|test\|delete\|off\|<spec>]` / `.info tools` | Hot-reload, create, inspect, dump, test or toggle AI tools live in REPL |
| `.file <file\|dir\|url\|cmd\|loader:resource\|%%>... [-- text]` | Attach inputs and ask in one go |
| `.copy` | Copy the last response to the clipboard |
| `.set [--save] [key] [value]` | Change runtime settings (all 30+ settings; add `--save` to persist to `config.yaml`; omit args for interactive picker; `keybindings`/`editor` hot-reload) |
| `.delete <role\|session\|rag\|macro\|agent-data>` | Delete stored data (with confirmation) |
| `.exit` | Exit the REPL |

Type `:::` to start multi-line editing and `:::` again to finish it.

### Shell Assistant

Elevate your command-line efficiency. Describe your task in natural language and `aichat-lg` turns it into a precise shell command, adapted to your OS and shell. Generated commands can be **executed, revised, described, copied or discarded**.

![aichat-execute](https://github.com/user-attachments/assets/0c77e901-0da2-4151-aefc-a2af96bbb004)

```sh
aichat-lg -e "list the 10 largest files in this repo"
```

Add the shell integration to bind <kbd>Alt+E</kbd> to the assistant (bash, zsh, fish, PowerShell, Nushell):

```sh
# bash
echo 'source /path/to/aichat-lg/scripts/shell-integration/integration.bash' >> ~/.bashrc
# PowerShell
# add scripts/shell-integration/integration.ps1 to your $PROFILE
```

### Multi-Form Input

Accept diverse input forms such as stdin, local files and directories, and remote URLs, allowing flexibility in data handling.

| Input             | CMD                                     | REPL                             |
| ----------------- | --------------------------------------- | -------------------------------- |
| CMD               | `aichat-lg hello`                       |                                  |
| STDIN             | `cat data.txt \| aichat-lg`             |                                  |
| Last Reply        |                                         | `.file %%`                       |
| Local files       | `aichat-lg -f image.png -f data.txt`    | `.file image.png data.txt`       |
| Local directories | `aichat-lg -f dir/`                     | `.file dir/`                     |
| Remote URLs       | `aichat-lg -f https://example.com`      | `.file https://example.com`      |
| External commands | ```aichat-lg -f '`git diff`'```         | ```.file `git diff` ```          |
| Document loaders  | `aichat-lg -f jina:https://example.com` | `.file jina:https://example.com` |
| Combine Inputs    | `aichat-lg -f dir/ -f data.txt explain` | `.file dir/ data.txt -- explain` |

In REPL mode, `.file` autocompletes local paths (including relative paths, paths with spaces and directories).

### Role

Customize roles to tailor LLM behavior, enhancing interaction efficiency and boosting productivity.

![aichat-role](https://github.com/user-attachments/assets/023df6d2-409c-40bd-ac93-4174fd72f030)

> A role consists of a prompt and model configuration.

Manage roles from the CLI: `--role [ROLE]`, `--add-role [ROLE] [TEXT]` (interactive wizard with metadata when omitted), `--update-role [ROLE]` (edit prompt & frontmatter metadata), `--delete-role [ROLE]`, `--list-roles`.

### Session

Maintain context-aware conversations through sessions, ensuring continuity in interactions.

![aichat-session](https://github.com/user-attachments/assets/56583566-0f43-435f-95b3-730ae55df031)

> The left side uses a session, while the right side does not use a session.

- **CLI:** `--session/-s [SESSION]`, `--temp-session` (alias `--ts`), `--empty-session`, `--save-session`, `--update-session`, `--delete-session`, `--list-sessions`
- **Auto-naming:** new sessions can be named automatically from the first exchange
- **Auto-compression:** when the token count reaches `compress_threshold`, the session is summarized in the background (`.compress session` triggers it manually)
- **Time travel:** `.undo` reverts the last turn, `.rewind` jumps back to any earlier turn with a previewed picker

### Macro

Streamline repetitive tasks by combining a series of REPL commands into a custom macro.

![aichat-macro](https://github.com/user-attachments/assets/23c2a08f-5bd7-4bf3-817c-c484aa74a651)

CLI: `--macro [MACRO]`, `--add-macro [MACRO]`, `--update-macro [MACRO]`, `--delete-macro [MACRO]`, `--list-macros`.

### RAG

Integrate external documents into your LLM conversations for more accurate and contextually relevant responses.

![aichat-rag](https://github.com/user-attachments/assets/359f0cb8-ee37-432f-a89f-96a2ebab01f6)

Retrieval is **hybrid**: HNSW vector search and BM25 keyword search run in parallel, and results are fused with Reciprocal Rank Fusion — or re-scored by a reranker model when `rag_reranker_model` is configured.

CLI: `--rag [RAG]`, `--add-rag [RAG]`, `--update-rag [RAG]`, `--init-rag`, `--rebuild-rag`, `--delete-rag [RAG]`, `--list-rags`. REPL: `.rag`, `.edit rag-docs`, `.rebuild rag`, `.sources rag` (citation sources of the last query).

### Function Calling

Function calling supercharges LLMs by connecting them to external tools and data sources, enabling LLMs to go beyond their core capabilities and tackle a wider range of tasks.

See [llm-functions](https://github.com/aslingguang/llm-functions) to help you make the most of this feature.

#### AI Tools

Integrate external tools to automate tasks, retrieve information, and perform actions directly within your workflow. Tools live in a unified zero-build directory (`functions/tools/`):

- **Script-first tools (`functions/tools/<name>.<py|ps1|sh|js>`):** add `# @tool` / `# @param` comments (or a `/// aichat-tool` YAML block) at the top of the script; schemas are parsed live with no build step, and stdout is captured automatically (`@output auto`).
- **Declarative CLI bindings (`functions/tools/<name>.json`):** bind existing CLI tools/scripts via `x_tool.command`, `interpreter`, `cwd`, `cli_flags` (flags, arrays, negated booleans `!--no-flag`), and `stdin_param` — executed natively by Rust with zero wrapper script.
- **Optional override & upstream compatibility:** `functions/functions.json` acts as an optional override by tool name (and remains compatible with existing `sigoden/llm-functions` setups under `functions/bin/`).

CLI: `--use-tools/--tools [TOOLS]`, `--add-tool [TOOL]`, `--update-tool [TOOL]`, `--inspect-tool [TOOL]`, `--dump-tools` (prints the final merged LLM JSON declarations array; composable with `--agent` / `--use-tools`), `--test-tool [TOOL]`, `--delete-tool [TOOL]`, `--list-tools`.

**Function Calling Guardrails & Configuration (`config.yaml`):**

| Key | Default | Description |
| --- | --- | --- |
| `max_tool_rounds` | `8` | Maximum recursive tool-calling rounds per user turn (`0` = unlimited). |
| `tool_timeout` | `60` | Per-tool subprocess timeout in seconds (`0` = unlimited). **Behavior difference vs upstream `aichat`:** upstream imposes no timeout; slow tools such as `web_search_tavily` or `execute_command` will be terminated after 60s unless you raise this value or set `tool_timeout: 0`. |
| `tool_error_feedback` | `true` | Feed tool failures/timeouts back to the LLM as JSON so it can self-correct instead of aborting the turn. |
| `tool_fallback_stdout` | `false` | Global fallback to stdout when `$LLM_OUTPUT` is absent/empty (`@tool` scripts and declarative CLI bindings capture stdout automatically by default). |
| `tool_concurrency` | `1` | Maximum concurrent tool calls per model turn. Defaults to `1` (sequential) to preserve side-effect ordering (e.g. write then read) and prevent interleaved terminal output; raise to `2–4` only for read-only parallel tools. |

![aichat-tool](https://github.com/user-attachments/assets/7459a111-7258-4ef0-a2dd-624d0f1b4f92)

#### AI Agents (CLI version of OpenAI GPTs)

AI Agent = Instructions (Prompt) + Tools (Function Callings) + Documents (RAG).

![aichat-agent](https://github.com/user-attachments/assets/0b7e687d-e642-4e8a-b1c1-d2d9b2da2b6b)

CLI: `--agent/-a [AGENT]`, `--add-agent [AGENT]`, `--agent-variable <NAME> <VALUE>`, `--update-agent [AGENT]`, `--update-agent-config [AGENT]`, `--delete-agent [AGENT]`, `--delete-agent-data [AGENT]`, `--list-agents`.

### Local Server Capabilities

`aichat-lg` includes a lightweight built-in HTTP server for easy deployment.

```
$ aichat-lg --serve
Chat Completions API: http://127.0.0.1:8000/v1/chat/completions
Embeddings API:       http://127.0.0.1:8000/v1/embeddings
Rerank API:           http://127.0.0.1:8000/v1/rerank
LLM Playground:       http://127.0.0.1:8000/playground
LLM Arena:            http://127.0.0.1:8000/arena?num=2
```

`--serve [ADDRESS]` accepts a port (`--serve 9000`), an IP (`--serve 0.0.0.0`) or a full address (`--serve 0.0.0.0:9000`); the default comes from `serve_addr` in `config.yaml`.

Additional endpoints:

| Endpoint | Description |
| --- | --- |
| `GET /v1/models` | List all available models (including a `default` alias) |
| `GET /v1/roles` | List roles |
| `GET /v1/rags` | List RAG knowledge bases |
| `POST /v1/rags/search` | Search a RAG (`{"name": "...", "input": "..."}`) |

#### Proxy LLM APIs

Test with curl:

```sh
curl -X POST -H "Content-Type: application/json" -d '{
  "model":"claude:claude-3-5-sonnet-20240620",
  "messages":[{"role":"user","content":"hello"}], 
  "stream":true
}' http://127.0.0.1:8000/v1/chat/completions
```

#### LLM Playground

A web application to interact with supported LLMs directly from your browser.

![aichat-llm-playground](https://github.com/user-attachments/assets/aab1e124-1274-4452-b703-ef15cda55439)

#### LLM Arena

A web platform to compare different LLMs side-by-side.

![aichat-llm-arena](https://github.com/user-attachments/assets/edabba53-a1ef-4817-9153-38542ffbfec6)

## Custom Themes

`aichat-lg` supports custom dark and light themes, which highlight response text and code blocks.

![aichat-themes](https://github.com/sigoden/aichat/assets/4012553/29fa8b79-031e-405d-9caa-70d24fa0acf8)

Set `theme: light` or `theme: dark` in `config.yaml` (or `AICHAT_LG_THEME`). When unset, `aichat-lg` detects the terminal color scheme. Drop a custom `light.tmTheme` / `dark.tmTheme` into the config directory to override the built-in themes.

## Shell Completions

`aichat-lg --completions <shell>` **prints** the completion script to stdout (it does not modify your shell config automatically). Evaluate or save its output in your shell profile to enable `<Tab>` autocompletion — including **multi-level subcommand completion** (e.g. `aichat-lg --config help <Tab>`, `aichat-lg --config set <key> <Tab>`) and **fuzzy picker integration**:

```powershell
# PowerShell (add to your $PROFILE, AFTER any PSReadLine / PSFzf Tab bindings)
Invoke-Expression (& aichat-lg --completions pwsh | Out-String)
```

```sh
# Bash (add to ~/.bashrc)
eval "$(aichat-lg --completions bash)"

# Zsh (add to ~/.zshrc)
eval "$(aichat-lg --completions zsh)"

# Fish (save once)
aichat-lg --completions fish > ~/.config/fish/completions/aichat-lg.fish

# Nushell (save and source in config.nu)
aichat-lg --completions nu | save -f ~/.config/nushell/aichat-lg-completions.nu
```

- **Important for PowerShell users with `PSFzf` / `MenuComplete`:** place the `Invoke-Expression` line **after** `Set-PSReadLineKeyHandler -Key Tab` in `$PROFILE` if you want `<Tab>` to open `aichat-lg`'s built-in preview fuzzy picker directly (it still delegates non-`aichat-lg` commands back to `Invoke-FzfTabCompletion` / `MenuComplete`). Even if placed earlier, multi-level list completion works seamlessly inside `PSFzf` / `MenuComplete`.
- **Important if building from source:** after `cargo build --release`, install the updated binary into your `$PATH` (e.g. `cargo install --path . --force`) and reload your shell completion script so `<Tab>` completion and newly added flags stay in sync.
- **Dynamic completion tuning (no script reload required):**
  - `aichat-lg --config set multi_level_completion true|false` — enable/disable multi-level `<Tab>` completion (default: `true`)
  - `aichat-lg --config set completion_picker auto|always|never` — control when `<Tab>` opens the full-screen fuzzy picker vs. inline list (default: `auto`)

## CLI Reference

| Group | Options |
| --- | --- |
| Model | `-m/--model`, `--set-default-model`, `--update-models`, `--update-all-models`, `--update-model`, `--delete-model`, `--sync-models`, `--list-models` |
| Provider | `--add-provider`, `--update-provider`, `--delete-provider`, `--list-providers` |
| Session | `-s/--session`, `--temp-session` (`--ts`), `--empty-session`, `--save-session`, `--update-session`, `--delete-session`, `--list-sessions` |
| Role | `-r/--role`, `--add-role [ROLE] [TEXT]`, `--update-role`, `--delete-role`, `--list-roles` |
| Agent | `-a/--agent`, `--add-agent`, `--agent-variable <NAME> <VALUE>`, `--update-agent`, `--update-agent-config`, `--delete-agent`, `--delete-agent-data`, `--list-agents` |
| Tool | `--use-tools`/`--tools`, `--add-tool`, `--update-tool`, `--inspect-tool`, `--dump-tools`, `--test-tool`, `--delete-tool`, `--list-tools` |
| RAG | `--rag`, `--add-rag`, `--update-rag`, `--init-rag`, `--rebuild-rag`, `--delete-rag`, `--list-rags` |
| Macro | `--macro`, `--add-macro`, `--update-macro`, `--delete-macro`, `--list-macros` |
| General | `--json`, `--schema <SPEC>`, `--schema-retries <N>`, `--config [ARGS]`, `--guide [TOPIC]`, `--doctor`, `--language`, `--set-language`, `--completions`, `--prompt`, `-f/--file`, `-e/--execute`, `-c/--code`, `-S/--no-stream`, `--dry-run`, `--info`, `--serve`, `-h/--help`, `-V/--version` |

Run `aichat-lg --help` (or `aichat-lg --language zh --help`) for grouped, localized help, `aichat-lg --guide` for the built-in quick handbook, or `aichat-lg --config help` for detailed configuration recommendations.

## Configuration

- **First-run setup:** when no `config.yaml` exists, `aichat-lg` launches an interactive wizard to add your first provider & models, choose the default UI language, and optionally apply the `daily` recommended preset.
- **Config file:** `~/.config/aichat-lg/config.yaml` (override with `AICHAT_LG_CONFIG_FILE` / `AICHAT_LG_CONFIG_DIR`); see [`config.example.yaml`](./config.example.yaml) and [`config.agent.example.yaml`](./config.agent.example.yaml).
- **Environment variables:** every config key has an `AICHAT_LG_<KEY>` counterpart (e.g. `AICHAT_LG_MODEL`, `AICHAT_LG_LANGUAGE`, `AICHAT_LG_THEME`, `AICHAT_LG_SERVE_ADDR`). Run `aichat-lg --doctor` to inspect active overrides.
- **Other locations:** `roles/`, `sessions/`, `rags/`, `macros/`, `presets/`, `agents/` and `functions/` each have their own directory under the config dir.
- **Model metadata:** `--sync-models` refreshes built-in models from `sync_models_url`.

## Development

```sh
cargo test --all                          # unit tests
cargo clippy --all --all-targets -- -D warnings
cargo fmt --all --check
```

## Documentation & Credits

`aichat-lg` is forked from [sigoden/aichat](https://github.com/sigoden/aichat). Core concept guides from upstream remain helpful alongside the built-in `aichat-lg --guide` and `aichat-lg --config help`:

- [Upstream Wiki (sigoden/aichat)](https://github.com/sigoden/aichat/wiki)
- [Chat-REPL Guide](https://github.com/sigoden/aichat/wiki/Chat-REPL-Guide)
- [Command-Line Guide](https://github.com/sigoden/aichat/wiki/Command-Line-Guide)
- [Role Guide](https://github.com/sigoden/aichat/wiki/Role-Guide)
- [Macro Guide](https://github.com/sigoden/aichat/wiki/Macro-Guide)
- [RAG Guide](https://github.com/sigoden/aichat/wiki/RAG-Guide)
- [Environment Variables](https://github.com/sigoden/aichat/wiki/Environment-Variables)
- [Configuration Guide](https://github.com/sigoden/aichat/wiki/Configuration-Guide)
- [Custom Theme](https://github.com/sigoden/aichat/wiki/Custom-Theme)
- [Custom REPL Prompt](https://github.com/sigoden/aichat/wiki/Custom-REPL-Prompt)
- [FAQ](https://github.com/sigoden/aichat/wiki/FAQ)

## License

Copyright (c) 2023-2025 aichat-developers.

`aichat-lg` is made available under the terms of either the MIT License or the Apache License 2.0, at your option.

See the LICENSE-APACHE and LICENSE-MIT files for license details.
