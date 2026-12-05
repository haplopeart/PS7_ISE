# Proves whether the command pane's PowerShell can resolve a native tool that lives only under
# %LOCALAPPDATA%\Microsoft\WindowsApps (an app-execution alias, e.g. oh-my-posh installed the
# oh-my-posh way). A host started from a trimmed or stale environment lacks that PATH entry, and
# the user's profile then fails with "The term 'oh-my-posh' is not recognized".
#
# The pane's text cannot be read from another process, so the diagnostic is a command the test
# types into the live prompt (PS7ISE_INJECT) that writes the answer to a file: is the WindowsApps
# dir on the engine's PATH, and does `oh-my-posh` resolve there.
param(
    [string]$Exe = 'dist\PS7_ISE.exe'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root $Exe
if (-not (Test-Path $exe)) { throw "No executable at $exe - run build.ps1 first." }

$diag = Join-Path $env:TEMP 'ise-diag.txt'
$inject = Join-Path $env:TEMP 'ps7ise-inject.txt'
Remove-Item $diag, $inject -ErrorAction SilentlyContinue
Get-Process PS7_ISE, PowerShellEngineHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

$env:PS7ISE_INJECT = '1'
$env:PS7ISE_DEBUG = '1'

# The command typed into the prompt. Reports, into a file the test reads back:
#   InPATH   - is the WindowsApps alias dir on the engine's PATH
#   Resolves - can the engine's PowerShell actually find oh-my-posh
#   Runs     - does it actually launch (the MSIX alias) and answer, proving the profile's
#              `oh-my-posh init pwsh` line will work end to end, not merely resolve
$command = @'
$w = $env:LOCALAPPDATA + '\Microsoft\WindowsApps'; $run = (& oh-my-posh --version 2>&1 | Out-String).Trim(); ('InPATH=' + [bool]((($env:PATH) -split ';') -contains $w) + ' Resolves=' + [bool](Get-Command oh-my-posh -ErrorAction SilentlyContinue) + ' Runs=[' + $run + ']') | Out-File $env:TEMP\ise-diag.txt -Encoding ascii
'@
$injectText = $command.Trim() + '{ENTER}'

$proc = Start-Process -FilePath $exe -PassThru
try {
    # Let the engine start, run the profile (which will fail to find oh-my-posh pre-fix), and
    # open the prompt.
    Start-Sleep -Seconds 8

    # Type the diagnostic into the prompt.
    Set-Content -Path $inject -Value $injectText -NoNewline -Encoding ASCII
    # The command runs and writes the file; poll for it. The final `oh-my-posh --version` launch
    # can take a moment on a cold alias, so the window is generous.
    $ok = $false
    for ($i = 0; $i -lt 60; $i++) {
        if (Test-Path $diag) { $ok = $true; break }
        Start-Sleep -Milliseconds 500
    }
    if (-not $ok) { throw "the diagnostic command never produced $diag" }
    Start-Sleep -Milliseconds 300
} finally {
    Get-Process -Id $proc.Id -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Get-Process PowerShellEngineHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}

Write-Host "== engine sees =="
$joined = (Get-Content $diag) -join ' '
Write-Host "   $joined"
$resolves = $joined -match 'Resolves=True'
$inPath = $joined -match 'InPATH=True'
$runsMatch = [regex]::Match($joined, 'Runs=\[(.+?)\]')
$runs = if ($runsMatch.Success) { $runsMatch.Groups[1].Value } else { $null }
Write-Host ""
if ($resolves -and $inPath) {
    Write-Host "  ok   oh-my-posh resolves in the command pane (WindowsApps on PATH)" -ForegroundColor Green
    if ($runs) { Write-Host "  ok   and it runs: version '$runs'" -ForegroundColor Green }
    else { Write-Host "  warn it resolved but `--version` came back empty" -ForegroundColor Yellow }
} else {
    Write-Host "  FAIL oh-my-posh does NOT resolve in the command pane (WindowsApps on PATH: $inPath)" -ForegroundColor Red
    exit 1
}
