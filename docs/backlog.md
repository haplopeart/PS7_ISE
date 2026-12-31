# Backlog

Things worth doing that nobody has started. Each entry says enough to decide whether to pick it up,
not enough to implement it.

**Explicitly tabled, still owed** - deferred by decision rather than by omission, and each one should be
raised again until it is actually dealt with:

- [The command pane is a line prompt, not a terminal](#the-command-pane-is-a-line-prompt-not-a-terminal)
  - deferred to be re-read and re-argued after the 2.3.1 / 2.4.1 round; re-read 31 December 2026 and
    tabled again by the owner, so the entry stands as the record of the argument.
- [A cleaner macOS install (`.app` and `.dmg`)](#a-cleaner-macos-install) - built and launched in CI; what it
  owes is a hand-test on a Mac someone is sitting at.
- [Build for Windows ARM64](#build-for-windows-arm64) - **building in CI since 12 December 2026**: GitHub's hosted
  `windows-11-arm` leg produces `PS7ISE-<version>-win-arm64-Setup.exe` and the tarball with native ARM64
  executables inside. What it waits on is someone running one on an ARM64 machine - CI can build it, not boot it.
- [Other people's package managers](#other-peoples-package-managers) - the map is drawn
  (`docs/packaging-channels.md`), winget has a PR open, and the Store artifact is built by CI. What every
  remaining one needs is an account, not a signature; the Store also needs a Partner Center product and its
  listing assets.
- [Code signing, and what it unlocks](#code-signing-and-what-it-unlocks) - held for funding. It buys a quiet
  first run (SmartScreen, Gatekeeper) and a hand-installable MSIX; it is not what blocks winget, the Store or
  any Linux channel.
- [`docs/filming-script.md`](filming-script.md) - **written**: running order, narration, the demo script, the
  description and chapters, and the support links the README already carries. What it still waits on is a screen
  recording on each of the three platforms.
- [Ship `Update-System2.ps1` as a bundled example script](#ship-update-system2ps1-as-a-bundled-example-script)
  - owner's wish, 31 December 2026: his real maintenance script, generalised, shipped as the example.
- [Replicate the ISE's scriptlets](#replicate-the-ise-scriptlets) - owner's wish, 31 December 2026: the ISE's
  canned snippets and templates; the owner's list of which ones is owed at pick-up.

## The command pane is a line prompt, not a terminal

**Noted as future work:** "the command pane is not a true interactive PowerShell prompt."

It is worth being exact about why, because the phrasing invites a fix that would not survive contact
with the architecture. The pane is a **line editor over a record stream**: the front end sends a whole
line, the host's `PSHostRawUserInterface` answers with output records, and `RawUI` in `ISEHost.cs`
implements the console's *shape* but not its *memory* - `GetBufferContents` returns a blank grid of
the requested size, and `ScrollBufferContents` and `SetBufferContents` are empty. So:

- **Already works**: whole-line input, the `>>` continuation prompt (`Session.cs` decides completeness
  with `Parser.ParseInput` and the parser's incomplete-input ids), `Tab` completion via
  `TabExpansion2`, `Read-Host` and `Read-Host -AsSecureString` (masked, kept out of history),
  `PromptForChoice`, `Write-Progress` as a record, `$host.UI.ReadKey()` - which really is wired to the
  session - history with the arrow keys, and colour from the output records.
- **Cannot work today**: PSReadLine, which P/Invokes a real console device and cannot load against
  redirected standard handles and a host-owned `RawUI`; anything that paints or reads the screen
  (`Clear-Host` moving things, a TUI, a progress bar that redraws a line with `\r`); key-level input
  through `[Console]::ReadKey()`, which reaches the redirected pipe rather than `RawUI`; and
  interactive native programs (`vim`, `less`, `git rebase -i`, an `ssh` password prompt), which
  inherit the redirected handles and get no console to take over.

Two honest paths, and they are not the same project:

1. **Keep the record stream and add the specific editor features wanted.** Ghost/predictive history,
   `Ctrl+R` search, more of PSReadLine's chord bindings, a menu-selection picker for a completion list,
   and a first-class block for `Write-Progress` output instead of a text line. All of it lives in
   `src/main.rs` and the protocol, and none of it makes a native TUI work - there is no screen buffer,
   and that is deliberate: it is what keeps output, the Commands column, masked input and the debugger
   reading the same records.
2. **Add a real terminal, beside the pane rather than instead of it**: a terminal widget driving a
   pseudoconsole (`CreatePseudoConsole` on Windows, `forkpty` off it) into a genuine console host.
   That gets PSReadLine and TUIs, and it gets them *in a different surface* - the pane's records are
   what the rest of the application reads, so a terminal is an added view, not a replacement. It is a
   component, not a change: a screen buffer and escape-sequence parser (or a crate that brings both),
   plus the question of which console it attaches to, since the payload deliberately carries no `pwsh`.

If this is taken up, the useful first move is to pick from the list of what is missing rather than to
start at "be a terminal" - the items in path 1 are individually small, and path 2 is the one that
needs a design conversation first.

**Status 31 December 2026:** the argument settled. The owner reviewed the mock-UI
spike (`spike/command-pane`, findings in [spike-command-pane.md](spike-command-pane.md)) and ruled:
tab-style switcher for the terminal view, View-menu per-pane visibility (Script/Command/Console),
the completion picker and the records upgrades (progress block, `Ctrl+R`) in for the next version
whatever else is decided. Path 1 then shipped functionally on `feature/command-pane`: picker wired to
the engine's `TabExpansion2`, live progress block from real Progress records, `Ctrl+R` over
`console_history`, Command/Console switcher with View toggles - and the Console pane a labelled
placeholder, because path 2's pseudoconsole probe has not been scheduled yet. Still owed: the owner
tries that build and rules on the merge (it targets the Test line, front end 2.4.x), and a go-ahead
on the ConPTY probe before the Console pane can become real.

**Live-demo bug, resolved 31 December:** the "Console tab makes the pane disappear" clip came from a
demo exe built from an intermediate working-tree state minutes before `f7ada5a` was committed - it
ignored `PS7ISE_VIEW` and rendered no placeholder band at any window size. A clean build of the
committed tree renders the placeholder (397 px band at 1216x839, scaling down with the window) and
the same intermediate exe reproduces the collapse on the same machine, so the committed code is not
at fault. The demo folder carries the fixed exe; the merge decision above is still the owner's.


## A cleaner macOS install

**Built; what it still owes is a real Mac, not code.** `build.ps1 -Package` assembles `PS7 ISE.app` and
carries it in `PS7ISE-<version>-osx-arm64.dmg` with a drag target, so installing is a drag instead of a
terminal and `xattr`. The three decisions below were made the way they are argued here, and
[PLATFORMS.md](PLATFORMS.md) (*Packaging, per platform*) records how they turned out.

What CI proved on the `macos-15` leg: the program starts from inside the bundle and stays up, and `hdiutil
verify` reports the image's checksum VALID. What nobody has done yet is install it on a Mac someone is
sitting at - so the two findings still owed are what Gatekeeper says on a real login, and whether the
installed bundle behaves in `/Applications`, where the job-host offer needs `sudo` because the folder is not
the user's. `docs/testing/cross-platform.md` has the steps.

The decisions, for the record:

- the engine sits in `Contents/MacOS` beside the executable, because that is where the front end already
  looks (beside `current_exe()`);
- the app goes wherever the user drags it: `/Applications` needs `sudo` for `enable-jobs`, `~/Applications`
  does not and is honoured by Launchpad, so the console's offer names `sudo` when the folder is not the
  user's;
- nothing is signed. A Developer ID is the only thing that removes Gatekeeper's first-run refusal, and it is
  the purchase held for funding ([code signing](#code-signing-and-what-it-unlocks)). Sealing the bundle would
  in any case break the first `enable-jobs.sh` that wrote a file into it.

## Build for Windows ARM64

**No longer blocked on hardware: measured on GitHub's hosted `windows-11-arm` runner, 12 December 2026.** This
entry used to say the Windows half needed an ARM64 box rather than a switch. It was wrong. The label exists, it
takes a job, and the image carries what the build needs - run
[48966120599](https://github.com/haplopeart/PS7_ISE/actions/runs/48966120599), job `windows-arm-runner-probe`:

| Question | The runner's answer |
| --- | --- |
| arch and shell | `arch = Arm64`, `pwsh 7.6.10`, image `20261207.238.1` |
| MSVC for arm64 | `C:\Program Files\Microsoft Visual Studio\18\Enterprise\VC\Tools\MSVC\14.29.30133\bin\HostX64\arm64\cl.exe`. The tree is `Visual Studio\18`, not `Visual Studio\2022` - which is why a first probe that looked under `2022` reported NOT FOUND and nearly ended this |
| Windows SDK | `Lib\10.0.26100.0\um\arm64` present; `makeappx.exe` present under `bin\10.0.22621.0\arm64` |
| Rust | rustc and cargo 1.100.1 with **`aarch64-pc-windows-msvc` installed out of the box** (and `aarch64-pc-windows-gnullvm`) |
| link **and run** | `cargo build --target aarch64-pc-windows-msvc` → `built = True`, and the binary then ran on that machine, `exit = 0` |
| the engine | `dotnet publish -r win-arm64 --self-contained` → 450 files, `PowerShellEngineHost.exe` and `System.Management.Automation.dll` there (SDK 10.0.405 win-arm64 installs from builds.dotnet.microsoft.com) |
| **this repository's front end** | `cargo check --target aarch64-pc-windows-msvc` on the real iced + wgpu crate: **exit 0** |

**The leg is in.** `build.yml`'s matrix carries `windows-arm64` on `windows-11-arm` from commit `a5c115c`, and run
[48968886634](https://github.com/haplopeart/PS7_ISE/actions/runs/48968886634) built it: `== PS7 ISE 2.3.3 build ->
dist (win-arm64)`, `…\bin\Release\net10.0\win-arm64\PowerShellEngineHost.dll`, and the artifact set is

```
52.4 MB  PS7ISE-2.3.3-win-arm64-Setup.exe
52.2 MB  PS7ISE-2.3.3-win-arm64.tar.gz
```

Those are not x64 files wearing an arm64 name - read out of the payload inside the tarball:

```
PS7_ISE.exe                PE machine = 0xAA64  ARM64 (native)
PowerShellEngineHost.exe   PE machine = 0xAA64  ARM64 (native)
```

The Test branch proves the same on the next framework: run
[48971409572](https://github.com/haplopeart/PS7_ISE/actions/runs/48971409572) published `net11.0` for
`win-arm64` (`PowerShellEngineHost -> bin\Release\net11.0\win-arm64\`), named its setup
`PS7ISE-2.4.1-test-win-arm64-Setup.exe` - flavour and architecture in one name, both taken from the build -
and inside that tarball both executables read `0xAA64` again. So the leg is not a quirk of one framework.

What is left, and what changed since this entry was written:

1. ~~A matrix entry~~ **done**, and the rename bug with it: the setup's name now comes from the runner's own
   architecture, which is how the arm leg produced `…-win-arm64-Setup.exe` without anyone editing a name.
2. **The installer stub is x86, measured, not guessed.** `makensis` on that image is v3.10 and NSIS has no ARM64
   stub (3.12 called its ARM64 support "preliminary" in its own changelog), so `PS7ISE-2.3.3-win-arm64-Setup.exe`
   reports `PE machine = 0x014C` - x86. It runs under Prism emulation on ARM64 Windows and installs the ARM64
   payload; the install directory (`$PROGRAMFILES64`) and registry view (`SetRegView 64`) are already the 64-bit
   ones, which is what the entry used to worry about. If a native stub ever matters, the answer is a different
   packager or NSIS 3.12+, not a change here.
3. **The Store package is x64 only, deliberately.** `build.ps1` looks `makeappx` up under `bin\<sdk>\x64`, and the
   Store listing that would consume an arm64 package does not exist yet, so the matrix sets `store: true` only on
   the x64 leg. Adding ARM64 to a Store product later is a manifest identity question (`ProcessorArchitecture`),
   not a CI one.
4. **`enable-jobs` on ARM64**, still unmeasured: the copied job host wants a PowerShell 7 install (Microsoft ships
   a win-arm64 one), and `JobHost.TryFindSharedRuntime`'s candidate list needs checking against where an ARM64
   install actually puts its runtime.
5. ~~Runtime behaviour, which no CI can measure~~ **answered by a human on 12 December 2026**: the project
   owner tested the ARM64 build on an ARM64 Windows PC, and v2.3.4 was published with that test behind it. What
   a working window does not settle is item 4 above, which is a code path rather than a rendering one.

The question this entry closed with - is there an ARM64 Windows machine to test on - is answered, and the test
has been run: **the project owner booted the ARM64 payload on an ARM64 Windows PC**, and 2.3.4 shipped with
both Windows architectures in it. The repositories side is still
ahead: a second architecture is a second entry everywhere, since winget's `InstallerSha256` and Chocolatey's
`checksum64` are per file - and for Chocolatey that means an `install-arm64` script or an
`arch`-choosing one, not a changed `url64`.

**The AUR carries both architectures since 2.3.3.** `packaging/arch/PKGBUILD` reads `CARCH` for the payload's
spelling (`x64` for `x86_64`, `arm64` for `aarch64`) and keeps the tarball in `source_x86_64` /
`source_aarch64` with a sum array per architecture, because one file name holds different bytes per arch; the
desktop entry and icon stay shared. An `aarch64` Arch machine therefore builds `ps7ise-bin` natively from the
AUR, which needs nothing from this repository's runners and is the better build for that user anyway. CI no
longer rewrites `_rid` or `arch=()` - it only writes in `pkgver` and the flavour's package name.

What remains open is the *attached* artifact, not the recipe: CI does **not** build an `aarch64`
`.pkg.tar.zst`: Arch's only container image is amd64-only, Arch Linux ARM publishes no image (and its rootfs
download fails TLS on three stacks), and an unverified arm64 package would break the rule in `AGENTS.md`
that every format gets installed with its own package manager before it is called a release artifact. Two
ways out exist if that artifact is ever wanted: an `aarch64` build root on OBS (`docs/packaging-channels.md`)
or a self-hosted ARM box running Arch.

The one thing that has **not** been run is `makepkg` itself on an `aarch64` Arch machine: the arrays resolve
under `bash`, and the aarch64 payload they name is the release's own and has passed the engine protocol test,
but the first `yay -S ps7ise-bin` on ARM is the check that matters. It fails loudly if wrong — a digest
mismatch or a `CARCH` that matches no array — which is the reason shipping the arch was worth doing.

## Offer `enable-jobs` on first run instead of telling the user to find it

**Shipped in 2.3.1** as the shape argued for below: the engine answers once at startup, only when jobs
cannot run, with a reason and a command; the console turns that into **Run enable-jobs** where the folder
is writable, **Copy command** where it is not, and **Dismiss** for anyone who has decided. Nothing is run
without a click and nothing is stored.

What that left open, and is worth a later round:

- **The button needs a writable folder.** `/opt/ps7ise` and `C:\Program Files\HCW\PS7ISE` are root- and
  admin-owned, so an *installed* copy offers the command rather than running it - correct, but it means
  most users still see a terminal. A per-user install location (`~/.local/share/ps7ise`,
  `%LOCALAPPDATA%\Programs\PS7ISE`) would make the button real for everyone who does not need a machine-wide
  install; that is an installer decision with its own consequences (per-user updates, no shared icon).
- **The offer is one record at startup.** If the job host disappears mid-session - `enable-jobs -Disable`
  in another window - nothing re-asks until the next launch. The engine already knows the answer; the
  question is whether a banner that changes under the user is better than one that is stable.

## Restore the session, not just the names

The File menu's history shipped in 2.3.0, so the storage this needs exists: `src/settings.rs` writes
`settings.xml`, and `App` already carries the path so a test can point it somewhere else. What a
session restore adds on top is the set of open paths, which tab was active, and - the hard part - the
buffer text of tabs that were never saved. That last one is what turns a convenience into a feature
with data in it, which is why it is its own entry rather than an extra element in the settings file.

A row whose file has been deleted or moved stays in the menu and says `Could not open ...` on the
status bar when clicked. That is deliberate: pruning on click would quietly lose the path someone
needs in order to find where the script went.

Not in scope unless asked: a per-file cursor or scroll position, a theme or window size in the
settings file (the format has room, nobody has asked), or a dialog to edit the list - the file
carries comments for exactly that.

## Other people's package managers

**The map is done, and the recipes are written for every channel that needs no money and no signature.**
`docs/packaging-channels.md` compares
winget, Chocolatey, NuGet, the Microsoft Store, OBS, COPR, PPAs, the official Debian/Fedora/Arch archives,
the AUR, Gentoo, Flathub, snap, Homebrew and Nixpkgs against what each one actually requires, in the order
worth doing them. The short version: **winget and OBS are the two that matter** and neither needs money -
winget takes a manifest PR per release and does not require a signature, and one OBS project yields an apt
repo and an rpm repo for both architectures. NuGet is not a route for a GUI application - neither on
nuget.org nor as a GitHub Packages feed, which is written up with the reasons and the one thing a feed *is*
good for in [Publish `PowerShellEngineHost` to a NuGet feed](#publish-powershellenginehost-to-a-nuget-feed) -
and the official distribution archives want an offline build from source, which NuGet dependencies make
impractical - which is also why Microsoft ships its own `.deb` and `.rpm`.

Submitted:

- **winget: [microsoft/winget-pkgs#503411](https://github.com/microsoft/winget-pkgs/pull/503411)**, opened for
  2.3.3 from `packaging/winget/2.3.3/` (three added paths, nothing else). Nothing is outstanding on it any more.
  The CLA was accepted on 12 December by a comment from the account owner - `@microsoft-github-policy-service
  agree` is a legal statement, so it could only come from you, and **no later release from this account will be
  asked for it again** - and all ten validation jobs are success: `02. Manifest Validation` after the two naming
  fixes below, `04. URL Domain Validation` (the check that ties the installer's download domain to the package),
  `07. Installers Scan`, Microsoft's anti-malware pass over the unsigned payload, `08. Installation Validation` -
  the silent install and uninstall this machine could not run for want of an App Installer - and
  `09. Installer Metadata Validation`, so the `AppsAndFeaturesEntries` (DisplayName, Publisher, InstallLocation)
  agree with what the NSIS installer really writes. Labels are `Azure-Pipeline-Passed`, `Validation-Completed`,
  `New-Package`, and `mergeable_state` is `clean`.

  Nothing technical is left on this PR: the policy bot says a community **moderator** has to approve it, which
  is a volunteer's act on their own schedule, not something to chase. Once it merges,
  `winget install Hcw.PS7ISE` works against the Microsoft source within about a day, and the way to confirm it
  rather than assume it is that `manifests/h/Hcw/PS7ISE/` exists on `winget-pkgs` `master`:
  `gh api repos/microsoft/winget-pkgs/contents/manifests/h/Hcw/PS7ISE`.

  Two round trips already, and both rules are in the files now. First the pipeline's
  `02. Manifest Validation` failed with *"The filename must match the PackageIdentifier and ManifestType
  properties from the manifest. actual `Hcw.PS7ISE.version.yaml`, expected `Hcw.PS7ISE.yaml`"* - so the
  version manifest is `<PackageIdentifier>.yaml`, and both `packaging/winget/*` folders carry that name now,
  since the newest one is what a later release copies. Then it failed with `SchemaHeaderNotFound` ×3: every
  manifest's **first line** must be
  `# yaml-language-server: $schema=https://aka.ms/winget-manifest.<type>.1.28.0.schema.json`, prose comments
  below it. ajv could not have caught either - a schema validates properties, not file names and not comment
  lines - so the folders start with the header now and `docs/packaging-channels.md` lists all three rules as
  the per-release checklist.

Still in the tree, needing only an account:

- `packaging/chocolatey/` - `ps7ise.nuspec` and its two scripts; **2.3.5 submitted 30 December 2026** - the corrected package is queued (first push failed validation on a stale 2.3.4 asset URL, fixed and re-pushed); push-chocolatey.ps1 reads the key from the gitignored .apikey.
- `packaging/obs/ps7ise.spec` - the `.rpm` over a **published** release tarball, for an OBS project and for
  COPR. Built with `rpmbuild` and installed with `dnf` in a Fedora 45 container, with the engine gate passing
  76/76 against the installed `/opt/ps7ise`; the `aarch64` branch builds from the same spec and its packaged
  binaries are ARM aarch64 ELFs. `packaging/obs/README.md` is the `osc` sequence and the evidence table. One
  spec, both architectures - and its Arch build root is the way to get an `aarch64` `.pkg.tar.zst`, which CI
  cannot produce.
- `packaging/gentoo/` - a Portage overlay as files: `profiles/repo_name`, `metadata/layout.conf` and
  `app-editors/ps7ise-bin/` with its `metadata.xml`. Copy the folder to `/var/db/repos/ps7ise` and `emerge`
  it, or publish it as its own overlay repository (`packaging/gentoo/README.md`).

**The Microsoft Store package is authored and made by CI.** `build.ps1 -Msix` fills `packaging/msix/AppxManifest.xml`
and packs the publish folder with `makeappx` from the Windows SDK; CI's Windows job runs it, so every release
carries `PS7ISE-<version>-win-<arch>.msix` - and the job has run it on a runner (dispatch run
[48962334952](https://github.com/haplopeart/PS7_ISE/actions/runs/48962334952), 12 December 2026, four legs
success, `release` correctly skipped): the probe found
`C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\makeappx.exe` on `windows-latest`, the build packed
304 files, and the artifact held `PS7ISE-2.3.3-win-x64.msix` at 55.7 MB. That downloaded package was unpacked
here with the SDK: `Package extraction succeeded`, `Name="Hcw.PS7ISE" Publisher="CN=HCW" Version="2.3.3.0"
ProcessorArchitecture="x64"`, both executables, all three logos, `Modules\` and `runtimes\` and 258 dlls inside.
Registration is free and the Store signs the package, so no
purchase is involved (`docs/packaging-channels.md`), and the two facts about our payload that made the format
safe turned out to hold: nothing writes inside the install folder - the engine log and unsaved tabs go to
`std::env::temp_dir()` (`src/engine.rs`, `src/main.rs`) and settings to `%APPDATA%\ps7ise` or XDG
(`src/settings.rs`) - so MSIX virtualising its package folder costs us nothing, and `exe_dir` is only ever
read, to find `PowerShellEngineHost` beside the front end. `packaging/msix/README.md` records what was built
and unpacked again here, and what was not:

- **the first install of a package.** It needs the Store's signature (or a machine in developer mode), so it
  waits on the Partner Center product whose identity must be `Hcw.PS7ISE`, the age rating, the privacy
  answers, and the listing screenshots.
- ***Run elevated*, the one feature a package is likely to change.** It relaunches this process with
  `ShellExecuteW` and the `runas` verb, which is not how a packaged app asks for elevation, so the DISM and
  `MpCmdRun.exe` paths are the test the first packaged install owes. The fix belongs in `src/main.rs`, not in
  the manifest, and nothing was changed on the strength of a guess.

Still unauthored, because the missing thing is work rather than an account: snap and Flathub (Flathub's
generative-AI policy applies to manifests and to who may open the submission - read
that row before starting), and Nixpkgs (a derivation and a reviewed PR). The AUR is authored and waiting on
an account that currently cannot be created (`docs/aur.md`). The Gentoo overlay now has its own repository -
`haplopeart/ps7ise-overlay`, seeded 30 December 2026 with this folder, `packaging/gentoo/README.md` carries the
per-release sync - and verified end to end in a `gentoo/stage3` container on 30 December 2026 (Manifest, install layout, `engine-protocol-test.ps1` at 76/76 against the installed payload; `pkgcheck` still wants a full Gentoo box). The Bugzilla request that opens the ::gentoo door is drafted in `docs/gentoo-bug-draft.md`. Homebrew is
done: `haplopeart/homebrew-ps7ise` carries `Formula/ps7ise.rb` and it was verified on real macOS hardware on
29 December 2026. The `.dmg` cask draft that used to sit in `packaging/homebrew/Casks/` was removed - never
tested, and the tap never carried a `Casks/` folder - and the formula's `test` block, fixed to match the
installed bundle name, passed `brew test ps7ise` on real hardware on 30 December 2026.

What each first submission needs is an account that only the project owner can create: GitHub for winget
(done, the PR is open), Chocolatey (done - 2.3.5 in moderation), OBS, snapcraft, Launchpad. One channel is blocked by something other than
an account: **the AUR has stopped issuing new accounts**, since June 2026, with no ETA - see
[`docs/aur.md`](aur.md), which records what was measured, what Arch users can install today without it, and
how to tell when sign-ups reopen. Nothing else here is technically blocked.

## Publish `PowerShellEngineHost` to a NuGet feed

**Worth looking at, and asked for.** NuGet is the wrong shape for *the application* - nuget.org has no
mechanism that installs a GUI program, and GitHub's NuGet feed needs a personal access token just to
download, even a public one, so a user with a README would be stopped before the download
([scopes](https://docs.github.com/en/packages/learn-github-packages/about-permissions-for-github-packages#about-scopes-and-permissions-for-package-registries);
only the Container registry pulls anonymously). It is also v3-only, while `choco` installs from NuGet v2
OData ([Chocolatey API](https://docs.chocolatey.org/en-us/community-repository/api)), so a GitHub feed cannot
serve the Chocolatey package to a team either.

What it is the right shape for is the **engine**: `PowerShellEngineHost` is a .NET project that speaks a
documented line protocol, and a `dotnet pack` of it would let another .NET application host PowerShell 7 with
this project's session, prompt and job handling instead of writing that layer again. A GitHub Packages feed
fits that exactly - it is repository-scoped, needs no approval board, and its consumers are developers who
already have a token and a `nuget.config`.

To decide it, in this order:

1. **Is the engine usable without the front end?** It is a child process today, so yes in principle, but what
   would be packaged is the host assembly plus `Microsoft.PowerShell.SDK` as a real package dependency rather
   than the self-contained publish. Nothing here has been packaged, so `dotnet pack` on that csproj is the
   first experiment.
2. **What is the API?** A NuGet package is a contract. `PowerShellEngineHost` speaks a line protocol with no
   published schema; either the package carries that protocol as documented, stable text, or it is a private
   feed for this repository's own CI and nothing more - which is still worth doing, because a CI feed is how
   the engine gets tested against a consumer.
3. **Which feed?** GitHub Packages for private or in-repo consumption; nuget.org only if someone outside this
   repository is expected to depend on it, since that needs an identity, a package icon and a description that
   will be reviewed.

Not started. The application's own distribution does not wait on this, and nothing here is blocked by it.

## Code signing, and what it unlocks

**Still held for funding, but the thing it unlocks is narrower than it was written.** What is genuinely
unlocked by a purchase is the *first run on macOS*: without an Apple Developer ID (US$99/year) the artifact
needs `xattr -dr com.apple.quarantine` before it will run - every release note says so, and a notarised `.dmg`
is the last step, not a prerequisite, because the `.dmg` itself is built and needs no Apple account
(`PLATFORMS.md`).

On Windows the picture changed in the 2025-26 round of Microsoft's own guidance
([Code signing options](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options),
10 Nov 2026), so the old notes here were wrong on two counts:

- **The Microsoft Store is not closed to an unsigned project.** For an **MSIX** submission Microsoft re-signs
  the package itself, free, with no SmartScreen warning, and developer registration itself is free now - the
  $19 individual and $99 company fees are gone. The Store's *MSI/EXE* path is the one that demands a
  certificate chaining to a Trusted Root Program CA and refuses self-signed, so what stands between us and
  that channel is `.msix` packaging in CI (`AppxManifest.xml` + `makeappx`), not money. See
  `docs/packaging-channels.md`.
- **A certificate for the downloadable `Setup.exe` is not only a purchase decision.**
  [SignPath Foundation](https://signpath.io) signs qualifying open-source projects at no cost; Azure Artifact
  Signing (formerly Trusted Signing) is roughly $9.99/month with no hardware token and direct CI integration,
  but is limited to individuals in the USA and Canada (organisations: USA, Canada, EU, UK); a traditional OV
  certificate is $150-300/year and now requires the key on a hardware token. And an **EV certificate no longer
  buys instant SmartScreen trust** - that behaviour was removed in 2024 - so paying the EV premium for a quiet
  first download is no longer a reason to buy one. Whatever is chosen, reputation builds per publisher across
  releases, so the sooner releases are signed with one identity the less each later one warns.

Winget answered the SmartScreen question for free, and the answer is **no**: the pipeline for
[microsoft/winget-pkgs#503411](https://github.com/microsoft/winget-pkgs/pull/503411) runs Microsoft's
anti-malware scan over our unsigned Rust front end plus self-contained .NET payload, and `07. Installers Scan`
completed **success**, with `01`-`06` behind it (Pull Request, Manifest, URLs, URL Domain, Manifest Policy,
Catalog Content) also green. So the payload is not being flagged as malware; what an unsigned installer still
costs is the browser-download reputation warning on the release page, which is a per-publisher history that
grows with signed releases rather than a defect to fix. `08. Installation Validation` has since passed as well,
so the silent `/S` install **and** uninstall work in Microsoft's own pipeline - the test this machine could not
run for want of an App Installer is run, and green.

## A filming script for the launch video

**Written: [`docs/filming-script.md`](filming-script.md).** The running order, the sentences, the on-screen
action for each segment, `demo.ps1` to demonstrate with, the description and chapters to paste, a thumbnail
brief, and a table of facts to re-check against the release the day of publication - including the two things
that make or break a promotion video's credibility: the limitations segment said out loud, and the fact that
both the Windows installer and the macOS build are unsigned, so a viewer meets SmartScreen once and `xattr`
once. What the video still needs is not a document:

- **Settings → General → Features → Sponsorships** switched on for the repository. `.github/FUNDING.yml` now
  carries both pages on their platform keys (`patreon`, `buy_me_a_coffee`), and the Patreon page is live
  ("HCW — Various computer projects and videos"); Buy Me a Coffee answers a script with a bot challenge, so
  confirm it in a browser. Without that feature GitHub renders no funding section at all, which is what the
  anonymous repository page still does with the file committed;
- a **screen recording on each of the three platforms** (a Wayland capture tool on Linux, and a Mac), because
  the cross-platform segment is the whole thesis and a still image does not carry it;
- winget merged, or the install line changed to the release download — the script says so where it matters.

The screenshots in `docs/` (`v2-window`, `v2-completions`, `v2-debug`, `v2-jobs`, `v2-mru`, `layout-dark`,
`layout-light`, `v2-light`) are already mapped to the segments they belong to, so a take can be replaced with a
still without inventing a shot.

## Ship `Update-System2.ps1` as a bundled example script

**Asked for 31 December 2026:** the owner wants his own Windows maintenance script to ship as the example
script with future releases. It lives outside the repo today, at
`C:\Users\haplo\OneDrive\Documents\Update-System2.ps1`, and is eight lines of the real thing:
`Get-WindowsUpdate -MicrosoftUpdate -AcceptAll -Verbose -Install -UpdateType Software -IgnoreReboot`,
`Get-WindowsUpdateLog`, a DISM `/StartComponentCleanup /ResetBase` and `/RestoreHealth` pair, a
`MpCmdRun.exe -removedefinitions -dynamicsignatures` / `-SignatureUpdate -MMPC` pair, and `rustup update`.

It is a good example precisely because it is not a toy: a real admin script, run by the person maintaining
this app, that exercises modules, external executables and elevation - the three things a new user tries
first. What it owes before it can ship:

- **Generalise it.** It assumes PSWindowsUpdate is installed, an elevated shell, Defender's folder and
  `rustup` on the owner's machine. A sample needs the prerequisites stated, the paths explained, and the
  destructive lines (`-ResetBase`, `-removedefinitions`) labelled with what they cost.
- **Pick the surface.** A `samples/` folder in the repo and the release tarballs is the smallest that
  works. An app-bundled copy or a File-menu entry is a bigger promise: it then has to survive every
  platform's path and permission rules, and most of these lines are Windows-only.
- **The owner's call, in writing.** It publishes his personal maintenance routine; he asked for that, but
  the entry should say so next to the file when it ships.

## Replicate the ISE's scriptlets

**Asked for 31 December 2026:** the owner wants the original ISE's scriptlets functionality replicated in
PS7 ISE.

**Resolved the same day:** he means the ISE's **canned snippets and templates** - the small ready-made
script fragments the ISE offered to insert - not the toolbar one-click scripts and not the add-on script
library. What picking it up owes:

- **The list, from the owner.** He knows which snippets and templates he misses; the entry should carry the
  exact set when it is written down, and the ISE on a Windows box is the reference to read them off.
- **The surface.** The smallest that works is a menu or context-menu entry in the script pane inserting the
  chosen snippet at the cursor, over a shipped set. Whether that set is user-editable (a snippets folder,
  like the settings file already writes) is the owner's call, and the difference between a feature and a
  project.

The debugger, run/step/breakpoint, completions and masked input are already replicated; the command
pane's gaps are their own entry at the top of this file.

