function __aichat_lg_dynamic_complete
    set -l tokens (commandline -opc)
    set -l cur (commandline -ct)
    if test (count $tokens) -ge 2
        aichat-lg --complete-list "cur:$cur" $tokens[2..-1] 2>/dev/null
    end
end

# Model options
complete -c aichat-lg -s m -l model -x -a "(aichat-lg --list-models)" -d 'Select a LLM model'
complete -c aichat-lg -l set-default-model -x -a "(aichat-lg --list-models)" -d 'Set and save default chat model'
complete -c aichat-lg -l update-models -x -a "(aichat-lg --list-providers)" -d 'Update live models for provider(s)'
complete -c aichat-lg -l update-all-models -d 'Update live models for all configured providers'
complete -c aichat-lg -l update-model -x -a "(aichat-lg --list-models)" -d 'Update metadata for a configured model'
complete -c aichat-lg -l delete-model -x -a "(aichat-lg --list-models)" -d 'Delete configured model(s)'
complete -c aichat-lg -l sync-models -d 'Sync built-in provider models from remote models.yaml'
complete -c aichat-lg -l list-models -d 'List all available chat models'

# Provider options
complete -c aichat-lg -l add-provider -d 'Add a new API provider and models'
complete -c aichat-lg -l update-provider -x -a "(aichat-lg --list-providers)" -d 'Update an existing provider configuration'
complete -c aichat-lg -l delete-provider -x -a "(aichat-lg --list-providers)" -d 'Delete configured provider(s)'
complete -c aichat-lg -l list-providers -d 'List all configured provider names'

# Session options
complete -c aichat-lg -s s -l session -x -a "(aichat-lg --list-sessions)" -d 'Start or join a session'
complete -c aichat-lg -l temp-session -d 'Start a temporary session'
complete -c aichat-lg -l ts -d 'Alias for --temp-session'
complete -c aichat-lg -l empty-session -d 'Ensure the session is empty'
complete -c aichat-lg -l save-session -d 'Ensure the new conversation is saved to the session'
complete -c aichat-lg -l update-session -x -a "(aichat-lg --list-sessions)" -d 'Update session name or model'
complete -c aichat-lg -l delete-session -x -a "(aichat-lg --list-sessions)" -d 'Delete saved session(s)'
complete -c aichat-lg -l list-sessions -d 'List all sessions'

# Role options
complete -c aichat-lg -s r -l role -x -a "(aichat-lg --list-roles)" -d 'Select a role'
complete -c aichat-lg -l add-role -d 'Create a new role'
complete -c aichat-lg -l update-role -x -a "(aichat-lg --list-roles)" -d 'Update a role name or prompt'
complete -c aichat-lg -l delete-role -x -a "(aichat-lg --list-roles)" -d 'Delete custom role(s)'
complete -c aichat-lg -l list-roles -d 'List all roles'

# Agent options
complete -c aichat-lg -s a -l agent -x -a "(aichat-lg --list-agents)" -d 'Start an agent'
complete -c aichat-lg -l add-agent -d 'Create a new agent via interactive wizard'
complete -c aichat-lg -l agent-variable -x -a "(__aichat_lg_dynamic_complete)" -d 'Set agent variables'
complete -c aichat-lg -l update-agent -x -a "(aichat-lg --list-agents)" -d 'Update agent definition or config.yaml'
complete -c aichat-lg -l update-agent-config -x -a "(aichat-lg --list-agents)" -d 'Update agent config.yaml'
complete -c aichat-lg -l delete-agent -x -a "(aichat-lg --list-agents)" -d 'Delete agent definition(s)'
complete -c aichat-lg -l delete-agent-data -x -a "(__aichat_lg_dynamic_complete)" -d 'Delete agent data'
complete -c aichat-lg -l list-agents -d 'List all agents'

# Tool options
complete -c aichat-lg -l use-tools -x -a "(__aichat_lg_dynamic_complete)" -d 'Enable tool(s) or aliases for this run'
complete -c aichat-lg -l tools -x -a "(__aichat_lg_dynamic_complete)" -d 'Alias for --use-tools'
complete -c aichat-lg -l add-tool -d 'Bind existing CLI (declarative JSON) or create `@tool` script'
complete -c aichat-lg -l update-tool -x -a "(aichat-lg --list-tools)" -d 'Edit tool script, declarative CLI config, or JSON'
complete -c aichat-lg -l inspect-tool -x -a "(aichat-lg --list-tools)" -d 'Inspect tool source and parsed LLM JSON Schema'
complete -c aichat-lg -l dump-tools -d 'Print final merged LLM tool declarations JSON array'
complete -c aichat-lg -l test-tool -x -a "(aichat-lg --list-tools)" -d 'Test a tool locally (0 tokens)'
complete -c aichat-lg -l delete-tool -x -a "(aichat-lg --list-tools)" -d 'Delete declared tool(s)'
complete -c aichat-lg -l list-tools -d 'List all declared tools'

# RAG options
complete -c aichat-lg -l rag -x -a "(aichat-lg --list-rags)" -d 'Start a RAG'
complete -c aichat-lg -l add-rag -d 'Create a new RAG knowledge base via interactive wizard'
complete -c aichat-lg -l update-rag -x -a "(aichat-lg --list-rags)" -d 'Update a RAG knowledge base (docs, reranker, top_k, rebuild)'
complete -c aichat-lg -l init-rag -d 'Non-interactively initialize a RAG index from --file paths'
complete -c aichat-lg -l rebuild-rag -d 'Rebuild the RAG to sync document changes'
complete -c aichat-lg -l delete-rag -x -a "(aichat-lg --list-rags)" -d 'Delete RAG(s)'
complete -c aichat-lg -l list-rags -d 'List all RAGs'

# Macro options
complete -c aichat-lg -l macro -x -a "(aichat-lg --list-macros)" -d 'Execute a macro'
complete -c aichat-lg -l add-macro -d 'Create a new macro'
complete -c aichat-lg -l update-macro -x -a "(aichat-lg --list-macros)" -d 'Update an existing macro'
complete -c aichat-lg -l delete-macro -x -a "(aichat-lg --list-macros)" -d 'Delete macro(s)'
complete -c aichat-lg -l list-macros -d 'List all macros'

# Language & General options
complete -c aichat-lg -l config -x -a "(__aichat_lg_dynamic_complete)" -d 'Interactive config center or help/preset/save-preset/delete-preset/list/get/set/unset'
complete -c aichat-lg -l guide -x -a "quickstart providers config repl rag agent macro tools workflows all" -d 'Built-in zero-doc quick guide & recommendations'
complete -c aichat-lg -l doctor -d 'Diagnose config.yaml syntax, model connectivity, env overrides & external tools'
complete -c aichat-lg -l language -x -a "en zh auto" -d 'Temporarily set display language'
complete -c aichat-lg -l set-language -x -a "en zh auto" -d 'Set and save default display language'
complete -c aichat-lg -l completions -x -a "pwsh bash zsh fish nu" -d 'Generate shell completion script'
complete -c aichat-lg -l prompt -d 'Use the system prompt'
complete -c aichat-lg -s f -l file -d 'Include files, directories, or URLs' -r -F
complete -c aichat-lg -s e -l execute -d 'Execute commands in natural language'
complete -c aichat-lg -s c -l code -d 'Output code only'
complete -c aichat-lg -l json -d 'Require valid JSON output (object or array)'
complete -c aichat-lg -l schema -d 'Require JSON matching a JSON Schema file, inline JSON, or shorthand'
complete -c aichat-lg -l schema-retries -d 'Max self-correction retries for --json / --schema'
complete -c aichat-lg -s S -l no-stream -d 'Turn off stream mode'
complete -c aichat-lg -l dry-run -d 'Display the message without sending it'
complete -c aichat-lg -l info -d 'Display information'
complete -c aichat-lg -l serve -d 'Serve the LLM API and WebAPP'
complete -c aichat-lg -l serve-api-key -d 'Bearer API key required for --serve /v1/* endpoints'
complete -c aichat-lg -s h -l help -d 'Print help'
complete -c aichat-lg -s V -l version -d 'Print version'
