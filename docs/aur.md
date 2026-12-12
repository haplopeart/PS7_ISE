# Getting PS7 ISE into the Arch User Repository

Everything the AUR needs is in this repository already: `packaging/arch/PKGBUILD` builds
`ps7ise-bin`, and it has been built and installed with real `makepkg` and `pacman` in an Arch
container. The one thing that cannot be done from here is the push, which needs **your** AUR account
and SSH key. Two commands of yours and it is published.

> [!IMPORTANT]
> **Blocked from outside, as of 12 December 2026: the AUR is not issuing accounts.** New registration was
> switched off on 11–12 June 2026 during a wave of malicious package uploads
> ([LWN, 19 June 2026](https://lwn.net/Articles/1077619/)), reopened on 13 July with harder sign-up
> (disposable domains rejected, mandatory time-limited email verification), and closed again. There is no
> ETA, and the project says the closure is open-ended: the October 2026
> [monthly report](https://monthly-reports.archlinux.page/2026/10) says account creation stays restricted
> while "old users remain able to create and adopt new packages", and that they "are not confident that we
> can reopen account creation". So this document is parked, not abandoned: **nothing in `packaging/arch/`
> changes when the closure ends**, and the two commands below are still the whole job. What to do until then
> is at the end, under [Checking whether registration has reopened](#checking-whether-registration-has-reopened).

## What is being submitted

| | |
| --- | --- |
| Package name | `ps7ise-bin` — AUR policy names a package that ships prebuilt binaries rather than compiling them `*-bin` |
| Installs to | `/opt/ps7ise`, with `/usr/bin/ps7ise` symlinked to it — the same layout the `.deb` uses |
| Payload | `PS7ISE-<version>-linux-x64.tar.gz`, or `…-linux-arm64.tar.gz`, from the GitHub release, checksummed |
| Desktop entry, icon | fetched from the same git tag, not duplicated in the `PKGBUILD`, so they cannot drift from the `.deb`'s |
| Architecture | `x86_64` and `aarch64`, from 2.3.3, which is the release that carries both payloads. `makepkg` picks the `source_<arch>` array matching `CARCH`, so no arch ever downloads the other's tarball |

An `aarch64` Arch user gets their package from here rather than from a release asset, and that is the
better route: Arch publishes one container image and it is amd64-only, so CI cannot build a `.pkg.tar.zst`
for ARM (`PLATFORMS.md`, *Packaging, per platform*), while this recipe built by the user's own current
`makepkg` is Arch's own tooling on the architecture it is for.

There is no `pkgbase`, no split package, and nothing is compiled: the `PKGBUILD` has no `build()` and
no `check()`. The gate on the payload itself is [the engine protocol test](testing/cross-platform.md),
which is what this repository runs against an installed package before calling it a release.

## Once: publish it

Needs a [registered AUR account](https://aur.archlinux.org/) — which is what is currently unavailable — and
an SSH key added to it.

```sh
# 1. Clone the (initially empty) repository for the name you want.
git clone ssh://aur@aur.archlinux.org/ps7ise-bin.git
cd ps7ise-bin

# 2. Take the PKGBUILD from this project's main line. Not from the tag: a tag's copy still names the
#    release before it, because a release's own checksums cannot exist until CI has built that release and
#    the digests are read back off it (see "Every release: bump it" below).
git -C /path/to/PS7_ISE show main:packaging/arch/PKGBUILD > PKGBUILD

# 3. Generate the metadata the AUR reads. This is not optional and not hand-written: .SRCINFO is what
#    the web UI and the helpers parse, and a push whose .SRCINFO disagrees with its PKGBUILD is the one
#    thing the AUR rejects outright.
makepkg --printsrcinfo > .SRCINFO

# 4. Check it builds and installs before pushing, on your own machine:
makepkg -si                       # builds, installs, runs pacman's own integrity check

# 5. Push. The package appears on aur.archlinux.org within a few minutes.
git add PKGBUILD .SRCINFO
git commit -m "ps7ise-bin 2.3.3"
git push origin master
```

Two things the submission is checked against, both already satisfied:

- **The name must not shadow an official package.** `pacman -Ss '^ps7ise'` returns nothing today. If a
  `ps7ise` ever lands in `extra`, this one keeps the `-bin` suffix and says so in its comment.
- **Binaries are downloaded, never committed.** The AUR takes a recipe, not an artifact: the tarball is
  fetched from the GitHub release by URL and checksummed, which is what the `PKGBUILD` does. An archive
  pushed into the AUR git repo instead is the thing they do reject.

After it exists, anyone on Arch installs it with `yay -S ps7ise-bin` or `paru -S ps7ise-bin`, or:

```sh
git clone https://aur.archlinux.org/ps7ise-bin.git && makepkg -si --cdinto ps7ise-bin
```

## Every release: bump it

The `PKGBUILD` in this repository is the master copy, so the AUR's copy is updated from it. One version
and four sums change; nothing else does, because every source URL is built from `pkgver` and a tag's files
never change once it is cut. The two payloads need their own sums — the same file name holds different
bytes per architecture — while the desktop entry and icon keep the pair they already have unless those two
files changed in the tag.

The release publishes each asset's own digest, so this needs no downloads:

```sh
cd /path/to/PS7_ISE
v=2.3.3

# Each payload's own digest, straight off the release (works on the draft: its assets are final).
gh release view "v$v" --json assets \
  --jq '.assets[] | select(.name | endswith(".tar.gz")) | .name + "  " + .digest'

# The two brand files, when the tag touched them:
sha256sum packaging/ps7ise.desktop packaging/icons/ps7ise.png
```

Put the x86_64 tarball's sum in `sha256sums_x86_64`, the aarch64 one in `sha256sums_aarch64`, the other two
in `sha256sums`, and set `pkgver`. Then re-verify in an Arch container that downloads from the release the
way the AUR will. The sums are the release's own, so this needs no local payload - but it does need a
**published** release: a draft's assets are not publicly fetchable, so `makepkg`'s download 404s until the
release is out (the same reason a winget PR cannot open against a draft).

```sh
w=$(mktemp -d) && cp packaging/arch/PKGBUILD "$w/"
podman run --rm -v "$w:/pkg" docker.io/library/archlinux:latest bash -c '
  set -euo pipefail
  pacman -Sy --noconfirm --needed fakeroot debugedit icu vulkan-icd-loader > /dev/null
  useradd -m builder && chown -R builder /pkg
  su builder -c "cd /pkg && makepkg -f --noconfirm"     # downloads and verifies all three checksums
  pacman -U --noconfirm /pkg/ps7ise-bin-*.pkg.tar.zst   # installs, resolving its own dependencies
  ps7ise --help >/dev/null 2>&1; command -v ps7ise
'
```

Do not put an apostrophe inside that single-quoted block, not even in a comment: it closes the string, the
rest of the script runs on the host, and the failure looks like a missing `pacman`. This cost CI both v2.3.1
and v2.4.1 builds before it was written down here and in the workflow.

Measured on 2.3.1 this way: all three sources downloaded from the published release and `Validating source
files with sha256sums` reported Passed, `pacman -U` installed the package with `glibc`, `gcc-libs`, `icu` and
`vulkan-icd-loader` resolved from the Arch database, `/usr/bin/ps7ise` symlinked to `/opt/ps7ise/PS7_ISE`,
the engine protocol test passed all 76 checks against that folder, and `pacman -R ps7ise-bin` left nothing
behind. The gate needs PowerShell, which the Arch container has none of, so that part ran with a `pwsh`
bind-mounted from outside — see `docs/testing/cross-platform.md` for the gate itself.

The two-architecture form came in with 2.3.3. The `x86_64` half is what CI builds on every run from this
file, so it is exercised continuously; the `aarch64` arrays resolve to the release's `…-linux-arm64.tar.gz`
and that payload is the one the ARM leg builds and the gate has passed, but no Arch machine has run
`makepkg` on it yet. The first `yay -S ps7ise-bin` on an ARM box is that check, and the failure it would
have — a wrong digest, a `CARCH` that matches nothing — is loud rather than quiet.

Then commit the `PKGBUILD` here (so the tag and the file agree) and repeat steps 2–5 above in the AUR
clone. The sums are never `SKIP`, which the AUR does not accept and which would make the checksum
meaningless for the one class of file that needs it, a download.

## Why the AUR copy and this repository's CI build give the same package

CI builds the `.pkg.tar.zst` attached to a release in an Arch container too, from this same `PKGBUILD`,
with the version and the three files of *that build* rather than of the tag — and `--skipchecksums`,
because a file that has not been published yet cannot be checksummed against its own committed number.
The number CI prints in that step is the one to commit here. So the attached package and the AUR's are
the same recipe with the same contents; the only difference is which release's tarball each was fed.

## Checking whether registration has reopened

The state is **not machine-readable**, which was checked rather than assumed on 12 December 2026:

- `https://aur.archlinux.org/register` answers anything that does not run JavaScript with Anubis'
  proof-of-work challenge page, so `curl`, a CI job, or this project's tooling cannot read what is behind it.
  A real browser solves that in a few seconds and shows the page; a script never sees the answer.
- The site's own links are no help: the live front page still carries a `Register` link today, while
  sign-ups are closed. A link in the navigation says nothing about the toggle.
- The RPC endpoint answers a plain request (no challenge) and serves package records; it has no site-state
  field to ask.

So the check is a person opening <https://aur.archlinux.org/register> in a browser: a registration form means
it is open again. The announcement will land on
[`aur-general`](https://lists.archlinux.org/archives/list/aur-general@lists.archlinux.org/) — the last one did
— and the work that has to finish before it can is public in
[aurweb's open work items](https://gitlab.archlinux.org/archlinux/aurweb/-/work_items?sort=created_date&state=opened&first_page_size=20).
Worth an occasional look, not a schedule: the closure has already run six months.

**What Arch users do in the meantime** — none of it needs an AUR account:

| Route | Works today |
| --- | --- |
| `ps7ise-bin-<version>-1-x86_64.pkg.tar.zst` on the release | `sudo pacman -U` it. Built by CI from this same `PKGBUILD`, and named the way `makepkg` names things |
| `packaging/arch/PKGBUILD` from this repository | `makepkg -si` on any Arch, `x86_64` or `aarch64`. This is the only route for Arch on ARM regardless of the AUR |
| An OBS project, once it exists | OBS has Arch build roots, so a hosted repository is possible without the AUR at all (`docs/packaging-channels.md`) |

The AUR adds one thing those do not: `yay`/`paru` resolution, which is how most Arch users install anything
that is not in the official repositories. That is why this document stays rather than being deleted.

An in-closure workaround is circulating on `aur-general` — upstream authors asking someone with an existing
account to upload their package and hand it over later, since established accounts can still create packages.
It is available for `ps7ise-bin` too, and it has a real cost: the package would start under a stranger's
name, and handover now goes through AUR's reviewed *adoption request* queue. Not worth taking for a package
whose only blocker is a six-month closure that ends whenever it ends.

## Open questions for the AUR round

- **Maintainer metadata.** The `PKGBUILD` names `haplopeart` as maintainer; the AUR wants the AUR
  username in the `# Maintainer:` line, which is the one edit to make on the way out.
- **`ps7ise` vs `ps7ise-bin`.** `-bin` is the policy-correct name today. If a source-building package
  ever appears, `-bin` is also the name that can coexist with it.
- **A `.SRCINFO` committed here.** Not needed for CI (it generates what it needs) but convenient for a
  reader, and it goes stale silently, so it is not committed. The AUR's copy is generated at push time.
- **`makepkg` on `aarch64`.** The recipe declares both architectures and the aarch64 sums are the release's
  own, but no Arch machine of that architecture has built it — CI cannot, because Arch publishes one
  container image and it is amd64-only (`PLATFORMS.md`). The first `yay -S ps7ise-bin` on an ARM box is that
  measurement, and a wrong digest there is a loud failure, not a broken install.
