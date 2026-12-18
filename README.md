# PS7 ISE

An open-source clone of the Windows PowerShell ISE (`powershell_ise.exe`) that runs
**PowerShell 7** instead of Windows PowerShell 5.1.

The front-end is built on [iced](https://github.com/iced-rs/iced) with
[`iced-code-editor`](https://crates.io/crates/iced-code-editor) as the script pane core, so the
UI layer is not Win32-only — the same window builds for Windows, Linux (Wayland) and macOS. The
engine is a child .NET process hosting a real `PSHost` and runspace through
`Microsoft.PowerShell.SDK`, speaking a line-based protocol the 1.x front-end also used.

[Support me on Patreon](https://patreon.com/haplopeart?utm_medium=unknown&utm_source=join_link&utm_campaign=creatorshare_creator&utm_content=copyLink)
· [Buy me a coffee](https://buymeacoffee.com/haplopeart)

![The 2.3 window in dark mode: menu bar, icon toolbar, tabs, script pane, console, status bar. The console's
offer above the prompt is [the background-job gap](#background-jobs) naming its own fix](docs/v2-window.png)

![The same window in light mode](docs/v2-light.png)

**File** keeps the five scripts you opened or saved last below a divider, and they are the same five when
you start the application again:

![The File menu, with the most recently used scripts under the divider](docs/v2-mru.png)

## Releases

**[v2.3.5](https://github.com/haplopeart/PS7_ISE/releases/tag/v2.3.5)** is the release for all three
platforms, and the one to install. Every artifact is built on its own platform's runner — the .NET apphost
and the Rust binary are not portable — and every one is self-contained, so nothing has to be installed
first. Linux comes in **both `x86_64` and `aarch64`**, which the file names say, Windows now comes in
**`x64` and `ARM64`** too, and macOS installs by dragging a `.app` instead of running a tarball out of a
terminal:

| Platform | Artifact | How it lands |
| --- | --- | --- |
| Windows x64 | `PS7ISE-2.3.5-win-x64-Setup.exe` | installs to `C:\Program Files\HCW\PS7ISE`, with an Add/Remove Programs entry and shortcuts |
| Windows x64 | `PS7ISE-2.3.5-win-x64.tar.gz` | unpack and run `PS7_ISE.exe`, nothing installed |
| Windows ARM64 | `PS7ISE-2.3.5-win-arm64-Setup.exe`, `PS7ISE-2.3.5-win-arm64.tar.gz` | **new in 2.3.4**: the same program built natively for ARM64 PCs — `PS7_ISE.exe` and the engine are ARM64 PEs (`0xAA64`), not x64 under an emulator. The setup program's own stub is x86, because NSIS has no ARM64 stub yet, so it runs emulated while installing files that are not. Tested on an ARM64 Windows PC before this release was published |
| Linux x64 | `ps7ise_2.3.5_amd64.deb` | `sudo apt install ./ps7ise_2.3.5_amd64.deb` — Ubuntu, Debian, Linux Mint, and their containers |
| Linux arm64 | `ps7ise_2.3.5_arm64.deb` | the same, on a 64-bit ARM machine: Raspberry Pi OS 64-bit, an ARM cloud instance |
| Linux x64 | `ps7ise-2.3.5-1.x86_64.rpm` | `sudo dnf install ./ps7ise-2.3.5-1.x86_64.rpm` — Fedora, CentOS Stream, RHEL, Rocky, Alma |
| Linux arm64 | `ps7ise-2.3.5-1.aarch64.rpm` | the same, on `aarch64` |
| Linux x64 | `PS7ISE-2.3.5-x86_64.AppImage` | `chmod +x` it and run it: nothing installed, no root, works on a distro with no package for it |
| Linux arm64 | `PS7ISE-2.3.5-aarch64.AppImage` | the same, on `aarch64` |
| Linux, either arch | `PS7ISE-2.3.5-linux-x64.tar.gz`, `PS7ISE-2.3.5-linux-arm64.tar.gz` | unpack and run `./PS7_ISE`, no root needed |
| Arch Linux | [`ps7ise-bin` in the AUR](https://aur.archlinux.org/packages/ps7ise-bin) | `yay -S ps7ise-bin`, or `makepkg -si` from a clone of that — and on `aarch64` this is the way, since the recipe is built by your own `makepkg` |
| Arch Linux x64 | `ps7ise-bin-2.3.5-1-x86_64.pkg.tar.zst` | `sudo pacman -U` it, if you would rather not build from the AUR |
| macOS, Apple Silicon | `PS7ISE-2.3.5-osx-arm64.dmg` | drag `PS7 ISE.app` into `Applications`. Unsigned, so clear the quarantine flag once: `xattr -dr com.apple.quarantine "/Applications/PS7 ISE.app"` |
| macOS, Apple Silicon | `PS7ISE-2.3.5-osx-arm64.tar.gz` | unpack and run `./PS7_ISE` in a terminal, if you would rather install nothing |

```sh
gh release download v2.3.5 --pattern '*'       # or take just what you need by the names above
```

Two more files ride along on every release, neither of them a way to install today:
`PS7ISE-<version>-win-x64.msix` for the Microsoft Store, which is there because the Store re-signs an MSIX
itself, so it is the one Windows channel that needs no certificate of ours (`packaging/msix/README.md`); and
`ps7ise.<version>.nupkg`, the Chocolatey package, packed with the checksum of the Setup.exe this release
serves, which is the file `choco push` takes (`packaging/chocolatey/`).

Every Linux format is built by its own distribution's tooling (`dpkg-deb`, `rpmbuild`, `makepkg`,
`appimagetool`) over the one staged payload, and each one has been installed in that distribution's
container and driven through [the engine's protocol test](docs/testing/cross-platform.md) before being
called a release artifact. None of them has a maintainer or post-install script: they put files down and
do nothing else, so removing one removes the same files. Want it from a package manager instead of a
download? [docs/packaging-channels.md](docs/packaging-channels.md) maps winget, Chocolatey, an apt/rpm
repository, the AUR, a Gentoo overlay, a Homebrew cask and the rest against what each one actually asks for -
and for every channel that needs no signature and no money, the file that channel consumes is already in
`packaging/`, so a submission is a PR rather than a design.

**2.3.5 adds native Windows ARM64 builds** — `PS7ISE-2.3.5-win-arm64-Setup.exe` and `PS7ISE-2.3.5-win-arm64.tar.gz`
are built on GitHub's hosted ARM64 runners. The executables inside are native ARM64 (`0xAA64`), not x64 under
emulation. The NSIS installer stub is still x86 (no ARM64 stub yet), so the installer runs under emulation
while the installed files are native.

**2.3.4 is the first published release with `aarch64` Linux** — v2.3.3 built both architectures and was
superseded before anyone published it. The ARM packages are built on an ARM runner rather than
cross-compiled, so both carry the same glibc floor. The Arch package is the one format that stays `x86_64`,
and the `aarch64` answer there is the AUR (`PLATFORMS.md`, *Packaging, per platform*).

**2.3.3 adds the macOS `.app` and its `.dmg`.** Drag-to-Applications instead of a terminal, built on the same
runner that runs the program from inside the bundle to check it starts. It is still unsigned - a Developer ID
is the purchase that removes Gatekeeper's first-run refusal - so clear the quarantine flag once after
installing.

The glibc floor is 2.39 - what Ubuntu 24.04, Debian 13, Fedora 40 and RHEL 10 carry - and that is the
support window: **Ubuntu 22.04 is not supported**, nor Debian 12, nor Fedora 39, nor anything older.
Standard support for 22.04 runs out in 2027, so anyone on it is being asked to move anyway, and a package
cannot widen a glibc floor - only building on an older distribution could. If a real bug report arrives
from an older release, that is when the question gets reopened.

Two things to know before the first run, both explained below: **`Start-Job` needs one extra step on
every platform** ([Background jobs](#background-jobs)), because a background job is a second PowerShell
and this project ships no Microsoft application files; and **Windows and macOS are unsigned**
([Signing](#signing)), so SmartScreen and Gatekeeper complain once.

### Try the PowerShell 7.7 engine

The release line stays on the LTS engine. The **[`Test`
branch](https://github.com/haplopeart/PS7_ISE/tree/Test)** runs the same front end on **7.7.1**
(.NET 11) as a pre-release, under its own package and command names, so it goes in beside a release
rather than on top of it:

| | Release (`main`) | Test (`Test` branch) |
| --- | --- | --- |
| PowerShell engine | 7.6.11 (LTS, on .NET 10) | **7.7.1** (on .NET 11) |
| Front end | 2.3.5 | 2.4.5 |
| Release | [v2.3.5](https://github.com/haplopeart/PS7_ISE/releases/tag/v2.3.5) | [v2.4.5, pre-release](https://github.com/haplopeart/PS7_ISE/releases/tag/v2.4.5) |
| Windows folder | `C:\Program Files\HCW\PS7ISE` | `C:\Program Files\HCW\PS7ISE-Test` |
| Add/Remove Programs | PS7 ISE | PS7 ISE (PowerShell 7.7.1 engine) |
| Linux package / command | `ps7ise` / `ps7ise` | `ps7ise-test` / `ps7ise-test` |
| Linux folder | `/opt/ps7ise` | `/opt/ps7ise-test` |

Because the names differ, `apt` or `dnf` installs the test build *beside* the release and neither
replacement touches the other; two versions of the engine can be open at once. See
[`packaging/flavor.md`](packaging/flavor.md).

7.7.1 is used there deliberately: it is not LTS. It reaches the release line when that pre-release has
been run on all three platforms.

## What the script pane does

| Feature | How |
| --- | --- |
| Toolbar and menus | Icon buttons with tooltips, and a File / Edit / Debug / View / Help menu bar with the v1 items; rows the current state refuses (a resume while running, say) are greyed |
| Run Selection | `F8` or the toolbar: the selection goes to the prompt as typed lines, or the whole script when nothing is selected |
| Tabs and files | **New / Open / Save** icons, `+` and `x` on the tab strip. Each tab keeps its own undo history. Closing a tab with unsaved changes asks first. `PS7_ISE.exe demo.ps1` opens that file at startup. Below a divider, **File** lists the five scripts you opened or saved most recently, newest first, and remembers them between runs ([settings](#settings)) |
| Syntax highlighting | PowerShell grammar (two-face/syntect), recolored with the theme |
| Copy / paste / undo | Standard keys (`Ctrl+C/X/V`, `Ctrl+Z/Y`, `Ctrl+A`), plus mouse selection and context-free drag |
| Find and replace | `Ctrl+F` finds, `Ctrl+H` adds the replace field; `1/1`-style counter, `R→` replaces the current match, `R⇂` replaces all |
| Line numbers and caret position | Gutter with numbers and code folding; the status bar shows `Ln n, Col n` live |
| Command completion | Typing a verb or parameter prefix (`Get-`, `-Nam`) pops the list that the shell's own `TabExpansion2` answers — the real session vocabulary, not a static word list. Arrows walk it, a click or `Enter` inserts, `Esc` dismisses |
| Spell checking | Words inside strings and comments are checked against an embedded en_US dictionary; mistakes get a red squiggle. Code tokens are left alone |

## The debugger

Line breakpoints, stepping and live state, driven through the same engine verbs the 1.x ISE
clone used.

| Control | Effect |
| --- | --- |
| **Toggle Breakpoint** | Put a breakpoint on the caret's line, or take it off |
| **Run Script** | Dot-source the script. A tab saved and unchanged since the save runs *as its own file*; an unsaved or edited buffer runs from a temp copy so breakpoints can still bind (`SetPSBreakpoint` needs a real path — and your file is never overwritten unasked) |
| **Continue / Step Into / Step Over / Step Out** | Appear on the toolbar while stopped |
| Debugger panel | Call stack (click a frame to read its variables), the frame's variables with type and value, the breakpoint list, and an Immediate box that evaluates expressions in the stopped frame |

PowerShell counts a step into a function as stopping on the function's header line first, then
its body, then back in the caller after the return — the status bar follows whatever line the
engine reports.

## Console pane

Colored output stream from the engine, with a prompt line: type a command, `Enter` submits it.
The banner is `$PSVersionTable.PSVersion` read out of the bundled assembly, and `$PSHome` is the
folder the exe sits in.

## Platform support

| Platform | Status |
| --- | --- |
| Windows x64 | Shipped and tested: `PS7ISE-Setup.exe`, plus a tarball |
| Linux x64 | Shipped and tested on Ubuntu, Fedora and Arch: `.deb`, `.rpm`, `.AppImage`, an AUR recipe, plus a tarball |
| Linux arm64 | Built for every format on an ARM runner. Installed and gated on `x86_64`; an arm64 install report is welcome |
| macOS, Apple Silicon | Shipped as a `.dmg` holding `PS7 ISE.app` since 2.3.3, plus a tarball. Unsigned and unnotarised, so the quarantine flag has to be cleared once; the `.dmg` itself has not been installed on a Mac yet |

The UI is [iced](https://github.com/iced-rs/iced), which draws itself with wgpu: no GTK, no Qt,
no Electron. It opens its window through **Wayland** — an X11-only session is not a supported
target — and takes its file dialogs from the XDG desktop portal. The engine is PowerShell 7,
published self-contained, so no artifact needs .NET installed to run.

The Linux build has been run under WSL2/WSLg on Ubuntu 26.04, where the Vulkan device is
llvmpipe (software); a native desktop session with a real GPU driver has not been tested yet.

What Linux does not get is a Linux PowerShell. The SDK's portable `Modules` folder carries four
core modules rather than the several thousand commands a Windows install has, so the Commands
panel lists a few hundred and cmdlets that exist only on Windows — `Get-Service`, the Cim and
ScheduledJob ones — are absent. Tab completion works on both: it goes through
`CommandCompletion.CompleteInput`, not through PSReadLine, which has no console to work with in
a hosted runspace.

## Install

### Windows

Run `PS7ISE-Setup.exe` from the
[latest release](https://github.com/haplopeart/PS7_ISE/releases/latest). It asks for
elevation, installs to `C:\Program Files\HCW\PS7ISE`, puts `HCW\PS7 ISE` in the Start Menu
with a desktop shortcut, and registers an uninstaller in Add/Remove Programs. Nothing has to
be installed first: the installer carries the .NET runtime.

### Linux

Install the package for your distribution. All of them install to `/opt/ps7ise` with the command
`ps7ise`, and none of them has a maintainer or post-install script: they put files down, so removing one
removes the same files and no other part of the system.

```sh
sudo apt install ./ps7ise_<version>_amd64.deb        # Ubuntu, Debian, Mint: resolves its own dependencies
sudo dnf install ./ps7ise-<version>-1.x86_64.rpm     # Fedora, CentOS Stream, RHEL and its rebuilds
yay -S ps7ise-bin                                    # Arch, from the AUR (paru works too)
chmod +x PS7ISE-<version>-x86_64.AppImage && ./PS7ISE-<version>-x86_64.AppImage    # anything else
```

### Fedora / RHEL / CentOS via COPR

Enable the COPR repository and install with dnf:

```sh
sudo dnf copr enable haplopeart/ps7ise
sudo dnf install ps7ise
```

The COPR repository provides `.rpm` packages for both `x86_64` and `aarch64` on Fedora 40, 41, Rawhide, and EPEL 9.

The `AppImage` carries its own ICU, because there is no package manager behind it to ask, and starts on a
machine that has none of .NET's dependencies installed. It runs from where it is downloaded; extracting
it (`--appimage-extract`) is how you get at the payload, which is also how you make a background-job host
in it ([Background jobs](#background-jobs)).

The release `.deb` and `.rpm` are built against glibc 2.39, so they install on Ubuntu 24.04, Debian 13,
Fedora 40 and RHEL 10 or newer; the number is in each package's own dependency lines, not in prose, so it
cannot drift from the binary.

Each package `Recommends` what the application needs to draw and to ask for a filename but can run
without: a Vulkan driver (`libvulkan1` / `vulkan-loader`, and `mesa-vulkan-drivers` for a software one),
`xdg-desktop-portal` for File → Open, and `zenity`, which draws the confirm-and-warn boxes — there is no
portal interface for those.

Or unpack the tarball anywhere — it needs no root and installs nothing:

```sh
tar -xzf PS7ISE-<version>-linux-x64.tar.gz
./PS7ISE-<version>-linux-x64/PS7_ISE
```

The [Arch package](docs/aur.md) is the one artifact built from a recipe rather than shipped as a file:
`packaging/arch/PKGBUILD` is the master copy, the AUR carries it, and CI also attaches the
`.pkg.tar.zst` it built for the release, for anyone who would rather not compile anything.

There is a [flatpak manifest](packaging/flatpak/README.md) too. It is a stretch goal rather than a
release artifact: it is built by hand, it is not on Flathub (the filesystem grant an administration
tool needs is the one the store refuses), and a sandbox cannot do privileged administration no
matter how it is configured. That document lists what each permission buys and what stays out of
reach.

### macOS

Unpack the tarball and run the binary inside it. See [Signing](#signing) for what Gatekeeper
does to an unsigned build.

### Signing

The releases are not signed yet, so Windows shows SmartScreen warnings when running the
installer from the browser. A code-signing certificate is being acquired so that
`PS7ISE-Setup.exe` carries a digital signature and those warnings go away. Until then, the
installer can be trusted by running it from a copy made locally rather than from a download,
and the source is here for anyone who wants to build it themselves.

### macOS

The macOS build is unsigned and not notarised, so Gatekeeper stops it on first run: a browser
download carries the quarantine flag, and an unnotarised binary gives Gatekeeper nothing to
check. After unpacking:

```sh
xattr -dr com.apple.quarantine PS7ISE-2.3.0-osx-arm64
```

Then start it from this folder in a terminal - `./PS7_ISE` - because there is no `.app` bundle yet,
so right-click → Open has nothing to act on and no icon appears in Launchpad. The build has been run
on Apple Silicon since 2.3.0, so the two things standing between this and a drag-to-Applications
install are a bundle plus a disk image, which needs no Apple account, and a Developer ID certificate
with notarisation, which does: see [PLATFORMS.md](PLATFORMS.md).

### Linux

Nothing signs a `.deb` and nothing checks one on install, so there is no warning to work around.
A signed APT repository is worth doing only if the project comes to depend on one.

To build the installer yourself you need [NSIS](https://nsis.sourceforge.io/Main_Page). One
command does the payload and the package:

```powershell
.\build.ps1 -SelfContained -OutDir dist-setup -Installer   # -> PS7ISE-Setup.exe
```

`-Installer` hands the version that build produced to `makensis`, so Add/Remove Programs, the
setup program's own Properties sheet and the title bar of the program inside it say the same
number.

## Requirements

| | To build | To run a release artifact |
| --- | --- | --- |
| System | Windows x64, Linux x64 or arm64, macOS on Apple Silicon | the same kind as the artifact: none of them run on another |
| Rust | stable toolchain, MSVC builder on Windows | — |
| .NET | SDK 10.0 or newer | — |
| PowerShell | `pwsh` 7, because `build.ps1` is what builds it | — |
| Other | `makensis` for `-Installer`; `dpkg-deb`, `rpmbuild` and `appimagetool` for `-Package` on Linux | a Wayland session, and a Vulkan driver — a software one works, just slowly |

The release artifacts are self-contained, which is why the right-hand column is empty: they
carry the .NET runtime and PowerShell with them. A framework-dependent build needs
`Microsoft.NETCore.App` of the generation the pinned PowerShell targets (.NET 10 for 7.6) in a
system location, and nothing rolls forward across a major version, so a machine with only .NET 11
cannot start it. Off Windows, `-SelfContained` is what `build.ps1` does unless told otherwise.

## Build

`dist/` is not committed: it holds the payload of the machine that built it, and with three
platforms one folder cannot serve all three. Build it, or take an artifact from a release.

```powershell
pwsh ./build.ps1                     # engine + front-end into ./dist, self-contained off Windows
pwsh ./build.ps1 -SkipEngine         # front-end only (leaves the published engine alone)
pwsh ./build.ps1 -SkipFrontEnd       # engine only (keeps the front end already in dist)
pwsh ./build.ps1 -Package            # the above, plus artifacts/: a tarball, and on Linux the .deb,
                                     # .rpm and .AppImage (the Arch recipe is packaging/arch/PKGBUILD)
pwsh ./build.ps1 -SelfContained -OutDir dist-setup -Installer   # Windows: PS7ISE-Setup.exe
```

`-Package` prints the tarball's sha256, which is the number
[`packaging/arch/PKGBUILD`](docs/aur.md) and nothing else needs to be recomputed by hand.

The same script runs on all three systems and reads everything platform-specific off the host:
the RID, the executable names, which of the SDK's two `Modules` folders to flatten
(`runtimes/win` has the Windows-only cmdlets, `runtimes/unix` the portable subset), and the host
loader library names. It builds for the machine it is running on — a Linux payload has to be
published on Linux.

The engine files have to stay next to the exe: PowerShell derives `$PSHome`, and therefore
`$PSModulePath`, from the folder containing `System.Management.Automation.dll`, so
`dist\Modules\` is what makes the bundled cmdlets load.

## Which PowerShell you get

The version is pinned by one property in
`PowerShellEngineHost\PowerShellEngineHost\PowerShellEngineHost.csproj`:

```xml
<PowerShellVersion>7.6.11</PowerShellVersion>
<TargetFramework>net10.0</TargetFramework>
```

`Microsoft.PowerShell.SDK` **is** the PowerShell that runs — the app never looks for an
installed `pwsh.exe`, so what you build is what you get. The goal is the newest stable release
on the newest .NET it supports; a brand new minor is deliberately left alone until it has had
a few patches (`7.7.0` is skipped for now, on the grounds that Microsoft finds bugs faster than
anyone else does).

## Settings

The application keeps one small file, and it is XML, because a PowerShell user opens this file to
look at it or fix it:

| Platform | Path |
| --- | --- |
| Windows | `%APPDATA%\ps7ise\settings.xml` |
| macOS | `~/Library/Application Support/ps7ise/settings.xml` |
| Linux | `$XDG_CONFIG_HOME/ps7ise/settings.xml`, or `~/.config/ps7ise/settings.xml` |

It holds the File menu's list of recently opened and saved scripts - the last five, newest first -
and nothing else yet:

```xml
<PS7ISESettings version="1">
    <MostRecentlyUsed>
        <File path="M:\GitHub\PS7_ISE\build.ps1" />
        <File path="M:\GitHub\PS7_ISE\engine-protocol-test.ps1" />
    </MostRecentlyUsed>
</PS7ISESettings>
```

Edit it while the application is closed, since a running one overwrites it. Deleting the file is
safe: the next run starts with an empty list. A file that is not readable XML is treated the same
way rather than refused at launch, and what a path cannot be is one that is not valid UTF-8, which
no file dialog can hand over anyway.

## How it works

```
PS7_ISE.exe  (Rust, iced + iced-code-editor)
    |  writes:  L <line>  T <caret> <text>  S  X   D <verb> <argument>
    |  reads:   E <kind> <fg> <bg> <text>   C <count> <text>   Q <code>
    |           D s <reason> <line> <col> <script>   D r   D <what> <part> <of> <reply> <text>
    v
PowerShellEngineHost.exe  (.NET, Microsoft.PowerShell.SDK)
    Program.cs          the protocol
    ISEHost.cs          PSHost + PSHostRawUserInterface
    Session.cs          the runspace, the prompt loop, TabExpansion2
    DebugService.cs     breakpoints, the stop, the frames, the variables
```

One record per line, with text escaped to printable ASCII, so nothing a command prints can
break the framing. The engine is a separate process on purpose: hosting .NET in-process through
`hostfxr` fails on every entry point that touches `Microsoft.PowerShell.SDK`, and Native AOT is
closed off because `System.Management.Automation` reflects over itself. A child process also
means a runaway command cannot take the UI down with it.

The completion popup is iced-code-editor's LSP overlay, fed synchronously from the engine's `T`
verb — no PowerShell Editor Services process. The engine answers empty while the session is
busy, so an empty answer is re-asked every ~500 ms while the caret keeps the token.

The spell checker is `spellbook` (a pure-Rust Hunspell reader) with the wooorm en_US dictionary
embedded at compile time, so there is nothing to download and it works offline.

## Testing

The repository tests without a window where a window would be flaky:

```
cargo test                                  # 61 unit tests (editor, files, tabs, debug wire, spell, settings)
cargo test --test debug_flow -- --ignored   # real engine: breakpoint stop + variables, step over, continue, step into/out
cargo test --bin PS7_ISE -- engine_tabexpansion --ignored   # real engine: TabExpansion2 extends a verb prefix
```

The engine's protocol has its own gate, which drives the published engine over its real line
protocol with no window involved, and runs on every platform:

```powershell
pwsh ./engine-protocol-test.ps1 -dist ./dist
```

81 checks on Windows, a few fewer elsewhere (the five that read `Get-Service` are skipped where there is
no such cmdlet, one check appears or not depending on the data the engine returns, and the two that count
commands measure what the platform's modules contain — a few hundred on Linux, several thousand on
Windows — rather than a Windows-shaped constant). It is a gate worth keeping honest — three of its checks
used to fail on every machine for reasons that were not the engine (a completion asked while the runspace
was busy, a prompt compared against the literal `PS C:\>` on a box with a themed prompt, and a spaced path
that assumed `C:` existed).

The engine's stderr goes to `ps7ise-engine.log` in the temporary directory: `%TEMP%` on Windows,
`$TMPDIR` or `/tmp` elsewhere.

## Repository layout

| Path | Contents |
| --- | --- |
| `src/main.rs` | the iced app: tabs, toolbar, panes, status bar, file I/O, completion wiring |
| `src/spell.rs` | the Hunspell checker, string/comment span extraction, diagnostics |
| `src/engine.rs` | the child process and its record protocol, portable engine resolution |
| `src/debug.rs` | the `D` records: breakpoints, stop notifications, frames, variables |
| `data/` | the embedded spell dictionary (wooorm en_US) |
| `tests/debug_flow.rs` | ignored end-to-end tests against the published engine |
| `PowerShellEngineHost/` | the .NET engine |
| `build.ps1` | publishes the engine for the host, flattens its modules, builds the front-end. `-Package` writes `artifacts/`: a tarball on every platform and, on Linux, a `.deb`, `.rpm` and `.AppImage`; `-Installer` packages `PS7ISE-Setup.exe` with this build's version |
| `packaging/` | the `.deb`'s control file, the `.rpm` spec, the AUR `PKGBUILD`, the `/usr/bin/ps7ise` launcher, the AppImage `AppRun`, the `.desktop` entry, the icon, and `flavor` - the one line that names a Test build apart from a release |
| `engine-protocol-test.ps1` | the engine's protocol gate, per platform |
| `scripts/linux-toolchain-setup.sh` | sets up a Linux box to build and run this, and `verify` reports what a window needs |
| `scripts/enable-jobs.ps1`, `.sh` | copied into the payload: fills in a background-job host from the user's own PowerShell install, proves it with a job, and undoes itself |
| `.github/workflows/build.yml` | builds the three platforms and drafts a release with one artifact set each |
| `PLATFORMS.md` | what is Windows-only in this codebase, and how to tell on each platform whether a change worked |
| `docs/testing/cross-platform.md` | the black-box procedure for testing a Linux or macOS artifact, and the prompt to hand an OpenCode instance on that machine |
| `docs/backlog.md` | work worth doing that nobody has started, with what makes each item bigger than it looks |

## Background jobs

`Start-Job` starts a **second PowerShell**, and PowerShell looks for it at `$PSHome\pwsh` — where
`$PSHome` is this application's own folder and cannot be redirected. The application ships the
PowerShell SDK libraries it hosts and does not redistribute Microsoft's PowerShell application, so a
fresh folder has no `pwsh` and the console says so every launch. A `pwsh` elsewhere on the machine,
including one on `PATH`, cannot serve it.

The payload therefore carries `enable-jobs`, which closes the gap from **your** installation of
PowerShell — the copy is yours to run, under Microsoft's licence, and nothing in a release here
depends on redistributing it:

```powershell
.\enable-jobs.ps1 -Check    # Windows
./enable-jobs.sh --check    # Linux, macOS
```

You do not have to find that script: when jobs cannot run, the console says so above the prompt, and the
reason it gives is the one the engine measured rather than a guess.

![The offer above the prompt: the reason the engine measured, and the three things that can be done about
it](docs/v2-jobs.png)

* **Run enable-jobs** — offered when the engine's own folder is writable, which is the case for a tarball
   or an installed copy you own. It runs the script's own installer path, in the console, so you watch it
   work.
* **Copy command** — offered when the folder is not yours, which is every installed copy off Windows. The
   line it hands over already has the privilege in it — `sudo '/opt/ps7ise/enable-jobs.sh'` — so becoming
   root stays your decision at a terminal instead of something the application did to fix itself. Inside an
   AppImage not even `sudo` writes, because the payload is a squashfs mount, so there the sentence says to
   copy the payload to `~/.local/share` and run it there.
* **Dismiss** — for someone who has decided not to use jobs. It stays out of the way until the next
   launch; the absence of `pwsh` is the engine's state, not a problem to nag about.

Nothing is installed by the application itself. The command is the user's, and the script behind it is
the one that has always shipped: it fills in the job host's own files that this folder does not already
have — about 420 files, 29 MB — and never overwrites anything, so the engine keeps the assemblies this
build was published against. Run by hand, it finishes by **starting a real background job**; if that
fails, everything it copied is deleted again, so a folder where jobs do not work is never left looking as
though they do. Undo is `-Disable` / `--disable`.

```powershell
$j = Start-Job { 6 * 7 }; Receive-Job $j -Wait -AutoRemoveJob     # 42
```

Three things it refuses, all of them correct:

- **A self-contained PowerShell** — one carrying `coreclr`. Those files in the application's folder
  redirect every .NET program in it away from the machine-wide runtime, which would stop the engine
  itself from starting. Microsoft's `.deb`, `.rpm` and macOS `.pkg` are framework-dependent, and so is
  `dotnet tool install --global PowerShell --version <version>`.
- **A different PowerShell version** from the one the engine was built against, unless you say to try
  anyway (`-AllowVersionMismatch`), in which case the test job decides.
- **A folder it cannot write to.** `/opt/ps7ise` is root-owned, so re-run that one with `sudo`.

A framework-dependent job host needs the shared .NET runtime it was built for. Where that runtime sits
somewhere the system does not search by default — `~/.dotnet` from `dotnet-install.sh`, say — the
engine points `DOTNET_ROOT` at the runtime it found, so jobs work whether the app came from a terminal
or from a desktop launcher.

If you would rather not install anything: **`ForEach-Object -Parallel` works as shipped.** It takes
runspaces from this process instead of starting another PowerShell, and the engine's protocol test
gates on it. A job is also the one feature the [flatpak](packaging/flatpak/README.md) cannot have:
its payload is read-only at `/app/lib/ps7ise`.

## Known limitations

- **The 2.0 front-end is a rebuild and does not carry everything the 1.x Win32 UI had.** The
  menu bar, Commands column, console history, right-click paste, secure-string masking, the
  Administrator shield, Run Selection and toolbar icons came back in 2.1.0; what is still
  missing is console `Tab`-completion at the prompt (the script pane's completion is), the
  theme's *Follow the System* mode (light and dark are chosen by hand), and the Commands
  column's parameter-entry form - it lists commands, syntax and parameters, and inserts a
  skeleton, but does not build the line through a form.
- macOS has been run by hand since 2.3.0, on Apple Silicon, from the extracted tarball. It is not
  signed or notarised, so Gatekeeper needs the quarantine flag cleared once. From the next release the
  macOS artifact is also a `.dmg` holding a `PS7 ISE.app`, so installing means dragging -
  [backlog](docs/backlog.md) has what that still owes a real Mac.
- The debugger sets line breakpoints and nothing else: no condition, no hit count, no
  run-to-cursor. Breakpoints live in the shell, not in this window.
- An unsaved buffer runs from a temp file per tab position, so closing a tab shifts which file
  a stale breakpoint points at; save the script and reopen it to re-bind.
- Panes split at a fixed ratio; there is no draggable splitter bar.
- **`Start-Job` needs `enable-jobs` run once** — see
  [Background jobs](#background-jobs). Nothing is missing if you have never used it, and
  `ForEach-Object -Parallel` works without any of that.
- Off Windows the SDK's portable modules mean a few hundred commands rather than the several
  thousand a Windows install has, and no `Get-Service`, Cim or scheduled-job cmdlets. See
  [Platform support](#platform-support).
- Windows PowerShell 5.1 is deliberately not supported.

## License

MIT.

## Changelog

### 2.3.5

- **Auto-update check (check-and-notify).** On startup the engine queries the GitHub releases API for the latest
  non-pre-release tag. If a newer version exists, a single yellow notice line is pushed to the console with the
  release URL. No silent install, no download, no elevation. The check runs once per launch, uses the engine's
  existing `Invoke-RestMethod`, and respects the `packaging/flavor` switch so Test builds don't offer release
  versions (and vice versa). Disable via View > Follow Output.

- **Auto-scroll (follow output) for Console and Immediate panes.** A `View > Follow Output` toggle pins the
  panes to their end while output arrives, so a running command stays readable. The pin uses iced's relative
  `snap_to_end` so the panes stay at the bottom as more lines arrive. View > Follow Output releases the pin so
  scrollback stays put mid-stream.

- **COPR build fixes.** The Fedora/COPR spec now explicitly lists `lttng-ust` as a filtered dependency (the
  .NET runtime dlopen's it but RPM sees the SONAME) and the source tarball URLs now resolve to the GitHub
  release assets (the v2.3.5 release has all assets uploaded).

### 2.3.4

- **Windows on ARM64.** `PS7ISE-<version>-win-arm64-Setup.exe` and `…-win-arm64.tar.gz` are built on every
  release now, on GitHub's hosted `windows-11-arm` runner rather than cross-compiled: `PS7_ISE.exe` and
  `PowerShellEngineHost.exe` inside are ARM64 PEs (`0xAA64`), not x64 under an emulator. The setup's own stub
  is x86 — NSIS has no ARM64 stub, and 3.12 still calls its ARM64 support preliminary — so that one file runs
  under Prism while the files it installs do not. **Tested before this release was published: the project owner
  ran the ARM64 build on an ARM64 Windows PC.** What that does not cover is `enable-jobs` there — the copied job
  host wants a win-arm64 PowerShell 7, and `JobHost.TryFindSharedRuntime`'s candidate list has not been checked
  against where an ARM64 install puts its runtime (docs/backlog.md).
- **A Microsoft Store package on the release.** `PS7ISE-<version>-win-x64.msix`, packed by `makeappx` from the
  same payload, verified by unpacking what CI produced and reading the identity back. It is there because the
  Store re-signs an MSIX itself, which makes it the one Windows channel that needs no certificate of ours
  (`packaging/msix/README.md`).
- **A Chocolatey package on the release.** `ps7ise.<version>.nupkg`, packed by `choco pack` in CI with the
  digest of the Setup.exe that same build produced, and refused if the nuspec's version has not been bumped
  with the release. That is the file `choco push` takes.
- **`hdiutil verify` is retried**, three reads with back-off, so a busy macOS runner can no longer fail a
  release over an image it wrote correctly. CI measured the failure this fixes: `create` reporting success and
  `verify` answering `Resource temporarily unavailable` on the same file, minutes apart from the same step
  passing elsewhere.
- **winget, and the channels that only need a person.** The 2.3.3 submission
  ([microsoft/winget-pkgs#503411](https://github.com/microsoft/winget-pkgs/pull/503411)) cleared every automated
  gate, including Microsoft's installer scan and its silent install-and-uninstall, and waits now on a community
  moderator. `docs/packaging-channels.md` says what each remaining channel asks for and which of them are a
  submission rather than a design. GitHub Sponsors, Patreon and Buy Me a Coffee are wired into
  `.github/FUNDING.yml`.

### 2.3.3
macOS installs by dragging now, and the Arch recipe carries both architectures.

- **`PS7 ISE.app` in `PS7ISE-<version>-osx-arm64.dmg`**: `-Package` assembles the bundle — payload in
  `Contents/MacOS`, where the front end already looks for the engine — and wraps it in a disk image with an
  `Applications` drag target, so a Mac user installs by dragging instead of opening a terminal. Nothing is
  signed: notarisation needs a Developer ID, and sealing the bundle would break the first `enable-jobs.sh`
  that copies a job host into it, which is what anyone wanting `Start-Job` does. A Test build gets its own
  bundle identifier, because to macOS two bundles with one identifier are one application. Verified on the
  `macos-15` leg: the program starts from inside the bundle, and `hdiutil verify` reports the image's
  checksum VALID.
- **`ps7ise-bin` for `aarch64`**: the payload moved into `source_x86_64` / `source_aarch64` with a checksum
  array per architecture — one tarball name holds different bytes per arch — so an ARM Arch machine builds
  the same recipe with its own `makepkg`. CI still attaches only an `x86_64` `.pkg.tar.zst`, because Arch
  publishes one container image and it is amd64-only.
- **Package managers**: `packaging/winget/<version>/` and `packaging/chocolatey/` are re-validated against
  winget's 1.28.0 schema and point at this release; what a GitHub Packages **NuGet** feed is and is not good
  for is written down rather than guessed (`docs/packaging-channels.md`).
- **The other channels are now files, not plans**: `packaging/obs/ps7ise.spec` (the `.rpm` over a published
  release, for OBS and COPR, both architectures from one spec), `packaging/gentoo/` (a Portage overlay in
  folder form) and `packaging/homebrew/Casks/ps7ise.rb` (the cask for the `.dmg`, with `livecheck`). Each has
  a README with the submission commands and with what has not been run from here; the spec has been built and
  installed in a Fedora container.
- **A correction in the winget text**: the locale description said the application needs PowerShell 7
  installed. It does not — it hosts the engine itself, and only the background-job cmdlets want a licensed
  `pwsh`, which is what `enable-jobs` is for.

### 2.3.2

*Cut as a draft and superseded by 2.3.3 before it was published, so the arm64 payloads below reached users
through 2.3.3. The entry stays because the work is in the release either way.*

Linux on 64-bit ARM, and a job host that fills itself in wherever the application was installed.

- **Linux `aarch64`**: the tarball, `.deb`, `.rpm` and `.AppImage` are built for `aarch64` as well as
  `x86_64`, each built *on* an ARM runner rather than cross-compiled, both on the same Ubuntu so both carry
  the same glibc 2.39 floor. The Arch package is the one format that stays `x86_64`: Arch publishes a single
  container image and it is amd64-only, and the two ways round that were measured and refused (a
  third-party multi-arch image, and Arch Linux ARM's rootfs from a host whose certificate does not match its
  own name), so an `aarch64` Arch machine builds the same recipe from the AUR — which is the better build,
  being made by that machine's own current `makepkg`.
- **`enable-jobs` on Linux and macOS**: the script looked in the parent folder of the `pwsh` on `PATH`,
  which is `/usr/bin` for Microsoft's `.deb` and a shim directory for `dotnet tool install --global
  PowerShell`, so it reported no PowerShell installed on the two platforms where that is the normal install.
  It now asks that `pwsh` where its own install is. Measured on Ubuntu: 414 files copied, a job that returns
  42, `--disable` removing the 414 again, and a *self-contained* tarball install refused with nothing left
  behind.
- **An install you do not own**: off Windows the console hands over `sudo '<folder>/enable-jobs.sh'` rather
  than a command that cannot write, and inside an AppImage — where no privilege writes to a squashfs mount —
  it says to copy the payload to `~/.local/share` first. The engine's protocol test asserts which shape
  arrives, and installing the `.deb` as an ordinary user is now part of how that is checked.
- **Package managers**: `packaging/winget/<version>/` (three manifests, validated against winget's current
  schema, 1.28.0) and `packaging/chocolatey/` (a `.nuspec` and its two scripts) are in the tree, so those two
  submissions need an account and a PR rather than authoring. The installer's one dialog moved behind
  `IfSilent`, because both services verify by running `uninstall.exe /S` and waiting.
- **Support window**: Ubuntu 22.04 and anything older are outside it — the floor is the glibc the payload is
  built against, and a package cannot widen it. A bug report from an older release is what reopens it.

### 2.3.1
Every Linux format, and the background-job gap now offers its own fix.

- **Packaging**: a release is now a `.deb`, an `.rpm`, an `.AppImage`, a `.pkg.tar.zst` recipe for the
  AUR, and a tarball. Each is built by its own distribution's tool (`dpkg-deb`, `rpmbuild`,
  `appimagetool`, `makepkg`) over the one staged payload, and each was installed with the real package
  manager of that distribution — Ubuntu 24.04, Fedora 41, Arch — and driven through the engine's
  protocol test before it counted as an artifact: 76 checks each, against the installed payload rather
  than a build folder. The `.rpm` had two problems that only installing it found: it asked for
  `liblttng-ust.so.0`, which Fedora 41 does not have (the runtime `dlopen()`s LTTng's probes and runs
  without them, so the requirement is filtered out the way .NET's own packaging filters it), and it said
  nothing about ICU, which .NET loads by name and without which the engine aborts at startup. So the
  `.deb` depends on `libicu74 | libicu-dev`, the `.rpm` on `(icu or icu-libs)`, the Arch recipe on `icu`,
  and the AppImage — which has no package manager to ask — carries the three ICU libraries inside it,
  which AppRun puts on `LD_LIBRARY_PATH`. Measured: on a host with no ICU the extracted engine core-dumps
  and the same engine with that path starts.
- **Side by side on Linux**: a Test build installs as `ps7ise-test` in `/opt/ps7ise-test`, with its own
  command, desktop entry and icon, so `apt` or `dnf` no longer replaces the release with it. One line,
  [`packaging/flavor`](packaging/flavor.md), decides the names on every format, Windows included.
- **The background-job gap now offers what it cannot do**: the console says why jobs will not start
  there, and offers **Run enable-jobs** when the folder can be written to, **Copy command** when it
  cannot (an AppImage's payload is read-only, so the copy has to be made by hand after extraction), and
  **Dismiss**. Nothing is installed by the application itself: the command is the user's, and the script
  behind it is the one that has always shipped. This is one new record on the wire, `J`, which the engine
  emits once at startup only when jobs cannot run — it says nothing where a `pwsh` is already present.
- **The engine's protocol gate** grew a check for that offer: that it appears before the first prompt,
  that reason and command arrive as two parts, that the command names `enable-jobs.ps1` in the engine's
  own folder, and that no offer at all means a `pwsh` is present.
- 61 unit tests, and the release build is still warning-free.

### 2.3.0
The File menu remembers the last five scripts.

- **Most recently used**: below a divider, **File** lists the five scripts you opened or saved last,
  newest first, with the whole path on each row, because two `Get-Data.ps1` files are only told apart
  by their folder. Clicking a row opens it and moves it to the top. A script opened by double-clicking
  it counts too.
- **A settings file**: that list is kept in `settings.xml` ([Settings](#settings)) under the platform's
  own configuration folder, in XML with comments so it can be read and fixed by hand. Nothing about it
  can fail a launch - a missing, malformed or unwritable file is an empty list plus a line on stderr.

### 2.2.0
Linux and macOS, built and packaged by CI, and background jobs on every platform.

- **Linux (Wayland) and macOS (Apple Silicon)**: the same iced front end builds and runs on both. No
  X11 fallback is supported or tested. The macOS build is unsigned and unnotarised and has no `.app`
  bundle yet, so it starts from a terminal after `xattr -dr com.apple.quarantine`.
- **Packaging**: `build.ps1 -Package` writes a tarball on every platform and a `.deb` on Linux. The
  `.deb` has no maintainer scripts at all - it touches no accounts, groups or services - and its
  glibc floor is the build machine's, read from `ldd --version`. A flatpak manifest is in
  `packaging/flatpak/`.
- **CI**: `.github/workflows/build.yml` builds the three platforms on a tag push and attaches one
  artifact set per OS to a release. The Linux job names `ubuntu-24.04` rather than following
  `ubuntu-latest`, because the artifact's glibc floor is whatever built it.
- **Background jobs**: `enable-jobs.ps1` / `.sh` ride inside the payload and fill a job host in from
  the user's own PowerShell install - this ships no Microsoft application files - then prove it with
  a real `Start-Job` and undo themselves. The engine now points `DOTNET_ROOT` at the shared runtime it
  finds, so jobs work from a desktop launcher and not only from a terminal.
- **`ForEach-Object -Parallel`**, the background mechanism that needs no second PowerShell, is covered
  by three new checks in the engine's protocol gate (76 on Windows, 68 on Linux).

### 2.1.3
Engine update and a clean first tab.

- **PowerShell 7.6.11**: the LTS engine moves from 7.6.10 to 7.6.11 (still .NET 10).
- **Blank Untitled tab**: the script pane used to open with a welcome comment and a
  `Get-Sum` demo function. An Untitled tab is now an empty document, ready for code.

### 2.1.2
Three UI finishes: real dropdowns, legible tooltips, no console window.

- **Menu bar dropdowns**: the items hung open as a horizontal row that pushed the whole window
  down, ribbon-style. Each title now drops a vertical list over the content, standard placement:
  below when there is room, above near the bottom edge, clamped inside the window. Greyed rows
  and the enable rules are unchanged.
- **Tooltips**: the theme-default bubble drew light text over whatever was behind it. Toolbar
  tooltips now sit on an opaque silver plate with black text and a border.
- **No console window**: the exe was built as a console application, so Windows opened a black
  command window before the ISE and kept it for the whole session. It is a GUI application now;
  nothing spawns a console.

### 2.1.1
The interface no longer freezes while a native dialog is open.

- **No more hangs**: About, Open, Save As and the *discard unsaved changes?* prompt
  ran their native dialogs inside the UI event loop, so the window stopped painting
  and Windows reported *Not Responding* until the dialog was dismissed. They now run
  as background tasks; the dialog looks the same and the window keeps repainting.

### 2.1.0
The v1 features the 2.0 rebuild left out, plus the light-mode readability fixes.

- **Menu bar** (File / Edit / Debug / View / Help) with the v1 items and the same enable rules -
  the resumes grey out until the shell is actually held.
- **Commands column**: the v1 right-hand pane. The session's commands filtered by module and
  name, syntax, synopsis, parameter list, *Insert at caret* (name plus mandatory parameters as
  placeholders) and *Run*. Modules the background verifier says will not load are hidden.
- **Console history**: `Up`/`Down` recall the typed commands, and the half-typed line comes back
  when the walk passes the newest entry. Password lines never enter the history.
- **Right-click paste** in the console pane, as in v1.
- **Secure-string masking**: when the shell asks for a password
  (`Read-Host -AsSecureString`) the prompt draws dots, the transcript shows `PS> ****`, and the
  text stays out of the history.
- **Administrator shield** on the toolbar (and Help menu): relaunches elevated through the
  shell's own `runas` verb, passing the same script arguments, and only closes this instance
  once the new one is on its way.
- **Run Selection** (`F8`, toolbar, Debug menu): the selection goes to the prompt as typed
  lines; nothing selected runs the whole script.
- **Toolbar icons with tooltips** replace the text buttons; the glyphs are inline SVG so the
  build still needs no image assets, the set re-tints itself per theme, and the shield keeps
  Windows' own elevation colours.
- **Keyboard**: `F5` Run (Continue while stopped), `F8` Run Selection, `F9` breakpoint, `F10`/
  `F11`/`Shift+F11` step, `F1` Help, `Esc` dismisses the menu — through unhandled events, so the
  editor keeps its own keys and the console input keeps `Up`/`Down`.
- **Light mode is readable**: console colours meant for the dark pane are mapped to solid dark
  tones on light (hue kept, washed-out grey goes black), and the script pane now restyles with
  the theme - it used to stay on its original palette through the switch.
- Tests: 44 unit tests (history walk, masked submit, colour mapping, selection fallback, menu
  enable rules, command skeleton) and 3 icon tests, on top of the ignored end-to-end engine
  tests. Release build warning-free.

### 2.0.0
The large component change: the script pane and the whole front-end move from native Win32
controls to **iced + iced-code-editor**. The engine and its wire protocol are untouched, so the
shell, the debugger verbs and the record framing behave exactly as in 1.x.

- **Script pane on `iced-code-editor`**: PowerShell syntax highlighting, code folding, a search
  and replace bar (`Ctrl+F` / `Ctrl+H`) with match counter, diagnostics display.
- **Tabs**: each script keeps its own editor and undo history; Open/Save/Save As through native
  dialogs; dirty tabs mark `●` and closing one asks before discarding; `PS7_ISE.exe demo.ps1`
  opens the file at startup.
- **Live caret position** (`Ln n, Col n`) and breakpoint count in the status bar, current file
  name beside them.
- **Command completion via the engine's own `TabExpansion2`**, shown in the editor's LSP-style
  overlay at the caret, with a ~500 ms re-ask while the session is busy answering empty.
- **Spell checking** of strings and comments with an embedded en_US Hunspell dictionary — red
  squiggles, no network, code tokens untouched.
- **Debugger UI on the new toolkit**: breakpoint toggle, the step bar while stopped, call stack,
  frame variables, immediate evaluation — same engine verbs as 1.x, plus a fix where Continue
  ending a run could leave the status bar claiming "Running...".
- Engine resolution is portable: native apphost next to the exe, falling back to
  `dotnet PowerShellEngineHost.dll`.
- Tests: 35 unit tests plus 4 ignored end-to-end engine tests (breakpoint + variables, step
  over → continue, step into → step out, TabExpansion2 completions).

### 1.7.0
- **The script pane now offers command completion, in both languages.** A short list of what the
  session can run - the PowerShell commands it lists in its own Commands column, plus the `cmd.exe`
  batch words a `.bat` script needs - follows the caret as you type and drops the choice under it.
  Arrows walk the list, `Tab` or `Enter` takes it, `Esc` puts it away. It is a list box the
  program owns, floating over the native editor rather than replacing it, so the pane stays the
  control it always was and the list takes its colours from the theme.
- **The script pane's new text now takes the mode's colour.** The pane coloured what was already on
  the page but left the control's own default at the factory black, so the first keystroke in an
  empty pane showed as black on the dark background. The default character format is pinned to the
  palette's text colour, so new typing is light on dark and dark on light.
- **The window can be light or dark on purpose.** The View menu now offers *Light Mode*, *Dark Mode*
  and *Follow the System*: the first two override the operating system's app mode and the switch is
  applied to the window at once - the frame, the panes, the gutter and the script pane repaint from
  the new palette, the common controls and the title bar are re-asked the same way a change of the
  system theme is - while *Follow the System* goes back to mirroring it.

### 1.6.5
- **Fixed copying from the command pane.** The copy came from the lines above what was highlighted
  and stopped short of the end of it. It sliced the pane's text with the selection's character
  offsets, and those two are not counted on the same ruler: a selection counts a line break as one
  character, while the text read back out of this control spells every break `\r\n` - two. So the
  text shifted further back, and the copy fell shorter, one character for every line the selection
  crossed. The control does the copying now, through `WM_COPY`, so the range and the text come from
  the same place; `harness\test_console_copy.ps1` fails against the old code and passes against this.

### 1.6.4
- **The command pane now finds the native tools the user's profile calls.** A host started from a
  trimmed or stale environment - an installer, a shortcut, an IDE - carried that launcher's PATH,
  which can omit the per-user `%LOCALAPPDATA%\Microsoft\WindowsApps` aliases where an app installed
  the oh-my-posh way keeps its executable. The profile then failed on its first line with
  "The term 'oh-my-posh' is not recognized" while every ordinary terminal worked. The engine now
  rebuilds its PATH from the registry - the machine value plus the user value, each `%var%`-expanded,
  merged over what the launcher supplied and keeping every entry - so the profile finds the same
  tools the user's own terminal does.
- **The documentation shows both Windows app modes.** Two screenshots, Light and Dark, replace the
  single older one, with text saying what follows the theme - everything this program draws - and
  what deliberately does not: the console pane stays a dark terminal so the text colours PowerShell
  reports for its own output keep working.

### 1.6.3
- **Fixed Backspace deleting the startup text.** The prompt and the banner that loads when the
  window opens ("PowerShell 7.6.10 ...", "PS C:\Program Files\HCW") can no longer be erased: the
  key is swallowed before the RichEdit control itself deletes anything, so backspacing only ever
  acts inside the line being typed.

### 1.6.2
- **Fixed F9 breakpoint toggling** so it works reliably before the first debugger stop.
- Added live harness tests for **Read-Host -AsSecureString** masking and **editor-pane caret/selection** behavior.
- Bumping version to 1.6.2 to capture the full remediation and its live verification.

### 1.6.1
A release taken out of a full audit of the code, so it is mostly behaviour that was wrong quietly.

- **The line you typed stays in the console.** It used to vanish as Enter was pressed: the pane is
  the scroll-back plus the line being typed, and the submitted line was cleared instead of becoming
  scroll-back. An exchange left nothing behind but prompts.
- **A password is no longer printed.** `Read-Host -AsSecureString` and `Get-Credential` ask for
  their line un-echoed, so the window stars over the typing, echoes stars into the scroll-back,
  keeps the line out of the command history, and will not send it to `TabExpansion2`.
- **An elevated session does not load the PowerShell profiles**, because they are files an ordinary
  process could rewrite; `PS7ISE_LOAD_PROFILES=1` says load them anyway.
- **`PS7ISE_INJECT=1`** is now what turns on the scripted keyboard. Asking for a log file no longer
  also lets any process running as you type into the window.
- **Ctrl+C in the moment before a pipeline has a name** - while a cold command is still being parsed
  - stops the command instead of doing nothing.
- **A module the background verifier condemns now empties its part of the Commands column**, and the
  module dropdown selects the module its box names when a filter is on, rather than the row below it.
- **`cd C:\Pro` and Tab keeps the whole path.** The completion record was split into too many fields
  and truncated every item at its first space.
- **Ctrl+V at the prompt waits out a clipboard another process still holds**, and says whether it was
  busy or empty when it could not have either.
- Console scroll-back is capped at 120 000 units (from 400 000) and command history at 500 lines: the
  pane rewrites the whole document, so a long session was paying for text it had scrolled past.
- **Run Script on an unsaved or edited script says so**, because that is why its breakpoints will not
  bind. A stopped script's unread requests are refused rather than left for the next stop to answer,
  and `EnterNestedPrompt` explains what to do instead of throwing.
- The uninstaller deletes what the installer installed and leaves the rest of the install folder
  alone, and `.\build.ps1 -Installer` builds the setup program with the version it just built.
- Tests: `engine-protocol-test.ps1` covers `T` completions including the ones with spaces, a line
  that must not be echoed, and the `Q` record the session closes with.
- Repository: `PS7ISE-Setup.exe` and a stale `.app-test\` payload are no longer tracked, and
  `.gitattributes` keeps line-ending conversion away from the built payload.

### 1.2.1
- `PS7ISE-Setup.exe` carries a version resource, so its Properties sheet says which build it is
  instead of leaving File version and Product version blank. Nothing else changes.

### 1.2.0
- The toolbar carries pictures instead of words, like the original ISE: New, Open, Save, Run
  Script, Run Selection, Stop, Clear Command Pane, Help, and the Administrator shield.
- Every toolbar button has a tooltip naming the command and the key that does the same thing.
- The pictures are drawn when the window is built, so the build still needs no image files, no
  icon resources and no extra crates. A machine without GDI+ gets the words back.

### 1.1.0
- The GUI follows the OS theme, including Dark mode.
- Panes and the command list column resize with the window.
- The command list font is larger and more readable.
- The user's PowerShell profile (`$PROFILE`) is automatically loaded.
- Command prompt colours are preserved and no longer inherited from the previous output.
- Modules that fail to load in PowerShell 7 are automatically excluded from the command list,
  with the reason for failure logged to the debug console.
- Minor installer and versioning corrections.

### 1.0.9
- Commands panel implemented.
