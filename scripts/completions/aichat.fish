# Model options
complete -c aichat -s m -l model -x -a "(aichat --list-models)" -d 'Select a LLM model'
complete -c aichat -l set-default-model -x -a "(aichat --list-models)" -d 'Set and save default chat model'
complete -c aichat -l update-models -x -a "(aichat --list-providers)" -d 'Update live models for provider(s)'
complete -c aichat -l update-all-models -d 'Update live models for all configured providers'
complete -c aichat -l update-model -x -a "(aichat --list-models)" -d 'Update metadata for a configured model'
complete -c aichat -l delete-model -x -a "(aichat --list-models)" -d 'Delete configured model(s)'
complete -c aichat -l sync-models -d 'Sync built-in provider models from remote models.yaml'
complete -c aichat -l list-models -d 'List all available chat models'

# Provider options
complete -c aichat -l add-provider -d 'Add a new API provider and models'
complete -c aichat -l update-provider -x -a "(aichat --list-providers)" -d 'Update an existing provider configuration'
complete -c aichat -l delete-provider -x -a "(aichat --list-providers)" -d 'Delete configured provider(s)'
complete -c aichat -l list-providers -d 'List all configured provider names'

# Session options
complete -c aichat -s s -l session -x -a "(aichat --list-sessions)" -d 'Start or join a session'
complete -c aichat -l temp-session -d 'Start a temporary session'
complete -c aichat -l ts -d 'Alias for --temp-session'
complete -c aichat -l empty-session -d 'Ensure the session is empty'
complete -c aichat -l save-session -d 'Ensure the new conversation is saved to the session'
complete -c aichat -l update-session -x -a "(aichat --list-sessions)" -d 'Update session name or model'
complete -c aichat -l delete-session -x -a "(aichat --list-sessions)" -d 'Delete saved session(s)'
complete -c aichat -l list-sessions -d 'List all sessions'

# Role options
complete -c aichat -s r -l role -x -a "(aichat --list-roles)" -d 'Select a role'
complete -c aichat -l add-role -d 'Create a new role'
complete -c aichat -l update-role -x -a "(aichat --list-roles)" -d 'Update a role name or prompt'
complete -c aichat -l delete-role -x -a "(aichat --list-roles)" -d 'Delete custom role(s)'
complete -c aichat -l list-roles -d 'List all roles'

# Agent options
complete -c aichat -s a -l agent -x -a "(aichat --list-agents)" -d 'Start an agent'
complete -c aichat -l agent-variable -d 'Set agent variables'
complete -c aichat -l update-agent-config -x -a "(aichat --list-agents)" -d 'Update agent config.yaml'
complete -c aichat -l delete-agent-data -x -a "(aichat --list-agents)" -d 'Delete agent data'
complete -c aichat -l list-agents -d 'List all agents'

# RAG options
complete -c aichat -l rag -x -a "(aichat --list-rags)" -d 'Start a RAG'
complete -c aichat -l rebuild-rag -d 'Rebuild the RAG to sync document changes'
complete -c aichat -l delete-rag -x -a "(aichat --list-rags)" -d 'Delete RAG(s)'
complete -c aichat -l list-rags -d 'List all RAGs'

# Macro options
complete -c aichat -l macro -x -a "(aichat --list-macros)" -d 'Execute a macro'
complete -c aichat -l add-macro -d 'Create a new macro'
complete -c aichat -l update-macro -x -a "(aichat --list-macros)" -d 'Update an existing macro'
complete -c aichat -l delete-macro -x -a "(aichat --list-macros)" -d 'Delete macro(s)'
complete -c aichat -l list-macros -d 'List all macros'

function __aichat_dynamic_complete
    set -l tokens (commandline -opc)
    set -l cur (commandline -ct)
    if test (count $tokens) -ge 2
        aichat --complete-list "$cur" $tokens[2..-1] 2>/dev/null
    end
end

# Language & General options
complete -c aichat -l config -x -a "(__aichat_dynamic_complete)" -d 'Interactive config center or help/preset/save-preset/delete-preset/list/get/set/unset'
complete -c aichat -l guide -x -a "quickstart providers config repl workflows all" -d 'Built-in zero-doc quick guide & recommendations'
complete -c aichat -l doctor -d 'Diagnose config.yaml syntax, model connectivity, env overrides & external tools'
complete -c aichat -l language -x -a "en zh auto" -d 'Temporarily set display language'
complete -c aichat -l set-language -x -a "en zh auto" -d 'Set and save default display language'
complete -c aichat -l completions -x -a "pwsh bash zsh fish nu" -d 'Generate shell completion script'
complete -c aichat -l prompt -d 'Use the system prompt'
complete -c aichat -s f -l file -d 'Include files, directories, or URLs' -r -F
complete -c aichat -s e -l execute -d 'Execute commands in natural language'
complete -c aichat -s c -l code -d 'Output code only'
complete -c aichat -s S -l no-stream -d 'Turn off stream mode'
complete -c aichat -l dry-run -d 'Display the message without sending it'
complete -c aichat -l info -d 'Display information'
complete -c aichat -l serve -d 'Serve the LLM API and WebAPP'
complete -c aichat -s h -l help -d 'Print help'
complete -c aichat -s V -l version -d 'Print version'
