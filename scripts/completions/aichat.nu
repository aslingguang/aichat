module completions {

  def "nu-complete aichat completions" [] {
    [ "pwsh" "bash" "zsh" "fish" "nu" ]
  }

  def "nu-complete aichat language" [] {
    [ "en" "zh" "auto" ]
  }

  def "nu-complete aichat config" [] {
    [ "help" "preset" "save-preset" "delete-preset" "list" "get" "set" "unset" ]
  }

  def "nu-complete aichat guide" [] {
    [ "quickstart" "providers" "config" "repl" "workflows" "all" ]
  }

  def "nu-complete aichat model" [] {
    ^aichat --list-models
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat provider" [] {
    ^aichat --list-providers
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat role" [] {
    ^aichat --list-roles
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat session" [] {
    ^aichat --list-sessions
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat agent" [] {
    ^aichat --list-agents
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat rag" [] {
    ^aichat --list-rags
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat macro" [] {
    ^aichat --list-macros
    | lines
    | parse "{value}"
  }

  export extern aichat [
    # Model options
    --model(-m): string@"nu-complete aichat model"            # Select a LLM model
    --set-default-model: string@"nu-complete aichat model"    # Set and save default chat model
    --update-models: string@"nu-complete aichat provider"     # Update live models for provider(s)
    --update-all-models                                       # Update live models for all providers
    --update-model: string@"nu-complete aichat model"         # Update metadata for a configured model
    --delete-model: string@"nu-complete aichat model"         # Delete configured model(s)
    --sync-models                                             # Sync built-in provider models
    --list-models                                             # List all available chat models
    # Provider options
    --add-provider: string                                    # Add a new API provider and models
    --update-provider: string@"nu-complete aichat provider"   # Update an existing provider
    --delete-provider: string@"nu-complete aichat provider"   # Delete configured provider(s)
    --list-providers                                          # List all configured providers
    # Session options
    --session(-s): string@"nu-complete aichat session"        # Start or join a session
    --temp-session                                            # Start a temporary session
    --ts                                                      # Alias for --temp-session
    --empty-session                                           # Ensure the session is empty
    --save-session                                            # Ensure the new conversation is saved
    --update-session: string@"nu-complete aichat session"     # Update session name or model
    --delete-session: string@"nu-complete aichat session"     # Delete saved session(s)
    --list-sessions                                           # List all sessions
    # Role options
    --role(-r): string@"nu-complete aichat role"              # Select a role
    --add-role                                                # Create a new role
    --update-role: string@"nu-complete aichat role"           # Update a role name or prompt
    --delete-role: string@"nu-complete aichat role"           # Delete custom role(s)
    --list-roles                                              # List all roles
    # Agent options
    --agent(-a): string@"nu-complete aichat agent"            # Start an agent
    --agent-variable                                          # Set agent variables
    --update-agent-config: string@"nu-complete aichat agent"  # Update agent config.yaml
    --delete-agent-data: string@"nu-complete aichat agent"    # Delete agent data
    --list-agents                                             # List all agents
    # RAG options
    --rag: string@"nu-complete aichat rag"                    # Start a RAG
    --rebuild-rag                                             # Rebuild the RAG to sync document changes
    --delete-rag: string@"nu-complete aichat rag"             # Delete RAG(s)
    --list-rags                                               # List all RAGs
    # Macro options
    --macro: string@"nu-complete aichat macro"                # Execute a macro
    --add-macro: string                                       # Create a new macro
    --update-macro: string@"nu-complete aichat macro"         # Update an existing macro
    --delete-macro: string@"nu-complete aichat macro"         # Delete macro(s)
    --list-macros                                             # List all macros
    # Language & General options
    --config: string@"nu-complete aichat config"              # Interactive config center or help/preset/save-preset/delete-preset/list/get/set/unset
    --guide: string@"nu-complete aichat guide"                # Built-in zero-doc quick guide & recommendations
    --doctor                                                  # Diagnose config.yaml syntax, model connectivity, env overrides & external tools
    --language: string@"nu-complete aichat language"          # Temporarily set display language
    --set-language: string@"nu-complete aichat language"      # Set and save default display language
    --completions: string@"nu-complete aichat completions"    # Generate shell completion script
    --prompt: string                                          # Use the system prompt
    --file(-f): string                                        # Include files, directories, or URLs
    --execute(-e)                                             # Execute commands in natural language
    --code(-c)                                                # Output code only
    --no-stream(-S)                                           # Turn off stream mode
    --dry-run                                                 # Display the message without sending it
    --info                                                    # Display information
    --serve: string                                           # Serve the LLM API and WebAPP
    ...text: string                                           # Input text
    --help(-h)                                                # Print help
    --version(-V)                                             # Print version
  ]

}

export use completions *
