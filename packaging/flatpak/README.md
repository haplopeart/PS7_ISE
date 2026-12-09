# PS7 ISE as a flatpak

**Status: built and run.** On Ubuntu 26.04 with flatpak 1.16.6 and flatpak-builder 1.4.8, against
the payload from `build.ps1 -Package`, the app installed into the user's flatpak directory and
opened a window with a PowerShell 7.6.11 banner and a working prompt (under WSL2/WSLg; see the
glibc note below before trying a different runtime). It is a stretch goal, and the least suitable
of the Linux deliverables. Read the last section before spending time on it: a sandbox and a system
administration tool disagree about who is in charge, and no amount of permission granting fixes
that — it changes what the tool can reach, not who it runs as.

It is **not built in CI**, deliberately: the manifest pins the payload tarball's sha256, so a
release touches two files, and automating that (checksum into the manifest from the build, one
commit per release) is a decision to make when someone is actually publishing flatpaks.

For most people the answer is `.deb` (installed, in the launcher, `ps7ise` on PATH) or the tarball
(no root, no install). This is for anyone who specifically wants it sandboxed.

## Build it

The manifest does not compile anything: it unpacks the self-contained tarball that
`build.ps1 -Package` already produced. You need `flatpak`, `flatpak-builder`, and the
freedesktop runtime and SDK:

```sh
sudo apt install flatpak flatpak-builder
flatpak remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install -y flathub org.freedesktop.Platform/x86_64/26.08 org.freedesktop.Sdk/x86_64/26.08
```

Use a runtime at least as new as the distro that built the payload — the manifest's `26.08` is
glibc 2.44, and the number is the whole story: see
[the runtime is the glibc floor](#the-runtime-is-the-glibc-floor).

Then, from the repository root — the tarball's name and sha256 are pinned in the manifest, so a
new build means updating both:

```sh
cp artifacts/PS7ISE-<version>-linux-x64.tar.gz packaging/flatpak/
sha256sum artifacts/PS7ISE-<version>-linux-x64.tar.gz   # goes in the manifest's sha256:
flatpak-builder --user -y --force-clean --install flatpak-build \
    packaging/flatpak/com.haplopeart.PS7ISE.yaml
flatpak run com.haplopeart.PS7ISE
```

`--user` puts it in your own flatpak installation, so nothing needs `sudo`; `--install` is
flatpak-builder's "install it if the build succeeded". `flatpak-builder --keep-build-dirs` is worth
adding the first time, because `flatpak-build` then holds the assembled `/app` to look inside.

`flatpak-builder` refuses a source whose checksum does not match, which is the only guard here
that the payload inside the container is the one you just built.

An aarch64 build needs its own `[arch.aarch64]` source block with its own checksum: the payload
contains compiled .NET and Rust binaries, so the tarball is not portable between architectures.

## The runtime is the glibc floor

The first flatpak built here refused to start, and the message is worth recognising because it names
neither flatpak nor glibc as the culprit:

```
/app/lib/ps7ise/PS7_ISE: /usr/lib/x86_64-linux-gnu/libm.so.6: version `GLIBC_2.43' not found
                       (required by /app/lib/ps7ise/PS7_ISE)
```

The container brings its own C library, so the floor is the **runtime's**, not the host's: the
payload had been built on Ubuntu 26.04 (glibc 2.43) and the 24.08 runtime carries 2.40. Reading the
number inside the sandbox is one command:

```sh
flatpak run --command=ldd com.haplopeart.PS7ISE --version | head -1
```

Three ways to fix it, in the order worth trying. Pick a newer runtime — what this manifest does now,
26.08 being glibc 2.44, and the run above is what verified it. Or build the payload on an older
distro, which lowers the floor for the `.deb` as well and is why the Linux CI job names
`ubuntu-24.04` rather than following `ubuntu-latest`. Or build the payload *inside*
`org.freedesktop.Sdk`, which ties the two numbers together permanently at the cost of carrying a
Rust toolchain and a .NET SDK into the SDK sandbox: the right answer for a Flathub submission, and
more work than a flatpak you install yourself justifies.

`flatpak-builder` tells you when it is behind the times too:

```
Info: org.freedesktop.Platform is end-of-life, with reason: ... 24.08 is no longer receiving fixes
```

which is the same fact from the other direction.

The direction that CI goes in helps: because the Linux job builds on `ubuntu-24.04`, a release
payload's floor is glibc 2.39 — visible in the artifact as `Depends: libc6 (>= 2.39)` — so a release
tarball also runs on the older runtimes. It is a payload built on a bleeding-edge desktop that
narrows what the flatpak can use, which is why this manifest says which runtime it was verified
against rather than the oldest one that happens to parse.

## Permissions, and what each one buys

These are already in `finish-args`. The same list applied at runtime, to an installed app, is
`flatpak override --user` with the same strings; `flatpak info --show-permissions
com.haplopeart.PS7ISE` shows what is in effect.

| Grant | What it is for | Without it |
| --- | --- | --- |
| `--socket=wayland` | the window | `Create event loop: WaylandError(NoCompositor)` and no process to look at |
| `--device=dri` | the GPU: wgpu renders through `/dev/dri/renderD128` | software rendering inside the sandbox; works, slowly |
| `--share=network` | `Invoke-WebRequest`, `Invoke-RestMethod`, PSGallery, PSRP | every network cmdlet fails; the shell itself is fine |
| `--filesystem=host` | the files you came here to edit and administer, plus `~/.config/powershell` (your profile) and `~/.local/share/powershell` (installed modules, PSReadLine history) | a private `~/.var/app/com.haplopeart.PS7ISE`: no profile, no modules, no visible home |
| `--talk-name=org.freedesktop.portal.Desktop` | File → Open and Save As, through the desktop portal | Open does nothing at all: rfd logs and returns "cancelled", so a silent no-op is the symptom to recognise |

Confirm-and-warn boxes (closing a dirty tab) do not go through the portal — rfd runs `zenity`, and
the freedesktop runtime ships one (3.44.6 on 26.08), so they work inside the sandbox with no extra
grant. That is luck rather than design: an older runtime without zenity makes a dirty tab
un-closable, which fails safe (nothing is discarded) and is silent.

The narrowest set that is still usable as an editor, if `host` is more than you want to give:

```sh
flatpak override --user com.haplopeart.PS7ISE \
    --nofilesystem=host \
    --filesystem=home \
    --filesystem=xdg-download \
    --filesystem=~/.config/powershell:create \
    --filesystem=~/.local/share/powershell:create
```

`--filesystem=host` versus `--filesystem=home`: `host` is `/home` plus a few system paths. Neither
reaches anything owned by another user or by root — that is not a missing flag, see below.

To see what the app is actually asking the session bus for, when a dialog misbehaves:

```sh
flatpak run --log-session-bus com.haplopeart.PS7ISE 2>&1 | grep -i portal
```

and to look around inside the sandbox instead of running the app:

```sh
flatpak run --command=bash com.haplopeart.PS7ISE
flatpak run --command=/app/lib/ps7ise/PowerShellEngineHost com.haplopeart.PS7ISE   # the engine, alone
```

That second one is the quickest way to tell a sandbox problem from an engine problem: the engine
speaks its line protocol on the terminal, so if it prints a banner and a prompt, the payload is
fine and the front end is what failed.

## What flatpak will not give you

This is the part that decides whether the format is right for you. Flatpak changes what a process
can see; it never changes what it *is*. The app inside the container runs as your unprivileged
account, in a mount namespace, and nothing in `finish-args` lifts that.

- **No elevation.** There is no UAC equivalent, no `pkexec` path that the manifest can request,
  and no way to become root inside the sandbox. `Dism.exe`, `gpupdate`, the service controller,
  writing `C:\`-equivalents like `/etc`, loading a kernel module: all out of reach.
- **No host process control.** Other users' processes cannot be seen or signalled, so
  `Get-Process` shows the container's view, and `Stop-Process` on something outside it fails.
- **No system D-Bus, no systemd unit control, no `loginctl`.** A sandboxed app may talk to the
  *session* bus portals, not to `org.freedesktop.login1` or `systemd1` on the system bus.
- **No removable-device or mount management.** `udisks2` is a system-bus service.
- **No background jobs.** `Start-Job` needs a `pwsh` in the engine's own folder, and `enable-jobs`
  writes into that folder — inside the container it is `/app/lib/ps7ise`, which is read-only. The
  console will say it cannot find `pwsh`. `ForEach-Object -Parallel` needs nothing and works.

For that work, install the `.deb` or unpack the tarball and run it the way you would run `pwsh` —
`sudo`, a privileged shell, whatever the task needs. A flatpak of this application will never be a
system administration console; it is a sandboxed editor with a PowerShell in it, which is a fine
thing to want and a different thing to be told.

## Why this is not on Flathub

`--filesystem=host` is refused by the app store, and it is the grant that makes the application
worth packaging for this use. So this manifest describes a build you distribute yourself: a
release attachment, or your own machine. A store-shaped variant would mean dropping `host` for
`home` plus explicit paths and accepting that "open a script anywhere on the disk" becomes "open a
script where the portal lets you" — do that only if a store listing is actually the goal.

## What was actually seen

Built on Ubuntu 26.04 (WSL2), `org.freedesktop.Platform` 26.08, installed with `--user`:

- the window opened on the Windows desktop through WSLg with the banner, the prompt and a working
  session, rendering inside the sandbox through Mesa, and the usual
  `MESA-EGL: warning: failed to get driver name for fd -1` noise around it;
- the console reported the engine's own folder as `/app/lib/ps7ise`, which is the payload's location
  in the container and confirms the launcher, not the host's filesystem, was used;
- on the 24.08 runtime the same payload did not start at all, for the glibc reason above;
- `zenity` is present in the 26.08 runtime, so the confirm-and-warn boxes have a backend;
- File → Open through the portal was **not** exercised — nothing was clicked. If a dialog ever fails
  inside the sandbox, `flatpak run --log-session-bus com.haplopeart.PS7ISE` and grep for `portal` is
  where to start, and the first thing to check is whether a portal service is running at all.
