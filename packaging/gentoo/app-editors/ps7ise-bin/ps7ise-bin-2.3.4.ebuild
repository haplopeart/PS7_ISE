EAPI=8

inherit desktop optfeature xdg

DESCRIPTION="PowerShell 7 console and script editor in one window"
HOMEPAGE="https://github.com/haplopeart/PS7_ISE"

# One tarball per architecture, gated on the arch USE flags the way app-shells/pwsh-bin gates its own GitHub
# payload, so `emerge --fetchonly` on amd64 does not pull 52 MB it cannot use. The release spells the
# architecture the way Rust does (x64, arm64) rather than the way Portage does, which is why MY_P is written
# out per arch instead of built from ${ARCH}. KEYWORDS below leaves no third architecture in reach.
case ${ARCH} in
	amd64) MY_P="PS7ISE-${PV}-linux-x64" ;;
	arm64) MY_P="PS7ISE-${PV}-linux-arm64" ;;
esac

BASE_URI="https://github.com/haplopeart/PS7_ISE/releases/download/"
SRC_URI="
	${BASE_URI}v${PV}/${MY_P}.tar.gz
	https://github.com/haplopeart/PS7_ISE/raw/v${PV}/packaging/ps7ise.desktop -> ${P}.desktop
	https://github.com/haplopeart/PS7_ISE/raw/v${PV}/packaging/icons/ps7ise.png -> ${P}.png
"
S="${WORKDIR}/${MY_P}"

LICENSE="MIT"
SLOT="0"
# -* first: a payload exists for two architectures, and a third would resolve an empty SRC_URI rather than
# say so. ~ on both because this has never been installed by anyone on either, which is what ~ means.
KEYWORDS="-* ~amd64 ~arm64"
# The payload is linked against glibc on the machine that published it; musl is not a target.
REQUIRED_USE="elibc_glibc"
# mirror: nothing to mirror that is not on GitHub already. strip: an apphost and libcoreclr were linked by a
# toolchain that does not live on this machine, and rewriting them is how you get an install that will not
# start - the same reason the .rpm sets __strip to /bin/true and the AUR recipe sets options=('!strip').
RESTRICT="mirror strip"

# Three hard dependencies, and they are the three the .deb and .rpm state out loud rather than trusting a
# generator to notice:
#
#   * glibc carries the floor of the machine that built the payload (Ubuntu 24.04, measured). Nothing can
#     widen it from an ebuild; only building on an older base image could (README.md, "Releases").
#   * ICU: no ELF in the payload references it, because .NET looks for it by name at run time, and without
#     it the engine aborts at startup with "Couldn't find a valid ICU package" (measured on ubuntu:24.04).
#   * vulkan-loader: what wgpu dlopen()s for a device, hardware or software.
#
# Not here, deliberately: lttng-ust. app-shells/pwsh-bin depends on it, and our payload does carry
# libcoreclrtraceptprovider.so, but the probe is a dlopen - the .rpm filters the SONAME out of its
# requirements and the engine then passed every check in a Fedora container that has no lttng at all.
#
# Also not here: xdg-desktop-portal (File > Open), zenity (the confirm-and-warn boxes, for which there is no
# portal interface) and a Vulkan *driver*. The .deb and .rpm carry those as Recommends; Gentoo's equivalent
# is optfeature in pkg_postinst below, which is what app-editors/vscode does for the same kind of thing.
RDEPEND="
	>=sys-libs/glibc-2.39
	dev-libs/icu
	media-libs/vulkan-loader
"

# Every ELF here came from someone else's toolchain, which is exactly what this QA variable is for. Without
# it, merge-time QA fails on the .NET runtime's own libraries. Tighter than the "*" app-editors/vscode uses:
# only the payload's folder holds prebuilt binaries.
QA_PREBUILT="opt/ps7ise/*"

src_install() {
	insinto /opt/ps7ise
	doins -r "${S}"/.

	# The tarball comes off a Linux build runner with its bits, and these are the three that have to be
	# runnable: the front end, the engine it starts, and the helper that installs a job host. insinto/doins
	# would otherwise hand the whole folder 0644.
	fperms 0755 \
		/opt/ps7ise/PS7_ISE \
		/opt/ps7ise/PowerShellEngineHost \
		/opt/ps7ise/enable-jobs.sh

	# A symlink rather than a shell wrapper: /proc/self/exe resolves to the real binary, so the front end
	# still finds the engine beside it, and there is no shell in front of the application to swallow a
	# signal. Same reasoning as the AUR recipe's ln -s; -r because a relative link survives PREFIX.
	dosym -r /opt/ps7ise/PS7_ISE usr/bin/ps7ise

	# The desktop entry's Icon= and the icon theme both look up the name `ps7ise`, while the distfiles are
	# named for ${P} so a new release cannot silently reuse a stale download. newmenu and newicon are where
	# one name becomes the other, and they are also what puts the entry in the right directory and validate
	# the file's shape on the way in.
	newmenu "${WORKDIR}/${P}.desktop" ps7ise.desktop
	newicon -s 256 "${WORKDIR}/${P}.png" ps7ise.png
}

pkg_postinst() {
	xdg_pkg_postinst
	optfeature "File > Open and Save As dialogs" sys-apps/xdg-desktop-portal
	optfeature "the confirm and warn dialogs (no portal interface exists for them)" gnome-extra/zenity
	optfeature "a Vulkan driver: mesa's RADV / ANV / lavapipe, chosen by VIDEO_CARDS, or nvidia-drivers" "media-libs/mesa[vulkan]"

	elog "PS7 ISE needs a Wayland session to open a window; there is no X11 fallback."
	elog "Start-Job and the background-job cmdlets need one extra step: run /opt/ps7ise/enable-jobs.sh once,"
	elog "with a PowerShell 7 installed under Microsoft's licence present. Everything else works without it."
}
