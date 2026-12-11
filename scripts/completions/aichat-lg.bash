_aichat_lg() {
    local cur prev words cword i opts cmd
    COMPREPLY=()

    _get_comp_words_by_ref -n : cur prev words cword

    for i in ${words[@]}
    do
        case "${cmd},${i}" in
            ",$1")
                cmd="aichat-lg"
                ;;
            *)
                ;;
        esac
    done

    case "${cmd}" in
        aichat-lg)
            opts="-m -r -s -a -e -c -f -S -h -V --model --set-default-model --update-models --update-all-models --update-model --delete-model --sync-models --list-models --add-provider --update-provider --delete-provider --list-providers --session --temp-session --ts --empty-session --save-session --update-session --delete-session --list-sessions --role --add-role --update-role --delete-role --list-roles --agent --add-agent --agent-variable --update-agent --update-agent-config --delete-agent --delete-agent-data --list-agents --use-tools --tools --add-tool --update-tool --inspect-tool --dump-tools --test-tool --delete-tool --list-tools --rag --add-rag --update-rag --init-rag --rebuild-rag --delete-rag --list-rags --macro --add-macro --update-macro --delete-macro --list-macros --config --guide --doctor --language --set-language --completions --prompt --file --execute --code --json --schema --schema-retries --no-stream --dry-run --info --serve --serve-api-key --help --version"
            if [[ ${cur} == -* || ${cword} -eq 1 ]] ; then
                COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
                return 0
            fi

            if [[ ${cword} -ge 2 ]]; then
                local prev_words=("${words[@]:1:cword-1}")
                local dyn_out
                dyn_out="$("$1" --complete-list "${cur}" "${prev_words[@]}" 2>/dev/null)"
                if [[ -n "${dyn_out}" ]]; then
                    COMPREPLY=( $(compgen -W "${dyn_out}" -- "${cur}") )
                    __ltrim_colon_completions "$cur"
                    return 0
                fi
            fi

            case "${prev}" in
                -m|--model|--set-default-model|--update-model|--delete-model)
                    COMPREPLY=($(compgen -W "$("$1" --list-models)" -- "${cur}"))
                    __ltrim_colon_completions "$cur"
                    return 0
                    ;;
                --prompt)
                    COMPREPLY=($(compgen -f "${cur}"))
                    return 0
                    ;;
                -r|--role|--update-role|--delete-role)
                    COMPREPLY=($(compgen -W "$("$1" --list-roles)" -- "${cur}"))
                    __ltrim_colon_completions "$cur"
                    return 0
                    ;;
                -s|--session|--update-session|--delete-session)
                    COMPREPLY=($(compgen -W "$("$1" --list-sessions)" -- "${cur}"))
                    __ltrim_colon_completions "$cur"
                    return 0
                    ;;
                -a|--agent|--update-agent|--update-agent-config|--delete-agent|--delete-agent-data)
                    COMPREPLY=($(compgen -W "$("$1" --list-agents)" -- "${cur}"))
                    __ltrim_colon_completions "$cur"
                    return 0
                    ;;
                --use-tools|--tools|--update-tool|--inspect-tool|--test-tool|--delete-tool)
                    COMPREPLY=($(compgen -W "$("$1" --list-tools)" -- "${cur}"))
                    __ltrim_colon_completions "$cur"
                    return 0
                    ;;
                --rag|--update-rag|--delete-rag)
                    COMPREPLY=($(compgen -W "$("$1" --list-rags)" -- "${cur}"))
                    __ltrim_colon_completions "$cur"
                    return 0
                    ;;
                --macro|--update-macro|--delete-macro)
                    COMPREPLY=($(compgen -W "$("$1" --list-macros)" -- "${cur}"))
                    __ltrim_colon_completions "$cur"
                    return 0
                    ;;
                --update-models|--update-provider|--delete-provider)
                    COMPREPLY=($(compgen -W "$("$1" --list-providers)" -- "${cur}"))
                    __ltrim_colon_completions "$cur"
                    return 0
                    ;;
                --config)
                    COMPREPLY=($(compgen -W "help preset save-preset delete-preset list get set unset" -- "${cur}"))
                    return 0
                    ;;
                --guide)
                    COMPREPLY=($(compgen -W "quickstart providers config repl rag agent macro tools workflows all" -- "${cur}"))
                    return 0
                    ;;
                --language|--set-language)
                    COMPREPLY=($(compgen -W "en zh auto" -- "${cur}"))
                    return 0
                    ;;
                --completions)
                    COMPREPLY=($(compgen -W "pwsh bash zsh fish nu" -- "${cur}"))
                    return 0
                    ;;
                -f|--file)
                    local oldifs
                    if [[ -v IFS ]]; then
                        oldifs="$IFS"
                    fi
                    IFS=$'\n'
                    COMPREPLY=($(compgen -f "${cur}"))
                    if [[ -v oldifs ]]; then
                        IFS="$oldifs"
                    fi
                    if [[ "${BASH_VERSINFO[0]}" -ge 4 ]]; then
                        compopt -o filenames
                    fi
                    return 0
                    ;;
                *)
                    COMPREPLY=()
                    ;;
            esac
            COMPREPLY=( $(compgen -W "${opts}" -- "${cur}") )
            return 0
            ;;
    esac
}

if [[ "${BASH_VERSINFO[0]}" -eq 4 && "${BASH_VERSINFO[1]}" -ge 4 || "${BASH_VERSINFO[0]}" -gt 4 ]]; then
    complete -F _aichat_lg -o nosort -o bashdefault -o default aichat-lg
else
    complete -F _aichat_lg -o bashdefault -o default aichat-lg
fi
