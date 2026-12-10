$ErrorActionPreference = 'Stop'

# Run the uninstaller the installer registered, rather than deleting files: the installer's own section is
# what knows which files belong to the application and which ones the user left in the folder.
$key = Get-UninstallRegistryKey -SoftwareName 'PS7 ISE' | Select-Object -First 1
if (-not $key) {
    Write-Warning 'PS7 ISE has no Add/Remove Programs entry - it is not installed, or it was installed by hand.'
    return
}

Uninstall-ChocolateyPackage -PackageName 'ps7ise' `
                            -FileType 'exe' `
                            -SilentArgs '/S' `
                            -File $key.UninstallString `
                            -ValidExitCodes @(0)
