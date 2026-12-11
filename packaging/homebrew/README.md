# The Homebrew cask

`Casks/ps7ise.rb` installs `PS7 ISE.app` from the release's `.dmg` - the image `build.ps1 -Package`
assembles on the macOS runner, with the bundle and an `Applications` drag target at its root, verified there
by launching the program from inside the bundle and by `hdiutil verify`.

## Publish it as a tap

A cask file needs a tap before it can be installed, and a tap is a repository whose root contains `Casks/`:

```sh
# one-time, in the account that will own it: create github.com/haplopeart/homebrew-ps7ise,
# with Casks/ps7ise.rb in it - this folder's file, unchanged.
brew tap haplopeart/ps7ise https://github.com/haplopeart/homebrew-ps7ise
brew install --cask ps7ise
```

Getting into `homebrew/cask` itself is a different ask: Homebrew's acceptance criteria for casks are about
notability (their own wording, [Acceptable Casks](https://docs.brew.sh/Acceptable-Casks)), so the tap is the
route now and a PR to the mainline is something to revisit once there are users to point at.

## Per release

`version` and `sha256`, both read off the release without downloading it:

```sh
gh release view "v$v" --json assets \
  | ConvertFrom-Json | ForEach-Object { $_.assets } \
  | Where-Object name -like '*osx-arm64.dmg' | ForEach-Object { $_.name, $_.digest }
```

`livecheck` uses `strategy :github_latest`, so `brew livecheck --cask ps7ise` reports a new release on its
own and `brew-bump`-style automation can open the version PR. The URL is built out of `#{version}`, and the
`.dmg` name has been stable since it first shipped, so nothing else in the file moves.

## What a Mac has to check

`brew audit --cask --strict` and `brew style` are what CI on a Homebrew PR runs, and both need Homebrew
itself, which means a Mac (Homebrew runs on Linux, but refuses to audit a cask there). Locally, the file was
syntax-checked with `ruby -c`; the app name inside the image, `PS7 ISE.app`, is what `build.ps1` writes
(`Build-MacBundle`) and what CI's bundle launch confirms.

Two things this cask states instead of hiding: the build is unsigned and unnotarised, so Gatekeeper refuses
the first run and `caveats` carries the `xattr` line (a Developer ID is the purchase that removes it,
`docs/backlog.md`); and `depends_on macos:` is the bundle's own `LSMinimumSystemVersion` of 12.0, which is a
planning floor rather than a measured one - the only runner this has executed on is `macos-15`.
