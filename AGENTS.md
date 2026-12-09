# Project rules

## PowerShell version policy

- Ship the **newest stable PowerShell 7 on its newest supported .NET**, currently
  `7.6.11` on `net10.0` (.NET 10). Do not drop to an older framework to make a build
  easier.
- **Do not chase a release on the day it lands.** A fresh minor release stays unpicked
  until it has had patches: `7.7.0` is deliberately deferred, it goes in a later build
  once Microsoft has shipped fixes for it.
- The single source of truth is `<PowerShellVersion>` in
  `PowerShellEngineHost\PowerShellEngineHost\PowerShellEngineHost.csproj`. Bumping it
  means also setting `<TargetFramework>` to the framework that release is built for
  (`net8.0` for 7.4, `net9.0` for 7.5, `net10.0` for 7.6, `net11.0` for 7.7 - the 7.7.0
  SDK package targets `net11.0` only, it will not restore against `net10.0`) - a mismatch
  is a restore error, not a warning. Nothing else in the app names a version: `build.ps1`
  finds the module folder by pattern.
- After a bump, `.\build.ps1`. `dist\` is **not tracked** on this branch: it holds the payload
  for the machine that built it, and the app now targets three platforms, so a committed copy
  would be a payload two thirds of clones cannot run. CI builds one per OS and attaches each
  to the release.
- The installer is **not** tracked: `PS7ISE-Setup.exe` is a 48 MB build product and a release
  attaches one copy of it. Build it with
  `.\build.ps1 -SelfContained -OutDir dist-setup -Installer`, which hands the current version to
  `makensis` so Add/Remove Programs cannot disagree with the exe inside.

## Do not resurrect

Hosting .NET **in-process** through `hostfxr` was tried and abandoned: every
`UnmanagedCallersOnly` entry point that touches `Microsoft.PowerShell.SDK` fails to
resolve (`0x80131509`), and Native AOT is closed off because `System.Management.Automation`
reflects over itself. The engine stays a child process.

`EM_REPLACESEL`, `EM_SETTEXTEX`, `EM_STREAMIN`, `WM_PASTE` and friends are all no-ops on
the console control in this environment. `WM_SETTEXT` is the only write that works, which
is why the console document lives in memory and colour is replayed per run after every
refresh.

## Verifying by hand

RichEdit content cannot be read reliably from another process - `GetWindowTextW`,
`WM_GETTEXT` and `EM_GETTEXTLENGTHEX` all lie here. Use a `PrintWindow` screenshot, or the
in-process log with `PS7ISE_DEBUG=1`.

`cargo` is not on `PATH` in this shell; prefix with `C:\Users\haplo\.cargo\bin`. The
release build must stay warning-free.

## Running the Linux build under WSL

`scripts\linux-toolchain-setup.sh` sets the box up; its `verify` stage reports the two things
that stop a window appearing, neither of which is the app:

- **The compositor socket.** WSLg keeps `wayland-0` in `/mnt/wslg/runtime-dir`, while
  `XDG_RUNTIME_DIR` is `/run/user/<uid>`. A client looks in the latter and iced dies with
  `Create event loop: WaylandError(NoCompositor)`, which reads like a broken WSLg.
  `sudo ./scripts/linux-toolchain-setup.sh display` links it.
- **The render node.** `/dev/dri/renderD128` is `root:render 0660` and WSL applies no logind
  `uaccess` ACL, so the same stage adds `render,video`. Group membership needs
  `wsl --terminate <distro>` - a new `bash -c` will not pick it up. Never do this from a
  package: a `.deb` postinst must not touch groups.

This distro packages no `ms-vulkan-drivers`, so the Vulkan device is **llvmpipe** (software) -
`vkcube` picks it too. Real desktops get their own driver; nothing here is app-specific.

Evidence method: capture the **Windows** desktop with `Graphics.CopyFromScreen`. `grim` fails
on WSLg (no `wlr-screencopy-unstable-v1`), `magick import` is broken on 26.04, and X11-only
capture is black. The window title is `PowerShell 7 ISE v<x>` and `WM_CLASS` is `PS7_ISE`, so
matching top-levels on the process name misses it.

WSL writes to `/mnt/c` and `/mnt/m`, and `/tmp` is a tmpfs: never let a `cp`/`rm` source be
empty. Build payloads under `$HOME`, not `/tmp`.
