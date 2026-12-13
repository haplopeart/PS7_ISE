class ps7ise-test < Formula
  # PS7 ISE Test — the Homebrew formula for the macOS Apple Silicon build.
  #
  # The release publishes `ps7ise-test-<version>-osx-arm64.dmg` and a matching tarball.
  # This formula uses the tarball (simpler, no mount step) and installs the
  # `.app` bundle into the standard Cellar prefix, then symlinks the executable.
  #
  # Bundle identifier is `com.hcw.ps7ise.test-test` so it coexists with any future Store
  # or signed distribution. The app is unsigned and unnotarised; the user must
  # clear quarantine on first launch:
  #
  #   xattr -dr com.apple.quarantine "$(brew --prefix)/opt/ps7ise-test/PS7 ISE Test.app"
  #
  # The `enable-jobs` script in the bundle runs the engine's own job-host setup
  # and needs a PowerShell 7 installed under Microsoft's licence present.
  #
  # This formula is for the `release` flavour. The Test branch ships a separate
  # `ps7ise-test-test` formula with a different bundle identifier and install path.

  homepage "https://github.com/haplopeart/PS7_ISE"
  url "https://github.com/haplopeart/PS7_ISE/releases/download/v2.4.5/ps7ise-test-2.4.5-osx-arm64.tar.gz"
  sha256 "9f37c0b918c2ac8785375855de49b50710948f9254107eda522c5c20541bc9f1"
  license "MIT"
  version "2.4.5"

  depends_on arch: :arm64
  depends_on macos: :>= :ventura # 13.0+, the minimum .NET 10 supports on macOS

  def install
    # The tarball expands to a directory named ps7ise-test-<version>-osx-arm64
    # containing PS7 ISE Test.app. Install the whole .app bundle into the Cellar.
    app_dir = "PS7 ISE Test.app"
    prefix.install app_dir

    # Symlink the executable into bin so `ps7ise-test` is on PATH
    bin.install_symlink prefix/app_dir/"Contents/MacOS/PS7_ISE" => "ps7ise-test"
  end

  def caveats
    <<~EOS
      PS7 ISE Test is unsigned and unnotarised. On first launch you must clear the
      quarantine flag:

        xattr -dr com.apple.quarantine "$(brew --prefix)/opt/ps7ise-test/PS7 ISE Test.app"

      Background jobs (Start-Job) require one extra setup step. Run the
      `enable-jobs.sh` script inside the installed bundle, with a PowerShell 7
      (installed under Microsoft's licence) already present:

        "$(brew --prefix)/opt/ps7ise-test/PS7 ISE Test.app/Contents/MacOS/enable-jobs.sh"

      The console pane is a prompt line, not a full terminal emulator. PSReadLine
      is not available at the prompt, and cursor keys do not navigate a TUI.
    EOS
  end

  test do
    # The app needs a Wayland session to open a window, which a test runner
    # typically does not provide. We verify the bundle structure and that the
    # executable is a Mach-O ARM64 binary.
    assert_predicate prefix/"PS7 ISE Test.app", :exist?
    assert_predicate prefix/"PS7 ISE Test.app/Contents/MacOS/PS7_ISE", :exist?

    # Verify ARM64 architecture
    output = shell_output("file #{prefix}/PS7 ISE Test.app/Contents/MacOS/PS7_ISE")
    assert_match "Mach-O 64-bit executable arm64", output
  end
end
