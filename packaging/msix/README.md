# The Microsoft Store package

`AppxManifest.xml` and the three logo sizes the manifest names. `build.ps1 -Msix` fills the manifest's two
placeholders, packs a copy of the publish folder with `makeappx` from the Windows SDK, and writes
`artifacts\PS7ISE-<version>-win-<arch>.msix` — the file Partner Center's upload takes.

The reason this channel is worth an artifact at all: **the Store re-signs an MSIX itself.** No certificate to
buy, no SmartScreen warning for the user, and developer registration is free now that the 19-dollar individual and
99-dollar company fees are gone
([Code signing options](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)).
That is the opposite of the downloadable `Setup.exe`, which is the artifact that still waits on a signature
(`docs/backlog.md`). What the Store asks instead is the format, and the format is this folder.

## How it is built

```powershell
./build.ps1 -SelfContained -OutDir dist-msix -Msix      # Windows only: makeappx is an SDK tool
```

The CI Windows job passes `-Msix` next to `-Installer`, so every release already carries the package, and a
`Store packager (Windows)` step says so before the build starts if the runner image ever stops shipping
`makeappx`. Nothing in CI uploads it to the Store: a submission is a person's act, like publishing a release
(`AGENTS.md`).

**Both of those have run on a runner** — dispatch run
[48962334952](https://github.com/haplopeart/PS7_ISE/actions/runs/48962334952) on `main`, 12 December 2026, all
four legs success:

```
makeappx: C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\makeappx.exe
-- Packaging D:\a\PS7_ISE\PS7_ISE\artifacts\PS7ISE-2.3.3-win-x64.msix (makeappx)
   304 payload files packed, 305 read back (the format adds its own block map)
```

and the `ps7ise-windows` artifact that run uploaded contains `PS7ISE-2.3.3-win-x64.msix` at 55.7 MB, beside the
54.3 MB `Setup.exe` and the 54.2 MB tarball. That run also showed the `release` job correctly `skipped`, which
is the tag gate working: a dispatch builds and uploads, it never publishes.

Nothing here is edited per release. `@VERSION@` and `@ARCH@` come from `Cargo.toml` and the host architecture,
and the identity is meant to be stable — a package that changes its `Identity Name` is a different app to
Windows, not an update.

## Two identities a person has to set once

- **`Identity Name`** is `Hcw.PS7ISE`, the same identifier winget uses. Partner Center asks for a product
  identity of its own, so that product has to be created under this name, or this line changed to match it.
- **`Publisher="CN=HCW"`** is a placeholder subject. `makeappx` does not check that it chains to a CA, and the
  Store replaces it with its own signing certificate when it repacks the submission. Which means **this
  artifact cannot be installed by hand** — `Add-AppxPackage` refuses it with `0x800B0109`, a signature that
  could not be verified. That is the absence of the Store's signature, not a defect: the two distribution
  routes are "upload it" and "sign it yourself", and there is no third one.

`runFullTrust` is a restricted capability. Partner Center asks why the app needs it; the answer is one
sentence — the application starts a PowerShell 7 child process of its own and opens files the user picks.

## Verified how

On Windows, against the payload in `dist` (the 2.3.3 build), with `makeappx` from SDK 10.0.26100:

| Checked | Result |
| --- | --- |
| `makeappx pack /h SHA256` | `artifacts\PS7ISE-2.3.3-win-x64.msix`, 21.1 MB from a 56.3 MB payload |
| `makeappx unpack` (semantic validation is on unless `/nv` says otherwise) | `Package extraction succeeded`, 117 payload files packed, 118 read back — the extra one is the package's own block map |
| manifest inside the package | `Name="Hcw.PS7ISE" Publisher="CN=HCW" Version="2.3.3.0" ProcessorArchitecture="x64"`, so both placeholders were filled from `Cargo.toml` and the host |
| files the manifest names | `Assets\StoreLogo.png` (50×50), `Assets\Square44x44Logo.png` (44×44), `Assets\Square150x150Logo.png` (150×150), `PS7_ISE.exe`, `PowerShellEngineHost.exe` all present — they came from `packaging/icons/ps7ise.png`, the same artwork the installer and the desktop entry use |
| writes inside the package | none: the engine log and unsaved tabs go to `temp_dir()`, settings to `%APPDATA%\ps7ise`, and `exe_dir` is only read to find the engine host (`docs/backlog.md`). This is the check MSIX normally fails, and it passes before submission |
| `pwsh .\scripts\check-workflow-blocks.ps1` | OK, so the CI edit is a valid workflow |

### The package CI built, checked on the same machine afterwards

The table above was made against a local `dist`, which on this machine is a **framework-dependent** build: 113
files, 56.3 MB, because the .NET 10 runtime is already installed here. CI builds with `-SelfContained`, so its
payload is the one a release ships — 304 files — and its `.msix` is 55.7 MB rather than 21.1 MB. So the
downloaded artifact was unpacked with the same SDK tool, which validates rather than merely lists (`/nv` was
not passed):

| Checked on `PS7ISE-2.3.3-win-x64.msix` from run 48962334952 | Result |
| --- | --- |
| `makeappx unpack` | `Package extraction succeeded`, exit 0 |
| `AppxManifest.xml` inside it | `<Identity Name="Hcw.PS7ISE" Publisher="CN=HCW" Version="2.3.3.0" ProcessorArchitecture="x64" />` |
| files the manifest names | `PS7_ISE.exe`, `PowerShellEngineHost.exe`, `System.Management.Automation.dll`, and all three `Assets\*.png` present |
| what the self-contained payload brought | 305 files read back, 258 of them `.dll`, plus `Modules\` (14 files) and `runtimes\` (18) and 20 `.psd1` module manifests, so the packaged copy is the engine the `.deb` and the installer carry, not a thinner build |

## What that does not cover

- **Installing and running a package.** It needs a signed package or a machine in developer mode, so it waits
  for the Store's copy. `engine-protocol-test.ps1` drives the engine over its line protocol without a window
  and does not exercise a package layout at all: what a package changes is where the app lives and how it is
  launched, not the protocol.
- **The elevated relaunch.** The toolbar's Run-elevated button relaunches this process with `ShellExecuteW`
  and the `runas` verb (`src/main.rs`). A packaged app asks for elevation differently, so the DISM and
  `MpCmdRun.exe` paths are the one feature likely to behave differently under the package. Nothing here
  changes that code on the strength of a guess: the first packaged build is what settles it, and if `runas`
  does not work from a package the fix belongs in `src/main.rs`, not in this manifest.
- **The listing.** Age rating, privacy questionnaire answers, screenshots at the sizes Partner Center wants,
  and a `StoreLogo` at the scales high-DPI tiles ask for. Those are listing assets, not package contents:
  the package is complete and installable without them.
- `makeappx sig verify` is deliberately not run. The package is unsigned by design, so the only honest result
  is a failure, and the signing is the channel.

## Regenerating the logos

Only needed if `packaging/icons/ps7ise.png` changes. The three files are committed so no build step and no
runner has to resample anything; they were made with `System.Drawing` from Windows PowerShell, at 50, 44 and
150 px with `HighQualityBicubic`, from the 256×256 source.
