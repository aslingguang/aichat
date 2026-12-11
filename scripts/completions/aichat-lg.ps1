using namespace System.Management.Automation
using namespace System.Management.Automation.Language

function Invoke-AichatLgUtf8 {
    param(
        [string]$Exe = 'aichat-lg',
        [string[]]$Arguments,
        [switch]$QuietStderr
    )
    $prevOut = [Console]::OutputEncoding
    $prevIn = [Console]::InputEncoding
    try {
        $utf8 = [System.Text.UTF8Encoding]::new($false)
        [Console]::OutputEncoding = $utf8
        [Console]::InputEncoding = $utf8
        if ($QuietStderr) {
            & $Exe @Arguments 2>$null
        } else {
            & $Exe @Arguments
        }
    } finally {
        [Console]::OutputEncoding = $prevOut
        [Console]::InputEncoding = $prevIn
    }
}

Register-ArgumentCompleter -Native -CommandName @('aichat-lg', 'aichat-lg.exe', 'ai') -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)

    $commandElements = $commandAst.CommandElements
    $command = @(
        'aichat-lg'
        for ($i = 1; $i -lt $commandElements.Count; $i++) {
            $element = $commandElements[$i]
            if ($element -isnot [StringConstantExpressionAst] -or
                $element.StringConstantType -ne [StringConstantType]::BareWord -or
                $element.Value.StartsWith('-') -or
                $element.Value -eq $wordToComplete) {
                break
            }
            $element.Value
        }
    ) -join ';'

    $completions = @(switch ($command) {
        'aichat-lg' {
            # Model options
            [CompletionResult]::new('-m', '-m', [CompletionResultType]::ParameterName, 'Select a LLM model (interactive if omitted)')
            [CompletionResult]::new('--model', '--model', [CompletionResultType]::ParameterName, 'Select a LLM model (interactive if omitted)')
            [CompletionResult]::new('--set-default-model', '--set-default-model', [CompletionResultType]::ParameterName, 'Set and save default chat model')
            [CompletionResult]::new('--update-models', '--update-models', [CompletionResultType]::ParameterName, 'Update live models for selected provider(s)')
            [CompletionResult]::new('--update-all-models', '--update-all-models', [CompletionResultType]::ParameterName, 'Update live models for all providers')
            [CompletionResult]::new('--update-model', '--update-model', [CompletionResultType]::ParameterName, 'Update metadata for a configured model')
            [CompletionResult]::new('--delete-model', '--delete-model', [CompletionResultType]::ParameterName, 'Delete configured model(s)')
            [CompletionResult]::new('--sync-models', '--sync-models', [CompletionResultType]::ParameterName, 'Sync built-in provider models from remote models.yaml')
            [CompletionResult]::new('--list-models', '--list-models', [CompletionResultType]::ParameterName, 'List all available chat models')
            # Provider options
            [CompletionResult]::new('--add-provider', '--add-provider', [CompletionResultType]::ParameterName, 'Add a new API provider and models')
            [CompletionResult]::new('--update-provider', '--update-provider', [CompletionResultType]::ParameterName, 'Update an existing provider configuration')
            [CompletionResult]::new('--delete-provider', '--delete-provider', [CompletionResultType]::ParameterName, 'Delete configured provider(s)')
            [CompletionResult]::new('--list-providers', '--list-providers', [CompletionResultType]::ParameterName, 'List all configured providers')
            # Session options
            [CompletionResult]::new('-s', '-s', [CompletionResultType]::ParameterName, 'Start or join a session (interactive if omitted)')
            [CompletionResult]::new('--session', '--session', [CompletionResultType]::ParameterName, 'Start or join a session (interactive if omitted)')
            [CompletionResult]::new('--temp-session', '--temp-session', [CompletionResultType]::ParameterName, 'Start a temporary session')
            [CompletionResult]::new('--ts', '--ts', [CompletionResultType]::ParameterName, 'Alias for --temp-session')
            [CompletionResult]::new('--empty-session', '--empty-session', [CompletionResultType]::ParameterName, 'Ensure the session is empty')
            [CompletionResult]::new('--save-session', '--save-session', [CompletionResultType]::ParameterName, 'Save new conversation to the session')
            [CompletionResult]::new('--update-session', '--update-session', [CompletionResultType]::ParameterName, 'Update session name or model')
            [CompletionResult]::new('--delete-session', '--delete-session', [CompletionResultType]::ParameterName, 'Delete saved session(s)')
            [CompletionResult]::new('--list-sessions', '--list-sessions', [CompletionResultType]::ParameterName, 'List all sessions')
            # Role options
            [CompletionResult]::new('-r', '-r', [CompletionResultType]::ParameterName, 'Select a role (interactive if omitted)')
            [CompletionResult]::new('--role', '--role', [CompletionResultType]::ParameterName, 'Select a role (interactive if omitted)')
            [CompletionResult]::new('--add-role', '--add-role', [CompletionResultType]::ParameterName, 'Create a new role: --add-role <ROLE> <TEXT>')
            [CompletionResult]::new('--update-role', '--update-role', [CompletionResultType]::ParameterName, 'Update a role name or prompt')
            [CompletionResult]::new('--delete-role', '--delete-role', [CompletionResultType]::ParameterName, 'Delete custom role(s)')
            [CompletionResult]::new('--list-roles', '--list-roles', [CompletionResultType]::ParameterName, 'List all roles')
            # Agent / RAG / Macro options
            [CompletionResult]::new('-a', '-a', [CompletionResultType]::ParameterName, 'Start an agent (interactive if omitted)')
            [CompletionResult]::new('--agent', '--agent', [CompletionResultType]::ParameterName, 'Start an agent (interactive if omitted)')
            [CompletionResult]::new('--add-agent', '--add-agent', [CompletionResultType]::ParameterName, 'Create a new agent via interactive wizard')
            [CompletionResult]::new('--agent-variable', '--agent-variable', [CompletionResultType]::ParameterName, 'Set agent variables')
            [CompletionResult]::new('--update-agent', '--update-agent', [CompletionResultType]::ParameterName, 'Update agent definition (index.yaml) or config.yaml')
            [CompletionResult]::new('--update-agent-config', '--update-agent-config', [CompletionResultType]::ParameterName, 'Update agent config.yaml')
            [CompletionResult]::new('--delete-agent', '--delete-agent', [CompletionResultType]::ParameterName, 'Delete agent definition(s)')
            [CompletionResult]::new('--delete-agent-data', '--delete-agent-data', [CompletionResultType]::ParameterName, 'Delete agent runtime data')
            [CompletionResult]::new('--list-agents', '--list-agents', [CompletionResultType]::ParameterName, 'List all agents')
            # Tool options
            [CompletionResult]::new('--use-tools', '--use-tools', [CompletionResultType]::ParameterName, 'Enable tool(s) or aliases for this run')
            [CompletionResult]::new('--tools', '--tools', [CompletionResultType]::ParameterName, 'Alias for --use-tools')
            [CompletionResult]::new('--add-tool', '--add-tool', [CompletionResultType]::ParameterName, 'Bind existing CLI (declarative JSON) or create @tool script')
            [CompletionResult]::new('--update-tool', '--update-tool', [CompletionResultType]::ParameterName, 'Edit tool script, declarative CLI config, or JSON')
            [CompletionResult]::new('--inspect-tool', '--inspect-tool', [CompletionResultType]::ParameterName, 'Inspect tool source and parsed LLM JSON Schema')
            [CompletionResult]::new('--dump-tools', '--dump-tools', [CompletionResultType]::ParameterName, 'Print final merged LLM tool declarations JSON array')
            [CompletionResult]::new('--test-tool', '--test-tool', [CompletionResultType]::ParameterName, 'Test a tool locally (0 tokens)')
            [CompletionResult]::new('--delete-tool', '--delete-tool', [CompletionResultType]::ParameterName, 'Delete declared tool(s)')
            [CompletionResult]::new('--list-tools', '--list-tools', [CompletionResultType]::ParameterName, 'List all declared tools')
            [CompletionResult]::new('--rag', '--rag', [CompletionResultType]::ParameterName, 'Start a RAG (interactive if omitted)')
            [CompletionResult]::new('--add-rag', '--add-rag', [CompletionResultType]::ParameterName, 'Create a new RAG knowledge base via interactive wizard')
            [CompletionResult]::new('--update-rag', '--update-rag', [CompletionResultType]::ParameterName, 'Update a RAG knowledge base (docs, reranker, top_k, rebuild)')
            [CompletionResult]::new('--init-rag', '--init-rag', [CompletionResultType]::ParameterName, 'Non-interactively initialize a RAG index from --file paths')
            [CompletionResult]::new('--rebuild-rag', '--rebuild-rag', [CompletionResultType]::ParameterName, 'Rebuild the RAG index')
            [CompletionResult]::new('--delete-rag', '--delete-rag', [CompletionResultType]::ParameterName, 'Delete RAG(s)')
            [CompletionResult]::new('--list-rags', '--list-rags', [CompletionResultType]::ParameterName, 'List all RAGs')
            [CompletionResult]::new('--macro', '--macro', [CompletionResultType]::ParameterName, 'Execute a macro (interactive if omitted)')
            [CompletionResult]::new('--add-macro', '--add-macro', [CompletionResultType]::ParameterName, 'Create a new macro')
            [CompletionResult]::new('--update-macro', '--update-macro', [CompletionResultType]::ParameterName, 'Update an existing macro')
            [CompletionResult]::new('--delete-macro', '--delete-macro', [CompletionResultType]::ParameterName, 'Delete macro(s)')
            [CompletionResult]::new('--list-macros', '--list-macros', [CompletionResultType]::ParameterName, 'List all macros')
            # Language & General options
            [CompletionResult]::new('--config', '--config', [CompletionResultType]::ParameterName, 'Interactive config center or help/preset/save-preset/delete-preset/list/get/set/unset')
            [CompletionResult]::new('--guide', '--guide', [CompletionResultType]::ParameterName, 'Built-in zero-doc quick guide & recommendations')
            [CompletionResult]::new('--doctor', '--doctor', [CompletionResultType]::ParameterName, 'Diagnose config.yaml syntax, model connectivity, env overrides & external tools')
            [CompletionResult]::new('--language', '--language', [CompletionResultType]::ParameterName, 'Temporarily set display language (en, zh, auto)')
            [CompletionResult]::new('--set-language', '--set-language', [CompletionResultType]::ParameterName, 'Set and save default display language')
            [CompletionResult]::new('--completions', '--completions', [CompletionResultType]::ParameterName, 'Generate shell completion script')
            [CompletionResult]::new('--prompt', '--prompt', [CompletionResultType]::ParameterName, 'Use a temporary system prompt')
            [CompletionResult]::new('-f', '-f', [CompletionResultType]::ParameterName, 'Include files, directories, or URLs')
            [CompletionResult]::new('--file', '--file', [CompletionResultType]::ParameterName, 'Include files, directories, or URLs')
            [CompletionResult]::new('-e', '-e', [CompletionResultType]::ParameterName, 'Execute commands in natural language')
            [CompletionResult]::new('--execute', '--execute', [CompletionResultType]::ParameterName, 'Execute commands in natural language')
            [CompletionResult]::new('-c', '-c', [CompletionResultType]::ParameterName, 'Output code only')
            [CompletionResult]::new('--code', '--code', [CompletionResultType]::ParameterName, 'Output code only')
            [CompletionResult]::new('--json', '--json', [CompletionResultType]::ParameterName, 'Require valid JSON output (object or array)')
            [CompletionResult]::new('--schema', '--schema', [CompletionResultType]::ParameterName, 'Require JSON matching a JSON Schema file, inline JSON, or shorthand')
            [CompletionResult]::new('--schema-retries', '--schema-retries', [CompletionResultType]::ParameterName, 'Max self-correction retries for --json / --schema')
            [CompletionResult]::new('-S', '-S', [CompletionResultType]::ParameterName, 'Turn off stream mode')
            [CompletionResult]::new('--no-stream', '--no-stream', [CompletionResultType]::ParameterName, 'Turn off stream mode')
            [CompletionResult]::new('--dry-run', '--dry-run', [CompletionResultType]::ParameterName, 'Display the message without sending it')
            [CompletionResult]::new('--info', '--info', [CompletionResultType]::ParameterName, 'Display information')
            [CompletionResult]::new('--serve', '--serve', [CompletionResultType]::ParameterName, 'Serve the LLM API and WebAPP')
            [CompletionResult]::new('--serve-api-key', '--serve-api-key', [CompletionResultType]::ParameterName, 'Bearer API key required for --serve /v1/* endpoints')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('-V', '-V', [CompletionResultType]::ParameterName, 'Print version')
            [CompletionResult]::new('--version', '--version', [CompletionResultType]::ParameterName, 'Print version')
            break
        }
    })

    if ($commandElements.Count -gt 1 -and -not $wordToComplete.StartsWith('-')) {
        $exe = if ($commandElements.Count -gt 0) { $commandElements[0].Extent.Text.Trim('"', "'") } else { 'aichat-lg' }
        if ($exe -ieq 'ai') { $exe = 'aichat-lg' }
        $prevWords = @()
        $limit = if ($wordToComplete -eq "") { $commandElements.Count } else { $commandElements.Count - 1 }
        for ($i = 1; $i -lt $limit; $i++) {
            $prevWords += $commandElements[$i].Extent.Text.Trim('"', "'")
        }
        if ($prevWords.Count -gt 0) {
            $cacheKey = "$wordToComplete|$($prevWords -join '|')"
            $raw = $null
            if ($script:AichatLgCompCacheKey -eq $cacheKey -and
                $script:AichatLgCompCacheAt -and
                (([DateTime]::UtcNow - $script:AichatLgCompCacheAt).TotalMilliseconds -lt 1500)) {
                $raw = $script:AichatLgCompCacheRaw
                $script:AichatLgCompCacheKey = $null
                $script:AichatLgCompCacheRaw = $null
            } else {
                $raw = Invoke-AichatLgUtf8 -Exe $exe -Arguments (@('--complete', '@list', "cur:$wordToComplete") + $prevWords) -QuietStderr
            }
            $lines = @($raw -split '\r?\n' | Where-Object { $_ -ne '' })
            if ($lines.Count -gt 0 -and $lines[0] -eq 'list') {
                $completions = @(
                    for ($j = 1; $j -lt $lines.Count; $j++) {
                        $parts = $lines[$j] -split "`t", 2
                        $val = $parts[0]
                        $desc = if ($parts.Count -gt 1 -and $parts[1] -ne '') { $parts[1] } else { $val }
                        [CompletionResult]::new($val, $val, [CompletionResultType]::ParameterValue, $desc)
                    }
                )
            } elseif ($lines.Count -gt 0 -and ($lines[0] -eq 'files' -or $lines[0] -eq 'empty')) {
                $completions = @()
            }
        }
    }

    $completions.Where{ $_.CompletionText -like "$wordToComplete*" } |
        Sort-Object -Property ListItemText
}

if (Get-Command Set-PSReadLineKeyHandler -ErrorAction SilentlyContinue) {
    Set-PSReadLineKeyHandler -Key Tab -ScriptBlock {
        $line = $null
        $cursor = $null
        [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)

        $prefix = $line.Substring(0, $cursor)
        $tokens = $null
        $errors = $null
        $null = [Parser]::ParseInput($prefix, [ref]$tokens, [ref]$errors)
        $tokens = @($tokens | Where-Object { $_.Kind -ne [TokenKind]::EndOfInput })

        $handled = $false
        if ($tokens.Count -ge 2) {
            $rawCmd = $tokens[0].Text.Trim('"', "'")
            $cmdName = [System.IO.Path]::GetFileNameWithoutExtension($rawCmd)
            if ($cmdName -ieq 'aichat-lg' -or $cmdName -ieq 'ai') {
                $endsWithSpace = ($cursor -gt 0 -and [char]::IsWhiteSpace($line[$cursor - 1]))
                $prevWords = @()
                $wordToComplete = ''
                $replaceStart = $cursor
                $replaceLen = 0

                if ($endsWithSpace) {
                    for ($i = 1; $i -lt $tokens.Count; $i++) {
                        $prevWords += $tokens[$i].Text.Trim('"', "'")
                    }
                } elseif ($tokens.Count -ge 3) {
                    for ($i = 1; $i -lt ($tokens.Count - 1); $i++) {
                        $prevWords += $tokens[$i].Text.Trim('"', "'")
                    }
                    $lastTok = $tokens[-1]
                    $wordToComplete = $lastTok.Text.Trim('"', "'")
                    $replaceStart = $lastTok.Extent.StartOffset
                    $replaceLen = $lastTok.Extent.EndOffset - $replaceStart
                }

                if ($prevWords.Count -ge 1 -and -not $wordToComplete.StartsWith('-')) {
                    $cmdExe = if ($cmdName -ieq 'ai') { 'aichat-lg' } else { $rawCmd }
                    $compRaw = Invoke-AichatLgUtf8 -Exe $cmdExe -Arguments (@('--complete', "cur:$wordToComplete") + $prevWords) -QuietStderr
                    $compLines = @($compRaw -split '\r?\n' | Where-Object { $_ -ne '' })
                    if ($compLines.Count -gt 0 -and $compLines[0].StartsWith('picker:')) {
                        $handled = $true
                        $pickKind = $compLines[0].Substring(7).Trim()
                        $pickArgs = if ($wordToComplete -ne '') {
                            @('--pick', $pickKind, $wordToComplete)
                        } else {
                            @('--pick', $pickKind)
                        }
                        $picked = Invoke-AichatLgUtf8 -Exe $cmdExe -Arguments $pickArgs
                        if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($picked)) {
                            $val = ($picked | Select-Object -First 1).Trim()
                            if ($val -match '\s') {
                                $val = "`"$val`""
                            }
                            [Microsoft.PowerShell.PSConsoleReadLine]::Replace($replaceStart, $replaceLen, "$val ")
                        }
                        [Microsoft.PowerShell.PSConsoleReadLine]::InvokePrompt()
                    } elseif ($compLines.Count -gt 1 -and $compLines[0] -eq 'list') {
                        $matches = @(
                            for ($j = 1; $j -lt $compLines.Count; $j++) {
                                $val = ($compLines[$j] -split "`t", 2)[0]
                                if ($val -like "$wordToComplete*") {
                                    $val
                                }
                            }
                        )
                        if ($matches.Count -eq 1) {
                            $handled = $true
                            $val = $matches[0]
                            if ($val -match '\s') {
                                $val = "`"$val`""
                            }
                            [Microsoft.PowerShell.PSConsoleReadLine]::Replace($replaceStart, $replaceLen, "$val ")
                        } elseif ($matches.Count -eq 0) {
                            $handled = $true
                        } else {
                            # Cache list output for Register-ArgumentCompleter so Tab does not spawn aichat-lg twice
                            $script:AichatLgCompCacheKey = "$wordToComplete|$($prevWords -join '|')"
                            $script:AichatLgCompCacheRaw = ($compLines -join "`n")
                            $script:AichatLgCompCacheAt = [DateTime]::UtcNow
                        }
                    } elseif ($compLines.Count -gt 0 -and $compLines[0] -eq 'empty') {
                        $handled = $true
                    }
                }
            }
        }

        if (-not $handled) {
            if (Get-Command Invoke-FzfTabCompletion -ErrorAction SilentlyContinue) {
                $prevOut = [Console]::OutputEncoding
                $prevIn = [Console]::InputEncoding
                try {
                    $utf8 = [System.Text.UTF8Encoding]::new($false)
                    [Console]::OutputEncoding = $utf8
                    [Console]::InputEncoding = $utf8
                    Invoke-FzfTabCompletion
                } finally {
                    [Console]::OutputEncoding = $prevOut
                    [Console]::InputEncoding = $prevIn
                }
            } else {
                [Microsoft.PowerShell.PSConsoleReadLine]::MenuComplete()
            }
        }
    }
}
