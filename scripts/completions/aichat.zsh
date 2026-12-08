#compdef aichat

autoload -U is-at-least

_aichat() {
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
'--agent-variable[Set agent variables]' \
'--delete-agent-data[Delete agent data]:AGENT:->agents' \
'--list-agents[List all agents]' \
'--rag[Start a RAG]:RAG:->rags' \
'--rebuild-rag[Rebuild the RAG to sync document changes]' \
'--delete-rag[Delete RAG(s)]:RAG:->rags' \
'--list-rags[List all RAGs]' \
'--macro[Execute a macro]:MACRO:->macros' \
'--delete-macro[Delete macro(s)]:MACRO:->macros' \
'--list-macros[List all macros]' \
'--language[Temporarily set display language]:LANG:(en zh auto)' \
'--set-language[Set and save default display language]:LANG:(en zh auto)' \
'--completions[Generate shell completion script]:SHELL:(pwsh bash zsh)' \
'--prompt[Use the system prompt]:PROMPT: ' \
'*-f[Include files, directories, or URLs]:FILE:_files' \
'*--file[Include files, directories, or URLs]:FILE:_files' \
'-e[Execute commands in natural language]' \
'--execute[Execute commands in natural language]' \
'-c[Output code only]' \
'--code[Output code only]' \
'-S[Turn off stream mode]' \
'--no-stream[Turn off stream mode]' \
'--dry-run[Display the message without sending it]' \
'--info[Display information]' \
'--serve[Serve the LLM API and WebAPP]' \
'-h[Print help]' \
'--help[Print help]' \
'-V[Print version]' \
'--version[Print version]' \
'*::text -- Input text:' \
    )

    _arguments "${_arguments_options[@]}" $common \
        && ret=0
    case $state in
        models|roles|sessions|agents|rags|macros|providers)
            local -a values expl
            values=( ${(f)"$(_call_program values aichat --list-$state)"} )
            _wanted values expl $state compadd -a values && ret=0
            ;;
    esac
    return ret
}

_aichat_tab_complete() {
    local buf="${LBUFFER}"
    local -a words
    words=(${(z)buf})
    if [[ ${#words[@]} -ge 1 && "${words[1]:t}" == "aichat" ]]; then
        local prev="" query="" replace_len=0
        if [[ "${buf}" == *[[:space:]] ]]; then
            prev="${words[-1]}"
        elif [[ ${#words[@]} -ge 2 ]]; then
            prev="${words[-2]}"
            query="${words[-1]}"
            replace_len=${#query}
        fi
        local kind=""
        case "$prev" in
            -s|--session|--update-session|--delete-session) kind="session" ;;
            -m|--model|--set-default-model|--delete-model) kind="model" ;;
            -r|--role|--update-role|--delete-role) kind="role" ;;
            -a|--agent|--delete-agent-data) kind="agent" ;;
            --update-models|--update-provider|--delete-provider) kind="provider" ;;
            --add-provider) kind="provider-type" ;;
            --rag|--delete-rag) kind="rag" ;;
            --macro|--delete-macro) kind="macro" ;;
            --language|--set-language) kind="language" ;;
        esac
        if [[ -n "$kind" ]]; then
            local picked
            if [[ -n "$query" ]]; then
                picked="$(aichat --pick "$kind" "$query")"
            else
                picked="$(aichat --pick "$kind")"
            fi
            if [[ $? -eq 0 && -n "$picked" ]]; then
                if (( replace_len > 0 )); then
                    LBUFFER="${LBUFFER[1,-$((replace_len + 1))]}"
                fi
                LBUFFER+="${(q)picked} "
            fi
            zle reset-prompt
            return
        fi
    fi
    zle expand-or-complete
}

if [[ -o interactive ]] && whence zle >/dev/null 2>&1; then
    zle -N _aichat_tab_complete
    bindkey '^I' _aichat_tab_complete
fi

(( $+functions[_aichat_commands] )) ||
_aichat_commands() {
    local commands; commands=()
    _describe -t commands 'aichat commands' commands "$@"
}

if [ "$funcstack[1]" = "_aichat" ]; then
    _aichat "$@"
else
    compdef _aichat aichat
fi
