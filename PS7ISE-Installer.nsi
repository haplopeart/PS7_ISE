; PS7 ISE installer - TEST BUILD (Test branch): packages the PowerShell 7.7.1 engine
; Build with: .\build.ps1 -SelfContained -OutDir dist-setup -Installer -SkipVersionBump
; Target: C:\Program Files\HCW\PS7ISE-Test
;
; Everything that could collide with a normal install is named differently here: the install
; folder, the Add/Remove Programs key, the shortcuts and the output file, so this installer goes
; in beside a 7.6.11 install instead of on top of it.

; General settings
Name "PS7 ISE (PowerShell 7.7.1 engine)"
OutFile "PS7ISE-Test-Setup.exe"
InstallDir "$PROGRAMFILES64\HCW\PS7ISE-Test"
RequestExecutionLevel admin

; Modern UI
!include "MUI2.nsh"

; The folder to package. `makensis /DPAYLOAD=dist-setup` overrides it; `-Installer` in build.ps1
; passes the folder it has just built.
!ifndef PAYLOAD
  !define PAYLOAD "dist"
!endif

; Version to report in Add/Remove Programs and in the installer's own version resource, so a user
; or a tool can see which build is installed without opening the exe's Properties sheet.
;
; The front end's number is the one in Cargo.toml, and `build.ps1` raises its third digit on every
; rebuild, so the two are kept in step by building the installer through the script
; (`.\build.ps1 -SelfContained -OutDir dist-setup -Installer`), which hands the current number to
; makensis. The value written here is the fallback for a plain `makensis PS7ISE-Installer.nsi`, and
; is only ever cosmetic - a stale one changes what Add/Remove Programs says, never what gets
; installed. Keep it equal to Cargo.toml at a release, which is also when Cargo.toml is set.
!ifndef VERSION
  !define VERSION "2.1.0"
!endif

; The installer's own version resource, so Explorer's Properties sheet on PS7ISE-Test-Setup.exe says
; the same number as the title bar of the program inside it rather than nothing at all. NSIS
; insists on four numbers for VIProductVersion, unlike the three the front end carries, so the
; fourth is written down rather than guessed at by the tool.
!define FILEVERSION "${VERSION}.0"
VIProductVersion "${FILEVERSION}"
VIAddVersionKey /LANG=1033 "CompanyName" "HCW"
VIAddVersionKey /LANG=1033 "FileDescription" "PS7 ISE test installer - PowerShell 7.7.1 engine"
VIAddVersionKey /LANG=1033 "FileVersion" "${FILEVERSION}"
VIAddVersionKey /LANG=1033 "ProductName" "PS7 ISE (PowerShell 7.7.1 engine)"
VIAddVersionKey /LANG=1033 "ProductVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "MIT"

; Interface
!define MUI_ABORTWARNING
!define MUI_ICON "assets\ps7ise.ico"
!define MUI_UNICON "assets\ps7ise.ico"

; Pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Language
!insertmacro MUI_LANGUAGE "English"

; Main section
Section "Install"
    SetOutPath $INSTDIR

    ; Copy the whole payload: the front-end, the engine, the PowerShell assemblies, the
    ; modules, and - in the build this installer ships - the .NET runtime itself.
    ;
    ; The payload defaults to dist but is overridable so the release can package a
    ; self-contained build without turning the repository's dist into one:
    ;   .\build.ps1 -SelfContained -OutDir dist-setup -Installer
    ;
    ; Nothing is filtered out. hostfxr.dll and hostpolicy.dll stay in: a self-contained
    ; payload needs them, and build.ps1 only strips them from a framework-dependent one.
    File /r "${PAYLOAD}\*"

    ; Create a start menu shortcut
    CreateDirectory "$SMPROGRAMS\HCW"
    CreateShortCut "$SMPROGRAMS\HCW\PS7 ISE (PS 7.7.1 Test).lnk" "$INSTDIR\PS7_ISE.exe"

    ; Create a desktop shortcut (optional)
    CreateShortCut "$DESKTOP\PS7 ISE (PS 7.7.1 Test).lnk" "$INSTDIR\PS7_ISE.exe"

    ; Add to PATH so PS7_ISE.exe can be run from anywhere
    ; Only if the user wants it — not adding by default.
    ; Uncomment the lines below if you want PATH to be updated automatically.
    ; Env::AddValue /APPEND "PATH" "$INSTDIR"
    ; Env::AddValue /APPEND "PATH" "$INSTDIR" /MACHINE

    ; Write the install location to the registry for uninstall
    ;
    ; SetRegView 64 because makensis is itself a 32-bit program: left alone, NSIS writes into
    ; HKLM\Software\WOW6432Node, where Add/Remove Programs still finds the entry but a 64-bit
    ; tool enumerating the real Uninstall key does not.
    SetRegView 64

    ; An install by an earlier build of this script left the entry in the 32-bit view; drop it
    ; on upgrade so the same name does not appear twice.
    SetRegView 32
    DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PS7ISE-Test"
    SetRegView 64

    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PS7ISE-Test" \
        "DisplayName" "PS7 ISE (PowerShell 7.7.1 engine)"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PS7ISE-Test" \
        "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PS7ISE-Test" \
        "InstallLocation" "$INSTDIR"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PS7ISE-Test" \
        "Publisher" "HCW"
    WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PS7ISE-Test" \
        "DisplayVersion" "${VERSION}"
    WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PS7ISE-Test" \
        "NoModify" 1
    WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PS7ISE-Test" \
        "NoRepair" 1

    ; Generate the uninstaller
    WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

; Uninstall section
Section "Uninstall"
    ; Take down the program's own files, and leave anything else the folder holds alone.
    ;
    ; `RMDir /r "$INSTDIR"` used to do this, and it is the wrong tool: the install folder is whatever
    ; the user typed on the directory page, so an uninstall running elevated would recursively delete
    ; a folder that has other things in it. What the installer puts here is the payload's top level
    ; plus two folders nothing else creates - Modules and runtimes - so the files at the top level go,
    ; those two trees go, and any other folder the user keeps here is not touched. `RMDir` without
    ; /r then removes the folder itself only once it is empty, and says so if it was not.
    Delete "$INSTDIR\*.*"
    RMDir /r "$INSTDIR\Modules"
    RMDir /r "$INSTDIR\runtimes"
    RMDir "$INSTDIR"
    ; The leftovers sentence is for a person standing at the machine. Silent mode has to stay silent:
    ; winget's and Chocolatey's verification both run `uninstall.exe /S` and wait, and a dialog they
    ; cannot answer is a submission that times out. Leftovers are the normal case once enable-jobs has
    ; copied a job host in, so this is not a corner.
    IfSilent +3
    IfFileExists "$INSTDIR\*.*" 0 +2
        MessageBox MB_OK "PS7 ISE (PowerShell 7.7.1 engine) has been uninstalled.$\r$\n$\r$\nSome files were left in $INSTDIR, so the folder was kept. Delete it if you do not need what is in it."

    ; Remove shortcuts
    Delete "$SMPROGRAMS\HCW\PS7 ISE (PS 7.7.1 Test).lnk"
    RMDir "$SMPROGRAMS\HCW"
    Delete "$DESKTOP\PS7 ISE (PS 7.7.1 Test).lnk"

    ; Remove registry entries. Both views: an install by an older build put the entry in
    ; WOW6432Node, a current one puts it in the native 64-bit key, and whichever this machine
    ; has must go, or the app stays listed in Add/Remove Programs after uninstalling.
    SetRegView 64
    DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PS7ISE-Test"
    SetRegView 32
    DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\PS7ISE-Test"

    ; Remove from PATH if we added it (commented out above, so this is safe)
    ; Env::DeleteValue "PATH" "$INSTDIR"
SectionEnd
