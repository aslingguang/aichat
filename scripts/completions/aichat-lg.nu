module completions {

  def "nu-complete aichat-lg completions" [] {
    [ "pwsh" "bash" "zsh" "fish" "nu" ]
  }

  def "nu-complete aichat-lg language" [] {
    [ "en" "zh" "auto" ]
  }

  def "nu-complete aichat-lg config" [] {
    [ "help" "preset" "save-preset" "delete-preset" "list" "get" "set" "unset" ]
  }

  def "nu-complete aichat-lg guide" [] {
    [ "quickstart" "providers" "config" "repl" "rag" "agent" "macro" "tools" "workflows" "all" ]
  }

  def "nu-complete aichat-lg model" [] {
    ^aichat-lg --list-models
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat-lg provider" [] {
    ^aichat-lg --list-providers
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat-lg role" [] {
    ^aichat-lg --list-roles
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat-lg session" [] {
    ^aichat-lg --list-sessions
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat-lg agent" [] {
    ^aichat-lg --list-agents
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat-lg tool" [] {
    ^aichat-lg --list-tools
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat-lg use-tools" [] {
    ^aichat-lg --complete-list "cur:" "--use-tools"
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat-lg rag" [] {
    ^aichat-lg --list-rags
    | lines
    | parse "{value}"
  }

  def "nu-complete aichat-lg macro" [] {
    ^aichat-lg --list-macros
    | lines
    | parse "{value}"
  }

  export extern aichat-lg [
    # Model options
    --model(-m): string@"nu-complete aichat-lg model"            # Select a LLM model
    --set-default-model: string@"nu-complete aichat-lg model"    # Set and save default chat model
    --update-models: string@"nu-complete aichat-lg provider"     # Update live models for provider(s)
    --update-all-models                                          # Update live models for all providers
    --update-model: string@"nu-complete aichat-lg model"         # Update metadata for a configured model
    --delete-model: string@"nu-complete aichat-lg model"         # Delete configured model(s)
    --sync-models                                                # Sync built-in provider models
    --list-models                                                # List all available chat models
    # Provider options
    --add-provider: string                                       # Add a new API provider and models
    --update-provider: string@"nu-complete aichat-lg provider"   # Update an existing provider
    --delete-provider: string@"nu-complete aichat-lg provider"   # Delete configured provider(s)
    --list-providers                                             # List all configured providers
    # Session options
    --session(-s): string@"nu-complete aichat-lg session"        # Start or join a session
    --temp-session                                               # Start a temporary session
    --ts                                                         # Alias for --temp-session
    --empty-session                                              # Ensure the session is empty
    --save-session                                               # Ensure the new conversation is saved
    --update-session: string@"nu-complete aichat-lg session"     # Update session name or model
    --delete-session: string@"nu-complete aichat-lg session"     # Delete saved session(s)
    --list-sessions                                              # List all sessions
    # Role options
    --role(-r): string@"nu-complete aichat-lg role"              # Select a role
    --add-role                                                   # Create a new role
    --update-role: string@"nu-complete aichat-lg role"           # Update a role name or prompt
    --delete-role: string@"nu-complete aichat-lg role"           # Delete custom role(s)
    --list-roles                                                 # List all roles
    # Agent options
    --agent(-a): string@"nu-complete aichat-lg agent"            # Start an agent
    --add-agent: string                                          # Create a new agent via interactive wizard
    --agent-variable                                             # Set agent variables
    --update-agent: string@"nu-complete aichat-lg agent"         # Update agent definition or config.yaml
    --update-agent-config: string@"nu-complete aichat-lg agent"  # Update agent config.yaml
    --delete-agent: string@"nu-complete aichat-lg agent"         # Delete agent definition(s)
    --delete-agent-data: string@"nu-complete aichat-lg agent"    # Delete agent data
    --list-agents                                                # List all agents
    # Tool options
    --use-tools: string@"nu-complete aichat-lg use-tools"        # Enable tool(s) or aliases for this run
    --tools: string@"nu-complete aichat-lg use-tools"            # Alias for --use-tools
    --add-tool: string                                           # Bind existing CLI (declarative JSON) or create `@tool` script
    --update-tool: string@"nu-complete aichat-lg tool"           # Edit tool script, declarative CLI config, or JSON
    --inspect-tool: string@"nu-complete aichat-lg tool"          # Inspect tool source and parsed LLM JSON Schema
    --dump-tools                                                 # Print final merged LLM tool declarations JSON array
    --test-tool: string@"nu-complete aichat-lg tool"             # Test a tool locally
    --delete-tool: string@"nu-complete aichat-lg tool"           # Delete declared tool(s)
    --list-tools                                                 # List all declared tools
    # RAG options
    --rag: string@"nu-complete aichat-lg rag"                    # Start a RAG
    --add-rag: string                                            # Create a new RAG knowledge base via interactive wizard
    --update-rag: string@"nu-complete aichat-lg rag"             # Update a RAG knowledge base (docs, reranker, top_k, rebuild)
    --init-rag                                                   # Non-interactively initialize a RAG index from --file paths
    --rebuild-rag                                                # Rebuild the RAG to sync document changes
    --delete-rag: string@"nu-complete aichat-lg rag"             # Delete RAG(s)
    --list-rags                                                  # List all RAGs
    # Macro options
    --macro: string@"nu-complete aichat-lg macro"                # Execute a macro
    --add-macro: string                                          # Create a new macro
    --update-macro: string@"nu-complete aichat-lg macro"         # Update an existing macro
    --delete-macro: string@"nu-complete aichat-lg macro"         # Delete macro(s)
    --list-macros                                                # List all macros
    # Language & General options
    --config: string@"nu-complete aichat-lg config"              # Interactive config center or help/preset/save-preset/delete-preset/list/get/set/unset
    --guide: string@"nu-complete aichat-lg guide"                # Built-in zero-doc quick guide & recommendations
    --doctor                                                     # Diagnose config.yaml syntax, model connectivity, env overrides & external tools
    --language: string@"nu-complete aichat-lg language"          # Temporarily set display language
    --set-language: string@"nu-complete aichat-lg language"      # Set and save default display language
    --completions: string@"nu-complete aichat-lg completions"    # Generate shell completion script
    --prompt: string                                             # Use the system prompt
    --file(-f): string                                           # Include files, directories, or URLs
    --execute(-e)                                                # Execute commands in natural language
    --code(-c)                                                   # Output code only
    --json                                                       # Require valid JSON output (object or array)
    --schema: string                                             # Require JSON matching a JSON Schema file, inline JSON, or shorthand
    --schema-retries: int                                        # Max self-correction retries for --json / --schema
    --no-stream(-S)                                              # Turn off stream mode
    --dry-run                                                    # Display the message without sending it
    --info                                                       # Display information
    --serve: string                                              # Serve the LLM API and WebAPP
    --serve-api-key: string                                      # Bearer API key required for --serve /v1/* endpoints
    ...text: string                                              # Input text
    --help(-h)                                                   # Print help
    --version(-V)                                                # Print version
  ]

}

export use completions *
