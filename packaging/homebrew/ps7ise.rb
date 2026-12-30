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
    # The tarball extracts raw files (executable + libraries), not a .app bundle.
    # We need to create a proper .app bundle structure.
    exe_path = Dir.glob("**/PS7_ISE").first
    raise "Could not find PS7_ISE executable" unless exe_path

    # Create proper .app bundle structure
    app_name = "PS7_ISE.app"
    app_path = prefix/app_name
    macos_dir = app_path/"Contents/MacOS"
    resources_dir = app_path/"Contents/Resources"
    
    macos_dir.mkpath
    resources_dir.mkpath
    
    # Copy executable to MacOS directory
    FileUtils.cp(exe_path, macos_dir/"PS7_ISE")
    File.chmod(0755, macos_dir/"PS7_ISE")
    
    # Copy ALL files to BOTH MacOS (for engine - files MUST sit next to executable) 
    # AND Resources (for .app bundle completeness)
    # shortcut: nothing reads the Resources copy - the engine looks beside the executable,
    # which is all the .dmg bundle carries too - drop it once a Mac run confirms the bundle
    # still launches; 2.3.5 was hand-tested with it, so it stays until then.
    Dir.glob("**/*").each do |f|
      next if File.directory?(f) || f == exe_path
      next if f.start_with?(".")
      dest_mac = macos_dir/File.basename(f)
      dest_res = resources_dir/File.basename(f)
      FileUtils.cp(f, dest_mac)
      FileUtils.cp(f, dest_res)
    end
    
    # Create Info.plist
    info_plist = <<~PLIST
      <?xml version="1.0" encoding="UTF-8"?>
      <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
      <plist version="1.0">
      <dict>
        <key>CFBundleExecutable</key>
        <string>PS7_ISE</string>
        <key>CFBundleIdentifier</key>
        <string>com.hcw.ps7ise</string>
        <key>CFBundleName</key>
        <string>PS7 ISE</string>
        <key>CFBundleVersion</key>
        <string>#{version}</string>
        <key>CFBundleShortVersionString</key>
        <string>#{version}</string>
        <key>CFBundlePackageType</key>
        <string>APPL</string>
        <key>LSMinimumSystemVersion</key>
        <string>13.0</string>
        <key>NSHighResolutionCapable</key>
        <true/>
      </dict>
      </plist>
    PLIST
    
    File.write(app_path/"Contents/Info.plist", info_plist)
    
    # Symlink the executable into bin
    bin.install_symlink app_path/"Contents/MacOS/PS7_ISE" => "ps7ise"
  end

  def caveats
    <<~EOS
      PS7 ISE is unsigned and unnotarised. On first launch you must clear the
      quarantine flag:

        xattr -dr com.apple.quarantine "$(brew --prefix)/opt/ps7ise/PS7_ISE.app"

      Background jobs (Start-Job) require one extra setup step. Run the
      `enable-jobs.sh` script inside the installed bundle, with a PowerShell 7
      (installed under Microsoft's licence) already present:

        "$(brew --prefix)/opt/ps7ise/PS7_ISE.app/Contents/MacOS/enable-jobs.sh"

      The console pane is a prompt line, not a full terminal emulator. PSReadLine
      is not available at the prompt, and cursor keys do not navigate a TUI.
    EOS
  end

  test do
    # The app needs a window server to open a window, which a test runner
    # typically does not provide. Verify the bundle structure and that the
    # executable is a Mach-O ARM64 binary.
    assert_predicate prefix/"PS7_ISE.app", :exist?
    assert_predicate prefix/"PS7_ISE.app/Contents/MacOS/PS7_ISE", :exist?

    exe = prefix/"PS7_ISE.app/Contents/MacOS/PS7_ISE"
    output = shell_output("file '#{exe}'")
    assert_match "arm64", output
  end
end
