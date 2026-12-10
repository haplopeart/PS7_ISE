# Backlog

Things worth doing that nobody has started. Each entry says enough to decide whether to pick it up,
not enough to implement it.

**Explicitly tabled, still owed** - deferred by decision rather than by omission, and each one should be
raised again until it is actually dealt with:

- [The command pane is a line prompt, not a terminal](#the-command-pane-is-a-line-prompt-not-a-terminal)
  - deferred to be re-read and re-argued after the 2.3.1 / 2.4.1 round.
- [A cleaner macOS install (`.app` and `.dmg`)](#a-cleaner-macos-install) - deferred to a later round.
- [Build for Windows ARM64 (and Linux aarch64)](#build-for-windows-arm64-and-linux-aarch64) - deferred;
  every artifact is x64 today.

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


## A cleaner macOS install

**On the TODO list.** What ships today is a tarball, a terminal and `xattr -dr com.apple.quarantine`.
The clean version - a `.app` bundle in a `.dmg`, dragged into Applications - needs no Apple account, so
it can be built by whoever gets there first. The three things to decide are already written up in
[PLATFORMS.md](PLATFORMS.md) under *Packaging, per platform*: where the engine sits inside the bundle
(the front end looks beside `current_exe()`), whether the app goes to `/Applications` or
`~/Applications` (only the latter can run `enable-jobs` without `sudo`), and whether to buy a Developer
ID, which is the only thing that removes Gatekeeper's first-run refusal - notarisation, not the disk
image, is what Apple's $99 buys.

## Build for Windows ARM64 (and Linux aarch64)

**Tabled by decision, not yet started** - raised after 2.3.0 shipped, deferred so it does not hold up the
2.3.1 packaging round. It is still owed: every artifact for Windows is `win-x64` today, and the release
notes say so.

What it actually takes, in the order the risk sits:

- **A runner.** `windows-latest` is x64; there is no hosted Windows ARM64 image, so either a Windows-on-ARM
  machine added as a [self-hosted runner](https://docs.github.com/actions/self-hosted-runners), or cross
  compilation. Cross-compiling the .NET side is easy (`dotnet publish -r win-arm64`); the Rust side needs
  `rustup target add aarch64-pc-windows-msvc` and the ARM64 MSVC linker from the same VS workload. A
  cross-built payload cannot be *run* here to prove it works, which is the whole objection: an ARM64
  artifact nobody has booted is a claim, not a test result.
- **The build already supports it in principle.** `build.ps1` derives `$Arch`/`$Rid` from the host, so an
  ARM64 build means naming the RID instead of asking the host - a small change, and worth making even
  before a runner exists so the cross-build is at least reproducible from a script.
- **What is likely to break, unmeasured:** the NSIS installer (`makensis` builds an x64 setup that would
  run under the x64 emulator on ARM64 Windows - workable, but the install directory and `Registry` view
  need checking); the copied job host from `enable-jobs`, which must come from an ARM64 PowerShell
  install (Microsoft ships one), and `JobHost.TryFindSharedRuntime`, whose candidate list would need the
  ARM64 runtime path if it differs.
- **Naming:** the artifacts carry the architecture in their names already (`*-win-x64-*`), so an ARM64
  pair drops in beside them without renaming, and the release table gains a row rather than a fork.

Ask first, before spending time: is there an ARM64 Windows machine available to test on? Without one,
this entry should stay unbuilt rather than ship untested.

**Linux `aarch64` is the same question in a different costume**, and it is the one blocking the AUR
package's second arch: `build.ps1` already names `-r linux-arm64`, so the payload is a publish away, but
`packaging/arch/PKGBUILD` says `arch=('x86_64')` and the `.rpm`'s `%{_arch}` comes from the build host, so
each would need an `aarch64` runner - and a container in which to install and gate the result. Same rule
as Windows: untested is not shipped.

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
