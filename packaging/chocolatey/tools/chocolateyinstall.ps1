$ErrorActionPreference = 'Stop'

# The same file the release page attaches, checksummed: Chocolatey moderation rejects a package that
# downloads a binary without verifying it, and a GitHub release asset is mutable until the release is
# frozen, so the sum is the only thing that says this is the file that was reviewed.
$packageName = 'ps7ise'
$url64       = 'https://github.com/haplopeart/PS7_ISE/releases/download/v2.3.1/PS7ISE-2.3.1-win-x64-Setup.exe'
$checksum64  = '5ca5ad612a6166ef18c521b2280ce6fde45902c1f2908c028d1e8fcc57ad422e'

Install-ChocolateyPackage -PackageName $packageName `
                          -FileType 'exe' `
                          -SilentArgs '/S' `
                          -Url64bit $url64 `
                          -Checksum64 $checksum64 `
                          -ChecksumType64 'sha256' `
                          -ValidExitCodes @(0)
