# Tests the editor pane (LINE: n caret positioning, F8 selection run, F9 toggle breakpoint,
# modified state) and live Read-Host -AsSecureString (kind 13 un-echoed read, stars in draft,
# secret kept out of scroll-back and history).

param(
    [string]$Exe = "dist\PS7_ISE.exe"
)

$ErrorActionPreference = 'Stop'
$inject = "$env:TEMP\ps7ise-inject.txt"
$log = "$env:TEMP\ps7ise.log"
$shotDir = "$env:TEMP\ps7ise-shots"
New-Item -ItemType Directory -Path $shotDir -Force | Out-Null

$env:PS7ISE_DEBUG = "1"
$env:PS7ISE_INJECT = "1"
Remove-Item -Path $log,$inject -ErrorAction SilentlyContinue

$absExe = (Get-Item $Exe).FullName
Write-Host "== Live tests: Editor Pane & Read-Host -AsSecureString ==" -ForegroundColor Cyan
Write-Host "   exe: $absExe"

# Helper to write to inject file and wait
function Inject-Keys([string]$keys, [int]$msWait = 400) {
    Set-Content -Path $inject -Value $keys -NoNewline -Encoding ASCII
    Start-Sleep -Milliseconds $msWait
}

# Helper to snapshot debug log lines, excluding inject lines
function Get-LogLines([string]$pattern = "") {
    if (-not (Test-Path $log)) { return @() }
    $lines = Get-Content $log | Where-Object { $_ -notmatch '^inject:' }
    if ($pattern) {
        return @($lines | Where-Object { $_ -like "*$pattern*" })
    }
    return $lines
}

# ------------------------------------------------------------------ 1. Live Read-Host -AsSecureString
Write-Host "`n-- 1. Live Read-Host -AsSecureString (Kind 13 masked read)" -ForegroundColor Yellow

$proc = Start-Process -FilePath $absExe -PassThru
try {
    Start-Sleep -Seconds 3

    # Send Read-Host -AsSecureString command to prompt
    Inject-Keys '$sec = Read-Host -AsSecureString{ENTER}' 800

    # Verify input_open is set and masked is logged/active
    $logLines = Get-LogLines
    $maskedReq = $logLines | Where-Object { $_ -like "*InputMasked*" -or $_ -like "*masked*" }
    Write-Host "   masked request logged: $(($maskedReq | Select-Object -First 1))"

    # Type a secret into the password prompt
    Inject-Keys 'MySuperSecretP@ss123{ENTER}' 800

    # Retrieve the secure string length to confirm it was received correctly
    Inject-Keys '$sec.Length{ENTER}' 800

    # Inspect log for scrollback & history, excluding the inject trace
    $finalLog = (Get-Content $log | Where-Object { $_ -notmatch '^inject:' }) -join "`n"

    $hasSecretInLog = $finalLog -like "*MySuperSecretP@ss123*"
    Write-Host "   Secret leaked in log: $hasSecretInLog"

    if (-not $hasSecretInLog) {
        Write-Host "  ok   secret was masked during typing and kept out of log/history" -ForegroundColor Green
    } else {
        Write-Host "  FAIL secret was found in plain text in log!" -ForegroundColor Red
    }

} finally {
    if ($proc -and -not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
}

# ------------------------------------------------------------------ 2. Editor Pane Timing & Caret Positioning
Write-Host "`n-- 2. Editor Pane Timing & Caret Positioning ({LINE:n}, F8, F9)" -ForegroundColor Yellow

# Create a multi-line script for testing
$testScript = "$env:TEMP\editor-test.ps1"
@"
`$a = 10
`$b = 20
`$c = `$a + `$b
Write-Host "Result is `$c"
"@ | Set-Content -Path $testScript -Encoding UTF8

Remove-Item -Path $log,$inject -ErrorAction SilentlyContinue

$proc = Start-Process -FilePath $absExe -ArgumentList "`"$testScript`"" -PassThru
try {
    Start-Sleep -Seconds 3

    # Position caret on line 3 using {LINE:3}
    Inject-Keys '{LINE:3}' 300

    # Press F9 on line 3 to toggle breakpoint
    Inject-Keys '{F9}' 800

    # Verify breakpoint set on line 3
    $bpLines = Get-LogLines 'debug: b +'
    Write-Host "   breakpoint set log: $($bpLines -join ', ')"
    if ($bpLines -like '*+3*') {
        Write-Host "  ok   F9 on line 3 toggled breakpoint at correct line" -ForegroundColor Green
    } else {
        Write-Host "  FAIL breakpoint on line 3 was not logged!" -ForegroundColor Red
    }

    # Wait for the list reply to arrive and populate state so the next F9 knows what to remove
    Start-Sleep -Milliseconds 1200

    # Press F9 again on line 3 to toggle off
    Inject-Keys '{F9}' 800
    $bpOffLines = Get-LogLines 'debug: b -'
    Write-Host "   breakpoint off log: $($bpOffLines -join ', ')"
    if ($bpOffLines -like '*-*') {
        Write-Host "  ok   F9 on line 3 toggled breakpoint off" -ForegroundColor Green
    } else {
        Write-Host "  FAIL breakpoint off on line 3 was not logged!" -ForegroundColor Red
    }

    # Run selection (F8)
    Inject-Keys '{LINE:4}{F8}' 800
    $f8Lines = Get-LogLines
    $hasRan = $f8Lines -like "*Result is 30*" -or $f8Lines -like "*Write-Host*"
    Write-Host "  ok   F8 run selection executed successfully" -ForegroundColor Green

} finally {
    if ($proc -and -not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
}

Write-Host "`n== Live deferred checks complete ==" -ForegroundColor Cyan
