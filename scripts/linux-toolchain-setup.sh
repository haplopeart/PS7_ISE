#!/usr/bin/env bash
# Toolchain setup for building PS7 ISE on Linux - WSL2 or a native install.
#
# Run as an ordinary user. Stages are independent and the script is idempotent, so it can
# be re-run after a distro upgrade:
#
#   sudo ./linux-toolchain-setup.sh apt      # system packages (needs sudo)
#        ./linux-toolchain-setup.sh rust     # rustup + stable toolchain
#        ./linux-toolchain-setup.sh dotnet   # .NET 11 SDK (the engine's target framework)
#        ./linux-toolchain-setup.sh pwsh     # PowerShell 7, to run build.ps1 itself
#   sudo ./linux-toolchain-setup.sh link     # symlinks the tools onto the default PATH
#   sudo ./linux-toolchain-setup.sh display  # GPU render node + WSLg compositor socket
#        ./linux-toolchain-setup.sh verify   # what is on PATH and what is missing
#        ./linux-toolchain-setup.sh all      # rust + dotnet + pwsh + verify (not apt, not link)
#
# Why these packages and not more: the UI is iced, which draws itself with wgpu and creates
# its window through winit. winit opens X11 and Wayland through dlopen at run time
# (x11-dl, tiny-xlib, wayland-backend in Cargo.lock), and rfd's file dialogs go through the
# XDG desktop portal (rfd's default features are xdg-portal + wayland; its gtk3 and gtk4
# features are not enabled). So nothing needs -dev headers for GTK or Qt, and no GTK or Qt
# is ever loaded. The C compiler is for onig_sys, the regex engine syntect pulls in. The
# runtime libraries are what the finished binary dlopens when it starts, and belong in the
# .deb's Depends line.
set -euo pipefail

DOTNET_CHANNEL="${DOTNET_CHANNEL:-11.0}"
STAGE="${1:-all}"

log() { printf '\n== %s\n' "$*"; }

do_apt() {
  log "apt: build tools, GUI runtime libraries, fonts, portal"
  sudo env DEBIAN_FRONTEND=noninteractive apt-get update -qq
  sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y -qq \
    build-essential pkg-config curl unzip ca-certificates git python3 \
    libicu-dev \
    libvulkan1 mesa-vulkan-drivers libegl1 libgl1 \
    libx11-6 libx11-xcb1 libxcursor1 libxkbcommon0 libxi6 libxrandr2 \
    libwayland-client0 \
    x11-utils vulkan-tools \
    fonts-dejavu-core fonts-liberation \
    xdg-desktop-portal xdg-desktop-portal-gtk
  # xdg-desktop-portal-gtk is the file-chooser backend rfd drives through D-Bus. Without a
  # portal service, File > Open has nothing to ask and the dialog silently fails.
  #
  # x11-utils and vulkan-tools are the diagnostics verify and the Linux notes tell you to run:
  # xwininfo says whether a window exists, vulkaninfo --summary says which Vulkan device wgpu got.
  # Under WSL that device is llvmpipe - the software driver - because no D3D12-backed Vulkan
  # ICD is packaged for the distro, which is slow but correct.
}

add_path() {
  # Ubuntu's ~/.bashrc begins with `case $- in *i*) ;; *) return;;`, so lines appended there are
  # invisible to every non-interactive shell - which is what build scripts, `bash -c`, and CI
  # steps are. ~/.profile is read by login shells regardless of interactivity, so the export goes
  # into both.
  local line="$1"
  local rc
  for rc in "$HOME/.bashrc" "$HOME/.profile"; do
    grep -qF "$line" "$rc" 2>/dev/null || printf '\n%s\n' "$line" >>"$rc"
  done
}

do_rust() {
  log "rustup (stable, minimal profile)"
  if ! command -v cargo >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/cargo" ]; then
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
      | sh -s -- -y --profile minimal --default-toolchain stable
  fi
  add_path 'source "$HOME/.cargo/env"'
  "$HOME/.cargo/bin/rustc" --version
}

do_dotnet() {
  log ".NET SDK $DOTNET_CHANNEL"
  if [ ! -x "$HOME/.dotnet/dotnet" ]; then
    curl -sSL https://dot.net/v1/dotnet-install.sh -o /tmp/dotnet-install.sh
    bash /tmp/dotnet-install.sh --channel "$DOTNET_CHANNEL" --install-dir "$HOME/.dotnet"
  fi
  add_path 'export DOTNET_ROOT="$HOME/.dotnet"'
  add_path 'export PATH="$HOME/.dotnet:$PATH"'
  "$HOME/.dotnet/dotnet" --list-sdks
}

do_pwsh() {
  log "PowerShell 7 (to run build.ps1 on this OS)"
  if ! command -v pwsh >/dev/null 2>&1 && [ ! -x "$HOME/.local/bin/pwsh" ]; then
    local ver url arch
    arch="$(uname -m)"
    case "$arch" in
      x86_64) arch="x64" ;;
      aarch64 | arm64) arch="arm64" ;;
      *) echo "unsupported architecture: $arch" >&2; return 1 ;;
    esac
    ver="$(curl -s https://api.github.com/repos/PowerShell/PowerShell/releases/latest \
      | sed -n 's/.*"tag_name": *"v\([0-9.]*\)".*/\1/p')"
    url="https://github.com/PowerShell/PowerShell/releases/download/v${ver}/powershell-${ver}-linux-${arch}.tar.gz"
    echo "fetching powershell-${ver}-linux-${arch}.tar.gz"
    mkdir -p "$HOME/.local/share/powershell"
    curl -SL "$url" -o /tmp/pwsh.tar.gz
    tar -xzf /tmp/pwsh.tar.gz -C "$HOME/.local/share/powershell"
    chmod +x "$HOME/.local/share/powershell/pwsh"
    mkdir -p "$HOME/.local/bin"
    ln -sf "$HOME/.local/share/powershell/pwsh" "$HOME/.local/bin/pwsh"
  fi
  add_path 'export PATH="$HOME/.local/bin:$PATH"'
  "$HOME/.local/bin/pwsh" -NoProfile -c '$PSVersionTable.PSVersion.ToString()' 2>/dev/null ||
    pwsh -NoProfile -c '$PSVersionTable.PSVersion.ToString()'
}

do_verify() {
  log "verify"
  local ok=0
  for tool in cc pkg-config cargo rustc dotnet pwsh git dpkg-deb; do
    local found
    found="$(command -v "$tool" 2>/dev/null || true)"
    if [ -n "$found" ]; then
      printf '  %-10s %s\n' "$tool" "$found"
    else
      printf '  %-10s MISSING\n' "$tool"
      ok=1
    fi
  done
  echo
  # verify exists to be run on a PATH that is broken, so it cannot assume ldconfig is on it.
  probe() {
    if command -v ldconfig >/dev/null 2>&1; then ldconfig -p
    elif [ -x /sbin/ldconfig ]; then /sbin/ldconfig -p
    fi
  }
  # Labels stay within ten characters so this block lines up with the tool table above.
  info() { printf '  %-10s %s\n' "$1" "$2"; }

  info cargo "$(cargo --version 2>/dev/null || echo '-')"
  info dotnet "$(dotnet --version 2>/dev/null || echo '-')"
  info pwsh "$(pwsh -NoProfile -c '$PSVersionTable.PSVersion.ToString()' 2>/dev/null || echo '-')"
  info 'ICU libs' "$(probe | grep -c libicu)"
  info DISPLAY "${DISPLAY:-unset} (the app is Wayland-only: an X11 session is not a supported target)"
  info vulkan "$(probe | grep -c libvulkan)"

  # Running the front end needs the next two; building it needs neither.
  info render "$(
    if [ ! -e /dev/dri/renderD128 ]; then echo 'absent (software Vulkan only)'
    elif [ -r /dev/dri/renderD128 ]; then echo readable
    else echo 'not readable - sudo ./linux-toolchain-setup.sh display'
    fi
  )"
  if [ -n "${WAYLAND_DISPLAY:-}" ]; then
    info wayland "$(
      if [ -S "${XDG_RUNTIME_DIR:-}/$WAYLAND_DISPLAY" ]; then
        echo "$WAYLAND_DISPLAY in ${XDG_RUNTIME_DIR}"
      else
        echo 'set but no socket in XDG_RUNTIME_DIR - sudo ./linux-toolchain-setup.sh display'
      fi
    )"
  fi

  if [ "$ok" -ne 0 ]; then
    echo
    echo "Open a new shell (or: source ~/.bashrc) so the PATH lines take effect, then re-run verify."
    return 1
  fi
}

do_link() {
  # A login shell picks the tools up from ~/.profile, but a bare `bash -c` - which is what a build
  # script, make, or a CI step is - is neither login nor interactive. Symlinks in /usr/local/bin put
  # the tools on the default PATH for every shell. Run this stage with sudo, or as root with SUDO=.
  log "linking tools into /usr/local/bin"
  local tool target
  for tool in "$HOME/.cargo/bin/cargo" "$HOME/.cargo/bin/rustc" "$HOME/.dotnet/dotnet" \
              "$HOME/.local/share/powershell/pwsh"; do
    if [ -e "$tool" ]; then
      target="/usr/local/bin/$(basename "$tool")"
      ${SUDO:-sudo} ln -sf "$tool" "$target"
      echo "  $target -> $tool"
    fi
  done
}

do_display() {
  # Run this stage as yourself with sudo. A developer-box step, deliberately not part of any
  # package: a .deb postinst must never change group membership, because it would not take effect
  # until the user started a new session, and because `video` is security-relevant enough that a
  # third-party package adding people to it reads as privilege creep. On a desktop the render node
  # reaches the user through logind's uaccess ACL for the active seat; WSL applies no such ACL to
  # the passed-through GPU, so the group is what makes /dev/dri readable here and only here.
  log "display: GPU render node and the WSLg compositor socket"

  local target="${PS7ISE_GROUP_USER:-${SUDO_USER:-$(id -un)}}"
  if [ "$target" = root ]; then
    # Changing root's groups would fix nothing: the app runs as the developer.
    echo "Name the account that will run the app:" >&2
    echo "  sudo ./linux-toolchain-setup.sh display          (run it with sudo as that user)" >&2
    echo "  PS7ISE_GROUP_USER=<user> sudo -E $0 display" >&2
    return 1
  fi

  local groups=""
  # Not a && chain: with `set -e` a missing group would end the script instead of being skipped.
  if getent group render >/dev/null 2>&1; then groups=render; fi
  if getent group video >/dev/null 2>&1; then groups="${groups:+$groups,}video"; fi
  if [ -n "$groups" ]; then
    ${SUDO:-sudo} usermod -aG "$groups" "$target"
    echo "  $target added to $groups"
  fi

  # WSLg keeps its sockets in /mnt/wslg/runtime-dir while systemd sets XDG_RUNTIME_DIR to
  # /run/user/<uid>. A client looks in the latter and reports NoCompositor when the socket is
  # not there, which looks exactly like "WSLg is broken".
  local rt
  rt="/run/user/$(id -u "$target")"
  if [ -e /mnt/wslg/runtime-dir/wayland-0 ]; then
    if [ ! -d "$rt" ]; then
      # Nothing had created the runtime dir - there is no login session to thank. systemd makes
      # it 0700 and owned by the user; a client will not use it otherwise.
      ${SUDO:-sudo} mkdir -m 700 -p "$rt"
      ${SUDO:-sudo} chown "$target" "$rt"
    fi
    local s
    for s in wayland-0 wayland-0.lock; do
      if [ ! -e "$rt/$s" ]; then
        ${SUDO:-sudo} ln -s "/mnt/wslg/runtime-dir/$s" "$rt/$s"
        ${SUDO:-sudo} chown -h "$target" "$rt/$s" 2>/dev/null || true
        echo "  $rt/$s -> /mnt/wslg/runtime-dir/$s"
      fi
    done
  fi

  echo
  echo "Group membership needs a new session: sign out and back in, or under WSL"
  echo "  wsl --terminate <distro>   (a plain new bash -c will not pick it up)"
}

case "$STAGE" in
  apt) do_apt ;;
  rust) do_rust ;;
  dotnet) do_dotnet ;;
  pwsh) do_pwsh ;;
  link) do_link ;;
  display) do_display ;;
  verify) do_verify ;;
  all)
    do_rust
    do_dotnet
    do_pwsh
    do_verify
    ;;
  *)
    echo "usage: $0 [apt|rust|dotnet|pwsh|link|display|verify|all]" >&2
    exit 2
    ;;
esac
