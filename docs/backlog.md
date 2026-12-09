# Backlog

Things worth doing that nobody has started. Each entry says enough to decide whether to pick it up,
not enough to implement it.

## Most-recently-used list in the File menu

**Asked for:** the last 5 scripts opened or saved, reachable from **File**.

The obvious version is small — a `Vec<PathBuf>` in the app state, push on open and on save, dedupe,
truncate to 5, render as menu items that open the file. Two things make it bigger than that, and both
are worth knowing before it is scheduled:

- **Nothing in this application persists between runs today.** There is no settings file, no config
  directory, no `XDG_CONFIG_HOME`/`%APPDATA%` write anywhere in `src/` — the theme is chosen by hand
  every session for the same reason. So this feature is also the first user of a persistence layer:
  where the file goes, what format (a plain text line-per-path file is enough and needs no new
  dependency), what happens when it is unwritable or contains a path from another OS, and whether a
  corrupt file is silently reset. Choosing "just the MRU" now means choosing the same things again for
  the next setting, so it is worth deciding the shape once.
- **Where the entries come from.** Open and Save-As both go through `rfd`, which has no MRU of its
  own; the app records the paths it has successfully opened and saved (`src/main.rs`, the `File`
  menu and its handlers). Deleted or moved files should stay listed but say so on hover rather than
  vanish, or the list looks broken the first time a script is renamed.

Not in scope unless asked: remembering the last cursor position or per-file scroll, restoring the tab
set from the previous session (that is a session-restore feature, and it subsumes this one), or a
config dialog to edit the list.
