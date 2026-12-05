# Proves the console's startup text (banner + first prompt) cannot be deleted with Backspace.
#
# The console pane's text cannot be read from another process, so two in-process signals prove
# whether anything was deleted:
#
#   1. The `pump:` line in %TEMP%\ps7ise.log reports `buffer <units> prompt_start <units>``
#      after every batch of engine events. Typing and editing stay inside the draft, so both
#      numbers must stay exactly what they were at startup.
#   2. Typing a line and pressing Enter grows the buffer — proof ordinary input still works.
#
# Real WM_KEYDOWN / WM_CHAR messages are posted to the console pane's RichEdit control, so the
# program's own subclass hook runs exactly as it does for a real keyboard.
#
param(
    [string]$Exe = 'dist\PS7_ISE.exe'
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root $Exe
if (-not (Test-Path $exe)) { throw "No executable at $exe - run build.ps1 first." }

$log = Join-Path $env:TEMP 'ps7ise.log'
New-Item -ItemType Directory -Force -Path $env:TEMP\ps7ise-shots | Out-Null
Remove-Item $log -ErrorAction SilentlyContinue

Get-Process PS7_ISE, PowerShellEngineHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
$env:PS7ISE_DEBUG = '1'

Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public static class Win {
    public delegate bool EnumProc(IntPtr h, IntPtr l);

    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT rc);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern IntPtr PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern IntPtr SetFocus(IntPtr h);

    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }

    const uint WM_KEYDOWN = 0x0100;
    const uint WM_CHAR = 0x0102;

    public static IntPtr ForProcess(uint process) {
        var found = IntPtr.Zero;
        EnumWindows((h, l) => {
            if (!IsWindowVisible(h)) { return true; }
            uint pid; GetWindowThreadProcessId(h, out pid);
            if (process != 0 && pid != process) { return true; }
            var text = new StringBuilder(256);
            GetWindowTextW(h, text, 256);
            if (text.ToString().Contains("PowerShell 7 ISE")) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    /// The console pane: the lower of the two RichEdit controls.
    public static IntPtr Console(IntPtr parent) {
        var panes = new List<IntPtr>();
        EnumChildWindows(parent, (h, l) => {
            var name = new StringBuilder(256);
            GetClassNameW(h, name, 256);
            if (name.ToString().StartsWith("RICHEDIT")) { panes.Add(h); }
            return true;
        }, IntPtr.Zero);
        panes.Sort((a, b) => {
            RECT ra, rb; GetWindowRect(a, out ra); GetWindowRect(b, out rb);
            return ra.Top.CompareTo(rb.Top);
        });
        return panes.Count > 0 ? panes[panes.Count - 1] : IntPtr.Zero;
    }

    public static void Key(IntPtr h, int vk, char ch) {
        SetFocus(h);
        PostMessageW(h, WM_KEYDOWN, new IntPtr(vk), new IntPtr(1));
        if (ch != (char)0) PostMessageW(h, WM_CHAR, new IntPtr((int)ch), new IntPtr(1));
    }
}
'@

$script:failed = 0
$script:passed = 0
function Check([string]$what, [bool]$ok, [string]$detail = '') {
    if ($ok) { $script:passed++; Write-Host "  ok   $what" }
    else { $script:failed++; Write-Host "  FAIL $what $detail" -ForegroundColor Red }
}

function LogLines([string]$pattern) {
    if (-not (Test-Path $log)) { return @() }
    return @(Get-Content $log | Where-Object { $_ -like "*$pattern*" })
}

# What the console said the buffer held, and where the input line begins, after the last batch.
function LastBuffer {
    $line = LogLines 'pump:' | Select-Object -Last 1
    if (-not $line) { return $null }
    $m = [regex]::Match($line, 'buffer (\d+) prompt_start (\d+)')
    if (-not $m.Success) { return $null }
    return [pscustomobject]@{ Length = [int]$m.Groups[1].Value; Prompt = [int]$m.Groups[2].Value }
}

$proc = Start-Process -FilePath $exe -PassThru
try {
    Start-Sleep -Seconds 4
    $window = [Win]::ForProcess([uint32]$proc.Id)
    if ($window -eq [IntPtr]::Zero) { throw "no window for pid $($proc.Id)" }
    $console = [Win]::Console($window)
    if ($console -eq [IntPtr]::Zero) { throw "no console pane" }

    Start-Sleep -Milliseconds 500   # let the engine's banner/prompt arrive
    # Wait for the prompt: the profile and banner arrive in several batches, and only the last
    # one opens the input line (prompt_start > 0). Reading the first batch would measure the
    # scroll-back before there was anything to type into.
    $text0 = $null
    foreach ($attempt in 1..40) {
        $text0 = LastBuffer
        if ($text0 -and $text0.Prompt -gt 0) { break }
        Start-Sleep -Milliseconds 250
    }
    if (-not $text0) { throw "no pump line in the log; engine never settled" }
    if ($text0.Prompt -eq 0) { throw "the prompt never opened; nothing to test against" }
    Write-Host "-- the console at rest"
    Write-Host "   buffer $($text0.Length) units, input line starts at $($text0.Prompt)"

    # ---------------------------------------------------------------- caret left into the banner, then backspace
    Write-Host "-- Backspace with the caret in the startup text"
    for ($i = 0; $i -lt 80; $i++) { [Win]::Key($console, 0x25, [char]0); Start-Sleep -Milliseconds 10 }  # VK_LEFT
    for ($i = 0; $i -lt 50; $i++) { [Win]::Key($console, 0x08, [char]8); Start-Sleep -Milliseconds 10 }   # VK_BACK
    Start-Sleep -Milliseconds 800
    $text1 = LastBuffer
    Check 'the console buffer did not shrink' ($text1.Length -eq $text0.Length) "(was $($text0.Length), now $($text1.Length))"
    Check 'the input line still starts where it did' ($text1.Prompt -eq $text0.Prompt) "(was $($text0.Prompt), now $($text1.Prompt))"

    # ---------------------------------------------------------------- typing still works
    Write-Host "-- typing still works inside the draft"
    $typed = 'echo probe-1'
    foreach ($c in $typed.ToCharArray()) { [Win]::Key($console, 0, $c); Start-Sleep -Milliseconds 20 }
    [Win]::Key($console, 0x0D, [char]13)  # VK_RETURN
    # The engine's reply to the command is what grows the buffer; poll for it rather than guessing
    # a sleep, because a slow reply would otherwise read the pre-submit line and fail by mistake.
    $text2 = $null
    foreach ($i in 1..40) {
        $candidate = LastBuffer
        if ($candidate.Length -gt $text1.Length) { $text2 = $candidate; break }
        Start-Sleep -Milliseconds 250
    }
    if (-not $text2) { $text2 = LastBuffer }
    Check 'Entering a typed line grew the buffer' ($text2.Length -gt $text1.Length) `
        "(buffer $($text1.Length) -> $($text2.Length))"

    # ---------------------------------------------------------------- backspace inside the draft
    Write-Host "-- Backspace inside the line being typed"
    $typed2 = 'another line'
    foreach ($c in $typed2.ToCharArray()) { [Win]::Key($console, 0, $c); Start-Sleep -Milliseconds 15 }
    $pre = LastBuffer
    [Win]::Key($console, 0x08, [char]8)
    Start-Sleep -Milliseconds 300
    $post = LastBuffer
    Check 'Backspace deletes inside the draft, never the buffer' ($post.Length -eq $pre.Length) `
        "(buffer $($pre.Length) -> $($post.Length); draft changed only)"
} finally {
    Get-Process -Id $proc.Id -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Get-Process PowerShellEngineHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}

Write-Host ""
Write-Host "== $script:passed passed, $script:failed failed"
if ($script:failed -gt 0) { exit 1 }
