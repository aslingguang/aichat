#compdef aichat-lg

autoload -U is-at-least

_aichat_lg() {
    typeset -A opt_args
    typeset -a _arguments_options
    local ret=1

    if is-at-least 5.2; then
        _arguments_options=(-s -S -C)
    else
        _arguments_options=(-s -C)
    fi

    local context curcontext="$curcontext" state line
    local common=(
'-m[Select a LLM model]:MODEL:->models' \
'--model[Select a LLM model]:MODEL:->models' \
'--set-default-model[Set and save the default chat model]:MODEL:->models' \
'--update-models[Update live models for selected provider(s)]:PROVIDER:->providers' \
'--update-all-models[Update live models for all configured providers]' \
'--update-model[Update metadata for a configured model]:MODEL:->models' \
'--delete-model[Delete configured model(s)]:MODEL:->models' \
'--sync-models[Sync built-in provider models]' \
'--list-models[List all available chat models]' \
'--add-provider[Add a new API provider and models]:TYPE: ' \
'--update-provider[Update an existing provider configuration]:PROVIDER:->providers' \
'--delete-provider[Delete configured provider(s)]:PROVIDER:->providers' \
'--list-providers[List all configured provider names]' \
'-s[Start or join a session]:SESSION:->sessions' \
'--session[Start or join a session]:SESSION:->sessions' \
'--temp-session[Start a temporary session]' \
'--ts[Start a temporary session]' \
'--empty-session[Ensure the session is empty]' \
'--save-session[Ensure the new conversation is saved to the session]' \
'--update-session[Update session name or model]:SESSION:->sessions' \
'--delete-session[Delete saved session(s)]:SESSION:->sessions' \
'--list-sessions[List all sessions]' \
'-r[Select a role]:ROLE:->roles' \
'--role[Select a role]:ROLE:->roles' \
'--add-role[Create a new role]' \
'--update-role[Update a role name or prompt]:ROLE:->roles' \
'--delete-role[Delete custom role(s)]:ROLE:->roles' \
'--list-roles[List all roles]' \
'-a[Start an agent]:AGENT:->agents' \
'--agent[Start an agent]:AGENT:->agents' \
'--add-agent[Create a new agent via interactive wizard]:AGENT: ' \
'--agent-variable[Set agent variables]:NAME:->dynamic' \
'--update-agent[Update agent definition or config.yaml]:AGENT:->agents' \
'--update-agent-config[Update agent config.yaml]:AGENT:->agents' \
'--delete-agent[Delete agent definition(s)]:AGENT:->agents' \
'--delete-agent-data[Delete agent data]:AGENT:->dynamic' \
'--list-agents[List all agents]' \
'--use-tools[Enable tool(s) or aliases for this run]:TOOLS:->dynamic' \
'--tools[Alias for --use-tools]:TOOLS:->dynamic' \
'--add-tool[Bind existing CLI (declarative JSON) or create @tool script]:TOOL: ' \
'--update-tool[Edit tool script, declarative CLI config, or JSON]:TOOL:->tools' \
'--inspect-tool[Inspect tool source and parsed LLM JSON Schema]:TOOL:->tools' \
'--dump-tools[Print final merged LLM tool declarations JSON array]' \
'--test-tool[Test a tool locally]:TOOL:->tools' \
'--delete-tool[Delete declared tool(s)]:TOOL:->tools' \
'--list-tools[List all declared tools]' \
'--rag[Start a RAG]:RAG:->rags' \
'--add-rag[Create a new RAG knowledge base via interactive wizard]:RAG: ' \
'--update-rag[Update a RAG knowledge base (docs, reranker, top_k, rebuild)]:RAG:->rags' \
'--init-rag[Non-interactively initialize a RAG index from --file paths]' \
'--rebuild-rag[Rebuild the RAG to sync document changes]' \
'--delete-rag[Delete RAG(s)]:RAG:->rags' \
'--list-rags[List all RAGs]' \
'--macro[Execute a macro]:MACRO:->macros' \
'--add-macro[Create a new macro]:MACRO: ' \
'--update-macro[Update an existing macro]:MACRO:->macros' \
'--delete-macro[Delete macro(s)]:MACRO:->macros' \
'--list-macros[List all macros]' \
'--config[Interactive config center or help/preset/save-preset/delete-preset/list/get/set/unset]:ACTION:(help preset save-preset delete-preset list get set unset)' \
'--guide[Built-in zero-doc quick guide & recommendations]:TOPIC:(quickstart providers config repl rag agent macro tools workflows all)' \
'--doctor[Diagnose config.yaml syntax, model connectivity, env overrides & external tools]' \
'--language[Temporarily set display language]:LANG:(en zh auto)' \
'--set-language[Set and save default display language]:LANG:(en zh auto)' \
'--completions[Generate shell completion script]:SHELL:(pwsh bash zsh fish nu)' \
'--prompt[Use the system prompt]:PROMPT: ' \
'*-f[Include files, directories, or URLs]:FILE:_files' \
'*--file[Include files, directories, or URLs]:FILE:_files' \
'-e[Execute commands in natural language]' \
'--execute[Execute commands in natural language]' \
'-c[Output code only]' \
'--code[Output code only]' \
'--json[Require valid JSON output (object or array)]' \
'--schema[Require JSON matching a JSON Schema file, inline JSON, or shorthand]:SPEC:_files' \
'--schema-retries[Max self-correction retries for --json / --schema]:N: ' \
'-S[Turn off stream mode]' \
'--no-stream[Turn off stream mode]' \
'--dry-run[Display the message without sending it]' \
'--info[Display information]' \
'--serve[Serve the LLM API and WebAPP]' \
'--serve-api-key[Bearer API key required for --serve /v1/* endpoints]:KEY: ' \
'-h[Print help]' \
'--help[Print help]' \
'-V[Print version]' \
'--version[Print version]' \
'*::text -- Input text:' \
    )

    _arguments "${_arguments_options[@]}" $common \
        && ret=0
    case $state in
        dynamic)
            local -a prev_words vals
            if (( CURRENT > 2 )); then
                prev_words=("${words[@]:1:$((CURRENT - 2))}")
                vals=( ${(f)"$(_call_program values aichat-lg --complete-list "${PREFIX}" "${prev_words[@]}" 2>/dev/null)"} )
                _wanted values expl 'value' compadd -a vals && ret=0
            fi
            ;;
        models|roles|sessions|agents|tools|rags|macros|providers)
            local -a values expl
            values=( ${(f)"$(_call_program values aichat-lg --list-$state)"} )
            _wanted values expl $state compadd -a values && ret=0
            ;;
    esac
    return ret
}

_aichat_lg_tab_complete() {
    local buf="${LBUFFER}"
    local -a words
    words=(${(z)buf})
    if [[ ${#words[@]} -ge 1 && ( "${words[1]:t}" == "aichat-lg" || "${words[1]:t}" == "ai" ) ]]; then
        local -a prev_words
        local query="" replace_len=0
        if [[ "${buf}" == *[[:space:]] ]]; then
            prev_words=("${words[@]:1}")
        elif [[ ${#words[@]} -ge 2 ]]; then
            prev_words=("${words[@]:1:-1}")
            query="${words[-1]}"
            replace_len=${#query}
        fi
        if [[ ${#prev_words[@]} -ge 1 && "$query" != -* ]]; then
            local comp_raw
            comp_raw="$(aichat-lg --complete "cur:${query}" "${prev_words[@]}" 2>/dev/null)"
            local -a comp_lines
            comp_lines=(${(f)comp_raw})
            if [[ ${#comp_lines[@]} -ge 1 && "${comp_lines[1]}" == picker:* ]]; then
                local kind="${comp_lines[1]#picker:}"
                local picked
                if [[ -n "$query" ]]; then
                    picked="$(aichat-lg --pick "$kind" "$query")"
                else
                    picked="$(aichat-lg --pick "$kind")"
                fi
                if [[ $? -eq 0 && -n "$picked" ]]; then
                    if (( replace_len > 0 )); then
                        LBUFFER="${LBUFFER[1,-$((replace_len + 1))]}"
                    fi
                    LBUFFER+="${(q)picked} "
                fi
                zle reset-prompt
                return
            elif [[ ${#comp_lines[@]} -ge 2 && "${comp_lines[1]}" == "list" ]]; then
                local -a vals
                local entry val
                for entry in "${comp_lines[@]:1}"; do
                    val="${entry%%$'\t'*}"
                    if [[ -z "$query" || "$val" == "$query"* ]]; then
                        vals+=("$val")
                    fi
                done
                if (( ${#vals[@]} == 1 )); then
                    if (( replace_len > 0 )); then
                        LBUFFER="${LBUFFER[1,-$((replace_len + 1))]}"
                    fi
                    LBUFFER+="${(q)vals[1]} "
                    zle reset-prompt
                    return
                fi
            fi
        fi
    fi
    zle expand-or-complete
}

if [[ -o interactive ]] && whence zle >/dev/null 2>&1; then
    zle -N _aichat_lg_tab_complete
    bindkey '^I' _aichat_lg_tab_complete
fi

(( $+functions[_aichat_lg_commands] )) ||
_aichat_lg_commands() {
    local commands; commands=()
    _describe -t commands 'aichat-lg commands' commands "$@"
}

if [ "$funcstack[1]" = "_aichat_lg" ]; then
    _aichat_lg "$@"
else
    compdef _aichat_lg aichat-lg
fi
