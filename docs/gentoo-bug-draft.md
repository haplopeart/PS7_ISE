# Gentoo Bugzilla draft: getting `app-editors/ps7ise-bin` into ::gentoo

The route is the Proxy Maintainers project
([User Guide](https://wiki.gentoo.org/wiki/Project:Proxy_Maintainers/User_Guide)): a new package
request bug on bugs.gentoo.org is assigned to `maintainer-wanted@gentoo.org`, a developer picks
it up, and **the author can be the proxied maintainer** - the Developer Guide says plainly that
if you want to maintain a newly submitted package yourself, nobody stops you. The developer
reviews and merges; the author carries version bumps and bug reports. That is the standing
obligation to accept before filing.

## Before filing (done)

The wiki requires the email in metadata.xml to "correspond to a registered Gentoo Bugzilla"
account, because it is how package bugs get assigned to the maintainer. The account is registered
and metadata.xml now lists haplopeart@gmail.com in both this repository and the published
overlay, pushed before the bug is filed, so the address a developer reads is the one Bugzilla
knows.

## Filing status: blocked until 24h after account creation

The form was filled and submitted on 30 December 2026 and Bugzilla refused it: new accounts may
not post URLs in bug comments for 24 hours after registration (anti-spam). Nothing is wrong with
the form and there is nothing to fix - re-file after the cooldown with the text below, which is
verified against the ebuild in the overlay. The URLs stay in the text; do not file a URL-less
version to dodge the filter.

## The bug

File at https://bugs.gentoo.org (product **Gentoo Linux**; new-package bugs filed through this
flow land with maintainer-wanted and the proxy-maint team). Registration, if the account does
not exist yet: https://bugs.gentoo.org/createaccount.cgi - use an email that can receive mail,
because the address that ends up in `metadata.xml` has to match this account. Summary, then description:

    app-editors/ps7ise-bin: new package, PowerShell 7 console and script editor

    PS7 ISE is a PowerShell 7 console and script editor in one window: the console pane runs
    Microsoft.PowerShell.SDK in a process of its own, the editor is Rust/iced drawing through
    wgpu over Wayland. Upstream: https://github.com/haplopeart/PS7_ISE, MIT.

    The ebuild installs the upstream release payload - a self-contained .NET application plus
    the Rust front end - so nothing is compiled and no .NET or PowerShell install is needed.
    It is a prebuilt-binary package in the same shape as app-shells/pwsh-bin and
    app-editors/vscode, both in the main tree. A source build is not offered because the
    engine needs cargo plus a NuGet restore of Microsoft.PowerShell.SDK, which no
    distribution mirrors; Microsoft itself ships binaries for pwsh for the same reason.

    - Overlay (public, installable today):
      https://github.com/haplopeart/ps7ise-overlay
      eselect repository add ps7ise git https://github.com/haplopeart/ps7ise-overlay
    - Architectures: KEYWORDS="-* ~amd64 ~arm64", one tarball per arch
    - Runtime atoms, all verified in the current tree: sys-libs/glibc, dev-libs/icu,
      media-libs/vulkan-loader, sys-apps/xdg-desktop-portal, gnome-extra/zenity,
      media-libs/mesa
    - Layout: /opt/ps7ise payload, /usr/bin/ps7ise relative symlink, desktop entry and icon
      under the standard names - the same layout the .deb and .rpm install
    - RESTRICT="mirror strip", QA_PREBUILT="opt/ps7ise/*"

    Verified in a gentoo/stage3 container (amd64, 30 December 2026):
    - ebuild manifest: the shipped Manifest's digests match the real release tarballs
    - ebuild unpack / ebuild install: exit 0, installed tree correct
    - engine-protocol-test.ps1 against the installed payload: all 76 checks pass
    - One expected QA notice: libcoreclrtraceptprovider.so wants liblttng-ust.so.0, the
      optional .NET tracing provider; the .deb and .rpm carry the same file and the app
      runs without it

    Not verified: pkgcheck/repoman and a full dependency emerge (no full Gentoo box);
    the ebuild follows pwsh-bin's SRC_URI/REQUIRED_USE gating and vscode's payload handling.

    The author will maintain the package as a proxied maintainer: version bumps each release
    (the ebuild is ${PV}-driven), bug reports answered, old versions cleaned up.

## After filing

- CC `proxy-maint@gentoo.org` (or join `#gentoo-proxy-maint` on their IRC/webchat) and link the
  bug; a developer will CC themselves and guide the review.
- Expect review requests: repoman/pkgcheck clean, GLEP 76 sign-off on commits, and possibly
  fixes to QA points. The container evidence above answers the "does it work" class; the review
  is about tree hygiene.
- The merge happens via a PR to https://github.com/gentoo/gentoo or `git send-email` to
  proxy-maint@gentoo.org - the maintainers walk you through it.