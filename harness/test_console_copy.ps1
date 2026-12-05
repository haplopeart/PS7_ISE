<#
.SYNOPSIS
    Proves that copying from the command pane puts the highlighted text, and the whole of it, on the
    clipboard.

.DESCRIPTION
    The console pane's text lives in memory and is rewritten with WM_SETTEXT after every run, so the
    pane cannot be read back from a test. The clipboard is the one thing a copy writes that a test
    process can read, so this works the way `test_right_click.ps1` does: select, click, look at the
    clipboard.

    A command that prints forty-two known lines runs first, and the whole document is copied: the
    block has to be there in one piece, first line to last. Then a unique marker is typed at the
    prompt, and the copy has to end with it, because the text being typed is the last thing in the
    pane.

    That is enough to catch the way this used to fail. The copy sliced the pane's text with the
    selection's offsets, and the two are not counted on the same ruler: a selection counts a line
    break as one character, the text read back out of the control spells it `\r\n` - two. So the copy
    started a line further back for every line it crossed, and fell one character short of the end
    for every line too: with forty-two of them it loses the last line outright.

    The whole document is the only span a test can name. EM_EXSETSEL takes a CHARRANGE by pointer, and
    a pointer means nothing to another process - measured, EM_EXGETSEL across the boundary leaves the
    caller's structure untouched - and a held Shift key cannot be simulated either, so an interior
    selection cannot be made from outside. EM_SETSEL takes plain integers and answers, and (0,-1) is
    the whole document. The copy is the WM_CONTEXTMENU a right click produces. Nothing may be injected
    between the two: the injector ends with a full-document refresh, and that resets the caret, which
    is the selection.

.EXAMPLE
    .\harness\test_console_copy.ps1
    .\harness\test_console_copy.ps1 -Exe dist\PS7_ISE.exe
#>
param(
    [string]$Exe = 'dist\PS7_ISE.exe',
    [int]$Settle = 1000
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root $Exe
if (-not (Test-Path $exe)) { throw "No executable at $exe - run build.ps1 first." }

$log = Join-Path $env:TEMP 'ps7ise.log'
$inject = Join-Path $env:TEMP 'ps7ise-inject.txt'
Remove-Item $log, $inject -ErrorAction SilentlyContinue
Get-Process PS7_ISE, PowerShellEngineHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue

Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;

public static class Clip {
    public delegate bool EnumProc(IntPtr h, IntPtr l);

    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern bool EnumChildWindows(IntPtr p, EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT rc);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    // SendMessageTimeout: a window whose thread has gone must cost a skipped check, not the harness.
    [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeoutW(
        IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr result);

    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }

    const uint SMTO_ABORTIFHUNG = 0x0002;
    const int EM_SETSEL = 0x00B1;  // wParam = start, lParam = end; an end of -1 means to the end

    public static IntPtr Send(IntPtr h, uint msg, int w, int l) {
        IntPtr result;
        SendMessageTimeoutW(h, msg, new IntPtr(w), new IntPtr(l), SMTO_ABORTIFHUNG, 3000, out result);
        return result;
    }

    /// Selects a range with the message that takes plain integers. The RichEdit-only EM_EXSETSEL
    /// passes a CHARRANGE by pointer, and a pointer means nothing to another process: measured,
    /// EM_EXGETSEL across the boundary leaves the caller's structure untouched. EM_SETSEL answers,
    /// and with (0,-1) it selects the whole document, which is the only span a test can name here.
    public static void Select(IntPtr h, int start, int end) {
        Send(h, EM_SETSEL, start, end);
    }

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

    /// The command pane: the lower of the two RichEdit controls, the script pane sitting above it.
    public static IntPtr ConsolePane(IntPtr parent) {
        var list = new List<IntPtr>();
        EnumChildWindows(parent, (h, l) => {
            var name = new StringBuilder(256);
            GetClassNameW(h, name, 256);
            if (name.ToString().StartsWith("RICHEDIT")) { list.Add(h); }
            return true;
        }, IntPtr.Zero);
        list.Sort((a, b) => {
            RECT ra; GetWindowRect(a, out ra);
            RECT rb; GetWindowRect(b, out rb);
            return ra.Top.CompareTo(rb.Top);
        });
        return list.Count == 0 ? IntPtr.Zero : list[list.Count - 1];
    }
}
'@

$WM_CONTEXTMENU = 0x007B
$marker = 'MARKER-0123456789'

$script:passed = 0
$script:failed = 0

function Check([string]$what, [bool]$ok, [string]$detail = '') {
    if ($ok) {
        $script:passed++
        Write-Host "  ok   $what" -ForegroundColor Green
        return
    }
    $script:failed++
    $suffix = if ($detail) { "  [$detail]" } else { '' }
    Write-Host "  FAIL $what$suffix" -ForegroundColor Red
}

function Show([string]$text) {
    # What the clipboard holds, on one line, so a wrong copy can be read without opening a file.
    if ($null -eq $text) { return '<null>' }
    $one = $text.Replace("`r", '\r').Replace("`n", '\n')
    if ($one.Length -gt 90) { $one = $one.Substring(0, 90) + '...' }
    return "$($text.Length) chars: $one"
}

function Send([string]$keys) {
    Set-Content -Path $inject -Value $keys -NoNewline -Encoding ASCII
    Start-Sleep -Milliseconds $Settle
}

function Wait-Quiet {
    # Waits for the log to stop growing. Every output record rewrites the whole document and drops
    # the caret, so a measurement taken while the prompt is still arriving is a measurement of a
    # document that is about to change.
    $last = -1
    foreach ($attempt in 1..30) {
        $count = @(Get-Content $log -ErrorAction SilentlyContinue).Count
        if ($count -gt 0 -and $count -eq $last) { return }
        $last = $count
        Start-Sleep -Milliseconds 500
    }
}

function Wait-Input {
    # Waits for the shell to ask for input, which the log records as an InputRequested record, and
    # then for the log to settle. Keystrokes arriving before that are dropped - the pane has no
    # input line to put them in yet - and a marker that never reached the document proves nothing.
    # A quiet log on its own is not enough: oh-my-posh takes a second or two, quietly.
    foreach ($attempt in 1..60) {
        if (@(Get-Content $log -ErrorAction SilentlyContinue) -match 'InputRequested') { break }
        Start-Sleep -Milliseconds 500
    }
    Wait-Quiet
}

function CopyRange([IntPtr]$pane, [int]$start, [int]$end) {
    # Select, then the message a right click produces with something highlighted. Nothing may be
    # injected in between: the injector ends with a full refresh and that drops the selection.
    # A refresh can also land on its own between the select and the click - the command list is
    # still being filled in - and the click then finds nothing highlighted and pastes instead, so
    # this highlights again rather than reporting a copy that never happened.
    foreach ($attempt in 1..3) {
        Set-Clipboard -Value 'nothing was copied'
        [Clip]::Select($pane, $start, $end)
        [void][Clip]::Send($pane, $WM_CONTEXTMENU, 0, 0)
        Start-Sleep -Milliseconds 600
        $copied = [string](Get-Clipboard -Raw)
        if ($copied -ne 'nothing was copied') { return $copied }
    }
    return 'nothing was copied'
}

function Test-Block([string]$text, [string[]]$want) {
    # The wanted lines in a row somewhere in the copy: same lines, same order, nothing from elsewhere
    # woven between them. Both the wait and the check ask this, so the wait cannot succeed early on a
    # copy of a transcript that has only partly arrived.
    $lines = @($text -split "\r?\n")
    for ($i = 0; $i -le $lines.Count - $want.Count; $i++) {
        if (($lines[$i..($i + $want.Count - 1)] -join '|') -eq ($want -join '|')) { return $true }
    }
    return $false
}

function CopyUntil([IntPtr]$pane, [int]$start, [int]$end, [scriptblock]$holds) {
    # Copies until `holds` is satisfied by the copy, and gives up after a few tries. The pane's
    # document is rewritten whenever the shell has something to say, so a copy taken too early is a
    # copy of a document that does not yet hold what the test typed: that is the test being early,
    # not the copy being wrong, and looking is the only way to tell the two apart.
    $copied = ''
    foreach ($attempt in 1..8) {
        $copied = CopyRange $pane $start $end
        if (& $holds $copied) { return $copied }
        Start-Sleep -Milliseconds 700
    }
    return $copied
}

$env:PS7ISE_DEBUG = '1'
$env:PS7ISE_INJECT = '1'
Write-Host "== starting $exe" -ForegroundColor Cyan
$process = Start-Process $exe -PassThru

try {
    $ready = $false
    foreach ($attempt in 1..40) {
        Start-Sleep -Milliseconds 500
        if ((Get-Content $log -ErrorAction SilentlyContinue) -match 'engine started') { $ready = $true; break }
    }
    if (-not $ready) { throw "the engine never reported ready; see $log" }
    Start-Sleep -Milliseconds 2000

    $window = [Clip]::ForProcess([uint32]$process.Id)
    if ($window -eq [IntPtr]::Zero) { throw "no window for pid $($process.Id)" }
    $pane = [Clip]::ConsolePane($window)
    if ($pane -eq [IntPtr]::Zero) { throw 'no RichEdit command pane' }

    # Two properties, in the order the pane can be driven in: the copy of a long transcript has to
    # hold the whole of it, and the copy of a document whose last line was typed has to end with it.
    #
    # The whole-document copy is the only span a test can name: EM_EXSETSEL takes a pointer, which
    # means nothing across a process boundary, and a held Shift key cannot be simulated, so an
    # interior selection cannot be made from outside.
    Wait-Input

    Write-Host "`n-- Copying a long transcript" -ForegroundColor Yellow
    # Forty-two lines with known first, middle and last. A copy that reads the pane's text back on a
    # ruler the selection does not share - a line break counted twice on one side and once on the
    # other - loses one character from the end for every line, so with lines enough it loses the
    # last one outright, which is what a user sees as a copy that stopped short.
    $head = 'HEAD-0123456789'
    $tail = 'TAIL-0123456789'
    $want = @($head) + (1..40 | ForEach-Object { "$_" }) + @($tail)
    Send "'$head'; 1..40; '$tail'{ENTER}"
    Wait-Quiet
    $ran = CopyUntil $pane 0 -1 { param($t) Test-Block $t $want }
    Check 'the pane chose copy' ((@(Get-Content $log | Where-Object { $_ -like 'right click console*' })[-1]) -like '*copy') 'see log'
    # The block has to be in the copy in one piece: that is the half of the complaint about copies
    # arriving from the wrong lines.
    Check 'the copy holds the transcript in one piece, first line to last' (Test-Block $ran $want) `
        "$(@($ran -split "\r?\n").Count) lines copied"

    Write-Host "`n-- Copying a document that ends with typed text" -ForegroundColor Yellow
    # The last thing in the pane is whatever is being typed, so the copy has to end there. Keys
    # arriving before the prompt is up are dropped and a prompt arriving afterwards moves them off
    # the end, so this types, copies, and only asserts once the copy ends where the document does:
    # that distinction is the difference between the test being early and the copy being wrong.
    $typed = "'$marker'"
    $all = ''
    foreach ($attempt in 1..6) {
        Send $typed
        Wait-Quiet
        $all = CopyUntil $pane 0 -1 { param($t) $t.EndsWith($typed) }
        if ($all.EndsWith($typed)) { break }
    }
    Check 'the copy ends with the text at the prompt' ($all.EndsWith($typed)) (Show $all)
}
finally {
    Write-Host "`n== $script:passed passed, $script:failed failed" -ForegroundColor Cyan
    Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
    Get-Process PowerShellEngineHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}

if ($script:failed -gt 0) { exit 1 }
