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
    # Also package the payload into an MSIX for the Microsoft Store with makeappx. Needs the Windows SDK.
    # The Store signs it, so this is the one Windows channel that asks for no certificate.
    [switch]$Msix,
    # Write artifacts\PS7ISE-<version>-<rid>.tar.gz; on Linux also the .deb, the .rpm and the
    # .AppImage, and on macOS the .app bundle carried by a .dmg - each by its own tooling (a missing
    # tool says so and is skipped, it is not an error).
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

# The package's name is a flavour, not a constant. main ships `ps7ise`; the Test branch ships a build
# that has to install *beside* the release rather than on top of it, and a Linux package has no
# side-by-side story unless its name, its folder, its command and its desktop entry all differ -
# install a second version of one package name and the package manager replaces the first, whatever
# the version numbers say. packaging/flavor.md is the explanation; this is the only place it is read.
$Flavor = 'release'
$flavorFile = Join-Path $root 'packaging\flavor'
if (Test-Path $flavorFile) {
    $Flavor = (((Get-Content $flavorFile -TotalCount 1) -join '') -replace '\s', '').ToLowerInvariant()
    if ($Flavor -ne 'release' -and $Flavor -ne 'test') {
        throw "packaging/flavor says '$Flavor'; it must say release or test"
    }
}
$IsTestFlavor = $Flavor -eq 'test'
$PkgName = if ($IsTestFlavor) { 'ps7ise-test' } else { 'ps7ise' }
# What a file name carries between the version and the platform, so a test single-file AppImage cannot
# be mistaken for a release one sitting in the same Downloads folder. The .deb and .rpm already say it
# in the package name; the tarballs do not, because they carry no name that the system records.
$NameTag = if ($IsTestFlavor) { '-test' } else { '' }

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

# The three files that name the package - launcher, desktop entry, icon - gathered in one folder with
# the flavour applied to the two text ones. They live in packaging/ as the release flavour's, spelled
# out so a person can read them and desktop-file-validate can check them as they are; a test build
# rewrites the three tokens that name the package rather than keeping a second copy of each file, which
# is the kind of copy that drifts.
#
# Written without a BOM and with LF: dpkg parses the desktop entry itself, and the launcher runs under
# /bin/sh, where a trailing \r is a syntax error rather than a detail.
function Write-PackageBrand {
    param([string]$Dest)
    New-Item -ItemType Directory -Force $Dest | Out-Null
    $enc = New-Object System.Text.UTF8Encoding($false)
    foreach ($name in @('ps7ise.sh', 'ps7ise.desktop')) {
        $text = Get-Content (Join-Path $root ('packaging\' + $name)) -Raw
        if ($IsTestFlavor) {
            $text = $text.Replace('Exec=ps7ise ', "Exec=$PkgName ").
                          Replace('Icon=ps7ise', "Icon=$PkgName").
                          Replace('/opt/ps7ise/', "/opt/$PkgName/")
            # A launcher shows the Name and nothing else, so a tester who has both installed is choosing
            # between two entries that read the same. Windows says which is which in Add/Remove Programs;
            # this is that sentence in the menu.
            $text = $text -replace '(?m)^Name=.*$', "Name=PS7 ISE (PowerShell $PowerShellVersion engine)"
        }
        [IO.File]::WriteAllText((Join-Path $Dest $name), $text.Replace("`r`n", "`n"), $enc)
    }
    Copy-Item (Join-Path $root 'packaging\icons\ps7ise.png') (Join-Path $Dest 'ps7ise.png') -Force
    return $Dest
}

# The .rpm, built by rpm's own tool over the same staged folder the .deb used. Fedora spells the weak
# dependencies differently - vulkan-loader where Debian has libvulkan1 - which is why that list is the
# spec's and not control's. Nothing here hand-rolls the format: a package assembled without rpmbuild is
# one rpm cannot verify.
function Build-Rpm {
    param([string]$Stage, [string]$Brand, [string]$Artifacts)
    $rpmArch = if ($Arch -eq 'arm64') { 'aarch64' } else { 'x86_64' }
    $spec = (Get-Content (Join-Path $root 'packaging\rpm\ps7ise.spec') -Raw).
        Replace('@PACKAGE@', $PkgName).Replace('@VERSION@', $Version).Replace('@RPMARCH@', $rpmArch).
        Replace('@REQUIRES@', 'Recommends: vulkan-loader, mesa-vulkan-drivers, xdg-desktop-portal, zenity')

    # _topdir is this build's own folder: rpmbuild defaults to ~/rpmbuild and reuses what it finds, so a
    # BUILDROOT left by a previous version turns into files in the wrong package.
    $top = Join-Path ([IO.Path]::GetTempPath()) ('ps7ise-rpm-' + [Guid]::NewGuid().ToString('N'))
    foreach ($d in @('BUILD', 'RPMS', 'SRPMS', 'SPECS', 'BUILDROOT')) {
        New-Item -ItemType Directory -Force (Join-Path $top $d) | Out-Null
    }
    $specPath = Join-Path $top ($PkgName + '.spec')
    [IO.File]::WriteAllText($specPath, $spec.Replace("`r`n", "`n"), (New-Object System.Text.UTF8Encoding($false)))

    Write-Host "-- Packaging the .rpm ($rpmArch)" -ForegroundColor Yellow
    Invoke-Tool rpmbuild @('-bb', $specPath,
        '--define', "_topdir $top",
        '--define', "_rpmdir $Artifacts",
        '--define', "stagedir $Stage",
        '--define', "launcher $(Join-Path $Brand 'ps7ise.sh')",
        '--define', "desktop $(Join-Path $Brand 'ps7ise.desktop')",
        '--define', "icon $(Join-Path $Brand 'ps7ise.png')")
    if ($LASTEXITCODE -ne 0) { throw "rpmbuild failed with exit code $LASTEXITCODE" }

    # rpmbuild writes <_rpmdir>/<arch>/<name>-<version>-<release>.<arch>.rpm. Every other artifact here
    # is a flat file in artifacts\, so the file moves up and the directory it made goes away.
    $archDir = Join-Path $Artifacts $rpmArch
    foreach ($f in @(Get-ChildItem $archDir -Filter '*.rpm' -ErrorAction SilentlyContinue)) {
        Move-Item $f.FullName (Join-Path $Artifacts $f.Name) -Force
    }
    if (Test-Path $archDir) { Remove-Item $archDir -Recurse -Force }
    Remove-Item $top -Recurse -Force
}

# The .AppImage: one file that runs without installing anything. Built with the AppImage project's own
# appimagetool, because the format is a squashfs with a runtime concatenated in front and an offset
# patched at the end, and a wrong offset is a file that quietly does not run.
#
# The payload goes to usr/lib/<package> and AppRun execs it, which is where the .deb puts it too, so one
# layout is what a user finds either way. That folder is a read-only squashfs mount, though, so
# enable-jobs cannot write into it: the engine finds that out by trying, and the window says so rather
# than offering a button that would fail.
function Build-AppImage {
    param([string]$Stage, [string]$Brand, [string]$Artifacts)
    $rpmArch = if ($Arch -eq 'arm64') { 'aarch64' } else { 'x86_64' }
    if (-not (Get-Command mksquashfs -ErrorAction SilentlyContinue)) {
        Write-Host '   mksquashfs not found - no .AppImage (apt install squashfs-tools)' -ForegroundColor DarkYellow
        return
    }
    # appimagetool is not a distribution package - it is a single AppImage on the project's own releases,
    # so APPIMAGETOOL names the downloaded file (or a copy on PATH) and the packager stays testable.
    $tool = if ($env:APPIMAGETOOL) { $env:APPIMAGETOOL }
            else { (Get-Command appimagetool -ErrorAction SilentlyContinue).Source }
    if (-not $tool -or -not (Test-Path $tool)) {
        Write-Host '   no appimagetool - no .AppImage (set APPIMAGETOOL to the downloaded tool)' -ForegroundColor DarkYellow
        return
    }

    $appDir = Join-Path ([IO.Path]::GetTempPath()) ("PS7ISE-$Version-$Rid.AppDir")
    if (Test-Path $appDir) { Remove-Item $appDir -Recurse -Force }
    $payload = Join-Path $appDir ('usr\lib\' + $PkgName)
    New-Item -ItemType Directory -Force $payload | Out-Null
    Copy-Item (Join-Path $Stage '*') $payload -Recurse -Force

    # ICU, bundled - the one library an AppImage cannot leave to the host. The .deb and .rpm declare it
    # and a package manager resolves it; an AppImage has nobody to ask, and .NET gives up at startup
    # without it rather than running without cultures. It is not in the payload (.NET dlopen()s it by
    # name), so it comes from this machine, which is the same glibc the payload was built against, under
    # the SONAME .NET probes for, and AppRun puts usr/lib on LD_LIBRARY_PATH.
    $libDir = Join-Path $appDir 'usr\lib'
    if (Get-Command ldconfig -ErrorAction SilentlyContinue) {
        foreach ($want in @('libicuuc', 'libicui18n', 'libicudata')) {
            $line = @((Invoke-Tool ldconfig @('-p')) |
                Where-Object { $_ -match ($want + '\.so\.\d+\s*\(') } | Select-Object -First 1)
            if ($line.Count -eq 0) { continue }
            $soname = [regex]::Match($line[0], ($want + '\.so\.\d+')).Value
            $from = $line[0].Split('=>')[-1].Trim()
            if (-not (Test-Path $from)) { continue }
            # Read and write rather than Copy-Item: usr/lib's entries are symlinks to the versioned file,
            # and what has to land in the AppDir is the library under the name .NET will ask for.
            [IO.File]::WriteAllBytes((Join-Path $libDir $soname), [IO.File]::ReadAllBytes($from))
        }
    }

    $enc = New-Object System.Text.UTF8Encoding($false)
    $appRun = (Get-Content (Join-Path $root 'packaging\AppRun') -Raw).
        Replace('@PACKAGE@', $PkgName).Replace('@EXE@', $ExeName)
    [IO.File]::WriteAllText((Join-Path $appDir 'AppRun'), $appRun.Replace("`r`n", "`n"), $enc)

    # appimagetool wants exactly one .desktop file, at the AppDir root, and its Exec has to be AppRun:
    # the entry's own command names an installed package, and nothing here is installed.
    $desktop = (Get-Content (Join-Path $Brand 'ps7ise.desktop') -Raw) -replace '(?m)^Exec=.*$', 'Exec=AppRun %F'
    [IO.File]::WriteAllText((Join-Path $appDir ($PkgName + '.desktop')), $desktop.Replace("`r`n", "`n"), $enc)

    $icons = Join-Path $appDir 'usr\share\icons\hicolor\256x256\apps'
    New-Item -ItemType Directory -Force $icons | Out-Null
    Copy-Item (Join-Path $Brand 'ps7ise.png') (Join-Path $icons ($PkgName + '.png')) -Force
    Copy-Item (Join-Path $Brand 'ps7ise.png') (Join-Path $appDir '.DirIcon') -Force
    Invoke-Tool chmod @('755', (Join-Path $appDir 'AppRun'))

    $out = Join-Path $Artifacts ("PS7ISE-$Version$NameTag-$rpmArch.AppImage")
    Write-Host "-- Packaging $out" -ForegroundColor Yellow
    # A container has no FUSE, so it cannot mount the tool the way a desktop would; extracting and
    # running the extracted copy is the format's own answer for that, and it is what CI has to do.
    $env:APPIMAGE_EXTRACT_AND_RUN = '1'
    # The architecture is stated rather than guessed: appimagetool infers it from an ELF in the AppDir,
    # which would name the build machine's and not this payload's the day an aarch64 payload is wrapped
    # on an x86_64 box.
    $env:ARCH = $rpmArch
    Invoke-Tool $tool @($appDir, $out)
    if ($LASTEXITCODE -ne 0) { throw "appimagetool failed with exit code $LASTEXITCODE" }
    Remove-Item $appDir -Recurse -Force
}

# The macOS application bundle, and the .dmg that carries it. To macOS a folder of files is not an
# application: LaunchServices reads Info.plist to learn what to call it and how to icon it, the Dock wants
# the bundle, and without one the only way to start the program is a terminal and ./PS7_ISE.
#
# Two decisions, both argued in PLATFORMS.md (Packaging, per platform):
#
#   * The payload goes into Contents/MacOS beside the executable, because that is where the front end
#     already looks for the engine - src/main.rs takes current_exe().parent() - so the bundle needs no
#     second lookup path and no shell script standing in front of the program.
#   * Nothing is signed. Notarisation needs a Developer ID (docs/backlog.md), and sealing the bundle, even
#     ad hoc, would break it the first time enable-jobs.sh copies a job host into it - which is what anyone
#     who wants Start-Job does. Every Mach-O inside keeps the ad-hoc signature its own toolchain gave it,
#     which is what Apple Silicon requires in order to exec; the tarball is in the same position and works.
#
# An installed bundle sits in /Applications, which a normal user cannot write, so there the console's
# job-host offer hands over sudo '.../enable-jobs.sh'; ~/Applications is honoured by macOS and needs none.
function Build-MacBundle {
    param([string]$Dist, [string]$Artifacts)

    if (-not (Get-Command hdiutil -ErrorAction SilentlyContinue)) {
        Write-Host '   hdiutil not found - no .app or .dmg (hdiutil is macOS only)' -ForegroundColor DarkYellow
        return
    }

    # The name a person sees, and the identity LaunchServices keys on. A Test build needs both to differ:
    # two bundles with one identifier are one application to macOS, whichever folder the second was put in.
    $appName = if ($IsTestFlavor) { 'PS7 ISE Test' } else { 'PS7 ISE' }
    $displayName = if ($IsTestFlavor) { "PS7 ISE (PowerShell $PowerShellVersion engine)" } else { 'PS7 ISE' }
    $bundleId = if ($IsTestFlavor) { 'com.hcw.ps7ise.test' } else { 'com.hcw.ps7ise' }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) "PS7ISE-$Version$NameTag-mac"
    if (Test-Path $tmp) { Remove-Item $tmp -Recurse -Force }
    $app = Join-Path $tmp ($appName + '.app')
    $mac = Join-Path $app 'Contents/MacOS'

    Write-Host '-- Building the application bundle' -ForegroundColor Yellow
    New-Item -ItemType Directory -Force $mac, (Join-Path $app 'Contents/Resources') | Out-Null
    Copy-Item (Join-Path $Dist '*') $mac -Recurse
    foreach ($x in @($ExeName, $EngineName, 'enable-jobs.sh')) {
        $p = Join-Path $mac $x
        if (Test-Path $p) { Invoke-Tool chmod @('755', $p) }
    }

    $plist = @'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleExecutable</key><string>__EXE__</string>
    <key>CFBundleIconFile</key><string>ps7ise</string>
    <key>CFBundleIdentifier</key><string>__ID__</string>
    <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
    <key>CFBundleName</key><string>PS7 ISE</string>
    <key>CFBundleDisplayName</key><string>__NAME__</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>__VERSION__</string>
    <key>CFBundleVersion</key><string>__VERSION__</string>
    <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
    <key>LSMinimumSystemVersion</key><string>12.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSHumanReadableCopyright</key><string>MIT - github.com/haplopeart/PS7_ISE</string>
</dict>
</plist>
'@
    $plist = $plist.Replace('__EXE__', $ExeName).Replace('__ID__', $bundleId).
                     Replace('__NAME__', $displayName).Replace('__VERSION__', $Version)
    [IO.File]::WriteAllText((Join-Path $app 'Contents/Info.plist'), $plist,
                            (New-Object System.Text.UTF8Encoding($false)))

    # The icon, from the one master in the tree (packaging/icons/ps7ise.png, 256 px). The iconset therefore
    # stops at 256 and its @2x entries are sizes down from the master rather than blown up from it -
    # iconutil takes a partial set, and a soft 1024 is worse than a Dock tile scaled from a sharp 256.
    # Fixing the maximum means drawing a 1024 master, not changing this list.
    $iconset = Join-Path $tmp 'ps7ise.iconset'
    New-Item -ItemType Directory -Force $iconset | Out-Null
    $master = (Get-Item (Join-Path $root 'packaging/icons/ps7ise.png')).FullName
    foreach ($e in @(@{ f = 'icon_16x16.png'; px = 16 }, @{ f = 'icon_16x16@2x.png'; px = 32 },
                     @{ f = 'icon_32x32.png'; px = 32 }, @{ f = 'icon_32x32@2x.png'; px = 64 },
                     @{ f = 'icon_128x128.png'; px = 128 }, @{ f = 'icon_128x128@2x.png'; px = 256 },
                     @{ f = 'icon_256x256.png'; px = 256 })) {
        Invoke-Tool sips @('-z', "$($e.px)", "$($e.px)", $master, '--out', (Join-Path $iconset $e.f))
    }
    Invoke-Tool iconutil @('-c', 'icns', '-o', (Join-Path $app 'Contents/Resources/ps7ise.icns'), $iconset)
    if ($LASTEXITCODE -ne 0) { throw 'iconutil failed to build ps7ise.icns' }

    # Does macOS accept the bundle? Started with no window server, the program gets as far as winit and
    # complains about the display, which is the answer that says the bundle is fine and the machine has no
    # screen. A bundle with a bad Info.plist, an executable that is not signed the way Apple Silicon asks,
    # or a wrong architecture says something else, and that is the difference being checked. A runner that
    # does have a window server gets the better answer: it starts, and stays up.
    $stderr = Join-Path ([IO.Path]::GetTempPath()) 'ps7ise-bundle-stderr.txt'
    Remove-Item $stderr -Force -ErrorAction SilentlyContinue
    $proc = Start-Process (Join-Path $mac $ExeName) -RedirectStandardError $stderr -PassThru
    if ($proc.WaitForExit(30000)) {
        $text = ((Get-Content $stderr -Raw -ErrorAction SilentlyContinue) + '')
        if ($text -match '(?i)damaged|cannot be opened|not signed|killed:|bad CPU type') {
            throw "the bundle did not run: $((($text -split "`n" | Where-Object { $_ } | Select-Object -First 3) -join ' '))"
        }
        Write-Host ('   ran from the bundle, then exited for want of a display: ' +
                    (($text -split "`n" | Where-Object { $_.Trim() } | Select-Object -First 1) + '').Trim())
    } else {
        $proc.Kill()
        Write-Host '   ran from the bundle and stayed up - this machine has a window server' -ForegroundColor Green
    }

    # The disk image: the bundle plus a symlink to /Applications, because the drag target is what makes a
    # .dmg an installer rather than an archive with a nicer icon. -format UDZO is the compressed read-only
    # image every download uses.
    $stage = Join-Path $tmp 'dmg'
    New-Item -ItemType Directory -Force $stage | Out-Null
    Copy-Item $app (Join-Path $stage ($appName + '.app')) -Recurse
    New-Item -ItemType SymbolicLink -Path (Join-Path $stage 'Applications') -Target '/Applications' | Out-Null
    $dmg = Join-Path $Artifacts ("PS7ISE-$Version$NameTag-$Rid.dmg")
    Write-Host "-- Packaging $dmg" -ForegroundColor Yellow
    Invoke-Tool hdiutil @('create', '-volname', ($appName + ' ' + $Version), '-srcfolder', $stage,
                         '-ov', '-format', 'UDZO', $dmg)
    if ($LASTEXITCODE -ne 0) { throw "hdiutil failed with exit code $LASTEXITCODE" }
    # The image is the artifact, so verify it rather than trusting `create` reported success. Retry the read:
    # hdiutil asks diskarbitration, and a busy runner can answer "Resource temporarily unavailable" seconds
    # after the image was written - CI measured exactly that on the Test branch, 12 December 2026, on a file
    # whose create had just printed `created:`. One read of a busy helper is not a reason to fail a release;
    # three failed reads are a reason to refuse the artifact.
    $verified = $false
    foreach ($try in 1..3) {
        Invoke-Tool hdiutil @('verify', $dmg)
        if ($LASTEXITCODE -eq 0) { $verified = $true; break }
        if ($try -lt 3) { Start-Sleep -Seconds (5 * $try) }
    }
    if (-not $verified) { throw "hdiutil verify failed for $dmg" }

    Remove-Item $tmp -Recurse -Force
}

# Packaging: a .tar.gz on every platform; on Linux a .deb, an .rpm and an .AppImage as well, each
# built by its own distribution's tooling over the one staged folder. All of them carry the payload this
# build produced and all are named for the platform that built it, because none of them is portable.
#
# None has maintainer or post-install scripts, deliberately: nothing here has to happen at install time,
# and a postinst that touches accounts, groups or systemd units is how a third-party package acquires a
# reputation for helping itself to the machine.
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
    # The AUR's PKGBUILD checksums this tarball by name (packaging/arch/PKGBUILD), and this is the one
    # moment its number exists. docs/aur.md is the checklist that uses the line.
    Write-Host ('   tarball sha256: ' + (Get-FileHash $tarball -Algorithm SHA256).Hash.ToLower()) -ForegroundColor DarkGray

    if ($OnWindows) {
        Write-Host '   (the .deb, .rpm and .AppImage are built on Linux; -Installer builds the Windows setup, -Msix the Store package)' -ForegroundColor DarkGray
    } elseif ($Net::IsOSPlatform([System.Runtime.InteropServices.OSPlatform]::OSX)) {
        # The bundle is the macOS deliverable next to the tarball: same payload, and the same reason to
        # build it here rather than by hand - the version inside Info.plist has to be this build's.
        Build-MacBundle $stage $artifacts
    } else {
        # The executable bits, set once on the folder every format is assembled from. A payload that
        # came off a Windows share has none - drvfs hands out modes as it likes - and no package format
        # restores a bit the file never had, so this is where they come from: the two programs that have
        # to run, and the job enabler a shell runs.
        foreach ($x in @($ExeName, $EngineName, 'enable-jobs.sh')) {
            $p = Join-Path $stage $x
            if (Test-Path $p) { Invoke-Tool chmod @('755', $p) }
        }
        $brandDir = Join-Path ([IO.Path]::GetTempPath()) ('ps7ise-brand-' + [Guid]::NewGuid().ToString('N'))
        $brand = Write-PackageBrand $brandDir

        if (Get-Command dpkg-deb -ErrorAction SilentlyContinue) {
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
            # ICU, declared because nothing in the payload asks for it: .NET dlopen()s it by name at run
            # time and aborts at startup rather than degrading, and a bare Ubuntu has no ICU at all
            # (measured: the engine dies with "Couldn't find a valid ICU package" on an ubuntu:24.04
            # install that had everything else it needs). Debian spells the runtime library with its
            # soname - libicu74 on 24.04 - so the number is read off this machine rather than written
            # down, and libicu-dev is the alternative for a release where it differs: that package
            # depends on whatever the runtime library of its own release is called.
            $icu = 'libicu-dev'
            if (Get-Command ldconfig -ErrorAction SilentlyContinue) {
                $probe = ((Invoke-Tool ldconfig @('-p')) | Select-String -Pattern 'libicuuc\.so\.(\d+)' |
                    Select-Object -First 1)
                if ($probe) {
                    $icu = 'libicu' + [regex]::Match($probe.Line, 'libicuuc\.so\.(\d+)').Groups[1].Value +
                        ' | libicu-dev'
                }
            }
            $depends = "$depends, $icu"
            $sizeKb = [math]::Round(((Get-ChildItem $stage -File -Recurse | Measure-Object Length -Sum).Sum / 1KB))

            $debRoot = Join-Path ([IO.Path]::GetTempPath()) ('ps7ise-deb-' + [Guid]::NewGuid().ToString('N'))
            $control = (Get-Content (Join-Path $root 'packaging\debian\control') -Raw)
            $control = $control.Replace('@PACKAGE@', $PkgName).Replace('@VERSION@', $Version).
                Replace('@ARCH@', $arch).Replace('@SIZE@', $sizeKb).Replace('@DEPENDS@', $depends)
            # Written without a BOM and with LF: dpkg reads this file itself, and a stray \r or BOM
            # turns a field into something it cannot parse.
            [IO.Directory]::CreateDirectory((Join-Path $debRoot 'DEBIAN')) | Out-Null
            [IO.File]::WriteAllText((Join-Path $debRoot 'DEBIAN\control'), $control.Replace("`r`n", "`n"),
                (New-Object System.Text.UTF8Encoding($false)))

            New-Item -ItemType Directory -Force (Join-Path $debRoot ("opt\" + $PkgName)) | Out-Null
            Copy-Item (Join-Path $stage '*') (Join-Path $debRoot ("opt\" + $PkgName)) -Recurse -Force
            New-Item -ItemType Directory -Force (Join-Path $debRoot 'usr\bin') | Out-Null
            New-Item -ItemType Directory -Force (Join-Path $debRoot 'usr\share\applications') | Out-Null
            New-Item -ItemType Directory -Force (Join-Path $debRoot 'usr\share\icons\hicolor\256x256\apps') | Out-Null
            Copy-Item (Join-Path $brand 'ps7ise.sh') (Join-Path $debRoot ("usr\bin\" + $PkgName)) -Force
            Copy-Item (Join-Path $brand 'ps7ise.desktop') (Join-Path $debRoot ("usr\share\applications\" + $PkgName + '.desktop')) -Force
            Copy-Item (Join-Path $brand 'ps7ise.png') (Join-Path $debRoot ('usr\share\icons\hicolor\256x256\apps\' + $PkgName + '.png')) -Force

            # The two that must run, set runnable - and the two that must not, set the other way,
            # because lintian calls an executable .desktop file and .png a bug, and a payload copied off
            # a Windows share carries 755 on everything or nothing at all.
            foreach ($x in @("opt\$PkgName\$ExeName", "opt\$PkgName\$EngineName", "usr\bin\$PkgName")) {
                $p = Join-Path $debRoot $x
                if (Test-Path $p) { Invoke-Tool chmod @('755', $p) }
            }
            foreach ($x in @("usr\share\applications\$PkgName.desktop",
                             "usr\share\icons\hicolor\256x256\apps\$PkgName.png")) {
                $p = Join-Path $debRoot $x
                if (Test-Path $p) { Invoke-Tool chmod @('644', $p) }
            }

            $deb = Join-Path $artifacts ($PkgName + '_' + $Version + '_' + $arch + '.deb')
            Write-Host "-- Packaging $deb" -ForegroundColor Yellow
            # --root-owner-group: the files belong to root in the installed system, and without this
            # they would carry the uid of whoever ran the build.
            Invoke-Tool dpkg-deb @('--build', '--root-owner-group', $debRoot, $deb)
            if ($LASTEXITCODE -ne 0) { throw "dpkg-deb failed with exit code $LASTEXITCODE" }
            Remove-Item $debRoot -Recurse -Force
        } else {
            Write-Host '   dpkg-deb not found - no .deb (apt install dpkg-dev)' -ForegroundColor DarkYellow
        }

        if (Get-Command rpmbuild -ErrorAction SilentlyContinue) {
            Build-Rpm $stage $brand $artifacts
        } else {
            Write-Host '   rpmbuild not found - no .rpm (apt install rpm, or build on Fedora)' -ForegroundColor DarkYellow
        }

        Build-AppImage $stage $brand $artifacts
        Remove-Item $brandDir -Recurse -Force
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

# The Microsoft Store package: a different thing from the installer rather than a better one. The Store
# re-signs an MSIX itself, so this is the only Windows channel that asks for no certificate, and in exchange
# the payload lands in a virtualised folder the app may read but must not write to.
# packaging/msix/AppxManifest.xml explains the two identities in it; the check that keeps it honest is below.
if ($Msix) {
    if (-not $OnWindows) {
        throw '-Msix runs makeappx, which is a Windows SDK tool. The Store only serves Windows; on Linux and ' +
              'macOS the payload folder itself is the deliverable.'
    }
    $makeappx = Get-Command makeappx -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source
    if (-not $makeappx) {
        # The SDK installs this tool under its own version number, so the newest installed SDK wins: the
        # manifest names a MaxVersionTested, and packing it with the SDK it was written against is the pair
        # that cannot disagree.
        foreach ($kit in @("${env:ProgramFiles(x86)}\Windows Kits\10\bin", "$env:ProgramFiles\Windows Kits\10\bin")) {
            if (-not (Test-Path $kit)) { continue }
            $candidate = @(Get-ChildItem $kit -Recurse -Filter makeappx.exe -ErrorAction SilentlyContinue |
                    Where-Object { $_.FullName -match '\\x64\\makeappx\.exe$' } |
                    Sort-Object FullName -Descending)
            if ($candidate.Count) { $makeappx = $candidate[0].FullName; break }
        }
    }
    if (-not $makeappx) { throw 'makeappx was not found - install the Windows 10 or 11 SDK' }

    $artifacts = Join-Path $root 'artifacts'
    New-Item -ItemType Directory -Force $artifacts | Out-Null
    $msixPath = Join-Path $artifacts "PS7ISE-$Version-$Rid.msix"

    # A copy of the payload rather than dist itself: the manifest and the logo set belong to the package, and
    # left in dist they would be taken for payload by the next -Installer run.
    $stage = Join-Path ([IO.Path]::GetTempPath()) ('ps7ise-msix-' + [Guid]::NewGuid().ToString('N'))
    Write-Host "-- Packaging $msixPath (makeappx)" -ForegroundColor Yellow
    Copy-Item $dist $stage -Recurse
    Copy-Item (Join-Path $root 'packaging\msix\Assets') (Join-Path $stage 'Assets') -Recurse
    # No BOM and LF: the manifest is parsed as XML, and a byte-order mark in front of the XML declaration is
    # one of the things that come back reported as a malformed manifest.
    $manifest = (Get-Content (Join-Path $root 'packaging\msix\AppxManifest.xml') -Raw).
        Replace('@VERSION@', $Version).Replace('@ARCH@', $Arch)
    [IO.File]::WriteAllText((Join-Path $stage 'AppxManifest.xml'), $manifest.Replace("`r`n", "`n"),
        (New-Object System.Text.UTF8Encoding($false)))

    # makeappx names every file it writes, which is four hundred lines of a build log for a payload of this
    # size, so its output is kept and shown only when it failed - and on success only the line that says
    # whether the package was built.
    $packLog = @(Invoke-Tool $makeappx @('pack', '/d', $stage, '/p', $msixPath, '/h', 'SHA256', '/o'))
    if ($LASTEXITCODE -ne 0) {
        $packLog | Select-Object -Last 8 | ForEach-Object { Write-Host $_ }
        throw "makeappx pack failed with exit code $LASTEXITCODE"
    }
    $packed = @(Get-ChildItem $stage -Recurse -File).Count
    Remove-Item $stage -Recurse -Force

    # Unpacking is the check. makeappx performs a package's semantic validation on unpack unless told not to -
    # among other things that every file the manifest names is inside - so this proves the package opens, the
    # manifest resolves, and nothing was lost between the publish folder and the Store's upload. It is not
    # proof the app runs from a package: only installing one is, and the one path a package changes is the
    # elevated relaunch (packaging/msix/README.md). makeappx sig verify is not run: the package is unsigned by
    # design here, and the Store signing it is the whole point of the channel.
    $back = Join-Path ([IO.Path]::GetTempPath()) ('ps7ise-msix-check-' + [Guid]::NewGuid().ToString('N'))
    $unpackLog = @(Invoke-Tool $makeappx @('unpack', '/p', $msixPath, '/d', $back, '/o'))
    if ($LASTEXITCODE -ne 0) {
        $unpackLog | Select-Object -Last 8 | ForEach-Object { Write-Host $_ }
        throw "makeappx unpack failed with exit code $LASTEXITCODE"
    }
    # The unpacked tree has the block map the format adds, so one more file than went in is the expected
    # result; naming both numbers is what makes a payload that lost a file visible rather than arithmetic.
    $unpacked = @(Get-ChildItem $back -Recurse -File).Count
    foreach ($must in @('AppxManifest.xml', 'PS7_ISE.exe', 'Assets\Square44x44Logo.png')) {
        if (-not (Test-Path (Join-Path $back $must))) {
            throw "the package does not contain $must, so it would not install as PS7 ISE"
        }
    }
    Write-Host "   $packed payload files packed, $unpacked read back (the format adds its own block map)" -ForegroundColor DarkGray
    Remove-Item $back -Recurse -Force
}

Write-Host ''
Write-Host "Built: $exe" -ForegroundColor Green
Write-Host "Run it directly, or copy the whole $OutDir folder: PowerShell 7 runs in $EngineName, so the engine files must stay next to the executable."
