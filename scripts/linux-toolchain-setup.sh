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
    fonts-dejavu-core fonts-liberation \
    xdg-desktop-portal xdg-desktop-portal-gtk
  # xdg-desktop-portal-gtk is the file-chooser backend rfd drives through D-Bus. Without a
  # portal service, File > Open has nothing to ask and the dialog silently fails.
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
  printf '  cargo      %s\n' "$(cargo --version 2>/dev/null || echo '-')"
  printf '  dotnet     %s\n' "$(dotnet --version 2>/dev/null || echo '-')"
  printf '  pwsh       %s\n' "$(pwsh -NoProfile -c '$PSVersionTable.PSVersion.ToString()' 2>/dev/null || echo '-')"
  printf '  ICU libs   %s\n' "$(ldconfig -p | grep -c libicu)"
  printf '  DISPLAY    %s (WSLg gives a window; headless WSL shows nothing)\n' "${DISPLAY:-unset}"
  printf '  vulkan     %s\n' "$(ldconfig -p | grep -c libvulkan)"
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

case "$STAGE" in
  apt) do_apt ;;
  rust) do_rust ;;
  dotnet) do_dotnet ;;
  pwsh) do_pwsh ;;
  link) do_link ;;
  verify) do_verify ;;
  all)
    do_rust
    do_dotnet
    do_pwsh
    do_verify
    ;;
  *)
    echo "usage: $0 [apt|rust|dotnet|pwsh|link|verify|all]" >&2
    exit 2
    ;;
esac
