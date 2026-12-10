<#
.SYNOPSIS
Copies the background-job host out of your own PowerShell 7 install into this application's folder.

.DESCRIPTION
A background job is a second PowerShell: Start-Job starts `$PSHome\pwsh`, and `$PSHome` is the folder
holding this application's engine and cannot be redirected. The application ships the PowerShell SDK
libraries it hosts and does not redistribute Microsoft's PowerShell application, so a fresh folder has
no `pwsh` and `Start-Job` says so at every launch.

This script closes the gap without shipping anything. You install PowerShell from Microsoft, you run
this, and it copies the files the job host needs that this folder does not already have - about 420
files, roughly 27 MB - and then starts a real background job as proof. Anything that fails is deleted
again, so a folder where jobs do not work is never left looking as though they do.

Two rules, both learned the hard way:

* The install must be **framework-dependent**. A self-contained one carries coreclr and hostfxr, and
  those in an application folder make every .NET program in it look for its runtime there instead of
  in the machine-wide install - including this application's own engine, which would then refuse to
  start. The script refuses such an install rather than break the application. `dotnet tool install
  PowerShell` gives a framework-dependent one; so do Microsoft's `.deb`, `.rpm` and macOS `.pkg`.

* Existing files are **never overwritten**. The engine's assemblies come from the SDK package this
  build was published against; replacing them with a copy from a different build is a way to get a
  job host that starts and then fails in ways nobody could diagnose from here.

.PARAMETER From
The folder of the PowerShell install to copy from. Defaults to wherever `pwsh` is found, then the
standard install locations.

.PARAMETER Check
Report the plan and change nothing.

.PARAMETER Disable
Delete exactly the files this script copied, listed in enable-jobs.copied.txt.

.PARAMETER AllowVersionMismatch
Copy anyway when the installed PowerShell is not the version this build was made against, and let the
job at the end of the script decide whether the combination works.

.EXAMPLE
.\enable-jobs.ps1 -Check
#>
[CmdletBinding()]
param(
    [string]$From,
    [switch]$Check,
    [switch]$Disable,
    [switch]$AllowVersionMismatch
)

$ErrorActionPreference = 'Stop'

$app = Split-Path -Parent $MyInvocation.MyCommand.Path
$manifest = Join-Path $app 'enable-jobs.copied.txt'

if ($Disable) {
    if (-not (Test-Path $manifest)) { throw "Nothing was copied here: no $(Split-Path -Leaf $manifest)" }
    $kept = 0
    foreach ($rel in Get-Content $manifest) {
        $target = Join-Path $app $rel
        if (Test-Path $target) { Remove-Item $target -Force; $kept++ }
    }
    Remove-Item $manifest -Force
    Write-Host "Removed $kept files. Start-Job is unavailable again." -ForegroundColor Green
    exit 0
}

# The version the engine was published against, read from the payload rather than restated here.
$depsPath = Join-Path $app 'PowerShellEngineHost.deps.json'
if (-not (Test-Path $depsPath)) {
    throw "No PowerShellEngineHost.deps.json in $app - run this from the folder that holds PS7_ISE."
}
$pin = ([regex]::Match((Get-Content $depsPath -Raw), '"System\.Management\.Automation/([0-9.]+)"')).Groups[1].Value
if (-not $pin) { throw "Could not read the PowerShell version from $depsPath" }

if (-not $From) {
    # Ask the pwsh a person already has where its own install is. $PSHome is the folder holding
    # pwsh.dll on every platform, which is the only way to find the two common installs that are not
    # folders: /usr/bin/pwsh, a symlink into Microsoft's, and dotnet tool install --global PowerShell,
    # whose ~/.dotnet/tools holds a shim while the files sit under .store. Probing the parent of the
    # PATH hit finds neither, and off Windows that meant this script reported no PowerShell installed.
    $onPath = (Get-Command pwsh, pwsh.exe -ErrorAction SilentlyContinue | Select-Object -First 1).Source
    if ($onPath) {
        $From = ((& $onPath -NoProfile -NonInteractive -Command '$PSHome' 2>$null) | Select-Object -First 1)
    }
    if (-not $From) {
        $candidates = @("${env:ProgramFiles}\PowerShell\$pin", "${env:ProgramFiles}\PowerShell\7",
                        # Microsoft's own packages off Windows, the list enable-jobs.sh carries.
                        '/opt/microsoft/powershell/' + $pin, '/opt/microsoft/powershell/7',
                        '/usr/local/microsoft/powershell/7', '/opt/powershell',
                        '/opt/homebrew/share/powershell/7', '/opt/homebrew/share/powershell')
        foreach ($c in $candidates) {
            if ($c -and (Test-Path (Join-Path $c 'pwsh.dll'))) { $From = $c; break }
        }
    }
}
if (-not $From) {
    throw @"
No PowerShell 7 found. Install PowerShell $pin from
https://learn.microsoft.com/powershell/scripting/install/installing-powershell and run this again, or
leave background jobs unused - everything else here works without one.
"@
}

$srcPwsh = Join-Path $From 'pwsh.dll'
if (-not (Test-Path $srcPwsh)) { throw "$From has no pwsh.dll - that is not a PowerShell 7 install folder." }
# Relative paths are cut out of the source below, so it has to be a full path with no trailing slash.
$From = (Get-Item $From).FullName.TrimEnd('\', '/')

# The self-contained marker. An apphost with includedFrameworks expects the runtime next to it, so
# those files are in the install and would be copied; the fix is to refuse the install, not to pick
# through its files.
$rcPath = Join-Path $From 'pwsh.runtimeconfig.json'
if (-not (Test-Path $rcPath)) { throw "$From has no pwsh.runtimeconfig.json - that is not a PowerShell 7 install folder." }
if ((Get-Content $rcPath -Raw) -match 'includedFrameworks') {
    throw @"
$From is a self-contained PowerShell: it carries its own .NET runtime, and copying that into $app
would stop this application's own engine from starting (a runtime loader in an application folder
redirects every .NET program in it away from the machine-wide install).

Get a framework-dependent PowerShell of the same version instead:
    dotnet tool install --global PowerShell --version $pin
and run this again, or point -From at one.
"@
}

# Ask the program rather than the file resource: pwsh.exe's ProductVersion carries the build SHA
# appended to the number, which makes a comparison like this one read as nonsense. Warnings can
# arrive alongside the number, so the version is picked out of the output rather than compared to it.
# Named without an extension on purpose: the install is pwsh.exe on Windows and pwsh elsewhere, and
# the call operator resolves the extension on Windows, so one spelling reaches both. (Microsoft's own
# installs ship no pwsh.exe off Windows, so appending it there is a CommandNotFound.)
$raw = & (Join-Path $From 'pwsh') -NoProfile -NonInteractive -Command '$PSVersionTable.PSVersion.ToString()' 2>&1
$found = ($raw | Where-Object { $_ -match '^\d+\.\d+' } | Select-Object -First 1)
if (-not $found) {
    # Names what the install itself asks for, read from its runtimeconfig, rather than a table of
    # which PowerShell version needs which .NET - that table goes stale every release.
    $fw = ([regex]::Match((Get-Content $rcPath -Raw), '"version"\s*:\s*"([0-9.]+)"')).Groups[1].Value
    throw @"
$From\pwsh did not run: $(( $raw | Select-Object -First 2) -join ' ')

A framework-dependent PowerShell needs the shared .NET runtime it was built for, and this one asks for
.NET $fw. Install that runtime, or point -From at a PowerShell that does start.
"@
}
if ($found -ne $pin -and -not $AllowVersionMismatch) {
    throw "That install is PowerShell $found and this build was made against $pin. Install $pin, point -From at a $pin install, or pass -AllowVersionMismatch to let the job at the end of this script decide."
}

# Never let a runtime loader in, whatever the runtimeconfig said: it is matched on the file's name,
# not its path, so a loader nested in a subfolder is stopped too.
$blocked = '^(hostfxr|hostpolicy|coreclr|System\.Private\.CoreLib)\.(dll|so|dylib)$'
$todo = @(Get-ChildItem $From -Recurse -File | Where-Object {
    $rel = $_.FullName.Substring($From.Length).TrimStart('\', '/')
    $_.Name -notmatch $blocked -and -not (Test-Path (Join-Path $app $rel))
})
$bytes = [math]::Round((($todo | Measure-Object Length -Sum).Sum) / 1MB, 1)

Write-Host "PowerShell $found from $From -> $app" -ForegroundColor Yellow
Write-Host "$($todo.Count) files missing from this folder, $bytes MB"
if ($Check) { Write-Host '(-Check: nothing copied)'; exit 0 }
if (-not $todo) { Write-Host 'Already complete.'; exit 0 }

$copied = @()
try {
    foreach ($f in $todo) {
        $rel = $f.FullName.Substring($From.Length).TrimStart('\', '/')
        $dst = Join-Path $app $rel
        New-Item -ItemType Directory -Force (Split-Path -Parent $dst) | Out-Null
        Copy-Item $f.FullName $dst
        $copied += $rel
    }
    Set-Content -Path $manifest -Value $copied -Encoding UTF8

    # The proof is a job that runs, not a version string. A copy whose System.Management.Automation
    # fails to initialise still answers $PSVersionTable with a usage banner, which is how an earlier
    # version of this script was fooled into reporting success over a host that could not start.
    $result = & (Join-Path $app 'pwsh') -NoProfile -NonInteractive -Command `
        '(Start-Job { 21 * 2 } | Receive-Job -Wait -AutoRemoveJob)' 2>&1
    if ($LASTEXITCODE -ne 0 -or ($result -join ' ') -notmatch '\b42\b') {
        throw "the copied host could not run a background job: $($result -join ' ')"
    }

    Write-Host "Start-Job is enabled: PowerShell $found, $($copied.Count) files added." -ForegroundColor Green
    Write-Host 'Restart PS7 ISE for the console to stop warning about background jobs.'
    Write-Host "To undo: .\enable-jobs.ps1 -Disable"
}
catch {
    foreach ($rel in $copied) { Remove-Item (Join-Path $app $rel) -Force -ErrorAction SilentlyContinue }
    Remove-Item $manifest -Force -ErrorAction SilentlyContinue
    if ($_.Exception.Message -match 'access is denied') {
        Write-Host "Could not write to $app - if it is under Program Files, run this elevated." -ForegroundColor Red
    }
    throw "Not enabled: $($_.Exception.Message)  (everything copied has been removed)"
}
