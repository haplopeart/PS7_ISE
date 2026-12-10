# Backlog

Things worth doing that nobody has started. Each entry says enough to decide whether to pick it up,
not enough to implement it.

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
