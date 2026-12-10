# Getting PS7 ISE into the Arch User Repository

Everything the AUR needs is in this repository already: `packaging/arch/PKGBUILD` builds
`ps7ise-bin`, and it has been built and installed with real `makepkg` and `pacman` in an Arch
container. The one thing that cannot be done from here is the push, which needs **your** AUR account
and SSH key. Two commands of yours and it is published.

## What is being submitted

| | |
| --- | --- |
| Package name | `ps7ise-bin` — AUR policy names a package that ships prebuilt binaries rather than compiling them `*-bin` |
| Installs to | `/opt/ps7ise`, with `/usr/bin/ps7ise` symlinked to it — the same layout the `.deb` uses |
| Payload | `PS7ISE-<version>-linux-x64.tar.gz` from the GitHub release, checksummed |
| Desktop entry, icon | fetched from the same git tag, not duplicated in the `PKGBUILD`, so they cannot drift from the `.deb`'s |
| Architecture | `x86_64` only, because that is the only Linux payload that exists. An `aarch64` build is a build question, not a packaging one |

There is no `pkgbase`, no split package, and nothing is compiled: the `PKGBUILD` has no `build()` and
no `check()`. The gate on the payload itself is [the engine protocol test](testing/cross-platform.md),
which is what this repository runs against an installed package before calling it a release.

## Once: publish it

Needs a [registered AUR account](https://aur.archlinux.org/) — the registration is free and takes an
email confirmation — and an SSH key added to it.

```sh
# 1. Clone the (initially empty) repository for the name you want.
git clone ssh://aur@aur.archlinux.org/ps7ise-bin.git
cd ps7ise-bin

# 2. Take the PKGBUILD from this project, at the release you are publishing.
git -C /path/to/PS7_ISE show v2.3.2:packaging/arch/PKGBUILD > PKGBUILD

# 3. Generate the metadata the AUR reads. This is not optional and not hand-written: .SRCINFO is what
#    the web UI and the helpers parse, and a push whose .SRCINFO disagrees with its PKGBUILD is the one
#    thing the AUR rejects outright.
makepkg --printsrcinfo > .SRCINFO

# 4. Check it builds and installs before pushing, on your own machine:
makepkg -si                       # builds, installs, runs pacman's own integrity check

# 5. Push. The package appears on aur.archlinux.org within a few minutes.
git add PKGBUILD .SRCINFO
git commit -m "ps7ise-bin 2.3.2"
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

The `PKGBUILD` in this repository is the master copy, so the AUR's copy is updated from it. Three
numbers change; nothing else does, because the source URLs are built from `pkgver` and the tag's files
never change once it is cut.

```sh
cd /path/to/PS7_ISE
v=2.3.1

# The tarball's checksum is printed by the build - look for "tarball sha256:" - or computed from a
# download of the release.
curl -sSLO "https://github.com/haplopeart/PS7_ISE/releases/download/v$v/PS7ISE-$v-linux-x64.tar.gz"
sha256sum "PS7ISE-$v-linux-x64.tar.gz" packaging/ps7ise.desktop packaging/icons/ps7ise.png
```

Put those three sums, in that order, into `packaging/arch/PKGBUILD`'s `sha256sums` and set its
`pkgver`, then re-verify in an Arch container that downloads from the release the way the AUR will. The
sums are the release's own, so this needs no local payload:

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

Then commit the `PKGBUILD` here (so the tag and the file agree) and repeat steps 2–5 above in the AUR
clone. The sums are never `SKIP`, which the AUR does not accept and which would make the checksum
meaningless for the one class of file that needs it, a download.

## Why the AUR copy and this repository's CI build give the same package

CI builds the `.pkg.tar.zst` attached to a release in an Arch container too, from this same `PKGBUILD`,
with the version and the three files of *that build* rather than of the tag — and `--skipchecksums`,
because a file that has not been published yet cannot be checksummed against its own committed number.
The number CI prints in that step is the one to commit here. So the attached package and the AUR's are
the same recipe with the same contents; the only difference is which release's tarball each was fed.

## Open questions for the AUR round

- **Maintainer metadata.** The `PKGBUILD` names `haplopeart` as maintainer; the AUR wants the AUR
  username in the `# Maintainer:` line, which is the one edit to make on the way out.
- **`ps7ise` vs `ps7ise-bin`.** `-bin` is the policy-correct name today. If a source-building package
  ever appears, `-bin` is also the name that can coexist with it.
- **A `.SRCINFO` committed here.** Not needed for CI (it generates what it needs) but convenient for a
  reader, and it goes stale silently, so it is not committed. The AUR's copy is generated at push time.
- **`aarch64`.** CI now builds an `aarch64` payload on an ARM runner, so the tarball is the only thing that
  was missing — but the recipe cannot simply add the arch: one tarball name holds different bytes per
  architecture, so the payload line has to move into `source_x86_64` / `source_aarch64` with
  `sha256sums_x86_64` / `sha256sums_aarch64`, keeping the desktop entry and icon in the shared arrays. It
  waits for a release that actually carries `PS7ISE-<version>-linux-arm64.tar.gz`, because a second arch
  whose source 404s is worse than one arch that works. Tracked with the Windows ARM64 half of
  [the backlog](backlog.md).
