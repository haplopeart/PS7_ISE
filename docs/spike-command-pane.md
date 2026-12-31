# Command-pane spike (throwaway branch `spike/command-pane`)

Mock UI only. Nothing on this branch talks to the engine, and none of it is
destined for `main` - it exists so the three concepts below can be looked at,
pointed at, and ruled on before any real work is scheduled. The backlog entry
([`backlog.md`](backlog.md), *The command pane is a line prompt, not a
terminal*) stays the record of the argument; this branch is what "play with
the concepts" turned into.

## How to see it

- In the window: the **Spike (command pane)** menu at the far right of the menu
  bar. Every concept toggles on and off from there; the terminal placements are
  exclusive, the picker and the record stream are independent.
- One concept per launch, for screenshots: `PS7ISE_SPIKE` takes `term-tab`,
  `term-split`, `term-replace`, `picker`, or `records`.
- Photographs: `pwsh harness\spike_shots.ps1` builds the shot set into
  `%TEMP%\ps7ise-spike-shots`. It runs the debug build from `dist\` (the engine
  payload must sit next to the exe), backing the release exe up and restoring
  it around the run, and captures by the method `PLATFORMS.md` prescribes for
  Windows - window by pid, `SetForegroundWindow`, `CopyFromScreen`. A screen
  lock makes `CopyFromScreen` return black; the script says so if it happens.

## Mock 1 - where the terminal view sits

A static pseudoconsole surface (banner, a pipeline and its table, a prompt with
a block caret) drawn in three placements:

1. **Tab beside record** (`term-tab`) - a Record / Terminal switcher under the
   script pane; the two share one slot at full height. Keeps the record pane's
   whole height for whichever is showing, but hides the other while it is up:
   a job's output scrolling while you type in the terminal is the exact
   situation this placement cannot serve.
2. **Split below** (`term-split`) - terminal under the record pane, roughly a
   third of the pane column. Both streams visible at once - the only placement
   that shows a running job and the prompt together - at the cost of the
   script pane's 40 and the record pane's share.
3. **Replace script pane** (`term-replace`) - the terminal takes the script
   pane's slot; script, record and terminal then fight over one column. Only
   sane for a session that lives in the terminal, which is not what an ISE is
   for; it is here to be rejected on sight, which is what it is for.

**What the mocks cannot answer:** whether a pseudoconsole can attach at all -
to which console, given the payload deliberately carries no `pwsh`, and whether
`CreatePseudoConsole`/`forkpty` plumbing is worth its component cost. That is a
small backend probe, and it only matters once a placement is chosen.

## Mock 2 - the completion picker (`picker`)

The menu-selection list path 1 wants, drawn above the command pane's input with
the shape `TabExpansion2`'s answers have - name, kind, module - and a first row
marked as the selection. The real picker's data source is the engine's own
`TabExpansion2`, which the editor's completion popup already uses, so the
wiring is a reuse, not a new protocol.

Open question the mock raises: the editor's completion popup floats over the
text it completes. Should the console's picker float over the pane the same
way (consistency), or stay pinned above the input (it is a menu over history,
not an inline caret suggestion)? The mock shows the pinned shape; the floating
one is a styling change away.

## Mock 3 - the record stream upgrades (`records`)

Two record-stream upgrades drawn inside the stream itself:

- **`Write-Progress` as a block** - activity, current file, a bar, percentage,
  elapsed/remaining - in place of the bare status lines a job emits today. The
  engine already has the record type (`EventKind::Progress`); what is missing
  is the front end drawing it as one block instead of scattered lines.
- **`Ctrl+R` over the record stream** - a `(reverse-i-search)` prompt pinned
  above the input with the match it landed on. The wiring note this spike found
  for free: `console_history` already exists in the model and already keeps
  every submitted line - path 1's search needs no engine support at all, just
  the prompt and a match walk over a list that is already there.

## What the shots verified (31 December 2026)

`harness\spike_shots.ps1` ran all six modes against the real engine payload
and the captures check out, verified structurally (this model cannot see
images, so the signatures are pixel evidence, not eyes):

- **term-split** - the near-black terminal surface (0x0c0c0c) fills the bottom
  quarter of the window; nowhere else in the shot is it near-black.
- **term-replace** - same surface in the top 40%, exactly where the script pane
  was. First pass drew nothing: a lone `Fill` child beside the console's
  `FillPortion(60)` gets squeezed to zero in iced's column, so the mock takes
  `FillPortion(40)`, the script pane's own share. A layout fact worth keeping
  whatever gets built.
- **term-tab** - the shot differs from baseline only in the switcher band; the
  record pane underneath is untouched, which is what a switcher should do.
- **picker** - the blue-bordered box sits above the input, inside the console
  pane's rows.
- **records** - the progress block's yellow and cyan lines land inside the
  console pane, in the stream, not over it.

One harness lesson for later: matching a window by pid alone catches winit's
tiny helper windows - the first run photographed a 16x16 ghost. The shot must
be size-checked (>= 400x300) as well.

## Ruling (31 December 2026)

The owner reviewed the six shots on the spike branch and ruled:

- **term-tab is the placement** - the switcher sharing the record pane's slot.
  He asked for a shot with the terminal tab selected, showing the terminal.
- **term-split is too busy; term-replace is awful.** Instead of choosing between
  them, the View menu carries per-pane visibility; his names for the panes are
  **Script / Command / Console**.
- **The picker is in "no matter what other choices we make".**
- **The records entry (progress block + Ctrl+R) is "another must add".**

The functional version followed on `feature/command-pane`: picker wired to the
engine's own `TabExpansion2`, live progress block fed by real Progress records
(settling into the stream on completion), Ctrl+R over the model's existing
`console_history`, a real Command/Console switcher with View toggles, and the
Console pane a labelled placeholder - the pseudoconsole probe was not run, and
the pane says so. The harness there is `harness\console_shots.ps1`
(`command.png`, `console.png` - the terminal-tab-selected shot he asked for).

`main` still never sees the spike branch; this branch is the throwaway record,
the feature branch carries the working version.