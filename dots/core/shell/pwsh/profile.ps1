# PowerShell profile for both pwsh 7 and Windows PowerShell 5.1.
# Shared aliases/env/PATH come from `dot gen` (~/.local/state/dot/gen/init.ps1).
#
# Rules:
# - 5.1-compatible syntax only (no `? :`, `??`, `` `e ``); 7-only features go under $IsCore.
# - Startup path uses .NET APIs and core language features only: the first use of a
#   Microsoft.PowerShell.Utility cmdlet (Write-Host, Select-Object, Register-EngineEvent,
#   ...) auto-loads that module and costs ~350ms. Heavy stuff runs on first idle.

$IsCore = $PSVersionTable.PSEdition -eq 'Core'
$DotGenDir = [IO.Path]::Combine($HOME, '.local', 'state', 'dot', 'gen')
if ([IO.File]::Exists("$DotGenDir/init.ps1")) { . "$DotGenDir/init.ps1" }   # also sets $env:DOT_ROOT
$DotPwshDir = [IO.Path]::Combine("$env:DOT_ROOT", 'dots', 'core', 'shell', 'pwsh')

# --- PSReadLine ---------------------------------------------------------------
# Vi mode only when DOT_EDIT_MODE=vi (shared.toml [env]); otherwise Emacs keys.
$IsViMode = $env:DOT_EDIT_MODE -eq 'vi'
Set-PSReadLineOption -EditMode $(if ($IsViMode) { 'Vi' } else { 'Emacs' }) -BellStyle None -HistoryNoDuplicates

# --- fzf ----------------------------------------------------------------------
# Ctrl+R (history) and Ctrl+T (files) call fzf directly: no PSFzf, nothing loaded at
# startup. Ctrl+T is bound with the deferred keys below. Fullscreen (--height=100%): inline fzf at the bottom of the window scrolls
# the screen and leaves PSReadLine's prompt at the old row.
$global:FzfRun = {
  param([string[]]$FzfArgs, [string]$InputText)
  $enc = [Console]::OutputEncoding; $inEnc = $global:OutputEncoding
  try {
    [Console]::OutputEncoding = $global:OutputEncoding = [Text.UTF8Encoding]::new($false)
    if ($null -eq $InputText) { & fzf --height=100% @FzfArgs } else { $InputText | & fzf --height=100% @FzfArgs }
  } finally { [Console]::OutputEncoding = $enc; $global:OutputEncoding = $inEnc }
}
Set-PSReadLineKeyHandler -Key 'ctrl+r' -BriefDescription 'fzfHistory' -ScriptBlock {
  $rl = [Microsoft.PowerShell.PSConsoleReadLine]
  if (-not (Find-Exe fzf)) { $rl::ReverseSearchHistory(); return }
  $line = $null; $cursor = 0
  $rl::GetBufferState([ref]$line, [ref]$cursor)
  # History file: oldest first; a multi-line entry ends its lines with a backtick.
  $items = [Collections.Generic.List[string]]::new()
  $entry = ''
  foreach ($l in [IO.File]::ReadLines((Get-PSReadLineOption).HistorySavePath)) {
    if ($l.EndsWith('`')) { $entry += $l.Substring(0, $l.Length - 1) + "`n"; continue }
    $items.Add($entry + $l); $entry = ''
  }
  $seen = [Collections.Generic.HashSet[string]]::new()
  $list = for ($i = $items.Count - 1; $i -ge 0; $i--) { if ($seen.Add($items[$i])) { $items[$i] } }
  $sel = & $global:FzfRun @('--read0', '--print0', '--scheme=history', '--no-sort', '--query', $line) ($list -join [char]0)
  if ($sel) { $rl::RevertLine(); $rl::Insert((($sel -join "`n") -split [char]0)[0]) }
}
# --- Deferred keys ---------------------------------------------------------
# Registered on first idle (see OnIdle below): ~30-40ms off startup. Only Ctrl+R is
# bound at startup, so history search works the moment the prompt appears.
$global:DotDeferredKeys = {
  Set-PSReadLineOption -AddToHistoryHandler {
    param($line)
    # Skip one-letter commands and lines tagged SKIPHISTORY.
    -not ($line -match '^[a-z]$' -or $line -match 'SKIPHISTORY')
  }

  if ($IsViMode) {
    # Cursor: blinking block (normal/visual) / bar (insert). Mode letter: rewrite the
    # 2nd column of the input line (`+I$` / `+N$` / `+V$`, drawn by `prompt`) in place,
    # so the status line is not re-rendered. Skipped for multi-line input.
    $global:ViDrawMode = {
      param([string]$mode) # I, N or V
      $esc = [char]27
      $line = $null; $cursor = 0
      [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
      $color = @{ I = 34; N = 33; V = 35 }[$mode]
      $mark = if ($line.Contains("`n")) { '' } else { "${esc}7`r$esc[1C$esc[${color}m$mode$esc[0m${esc}8" }
      [Console]::Write($(if ($mode -eq 'I') { "$esc[5 q" } else { "$esc[1 q" }) + $mark)
    }
    Set-PSReadLineOption -ViModeIndicator Script -ViModeChangeHandler {
      & $global:ViDrawMode $(if ($args[0] -eq 'Command') { 'N' } else { 'I' })
    }

    # Visual mode in the shell itself (like fish), instead of the default `v` that opens
    # the line in $EDITOR. `v` reads keys in its own loop, so y/d/c keep their chords
    # (dd, yw, ...) outside it. Motions h l w b e 0 $ extend the selection; then
    # y = copy, d/x = cut, c = cut + insert (system clipboard); Esc/v/other = cancel.
    Set-PSReadLineKeyHandler -Key 'v' -ViMode Command -BriefDescription 'viVisual' -ScriptBlock {
      $rl = [Microsoft.PowerShell.PSConsoleReadLine]
      $motions = @{
        h = 'SelectBackwardChar'; l = 'SelectForwardChar'; w = 'SelectNextWord'
        b = 'SelectBackwardWord'; e = 'SelectForwardWord'; '0' = 'SelectBackwardsLine'; '$' = 'SelectLine'
      }
      & $global:ViDrawMode 'V'
      $self = $rl.GetField('_singleton', 'NonPublic,Static').GetValue($null)
      # Include the char under the cursor. On the last char SelectForwardChar cannot
      # move (Vi command mode stops there), so anchor after it and select backward.
      $line = $null; $cursor = 0
      $rl::GetBufferState([ref]$line, [ref]$cursor)
      if ($cursor -lt $line.Length - 1) { $rl::SelectForwardChar() }
      elseif ($line.Length -gt 0) {
        $rl.GetField('_current', 'NonPublic,Instance').SetValue($self, $line.Length)
        $rl::SelectBackwardChar()
      }
      while ($true) {
        $c = [string][Console]::ReadKey($true).KeyChar
        if (-not $motions.ContainsKey($c)) { break }
        $fn = $motions[$c]
        $rl::$fn()
      }

      $start = 0; $length = 0
      $rl::GetSelectionState([ref]$start, [ref]$length)
      if ($c -eq 'y') { $rl::Copy() }
      elseif ('d', 'x', 'c' -contains $c) { $rl::Cut() }

      # Collapse the selection at its start: PSReadLine has no public API for this, so
      # move the mark there (private `_mark`) and nudge the cursor to re-render.
      if ($start -ge 0) { $rl::SetCursorPosition($start) }
      $line = $null; $cursor = 0
      $rl::GetBufferState([ref]$line, [ref]$cursor)
      $rl.GetField('_mark', 'NonPublic,Instance').SetValue($self, $cursor)
      if ($cursor -lt $line.Length - 1) { $rl::SelectForwardChar(); $rl::SelectBackwardChar() }
      elseif ($cursor -gt 0) { $rl::SelectBackwardChar(); $rl::SelectForwardChar() }

      if ($c -eq 'c') { $rl::ViInsertMode() } else { & $global:ViDrawMode 'N' }
    }

    # jj / jk -> normal mode (second key within 300ms of `j`).
    $global:JTimer = [Diagnostics.Stopwatch]::new()
    foreach ($key in 'j', 'k') {
      Set-PSReadLineKeyHandler -Key $key -ViMode Insert -ScriptBlock {
        param($k)
        $line = $null; $cursor = 0
        [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
        $afterJ = $cursor -gt 0 -and $line[$cursor - 1] -eq 'j'
        if ($afterJ -and $global:JTimer.IsRunning -and $global:JTimer.ElapsedMilliseconds -le 300) {
          $global:JTimer.Reset()
          [Microsoft.PowerShell.PSConsoleReadLine]::Delete($cursor - 1, 1)
          [Microsoft.PowerShell.PSConsoleReadLine]::ViCommandMode()
          return
        }
        [Microsoft.PowerShell.PSConsoleReadLine]::Insert([string]$k.KeyChar)
        if ($k.KeyChar -eq 'j') { $global:JTimer.Restart() } else { $global:JTimer.Reset() }
      }
    }
  } # $IsViMode

  Set-PSReadLineKeyHandler -Key 'alt+r' -BriefDescription 'reloadProfile' -ScriptBlock {
    [Microsoft.PowerShell.PSConsoleReadLine]::RevertLine()
    [Microsoft.PowerShell.PSConsoleReadLine]::Insert('<#SKIPHISTORY#> . $PROFILE')
    [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
  }
  Set-PSReadLineKeyHandler -Key 'alt+a' -BriefDescription 'yankLastArgAsVariable' -ScriptBlock {
    [Microsoft.PowerShell.PSConsoleReadLine]::Insert('$')
    [Microsoft.PowerShell.PSConsoleReadLine]::YankLastArg()
    $line = $null; $cursor = 0
    [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
    if ($line -match '\$\$') {
      [Microsoft.PowerShell.PSConsoleReadLine]::Replace(0, $line.Length, ($line -replace '\$\$', '$'))
    }
  }
  Set-PSReadLineKeyHandler -Key 'ctrl+V' -BriefDescription 'clipboardToVariable' -ScriptBlock {
    [Microsoft.PowerShell.PSConsoleReadLine]::RevertLine()
    [Microsoft.PowerShell.PSConsoleReadLine]::Insert('<#SKIPHISTORY#> Get-Clipboard | Set-Variable CLIPPING')
    [Microsoft.PowerShell.PSConsoleReadLine]::AddToHistory('$CLIPPING ')
    [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
  }

  # Ctrl+T: fzf over files (FzfRun: see the fzf section).
  Set-PSReadLineKeyHandler -Key 'ctrl+t' -BriefDescription 'fzfFiles' -ScriptBlock {
    if (-not (Find-Exe fzf)) { return }
    # $env:FZF_CTRL_T_COMMAND / _OPTS come from shared.toml, like fzf's own shell bindings.
    $fzfArgs = @('--multi') + $(if ($env:FZF_CTRL_T_OPTS) { [Management.Automation.PSParser]::Tokenize($env:FZF_CTRL_T_OPTS, [ref]$null) | ForEach-Object { $_.Content } })
    $text = if ($env:FZF_CTRL_T_COMMAND) { (& ([scriptblock]::Create($env:FZF_CTRL_T_COMMAND))) -join "`n" } else { $null }
    $sel = & $global:FzfRun $fzfArgs $text
    if ($sel) {
      [Microsoft.PowerShell.PSConsoleReadLine]::Insert((@($sel) | ForEach-Object { if ($_ -match '\s') { "'$_'" } else { $_ } }) -join ' ')
    }
  }

}

# --- Prompt -------------------------------------------------------------------
# Plain PATH scan: Get-Command on a missing name triggers module auto-load
# discovery and can take >1s.
function Find-Exe([string]$Name) {
  $file = if ($env:OS -eq 'Windows_NT') { "$Name.exe" } else { $Name }
  foreach ($d in $env:PATH -split [IO.Path]::PathSeparator) {
    if ($d -and [IO.File]::Exists(($p = [IO.Path]::Combine($d, $file)))) { return $p }
  }
}
$global:DotBin = Find-Exe dot
# The `dot` prompt has a status line above the input line. Tell PSReadLine, or every
# InvokePrompt (e.g. returning from fzf/PSFzf key handlers) stacks another copy.
if ($global:DotBin) { Set-PSReadLineOption -ExtraPromptLineCount 1 }
$global:LsdBin = Find-Exe lsd
$global:LastDir = $PWD.Path
$global:DotPromptArgs = @('prompt', '--shell', 'pwsh', '--status-only')
$isAdmin = if ($env:OS -eq 'Windows_NT') {
  ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators')
} else { [Environment]::UserName -eq 'root' }
# Input line `+-$ ` (box drawing chars): `-` becomes the vi mode letter (I/N, see
# ViModeChangeHandler). Non-ASCII is written as [char] codes: Windows PowerShell 5.1
# reads BOM-less scripts as the ANSI code page.
$global:DotInputLine = & {
  $esc = [char]27
  $mode = if ($IsViMode) { "$esc[34mI" } else { "$esc[32m$([char]0x2500)" } # each line starts in insert
  $mark = if ($isAdmin) { "$esc[31m#" } else { "$esc[36m$" }
  "$esc[32m$([char]0x2514)$mode$mark $esc[0m"
}

function prompt {
  $code = if ($?) { 0 } elseif ($LASTEXITCODE) { $LASTEXITCODE } else { 1 }
  # No duration on the first prompt: the only history entry there is the host's own
  # startup command (e.g. VS Code's `-Command '. shellIntegration.ps1'`), not the user's.
  $h = if ($global:DotPrompted) { Get-History -Count 1 }
  $global:DotPrompted = $true
  $ms = if ($h) { [int]($h.EndExecutionTime - $h.StartExecutionTime).TotalMilliseconds } else { 0 }

  # Auto-ls after changing directory, whatever did the cd (zoxide, Set-Location, ...).
  if ($PWD.Path -ne $global:LastDir) {
    $global:LastDir = $PWD.Path
    if ($global:LsdBin) { & $global:LsdBin } else { Get-ChildItem | Format-Wide -AutoSize | Out-Host }
  }

  if ($global:DotBin) {
    # `dot` writes UTF-8, but pwsh decodes native output with the console code page
    # (CP932 in e.g. the VS Code terminal) -> mojibake. Decode as UTF-8 just here;
    # a global switch would break tools that print CP932 (ipconfig, ...).
    $enc = [Console]::OutputEncoding
    try {
      [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
      $status = (& $global:DotBin @global:DotPromptArgs --status $code --duration $ms) -join "`n"
      "$status`n$global:DotInputLine"
    } finally {
      [Console]::OutputEncoding = $enc
    }
  } else {
    "PS $($PWD.Path)> "
  }
}

# --- Deferred: heavy modules load on first idle, after the prompt is shown -----
# Same as `Register-EngineEvent PowerShell.OnIdle -MaxTriggerCount 1`, without loading Utility.
$null = $ExecutionContext.Events.SubscribeEvent($null, $null, 'PowerShell.OnIdle', $null, {
  . $global:DotDeferredKeys

  # zoxide, completions, ... (`lazy = true` in shared.toml) and own helpers.
  if ([IO.File]::Exists("$DotGenDir/init.lazy.ps1")) { . "$DotGenDir/init.lazy.ps1" }
  if ([IO.File]::Exists("$DotPwshDir/functions.ps1")) { . "$DotPwshDir/functions.ps1" }

  foreach ($m in 'npm-completion', 'WSLTabCompletion', 'WslInterop') {
    Import-Module $m -Global -ErrorAction Ignore
  }

  # Tab: PSFzf's fzf completion, loaded on the first Tab. PSFzf runs `fzf --version`
  # on import; a native process started here (while PSReadLine already waits for a
  # key) swallows the first keystroke, hence on the key instead of at idle.
  if (Find-Exe fzf) {
    Set-PSReadLineKeyHandler -Key Tab -BriefDescription 'psfzfLazy' -ScriptBlock {
      if (-not (Get-Module PSFzf)) { Import-Module PSFzf -Global -ErrorAction Ignore }
      if (-not (Get-Module PSFzf)) {
        Set-PSReadLineKeyHandler -Key Tab -Function TabCompleteNext
        [Microsoft.PowerShell.PSConsoleReadLine]::TabCompleteNext()
        return
      }
      $env:_PSFZF_FZF_DEFAULT_OPTS = "$env:FZF_DEFAULT_OPTS --height=100%" # see fzf section
      Set-PSReadLineKeyHandler -Key Tab -ScriptBlock { Invoke-FzfTabCompletion }
      Invoke-FzfTabCompletion
    }
  }

  # pwsh 7 only: PSReadLine 2.1+ predictions.
  if ($IsCore) {
    Import-Module CompletionPredictor -Global -ErrorAction Ignore
    $source = if (Get-Module CompletionPredictor) { 'HistoryAndPlugin' } else { 'History' }
    Set-PSReadLineOption -PredictionSource $source
    if ($Host.UI.RawUI.WindowSize.Height -ge 15) { Set-PSReadLineOption -PredictionViewStyle ListView }
  }
}, $false, $false, 1)
