# AIChat: All-in-one LLM CLI Tool

[![CI](https://github.com/aslingguang/aichat/actions/workflows/ci.yaml/badge.svg)](https://github.com/aslingguang/aichat/actions/workflows/ci.yaml)
[![Crates](https://img.shields.io/crates/v/aichat.svg)](https://crates.io/crates/aichat)
[![Discord](https://img.shields.io/discord/1226737085453701222?label=Discord)](https://discord.gg/mr3ZZUB9hG)

**English** | [简体中文](./README.zh-CN.md)

AIChat is an all-in-one LLM CLI tool featuring Shell Assistant, CMD & REPL Mode, RAG, AI Tools & Agents, and more.

## Install

### Pre-built Binaries

Download pre-built binaries for macOS, Linux, and Windows from [GitHub Releases](https://github.com/aslingguang/aichat/releases), extract them, and add the `aichat` binary to your `$PATH`.

### Build from Source

```sh
git clone https://github.com/aslingguang/aichat
cd aichat
cargo build --release      # binary: target/release/aichat
```

## Quick Start

```sh
aichat --guide               # built-in zero-doc quick guide & recommendations
aichat --add-provider        # interactive: add an API provider and its models
aichat --set-default-model   # interactive: pick and persist the default chat model
aichat --config              # interactive: config center (with live hints & presets)
aichat --config help         # view --config usage, setting effects & recommendations
aichat --doctor              # diagnose config syntax, model connectivity, env & tools
aichat --language zh         # switch the UI language for this run (en, zh, auto)
aichat                       # start the Chat-REPL
aichat -e "find files larger than 100MB"   # Shell Assistant
aichat -f src/ Cargo.toml -- "review this crate"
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
| Temporary | `aichat --language zh` | This run only |
| Persistent | `aichat --set-language zh` | Saved to `config.yaml` |
| Live in REPL | `.set language zh` | Current REPL session |
| Environment | `AICHAT_LANGUAGE=auto` | Follows the system locale |

Resolution order: `--language` > `AICHAT_LANGUAGE` > `language` in `config.yaml` > English. Accepted values: `en`, `zh`, `auto` (plus aliases such as `zh-CN`, `English`, `中文`).

### Interactive Fuzzy Picker & Progressive Tab Completion

A built-in terminal picker (no external dependency) and multi-level Tab completion engine power interactive selection:

- Fuzzy matching over names, plus name/content search modes and a preview pane
- Progressive multi-level `<Tab>` completion (`aichat --config help <Tab>`, `--config set <key> <Tab>`, `--config preset <Tab>`) with smart routing (`auto` shows inline lists for short options and preview pickers for large/complex lists)
- Toggleable at runtime via `multi_level_completion` (`true`/`false`, default `true`) and `completion_picker` (`auto`/`always`/`never`)

### Built-in Guide, Diagnostics & Unified Configuration Center

Manage every `config.yaml` option from the CLI or REPL — with built-in effect explanations, recommended values, custom presets, and one-command diagnostics. All writes are atomic and **preserve YAML comments**.

| Command | Description |
| --- | --- |
| `aichat --guide [TOPIC]` | Built-in zero-doc handbook (`quickstart`, `providers`, `config`, `repl`, `workflows`, `all`) |
| `aichat --doctor` | One-command health check (`config.yaml` syntax, default model connectivity, `AICHAT_*` env overrides, `pdftotext`/`pandoc`/editor) |
| `aichat --config` | Interactive categorized config center (fuzzy search, live effect/recommendation hints, presets & map editor) |
| `aichat --config help [GROUP\|KEY\|all]` | Show `--config` usage, recommended presets, or detailed effect & recommendation for any group/key |
| `aichat --config preset [NAME]` | Preview and one-click apply built-in (`daily`, `coding`, `session`, `pipe`) or custom presets |
| `aichat --config save-preset [NAME]` | Save your current settings (modified-only, multi-select, or full snapshot) as a reusable preset |
| `aichat --config delete-preset [NAME]` | Delete saved custom preset(s) |
| `aichat --config list [GROUP]` | List current values across all 8 groups (highlights active `AICHAT_*` env overrides) |
| `aichat --config get <KEY>` | Read a single setting (supports `<map>.<subkey>`, e.g. `document_loaders.pdf`) |
| `aichat --config set <KEY> <VALUE>` | Persist any scalar or map entry (`--config set document_loaders.pdf 'pdftotext $1 -'`) |
| `aichat --config unset <KEY>` | Reset a setting back to default / `null` or remove a map entry |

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

### CMD Mode

Explore powerful command-line functionalities with AIChat's CMD mode.

![aichat-cmd](https://github.com/user-attachments/assets/6c58c549-1564-43cf-b772-e1c9fe91d19c)

### REPL Mode

An interactive Chat-REPL with tab autocompletion (commands, models, roles, sessions and local file paths), multi-line input, history search, configurable keybindings (emacs/vi), an external editor (<kbd>Ctrl+O</kbd>) and custom prompts.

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
| `.macro [name] [text]` | Create or execute a macro (picker if omitted) |
| `.file <file\|dir\|url\|cmd\|loader:resource\|%%>... [-- text]` | Attach inputs and ask in one go |
| `.copy` | Copy the last response to the clipboard |
| `.set [--save] [key] [value]` | Change runtime settings (all 30+ settings; add `--save` to persist to `config.yaml`; omit args for interactive picker; `keybindings`/`editor` hot-reload) |
| `.delete <role\|session\|rag\|macro\|agent-data>` | Delete stored data (with confirmation) |
| `.exit` | Exit the REPL |

Type `:::` to start multi-line editing and `:::` again to finish it.

### Shell Assistant

Elevate your command-line efficiency. Describe your task in natural language and AIChat turns it into a precise shell command, adapted to your OS and shell. Generated commands can be **executed, revised, described, copied or discarded**.

![aichat-execute](https://github.com/user-attachments/assets/0c77e901-0da2-4151-aefc-a2af96bbb004)

```sh
aichat -e "list the 10 largest files in this repo"
```

Add the shell integration to bind <kbd>Alt+E</kbd> to the assistant (bash, zsh, fish, PowerShell, Nushell):

```sh
# bash
echo 'source /path/to/aichat/scripts/shell-integration/integration.bash' >> ~/.bashrc
# PowerShell
# add scripts/shell-integration/integration.ps1 to your $PROFILE
```

### Multi-Form Input

Accept diverse input forms such as stdin, local files and directories, and remote URLs, allowing flexibility in data handling.

| Input             | CMD                                  | REPL                             |
| ----------------- | ------------------------------------ | -------------------------------- |
| CMD               | `aichat hello`                       |                                  |
| STDIN             | `cat data.txt \| aichat`             |                                  |
| Last Reply        |                                      | `.file %%`                       |
| Local files       | `aichat -f image.png -f data.txt`    | `.file image.png data.txt`       |
| Local directories | `aichat -f dir/`                     | `.file dir/`                     |
| Remote URLs       | `aichat -f https://example.com`      | `.file https://example.com`      |
| External commands | ```aichat -f '`git diff`'```         | ```.file `git diff` ```          |
| Document loaders  | `aichat -f jina:https://example.com` | `.file jina:https://example.com` |
| Combine Inputs    | `aichat -f dir/ -f data.txt explain` | `.file dir/ data.txt -- explain` |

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

CLI: `--rag [RAG]`, `--rebuild-rag`, `--delete-rag`, `--list-rags`. REPL: `.rag`, `.edit rag-docs`, `.rebuild rag`, `.sources rag` (citation sources of the last query).

### Function Calling

Function calling supercharges LLMs by connecting them to external tools and data sources, enabling LLMs to go beyond their core capabilities and tackle a wider range of tasks.

We have created a new repository [https://github.com/aslingguang/llm-functions](https://github.com/aslingguang/llm-functions) to help you make the most of this feature.

#### AI Tools

Integrate external tools to automate tasks, retrieve information, and perform actions directly within your workflow. Tool calls are de-duplicated and loop-protected, and results are fed back into the conversation automatically.

![aichat-tool](https://github.com/user-attachments/assets/7459a111-7258-4ef0-a2dd-624d0f1b4f92)

#### AI Agents (CLI version of OpenAI GPTs)

AI Agent = Instructions (Prompt) + Tools (Function Callings) + Documents (RAG).

![aichat-agent](https://github.com/user-attachments/assets/0b7e687d-e642-4e8a-b1c1-d2d9b2da2b6b)

CLI: `--agent/-a [AGENT]`, `--agent-variable <NAME> <VALUE>`, `--update-agent-config [AGENT]`, `--delete-agent-data [AGENT]`, `--list-agents`.

### Local Server Capabilities

AIChat includes a lightweight built-in HTTP server for easy deployment.

```
$ aichat --serve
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

AIChat supports custom dark and light themes, which highlight response text and code blocks.

![aichat-themes](https://github.com/aslingguang/aichat/assets/4012553/29fa8b79-031e-405d-9caa-70d24fa0acf8)

Set `theme: light` or `theme: dark` in `config.yaml` (or `AICHAT_THEME`). When unset, AIChat detects the terminal color scheme. Drop a custom `light.tmTheme` / `dark.tmTheme` into the config directory to override the built-in themes.

## Shell Completions

`aichat --completions <shell>` **prints** the completion script to stdout (it does not modify your shell config automatically). Evaluate or save its output in your shell profile to enable `<Tab>` autocompletion — including **multi-level subcommand completion** (e.g. `aichat --config help <Tab>`, `aichat --config set <key> <Tab>`) and **fuzzy picker integration**:

```powershell
# PowerShell (add to your $PROFILE, AFTER any PSReadLine / PSFzf Tab bindings)
Invoke-Expression (& aichat --completions pwsh | Out-String)
```

```sh
# Bash (add to ~/.bashrc)
eval "$(aichat --completions bash)"

# Zsh (add to ~/.zshrc)
eval "$(aichat --completions zsh)"

# Fish (save once)
aichat --completions fish > ~/.config/fish/completions/aichat.fish

# Nushell (save and source in config.nu)
aichat --completions nu | save -f ~/.config/nushell/aichat-completions.nu
```

- **Important for PowerShell users with `PSFzf` / `MenuComplete`:** place the `Invoke-Expression` line **after** `Set-PSReadLineKeyHandler -Key Tab` in `$PROFILE` if you want `<Tab>` to open AIChat's built-in preview fuzzy picker directly (it still delegates non-AIChat commands back to `Invoke-FzfTabCompletion` / `MenuComplete`). Even if placed earlier, multi-level list completion works seamlessly inside `PSFzf` / `MenuComplete`.
- **Important if building from source:** make sure the `aichat` binary in your `$PATH` is the same newly built binary used in `--completions` (avoid mixing an older Scoop/Homebrew binary in `$PATH` with a newer `target/release/aichat`).
- **Dynamic completion tuning (no script reload required):**
  - `aichat --config set multi_level_completion true|false` — enable/disable multi-level `<Tab>` completion (default: `true`)
  - `aichat --config set completion_picker auto|always|never` — control when `<Tab>` opens the full-screen fuzzy picker vs. inline list (default: `auto`)

## CLI Reference

| Group | Options |
| --- | --- |
| Model | `-m/--model`, `--set-default-model`, `--update-models`, `--update-all-models`, `--update-model`, `--delete-model`, `--sync-models`, `--list-models` |
| Provider | `--add-provider`, `--update-provider`, `--delete-provider`, `--list-providers` |
| Session | `-s/--session`, `--temp-session` (`--ts`), `--empty-session`, `--save-session`, `--update-session`, `--delete-session`, `--list-sessions` |
| Role | `-r/--role`, `--add-role [ROLE] [TEXT]`, `--update-role`, `--delete-role`, `--list-roles` |
| Agent | `-a/--agent`, `--agent-variable <NAME> <VALUE>`, `--update-agent-config`, `--delete-agent-data`, `--list-agents` |
| RAG | `--rag`, `--rebuild-rag`, `--delete-rag`, `--list-rags` |
| Macro | `--macro`, `--add-macro`, `--update-macro`, `--delete-macro`, `--list-macros` |
| General | `--config [ARGS]`, `--guide [TOPIC]`, `--doctor`, `--language`, `--set-language`, `--completions`, `--prompt`, `-f/--file`, `-e/--execute`, `-c/--code`, `-S/--no-stream`, `--dry-run`, `--info`, `--serve`, `-h/--help`, `-V/--version` |

Run `aichat --help` (or `aichat --language zh --help`) for grouped, localized help, `aichat --guide` for the built-in quick handbook, or `aichat --config help` for detailed configuration recommendations.

## Configuration

- **First-run setup:** when no `config.yaml` exists, AIChat launches an interactive wizard to add your first provider & models, choose the default UI language, and optionally apply the `daily` recommended preset.
- **Config file:** `~/.config/aichat/config.yaml` (override with `AICHAT_CONFIG_FILE` / `AICHAT_CONFIG_DIR`); see [`config.example.yaml`](./config.example.yaml) and [`config.agent.example.yaml`](./config.agent.example.yaml).
- **Environment variables:** every config key has an `AICHAT_<KEY>` counterpart (e.g. `AICHAT_MODEL`, `AICHAT_LANGUAGE`, `AICHAT_THEME`, `AICHAT_SERVE_ADDR`). Run `aichat --doctor` to inspect active overrides.
- **Other locations:** `roles/`, `sessions/`, `rags/`, `macros/`, `presets/`, `agents/` and `functions/` each have their own directory under the config dir.
- **Model metadata:** `--sync-models` refreshes built-in models from `sync_models_url`.

## Development

```sh
cargo test --all                          # unit tests
cargo clippy --all --all-targets -- -D warnings
cargo fmt --all --check
```

## Documentation

- [Chat-REPL Guide](https://github.com/aslingguang/aichat/wiki/Chat-REPL-Guide)
- [Command-Line Guide](https://github.com/aslingguang/aichat/wiki/Command-Line-Guide)
- [Role Guide](https://github.com/aslingguang/aichat/wiki/Role-Guide)
- [Macro Guide](https://github.com/aslingguang/aichat/wiki/Macro-Guide)
- [RAG Guide](https://github.com/aslingguang/aichat/wiki/RAG-Guide)
- [Environment Variables](https://github.com/aslingguang/aichat/wiki/Environment-Variables)
- [Configuration Guide](https://github.com/aslingguang/aichat/wiki/Configuration-Guide)
- [Custom Theme](https://github.com/aslingguang/aichat/wiki/Custom-Theme)
- [Custom REPL Prompt](https://github.com/aslingguang/aichat/wiki/Custom-REPL-Prompt)
- [FAQ](https://github.com/aslingguang/aichat/wiki/FAQ)

## License

Copyright (c) 2023-2025 aichat-developers.

AIChat is made available under the terms of either the MIT License or the Apache License 2.0, at your option.

See the LICENSE-APACHE and LICENSE-MIT files for license details.
