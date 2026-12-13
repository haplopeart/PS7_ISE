# Filming script — "PS7 ISE: the PowerShell 7 ISE that runs on Linux and macOS too"

For YouTube and Floatplane, one recording, two outputs. Everything below is true of **2.3.3**; check the
numbers against `README.md` and the release before you record, because a video says the old version forever.

**The one sentence the video has to land:** *PS7 ISE is a script editor, console and debugger for PowerShell 7
that ships as a self-contained app for Windows, Linux and macOS — no Visual Studio Code, no .NET install, no
Windows-only assumption.*

Every other claim is a demonstration. If a segment cannot be shown on screen in under 45 seconds, it does not
belong in this video.

| | |
| --- | --- |
| Target runtime | **5 min main cut**, 50–60 s short cut |
| Aspect | 16:9 at 1920×1080 or better; the app window is the content, so record the window, not the desktop |
| Voice | first person, present tense, no marketing adjectives. Say what is on screen and why it is there |
| Honesty rule | name the missing things out loud (their own segment, §7). This is the part that gets shared in comments |
| **Production** | **Filmed on this Windows 11 workstation** (Ryzen 9 5950X, 64 GB). **Windows segments**: native + a Windows 11 x86-64 VM for clean install shots. **Linux/macOS**: Wayland session on Ubuntu 24.04 VM, macOS on Apple Silicon (separate machine). **Capture**: OBS Studio (window capture, no desktop). **Edit**: DaVinci Resolve (cut, color, audio). **Audio**: sound byte + logo pre-roll (assets stored locally, added in post). |

---

## 1. Before recording (ten minutes, and it saves an hour)

- Install the release you are naming: `winget install Hcw.PS7ISE` on Windows, or the `.deb` / `.rpm` /
  `.AppImage` on Linux, so the install line you show is the line a viewer can copy.
- **Linux: a Wayland session.** X11 is not a supported target and the window will simply not open — that is a
  story you do not want to be telling mid-take. macOS: the `.dmg`, drag to Applications, and clear quarantine
  once (`xattr -dr com.apple.quarantine`) before the take, since the build is unsigned.
- **Windows clean-install shot**: use a fresh Windows 11 x86-64 VM (Hyper-V or VMware), snapshot before
  install, record the `winget install` → first launch → SmartScreen click-through in one take.
- **Linux shot**: Ubuntu 24.04 Wayland VM (GNOME), record `sudo apt install ./ps7ise_2.3.4_amd64.deb`
  → launch from app grid.
- **macOS shot**: Apple Silicon Mac, drag `.dmg` → Applications → `xattr` → first launch (Gatekeeper dialog).
- Theme: dark, and set the font size one notch above comfortable — a 1080p capture of a 10 pt editor is unread
  on a phone.
- Turn off every notification, hide any personal files in the MRU list (the File menu shows your five most
  recent scripts — clear it or use a scratch folder), and close tabs you do not intend to show.
- Have `demo.ps1` (§9) open in one tab and one empty tab in another. Two tabs is what makes the tab strip
  visible in the first shot.
- Capture tool: **OBS Studio** — Window Capture (not Display Capture) for each platform's VM/window.
  Linux: Wayland session, capture the app window. macOS: capture the .app window. Windows: native + VM.
  Record the app window only; a full desktop means blurring things you did not plan for.
- **OBS settings**: 1920×1080 @ 30 fps, CBR 10–15 Mbps, NVENC (or x264 if needed), audio 48 kHz mono.
  Separate scenes per platform; transition with a 0.3 s cross-dissolve for the split-screen segment.
- **Edit**: DaVinci Resolve — cut page for assembly, color page for matching VM/window grading,
  fairlight for voice leveling + music bed (low, -24 dB). Export: H.264 High Profile, 1080p30, 8–12 Mbps.
- Say the version out loud once per segment where it matters, not once at the start where it is lost.

## 2. Hook — 0:00–0:35

**Existing stills, if a take has to be replaced or the thumbnail needs a poster frame** — these are in `docs/`
and are current as of 2.x: `v2-window.png` (the whole layout), `v2-completions.png` (the completion list open),
`v2-debug.png` (stopped, panels full), `v2-jobs.png` (the `enable-jobs` offer), `v2-mru.png` (the File menu's
recent list), `layout-dark.png` / `layout-light.png` / `v2-light.png` (both themes, for the theme segment).
Record fresh footage for anything you say out loud; use a still only where the point is the layout.

**On screen:** the window, mid-debug, stopped on a breakpoint, variables panel full. No intro, no logo.

> "This is PS7 ISE. It's a script editor, a console and a debugger for PowerShell 7 — and this copy is running
> on Linux, with no Windows in the loop. Same window, same keyboard shortcuts, on Windows, Linux and macOS, and
> it doesn't need .NET installed, or Visual Studio Code, or PowerShell already on the machine. I wrote it
> because the ISE I wanted stopped shipping, and I'm going to show you what it does, what it doesn't do yet, and
> how to get it on your platform in about eight minutes."

**Cut to:** title card, 1.5 s, `PS7 ISE` over the window screenshot. Then the tour.

## 3. Why it exists — 0:35–1:40

**On screen:** talking head, or the 1.x ISE screenshot over a modern window if you have one.

Points, in this order, in your own words:

- Microsoft's ISE went with Windows PowerShell 5.1. PowerShell 7 got VS Code, which is a different thing: an
  editor with a PowerShell extension, not a two-pane ISE with a hosted runspace.
- The people who want the ISE shape are the ones who automate Windows but work on Linux and macOS — and the
  ones who never wanted an IDE, just a place to write a script, run it, and see what it did.
- Windows PowerShell 5.1 is deliberately not supported. Say it plainly; it sets expectations and it filters the
  comments.
- MIT, source on GitHub, and this is the whole repository — the app, the packaging and the CI in one place.

> "It's not trying to replace VS Code. If you live in VS Code, stay there. This is for the other half of the
> day."

## 4. The tour — 1:40–5:00

Four segments, each one continuous take, no cuts inside a segment. **Do them in this order** — each builds on
the last.

### 4a. Script pane (about 70 s)

Type `Get-` and let the completion list appear; complete to `Get-Process`; type `-Na` and complete `-Name`.

> "Completion isn't a word list. It asks the running shell — the same `TabExpansion2` the console uses — so the
> parameters it offers are the parameters this session actually has."

Then: `Ctrl+F` find, one replace, `R⇂` replace-all; scroll the gutter to show line numbers and a collapsed
fold; the status bar's `Ln/Col`; `Ctrl+Z` twice. Point at the toolbar without narrating every icon.

### 4b. Console pane (about 45 s)

Type `whoami` (or `$PSVersionTable.PSVersion`) and `Enter`; then a command with real stream colours —
`Write-Warning 'streams'`, `Get-Process | Select-Object -First 3`.

> "The engine is a real PowerShell 7, self-contained, sitting in its own process next to the exe. That banner
> version is read out of the assembly that's in the package, so what you see is what's shipping."

Say the out-of-process part once and why: an engine that crashes takes the engine, not the window.

### 4c. Debugger (about 80 s — this is the segment people share)

Use `demo.ps1`. Click the gutter or press `F9` on the marked line; **Run Script** (`F5`); show it stop; click
through **Step Into** twice so the viewer sees the function-header stop PowerShell makes before the body;
click a call-stack frame and let the variable list change; type `2 + 2` in the Immediate box.

> "Breakpoints, stepping, call stack, variables, and an immediate window that evaluates in the frame I stopped
> in. It's honest about its limits: line breakpoints only — no conditions, no hit count, no run-to-cursor — and
> the breakpoints live in the shell, not in this window. If you know `Set-PSBreakpoint`, you know what this can
> do."

### 4d. Background jobs, if the build is the one with the job host (about 30 s)

`.\enable-jobs.ps1` once, then `Start-Job { 1..5 } | Wait-Job | Receive-Job`.

> "One thing to know: `Start-Job` needs that script run once, because a hosted runspace has no job host and
> shipping one means shipping it on purpose. `ForEach-Object -Parallel` works without it."

If you would rather not spend the thirty seconds, cut this segment — it is a footnote, not a feature tour.

## 5. Cross-platform, shown rather than claimed — 5:00–6:20

Same script, three platforms, three real windows. Split-screen in post with a label per platform.

> "Windows, Ubuntu, macOS. Same tarball contents, same engine, one Rust front end that draws its own text with
> wgpu — no GTK, no Qt, no Electron. Linux gets a `.deb`, an `.rpm`, an `.AppImage` and an AUR recipe, for
> x86_64 **and** arm64; macOS gets a `.dmg` with the app in it. It talks Wayland, so if you are on an X11-only
> session, this window will not open, and I'd rather tell you now than have you find out."

Then the honest limitation of Linux, said once, without apology:

> "What Linux does not get is a Linux PowerShell. The portable modules are a few hundred commands instead of the
> several thousand a Windows install carries, so there's no `Get-Service`, no Cim, no scheduled jobs. Tab
> completion still works, because it goes through the engine's own completion API and not through PSReadLine."

## 6. Getting it — 6:20–7:20

Type each line as you say it, on that platform. Keep each install shot under 12 seconds.

| Platform | On screen |
| --- | --- |
| Windows | `winget install Hcw.PS7ISE` |
| Debian / Ubuntu | `sudo apt install ./ps7ise_2.3.3_amd64.deb` |
| Fedora | `sudo dnf install ./PS7ISE-2.3.3-1.x86_64.rpm` |
| Arch | `yay -S ps7ise-bin` (or `makepkg -si` from the AUR recipe) |
| Anything with a shell | `./PS7ISE-2.3.3-x86_64.AppImage` |
| macOS | drag `PS7 ISE.app` to Applications, then `xattr -dr com.apple.quarantine` once |

> "And if none of that is your situation, the release page has a tarball for every platform and both
> architectures. That `.exe` is unsigned for now — I'll come back to that in a second — and it's MIT licensed,
> so take it apart if you like."

## 7. What it does not do yet — 7:20–8:20

Slow down here. Read the list off the screen (put the README's *Known limitations* on screen, scrolled).

- Console-prompt `Tab` completion (the script pane has it); theme "follow the system"; the Commands panel's
  parameter-entry form — it lists commands, syntax and parameters and inserts a skeleton, no form.
- Debugger: line breakpoints only.
- Panes split at a fixed ratio — no draggable splitter.
- macOS is unsigned and unnotarised, so Gatekeeper needs the quarantine flag cleared. **And so is the Windows
  installer**, which means SmartScreen will warn on first run: say what to expect instead of letting a viewer
  hit it alone.
- Windows ARM64 is not built yet; Linux arm64 is.

> "Code signing is a purchase I have not made yet, so Windows will warn you once and macOS needs that `xattr`
> line. That's not a technical choice, it's a funding one — and if signing the builds makes the first run
> quieter for you, that's exactly what the support links below go towards."

## 8. Close and the ask — 8:20–9:00

**On screen:** the window, then the GitHub repo page, then the support page.

> "It's 2.3.3, MIT licensed, one repository with the app, the packaging and the CI in it. If it's useful, the
> three things that help most: **open an issue** when something breaks — a bug report from a machine I don't
> own is worth more than a kind comment; **tell someone on Linux or macOS** that a PowerShell ISE exists for
> them; and if you want this to keep getting updates on weekends, **Patreon** and **Buy Me a Coffee** are the
> links below — that's what buys the code-signing certificates and the Mac I need to test properly. Thanks for
> watching."

Placement of the ask, so it does not feel bolted on: one sentence at the end of §5 ("links below, but stay for
the honest bit"), the whole of §8, and a pinned comment with the issue template link. On Floatplane, mention
your Floatplane membership instead of Patreon, and keep Patreon in the description — the platforms' membership
systems do not like each other.

Both links are the ones `README.md` already carries — `patreon.com/haplopeart` and
`buymeacoffee.com/haplopeart` — written here without the `utm_…` tracking parameters the README's copy picked up
from the creator-share button, because a viewer reads a description, they do not click through a share card.
`.github/FUNDING.yml` carries the same two on its platform keys, which is what gives the ask in this segment
something the repository itself shows. Check that section is visible before recording: the file is on `main`,
and GitHub only renders it with **Settings → General → Features → Sponsorships** switched on — a valid
`FUNDING.yml` by itself leaves the page showing nothing, which is what the anonymous repo page did on
12 December 2026. The Patreon page is live ("HCW — Various computer projects and videos"); Buy Me a Coffee
could not be read from a script (it answers a bot with a challenge), so give it a look in a browser.

## 9. `demo.ps1`, the file everything is shown with

Short enough to read on camera, long enough to have a function to step into.

```powershell
# demo.ps1 — PS7 ISE tour
[CmdletBinding()]
param(
    [int]$Top = 5
)

function Get-Square {
    param([int]$Number)          # ← Step Into stops on this header line first
    $Number * $Number
}

$squares = 1..$Top | ForEach-Object {
    [pscustomobject]@{ N = $_; Square = Get-Square -Number $_ }   # ← breakpoint here (F9)
}

$squares | Format-Table -AutoSize
Write-Warning 'this is a warning stream'
Get-Process | Select-Object -First 3 Name, Id
```

Break on the `Square =` line so one stop shows `$Number` in the variables panel *and* `$squares` accumulating
in the console. Type `Get-` in the script pane afterwards to show completion in the same frame.

## 10. Description, chapters and thumbnail (ready to paste)

```
PS7 ISE is a PowerShell 7 script editor, console and debugger for Windows, Linux and macOS. It hosts PowerShell
7 in its own process and ships self-contained, so nothing needs to be installed first: no .NET, no Visual
Studio Code, and no Windows.

Get it: https://github.com/haplopeart/PS7_ISE/releases
Source (MIT): https://github.com/haplopeart/PS7_ISE
Support the project: https://patreon.com/haplopeart · https://buymeacoffee.com/haplopeart
Issues: https://github.com/haplopeart/PS7_ISE/issues

winget install Hcw.PS7ISE        # Windows
sudo apt install ./ps7ise_2.3.3_amd64.deb      # Debian, Ubuntu
sudo dnf install ./PS7ISE-2.3.3-1.x86_64.rpm   # Fedora
yay -S ps7ise-bin                              # Arch

00:00 What you're looking at
00:35 Why this exists at all
01:40 Script pane: completion that asks the shell
02:50 Console pane and the out-of-process engine
03:35 Debugger: breakpoints, stepping, variables, immediate
04:50 Background jobs, and the one-time enable script
05:00 The same app on Windows, Linux and macOS
06:20 Installing it on your platform
07:20 What it doesn't do yet (the honest part)
08:20 Close, and the three things that help most

Wayland only, no X11. Windows PowerShell 5.1 is not supported. The Windows installer and the macOS build are
unsigned for now, so expect SmartScreen once and one `xattr` command on macOS.
```

Thumbnail: the window on a dark background, three OS marks in a strip along the bottom, five words max —
**"PowerShell ISE, on Linux"**. Title candidates, in order: *The PowerShell ISE that runs on Linux and macOS* ·
*PowerShell 7 got an ISE back — on Wayland* · *I rebuilt the PowerShell ISE in Rust*. Tags: powershell, powershell 7,
ise, linux, wayland, rust, iced, debugger, winget.

## 11. Facts to keep correct (check these against the release the day you publish)

| Claim | Where it comes from |
| --- | --- |
| Version and asset names | `gh release view --json assets`, or the release page |
| Engine version, and that it is self-contained | `README.md`, *Which PowerShell you get* |
| Per-platform formats, both Linux architectures | `README.md`, *Platform support*; `docs/packaging-channels.md` |
| Wayland only, no GTK/Qt/Electron, XDG portal dialogs | `README.md`, *Platform support* |
| The limitations list | `README.md`, *Known limitations* |
| `Start-Job` needs `enable-jobs` once | `README.md`, *Background jobs* |
| Unsigned Windows installer and macOS build | `README.md`, *Signing* |
| winget works yet | the PR is **validated end to end and the CLA is signed**, but a community moderator still has to approve it: <https://github.com/microsoft/winget-pkgs/pull/503411>. Confirm it merged before publishing, do not assume it - `gh api repos/microsoft/winget-pkgs/contents/manifests/h/Hcw/PS7ISE` answers in one call |

If winget has not merged by the day you publish, change that line to the release download and say so out loud —
a viewer who types a command that 404s does not come back.

---

## Appendix: 5-Minute Condensed Cut

**Target runtime: 5:00** — same honesty rule, same demo file, same platforms. Every segment is one take; if you
stumble, restart the segment, not the sentence.

> **Pre-roll (0:00–0:05):** Channel logo/splash screen + sound byte (~5 s, you have the assets).  
> **Hold frame** on the logo for the full 5 seconds; let the audio breathe. Cut straight to the hook.

### 0:05–0:35  Hook + Why (merged)
**On screen:** the window mid-debug on Linux, variables panel full.

> "This is PS7 ISE — a script editor, console and debugger for PowerShell 7. This copy is running on Linux,
> no Windows in the loop. Same window, same shortcuts, on Windows, Linux and macOS. It doesn't need .NET,
> VS Code, or PowerShell already installed. I wrote it because the ISE I wanted stopped shipping. Here's
> what it does, what it doesn't, and how to get it in five minutes."

### 0:35–2:05  The Tour (one continuous take)
**Script + Console (70 s):** Type `Get-` → complete to `Get-Process` → `-Na` → `-Name`.  
> "Completion asks the running shell — same `TabExpansion2` the console uses."  
`Ctrl+F` find → replace → replace-all. Scroll gutter. `Ctrl+Z` twice.  
Type `whoami`, `Write-Warning 'streams'`, `Get-Process | Select-Object -First 3`.  
> "Engine is a real PowerShell 7 in its own process. Engine crash takes the engine, not the window."

**Debugger + Jobs (50 s):** `demo.ps1` open. `F9` breakpoint → `F5` Run → stop.  
Click **Step Into** twice (function header stop). Click call-stack frame → variables change.  
Type `2+2` in Immediate.  
> "Line breakpoints, stepping, call stack, variables, immediate eval in the stopped frame. Honest limits:
> no conditions, no hit counts, breakpoints live in the shell."  
`.\enable-jobs.ps1` once → `Start-Job {1..5} | Wait-Job | Receive-Job`.  
> "Start-Job needs that script once — hosted runspace has no job host. `ForEach-Object -Parallel` works without it."

### 2:05–2:50  Cross-Platform (split-screen, one narration)
**On screen:** three windows side-by-side (Windows / Ubuntu / macOS), same script `demo.ps1` running.

> "Windows, Ubuntu, macOS — same Rust front end drawing with wgpu, no GTK/Qt/Electron. Linux gets .deb,
> .rpm, AppImage, AUR, both x86_64 and arm64. macOS gets a .dmg. Wayland only — X11 won't open a window.
> Linux modules are a subset (no Get-Service, no Cim), but completion still works because it goes through
> the engine's API, not PSReadLine."

### 2:50–3:20  Getting It (type each line as you say it)
| Platform | On screen |
|---|---|
| Windows | `winget install Hcw.PS7ISE` |
| Debian/Ubuntu | `sudo apt install ./ps7ise_2.3.4_amd64.deb` |
| Fedora | `sudo dnf install ./PS7ISE-2.3.4-1.x86_64.rpm` |
| Arch | `yay -S ps7ise-bin` |
| Any shell | `./PS7ISE-2.3.4-x86_64.AppImage` |
| macOS | drag app to Applications, `xattr -dr com.apple.quarantine` |

### 3:20–3:50  What It Doesn't Do (bullet list on screen, read once)
- Console `Tab` completion (script pane has it)
- Theme "follow system"
- Draggable pane splitter
- Debugger: line breakpoints only
- **Unsigned:** Windows → SmartScreen once; macOS → `xattr` once
- Code signing is a funding decision, not technical

### 3:50–4:20  Close + Ask
**On screen:** window → repo page → support links.

> "2.3.4, MIT, one repo with app, packaging, CI. Three things that help: **open an issue** when it breaks — a bug
> report from a machine I don't own is worth more than a kind comment; **tell someone on Linux or macOS** that a
> PowerShell ISE exists for them; **Patreon** and **Buy Me a Coffee** buy the certs and the Mac for testing.
> Links in the description. Thanks for watching."

### 4:20–5:00  Buffer / End Card
Hold the repo URL on screen. Pin a comment with the issue template link.

---

### 5-Minute Description/Chapters (ready to paste)

```
PS7 ISE — a PowerShell 7 script editor, console and debugger for Windows, Linux and macOS. Self-contained,
no .NET, no VS Code, no Windows required.

Get it: https://github.com/haplopeart/PS7_ISE/releases
Source (MIT): https://github.com/haplopeart/PS7_ISE
Support: https://patreon.com/haplopeart · https://buymeacoffee.com/haplopeart
Issues: https://github.com/haplopeart/PS7_ISE/issues

0:00 Channel logo + sound byte (5 s)
0:05 What you're looking at (Linux, mid-debug) + why
0:35 Script pane + console: completion that asks the shell
1:45 Debugger + jobs: breakpoints, stepping, immediate, enable-jobs
2:05 Same app on Windows, Linux, macOS (split-screen)
2:50 Install on your platform
3:20 What it doesn't do (honest list)
3:50 Close + the three things that help

Wayland only. Windows 5.1 not supported. Unsigned builds → SmartScreen / xattr once.
```

---

### 5-Minute Facts Checklist (verify against release day-of)

| Claim | Source |
|---|---|
| Version, asset names | `gh release view --json assets` |
| Engine version, self-contained | `README.md` *Which PowerShell you get* |
| Formats, both Linux arches | `README.md` *Platform support* |
| Wayland only, XDG portals | `README.md` *Platform support* |
| Limitations list | `README.md` *Known limitations* |
| `enable-jobs` once | `README.md` *Background jobs* |
| Unsigned → SmartScreen / xattr | `README.md` *Signing* |
| winget status | PR #503411 — confirm merged or use release URL |
