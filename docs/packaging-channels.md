# Getting PS7 ISE into other people's package managers

The releases page is the source of truth; everything below either points at it or wraps a file from it.
This is the map of where the application can be installed *from*, what each place asks for, and what is
actually standing in the way. Policies checked 10 December 2026 against the primary sources named in each
row - these processes change, so re-read the link before a first submission.

| Channel | What a user runs | What it needs | Standing in the way |
| --- | --- | --- | --- |
| GitHub Releases | download and install | nothing | - (shipped: Windows x64 exe + tarball, Linux x64 **and** arm64 deb/rpm/tarball/AppImage, macOS arm64 tarball **and** `.dmg` with the `.app` in it; the `pkg.tar.zst` is x86_64 only — Arch builds arm64 from the AUR) |
| winget | `winget install Hcw.PS7ISE` | a multi-file manifest PR per release, three files whose **names the validator checks**: `Hcw.PS7ISE.yaml` (the version manifest, no `.version` in the name), `Hcw.PS7ISE.installer.yaml`, `Hcw.PS7ISE.locale.en-US.yaml`. Plus `InstallerSha256`, `/S` on install **and** uninstall, `ElevationRequirement: elevatesSelf` | **submitted for 2.3.3**: [microsoft/winget-pkgs#503411](https://github.com/microsoft/winget-pkgs/pull/503411). Signing is **not** required for an `.exe` installer ([Policies.md](https://github.com/microsoft/winget-pkgs/blob/master/doc/Policies.md), [repository](https://learn.microsoft.com/windows/package-manager/package/repository)). Three things per release after this, all three learned the hard way on that PR: the schema header must be the **first line** of every file (`# yaml-language-server: $schema=https://aka.ms/winget-manifest.<type>.1.28.0.schema.json`); the version manifest is named `Hcw.PS7ISE.yaml`, **not** `.version.yaml`; and the `ManifestVersion` must be one winget-pkgs *accepts* (1.28.0 today - its `doc/manifest/schema` stops there, behind winget-cli's `latest`). None of the three is something a JSON-schema check can tell you: ajv validated all three files clean before their pipeline rejected them twice. The CLA comment was posted on 12 December and **every gate is now green**: jobs `01`-`10` all success, including `07. Installers Scan` (Microsoft's anti-malware pass over the unsigned payload) and `08. Installation Validation` (it installs and uninstalls the package silently), plus `09. Installer Metadata Validation`, so `AppsAndFeaturesEntries` agrees with what NSIS really writes. Labels `Azure-Pipeline-Passed` + `Validation-Completed`, `mergeable_state: clean`. What remains is a **community moderator's approval** - a volunteer's act, not something to chase |
| Chocolatey | `choco install ps7ise` | a `.nuspec` whose script downloads the same Setup.exe, checksummed; icon hosted on a CDN; tags under 10; a community account and `choco push` | **2.3.5 submitted, in moderation** - the account exists and the corrected package is queued (the first push failed automated validation on a stale 2.3.4 asset URL, fixed in `chocolateyinstall.ps1`); `push-chocolatey.ps1` reads the key from the gitignored `.apikey`. CI packs the `.nupkg` into every release's artifacts (`ps7ise.<version>.nupkg`, 3.9 KB). Every version is human-moderated until the package is marked trusted ([create](https://docs.chocolatey.org/en-us/create/create-packages), [moderation](https://docs.chocolatey.org/en-us/community-repository/moderation)) |
| NuGet — nuget.org, and **GitHub Packages** (`nuget.pkg.github.com`) | - | not an install path for a GUI application, on either host | nuget.org serves libraries and `dotnet tool` console apphosts. A GitHub NuGet feed is worse for a public download than that: **a personal access token (classic) is needed to install, publish and delete private, internal and public packages** ([Authenticating to GitHub Packages](https://docs.github.com/en/packages/learn-github-packages/about-permissions-for-github-packages#about-scopes-and-permissions-for-package-registries)) — only the Container registry allows anonymous pulls — so a user following a README would be asked for a token before getting the app. It is also v3-only, while `choco` installs from NuGet **v2** OData ([Chocolatey API](https://docs.chocolatey.org/en-us/community-repository/api)), so it cannot host the Chocolatey package for a team either. What NuGet *is* good for here, and worth a look: publishing `PowerShellEngineHost` as a library so another .NET project can host the engine without this front end. See [the backlog](backlog.md) |
| Microsoft Store | `winget install` from `msstore` | an **MSIX** package - not our `Setup.exe` - a Partner account, age rating and privacy questionnaire answers | **no purchase**, which is new: registration is free ([storedeveloper.microsoft.com](https://storedeveloper.microsoft.com), the $19 individual and $99 company fees have been removed), and for an MSIX submission **Microsoft re-signs the package itself**, so there is no certificate to buy and no SmartScreen warning for users ([Code signing options](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options), updated 10 Nov 2026). What it does ask for is the format: the Store's MSI/EXE path *does* require the installer and its PE files to chain to a [Trusted Root Program](https://learn.microsoft.com/en-us/security/trusted-root/participants-list) CA and refuses self-signed. So this channel is packaging work, not money, and **the packaging is done**: `build.ps1 -Msix` fills `packaging/msix/AppxManifest.xml` and packs the publish folder with `makeappx`, CI's Windows job runs it on every release, and the result is `artifacts\PS7ISE-<version>-win-<arch>.msix` ([packaging/msix/README.md](../packaging/msix/README.md) has the evidence, including that an unsigned package cannot be sideloaded - the Store's signature is the point). The check MSIX normally fails - an app that writes inside its own install location - is already clean here (temp and settings only, see [the backlog](backlog.md)); what a packaged build must exercise is the elevated relaunch |
| OBS (build.opensuse.org) | `apt install ps7ise` / `dnf install ps7ise` after one repo line | one project holding `packaging/obs/ps7ise.spec`, the release's two tarballs and the tag's `ps7ise.desktop` / `ps7ise.png`, built for Debian, Ubuntu, Fedora, openSUSE and Arch, x86_64 **and** aarch64. Building from an upstream *binary* tarball is a documented mode, not a workaround ([Publishing Upstream Binaries](https://openbuildservice.org/help/manuals/obs-user-guide/cha-obs-best-practices-upstream)) | an OBS account and a per-release trigger; `packaging/obs/README.md` is the `osc` sequence. **The biggest Linux win for the least new work** — and its Arch build roots cover aarch64, so it is also the way to get an arm64 `.pkg.tar.zst` built by Arch's own tooling, which CI cannot do (`PLATFORMS.md`) |
| Fedora COPR | `dnf copr enable` then install | **the spec URL alone** - `copr build` takes SRPMs or SPECs and nothing else, so `packaging/obs/ps7ise.spec` names its five sources as https URLs when COPR builds it (a `copr_projectname` conditional; OBS keeps the plain filenames) | a Fedora Account and a token, then four commands (`packaging/obs/README.md`, *COPR, in four commands*; chroot names and both Source identities verified against `copr-cli` 2.9 and rpm 6.1). A cheap pilot before the OBS work: the spec is already built and `dnf`-installed in a Fedora container, both architectures, gate passing. Two caveats written up there: each build re-downloads both tarballs through GitHub's asset counter, and COPR prunes all but the newest build per package name |
| Launchpad PPA | `add-apt-repository` | a Debian *source* upload per series | OBS covers the same ground for less work and reaches RPM users too |
| Debian / Ubuntu / Fedora / Arch **official** archives | `apt install ps7ise` with no third-party repo | a maintainer inside the project plus a build that needs no network - and NuGet is the wall: PowerShell's SDK is not in any of them, which is why Microsoft ships its own `.deb`/`.rpm` too | not realistic; the AUR and an OBS repo are the answer for these users |
| AUR `ps7ise-bin` | `yay -S ps7ise-bin` | `packaging/arch/PKGBUILD` (proven) and a `.SRCINFO` | **parked, not by us**: the AUR has issued no new accounts since June 2026 and gives no ETA, so there is no account to push with. Everything else is ready - `docs/aur.md` is the checklist for the day it reopens, and says what Arch users install meanwhile (`pacman -U` of the release's `pkg.tar.zst`, or `makepkg -si` of that recipe, which is also the only Arch-on-ARM route). It carries `x86_64` **and** `aarch64` since 2.3.3 |
| Gentoo | `emerge ps7ise-bin` after adding the overlay | `packaging/gentoo/` - which **is** an overlay as files (`profiles/repo_name`, `metadata/layout.conf`, `app-editors/ps7ise-bin/` with `metadata.xml`): an ebuild over the release tarball, `RESTRICT="mirror strip"`, `QA_PREBUILT` for the runtime's own ELFs | the overlay repository is published - `haplopeart/ps7ise-overlay`, seeded 30 December 2026 (`packaging/gentoo/README.md` carries the sync) - and verified end to end in a `gentoo/stage3` container on 30 December 2026 - Manifest digests against the real tarballs, install layout, and `engine-protocol-test.ps1` at 76/76 against the installed payload (`pkgcheck` still wants a full Gentoo box). A prebuilt binary is **not** what bars the main tree - `app-shells/pwsh-bin` and `app-editors/vscode` ship exactly that there - what it wants is a maintainer to adopt the package, and a source build of this one needs cargo plus an offline NuGet restore of a package nobody mirrors |
| Flathub | `flatpak install flathub …` | built from source with no network at build time; exceptions are at reviewer discretion and aimed at well-known vendors | two things: the offline source build, **and** the generative-AI policy ([requirements](https://docs.flathub.org/docs/for-app-authors/requirements), revised 8 Oct 2026) - manifests must contain no AI-generated or AI-assisted content, and agents must not open or automate submission pull requests or write their text. Application material must be disclosed with parts and extent. This is your call to make and your hands to do it with, not mine |
| snap | `sudo snap install ps7ise` | a `snapcraft.yaml` and a Snap Store account | snapd is not on every distribution and the store review is its own process. Optional |
| Homebrew | `brew install haplopeart/ps7ise/ps7ise` | the `homebrew-ps7ise` tap with `Formula/ps7ise.rb` - version, the tarball digest, an install that builds the `.app` bundle from the raw files | - **shipped and hand-tested on real macOS hardware, 29 December 2026**: engine starts in ~3 s from the installed bundle. Unsigned, so the formula's `caveats` carries the `xattr` line until there is a Developer ID. The `.dmg`-based cask draft was removed (never tested, and the tap never carried a `Casks/` folder); the formula's `test` block was fixed to match the installed bundle name and passed `brew test ps7ise` on real hardware, 30 December 2026 - `packaging/homebrew/README.md` |
| Nixpkgs | `nix profile install nixpkgs#ps7ise` | a small `-bin` derivation over the release tarball | a human-reviewed PR to nixpkgs. Small, and the Nix crowd is this product's crowd |

## Order worth doing them in

1. **winget - validated end to end for 2.3.3, waiting on a moderator.**
   [microsoft/winget-pkgs#503411](https://github.com/microsoft/winget-pkgs/pull/503411) has all ten of its
   validation jobs and the CLA green. Free, no signing, and it is where a Windows user already is. What each
   later release needs is the manifest set and nothing else.
2. **OBS.** `packaging/obs/ps7ise.spec` is written and verified in a Fedora container; one project gives an
   apt repo and an rpm repo, both architectures, and it is the difference
   between "download a .deb" and "it updates with your system".
3. **Chocolatey - 2.3.5 submitted, in moderation.** The account exists and `choco push` has run: the first
    attempt failed automated validation (a stale 2.3.4 asset URL, fixed in `chocolateyinstall.ps1`), and the
    corrected package re-pushed 30 December 2026 is queued with all three test stages pending. Later releases
    need the version bump and a push - `push-chocolatey.ps1` reads the key from the gitignored `.apikey`.
4. **AUR.** Built and verified, and blocked on something we do not control: the AUR has not issued new
   accounts since June 2026 and gives no ETA. `docs/aur.md` says what Arch users install in the meantime and
   how to tell when sign-ups reopen.
5. **Microsoft Store: the artifact exists and CI makes it, the listing does not.** `build.ps1 -Msix` and the CI
   Windows job produce a Store-ready `.msix` on every release - proven on a runner, not just here: dispatch run
   [48962334952](https://github.com/haplopeart/PS7_ISE/actions/runs/48962334952) found
   `makeappx.exe` under `Windows Kits\10\bin\10.0.26100.0\x64` on `windows-latest`, packed 304 payload files, and
   uploaded a 55.7 MB `PS7ISE-2.3.3-win-x64.msix` that unpacks clean. Registration is free, and the Store signs
   the package for
   us, so no purchase is involved (see its row above). What is left is a Partner Center product whose identity
   matches `Hcw.PS7ISE`, the age rating and privacy answers, and the listing screenshots.
6. **Homebrew is shipped.** The tap `haplopeart/homebrew-ps7ise` carries `Formula/ps7ise.rb`, which builds the `.app` bundle from the release tarball; verified on real macOS hardware on 29 December 2026.
   Unsigned, so the `xattr` line stays in the caveats.
7. Flathub, snap, Nix when there is demand from users on those systems - each is its own
   account and its own review, and none of them reaches anyone the first four have not already reached.

**What still waits on a signature is the downloadable `Setup.exe`, not the Store.** For that, money is not the
only answer any more: [SignPath Foundation](https://signpath.io) signs qualifying **open-source** projects free
of charge, Azure Artifact Signing (formerly Trusted Signing) is about $9.99/month but limited to individuals in
the USA and Canada, and an EV certificate no longer buys instant SmartScreen trust - that changed in 2024, so
the EV premium is not what it used to be. `docs/backlog.md` keeps the decision.

## What was changed so the Windows channels would accept us

An NSIS installer already supports `/S`, but this one had a courtesy dialog in its uninstall section that
fires when the install folder still holds files - the ordinary case once `enable-jobs` has copied a job
host in. winget's and Chocolatey's pipelines run `uninstall.exe /S` and wait, so a dialog they cannot
answer is a submission that times out. It is now behind `IfSilent` (`PS7ISE-Installer.nsi`), verified to
compile with `makensis`.

## Where the submission files live, and what changes each release

`packaging/winget/<version>/` holds the three manifests for one Windows release - version, defaultLocale,
installer - validated against winget's current submission schema (1.28.0, [the newest winget-pkgs accepts](https://github.com/microsoft/winget-pkgs/tree/master/doc/manifest/schema); the `latest` schemas in [winget-cli](https://github.com/microsoft/winget-cli/tree/master/schemas/JSON/manifests) are ahead of it, and a manifest newer than what the repository accepts is rejected by its CI).
The newest folder is the one to submit. A submission copies that folder to `manifests/h/Hcw/PS7ISE/<version>/`
in a fork of `winget-pkgs` (the first directory after `manifests/` is the lower-cased first letter of the
identifier) and opens a PR. **The release must be published first**: winget's verification downloads
`InstallerUrl`, and a draft release's assets are not publicly fetchable, so a PR opened against a draft fails
its own installer check for a reason the diff does not show.
`wingetcreate new <Setup.exe>` generates the same set and can open the PR; the copy in this repository is the
one to keep and diff, because it holds the two things no generator knows: that `uninstall.exe /S` stays
silent, and that the installer elevates itself, which is what `RequestExecutionLevel admin` in
`PS7ISE-Installer.nsi` means and why the manifest says `elevatesSelf` rather than `elevationRequired`. Three
things their validator checks that a schema does not, each one costing a round trip on
[microsoft/winget-pkgs#503411](https://github.com/microsoft/winget-pkgs/pull/503411): the version manifest is
`Hcw.PS7ISE.yaml` (**not** `Hcw.PS7ISE.version.yaml`), the other two are
`Hcw.PS7ISE.installer.yaml` / `Hcw.PS7ISE.locale.en-US.yaml`, and the **first line** of each file is
`# yaml-language-server: $schema=https://aka.ms/winget-manifest.<type>.1.28.0.schema.json`, where `<type>` is
`version`, `installer` or `defaultLocale`. Prose comments go below that line, never above it. The
`Hcw` namespace is opened by the first submission; if it is ever disputed, `winget-pkgs` has a claim process
that asks who owns the software, and the answer here is this repository.

`packaging/chocolatey/` holds `ps7ise.nuspec` with its install and uninstall scripts: the same Setup.exe,
downloaded and checksummed, which is what the community repository asks of a package that wraps an upstream
binary. **CI packs it on every release**, so the file `choco push` takes exists without anyone remembering to
build it - run [48965247978](https://github.com/haplopeart/PS7_ISE/actions/runs/48965247978):

```
nuspec version 2.3.3 agrees with Cargo.toml
Attempting to build package from 'ps7ise.nuspec'.
Successfully created package 'D:\a\PS7_ISE\PS7_ISE\ps7ise.2.3.3.nupkg'
package: 3870 bytes
entry: ps7ise.nuspec                    entry: tools/chocolateyinstall.ps1
entry: tools/chocolateyuninstall.ps1    entry: _rels/.rels
entry: [Content_Types].xml              entry: package/services/metadata/core-properties/c2ce…dbde.psmdcp
```

That step also **refuses the build** when `ps7ise.nuspec`'s `<version>` and `Cargo.toml` disagree - the drift a
moderator would catch by hand and a release manager would rather not meet after `choco push` - and it skips on
the Test flavour, which is not what Chocolatey carries. `choco push` itself needs a community account, and every
version of a new package is human-moderated before it goes live. A `.nupkg` is also the answer to "and
NuGet": nothing on nuget.org installs a GUI application, and a package whose payload is a `tools\` pair of
scripts *is* the Chocolatey shape.

Both carry a version number and a checksum, so both are touched by every release, and neither needs an
account to exist before it can be written and reviewed here. The Chocolatey pair was checked against the
published release rather than against memory: its `url64` is the asset the release serves
(`PS7ISE-2.3.3-win-x64-Setup.exe`) and its `checksum64` equals the digest GitHub computed for it —
`a53137d51eb1d08c…`, readable without downloading with
`gh release view v2.3.3 --json assets`. The uninstaller runs the entry Add/Remove Programs registered rather
than deleting files, which is the same reasoning the NSIS script itself uses.

`packaging/obs/ps7ise.spec` is the `.rpm` over a **published** release, for OBS and COPR, and it is a
different file from `packaging/rpm/ps7ise.spec` on purpose: that one is the template `build.ps1` fills in to
package the build it just made, this one names the release's tarballs so a build worker that never ran
`build.ps1` can produce the same package. They install the same paths and carry the same two dependency
lessons, so changing one means changing the other; `packaging/obs/README.md` is the `osc` sequence and says
what the Fedora container check does and does not cover.

`packaging/gentoo/` is an overlay in folder form - `profiles/repo_name` names it, `metadata/layout.conf` says
what it masters off. It cannot be *used* until it sits at the root of a repository of its own, which is why
its README starts with the local route (copy it into `/var/db/repos/ps7ise`) and then the published one; it
has not been run on its own platform yet. Homebrew is the exception now: the tap `haplopeart/homebrew-ps7ise`
exists, and its `Formula/ps7ise.rb` was verified on real macOS hardware on 29 December 2026.

## Per release, once the tag is published

- `packaging/arch/PKGBUILD`: `pkgver` and the four sums, one per payload plus the two tag files (`docs/aur.md`), push to the AUR.
- winget: copy `packaging/winget/<previous>` to the new version, then in those three files the
  `PackageVersion`, the release URL, `InstallerSha256` and the `DisplayVersion` in
  `AppsAndFeaturesEntries`. The digest is readable off the release without downloading
  (`gh api repos/haplopeart/PS7_ISE/releases/tags/<tag> --jq '.assets[] | "\(.name) \(.digest)"'`).
  Re-validate before opening the PR: convert each file with `npx js-yaml` and check it against the **1.28.0**
  schema with `npx ajv-cli validate -s manifest.installer.1.28.0.json -d <file>.json --spec=draft7 --strict=false`
  (the `latest` schemas are ahead of what the repository accepts). ajv passing is necessary and not sufficient:
  it cannot see the file names or the schema header, so check those three against the paragraph above.
- Chocolatey: `ps7ise.nuspec`'s `<version>` and `releaseNotes`, `chocolateyinstall.ps1`'s URL and
  `checksum64`. CI then packs it and refuses the build if the nuspec's version is not the release's; the push
  is `choco push` on the `ps7ise.<version>.nupkg` from the release's artifacts.
- OBS: `osc commit` a bumped spec, or a `_service` that pulls the release, and their workers rebuild every
  distribution from it. Concretely: `Version:` in `packaging/obs/ps7ise.spec`, and the two release tarballs
  and the tag's `ps7ise.desktop` / `ps7ise.png` added to the OBS package
  (`packaging/obs/README.md` has the `osc` commands).
- COPR: one command, after the tag exists - the spec's COPR identity pins its source URLs to `v<version>`, so
  submit the spec *from the tag*:
  `copr-cli build ps7ise https://raw.githubusercontent.com/haplopeart/PS7_ISE/v<version>/packaging/obs/ps7ise.spec`.
  No clone, no upload. `packaging/obs/README.md` has the project creation and the two caveats (both tarballs
  are fetched per build, through GitHub's asset counter, and COPR keeps only the newest build per package).
- Gentoo: copy the ebuild to `ps7ise-bin-<version>.ebuild` — nothing inside it changes, because `SRC_URI` is
  built out of `${PV}` — and regenerate the Manifest. `packaging/gentoo/README.md`.
- Microsoft Store: nothing to edit. CI's Windows job packs `PS7ISE-<version>-win-<arch>.msix` from the same
  payload and attaches it to the release; the version and architecture are filled in from `Cargo.toml` and the
  runner. Uploading that file to Partner Center is a person's act, and `packaging/msix/README.md` says what a
  first submission also needs (screenshots, age rating, privacy answers) and which one feature to test on the
  installed package.
- Homebrew: `url`, `version` and `sha256` in the tap's `Formula/ps7ise.rb`, both read off the release
  (`gh release view … --json assets`), then push the tap repository.

Keep the version string plain digits (`2.3.1`, never `2.3.1-rc1`): winget, Chocolatey and OBS each parse
it their own way, and a suffix is where those parsers disagree with us.
