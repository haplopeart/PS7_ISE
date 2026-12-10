# Backlog

Things worth doing that nobody has started. Each entry says enough to decide whether to pick it up,
not enough to implement it.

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

## More Linux package formats: `.rpm`, `.AppImage`, Arch

Requested. The tooling, the per-format wrinkles and why each belongs in its own distro container are in
[PLATFORMS.md](PLATFORMS.md) under *Packaging, per platform*. Two things to keep in mind beyond that:

- The glibc floor does not care about the format. Built on `ubuntu-24.04` (glibc 2.39), the `.rpm` and
  the Arch package reach Fedora 38+ / RHEL 9 / current Arch and nothing older, and if that is too
  narrow the fix is an older base image, not a wider `Requires:`.
- Each format gets a container that installs it and runs `engine-protocol-test.ps1` against the
  installed payload. A package nobody installed is a build product, not a release artifact.

## Offer `enable-jobs` on first run instead of telling the user to find it

**Asked for:** run `enable-jobs` automatically the first time the ISE starts, remember that it has
been done, and keep offering it until it has.

Two parts of that are worth changing before building it, both for reasons that are not style:

- **Do not run it silently.** It copies 421 files out of another program's install. The app has no
  PowerShell to run it with - the whole point of the payload is that there is no `pwsh` in it - so the
  script must be handed to a `pwsh` the *user* has, and where that is nothing is guaranteed. Worse, it
  writes into the payload folder, which under `C:\Program Files` or `/Applications` is not writable by
  the user at all: an automatic run would fail exactly where an installed copy lives, which is where
  most users are. So the shape is **offer, then hand over the command**: a banner with the one line to
  paste, opened in the console or copied, and the user runs it once in a terminal that has the
  permissions the folder needs.
- **Do not store "it has been run".** The state that matters is "does `Start-Job` work here", and it
  changes underneath a stored flag: the user runs `enable-jobs --disable`, uninstalls their Microsoft
  PowerShell, moves the payload folder, or updates it over the top of the files the script copied. Ask
  the engine once at startup - it can answer with a real job in about a second, asynchronously, and the
  engine already says at every launch that the folder has no job host - and show the banner only when
  that answer fails. Then there is nothing in `settings.xml` to go stale, and no second writer of a file
  the application owns.

Not in scope unless asked: writing the copied files from Rust itself, which would need the same
consent, the same closure of 421 files and a copy of `JobHost.cs`'s knowledge of what a job host
requires, to save the user one line in a terminal.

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
