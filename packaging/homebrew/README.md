# The Homebrew tap

The channel is the tap [`haplopeart/homebrew-ps7ise`](https://github.com/haplopeart/homebrew-ps7ise), which
carries `Formula/ps7ise.rb`:

```sh
brew install haplopeart/ps7ise/ps7ise
```

The file in this folder mirrors the tap's. The tap is the live copy users install; this one exists so the
product repo records what shipped and gives the release process a starting point. Keep them identical.

## Why a formula and not a cask

The macOS release tarball is a folder of raw files - executable, engine, libraries, `enable-jobs.sh` - not a
`.app` bundle, so the formula builds the bundle at install time: everything into `Contents/MacOS` beside the
executable (where the front end looks for the engine), an `Info.plist`, and a `ps7ise` symlink in `bin`.

A `.dmg`-based cask was drafted first and removed: it was never tested on hardware, and the tap never carried
a `Casks/` folder. The `.dmg` itself stays a release artifact for manual download. The cask draft is in git
history (`packaging/homebrew/Casks/ps7ise.rb`) if a Mac ever verifies that route.

## What the install asks of the user

The build is unsigned and unnotarised, so the formula's `caveats` carries the one-line `xattr` that clears
Gatekeeper's first-run refusal (a Developer ID is the purchase that removes it, `docs/backlog.md`), plus the
`enable-jobs.sh` step that fills a background-job host in from the user's own PowerShell 7.

## Per release

`version`, `url` and `sha256` in the tap's `Formula/ps7ise.rb`, read off the release without downloading it:

```sh
gh release view "v$v" --json assets \
  | ConvertFrom-Json | ForEach-Object { $_.assets } \
  | Where-Object name -like '*osx-arm64.tar.gz' | ForEach-Object { $_.name, $_.digest }
```

then push the tap repository and mirror the file here. Mainline `homebrew-core` is not the target - a
prebuilt-binary formula is tap-only territory; the tap is the channel.

## What a Mac has to check

A personal tap has no CI, so the check is hardware: `brew install --build-from-source`, then `brew test
ps7ise` (bundle structure, Mach-O ARM64 executable), then launch it once. 2.3.5 was hand-tested on real macOS
hardware on 29 December 2026; the formula's `test` block was fixed afterwards to match the installed bundle
name and has not been run yet - its first pass is owed on the next Mac session.