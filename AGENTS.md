# Project rules

## PowerShell version policy

**This is the `Test` branch.** It runs `7.7.1` on `net11.0` as front end `2.4.1`, in a pre-release that
installs to `C:\Program Files\HCW\PS7ISE-Test` with its own Add/Remove Programs entry and shortcuts,
beside a release rather than on top of it - and on Linux it is the same trick under different names,
because `packaging/flavor` reads `test` here and `release` on `main`: the package becomes `ps7ise-test` in
`/opt/ps7ise-test`, with its own command, desktop entry and icon ([`packaging/flavor.md`](packaging/flavor.md)).
Do not "correct" these versions back to what `main` carries, do not flip that one line, and do not merge
this branch into `main`: 7.7 reaches the release line by `main` raising its own `<PowerShellVersion>` once
this pre-release has been run on all three platforms, which keeps the release line's history free of a
test branch's commits. Everything else in this file applies to both.

- Ship the **newest stable PowerShell 7 on its newest supported .NET**. The release line (`main`) is
  `7.6.11` on `net10.0` (.NET 10) - LTS - until the 7.7 pre-release has been run on all three
  platforms. Do not drop to an older framework to make a build easier.
- **Do not chase a release on the day it lands.** A fresh minor stays unpicked until it has had
  patches. `7.7.0` had none when it appeared; `7.7.1` is the first patched build of that minor, so it
  is the one worth adopting - and it goes to the `Test` branch first, which carries it as front end
  `2.4.1` in a pre-release, before `main` takes it.
- The engine's version is `<PowerShellVersion>` in
  `PowerShellEngineHost\PowerShellEngineHost\PowerShellEngineHost.csproj`. Bumping it means also
  setting `<TargetFramework>` to the framework that release is built for (`net8.0` for 7.4, `net9.0`
  for 7.5, `net10.0` for 7.6, `net11.0` for 7.7 - the 7.7 SDK package targets `net11.0` only, it will
  not restore against `net10.0`) - a mismatch is a restore error, not a warning. Nothing else names a
  PowerShell version: `build.ps1` finds the module folder by pattern, and the workflow reads the SDK
  generation out of `<TargetFramework>` rather than naming one.
- The **application's** version is `[package] version` in `Cargo.toml`, and that is what a release is
  named by: CI refuses to build a tag whose number disagrees with it, so `v2.3.0` requires
  `version = "2.3.0"`. The number must be plain digits - the comparison reads the numeric prefix only,
  so `v2.3.1-rc1` fails the check rather than matching `2.3.1`. Mark a build pre-release on the
  release itself, not in the version string. `build.ps1` raises the patch number unless
  `-SkipVersionBump`, which is what a tagged build must use (and what CI passes).
- After a bump, `.\build.ps1`. `dist\` is **not tracked** on this branch: it holds the payload
  for the machine that built it, and the app now targets three platforms, so a committed copy
  would be a payload two thirds of clones cannot run. CI builds one per OS and attaches each
  to the release. Merging into a branch that still tracks `dist\` deletes it, which is the intent;
  say so in the merge rather than restoring it.
- `-Package` writes `artifacts\` (also untracked): a tarball on every platform and, on Linux, a `.deb`,
  an `.rpm` and an `.AppImage`. Arch is the exception - `packaging\arch\PKGBUILD` is the artifact's source,
  CI builds the `.pkg.tar.zst` from it in an Arch container and prints the three `sha256sums` a release
  needs (see `docs\aur.md`). The Windows installer is a separate switch, `-Installer`, and is **not**
  tracked either: `PS7ISE-Setup.exe` is a 48 MB build product and a release attaches one copy of it.
  Build it with `.\build.ps1 -SelfContained -OutDir dist-setup -Installer`, which hands the
  current version to `makensis` so Add/Remove Programs cannot disagree with the exe inside.
- **`packaging\flavor` is one line, `release` or `test`, and it is the whole side-by-side mechanism.** A
  package manager keys an install to the package name, so the Test branch ships `ps7ise-test` in
  `/opt/ps7ise-test` - command, desktop entry, icon and AppImage name with it - and cannot overwrite a
  release. `main` carries `release`, `Test` carries `test`; it flips with the identity in
  `PS7ISE-Installer.nsi`, never instead of it. Do not "fix" it on either branch.
- **ICU is a runtime dependency nothing declares for you.** .NET `dlopen()`s it by name, so no ELF
  references it, no automatic dependency generator sees it, and without it the engine aborts at startup.
  The `.deb` and `.rpm` say it explicitly, and the AppImage carries the libraries. Do not remove any of
  that because `ldd` says the payload is complete - it is not (`PLATFORMS.md`, *Packaging, per platform*).
- **Linux ships two architectures**, `x86_64` and `aarch64`, from two CI legs on the same Ubuntu each: the
  app is built *on* the architecture it is named for, never cross-compiled, so `build.ps1` asks the host and
  needs no `-Target`. Every format carries the arch in its file name, so nothing renames; what differs per
  format is spelling (`arm64` for dpkg, `aarch64` for rpm and appimagetool) and, for the Arch recipe, the
  `arch=()` line and `_rid`. The Arch package itself is **x86_64 only**: the official `archlinux` image has
  no arm64 manifest and there is no trustworthy arm64 Arch image to pull, so aarch64 Arch users build the
  same recipe from the AUR (`PLATFORMS.md`, *Packaging, per platform*).
- A new package format is not done when it builds. **Install it in that distribution's own container and
  run `engine-protocol-test.ps1` against the installed payload.** Two `.rpm` dependency faults were
  invisible until `dnf` tried to resolve the package on Fedora.

## Cutting a release

The tag is the whole request: push `vX.Y.Z` at a commit whose `Cargo.toml` says `X.Y.Z` and CI builds one
artifact set per OS, then opens a **draft** release. Publishing is a person's act, never CI's:

```
gh release edit vX.Y.Z --draft=false --notes-file <notes>          # the release line
gh release edit vX.Y.Z --draft=false --prerelease --notes-file …   # a Test build
```

- `main`'s tag is the release, `Test`'s is the pre-release. A non-prerelease publication becomes
  *Latest* on its own - that is what "publicly recommended" means here, and `gh api
  repos/<repo>/releases/latest` is how to confirm it.
- **Retagging is allowed and no longer duplicates the release**, but a moved tag still leaves the release
  pointing at the old commit (`target_commitish`); check it if the difference matters.
- **The `.pkg.tar.zst` is not a downloadable artifact of the build step**: CI builds it from
  `packaging\arch\PKGBUILD`, whose `pkgver` and sums are what the AUR carries. The three `sha256sums` a
  release needs are printed by the Arch step and are also readable off the published release with
  `gh api repos/<repo>/releases/tags/<tag> --jq '.assets[] | "\(.name) \(.digest)"'` - no download
  (`docs\aur.md`).

## Do not resurrect

Hosting .NET **in-process** through `hostfxr` was tried and abandoned: every
`UnmanagedCallersOnly` entry point that touches `Microsoft.PowerShell.SDK` fails to
resolve (`0x80131509`), and Native AOT is closed off because `System.Management.Automation`
reflects over itself. The engine stays a child process.

The 1.x front end was Win32, and its console was a RichEdit-style control where `EM_REPLACESEL`,
`EM_SETTEXTEX`, `EM_STREAMIN` and `WM_PASTE` were all no-ops and only `WM_SETTEXT` wrote. That
control is gone - 2.x is iced and draws its own text - so do not bring Win32 message plumbing
back into the console pane to solve a rendering problem.

## Verifying by hand

- **Engine changes need no window.** `pwsh .\engine-protocol-test.ps1 -dist .\dist` drives the
  published engine over its real line protocol: 73 checks on Windows, 68-69 elsewhere (the count
  moves a little with the data the engine returns). The engine's stderr goes to
  `ps7ise-engine.log` in the temp directory. There is no `PS7ISE_DEBUG`.
- **UI changes need a screenshot**, and which capture works depends on the platform - see
  `PLATFORMS.md`. `GetWindowTextW` from another process is not evidence of what the window shows.
- **A workflow change gets checked before it is pushed**: `pwsh scripts/check-workflow-blocks.ps1`. A line
  inside a `run: |` block that is indented less than the block's first line closes the block, GitHub rejects
  the workflow, and the run reports failure with no jobs and no log - which is how a flush-left heredoc body
  lost a build cycle. CI cannot catch this for you: a rejected workflow runs nothing at all. The other
  recurring shape is quoting: never put a shell script inside `bash -c '...'`, because one apostrophe in a
  comment runs the rest of it on the runner.
- `cargo` is not on `PATH` in this shell; prefix with `C:\Users\haplo\.cargo\bin`. The
  release build must stay warning-free.

## Cross-platform work

**Read `PLATFORMS.md` first.** It holds what is Windows-only in the code and why, the smoke
checklist, and the traps that cost the most time (WSLg's compositor socket, `/dev/dri` group
membership, which screenshot tool works). The rules below are the ones that bind whoever edits
next:

- Off Windows, invoke the build as `pwsh ./build.ps1`. A script that crossed a filesystem
  boundary has lost its executable bit, and `./build.ps1` says only `Permission denied`.
- **Wayland only.** No X11 fallback is supported or tested, so do not add X11 shims.
- **No installer or maintainer script may touch accounts, groups or services.** The `.deb` has
  no maintainer scripts at all. Group membership is a dev-box step
  (`scripts/linux-toolchain-setup.sh display`), never something a package does to a machine.
- The `.deb`'s glibc floor is the build machine's, read from `ldd --version` into `Depends`. To
  support older distributions, build on an older distro or runner image; nothing in
  `packaging/debian/control` widens it. A flatpak runtime has the same relationship in reverse: its
  glibc must be **at least** the build's, or the app fails at exec with a `GLIBC_2.xx not found`
  message that does not mention glibc's role. The Linux CI job therefore names `ubuntu-24.04`
  rather than following `ubuntu-latest`.
- macOS artifacts are unsigned and unnotarised, so release notes must carry
  `xattr -dr com.apple.quarantine`. A Developer ID waits until someone has run a macOS build.
- Under WSL, `/tmp` is a tmpfs and `/mnt/c` and `/mnt/m` are writes across a boundary: build
  payloads under `$HOME`, and never let a `cp`/`rm` source be empty.
