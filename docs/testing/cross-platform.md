# Testing a Linux or macOS build

This is the procedure for deciding whether those builds become Beta. It is written to be run by a
person on the machine, and also to be pasted into an OpenCode instance on that machine
([§7](#7-the-prompt-for-an-opencode-instance-on-that-machine)).

Nothing here needs the source repository. It is a black-box test of a release artifact, and the
verdict is deliberately blunt: **Beta means no showstoppers** — the checklist below is what
"showstopper" refers to.

Also worth reading: [`PLATFORMS.md`](../../PLATFORMS.md) explains what each platform is supposed to
get and how to tell whether a change worked.

---

## 1. Get the artifact

The build under test is **[v2.3.3](https://github.com/haplopeart/PS7_ISE/releases/tag/v2.3.3)** - the
release marked *Latest* on the [releases page](https://github.com/haplopeart/PS7_ISE/releases), with an
`aarch64` Linux payload, a package for every Linux packaging family, and a macOS `.dmg` that installs a
`.app`. Take the one that matches the machine:

```sh
gh release download v2.3.3 --pattern '*.deb'          # Ubuntu, Debian, Mint - both architectures
gh release download v2.3.3 --pattern '*.rpm'          # Fedora, RHEL and rebuilds, both architectures
gh release download v2.3.3 --pattern '*.pkg.tar.zst'  # Arch (x86_64; aarch64 builds it from the AUR)
gh release download v2.3.3 --pattern '*.AppImage'     # anything else, no package manager
gh release download v2.3.3 --pattern '*linux-x64*'    # the tarball, x86_64
gh release download v2.3.3 --pattern '*osx-arm64.dmg' # macOS - the installer
```

| Platform | File | Built against |
| --- | --- | --- |
| Linux x64 | `ps7ise_<version>_amd64.deb`, `ps7ise-<version>-1.x86_64.rpm`, `ps7ise-bin-<version>-1-x86_64.pkg.tar.zst`, `PS7ISE-<version>-x86_64.AppImage`, `PS7ISE-<version>-linux-x64.tar.gz` | glibc **2.39** → Ubuntu 24.04 and later |
| Linux arm64 | `ps7ise_<version>_arm64.deb`, `ps7ise-<version>-1.aarch64.rpm`, `PS7ISE-<version>-aarch64.AppImage`, `PS7ISE-<version>-linux-arm64.tar.gz` | the same Ubuntu on an ARM runner, so the same glibc **2.39**. From the release after 2.3.1; no `.pkg.tar.zst` for this arch — Arch users build it from the AUR |
| macOS Apple Silicon | `PS7ISE-<version>-osx-arm64.tar.gz` | the `macos-15` runner; run by hand on Apple Silicon since 2.3.0, unsigned |
| macOS Apple Silicon | `PS7ISE-<version>-osx-arm64.dmg` | the `macos-15` runner: a `.dmg` with a `PS7 ISE.app` and an `Applications` drag target, launched from inside the bundle during the build. Unsigned, so the quarantine flag applies |

The **[v2.3.0](https://github.com/haplopeart/PS7_ISE/releases/tag/v2.3.0)** and
**[v2.2.0](https://github.com/haplopeart/PS7_ISE/releases/tag/v2.2.0)** pre-releases are superseded: 2.3.0
added the File menu's list of recent scripts, and 2.3.1 added the packages above plus the background-job
offer in the console. **[v2.4.1](https://github.com/haplopeart/PS7_ISE/releases/tag/v2.4.1)** is the
pre-release that runs the 7.7.1 engine; it installs beside a release rather than over it.

If a job shows `cancelled` in the Actions tab with no log at all, it never got a runner: re-run the
job rather than changing anything. That is queue capacity, not a broken build.

The payload is **self-contained** off Windows: no .NET and no PowerShell install is needed to run the
app. PowerShell is only needed if you also want to [enable background jobs](#5-optional-enable-background-jobs).

---

## 2. Install

### Linux, as a package (recommended — this is the path a user takes)

```sh
sudo apt install ./ps7ise_<version>_amd64.deb        # Ubuntu, Debian, Mint
sudo dnf install ./ps7ise-<version>-1.x86_64.rpm     # Fedora, RHEL and rebuilds
sudo pacman -U ps7ise-bin-<version>-1-x86_64.pkg.tar.zst   # Arch
ps7ise
```

Every one of them installs to `/opt/ps7ise` with the command `ps7ise`. If you are testing the
pre-release instead, the files are named `ps7ise-test*` and land in `/opt/ps7ise-test` beside a release —
run `ps7ise-test` and validate `ps7ise-test.desktop`.

If none of those package managers is yours, the `.AppImage` needs no root and nothing installed:

```sh
chmod +x PS7ISE-<version>-x86_64.AppImage && ./PS7ISE-<version>-x86_64.AppImage
```

Check the two things a package can get wrong on your machine:

```sh
command -v ps7ise                                  # /usr/bin/ps7ise
desktop-file-validate /usr/share/applications/ps7ise.desktop
```

and launch it from the desktop environment's application launcher as well as from a terminal — a
launcher start has a different environment from your shell's, and that difference is where
"works in the terminal, not from the icon" bugs live.

### Linux, as a tarball (no root)

```sh
tar -xzf PS7ISE-<version>-linux-x64.tar.gz
cd PS7ISE-<version>-linux-x64
./PS7_ISE
```

### macOS

The `.dmg` is the artifact to install: it opens with the bundle and an `Applications` alias side by side, so
installing means dragging. Nothing in it is signed, so the download arrives with the quarantine flag and
Gatekeeper acts on it the first time:

```sh
gh release download <tag> --pattern '*osx-arm64.dmg'
hdiutil attach "PS7ISE-<version>-osx-arm64.dmg"
xattr -dr com.apple.quarantine "/Volumes/PS7 ISE <version>/PS7 ISE.app"
cp -R "/Volumes/PS7 ISE <version>/PS7 ISE.app" /Applications/
open /Applications/"PS7 ISE.app"
```

`xattr` before the `cp`, and on the copy in `/Applications` if you cleared it only on the mounted one - the
flag travels with the file. If Gatekeeper still refuses, report the exact wording: that is a finding about
shipping unsigned artifacts, which is the current plan, and it belongs in the release notes if it is not
already.

The tarball still exists for anyone who would rather not install anything, and `~/Applications` is worth
knowing about: macOS honours it, Launchpad shows it, and because a normal user owns that folder, the
console's **Run enable-jobs** works there without `sudo`, which `/Applications` needs.

Two things about the bundle are not proven by CI and are what this part of the test is for: what a first
launch says on a real Mac with a real login (the CI runner has a window server and the app did start there,
which is not the same machine state), and whether the app behaves once it is in `/Applications` - the job-host
offer, the file dialogs, the recent-files list.

### Optional, Linux: flatpak

`packaging/flatpak/README.md` has the build commands and the permission ladder. It is a stretch goal
and it is not built in CI: a manifest pins the tarball's checksum, so expect to build it yourself
from the tarball you just tested.

---

## 3. Run the checklist

Do it from a **terminal** so any output the app writes on stderr is in front of you.

| # | Step | Expected |
| --- | --- | --- |
| 1 | Start it | A window titled with the version appears. A black window or no window is a showstopper. |
| 2 | Console | The PowerShell 7 banner and a prompt. `Get-Process \| Select-Object -First 2` paints a table. |
| 3 | `Tab` | Completes at the console prompt **and** in the script pane. |
| 4 | New script, type something, `F5` | It runs; the script's output lands in the console. |
| 5 | File → Open | A dialog appears and loads a `.ps1`. Off Windows this needs an XDG portal service **or** `zenity`: with neither, nothing happens at all. `which zenity` first, and record which one you saw — the portal and zenity draw different dialogs. |
| 6 | Type into a script, close the tab | A confirm dialog appears. Without zenity the tab will not close: nothing is lost, but you cannot close it. |
| 7 | Open a `.ps1` from the shell | `ps7ise /path/to/script.ps1`, or `./PS7_ISE /path/to/script.ps1` with the tarball and on macOS, where there is no launcher yet. It opens in a tab — the `.desktop` entry passes `%F`. |
| 8 | F1 | Opens a browser. |
| 9 | Debug: click a gutter, `F5` | The breakpoint stops, variables show, step over and continue work. |
| 10 | Theme: View menu | Dark and light both render legibly, including the console colours. |
| 11 | File → recent scripts | The scripts you opened or saved are listed below the divider, newest first, and clicking one opens it. Restart the app: the list is still there. It is kept in `settings.xml` — `%APPDATA%\ps7ise\` on Windows, `~/Library/Application Support/ps7ise/` on macOS, `~/.config/ps7ise/` (or `$XDG_CONFIG_HOME`) on Linux — and a package install does not touch it, so an upgrade keeps it and a removal leaves it behind. |

Steps 1–4 are the showstoppers. 5–8 are Beta-blockers on the platform you are on if the prerequisite
(a portal, zenity, `xdg-open`) is installed and it still fails. 9–10 are defects to record, not
reasons to hold the release.

**Also run the engine gate if you have a checkout of the repository** — the payload does not carry it.
`engine-protocol-test.ps1` drives the engine over its real line protocol with no window at all, which
separates "the engine is broken" from "the window is broken":

```sh
git clone https://github.com/haplopeart/PS7_ISE
cd PS7_ISE
pwsh ./engine-protocol-test.ps1 -dist /opt/ps7ise          # installed, or the extracted tarball
```

Expect **PASSED all 76 checks** on Windows and **68–76** elsewhere: a few checks are Windows-only and
the count moves slightly with what the engine returns. A failure there is a showstopper regardless of
what the window looks like.

---

## 4. When it does not work

Record all of this in your report; it is what makes a report actionable:

```sh
# the app
uname -a; ldd --version | head -1        # macOS: sw_vers; uname -m
echo "$XDG_SESSION_TYPE"                 # Linux: must be wayland
which zenity; zenity --version           # dialogs depend on it
# the engine's own log — the front end writes the engine's stderr here
ls -l "${TMPDIR:-/tmp}/ps7ise-engine.log"; tail -40 "${TMPDIR:-/tmp}/ps7ise-engine.log"
```

Known environment causes, so you do not spend an hour on one:

- **No Wayland session.** Wayland only; there is no X11 fallback. `X11` in `XDG_SESSION_TYPE` means
  the app cannot show a window here, which is a documented limitation, not a new bug.
- **No portal and no zenity.** File → Open is then a silent no-op, and a dirty tab cannot be closed.
- **Old glibc.** The release `.deb` needs glibc ≥ 2.39. `ldd --version` says yours. Building on an
  older distro is the fix, not editing the package.
- **WSLg.** Under WSL the window appears on the *Windows* desktop. An app that exits about 6 seconds
  after launch with `Io error: Broken pipe (os error 32)` is WSLg dropping the compositor, and is not
  a bug in this app. Screenshot tools that only look at X11 see a black window under WSLg.
- **A GPU that cannot do Vulkan.** `vkcube` is the quick check: if `vkcube` renders, the app can too.

---

## 5. Optional: enable background jobs

`Start-Job` starts a *second PowerShell* at `$PSHome/pwsh`, and `$PSHome` is this app's own folder.
The app deliberately ships no PowerShell application of its own, so the payload has no `pwsh` and the
console says so at launch. The folder carries `enable-jobs` to close that gap from **your** install:

```sh
./enable-jobs.ps1 -Check      # Windows, PowerShell
./enable-jobs.sh --check      # Linux, macOS
```

`-Check` / `--check` reports the plan; run it without to do the copy (~420 files, ~29 MB) and it
proves the result by running a real job. Then restart the app and:

```powershell
$j = Start-Job { 6 * 7 }; Receive-Job $j -Wait -AutoRemoveJob     # expect 42
```

What it refuses, and why that is correct:

- **A self-contained PowerShell** (one that carries `coreclr`). Those files in the app's folder would
  stop the app's own engine from starting. Get a framework-dependent install: Microsoft's `.deb`,
  `.rpm` and macOS `.pkg`, or `dotnet tool install --global PowerShell --version <version>`.
- **A different version** than the engine was built against, unless you pass
  `-AllowVersionMismatch` / `--allow-version-mismatch`, in which case the test job decides.
- **A folder that is not yours** still gets an answer rather than a dead end: off Windows the console hands
  over `sudo '/opt/ps7ise/enable-jobs.sh'`, and inside an AppImage - where not even `sudo` writes, the
  payload is a squashfs mount - it tells you to copy the payload to `~/.local/share` first and run it there.
  Measured on Ubuntu 24.04 with a build from this branch: the `sudo` line pasted with root's privileges, a
  `dotnet tool` PowerShell installed, copies 414 files, runs a job that returns 42, and the engine stops
  offering anything. A *self-contained* install on `PATH` (Microsoft's `.tar.gz`) is refused first, and
  nothing is left behind by the refusal.
- Undo is `enable-jobs.ps1 -Disable` / `enable-jobs.sh --disable`, which deletes exactly the files listed in
  `enable-jobs.copied.txt`.

If you do not want jobs at all, `ForEach-Object -Parallel` works as-is: it takes runspaces from the
same process and needs no second PowerShell. That is covered by the engine gate.

---

## 6. What to report back

One folder, zipped:

- `report.md` — the checklist table with PASS / FAIL / BLOCKED(environment) per row, and one line each
  on what you actually saw.
- screenshots of: the window at startup, a table rendered in the console, an open dialog, a stopped
  breakpoint. Read text at full resolution — a downscaled screenshot will happily show you a window
  that says something other than what it says.
- the version (`--version` in the title bar, and the artifact filename), OS and glibc, and the log
  tail from §4.

**Showstoppers** (fix before Beta): no window, no prompt, `F5` does not run a script, a crash that
repeats, an engine gate failure. **Not** showstoppers: things that need `zenity` or a portal and say
so, missing Windows-only cmdlets off Windows, no elevation, no X11 session, and the flatpak.

---

## 7. The prompt for an OpenCode instance on that machine

Paste this, replacing `PLATFORM` and `VERSION`:

```text
You are testing a release artifact of PS7 ISE, a PowerShell 7 editor, on a machine you have shell
access to. PLATFORM is one of: linux, macos. VERSION is the release tag.

Read docs/testing/cross-platform.md in the repository for the procedure, and follow it against the
downloaded artifact, not against a source build.

Work through sections 1 to 6 in order: download the artifact, install it, run the ten-step checklist,
collect the diagnostics, and run the engine protocol gate. Write your findings to
~/ps7ise-test-report/report.md with PASS / FAIL / BLOCKED(environment) for every checklist row plus
the reason, save screenshots alongside it, and finish with a short verdict: Beta or not Beta, and why.

Rules:
- Do not modify the application's source, and do not "fix" anything you find. Report it. I will
  decide what to change.
- Do not change accounts, groups, systemd units, or shell profiles. Installing a package from the
  distribution or Microsoft's official installer is fine; ask me before anything else that writes
  outside /opt/ps7ise or ~/ps7ise-test-report.
- Distinguish the app failing from the environment refusing: no Wayland session, no portal and no
  zenity, glibc older than 2.39, WSLg dropping the compositor, no Vulkan device. Those are documented
  limitations; say which one you hit and prove it with the command output.
- A screenshot is evidence; "the process is running" is not. Read the pixels at full resolution and
  quote what the window actually says.
- If a step cannot be run, mark it BLOCKED with what stopped you, and carry on with the rest. Do not
  stop at the first failure.
```

---

## 8. After the verdict

If both platforms come back with no showstopper, the cross-platform branch merges into `main` and the
next release carries all three platforms; the release notes must then keep the macOS quarantine line
and the glibc floor in view, because they are the two things a user hits first.
