# Platforms

The front end was Win32, then became [iced](https://github.com/iced-rs/iced), and now builds on
three systems. This file is for whoever works on one of them next — usually from a machine that is
not the one the bug was reported on. It records three things: what each platform actually gets,
what is Windows-only in the code (as opposed to by accident), and how to tell whether a change
worked there.

The last section is the one that cost the most time so far, so read it before inventing your own
verification.

## What each platform gets

| | Windows x64 | Linux x64 / arm64 | macOS Apple Silicon |
| --- | --- | --- | --- |
| Build | `.\build.ps1` | `pwsh ./build.ps1` | `pwsh ./build.ps1` |
| Default engine publish | framework-dependent | self-contained | self-contained |
| Artifact | `PS7ISE-Setup.exe` (NSIS), tarball | `ps7ise_<v>_<arch>.deb`, tarball; flatpak by hand | tarball |
| Window system | Win32 | **Wayland** (no X11 fallback) | Cocoa |
| File dialogs | the shell's own | XDG portal, zenity fallback | `NSOpenPanel` |
| Confirm/warn dialogs | the shell's own | **zenity** — there is no portal API for these | native |
| Elevation (the shield button) | UAC via `runas` | says it is a Windows feature | same |
| Status | shipped, installed, run | shipped, installed, run — under WSLg first, then on real hardware since 2.2.0 | shipped since 2.3.0, run by hand on Apple Silicon; unsigned |

`pwsh ./build.ps1`, not `./build.ps1`, off Windows: a copy that crosses a filesystem boundary
loses its executable bit, and `bash` will say *Permission denied* about a script that is fine.

## What is genuinely Windows-only

Small list. If you are porting something and it is not here, it is probably already portable and
the bug is somewhere else.

**Front end** — eleven `cfg(windows)` sites, all in two files:

- `src/engine.rs` — `CREATE_NO_WINDOW` on the engine spawn (a console would flash);
  `DOTNET_ROLL_FORWARD=LatestMinor` and `strip_loader()`, both of which belong to a
  *framework-dependent* engine and would break a self-contained one; the apphost name list
  (off Windows there is also an extension-less `PowerShellEngineHost`).
- `src/main.rs` — `run_as_admin()` (UAC), `shell_exec()` / `open_url()` (`ShellExecuteW`; the
  portable path uses `xdg-open` / `open`).

**Engine (`PowerShellEngineHost/`)** — four gates, all in `OperatingSystem.IsWindows()` calls:

- `NativeConsole.cs` — how the engine's standard handles are redirected: `SetStdHandle` and
  `GetStdHandle` on Windows, `pipe`/`dup`/`dup2` on POSIX.
- `NativeOutputPump.cs` — the OEM code page translation, which has no meaning off Windows.
- `Session.cs:200` — `Set-Location` to the current directory at startup.
- `Session.cs:474` — `Set-ExecutionPolicy`, a Windows-only concept.

**By nature, not by omission:**

- The SDK ships only its portable `Modules` subset off Windows: about 300 commands on linux-x64
  against roughly 4000 on Windows. `Get-Service`, the Cim cmdlets and the scheduled-job ones do
  not exist there. `engine-protocol-test.ps1` skips or re-bases its checks accordingly rather
  than asserting a Windows-shaped constant.
- There is no PSReadLine in a hosted runspace on any platform. Tab completion goes through
  `CommandCompletion.CompleteInput`, which is why it works everywhere.
- **Background jobs (`Start-Job`) work only after `enable-jobs` has been run once.** A job is a second
  PowerShell, started at `$PSHome/pwsh`; the published engine carries the SDK's libraries and no `pwsh`
  under any name, and `$PSHome` cannot be reassigned, so a distro `pwsh` or one on `PATH` does not
  help. `JobHost.cs` says this at every launch until the folder has a job host. The decision was taken
  not to redistribute Microsoft's PowerShell application, and `enable-jobs` copies it from the user's
  own install instead (README: *Background jobs*). Three findings from making that work, since they are
  not obvious from the outside:
  - Four files are not enough. `pwsh` + `pwsh.dll` + `.deps.json` + `.runtimeconfig.json` resolves the
    runtime and then fails inside `System.Management.Automation`'s initialisation, because the job
    host's dependency closure is not the SDK's. The script fills in every file it is missing — 414 on
    Linux, 421 on Windows — and proves the result with a real `Start-Job`, because a host that cannot
    initialise still answers `$PSVersionTable` with a usage banner.
  - A **self-contained** source install must be refused: its `coreclr`/`hostfxr` in the payload folder
    break the engine, which is framework-dependent on Windows (`build.ps1` strips those same files for
    the same reason).
  - A framework-dependent `pwsh` needs the shared .NET runtime, and a payload's own bundled runtime
    does **not** serve it. `~/.dotnet` from `dotnet-install.sh` is not on the apphost's default search
    path, so the engine exports `DOTNET_ROOT` at the runtime it found; without that, jobs work from a
    terminal and fail from a desktop launcher.

## How to tell whether it worked

**Engine changes: no screenshot needed.** `pwsh ./engine-protocol-test.ps1 -dist ./dist` drives the
published engine over its real line protocol — startup, prompt, output records, command list,
metadata, completion, debugger, exit code. 73 checks on Windows, 68 elsewhere. It is the fastest
true evidence there is and it is the gate CI cannot skip. The engine's own stderr goes to
`ps7ise-engine.log` in the temporary directory (`%TEMP%`, or `$TMPDIR` / `/tmp`).

**UI changes: a screenshot, and know which capture works.**

- **Windows.** Start the exe, find its window by pid (`EnumWindows` +
  `GetWindowThreadProcessId`), `SetForegroundWindow`, then `Graphics.CopyFromScreen` of the rect
  from `GetWindowRect`. Match on pid, not title: a `GetWindowTextW` probe here returned a single
  character for a title the taskbar reads correctly.
- **Linux under WSL2/WSLg.** The window appears on the *Windows* desktop, so capture it from
  Windows as above. Do not try to capture from inside WSL: `grim` fails (no
  `wlr-screencopy-unstable-v1`), `magick import` is broken on Ubuntu 26.04, and an X11-only
  capture of a Wayland window comes back black. `xwininfo -root -tree` will not list it either —
  it is a Wayland window.
- **macOS.** Nothing established yet — `screencapture` is the obvious first try. Say what you used.
- Match a window by its title `PowerShell 7 ISE v<x>`; only `WM_CLASS` is `PS7_ISE`, so matching
  top-levels on the process name misses it.
- **Read text at full resolution.** A downscaled screenshot will happily show you a window that
  says nothing; crop the console region before reading it.

**A window that does not appear on Linux is usually the environment, not the app.** Two things
stop it, and `sudo ./scripts/linux-toolchain-setup.sh verify` reports both:

- the compositor socket: WSLg keeps `wayland-0` in `/mnt/wslg/runtime-dir` while
  `XDG_RUNTIME_DIR` is `/run/user/<uid>`, so iced dies with `Create event loop:
  WaylandError(NoCompositor)`, which reads like broken WSLg. `linux-toolchain-setup.sh display`
  links it.
- the render node: `/dev/dri/renderD128` is `root:render 0660` and WSL applies no logind
  `uaccess` ACL, so the account needs `render,video` — and that needs `wsl --terminate <distro>`,
  a new shell will not pick it up.

Neither belongs in a package: a `.deb` postinst must not add anyone to a group.

`MESA-EGL: warning: failed to get driver name for fd -1` and `ZINK: failed to choose pdev` are
harmless EGL probe noise. wgpu uses Vulkan; under WSL that device is llvmpipe (software) because
no D3D12-backed Vulkan ICD is packaged for the distro. `vkcube` picks the same device, so if
`vkcube` renders, the app can too.

An app that exits about 6 seconds after launch with `Io error: Broken pipe (os error 32)` is a
WSLg session dropping the compositor, seen repeatedly and not our bug.

## Smoke checklist

Run this on any platform after a change that touches the window, the console, or file I/O. It is
short because everything above already covers the engine.

1. Window appears, titled with the version, in both dark and light themes.
2. Console shows the banner and a prompt; `Get-Process | Select-Object -First 2` paints a table.
3. `Tab` completes at the console prompt **and** in the script pane.
4. New script, type, `F5` runs it; the script's output lands in the console.
5. File → Open shows a dialog and loads a `.ps1`. **Off Windows this needs a portal service or
   zenity installed.** With neither, nothing happens at all — rfd logs to `log` and returns
   `None`, and the app treats that as "cancelled", so a silent no-op means look here first.
6. Close a dirty tab: a confirm dialog appears. Without zenity the tab will not close, which is
   fail-safe (nothing is discarded) and equally silent.
7. F1 opens a browser (`xdg-open` / `open` off Windows).
8. Debug: a line breakpoint stops, variables show, step over and continue work.
9. File → lists the five scripts opened or saved most recently, newest first, and clicking a row opens
   it and moves it to the top. The list survives a restart; it lives in `settings.xml` (README:
   *Settings*), so deleting that file is how you get back to an empty menu.

## Packaging, per platform

One rule covers every Linux format, and it is the glibc floor: a binary linked against a newer glibc
references symbols an older one does not have, and no package format can widen that. Everything CI
builds now comes from `ubuntu-24.04` (glibc 2.39), so it runs on Ubuntu 24.04, Debian 13, Fedora 40, RHEL 10
and current Arch, and refuses to start on anything older - which rules out Ubuntu 22.04 (2.35), Debian 12
(2.36), Fedora 39 (2.38) and RHEL 9 (2.34). Widening a format's reach means building
that format on an older base image, not widening a `Depends:`.

**Linux is built for two architectures**, `x86_64` and `aarch64`, on the same Ubuntu for each — GitHub
gives public repositories `ubuntu-24.04-arm` free, and building on the target instead of cross-compiling
means `build.ps1` changes nothing and both artifacts carry the same floor. Support for Ubuntu 22.04 and
anything older is explicitly out of the window (see `README.md`); a report from an older release is when
that is revisited. Per-format, the arm64 difference is only ever the *name*: `arm64` for dpkg, `aarch64`
for rpm and appimagetool — whose own packager is downloaded per machine architecture.

One format does not follow to `aarch64`: **the Arch package stays `x86_64`**. Arch publishes one container
image and it is amd64-only (measured: the Docker Hub API for `library/archlinux:latest` lists `amd64` and
nothing else, so a pull on an ARM runner exits 125). The alternatives were measured and refused — Arch Linux
ARM publishes rootfs tarballs rather than images, and its download host fails certificate validation on
three independent TLS stacks (schannel here, OpenSSL on the runner, Node fetch), which is why its own
downloads page links them over `http://`; the multi-arch Arch images on ghcr.io belong to a third party.
Building a package nothing can install would also break the rule this section exists to enforce: install it
with the distribution's own package manager before calling it a release artifact. `aarch64` Arch users get
the same `PKGBUILD` from the AUR, built by their own current `makepkg`, which is the better build of the two
(`docs/aur.md` has the per-arch source arrays that make that work).

| Format | Tool | What it wanted that the `.deb` does not (all measured, all in the tree) |
| --- | --- | --- |
| `.deb` | `dpkg-deb` | nothing new — no maintainer scripts, glibc floor read from `ldd --version`, plus `libicu74 \| libicu-dev` |
| `.rpm` | `rpmbuild` | `%global __requires_exclude ^liblttng-ust`: the ELF names the SONAME the *build* machine's LTTng had, and a dlopen is not a link, so left in it made the package uninstallable on Fedora 41 ("nothing provides `liblttng-ust.so.0`"). Plus `Requires: (icu or icu-libs)`, and `debug_package %{nil}` with `__strip /bin/true`, because rewriting a .NET apphost or `libcoreclr` with a toolchain that does not own them is how a payload stops starting |
| `.pkg.tar.zst` (Arch) | `makepkg`, in an Arch container | nothing hand-assembled: pacman reads a package's own `.PKGINFO` and `.MTREE`, so an archive built without `makepkg` is not a package. The container is a base system and needs `fakeroot` (makepkg refuses to run as root) and `debugedit`; the recipe carries `options=('!debug' '!strip')`, because Arch's default is to split a `-debug` package out of those 4 000 binaries. Arch spells the dependencies differently — `vulkan-icd-loader`, not `libvulkan1` — which is the one part of `packaging/arch/PKGBUILD` that is not a translation of `packaging/debian/control` |
| `.AppImage` | `appimagetool`, `mksquashfs` | `file` and a downloader (both absent from a bare image; the tool stops with "file command is missing but required"), `ARCH=x86_64` stated rather than guessed from an ELF, and `APPIMAGE_EXTRACT_AND_RUN=1` because the tool is itself an AppImage and a container has no FUSE. Payload at `usr/lib/<package>`, `AppRun` execs it, and **the three ICU libraries are bundled**: see below. It also prints 271 warnings that files "have mode 0744, need at least 0755" — **cosmetic, do not silence it with `chmod -R`**: the apphost is 0755, a managed `.dll` is not a program, and inside a mounted or extracted AppImage every file belongs to whoever ran it. Measured with the published AppImage as a user who is not root: it extracts, the gate passes 76, and nothing says `Permission denied` |

**ICU is the dependency no package manager will find for you.** Nothing in the payload's ELF references
it — .NET `dlopen()`s it by name at run time — so the automatic dependency generators miss it in both
directions: no package asks for it, and no tool warns. Without it the engine aborts at startup ("Couldn't
find a valid ICU package installed"), which is what a minimal Fedora does. Hence `libicu74 | libicu-dev`
in the `.deb`, `(icu or icu-libs)` in the `.rpm`, `icu` in the Arch recipe, and for the AppImage — which
has nobody to ask — the libraries themselves, copied into `usr/lib` under the SONAME .NET probes for, with
`AppRun` putting that folder on `LD_LIBRARY_PATH`. Measured on a host with no ICU: the extracted engine
core-dumps, the same engine with that path starts and answers the protocol.

**Naming is the side-by-side mechanism**, on every format, from one file:
[`packaging/flavor`](packaging/flavor.md). A package manager keys an install to the package name, so a Test
build that keeps the name replaces the release whatever it was built from; `test` renames the package, the
folder, the command, the desktop entry and the icon together, and puts the engine version in the desktop
entry's `Name` because that is the only part of an entry a launcher shows.

Measured with the two published `.deb`s in one bare Ubuntu 24.04: `apt` installs `ps7ise` 2.3.1, then
`ps7ise-test` 2.4.1, and keeps both — `dpkg -l` lists two packages, `/opt/ps7ise` and `/opt/ps7ise-test`
stand side by side, `/usr/bin/ps7ise` and `/usr/bin/ps7ise-test` both exist, the two desktop entries read
`PowerShell 7 ISE` and `PS7 ISE (PowerShell 7.7.1 engine)`, and the engine protocol test passes 76 checks
against each installed payload. Removing `ps7ise-test` leaves 259 entries in `/opt/ps7ise`, runnable, and
nothing of the test build behind — which is the property that v2.4.0 lacked.

Verifying any of them without a GUI is the trick already used on every platform, and it is not optional:
**install the package inside its own container with its own package manager, then run
`engine-protocol-test.ps1` against the installed payload**. That proves files landed where the package said
they would, that the dependency lines are satisfiable on a distribution that is not the build machine, and
that the engine really starts. A package nobody installed is a build product, not a release artifact — the
`.rpm`'s two dependency faults above were invisible until `dnf` tried to resolve it on Fedora.

WSL has no part in *building* any of it: GitHub's Linux runners are real Linux, and a distro container
gives the exact glibc and package-manager behaviour wanted. WSL distros are useful for the hands-on
testing from a Windows box, and the traps there are listed above (WSLg's compositor socket, `/dev/dri`
group membership, and FUSE for an AppImage — containers need `podman run --device /dev/fuse`, or the
extract-and-run path).

**macOS.** `-Package` builds `PS7 ISE.app` and carries it in `PS7ISE-<version>-osx-arm64.dmg` beside the
tarball. Neither needs an Apple Developer ID: a disk image is a container (`hdiutil create`) and a bundle is
a directory layout with an `Info.plist`. What a Developer ID ($99/yr) plus notarisation buys is the removal
of one step - without it Gatekeeper still blocks a first launch of anything that arrived with the quarantine
flag, so the `xattr` line stays in the release notes.

- The payload sits in `Contents/MacOS` beside the executable, because that is where `src/main.rs` already
  looks for the engine (`current_exe().parent()`). No second lookup path, and no shell script standing in
  front of the program to swallow a signal.
- **Nothing is sealed.** `codesign` on the bundle, even ad hoc, is what breaks the first
  `enable-jobs.sh` that copies a job host into `Contents/MacOS` - a sealed bundle fails its own seal and the
  app stops launching, for a file the user added deliberately. Each Mach-O keeps the ad-hoc signature its
  own toolchain gave it, which is all Apple Silicon needs in order to exec. `enable-jobs.sh` therefore still
  writes into the folder it lives in, which means `/Applications` needs `sudo` and `~/Applications` - which
  macOS honours, and which appears in Launchpad - does not. The console's job-host offer names the `sudo`
  form when the folder is not the user's, as it does for `/opt/ps7ise`.
- The icon is generated at build time from `packaging/icons/ps7ise.png` (256 px) into an `.iconset` and
  `iconutil`'s `.icns`, so the set stops at 256 and its `@2x` entries are downscales of the master. A Dock
  tile at maximum zoom is soft until someone draws a 1024 master; that is the only reason it is soft.
- `build.ps1` starts the program from inside the bundle it just assembled and reads the answer: a runner
  with a window server gets "stayed up", a headless one gets winit complaining about the display. A bad
  `Info.plist`, an unexecutable Mach-O or a wrong architecture says something else and fails the build.
  Measured on the `macos-15` runner: the app started from the bundle and stayed up, `hdiutil verify`
  reported the `.dmg` checksum VALID. **No human has yet dragged it into `/Applications` on a real Mac**, so
  what is proven is that the bundle launches, not that it behaves once installed.
- `build.ps1` retries `hdiutil verify` three times, which is not defensiveness for its own sake: on
  12 December 2026 CI saw `create` print `created:` and `verify` answer `unable to recognize … (Resource
  temporarily unavailable)` on that file, on the Test leg, while the same step passed on the other leg
  minutes earlier. The helper asks diskarbitration, and a busy runner holds it. Three failed reads still
  fail the build, so a genuinely broken image is still refused.
- A `.dmg` of a `.app` is also what a Homebrew cask asks for, so that channel is no longer blocked on
  packaging, only on the signature it would prefer (`docs/packaging-channels.md`).

## Rules for this work

- **Do not modify `main` for experiments.** Version-policy trials (a new PowerShell minor before
  it has patches) live on their own branch. `dist/` and `artifacts/` are not tracked on the
  cross-platform branch — one payload folder cannot serve three platforms.
- Wayland only. Nobody is testing an X11-only session, so do not add X11 shims for it.
- Installers and `.deb` maintainer scripts never touch accounts, groups or services. The `.deb`
  here has no maintainer scripts at all, which is the cheapest way to keep that promise.
- The `.deb`'s glibc floor is the build machine's, read from `ldd --version` and written into
  `Depends`. To support older distributions, build on an older distro or an older runner image —
  nothing in the control file widens it.
- macOS artifacts are unsigned and unnotarised, so the release notes must carry the
  `xattr -dr com.apple.quarantine` line. Same posture as the unsigned Windows installer.
- `cargo` may not be on `PATH`; the release build must stay warning-free.
