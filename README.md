# PS7 ISE

An open-source clone of the Windows PowerShell ISE (`powershell_ise.exe`) that runs
**PowerShell 7** instead of Windows PowerShell 5.1. The front-end is Rust on native Win32
controls; the shell itself runs in a child .NET process that hosts a real `PSHost` and
runspace. The UI follows the Windows theme - it reads your app mode when it opens and displays in
either Light or Dark, both shown below - and the View menu can override that: draw the window
light while the system is dark or the reverse, or go back to following it. The script pane offers
command completion as you type, for PowerShell and for DOS batch, and the console pane behaves
like a console: prompt, inline output, colours, history, `Ctrl+C`, and Tab completion from the
shell's own `TabExpansion2`.

[Support Me on Patreon](https://patreon.com/haplopeart?utm_medium=unknown&utm_source=join_link&utm_campaign=creatorshare_creator&utm_content=copyLink).

The same window in each app mode. Everything the program draws - the menu, the toolbar, the tab
strip, the script pane, the Commands column and the status bar - takes the theme. The console pane
keeps a console's dark background in both, because the text colours PowerShell reports for its own
output assume one; a console that went white would need the engine's palette inverted to match.

**Light mode**

![layout in light mode](docs/layout-light.png)

**Dark mode**

![layout in dark mode](docs/layout-dark.png)

The window is the original ISE arrangement: menu bar, toolbar, a tabbed script pane on
top, the console pane below it, the Commands column down the right-hand side, and a status bar
showing the current location. The panes and the right-hand column resize with the window to
make the most of the screen. The toolbar says what its buttons do with pictures, the way the
original does, and the words for each one are in a tooltip that also names the key which does
the same thing.

## Platform support

**A macOS port and a Linux port are underway right now, as a parallel effort.**

The engine is the portable half: it is a .NET process hosting
[`Microsoft.PowerShell.SDK`](https://learn.microsoft.com/powershell/scripting/dev-cross-plat/powershell-scripting),
and PowerShell 7 itself runs on macOS and Linux, so the shell, the runspace and the record
protocol carry over as they are. The front-end is the work: today it is Rust over native Win32
controls, and a port has to replace each of those - the rich edit console, the menu and toolbar,
the tabbed script pane - with something the target platform provides.

Nothing to download from this repository for either port yet. The builds here, including
`PS7ISE-Setup.exe` and the committed `dist\`, remain **Windows x64 only**.

The port is being worked on in the open on the
[`MAC-Linux` branch](https://github.com/haplopeart/PS7_ISE/tree/MAC-Linux), which carries a
second front-end (`cross-platform-ui\`), a `build.sh`, a cross-platform CI workflow, and the
port plan it is following. That work is kept off `main` for now, so nothing in a release
depends on it.

## Install

Run `PS7ISE-Setup.exe` from the
[latest release](https://github.com/haplopeart/PS7_ISE/releases/latest). It asks for
elevation, installs to `C:\Program Files\HCW\PS7ISE`, puts `HCW\PS7 ISE` in the Start Menu
with a desktop shortcut, and registers an uninstaller in Add/Remove Programs. Nothing has to
be installed first: the installer carries the .NET runtime.

### Signing

The releases are not signed yet, so Windows shows SmartScreen warnings when running the
installer from the browser. A code-signing certificate is being acquired so that
`PS7ISE-Setup.exe` carries a digital signature and those warnings go away. Until then, the
installer can be trusted by running it from a copy made locally rather than from a download,
and the source is here for anyone who wants to build it themselves.

To build the installer yourself you need [NSIS](https://nsis.sourceforge.io/Main_Page). One
command does the payload and the package:

```powershell
.\build.ps1 -SelfContained -OutDir dist-setup -Installer   # -> PS7ISE-Setup.exe
```

`-Installer` hands the version that build produced to `makensis`, so Add/Remove Programs, the
setup program's own Properties sheet and the title bar of the program inside it say the same
number. Running `makensis` directly also works, but then the version is the one written into
`PS7ISE-Installer.nsi` as a fallback, which is a release behind by the next rebuild.

## Requirements

| | To build | To run `dist` |
| --- | --- | --- |
| Windows | x64 | x64 |
| Rust | stable toolchain with the MSVC builder | — |
| .NET | SDK 10.0 or newer | .NET runtime of the generation the pinned PowerShell targets (.NET 10 for PowerShell 7.6) |

`build.ps1 -SelfContained` bundles the .NET runtime into the output folder, which removes the
.NET requirement on the machine that runs it, at the cost of a much larger folder - 37 MB
becomes about 113 MB. The committed `dist` is the small build; the release installer packages
a self-contained one, because `Start-Job` only works from a folder that carries the runtime
(see [Known limitations](#known-limitations)).

## Build

`dist\` is committed, so a fresh clone is runnable as it is: start `dist\PS7_ISE.exe` and
the console pane comes up on the PowerShell pinned in the csproj. To rebuild after changing
anything:

```powershell
.\build.ps1                 # engine + front-end into .\dist
.\build.ps1 -SkipEngine     # front-end only (leaves the published engine alone)
.\build.ps1 -SkipFrontEnd   # engine only (keeps the PS7_ISE.exe already in dist)
.\build.ps1 -SelfContained  # ship the .NET runtime in dist (about 114 MB)
```

Then run `dist\PS7_ISE.exe`. The engine files have to stay next to the exe: PowerShell
derives `$PSHome`, and therefore `$PSModulePath`, from the folder containing
`System.Management.Automation.dll`, so `dist\Modules\` is what makes the bundled cmdlets
load.

Scripts open from the command line as well - `dist\PS7_ISE.exe demo.ps1` starts with that
file in the script pane - or from File > Open Script, `Ctrl+O`, inside the app.

## Which PowerShell you get

The version is pinned by one property in
`PowerShellEngineHost\PowerShellEngineHost\PowerShellEngineHost.csproj`:

```xml
<PowerShellVersion>7.6.10</PowerShellVersion>
<TargetFramework>net10.0</TargetFramework>
```

`Microsoft.PowerShell.SDK` **is** the PowerShell that runs - the app never looks for an
installed `pwsh.exe`, so what you build is what you get. The banner in the console pane is
`$PSVersionTable.PSVersion` read straight out of that assembly, and `$PSHome` points at
`dist`. Check it with `$PSVersionTable` at the prompt.

The goal is the newest stable release on the newest .NET it supports. A brand new minor
release is deliberately left alone until it has had a few patches - `7.7.0` is skipped for
now, on the grounds that Microsoft finds bugs faster than anyone else does.

To move to another release, raise `PowerShellVersion` and set `TargetFramework` to the
framework that release is built for - `net8.0` for 7.4, `net9.0` for 7.5, `net10.0` for
7.6. `build.ps1` finds the module folder by pattern, so nothing else refers to the
framework.

## Console keys

| Key | Effect |
| --- | --- |
| `Enter` | submit the line |
| `Tab` | completions from `TabExpansion2`; repeated Tab cycles the candidates |
| `Up` / `Down` | command history |
| `Ctrl+C` | copy the selection if there is one, otherwise stop the running command / abandon the line |
| `Ctrl+V`, `Ctrl+A`, `Esc` | paste, jump to the start of the line, clear the current line |
| `PgUp` / `PgDn` | scroll the scroll-back |
| `F5` / `F8` | run the script pane / run the selected lines. While the debugger is holding a script, `F5` lets it go on |
| `F1` | PowerShell 7 help |
| `Ctrl+N` `Ctrl+O` `Ctrl+S` `Ctrl+Shift+S` `Ctrl+W` | new, open, save, save as, close the script tab |

**Right click** in either pane is copy and paste on one button, the way a console has always done
it: what is highlighted goes to the clipboard, and when nothing is highlighted the clipboard comes
back the other way - into the line being typed in the console pane, into the script where the caret
stands in the script pane. A right click never moves the caret and never empties the clipboard, and
one with nothing highlighted while a command is running does nothing at all, because there is no
prompt to paste into. `Shift+F10` and the context key are the same click.

A line the shell wants **without echoing it** - `Read-Host -AsSecureString`, `Get-Credential` - is
starred while it is typed, echoed into the scroll-back as the stars rather than the words, and left
out of the command history. Tab does not complete on it either, because completion sends the whole
line to `TabExpansion2`. The shell still receives it whole: this hides the secret from the screen,
the scroll-back and `Up`, which is where a password should not be.

## Commands pane

The column down the right-hand side is the original ISE's Commands add-on: it lists what the
session can run and builds a command line out of the ones you tick.

| Part | What it does |
| --- | --- |
| Module | Filters the list to one module. `(All modules)` is the whole session, `(no module)` the commands that own no module - the drive roots like `A:` and the functions the session defines itself |
| Find | Substring match on the name, applied as you type. The selection follows the command, so the list can be rebuilt on every keystroke without losing where you were |
| Command list | The cmdlets and functions the session knows, alphabetical. Double-click a name to insert it where the caret is |
| Syntax | Where the command came from, what it is for, and how it is called - one line per parameter set |
| Parameter list | `[x]` against the parameters to use, and `*` against one the command cannot be run without. The parameters every cmdlet has (`-Verbose`, `-ErrorAction`, ...) are sorted to the bottom under a divider, because the original ISE kept them on a tab of their own |
| `Use`, and the box beside it | Apply to the parameter the list has selected: tick it to put it on the command line, type its value in the box. A switch has no value, so the box is greyed out for one |
| **Insert** | Writes the command line at the caret - the console prompt, or the script pane when that is what has the focus |
| **Run** | Submits it now |
| **Copy** | Puts it on the clipboard |

Parameters are always written by name, never positionally, so a command line that has been
through the script pane still says which value belongs to which parameter.

View > **Show Commands Column** gives the width back to the two panes. View > **Refresh
Command List** reads the session again instead of answering from what the pane already has,
which is how the commands of a module you imported since opening the app make their way into
the list.

Selecting a command imports its module, exactly as picking one in the original ISE did. That
is the only way to get a command's parameters at all: the list itself is read without
importing anything, which is why four thousand commands arrive in about a second, and a
command from a module nobody has loaded is a name with nothing else to say about itself.

## Script debugger

Breakpoints, stepping and variables, the way the original ISE had them.

| Key | Effect |
| --- | --- |
| `F9` | put a breakpoint on the caret's line, or take it off. Clicking in the script pane's margin does the same |
| `F5` | run the script; while stopped, let it go on (Debug > Continue) |
| `F10` / `F11` | step over / step into |
| `Shift+F11` | step out of the function execution is inside |
| `Shift+F5` | stop the debugger: take the breakpoints off and hand the shell back |
| `Ctrl+C` | while stopped, abandon the session it is stopped in |

Debug > **Clear All Breakpoints** empties the margin without stopping; View > **Show Debugger
Column** shows or hides the column, which appears by itself at the first stop either way.

A breakpoint is a red dot in the margin, and the line execution has come to rest on is marked
with an arrow beside it. The script pane follows the stop; the focus stays where it was, so a
stop at the next breakpoint cannot type into the script while a command is half written.

The Debugger column appears at the first stop and holds four things: where execution is, the
call stack, the variables of whichever frame is selected, and an Immediate box that remembers
what the expression box was asked and what came back. Click a frame and the variables are read
again from that frame. Ask it a question and the answer is PowerShell's own sentence - an
expression that does not parse is answered about the text that was typed, not about the script
the answer is wrapped in.

| Part | What it does |
| --- | --- |
| Status | The line execution is on, how many times its breakpoint has fired, and whether this stop came from a breakpoint or from stepping |
| Call stack | The frames, outermost last, with the selected one marked. It is PowerShell's own stack, so a script run from this window shows the call that started it |
| Variables | The frame's own variables with their type and value, and nothing else: not the session's automatics, not the names the read needed to make |
| Immediate | The questions asked of the stopped frame and their answers, newest at the bottom |

Two things follow from how PowerShell counts lines, and both are worth knowing before a
breakpoint seems to be ignored:

- A line breakpoint belongs to a **path**, so the script has to be saved before one can be set
  on it. An unsaved tab is told so in the status bar. A script that is saved and unchanged since
  it was saved is run *as that file* (`. 'C:\path\to\script.ps1'`), which is what lets its
  breakpoints bind at all - and, as dot-sourcing always does, means the variables it leaves
  behind belong to the session.
- Breakpoints live in the shell, not in this window. Close the tab and the breakpoint stays set
  until Debug > Stop Debugger or the next run takes it off.

## How it works

```
PS7_ISE.exe  (Rust, native-windows-gui)
    |  writes:  L <line>  T <caret> <text>  S  X   M i   M r   M d <name>   D <verb> <argument>
    |  reads:   E <kind> <fg> <bg> <text>   C <count> <text>   Q <code>
    |           M <kind> <part> <of> <reply> <payload>
    |           D s <reason> <line> <col> <script>   D r   D <what> <part> <of> <reply> <text>
    v
PowerShellEngineHost.exe  (.NET, Microsoft.PowerShell.SDK)
    Program.cs          the protocol
    ISEHost.cs          PSHost + PSHostRawUserInterface
    Session.cs          the runspace, the prompt loop, TabExpansion2
    CommandMetadata.cs  the command list, and one command's parameters
    DebugService.cs     breakpoints, the stop, the frames, the variables
```

`M` is the metadata verb: `i` for the list of commands, `d <name>` for one command, `r` to
throw the cached list away. An answer arrives in chunks of 48 KB that are numbered, so a
command finishing in the middle of a list cannot splice its output into the middle of a
reply. It is answered only while the shell is idle - while a command is running the engine
says so in one line, and the pane asks again a moment later rather than counting the refusal
as a failure.

One record per line, with text escaped to printable ASCII (`\\`, `\uXXXX`), so nothing a
command prints can break the framing. The Rust side keeps the console document in memory -
scroll-back plus the line being typed - and pushes it into the rich edit control once per
timer tick. Colour is remembered as runs and replayed with `EM_SETCHARFORMAT` after each
refresh, because the one write the control reliably accepts, `WM_SETTEXT`, carries plain
text only.

The engine is a separate process on purpose: hosting .NET in-process through `hostfxr`
needs `load_assembly_and_get_function_pointer`, and every entry point that touches
`Microsoft.PowerShell.SDK` fails to resolve (`0x80131509`). Native AOT is not an option
either - `System.Management.Automation` reflects over itself and dies at the first
pipeline. A child process also means a runaway command cannot take the UI down with it.

## Debugging

- `PS7ISE_DEBUG=1` traces engine events, debugger requests, status-bar sentences and caret moves to
  `%TEMP%\ps7ise.log`. A window's own text is no more readable from another process than its
  keystrokes are, so the log is the channel a test asserts on.
- `PS7ISE_INJECT=1` makes the app replay whatever is written to `%TEMP%\ps7ise-inject.txt` as
  keystrokes, which is how automated tests drive the prompt: Windows refuses to deliver input posted
  by another process to a window without the keyboard focus. It is a separate switch from the trace
  on purpose. A log is something a support conversation leaves on for an hour; replaying a file as
  typed input runs code in the session, with no window in front of it to say so, and in a window
  started with the Administrator button that is a way to run code elevated. Anything in that
  temporary file is written by whatever else is running as you. Tokens the file can hold, besides
  plain text:

  | Token | Effect |
  | --- | --- |
  | `{MENU:n}` | run the menu command with id `n` (see `state::cmd`) - the entries with no key of their own |
  | `{LINE:n}` | put the caret on script line `n`, so `F9` and friends work on a line the test chose |
  | `{F1}` `{F5}` `{F8}` `{F9}` `{F10}` `{F11}` | the function keys, through the same routing the keyboard uses |
  | `{EVAL:text}` | ask the stopped frame an expression, as the Evaluate button does |
  | `{DUMP}` | write what the Debugger column is holding into the log: the status sentence, the frames, the variables, the transcript row by row |
  | `{ENTER}` `{ESC}` `{BS}` `{TAB}` `{UP}` `{DOWN}` `{LEFT}` `{RIGHT}` `{HOME}` `{END}` `{PGUP}` `{PGDN}` `{DEL}` `{CTRL_C}` `{CTRL_V}` | the keys a text field needs, named |

- The engine's own stderr goes to `%TEMP%\ps7ise-engine.log`.
- `harness\` holds the scripts that use all of this: `debug-protocol.ps1` talks to the engine
  without a window, `test_debugger_ui.ps1` drives a real window through the debugger and keeps a
  screenshot of every step, `test_right_click.ps1` proves copy and paste in both panes, and
  `test_console_copy.ps1` proves the command pane's copy holds the whole of what was highlighted.
  They print `ok` / `FAIL` lines and a tally, and they photograph the window with `PrintWindow`,
  because a rich edit control's text cannot be read back from outside.

## Repository layout

| Path | Contents |
| --- | --- |
| `src\main.rs` | window, menus, toolbar, layout, timer pump, shortcuts |
| `src\state.rs` | application state, console document and colour runs, engine pump |
| `src\console.rs` | the console rich edit control: text, selection, colours, caret |
| `src\input.rs` | console keystrokes, history, completion insertion, clipboard |
| `src\commands.rs` | the `M` answers: reassembly, parsing, what the Commands pane knows |
| `src\panel.rs` | the Commands column: its controls, its filters, Insert / Run / Copy |
| `src\docs.rs` | script tabs, file I/O, "run this in the console" |
| `src\debug.rs` | the `D` records: breakpoints, stop notifications, frames, variables |
| `src\debug_pane.rs` | the Debugger column: its controls, following the stop, Evaluate |
| `src\gutter.rs` | the script pane's margin: line numbers, breakpoint dots, the stop arrow, clicks |
| `src\theme.rs` | the palette every control is drawn in, light and dark, and the switch between them |
| `src\highlight.rs` | PowerShell syntax colouring for the script pane |
| `src\complete.rs` | the script pane's command completion list: the vocabulary, filtering, the list box, the keys |
| `src\engine.rs` | the child process and its record protocol |
| `PowerShellEngineHost\` | the .NET engine |
| `build.ps1` | publishes the engine, flattens its modules, builds the front-end; `-Installer` packages `PS7ISE-Setup.exe` with this build's version |

## Known limitations

- Windows x64 only. The macOS and Linux ports are in development in parallel - see
  [Platform support](#platform-support).
- The debugger sets line breakpoints and nothing else: no condition, no hit count, no data
  breakpoint on a variable, no run-to-cursor. The protocol can enable and disable a breakpoint it
  has been given; no control asks it to yet.
- Only this window's runspace is debugged. A background job or a remote session runs outside the
  stop, so a breakpoint inside one is never reached.
- A breakpoint is a line in a file: the script has to be saved to carry one, and editing the file
  afterwards moves the dot off the statement it was set on.
- Panes split at a fixed ratio and there is no draggable splitter bar; View > Show/Hide
  switches between one pane and two.
- The command list font is fixed at two points larger than 1.0.9 for readability.
- The user's PowerShell profile (`$PROFILE`) is loaded at startup, **except in a session started
  with the Administrator button**, where an ordinary process could have rewritten the profile on its
  way to running as Administrator. `PS7ISE_LOAD_PROFILES=1` loads them anyway. A custom `prompt`
  function will be used, but oh-my-posh and other ANSI themes are stripped of their escapes (the
  console is rich text, not a terminal).
- Modules that are known not to load in PowerShell 7 are filtered out of the Commands panel.
  Verdicts are logged to the debug log (`PS7ISE_DEBUG=1`).

- The console scroll-back is trimmed once it passes 120 000 UTF-16 units, keeping the last 80 000,
  and every refresh rewrites the document, which a normal session never notices but a command
  printing hundreds of megabytes will. The cap is low because the cost is per refresh: a flood of
  thirty thousand lines took half a minute to paint at the old cap.
- A `Write-Progress` bar cannot redraw itself in a text document, so each update prints a line
  of its own. The record whose only job is to erase the bar prints nothing at all, which is
  also what stops a finished command from repeating the prompt.
- Windows PowerShell 5.1 is deliberately not supported.
- `Start-Job` needs a self-contained build. A background job is a second PowerShell started
  at `$PSHome\pwsh.exe`, `pwsh.exe` looks for its runtime only in its own folder, and
  `$PSHome` is read-only, so the runtime has to be beside the engine. The release installer
  ships such a build; `.\build.ps1` without `-SelfContained` prints a notice at startup and
  leaves jobs unavailable.
- The Commands pane reads metadata only while the shell is idle: the runspace answers one
  thing at a time, so asking about commands while a command is running gets a one-line
  refusal, and the pane waits and asks again rather than treating that as a failure.
- The command list is a snapshot taken when the pane is opened, so a module imported later
  stays out of it until View > Refresh Command List.
- Help text is only there when the module's help is installed. Without it a parameter still
  reports its type, whether it is required, its position and whether it is a switch, but no
  description, and the summary line is the one PowerShell makes up from the syntax.
- For a function, the syntax area shows what `Get-Command` calls its definition, which for a
  function is its body. For a cmdlet the same field holds its parameter sets, which is what the
  area is laid out for.

## License

MIT.

## Changelog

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
  with the reason for failure logged in the debug console.
- Minor installer and versioning corrections.

### 1.0.9
- Commands panel implemented.
