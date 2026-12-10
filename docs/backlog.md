# Backlog

Things worth doing that nobody has started. Each entry says enough to decide whether to pick it up,
not enough to implement it.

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
