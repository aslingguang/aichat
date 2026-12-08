using namespace System.Management.Automation
using namespace System.Management.Automation.Language

function Invoke-AichatUtf8 {
    param(
        [string]$Exe = 'aichat',
        [string[]]$Arguments
    )
    $prevOut = [Console]::OutputEncoding
    $prevIn = [Console]::InputEncoding
    try {
        $utf8 = [System.Text.UTF8Encoding]::new($false)
        [Console]::OutputEncoding = $utf8
        [Console]::InputEncoding = $utf8
        & $Exe @Arguments
    } finally {
        [Console]::OutputEncoding = $prevOut
        [Console]::InputEncoding = $prevIn
    }
}

Register-ArgumentCompleter -Native -CommandName @('aichat', 'ai') -ScriptBlock {
    param($wordToComplete, $commandAst, $cursorPosition)

    $commandElements = $commandAst.CommandElements
    $command = @(
        'aichat'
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
        'aichat' {
            # Model options
            [CompletionResult]::new('-m', '-m', [CompletionResultType]::ParameterName, 'Select a LLM model (interactive if omitted)')
            [CompletionResult]::new('--model', '--model', [CompletionResultType]::ParameterName, 'Select a LLM model (interactive if omitted)')
            [CompletionResult]::new('--set-default-model', '--set-default-model', [CompletionResultType]::ParameterName, 'Set and save default chat model')
            [CompletionResult]::new('--update-models', '--update-models', [CompletionResultType]::ParameterName, 'Update live models for selected provider(s)')
            [CompletionResult]::new('--update-all-models', '--update-all-models', [CompletionResultType]::ParameterName, 'Update live models for all providers')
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
            [CompletionResult]::new('--agent-variable', '--agent-variable', [CompletionResultType]::ParameterName, 'Set agent variables')
            [CompletionResult]::new('--delete-agent-data', '--delete-agent-data', [CompletionResultType]::ParameterName, 'Delete agent data')
            [CompletionResult]::new('--list-agents', '--list-agents', [CompletionResultType]::ParameterName, 'List all agents')
            [CompletionResult]::new('--rag', '--rag', [CompletionResultType]::ParameterName, 'Start a RAG (interactive if omitted)')
            [CompletionResult]::new('--rebuild-rag', '--rebuild-rag', [CompletionResultType]::ParameterName, 'Rebuild the RAG index')
            [CompletionResult]::new('--delete-rag', '--delete-rag', [CompletionResultType]::ParameterName, 'Delete RAG(s)')
            [CompletionResult]::new('--list-rags', '--list-rags', [CompletionResultType]::ParameterName, 'List all RAGs')
            [CompletionResult]::new('--macro', '--macro', [CompletionResultType]::ParameterName, 'Execute a macro (interactive if omitted)')
            [CompletionResult]::new('--delete-macro', '--delete-macro', [CompletionResultType]::ParameterName, 'Delete macro(s)')
            [CompletionResult]::new('--list-macros', '--list-macros', [CompletionResultType]::ParameterName, 'List all macros')
            # Language & General options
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
            [CompletionResult]::new('-S', '-S', [CompletionResultType]::ParameterName, 'Turn off stream mode')
            [CompletionResult]::new('--no-stream', '--no-stream', [CompletionResultType]::ParameterName, 'Turn off stream mode')
            [CompletionResult]::new('--dry-run', '--dry-run', [CompletionResultType]::ParameterName, 'Display the message without sending it')
            [CompletionResult]::new('--info', '--info', [CompletionResultType]::ParameterName, 'Display information')
            [CompletionResult]::new('--serve', '--serve', [CompletionResultType]::ParameterName, 'Serve the LLM API and WebAPP')
            [CompletionResult]::new('-h', '-h', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('--help', '--help', [CompletionResultType]::ParameterName, 'Print help')
            [CompletionResult]::new('-V', '-V', [CompletionResultType]::ParameterName, 'Print version')
            [CompletionResult]::new('--version', '--version', [CompletionResultType]::ParameterName, 'Print version')
            break
        }
    })

    function Get-AichatValues($arg) {
        $exe = if ($commandElements.Count -gt 0) { $commandElements[0].Extent.Text.Trim('"', "'") } else { 'aichat' }
        if ($exe -ieq 'ai') { $exe = 'aichat' }
        $raw = Invoke-AichatUtf8 -Exe $exe -Arguments @($arg)
        $raw -split '\r?\n' | Where-Object { $_ -ne '' } | ForEach-Object { [CompletionResult]::new($_) }
    }

    if ($commandElements.Count -gt 1) {
        $offset = 2
        if ($wordToComplete -eq "") {
            $offset = 1
        }
        $flag = $commandElements[$commandElements.Count - $offset].ToString()
        if ($flag -ceq "-m" -or $flag -eq "--model" -or $flag -eq "--set-default-model" -or $flag -eq "--delete-model") {
            $completions = Get-AichatValues "--list-models"
        } elseif ($flag -ceq "-r" -or $flag -eq "--role" -or $flag -eq "--update-role" -or $flag -eq "--delete-role") {
            $completions = Get-AichatValues "--list-roles"
        } elseif ($flag -ceq "-s" -or $flag -eq "--session" -or $flag -eq "--update-session" -or $flag -eq "--delete-session") {
            $completions = Get-AichatValues "--list-sessions"
        } elseif ($flag -ceq "-a" -or $flag -eq "--agent" -or $flag -eq "--delete-agent-data") {
            $completions = Get-AichatValues "--list-agents"
        } elseif ($flag -eq "--rag" -or $flag -eq "--delete-rag") {
            $completions = Get-AichatValues "--list-rags"
        } elseif ($flag -eq "--macro" -or $flag -eq "--delete-macro") {
            $completions = Get-AichatValues "--list-macros"
        } elseif ($flag -eq "--update-models" -or $flag -eq "--update-provider" -or $flag -eq "--delete-provider") {
            $completions = Get-AichatValues "--list-providers"
        } elseif ($flag -eq "--language" -or $flag -eq "--set-language") {
            $completions = @('en', 'zh', 'auto') | ForEach-Object { [CompletionResult]::new($_) }
        } elseif ($flag -eq "--completions") {
            $completions = @('pwsh', 'bash', 'zsh') | ForEach-Object { [CompletionResult]::new($_) }
        } elseif ($flag -ceq "-f" -or $flag -eq "--file") {
            $completions = @()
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
            if ($cmdName -ieq 'aichat' -or $cmdName -ieq 'ai') {
                $endsWithSpace = ($cursor -gt 0 -and [char]::IsWhiteSpace($line[$cursor - 1]))
                $prevFlag = $null
                $wordToComplete = ''
                $replaceStart = $cursor
                $replaceLen = 0

                if ($endsWithSpace) {
                    $prevFlag = $tokens[-1].Text
                } elseif ($tokens.Count -ge 3) {
                    $prevFlag = $tokens[-2].Text
                    $lastTok = $tokens[-1]
                    $wordToComplete = $lastTok.Text.Trim('"', "'")
                    $replaceStart = $lastTok.Extent.StartOffset
                    $replaceLen = $lastTok.Extent.EndOffset - $replaceStart
                }

                $pickKind = $null
                if ($prevFlag -ceq '-s' -or $prevFlag -eq '--session' -or $prevFlag -eq '--update-session' -or $prevFlag -eq '--delete-session') {
                    $pickKind = 'session'
                } elseif ($prevFlag -ceq '-m' -or $prevFlag -eq '--model' -or $prevFlag -eq '--set-default-model' -or $prevFlag -eq '--delete-model') {
                    $pickKind = 'model'
                } elseif ($prevFlag -ceq '-r' -or $prevFlag -eq '--role' -or $prevFlag -eq '--update-role' -or $prevFlag -eq '--delete-role') {
                    $pickKind = 'role'
                } elseif ($prevFlag -ceq '-a' -or $prevFlag -eq '--agent' -or $prevFlag -eq '--delete-agent-data') {
                    $pickKind = 'agent'
                } elseif ($prevFlag -eq '--update-models' -or $prevFlag -eq '--update-provider' -or $prevFlag -eq '--delete-provider') {
                    $pickKind = 'provider'
                } elseif ($prevFlag -eq '--add-provider') {
                    $pickKind = 'provider-type'
                } elseif ($prevFlag -eq '--rag' -or $prevFlag -eq '--delete-rag') {
                    $pickKind = 'rag'
                } elseif ($prevFlag -eq '--macro' -or $prevFlag -eq '--delete-macro') {
                    $pickKind = 'macro'
                } elseif ($prevFlag -eq '--language' -or $prevFlag -eq '--set-language') {
                    $pickKind = 'language'
                }

                if ($pickKind) {
                    $handled = $true
                    $cmdExe = if ($cmdName -ieq 'ai') { 'aichat' } else { $rawCmd }
                    $pickArgs = if ($wordToComplete -ne '') {
                        @('--pick', $pickKind, $wordToComplete)
                    } else {
                        @('--pick', $pickKind)
                    }
                    $picked = Invoke-AichatUtf8 -Exe $cmdExe -Arguments $pickArgs
                    if ($LASTEXITCODE -eq 0 -and -not [string]::IsNullOrWhiteSpace($picked)) {
                        $val = ($picked | Select-Object -First 1).Trim()
                        if ($val -match '\s') {
                            $val = "`"$val`""
                        }
                        [Microsoft.PowerShell.PSConsoleReadLine]::Replace($replaceStart, $replaceLen, "$val ")
                    }
                    [Microsoft.PowerShell.PSConsoleReadLine]::InvokePrompt()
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
