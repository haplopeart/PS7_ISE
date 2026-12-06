<#
.SYNOPSIS
    Proves the theme override and the command-completion list, through the in-process log and a
    PrintWindow photo.
.DESCRIPTION
    The theme is decided from the operating system on launch and then overridable from the View
    menu, and the override has to reach the surfaces that are already on screen. None of those can
    be read back from a test process - a rich edit's text, the frame's colours, a list box the
    program floats - so this works from the outside in, the way the other harnesses do: it drives
    the window with menu commands a test can send (PS7ISE_INJECT) and reads the two things the
    window itself chooses to put on record when PS7ISE_DEBUG is set - the mode it switched to and the
    colour it pinned the script pane's default text to - then photographs the result.
    The completion list is a child of the script pane; a test cannot type into that pane, so it is
    shown by a menu command that only answers while the debug switch is on, and read back the same
    way: the log says how many matches it built, the photo shows the list.
.EXAMPLE
    .\harness\test_theme_completion.ps1
    .\harness\test_theme_completion.ps1 -Exe dist\PS7_ISE.exe
#>
param(
    [string]$Exe = 'dist\PS7_ISE.exe',
    [int]$Settle = 1000
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root $Exe
if (-not (Test-Path $exe)) { throw "No executable at $exe - run build.ps1 first." }

$shot = Join-Path $env:TEMP 'ps7ise-theme-completion.png'
Remove-Item $shot, "$env:TEMP\ps7ise.log", "$env:TEMP\ps7ise-inject.txt" -ErrorAction SilentlyContinue
Get-Process PS7_ISE, PowerShellEngineHost -ErrorAction SilentlyContinue | Stop-Process -Force

# A script to sit in the pane so the completion list has a word to complete against the real one.
$scriptText = 'function Show-It { Write-Host "hello" }; Get-'
$target = Join-Path $env:TEMP 'ps7ise-theme-script.ps1'
Set-Content -Path $target -Value $scriptText -NoNewline -Encoding ASCII

Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class Shot {
    public delegate bool EnumProc(IntPtr h, IntPtr l);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr l);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT rc);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("gdi32.dll")] public static extern int BitBlt(IntPtr dc, int x, int y, int w, int h, IntPtr src, int sx, int sy, uint rop);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    public static IntPtr ForProcess(uint p) {
        var f = IntPtr.Zero;
        EnumWindows((h, l) => {
            if (!IsWindowVisible(h)) { return true; }
            uint pid; GetWindowThreadProcessId(h, out pid);
            if (pid != p) { return true; }
            var t = new StringBuilder(256); GetWindowTextW(h, t, 256);
            if (t.ToString().Contains("PowerShell 7 ISE")) { f = h; return false; }
            return true; }, IntPtr.Zero);
        return f;
    }
}
'@

# Prints the window's own surface. Good for the panes, but the completion list is a child *of* the
# script pane, not of the top window, so PrintWindow on the top window never paints it: a
# grandchild the print message does not reach.
function Save-Printed([IntPtr]$window, [string]$path) {
    $rect = New-Object 'Shot+RECT'
    [void][Shot]::GetWindowRect($window, [ref]$rect)
    $w = $rect.Right - $rect.Left; $h = $rect.Bottom - $rect.Top
    if ($w -le 0 -or $h -le 0) { Write-Warning "window is ${w}x${h}"; return }
    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $g = [System.Drawing.Graphics]::FromImage($bmp); $hdc = $g.GetHdc()
    [void][Shot]::PrintWindow($window, $hdc, 2)
    $g.ReleaseHdc($hdc); $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png); $g.Dispose(); $bmp.Dispose()
}

# BitBlts what is actually on screen at the window's position, so a floating list box the program
# raised over a pane is caught the way a user sees it: on the screen.
function Save-Screen([IntPtr]$window, [string]$path) {
    $rect = New-Object 'Shot+RECT'
    [void][Shot]::GetWindowRect($window, [ref]$rect)
    $w = $rect.Right - $rect.Left; $h = $rect.Bottom - $rect.Top
    if ($w -le 0 -or $h -le 0) { Write-Warning "window is ${w}x${h}"; return }
    $screen = [Shot]::GetDC([IntPtr]::Zero)
    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $g = [System.Drawing.Graphics]::FromImage($bmp); $hdc = $g.GetHdc()
    [void][Shot]::BitBlt($hdc, 0, 0, $w, $h, $screen, $rect.Left, $rect.Top, 0x00CC0020)
    $g.ReleaseHdc($hdc)
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    [void][Shot]::ReleaseDC([IntPtr]::Zero, $screen)
    $g.Dispose(); $bmp.Dispose()
}

$env:PS7ISE_DEBUG = '1'
$env:PS7ISE_INJECT = '1'
$script:passed = 0
$script:failed = 0

function Check([string]$what, [bool]$ok, [string]$detail = '') {
    if ($ok) { $script:passed++; Write-Host "  ok   $what" -ForegroundColor Green; return }
    $script:failed++
    Write-Host "  FAIL $what  $detail" -ForegroundColor Red
}

function Send([string]$keys) {
    Set-Content -Path "$env:TEMP\ps7ise-inject.txt" -Value $keys -NoNewline -Encoding ASCII
    Start-Sleep -Milliseconds $Settle
}

function LastThemeLine {
    @((Get-Content "$env:TEMP\ps7ise.log" -ErrorAction SilentlyContinue) | Where-Object { $_ -like 'theme:*' }) | Select-Object -Last 1
}
function LastEditorFg {
    @((Get-Content "$env:TEMP\ps7ise.log" -ErrorAction SilentlyContinue) | Where-Object { $_ -like 'editor default fg*' }) | Select-Object -Last 1
}
function LastDemo {
    @((Get-Content "$env:TEMP\ps7ise.log" -ErrorAction SilentlyContinue) | Where-Object { $_ -like 'completion demo*' }) | Select-Object -Last 1
}

Write-Host "== starting $exe with $target" -ForegroundColor Cyan
$proc = Start-Process -FilePath $exe -ArgumentList "`"$target`"" -PassThru
try {
    $ready = $false
    foreach ($i in 1..40) {
        Start-Sleep -Milliseconds 500
        if ((Get-Content "$env:TEMP\ps7ise.log" -ErrorAction SilentlyContinue) -match 'engine started') { $ready = $true; break }
    }
    if (-not $ready) { throw "the engine never reported ready; see $env:TEMP\ps7ise.log" }
    Start-Sleep -Milliseconds 1500
    $window = [Shot]::ForProcess([uint32]$proc.Id)
    if ($window -eq [IntPtr]::Zero) { throw "no window for pid $($proc.Id)" }

    Write-Host "`n-- View > Dark mode, then paint the pane" -ForegroundColor Yellow
    Send '{MENU:61}'
    Send '{MENU:63}'
    $fg = LastEditorFg
    $theme = LastThemeLine
    Check 'the pane was switched to dark' ([bool]($theme -like 'theme: dark*')) ($theme)
    Check 'the pane''s default text is light in dark mode' ($fg -like 'editor default fg [1-9a-f]*' -and $fg -notlike '*000000*') ($fg)
    Save-Printed $window (Join-Path $env:TEMP 'ps7ise-dark.png')

    Write-Host "`n-- View > Light mode, then paint the pane" -ForegroundColor Yellow
    Send '{MENU:60}'
    Send '{MENU:63}'
    $fg2 = LastEditorFg
    Check 'the pane was switched to light' ([bool]((LastThemeLine) -like 'theme: light*')) (LastThemeLine)
    Check 'the pane''s default text is black in light mode' ($fg2 -like 'editor default fg 000000*') ($fg2)
    Save-Printed $window (Join-Path $env:TEMP 'ps7ise-light.png')

    Write-Host "`n-- Back to dark and show the completion list" -ForegroundColor Yellow
    Send '{MENU:61}'
    Send '{MENU:63}'
    $demo = LastDemo
    $shown = if ($demo -match 'completion demo: (\d+) matches') { [int]$Matches[1] } else { -1 }
    Check 'the completion list built against the real command word' ($shown -gt 0) ($demo)
    Save-Screen $window $shot
}
finally {
    Write-Host "`n== $script:passed passed, $script:failed failed" -ForegroundColor Cyan
    Write-Host "screenshots: $env:TEMP\ps7ise-dark.png, ps7ise-light.png, $shot" -ForegroundColor DarkGray
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    Get-Process PowerShellEngineHost -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
}
if ($script:failed -gt 0) { exit 1 }
