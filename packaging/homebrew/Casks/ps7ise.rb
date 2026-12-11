cask "ps7ise" do
  version "2.3.3"
  # The release's own digest of the .dmg, not a hash of a downloaded copy:
  #   gh release view v2.3.3 --json assets \
  #     | ConvertFrom-Json | ForEach-Object { $_.assets } \
  #     | Where-Object name -like '*.dmg' | ForEach-Object { $_.name, $_.digest }
  sha256 "9fca617f42d23a68b512f434000096b250a3dd40ea3df9036955ef3789de7eda"

  url "https://github.com/haplopeart/PS7_ISE/releases/download/v#{version}/PS7ISE-#{version}-osx-arm64.dmg"
  name "PS7 ISE"
  desc "PowerShell 7 script editor and console that hosts the PowerShell 7 engine itself"
  homepage "https://github.com/haplopeart/PS7_ISE"

  livecheck do
    url :stable
    strategy :github_latest
  end

  # One payload, for Apple Silicon: CI builds macOS on an arm64 runner and the front end is not portable.
  depends_on arch: :arm64
  # The floor is the bundle's own LSMinimumSystemVersion (build.ps1, Build-MacBundle), not a measured one:
  # nothing older than macOS 15 has run this build.
  depends_on macos: ">= :monterey"

  app "PS7 ISE.app"

  caveats <<~EOS
    PS7 ISE is unsigned and unnotarised - a Developer ID is a purchase the project has not made - so
    Gatekeeper refuses the first run. Clear the quarantine flag once:
      xattr -dr com.apple.quarantine "/Applications/PS7 ISE.app"

    Background jobs (Start-Job and friends) need one more command, run once, with a PowerShell 7
    installed under Microsoft's licence present:
      sudo "/Applications/PS7 ISE.app/Contents/MacOS/enable-jobs.sh"
  EOS
end
