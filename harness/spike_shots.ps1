# Spike screenshot harness (throwaway branch spike/command-pane).
#
# Launches the built app once per command-pane concept and photographs the
# window the way PLATFORMS.md prescribes for Windows: find it by pid, bring it
# to the front, CopyFromScreen its rect. The engine payload must sit next to
# the exe, so the spike exe runs from dist\ with the release exe backed up and
# restored around the run. A locked screen makes CopyFromScreen return black;
# each shot is checked and the script says so when that happens.
#
#   pwsh harness\spike_shots.ps1            # shots into %TEMP%\ps7ise-spike-shots
#
# Build first: cargo build (debug is fine and faster).

param(
    [string]$Exe = (Join-Path (Split-Path $PSScriptRoot -Parent) 'target\debug\PS7_ISE.exe'),
    [string]$Dist = (Join-Path (Split-Path $PSScriptRoot -Parent) 'dist'),
    [string]$Out = (Join-Path $env:TEMP 'ps7ise-spike-shots')
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class Win {
    public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
}
'@

$script:targetPid = 0
$script:foundHwnd = [IntPtr]::Zero
$script:enumCb = [Win+EnumProc]{
    param($hWnd, $lParam)
    $p = 0
    [void][Win]::GetWindowThreadProcessId($hWnd, [ref]$p)
    if ($p -ne $script:targetPid -or -not [Win]::IsWindowVisible($hWnd)) { return $true }
    # The pid alone also matches winit's tiny helper windows; the main window
    # is the one sized like the window (1200x800 at open).
    $rc = New-Object Win+RECT
    if (-not [Win]::GetWindowRect($hWnd, [ref]$rc)) { return $true }
    if (($rc.Right - $rc.Left) -lt 400 -or ($rc.Bottom - $rc.Top) -lt 300) { return $true }
    $script:foundHwnd = $hWnd
    return $false
}

function Find-Window([uint32]$procId) {
    $script:targetPid = $procId
    $script:foundHwnd = [IntPtr]::Zero
    [void][Win]::EnumWindows($script:enumCb, [IntPtr]::Zero)
    return $script:foundHwnd
}

function Shoot([IntPtr]$hwnd, [string]$path) {
    $rect = New-Object Win+RECT
    [void][Win]::GetWindowRect($hwnd, [ref]$rect)
    $w = $rect.Right - $rect.Left
    $h = $rect.Bottom - $rect.Top
    if ($w -lt 400 -or $h -lt 300) {
        Write-Warning "window rect is ${w}x${h} - not the main window"
        return $false
    }
    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($rect.Left, $rect.Top, 0, 0, [System.Drawing.Size]::new($w, $h))
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose()
    $bmp.Dispose()
    $true
}

function Test-NotBlank([string]$path) {
    $bmp = [System.Drawing.Bitmap]::FromFile($path)
    try {
        # A desktop or a locked screen behind a window is near-uniform; real
        # window content is not. Sample a grid and count distinct colours.
        $seen = @{}
        for ($y = 0; $y -lt 10; $y++) {
            for ($x = 0; $x -lt 10; $x++) {
                $px = $bmp.GetPixel(
                    [int](($bmp.Width - 1) * $x / 9),
                    [int](($bmp.Height - 1) * $y / 9)
                )
                $seen[$px.ToArgb()] = $true
            }
        }
        $seen.Count -ge 5
    } finally {
        $bmp.Dispose()
    }
}

$modes = @(
    @{ Name = 'baseline'; Spike = '' },
    @{ Name = 'term-tab'; Spike = 'term-tab' },
    @{ Name = 'term-split'; Spike = 'term-split' },
    @{ Name = 'term-replace'; Spike = 'term-replace' },
    @{ Name = 'picker'; Spike = 'picker' },
    @{ Name = 'records'; Spike = 'records' }
)

if (-not (Test-Path $Exe)) { throw "no build at $Exe - run cargo build first" }
$distExe = Join-Path $Dist 'PS7_ISE.exe'
if (-not (Test-Path $distExe)) { throw "no dist payload at $Dist" }
New-Item -ItemType Directory -Force -Path $Out | Out-Null

$backup = "$distExe.spike-bak"
Copy-Item $distExe $backup -Force
try {
    Copy-Item $Exe $distExe -Force
    foreach ($m in $modes) {
        $env:PS7ISE_SPIKE = $m.Spike
        $proc = Start-Process -FilePath $distExe -PassThru
        try {
            $hwnd = [IntPtr]::Zero
            foreach ($i in 1..30) {
                Start-Sleep -Milliseconds 500
                $hwnd = Find-Window ([uint32]$proc.Id)
                if ($hwnd -ne [IntPtr]::Zero) { break }
            }
            if ($hwnd -eq [IntPtr]::Zero) { Write-Warning "$($m.Name): no window appeared"; continue }
            [void][Win]::SetForegroundWindow($hwnd)
            Start-Sleep -Seconds 6   # the engine banner lands and the window settles
            $path = Join-Path $Out "$($m.Name).png"
            if (-not (Shoot $hwnd $path)) { continue }
            if (Test-NotBlank $path) {
                Write-Host "shot $($m.Name).png"
            } else {
                Write-Warning "$($m.Name): the shot is black - the screen was probably locked"
            }
        } finally {
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
            Get-Process PowerShellEngineHost -ErrorAction SilentlyContinue |
                Stop-Process -Force -ErrorAction SilentlyContinue
            Start-Sleep -Milliseconds 800
        }
    }
} finally {
    Copy-Item $backup $distExe -Force
    Remove-Item $backup -Force
    $env:PS7ISE_SPIKE = ''
    Write-Host "shots in $Out; dist\PS7_ISE.exe restored" -ForegroundColor DarkGray
}