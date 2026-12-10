#!/bin/sh
# Copies the background-job host out of your own PowerShell 7 install into this application's folder.
#
# A background job is a second PowerShell: Start-Job starts $PSHome/pwsh, and $PSHome is the folder
# holding this application's engine and cannot be redirected. The application ships the PowerShell SDK
# libraries it hosts and does not redistribute Microsoft's PowerShell application, so a fresh folder
# has no pwsh and Start-Job says so at every launch.
#
# You install PowerShell from Microsoft, you run this, and it copies the files a job host needs that
# this folder does not already have, then starts a real background job as proof. Anything that fails
# is deleted again, so a folder where jobs do not work is never left looking as though they do.
#
# Two rules, both learned the hard way. The install must be framework-dependent: a self-contained one
# carries coreclr and hostfxr, and a runtime loader in an application folder redirects every .NET
# program in it away from the machine-wide install - including this application's own engine, which
# would then stop starting. And existing files are never overwritten: the engine's assemblies come
# from the SDK package this build was published against.
#
# Usage: ./enable-jobs.sh [--check] [--disable] [--allow-version-mismatch] [path-to-powershell]
set -eu

app=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
manifest="$app/enable-jobs.copied.txt"
check=0
disable=0
allow_mismatch=0
from=""

while [ $# -gt 0 ]; do
  case "$1" in
    --check) check=1 ;;
    --disable) disable=1 ;;
    --allow-version-mismatch) allow_mismatch=1 ;;
    -h|--help) sed -n '2,20p' "$0"; exit 0 ;;
    *) from=$1 ;;
  esac
  shift
done

if [ "$disable" -eq 1 ]; then
  [ -f "$manifest" ] || { echo "Nothing was here: no enable-jobs.copied.txt" >&2; exit 1; }
  removed=0
  while IFS= read -r rel; do
    if [ -f "$app/$rel" ]; then rm -f "$app/$rel"; removed=$((removed + 1)); fi
  done < "$manifest"
  rm -f "$manifest"
  echo "Removed $removed files. Start-Job is unavailable again."
  exit 0
fi

deps="$app/PowerShellEngineHost.deps.json"
[ -f "$deps" ] || { echo "No PowerShellEngineHost.deps.json in $app - run this from the folder that holds PS7_ISE." >&2; exit 1; }
pin=$(grep -o '"System\.Management\.Automation/[0-9.]*"' "$deps" | head -1 | cut -d/ -f2 | tr -d '"')
[ -n "$pin" ] || { echo "Could not read the PowerShell version from $deps" >&2; exit 1; }

if [ -z "$from" ]; then
  # Ask the pwsh on PATH where its own install is: $PSHome is the folder with pwsh.dll, which is how a
  # dotnet tool install (a shim in ~/.dotnet/tools, files under .store) is found at all.
  onpath=$(command -v pwsh 2>/dev/null || true)
  if [ -n "$onpath" ]; then
    from=$("$onpath" -NoProfile -NonInteractive -Command '$PSHome' 2>/dev/null | head -1)
  fi
fi
if [ -z "$from" ]; then
  for candidate in \
                   "/opt/microsoft/powershell/$pin" /opt/microsoft/powershell/7 \
                   /usr/local/microsoft/powershell/7 /opt/powershell \
                   /opt/homebrew/share/powershell/7 /opt/homebrew/share/powershell; do
    if [ -n "$candidate" ] && [ -f "$candidate/pwsh.dll" ]; then
      from=$(CDPATH= cd -- "$candidate" && pwd)
      break
    fi
  done
fi
[ -n "$from" ] || {
  echo "No PowerShell 7 found. Install PowerShell $pin from" >&2
  echo "https://learn.microsoft.com/powershell/scripting/install/installing-powershell and run this" >&2
  echo "again, or leave background jobs unused - everything else here works without one." >&2
  exit 1
}

[ -f "$from/pwsh.dll" ] || { echo "$from has no pwsh.dll - that is not a PowerShell 7 install folder." >&2; exit 1; }
[ -f "$from/pwsh.runtimeconfig.json" ] || { echo "$from has no pwsh.runtimeconfig.json." >&2; exit 1; }

if grep -q includedFrameworks "$from/pwsh.runtimeconfig.json"; then
  echo "$from is a self-contained PowerShell: it carries its own .NET runtime, and copying that into" >&2
  echo "$app would stop this application's own engine from starting." >&2
  echo >&2
  echo "Get a framework-dependent PowerShell $pin instead - Microsoft's .deb, .rpm and macOS .pkg are," >&2
  echo "and so is: dotnet tool install --global PowerShell --version $pin" >&2
  exit 1
fi

raw=$("$from/pwsh" -NoProfile -NonInteractive -c '$PSVersionTable.PSVersion.ToString()' 2>&1 || true)
# A warning can arrive alongside the number, so the version is picked out of the output.
found=$(printf '%s\n' "$raw" | grep -E -m1 '^[0-9]+\.[0-9]+' || true)
if [ -z "$found" ]; then
  # Names what the install itself asks for, read from its runtimeconfig, rather than a table of
  # which PowerShell version needs which .NET - that table goes stale every release.
  fw=$(sed -n 's/.*"version"[^0-9]*\([0-9][0-9.]*\).*/\1/p' "$from/pwsh.runtimeconfig.json" | head -1)
  echo "$from/pwsh did not run: $(printf '%s' "$raw" | head -2 | tr '\n' ' ')" >&2
  echo >&2
  echo "A framework-dependent PowerShell needs the shared .NET runtime it was built for, and this" >&2
  echo "one asks for .NET ${fw:-a version this script cannot read}. Install that runtime, or pass" >&2
  echo "the folder of a PowerShell that does start." >&2
  exit 1
fi
if [ "$found" != "$pin" ] && [ "$allow_mismatch" -eq 0 ]; then
  echo "That install is PowerShell $found and this build was made against $pin." >&2
  echo "Install $pin, point the script at a $pin install, or add --allow-version-mismatch to let the" >&2
  echo "job at the end of this script decide whether the combination works." >&2
  exit 1
fi

# The engine's folder belongs to the engine: a runtime loader in it would redirect every .NET program
# in there, and files already present come from the SDK this build was published against.
tmp_list=$(mktemp)
trap 'rm -f "$tmp_list"' EXIT
( cd "$from" && find . -type f ) | sed 's|^\./||' | while IFS= read -r rel; do
  case "$rel" in
    hostfxr.*|hostpolicy.*|coreclr.*|System.Private.CoreLib.*) continue ;;
  esac
  # if/then rather than "[ -e ... ] && continue": a test that fails as the last command of the body
  # would end the loop under set -e, and every file after the first missing one would go unlisted.
  if [ -e "$app/$rel" ]; then continue; fi
  printf '%s\n' "$rel" >> "$tmp_list"
done
count=$(wc -l < "$tmp_list" | tr -d ' ')

echo "PowerShell $found from $from -> $app"
echo "$count files missing from this folder"
if [ "$check" -eq 1 ]; then echo '(--check: nothing copied)'; exit 0; fi
if [ "$count" -eq 0 ]; then echo 'Already complete.'; exit 0; fi
[ -w "$app" ] || { echo "$app is not writable - this writes only inside that folder, so re-run it with sudo." >&2; exit 1; }

copied_tmp=$(mktemp)
rollback() {
  while IFS= read -r rel; do rm -f "$app/$rel"; done < "$copied_tmp"
  rm -f "$copied_tmp" "$tmp_list" "$manifest"
}
trap 'rollback' INT TERM EXIT

while IFS= read -r rel; do
  mkdir -p "$app/$(dirname -- "$rel")"
  cp -p "$from/$rel" "$app/$rel"
  printf '%s\n' "$rel" >> "$copied_tmp"
done < "$tmp_list"
cp "$copied_tmp" "$manifest"

# The proof is a job that runs, not a version string: a host whose System.Management.Automation fails
# to initialise still prints a usage banner, which is how an earlier version of this script reported
# success over a job host that could not start.
result=$("$app/pwsh" -NoProfile -NonInteractive -c '(Start-Job { 21 * 2 } | Receive-Job -Wait -AutoRemoveJob)' 2>&1 || true)
if ! printf '%s' "$result" | grep -qw 42; then
  echo "The copied host could not run a background job: $result" >&2
  exit 1
fi

trap - INT TERM EXIT
rm -f "$copied_tmp" "$tmp_list"
echo "Start-Job is enabled: PowerShell $found, $count files added."
echo 'Restart PS7 ISE for the console to stop warning about background jobs.'
echo "To undo: ./enable-jobs.sh --disable"
