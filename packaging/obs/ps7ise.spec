# PS7 ISE for build.opensuse.org and Fedora COPR: the .rpm over a *published* release.
#
# This is not packaging/rpm/ps7ise.spec. That one is the template build.ps1 fills in and hands to
# `rpmbuild -bb` over the folder it just published, which is how the release's own .rpm is made. This
# one takes the release tarball as its Source, because an OBS or COPR worker does not run build.ps1: it
# takes a spec plus the files the spec names and builds a package from those, on every distribution and
# architecture the project enables. Building from an upstream binary tarball is a documented OBS mode
# (https://openbuildservice.org/help/manuals/obs-user-guide/cha-obs-best-practices-upstream).
#
# Both specs put the same files in the same places - /opt/ps7ise, the ps7ise command on PATH, one desktop
# entry, one icon - and both carry the same two measured lessons: the LTTng filter and the ICU dependency.
# Change
# one file, change the other, or the release .rpm and the repo .rpm stop being the same package.
#
# Redistributing a published binary is fine on OBS and COPR and is not fine in Fedora's own archives,
# which want a build from source. That is the same wall that keeps this project out of Debian and Fedora
# proper: the engine is Microsoft.PowerShell.SDK, and it is not in any of them (docs/packaging-channels.md).
#
# No %%pre/%%post/%%preun, for the reason the .deb gives for having no maintainer scripts at all: nothing has
# to happen at install time, and a script that touches accounts, groups, systemd units or SELinux policy is
# how a third-party package acquires a reputation for helping itself to the machine.

%global debug_package %{nil}
# The payload was published and linked elsewhere. rpmbuild's strip and check-rpaths would rewrite .NET
# apphosts and libcoreclr they do not own, which is a way to get a package that installs and will not start.
%global __strip /bin/true
%global __os_install_post %{nil}

# liblttng-ust.so.0: the runtime reaches for LTTng's tracepoint probes when they are present and runs
# without them when they are not - a dlopen, not a link - but the ELF still names the SONAME the build
# machine's lttng-ust had. Fedora's has a different one, so left in, the requirement makes this package
# uninstallable there. dotnet's own RPM packaging filters the same dependency for the same reason.
%global __requires_exclude ^liblttng-ust

# The release payload exists for two architectures, so a build root for anything else is skipped rather than
# failing on a Source that does not exist. OBS honours ExclusiveArch; so does rpmbuild on its own.
ExclusiveArch: x86_64 aarch64
# The payload's file name spells the architecture the way Rust does - x64, arm64 - not the way rpm does, so
# neither the Source name nor the unpacked directory can be built out of the build root's architecture. Both
# tarballs go into the OBS package and each build root unpacks the one matching it, in its prep section: the same
# as packaging/arch/PKGBUILD's source_x86_64 / source_aarch64.

Name:           ps7ise
# Bumped per release, together with the release's tarballs being added to the package. `osc` keeps the
# history; docs/packaging-channels.md is the checklist.
Version:        2.3.5
Release:        1%{?dist}
Summary:        PowerShell 7 integrated scripting environment
License:        MIT
URL:            https://github.com/haplopeart/PS7_ISE
# The three files that name the package, from the tag rather than duplicated in here, so an installed
# desktop entry cannot disagree with the .deb's. Upload the copies from the tag this version was cut at.
#
# Two build services, two ways of getting a file into a build, and the same spec has to serve both:
#   - OBS puts files in the project and gives the build root no network, so a Source is a bare filename.
#   - COPR's `copr build` takes SRPMs or SPECs only (checked against copr-cli 2.9: "List of filenames or
#     URLs for SRPMs or SPEC files"), so a spec submitted on its own has to name its sources as https URLs;
#     COPR sets the disable_source_fetch macro to 0, which is what makes rpmbuild fetch them for the SRPM.
#   The conditional below keys on the copr_projectname macro, the idiom COPR's own docs give for "only in
#     Copr", and that macro is set for every COPR build. Submitting this spec by URL to COPR therefore needs
#     nothing uploaded beside it, while `osc` keeps seeing the plain filenames it expects. (No macro is
#     spelled with its percent sign in a comment: rpm 6 expands those too, and warns about it. See below.)
%if 0%{?copr_projectname:1}
Source0:        https://github.com/haplopeart/PS7_ISE/releases/download/v%{version}/PS7ISE-%{version}-linux-x64.tar.gz
Source1:        https://github.com/haplopeart/PS7_ISE/releases/download/v%{version}/PS7ISE-%{version}-linux-arm64.tar.gz
Source2:        https://raw.githubusercontent.com/haplopeart/PS7_ISE/v%{version}/packaging/ps7ise.desktop
Source3:        https://raw.githubusercontent.com/haplopeart/PS7_ISE/v%{version}/packaging/icons/ps7ise.png
Source4:        https://raw.githubusercontent.com/haplopeart/PS7_ISE/v%{version}/packaging/ps7ise.sh
%else
Source0:        PS7ISE-%{version}-linux-x64.tar.gz
Source1:        PS7ISE-%{version}-linux-arm64.tar.gz
Source2:        ps7ise.desktop
Source3:        ps7ise.png
Source4:        ps7ise.sh
%endif
# Nothing is compiled, so all that is needed in the build root is a tar and a cp.
BuildRequires:  coreutils, tar

# ICU is the requirement nothing discovers for you: no ELF in the payload references it, because .NET
# probes for it by name at run time, and without it the engine aborts at startup with "Couldn't find a
# valid ICU package". Fedora's runtime package is `icu`, RHEL's has been `icu-libs`; openSUSE's is `icu`
# too, so one boolean covers the three families this spec is built for.
Requires: (icu or icu-libs)
# The glibc floor travels with the payload: it is the glibc of the machine that built the release
# (ubuntu-24.04), not a choice made here. Said out loud because rpm's automatic dependencies name symbol
# versions, which is true but unreadable, and because a repo makes this package look distro-neutral.
Requires: glibc >= 2.39
# Weak where the format allows it, for the reasons packaging/debian/control gives: the application starts
# and runs scripts without these and says what is missing rather than failing at install. Fedora spells the
# Vulkan ones `vulkan-loader` / `mesa-vulkan-drivers`; on openSUSE the same jobs belong to `vulkan-loader`
# and `mesa-vulkan-drivers` or their successor, and an unresolvable weak dependency is skipped rather than
# fatal, which is what makes one list safe across three families.
Recommends: vulkan-loader, mesa-vulkan-drivers, xdg-desktop-portal, zenity

%description
A PowerShell 7 console and script editor in one window. The console pane runs the real
Microsoft.PowerShell.SDK engine in a process of its own, so a script that crashes takes the
console and not the editor, and the editor keeps the file you were writing.

The user interface is Rust and iced: it draws itself with wgpu, opens its window through
Wayland, and gets its file dialogs from the XDG desktop portal. It links neither GTK nor Qt,
which is why the dependency list is short. The engine is published self-contained, so the
package needs no .NET install.

Background jobs (Start-Job) need one extra step: a job is a second PowerShell, which PowerShell
starts at $PSHome/pwsh, and the published engine carries the SDK's libraries rather than a pwsh.
Run the payload's enable-jobs.sh once, in the installed folder, with a PowerShell 7 installed
under Microsoft's licence present, and the job cmdlets work.

%prep
# %%setup with -n, -T and -b, one branch per architecture, because the archive's directory is named for the
# payload's spelling of the architecture (PS7ISE-<version>-linux-x64) rather than for name-version. This is
# not a style choice, and both halves of it are measured on rpm 6.1:
#
#   * A prep section that unpacks nothing is not an empty one: rpm extracts Sources itself and then cds into
#     <name>-<version>, which this archive does not contain, and the build dies before the recipe runs.
#   * -n alone is not enough: rpm still takes the archive to unpack as the *first* tarball in the Source
#     list, so the aarch64 build unpacked the x86_64 payload and then died in its own cd. -T says "unpack
#     nothing on your own" and -b names which Source this architecture wants. -b and not -a, which is the
#     other option for naming a Source: -a unpacks after the cd into the directory, so with -T alone there is
#     nothing to cd into - measured, both spellings, on rpm 6.1.
#
# What is left is no guessing at all: one Source number, one directory name. The shell ends up inside the
# payload, which the install section below relies on.
%ifarch x86_64
%setup -q -T -b 0 -n PS7ISE-%{version}-linux-x64
%else
# ExclusiveArch above leaves only aarch64 here.
%setup -q -T -b 1 -n PS7ISE-%{version}-linux-arm64
%endif

%build
# Nothing to build. This is the release's own published payload.

%install
rm -rf %{buildroot}
mkdir -p %{buildroot}/opt/%{name}
# %%setup leaves this shell inside the unpacked payload, and rpm 6 keeps that directory as the working
# directory for the build and install sections as well - measured, where the build directory itself is
# <topdir>/BUILD/<name>-<version>-build and the payload sits in it as PS7ISE-<version>-linux-<rid>. So `.`
# is the payload here, which is also the only spelling that does not hard-code a path rpm has moved before.
# The test is not decoration: cp -a of the wrong directory builds a package holding only the launcher.
test -f ./PS7_ISE || { echo "no payload in $(pwd)" >&2; exit 1; }
# cp -a, not cp -r: the payload's executable bits are what make PS7_ISE and PowerShellEngineHost run.
cp -a . "%{buildroot}/opt/%{name}/"
# Belt and braces on the three that must be runnable. The tarball comes off a Linux runner with its bits,
# and a payload that has been through a Windows share has none of them to begin with.
chmod 755 "%{buildroot}/opt/%{name}/PS7_ISE" \
          "%{buildroot}/opt/%{name}/PowerShellEngineHost" \
          "%{buildroot}/opt/%{name}/enable-jobs.sh"

mkdir -p %{buildroot}%{_bindir}
mkdir -p %{buildroot}%{_datadir}/applications
mkdir -p %{buildroot}%{_datadir}/icons/hicolor/256x256/apps
install -m 755 %{SOURCE4} "%{buildroot}%{_bindir}/%{name}"
install -m 644 %{SOURCE2} "%{buildroot}%{_datadir}/applications/%{name}.desktop"
install -m 644 %{SOURCE3} "%{buildroot}%{_datadir}/icons/hicolor/256x256/apps/%{name}.png"

%files
/opt/%{name}
%{_bindir}/%{name}
%{_datadir}/applications/%{name}.desktop
%{_datadir}/icons/hicolor/256x256/apps/%{name}.png

%changelog
* Sat Dec 12 2026 haplopeart <haplopeart@users.noreply.github.com> - 2.3.5-1
- Same program, more ways to install it: this release also carries a native ARM64 Windows payload, a
  Microsoft Store .msix and a Chocolatey .nupkg. The Linux payloads are unchanged in behaviour and this
  spec builds them the same way, both architectures, with the ICU dependency and the glibc floor stated.
* Thu Dec 10 2026 haplopeart <haplopeart@users.noreply.github.com> - 2.3.3-1
- First packaging of a published release for OBS and COPR: the release tarball in /opt/ps7ise, command
  ps7ise, one desktop entry, one icon. No maintainer scripts, no accounts, no services. x86_64 and
  aarch64 from one spec, with the glibc floor and the ICU dependency stated rather than assumed.
