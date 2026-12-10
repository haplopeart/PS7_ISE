<#
.SYNOPSIS
    Builds PS7 ISE: the .NET engine that hosts PowerShell 7, then the Rust front-end.

.DESCRIPTION
    Everything lands in .\dist, which is the folder you copy or zip:

        dist\PS7_ISE.exe                      the front-end
        dist\PowerShellEngineHost.exe         the engine PS7_ISE.exe starts and talks to
        dist\System.Management.Automation.dll the PowerShell 7 engine
        dist\Modules\                         the PowerShell modules $PSHome expects

    The engine is published with a flat layout for the machine running the script, because
    PowerShell derives $PSHome, and therefore $PSModulePath, from the folder that
    contains System.Management.Automation.dll. Without a Modules folder next to it the
    bundled cmdlets cannot load.

    It builds for the host - win-x64, linux-x64/arm64, osx-x64/arm64 - and not for anything
    else: the .NET apphost and the Rust binary are not portable, so a Linux payload is
    published on Linux and a macOS one on macOS. CI runs this same script per OS.

    Which PowerShell you get is decided by the Microsoft.PowerShell.SDK package version in
    PowerShellEngineHost\PowerShellEngineHost\PowerShellEngineHost.csproj. It needs the
    .NET runtime of the same generation on the machine (.NET 10 for PowerShell 7.6);
    -SelfContained puts that runtime in dist instead.
#>

[CmdletBinding()]
param(
    [string]$OutDir = 'dist',
    [switch]$SkipEngine,
    [switch]$SkipFrontEnd,
    # Bundle the .NET runtime into dist instead of requiring it on the machine.
    [switch]$SelfContained,
    # Rebuild without raising the patch number: for a repeat build of what is already there.
    [switch]$SkipVersionBump,
    # Also package the payload into PS7ISE-Setup.exe with NSIS. Needs makensis.
    [switch]$Installer,
    # Write artifacts\PS7ISE-<version>-<rid>.tar.gz, and ps7ise_<version>_<arch>.deb on Linux.
    [switch]$Package
)

$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$dist = Join-Path $root $OutDir

# The host decides everything: which RID to publish for, what the two executables are called,
# and which of the SDK's two Modules folders to flatten. RuntimeInformation rather than $IsWindows
# because this script still has to run under Windows PowerShell 5.1.
$Net = [System.Runtime.InteropServices.RuntimeInformation]
$OnWindows = $Net::IsOSPlatform([System.Runtime.InteropServices.OSPlatform]::Windows)
$Arch = if ($Net::OSArchitecture -eq 'Arm64') { 'arm64' } else { 'x64' }
$Rid = if ($OnWindows) { "win-$Arch" }
elseif ($Net::IsOSPlatform([System.Runtime.InteropServices.OSPlatform]::OSX)) { "osx-$Arch" }
else { "linux-$Arch" }
$ExeName = if ($OnWindows) { 'PS7_ISE.exe' } else { 'PS7_ISE' }
$EngineName = if ($OnWindows) { 'PowerShellEngineHost.exe' } else { 'PowerShellEngineHost' }

# Self-contained is the default off Windows rather than an option: a framework-dependent engine
# looks for Microsoft.NETCore.App in /usr/share/dotnet or DOTNET_ROOT, most machines - and every
# CI runner - have neither, and the version has to be the one PowerShell 7.6 was built against, so
# a box with only .NET 11 cannot run it either. Pass -SelfContained:`$false to build the thin one.
if (-not $OnWindows -and -not $PSBoundParameters.ContainsKey('SelfContained')) { $SelfContained = $true }

# Version policy: the package version in Cargo.toml is the one number, and every rebuild of
# the exe raises its third digit. main.rs puts it in the title bar through CARGO_PKG_VERSION,
# build.rs writes it into the exe's version resource so Explorer's Properties sheet agrees,
# and the engine is published with the same three numbers. It is raised before anything is
# compiled so the engine and the front-end can never disagree.
function Set-BuildVersion {
    param(
        [Parameter(Mandatory)][string]$Manifest,
        [switch]$Bump
    )

    $text = Get-Content $Manifest -Raw
    # The first bare `version = "x.y.z"` in the file is the package's own: dependencies
    # write `name = { version = ... }`, which does not start the line.
    $found = [regex]::Match($text, '(?m)^version = "(\d+)\.(\d+)\.(\d+)"')
    if (-not $found.Success) { throw "No package version found in $Manifest" }

    $major = $found.Groups[1].Value
    $minor = $found.Groups[2].Value
    $patch = $found.Groups[3].Value
    if ($Bump) { $patch = ([int]$patch + 1).ToString() }
    $version = "$major.$minor.$patch"

    if ($Bump) {
        $line = "version = `"$version`""
        $text = $text.Remove($found.Index, $found.Length).Insert($found.Index, $line)
        # Without a byte order mark: cargo reads the manifest as plain UTF-8.
        [IO.File]::WriteAllText($Manifest, $text, (New-Object System.Text.UTF8Encoding($false)))
    }
    return $version
}

$Version = Set-BuildVersion -Manifest (Join-Path $root 'Cargo.toml') -Bump:(-not $SkipVersionBump)
# Each property in its own parentheses: the comma binds tighter than +, so a bare
# `'-p:Version=' + $Version, ...` hands dotnet one long argument instead of three.
$assemblyInfo = @(
    ('-p:Version=' + $Version),
    ('-p:AssemblyVersion=' + $Version),
    ('-p:FileVersion=' + $Version)
)

# Reported in the build log; the csproj remains the one place that pins the version.
$csproj = Join-Path $root 'PowerShellEngineHost\PowerShellEngineHost\PowerShellEngineHost.csproj'
$PowerShellVersion = 'unknown'
if (Test-Path $csproj) {
    $match = Select-String -Path $csproj -Pattern '<PowerShellVersion>(.+)</PowerShellVersion>' |
        Select-Object -First 1
    if ($match) { $PowerShellVersion = $match.Matches[0].Groups[1].Value }
}

Write-Host "== PS7 ISE $Version build -> $dist ($Rid)" -ForegroundColor Cyan

# cargo and dotnet write progress and warnings to standard error, which
# $ErrorActionPreference = 'Stop' would report as a failure of the script itself. Their
# exit code is the real signal, so the tools run with the preference relaxed.
function Invoke-Tool {
    param(
        [Parameter(Mandatory)][string]$Exe,
        [string[]]$Arguments = @()
    )
    $previous = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try { & $Exe @Arguments } finally { $ErrorActionPreference = $previous }
}

if (-not $SkipEngine) {
    Write-Host "-- Publishing PowerShellEngineHost (PowerShell $PowerShellVersion)" -ForegroundColor Yellow
    $project = Join-Path $root 'PowerShellEngineHost\PowerShellEngineHost\PowerShellEngineHost.csproj'

    # dotnet publish never removes anything, so a folder published with an older PowerShell
    # would keep that version's assemblies and modules side by side with the new ones.
    # dist also holds the front-end and the job host, which must survive.
    #
    # The pwsh.* files are not published by anything: the SDK package ships no job host, so they
    # only exist if someone copied a real PowerShell 7 install's into dist. They are kept across a
    # rebuild because they are what $PSHome needs for Start-Job to find a host, and a build into
    # another folder (-OutDir) picks them up from ./dist rather than losing them.
    $keep = @(
        $ExeName,
        ('pwsh' + $(if ($OnWindows) { '.exe' } else { '' })),
        'pwsh.dll', 'pwsh.deps.json', 'pwsh.runtimeconfig.json'
    )
    $committed = Join-Path $root 'dist'
    $stashDir = Join-Path ([IO.Path]::GetTempPath()) ('ps7ise-stash-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $stashDir -Force | Out-Null
    
    foreach ($name in $keep) {
        $path = Join-Path $dist $name
        if (Test-Path $path) { Move-Item $path $stashDir -Force }
    }

    if (Test-Path $dist) {
        Remove-Item (Join-Path $dist '*') -Recurse -Force
    }

    try {
        if ($SelfContained) {
            # Carries the .NET runtime in dist, so the folder runs anywhere; costs ~200 MB.
            Invoke-Tool dotnet (@('publish', $project, '-c', 'Release', '-o', $dist,
                '-r', $Rid, '--self-contained', 'true', '--nologo') + $assemblyInfo)
        } else {
            # RID-specific but framework-dependent: that is what produces the apphost plus a flat
            # layout without bundling the runtime. The RID has to be passed here - the csproj
            # default is only a default for the OS it happens to be edited on.
            Invoke-Tool dotnet (@('publish', $project, '-c', 'Release', '-o', $dist,
                '-r', $Rid, '--self-contained', 'false', '--nologo') + $assemblyInfo)
        }
        if ($LASTEXITCODE -ne 0) { throw "dotnet publish failed with exit code $LASTEXITCODE" }
    } finally {
        foreach ($file in Get-ChildItem $stashDir -File) {
            Move-Item $file.FullName (Join-Path $dist $file.Name) -Force
        }
        Remove-Item $stashDir -Recurse -Force

        # Whatever the stash could not supply comes from the committed payload, so a build
        # into a fresh folder still ends up able to run background jobs.
        foreach ($name in $keep) {
            $path = Join-Path $dist $name
            if (-not (Test-Path $path)) {
                $source = Join-Path $committed $name
                if ($source -ne $path -and (Test-Path $source)) {
                    Copy-Item $source $path -Force
                    Write-Host "   job host: $name from dist" -ForegroundColor DarkGray
                }
            }
        }
    }

    # A payload folder built without the front end - `-SelfContained -OutDir dist-setup` - is a
    # packaging run, not a front-end run, and it must not keep the PS7_ISE.exe that an older run left
    # lying in it: that is how an installer came to carry an exe two versions behind its own engine.
    # The committed dist holds the one that was just built, so it is taken from there. The version
    # resource of the file is what to check this against, not its name.
    if ($SkipFrontEnd) {
        $source = Join-Path $committed $ExeName
        $path = Join-Path $dist $ExeName
        if ($source -ne $path -and (Test-Path $source)) {
            Copy-Item $source $path -Force
            Write-Host "   front end: $ExeName taken from dist" -ForegroundColor DarkGray
        }
    }

    # The SDK package keeps the modules under runtimes\<rid>\lib\<framework>\Modules, but a
    # RID-specific publish flattens only assemblies. PowerShell looks for them in
    # $PSHome\Modules - next to System.Management.Automation.dll - so copy them there.
    # The runtimes folder itself is left in place: depending on how the assembly is
    # resolved it may be used instead of the flat copy, and it holds the same Modules.
    # The framework directory is matched rather than named because it follows the
    # PowerShell release (net8.0 for 7.4, net9.0 for 7.5, net10.0 for 7.6).
    # runtimes\win and runtimes\unix both carry a Modules folder: the win one holds the
    # Windows-only modules (the Cim and ScheduledJob cmdlets and friends), the unix one the
    # portable subset. Flatten the one that matches the host, or the engine is handed modules
    # for the wrong OS.
    $prefer = if ($OnWindows) { 'win' } else { 'unix' }
    $nested = Get-ChildItem (Join-Path $dist 'runtimes') -Directory -Recurse -Filter 'Modules' |
        Where-Object { $_.Parent.Name -like 'net*' } |
        Sort-Object { if ($_.FullName.Replace('\', '/') -match "/runtimes/$prefer/") { 0 } else { 1 } } |
        Select-Object -First 1
    if ($nested) {
        $target = Join-Path $dist 'Modules'
        if (-not (Test-Path $target)) { New-Item -ItemType Directory -Path $target | Out-Null }
        Copy-Item (Join-Path $nested.FullName '*') $target -Recurse -Force
        Write-Host "   modules: $($nested.FullName)" -ForegroundColor DarkGray
    } else {
        Write-Warning 'No Modules folder in the publish output - cmdlets may not load.'
    }

    # ref/ is compile-time only.
    $path = Join-Path $dist 'ref'
    if (Test-Path $path) { Remove-Item $path -Recurse -Force }
}

if (-not $SkipFrontEnd) {
    Write-Host "-- Building $ExeName (Rust)" -ForegroundColor Yellow
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        # rustup puts cargo in ~/.cargo/bin on every platform; only the suffix differs.
        $cargoBin = Join-Path (Join-Path $HOME '.cargo') 'bin'
        $cargo = Join-Path $cargoBin ('cargo' + $(if ($OnWindows) { '.exe' } else { '' }))
        if (Test-Path $cargo) { $env:PATH = $cargoBin + [IO.Path]::PathSeparator + $env:PATH }
        else { throw 'cargo was not found - install Rust from https://rustup.rs' }
    }

    Push-Location $root
    try {
        Invoke-Tool cargo @('build', '--release')
        if ($LASTEXITCODE -ne 0) { throw "cargo build failed with exit code $LASTEXITCODE" }
    }
    finally {
        Pop-Location
    }

    $built = Join-Path (Join-Path $root 'target\release') $ExeName
    if (-not (Test-Path $built)) { throw "cargo did not produce $built" }
    Copy-Item $built $dist -Force
}

# The PowerShell 7 install ships hostfxr.dll and hostpolicy.dll, and both the SDK's flat
# publish and the job host's copy of PowerShell bring them into dist. They are the host's own
# runtime loader: sitting in the application folder they make every .NET program there look
# for Microsoft.NETCore.App in that folder instead of in the machine-wide shared directory,
# and a framework-dependent app then dies with "No frameworks were found".
#
# A self-contained publish is the opposite case: it bundles coreclr.dll and friends, and
# refuses to run without hostfxr.dll and hostpolicy.dll in its own folder, so they have to
# stay. Which case this is is read from the engine's runtimeconfig.json - "includedFrameworks"
# is what a self-contained publish writes - rather than from the flag this script was called
# with, so a front-end-only run that did not republish the engine is judged by what is there.
$rc = Join-Path $dist 'PowerShellEngineHost.runtimeconfig.json'
$frameworkDependent = $true
if (Test-Path $rc) {
    $text = (Get-Content $rc -Raw)
    if ($text -match '"includedFrameworks"') { $frameworkDependent = $false }
}
if ($frameworkDependent) {
    # Wildcarded because the loader is named per platform: hostfxr.dll, libhostfxr.so,
    # libhostfxr.dylib. Matching the stem covers all three without a table.
    foreach ($pattern in @('*hostfxr.*', '*hostpolicy.*')) {
        foreach ($file in Get-ChildItem $dist -Filter $pattern -File) {
            try { Remove-Item $file.FullName -Force -ErrorAction Stop }
            catch { Write-Host ("  (could not remove " + $file.Name + ": it is in use)") -ForegroundColor DarkYellow }
        }
    }
} else {
    Write-Host "   self-contained publish: keeping the host loader libraries" -ForegroundColor DarkGray
}

$exe = Join-Path $dist $ExeName
$engine = Join-Path $dist $EngineName
if (-not (Test-Path $exe)) { throw "Missing $exe" }
if (-not (Test-Path $engine)) { throw "Missing $engine - the engine was not published" }

# enable-jobs is how a user gets background jobs: it copies pwsh out of the PowerShell they installed
# from Microsoft into this folder (see JobHost.cs for why nothing here ships a pwsh of its own). It
# belongs to the payload rather than to the repository because the person who needs it has the
# payload - and both variants go in, so a tarball that lands on the wrong OS is still readable.
foreach ($helper in @('enable-jobs.ps1', 'enable-jobs.sh')) {
    Copy-Item (Join-Path $root ('scripts\' + $helper)) $dist -Force
}

# Packaging: a .tar.gz on every platform, plus a .deb on Linux. Both carry the payload this build
# produced and both are named for the platform they were built for, because neither is portable.
# The .deb is the same files with a manifest - no maintainer scripts, deliberately: nothing here
# has to happen at install time, and a postinst that touches groups or systemd units is how a
# third-party package acquires a reputation for helping itself to the machine.
if ($Package) {
    $artifacts = Join-Path $root 'artifacts'
    New-Item -ItemType Directory -Force $artifacts | Out-Null

    $top = "PS7ISE-$Version-$Rid"
    $stage = Join-Path ([IO.Path]::GetTempPath()) $top
    if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
    # An archive should open as one folder rather than as four thousand loose files, and tar's flag
    # for renaming the top entry differs between GNU tar (--transform) and bsdtar (-s), so the
    # portable way to get a folder with the right name is to make one.
    Copy-Item $dist $stage -Recurse

    if (-not (Get-Command tar -ErrorAction SilentlyContinue)) { throw 'tar was not found' }
    $tarball = Join-Path $artifacts ($top + '.tar.gz')
    Write-Host "-- Packaging $tarball" -ForegroundColor Yellow
    Invoke-Tool tar @('-czf', $tarball, '-C', (Split-Path $stage -Parent), $top)
    if ($LASTEXITCODE -ne 0) { throw "tar failed with exit code $LASTEXITCODE" }

    if ($OnWindows) {
        Write-Host '   (a .deb is built on Linux; -Installer builds the Windows setup)' -ForegroundColor DarkGray
    } elseif (Get-Command dpkg-deb -ErrorAction SilentlyContinue) {
        $arch = if ($Arch -eq 'arm64') { 'arm64' } else { 'amd64' }
        # The floor on libc6 is the glibc this machine linked against, not a guess. A binary built
        # on glibc 2.38 references symbols (the __isoc23_* family) that a 2.35 install does not
        # have, so a package that claims otherwise installs and then fails at exec. To widen the
        # range, build on an older distro: that is the only thing that changes the answer.
        $depends = 'libc6, libgcc-s1'
        if (Get-Command ldd -ErrorAction SilentlyContinue) {
            $line = ((Invoke-Tool ldd @('--version') | Select-Object -First 1) + '')
            if ($line -match '(\d+\.\d+)\s*$') { $depends = 'libc6 (>= ' + $Matches[1] + '), libgcc-s1' }
        }
        $sizeKb = [math]::Round(((Get-ChildItem $stage -File -Recurse | Measure-Object Length -Sum).Sum / 1KB))

        $debRoot = Join-Path ([IO.Path]::GetTempPath()) ('ps7ise-deb-' + [Guid]::NewGuid().ToString('N'))
        $control = (Get-Content (Join-Path $root 'packaging\debian\control') -Raw)
        $control = $control.Replace('@VERSION@', $Version).Replace('@ARCH@', $arch).
            Replace('@SIZE@', $sizeKb).Replace('@DEPENDS@', $depends)
        # Written without a BOM and with LF: dpkg reads this file itself, and a stray \r or BOM
        # turns a field into something it cannot parse.
        [IO.Directory]::CreateDirectory((Join-Path $debRoot 'DEBIAN')) | Out-Null
        [IO.File]::WriteAllText((Join-Path $debRoot 'DEBIAN\control'), $control.Replace("`r`n", "`n"),
            (New-Object System.Text.UTF8Encoding($false)))

        New-Item -ItemType Directory -Force (Join-Path $debRoot 'opt\ps7ise') | Out-Null
        Copy-Item (Join-Path $stage '*') (Join-Path $debRoot 'opt\ps7ise') -Recurse -Force
        New-Item -ItemType Directory -Force (Join-Path $debRoot 'usr\bin') | Out-Null
        New-Item -ItemType Directory -Force (Join-Path $debRoot 'usr\share\applications') | Out-Null
        New-Item -ItemType Directory -Force (Join-Path $debRoot 'usr\share\icons\hicolor\256x256\apps') | Out-Null
        Copy-Item (Join-Path $root 'packaging\ps7ise.sh') (Join-Path $debRoot 'usr\bin\ps7ise') -Force
        Copy-Item (Join-Path $root 'packaging\ps7ise.desktop') (Join-Path $debRoot 'usr\share\applications\ps7ise.desktop') -Force
        Copy-Item (Join-Path $root 'packaging\icons\ps7ise.png') (Join-Path $debRoot 'usr\share\icons\hicolor\256x256\apps\ps7ise.png') -Force

        # A payload that came off a Windows share arrives without the executable bit, and nothing
        # in a .deb restores it, so the three files that have to run are set here - and the two
        # that must not be runnable are set the other way, because lintian calls an executable
        # .desktop file and .png a bug, and drvfs hands out 755 for everything.
        foreach ($x in @('opt\ps7ise\PS7_ISE', 'opt\ps7ise\PowerShellEngineHost', 'usr\bin\ps7ise')) {
            $p = Join-Path $debRoot $x
            if (Test-Path $p) { Invoke-Tool chmod @('755', $p) }
        }
        foreach ($x in @('usr\share\applications\ps7ise.desktop',
                         'usr\share\icons\hicolor\256x256\apps\ps7ise.png')) {
            $p = Join-Path $debRoot $x
            if (Test-Path $p) { Invoke-Tool chmod @('644', $p) }
        }

        $deb = Join-Path $artifacts ('ps7ise_' + $Version + '_' + $arch + '.deb')
        Write-Host "-- Packaging $deb" -ForegroundColor Yellow
        # --root-owner-group: the files belong to root in the installed system, and without this
        # they would carry the uid of whoever ran the build.
        Invoke-Tool dpkg-deb @('--build', '--root-owner-group', $debRoot, $deb)
        if ($LASTEXITCODE -ne 0) { throw "dpkg-deb failed with exit code $LASTEXITCODE" }
        Remove-Item $debRoot -Recurse -Force
    } else {
        Write-Host '   dpkg-deb not found - built the tarball only (apt install dpkg-dev)' -ForegroundColor DarkYellow
    }

    Remove-Item $stage -Recurse -Force
}

# The installer has to be built from this script, not by hand, because the version it reports is
# this build's version: a `makensis PS7ISE-Installer.nsi` typed in a terminal packages whatever the
# script's fallback number says, which is a release behind by the next rebuild. Handing the number
# over here is what keeps Add/Remove Programs and the exe's Properties sheet agreeing with the
# title bar of the program inside.
if ($Installer) {
    if (-not $OnWindows) {
        throw '-Installer runs makensis, which builds a Windows setup program. On Linux and macOS ' +
              'the payload folder itself is the deliverable: tar it, or build the .deb (see packaging/).'
    }
    $makensis = Get-Command makensis -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
    if (-not $makensis) {
        foreach ($dir in @("${env:ProgramFiles(x86)}\NSIS", "$env:ProgramFiles\NSIS")) {
            $candidate = Join-Path $dir 'makensis.exe'
            if (Test-Path $candidate) { $makensis = $candidate; break }
        }
    }
    if (-not $makensis) { throw 'makensis was not found - install NSIS, or build PS7ISE-Installer.nsi by hand' }

    Write-Host "-- Packaging $Version (makensis)" -ForegroundColor Yellow
    # The payload is passed absolute: makensis resolves a relative File path against its own working
    # directory, not against the script's, so a relative one only works from the repository root.
    Push-Location $root
    try {
        Invoke-Tool $makensis @("/DVERSION=$Version", "/DPAYLOAD=$dist", (Join-Path $root 'PS7ISE-Installer.nsi'))
        if ($LASTEXITCODE -ne 0) { throw "makensis failed with exit code $LASTEXITCODE" }
    }
    finally {
        Pop-Location
    }
}

Write-Host ''
Write-Host "Built: $exe" -ForegroundColor Green
Write-Host "Run it directly, or copy the whole $OutDir folder: PowerShell 7 runs in $EngineName, so the engine files must stay next to the executable."
