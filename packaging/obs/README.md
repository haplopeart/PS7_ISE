# The OBS and COPR package

`ps7ise.spec` builds the **published release tarball** into an rpm. That is what makes it different from
`packaging/rpm/ps7ise.spec`, which is the template `build.ps1 -Package` fills in and hands to
`rpmbuild -bb` over the folder it just published: the release's `.rpm` comes from that one, and the OBS and
COPR repos come from this one. Both install the same files in the same places, and both carry the two
measured dependency lessons (the LTTng filter, the ICU requirement), so they are the same package made by
two routes.

Building from an upstream binary is a normal OBS mode ([Publishing Upstream Binaries](https://openbuildservice.org/help/manuals/obs-user-guide/cha-obs-best-practices-upstream)),
and it is the only mode available here: the engine is `Microsoft.PowerShell.SDK`, which is in no
distribution's source tree, so a build-from-source package would fail for the same reason this project
cannot go into Debian or Fedora proper (`docs/packaging-channels.md`). COPR accepts a binary
redistribution; the Fedora archives do not.

## What goes in the OBS package

Five files, four of them taken from the tag the release was cut at:

| Name | Where it comes from |
| --- | --- |
| `ps7ise.spec` | this folder |
| `PS7ISE-<version>-linux-x64.tar.gz` | the release's assets |
| `PS7ISE-<version>-linux-arm64.tar.gz` | the release's assets |
| `ps7ise.desktop`, `ps7ise.png` | `git show v<version>:packaging/ps7ise.desktop` and `…/icons/ps7ise.png` |

Both tarballs go in and each build root uses the one matching its architecture (`%ifarch`), so one package
builds `x86_64` and `aarch64` — including, on OBS, an `aarch64` `.pkg.tar.zst` for Arch if the project
enables its Arch root, which CI cannot produce (Arch's only container image is amd64-only, `PLATFORMS.md`).

## Once, to open the repository

```sh
v=2.3.3                                    # the release to package
# 1. An OBS account, then your home project's command-line config.
osc co home:HAPLOPEART:ps7ise          # create it in the web UI first
cd home:HAPLOPEART:ps7ise/ps7ise

# 2. The spec and the tag's brand files.
cp /path/to/PS7_ISE/packaging/obs/ps7ise.spec .
git -C /path/to/PS7_ISE show "v$v:packaging/ps7ise.desktop" > ps7ise.desktop
git -C /path/to/PS7_ISE show "v$v:packaging/icons/ps7ise.png" > ps7ise.png
osc add ps7ise.spec ps7ise.desktop ps7ise.png

# 3. Both payloads, from the published release.
gh release download "v$v" --pattern '*linux-*.tar.gz' --repo haplopeart/PS7_ISE
osc add "PS7ISE-$v-linux-x64.tar.gz" "PS7ISE-$v-linux-arm64.tar.gz"

# 4. Build locally for both architectures before committing, then commit and publish the repos.
osc build x86_64 && osc build aarch64
osc ci -m "ps7ise $v"
```

`osc build` needs the target's container (`build --vm-type=podman`), and the repositories to publish are
enabled per distribution in the project's web UI - Debian, Ubuntu, Fedora, openSUSE, Arch, each for
`x86_64` and `aarch64`. `osc repository add` works too. Then a user adds one repo line and
`apt install ps7ise` / `dnf install ps7ise` from then on, which is the whole point of doing this.

## COPR, in four commands

COPR is the Fedora-only half of what OBS does, and it needs less from a person: a Fedora Account (FAS), a
token, `copr-cli`. It is worth doing first because the spec above is already built and `dnf`-installed here.

```bash
# once: the token is at https://copr.fedorainfracloud.org/api/ and goes in this file
dnf install copr-cli && $EDITOR ~/.config/copr

copr-cli create ps7ise \
  --chroot fedora-45-x86_64 --chroot fedora-45-aarch64 \
  --chroot fedora-44-x86_64 --chroot fedora-44-aarch64 \
  --chroot fedora-43-x86_64 --chroot fedora-43-aarch64 \
  --description "PS7 ISE - PowerShell 7 script editor and console" --enable-net on

# per release: no clone, no upload. The spec URL is the whole submission.
copr-cli build ps7ise \
  https://raw.githubusercontent.com/haplopeart/PS7_ISE/v<version>/packaging/obs/ps7ise.spec
```

Those chroot names are what `copr-cli` 2.9 lists (`copr-cli list-chroots`, filtered to Fedora), and the
payload's own floor is satisfied by all of them: the binary needs glibc >= 2.39 (built on ubuntu-24.04) and
Fedora 43 ships well past it. A user then does `dnf copr enable haplopeart/ps7ise && dnf install ps7ise`.

Three things about COPR that differ from OBS, so the first build is not a surprise:

- **It cannot be handed source files next to a spec.** `copr build`'s own help says its arguments are
  "filenames or URLs for SRPMs or SPEC files" - nothing else. So the spec carries a second identity: under
  COPR (keyed on the `copr_projectname` macro, which COPR's docs recommend for exactly this) its five Sources
  are https URLs pointing at the release and the tag, and COPR downloads them because it sets
  `disable_source_fetch` to 0. Under OBS they stay plain filenames, which is what a project holds. Both
  branches were parsed with rpm 6.1 `rpmspec -P` (with and without that macro defined), and all five URLs
  answer for `v2.3.3`.
- **rpm fetches every Source it is given and unpacks only its own**, so one COPR build pulls both tarballs
  (~100 MB) into an SRPM even though it installs one architecture. That traffic goes through GitHub's
  release-asset counter, so a COPR rebuild inflates the download numbers by roughly that per chroot. Building
  a local SRPM once and uploading it avoids the counter at the cost of a ~100 MB upload per release.
- **COPR is not an archive.** It keeps the build with the greatest `EPOCH:NAME-VERSION-RELEASE` per RPM name
  and prunes the rest after 14 days (5 builds on the Pulp backend), so an old version disappears from a
  user's `dnf` history unless the project is re-submitted for it. OBS keeps what you put in it.

Not verified from here: the submission itself, which needs the FAS account. One project and one chroot is
enough to prove the whole thing - the SRPM step's source download, and `%setup -T -b 0` finding a URL Source
under its basename (rpm's rule, relied on rather than tested here), are the two parts a container cannot
reach.

## Per release

`Version:` and the two tarballs. Nothing else changes: the brand files come from the tag, and the Source
names are built out of `%{version}`.

## Verified how

In a Fedora 45 container (rpm 6.1.0), against the release's own assets downloaded from `v2.3.3`:

| Checked | Result |
| --- | --- |
| `rpmbuild -bb` over `PS7ISE-2.3.3-linux-x64.tar.gz` | `ps7ise-2.3.3-1.fc45.x86_64.rpm` |
| `rpm -qpR` | `(icu or icu-libs)`, `glibc >= 2.39`, `/bin/sh`, the payload's own `libmscordaccore.so` — and **no** `liblttng-ust` line, so the filter works |
| `rpm -qp --scripts` | empty: no pre, post, preun or postun |
| `dnf install` of the result | resolved, nothing unresolvable in the log |
| installed payload | 257 files in `/opt/ps7ise`, 309 entries in `rpm -ql` |
| `desktop-file-validate` | clean, one hint (`Categories=` would like a second entry) |
| `ldd /opt/ps7ise/PS7_ISE` | nothing "not found"; running it reaches winit and stops at `neither WAYLAND_DISPLAY nor … is set`, which is a headless container saying the package itself is complete |
| `engine-protocol-test.ps1 -dist /opt/ps7ise` | **PASSED all 76 checks** |
| `dnf remove` | `/opt/ps7ise`, `/usr/bin/ps7ise` and the desktop entry all gone |
| the same spec with `--target aarch64` | `ps7ise-2.3.3-1.fc45.aarch64.rpm`, 305 payload files, `file` reports `ELF 64-bit … ARM aarch64` for both `PS7_ISE` and `PowerShellEngineHost` — which is how the `-b 1` Source selection is proven rather than assumed |

What that does **not** cover: running the `aarch64` payload (no ARM Fedora here — OBS's own ARM roots build
and run it, and `%ifarch` picking the Source is the only difference, now verified by the ELF headers above),
and openSUSE's and Debian's package names, which `osc build` in an openSUSE root and `debbuild` are the check
for. The weak dependencies are named for Fedora (`vulkan-loader`, `mesa-vulkan-drivers`); an unresolvable
`Recommends:` is skipped rather than fatal, which is what makes one list safe across the three families.

## Three things rpm 6.1 measured here, all three written into the spec

**A prep section that unpacks nothing is not an empty one.** rpm extracts Sources itself and then cds into
`<name>-<version>` - and this archive unpacks to `PS7ISE-<version>-linux-<rid>`, so the build dies with
`cd: ps7ise-2.3.3: No such file or directory` before any of the recipe runs. Doing it with a plain `tar -xf`
leaves rpm's own preamble in charge of the directory and it fails the same way, measured.

**`-n` names the directory, not the archive.** `%setup -q -n PS7ISE-<version>-linux-arm64` therefore unpacks
whatever rpm picks on its own - the *first* tarball in the Source list - and cds into the directory you named,
so the `aarch64` build unpacked the `x86_64` payload and died in its own `cd`. Naming the Source is `-b` (or
`-a`), and only `-b` works here: `-a` unpacks *after* the `cd`, so with `-T` suppressing the default unpack
there is nothing to cd into yet. `%setup -q -T -b 0 -n PS7ISE-%{version}-linux-x64` is the form that passes on
both targets; all three spellings were run as a probe against the real Source list, and the failure above is
what the other two do. The shell is then left *inside* the payload for the install section, which is where the
`cp -a .` comes from.

**rpm expands macros inside `#` comments.** A comment that says `%prep`, `%setup` or `%{_arch}` is not
prose, it is code: rpm expands it into the scriptlet and the build dies somewhere far from the comment - here
with `cd ,`. The warnings say so (`Macro expanded in comment on line N`), and `%%` is the escape. Every
comment in this file that means the section by name writes `%%prep`; new comments should too.

## Not done from here

The `_service` option - OBS's `download` service can pull the two tarballs at build time so the package
holds no binaries - is a real option, and untested against OBS. It would remove the per-release upload, at
the cost of trusting a service to fetch what the checksummed spec says it fetched.
