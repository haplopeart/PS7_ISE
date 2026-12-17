class Ps7ise < Formula
  desc "PowerShell 7 console and script editor in one window"
  homepage "https://github.com/haplopeart/PS7_ISE"
  url "https://github.com/haplopeart/PS7_ISE/releases/download/v2.3.5/PS7ISE-2.3.5-osx-arm64.tar.gz"
  # SHA256 of the tar.gz (verified against the v2.3.5 release asset).
  sha256 "b1176e58e2ad88cfddf6c8a0d7720c782435c6e8b3562a06473302667f088013"
  license "MIT"
  version "2.3.5"

  depends_on arch: :arm64
  # Ventura (13.0) or newer: the minimum .NET 10 supports on macOS.
  depends_on macos: :ventura

  def install
    # The tarball expands to a directory named PS7ISE-<version>-osx-arm64
    # containing PS7 ISE.app. Install the whole .app bundle into the Cellar.
    app_dir = "PS7 ISE.app"
    prefix.install app_dir

    # Symlink the executable into bin so `ps7ise` is on PATH.
    bin.install_symlink prefix/app_dir/"Contents/MacOS/PS7_ISE" => "ps7ise"
  end

  def caveats
    <<~EOS
      PS7 ISE is unsigned and unnotarised. On first launch you must clear the
      quarantine flag:

        xattr -dr com.apple.quarantine "$(brew --prefix)/opt/ps7ise/PS7 ISE.app"

      Background jobs (Start-Job) require one extra setup step. Run the
      `enable-jobs.sh` script inside the installed bundle, with a PowerShell 7
      (installed under Microsoft's licence) already present:

        "$(brew --prefix)/opt/ps7ise/PS7 ISE.app/Contents/MacOS/enable-jobs.sh"

      The console pane is a prompt line, not a full terminal emulator. PSReadLine
      is not available at the prompt, and cursor keys do not navigate a TUI.
    EOS
  end

  test do
    # The app needs a Wayland session to open a window, which a test runner
    # typically does not provide. Verify the bundle structure and that the
    # executable is a Mach-O ARM64 binary.
    assert_predicate prefix/"PS7 ISE.app", :exist?
    assert_predicate prefix/"PS7 ISE.app/Contents/MacOS/PS7_ISE", :exist?

    # Quote the path: "PS7 ISE.app" contains a space.
    exe = prefix/"PS7 ISE.app/Contents/MacOS/PS7_ISE"
    output = shell_output("file '#{exe}'")
    assert_match "arm64", output
  end
end
