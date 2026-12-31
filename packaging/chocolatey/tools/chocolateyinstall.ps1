$ErrorActionPreference = 'Stop'

# The same file the release page attaches, checksummed: Chocolatey moderation rejects a package that
# downloads a binary without verifying it, and a GitHub release asset is mutable until the release is
# frozen, so the sum is the only thing that says this is the file that was reviewed.
$packageName = 'ps7ise'
$url64       = 'https://github.com/haplopeart/PS7_ISE/releases/download/v2.3.5/PS7ISE-2.3.5-win-x64-Setup.exe'
$checksum64  = '6c768e5c42e38c7e4c53f964971a7b96c14da39560ce4947c358f8aa596edd72'

Install-ChocolateyPackage -PackageName $packageName `
                          -FileType 'exe' `
                          -SilentArgs '/S' `
                          -Url64bit $url64 `
                          -Checksum64 $checksum64 `
                          -ChecksumType64 'sha256' `
                          -ValidExitCodes @(0)
