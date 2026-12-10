# The .rpm for PS7 ISE, as build.ps1 -Package fills it in. @PLACEHOLDERS@ become this build's
# version, architecture, and the weak dependencies Fedora names (the .deb's are Debian's, and
# `libvulkan1` does not exist under that name on Fedora - `vulkan-loader` does).
#
# Like the .deb, this has no %pre/%post/%preun: nothing has to happen at install time, and a script
# that touches accounts, groups, systemd units or SELinux policy is how a third-party package acquires
# a reputation for helping itself to the machine.
#
# The payload is a published build, not a source tree, so the pre-build stages are turned off and the
# post-install binary rewriting is turned off too: rpmbuild's strip and check-rpaths scripts would edit
# .NET apphosts and libcoreclr that were published and linked elsewhere, which is a way to get a
# package that installs and will not start. `-bb` builds the binary from the folder build.ps1 hands
# over with --define stagedir; nothing is compiled.

%global debug_package %{nil}
%global __strip /bin/true
%global __os_install_post %{nil}

# Two things rpm's automatic dependency generator gets wrong for a .NET payload, both measured rather
# than reasoned about:
#
#   * liblttng-ust.so.0. The runtime reaches for LTTng's tracepoint probes when they are present and
#     runs without them when they are not - that is a dlopen, not a link - but the ELF still names the
#     SONAME the build machine's lttng-ust had. Fedora 41's has a different one, so left in, the
#     requirement makes this package uninstallable there: "nothing provides liblttng-ust.so.0".
#     dotnet's own RPM packaging filters the same dependency for the same reason.
%global __requires_exclude ^liblttng-ust

#   * ICU, which is the opposite case: nothing in the payload's ELF references it, because .NET looks
#     for it by name at run time - and without it the engine aborts at startup with "Couldn't find a
#     valid ICU package". A minimal Fedora has no ICU, so this has to be said out loud. Fedora's runtime
#     package is `icu`, RHEL's has been `icu-libs`; a boolean dependency covers both, and rpm 4.13+
#     (Fedora 27+, RHEL 8+) is old enough that this is not a constraint worth working around.
Requires: (icu or icu-libs)

Name:           @PACKAGE@
Version:        @VERSION@
Release:        1%{?dist}
Summary:        PowerShell 7 integrated scripting environment
License:        MIT
URL:            https://github.com/haplopeart/PS7_ISE
BuildArch:      @RPMARCH@
@REQUIRES@

%description
A PowerShell 7 console and script editor in one window. The console pane runs the real
Microsoft.PowerShell.SDK engine in a process of its own, so a script that crashes takes the
console and not the editor, and the editor keeps the file you were writing.

The user interface is Rust and iced: it draws itself with wgpu, opens its window through
Wayland, and gets its file dialogs from the XDG desktop portal. It links neither GTK nor Qt,
which is why the dependency list is short. The engine is published self-contained, so the
package needs no .NET install.

Requires: vulkan-loader and mesa-vulkan-drivers give wgpu a Vulkan device, hardware or the
software one; without either iced falls back to its software rasteriser, which is slower but
works. xdg-desktop-portal is what File > Open asks for a filename, and zenity is the dialog
that portal shows. They are weak dependencies: the application starts and runs scripts
without them and says what is missing rather than failing at install.

The glibc this needs is the glibc that built it, and that is the build machine's, not a choice
made here. The rest of the requirements are not written by hand either: rpm reads them off the
payload's own ELF files, so they stay true when the builder changes.

%prep
# Nothing to prepare: %install copies a payload that was published on this machine.

%build
# Nothing to build. The engine and the front end were built by build.ps1 before it got here.

%install
rm -rf %{buildroot}
mkdir -p %{buildroot}/opt/%{name}
# cp -a, not cp -r: the payload's executable bits are what make PS7_ISE and PowerShellEngineHost
# run, and a payload that came off a Windows share has none of them to begin with - build.ps1 sets
# the three that matter before calling rpmbuild.
cp -a "%{stagedir}"/. %{buildroot}/opt/%{name}/

mkdir -p %{buildroot}%{_bindir}
mkdir -p %{buildroot}%{_datadir}/applications
mkdir -p %{buildroot}%{_datadir}/icons/hicolor/256x256/apps
install -m 755 "%{launcher}" "%{buildroot}%{_bindir}/%{name}"
install -m 644 "%{desktop}" "%{buildroot}%{_datadir}/applications/%{name}.desktop"
install -m 644 "%{icon}" "%{buildroot}%{_datadir}/icons/hicolor/256x256/apps/%{name}.png"

%files
/opt/%{name}
%{_bindir}/%{name}
%{_datadir}/applications/%{name}.desktop
%{_datadir}/icons/hicolor/256x256/apps/%{name}.png

%changelog
* Thu Dec 10 2026 haplopeart <haplopeart@users.noreply.github.com> - @VERSION@-1
- Packaging for this version: payload in /opt/@PACKAGE@, command @PACKAGE@, one desktop entry.
  No maintainer scripts, no accounts, no services.
