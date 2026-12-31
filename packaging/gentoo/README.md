# The Gentoo overlay

This folder **is** a Portage overlay: `profiles/repo_name` names it `ps7ise`, `metadata/layout.conf` says it
masters off `gentoo`, and `app-editors/ps7ise-bin/` carries the ebuild over the release payload - the same
shape as the AUR's `ps7ise-bin`, for the same reason: nothing here compiles, because the payload is a .NET
application published self-contained plus a Rust front end, and `Microsoft.PowerShell.SDK` is not in any
source tree.

Publishing a prebuilt binary is not by itself what keeps this out of the main tree: `app-shells/pwsh-bin`
installs Microsoft's own GitHub payload and `app-editors/vscode` installs Chromium's, both in the main tree
today. What the main tree asks for that this project cannot give is a maintainer to adopt it. Source
buildability is the next question a reviewer asks, and the answer is the one `app-shells/pwsh-bin` gives: the
engine needs cargo plus a NuGet restore of `Microsoft.PowerShell.SDK`, which no distribution mirrors, so
Microsoft ships binaries for it and this package ships the same payload (`docs/packaging-channels.md`). An
overlay is the honest route, it is ours to publish, and
this ebuild copies those two: the `amd64? ( … ) arm64? ( … )` `SRC_URI` and `REQUIRED_USE` from `pwsh-bin`,
the `optfeature` / `newicon` / `QA_PREBUILT` handling of an unpacked vendor payload from `vscode`.

## Use it as it stands (no new repository)

```sh
sudo mkdir -p /var/db/repos/ps7ise
git clone --depth 1 https://github.com/haplopeart/PS7_ISE /tmp/ps7ise
sudo cp -a /tmp/ps7ise/packaging/gentoo/. /var/db/repos/ps7ise/

sudo mkdir -p /etc/portage/repos.conf
printf '[ps7ise]\nlocation = /var/db/repos/ps7ise\n' | sudo tee /etc/portage/repos.conf/ps7ise.conf

emerge -av app-editors/ps7ise-bin
```

This folder ships a `Manifest` beside the ebuilds, and it has to: Portage treats a missing one as a fetch
failure, not a warning - `ebuild ... fetch` on an overlay without one exits 1 with `Manifest not found`
(proven in a `gentoo/stage3` container, 30 December 2026). If a copy ever drops it, regenerate with
`ebuild /var/db/repos/ps7ise/app-editors/ps7ise-bin/ps7ise-bin-<version>.ebuild manifest`.

## Publish it as its own overlay

`eselect repository add ps7ise git <url>` clones a repository and expects `profiles/repo_name` **at its
root**, which this folder has and the product repository does not. The overlay repository therefore exists:
**https://github.com/haplopeart/ps7ise-overlay**, seeded 30 December 2026 with a plain copy of this folder
(commit `4e349d6`). This folder stays the single source of truth; each release, copy it over the top and push:

```sh
git clone https://github.com/haplopeart/ps7ise-overlay && cd ps7ise-overlay
rm -rf app-editors metadata profiles README.md
cp -r <PS7_ISE>/packaging/gentoo/* .
git add -A && git commit -m "ps7ise-bin <version>" && git push
```

Then:

```sh
eselect repository enable ps7ise                       # after `eselect repository add ps7ise git <url>`
emerge -av app-editors/ps7ise-bin
```

## Per release

Rename the ebuild to the new version and regenerate the Manifest. `SRC_URI` is built out of `${PV}`, and the
two brand files are fetched from the tag and renamed to `${P}.desktop` / `${P}.png` on the way into the
distfiles - which is why they cannot silently carry over a previous release's copy while pointing at the new
payload.

```sh
cd /var/db/repos/ps7ise/app-editors/ps7ise-bin
cp ps7ise-bin-<old>.ebuild ps7ise-bin-<new>.ebuild     # nothing inside needs editing: ${PV} does the work
ebuild ps7ise-bin-<new>.ebuild manifest
rm ps7ise-bin-<old>.ebuild                             # or keep it, and Portage offers both
```

## What this ebuild does, and where the files land

`/opt/ps7ise` holds the payload, `/usr/bin/ps7ise` is a symlink to `/opt/ps7ise/PS7_ISE` (as in the AUR
recipe: `/proc/self/exe` then resolves to the real binary and no shell sits in front of the application to
swallow a signal), and the desktop entry and icon install under the name `ps7ise`, which is what the entry's
`Icon=` looks up. That is the same layout the `.deb` and `.rpm` use, so the engine is where the front end
expects it and the test that proves it works is the same one:

```sh
pwsh engine-protocol-test.ps1 -dist /opt/ps7ise
```

The gate needs a PowerShell to drive it and Gentoo gives you none by default; any `pwsh` will do, including
one bind-mounted from another machine or container - the same note `docs/aur.md` makes for the Arch check.

## Verified how, and how not

Checked from here: the ebuild is valid shell (`bash -n`), the architecture mapping resolves to the payload
names the release actually publishes for both `amd64` and `arm64`, `metadata.xml` is well-formed, and every
atom was looked up in the current tree - including `media-libs/mesa`, whose flag for building a Vulkan driver
is `vulkan` (`vulkan-drivers` is not a flag; the driver itself is selected by `VIDEO_CARDS`).
Checked in a `gentoo/stage3` container (30 December 2026, amd64): `ebuild manifest` fetched the real
release tarballs and the digests in the `Manifest` beside the ebuilds match them; `unpack` and `install`
exited 0 and produced `/opt/ps7ise` with the payload, `/usr/bin/ps7ise` a relative symlink into it, the
desktop entry under `/usr/share/applications/` and the icon under `/usr/share/icons/hicolor/256x256/apps/`;
and `engine-protocol-test.ps1`, driven against the installed payload, passed **all 76 checks** - the count
moves with the data the engine returns; the gate is that every check passes. Two things a reviewer should
know up front: `QA_PREBUILT="opt/ps7ise/*"` is set for the prebuilt-ELF complaint, and the install prints
one QA notice - `libcoreclrtraceptprovider.so: liblttng-ust.so.0` unresolved - the optional .NET tracing
provider, which the `.deb` and `.rpm` carry too and the app runs without. Still **not** checked: `pkgcheck`
or `repoman`, and a full dependency `emerge` - the container proved the recipe, the layout and the engine,
not the dependency graph. The atoms used (`sys-libs/glibc`, `dev-libs/icu`, `media-libs/vulkan-loader`,
`sys-apps/xdg-desktop-portal`, `gnome-extra/zenity`, `media-libs/mesa`) are the ones in the tree today.
