<# 
.SYNOPSIS
    Build and push the PS7 ISE Chocolatey package to the community repository.

.DESCRIPTION
    This script packs the .nupkg from packaging/chocolatey/ and pushes it to 
    chocolatey.org using choco.exe. Requires a Chocolatey API key.

.PREREQUISITES
    - choco.exe on PATH (Chocolatey CLI)
    - A Chocolatey API key from https://community.chocolatey.org/account/apikey, either as -ApiKey or in the
  gitignored .apikey file next to this script, which is read automatically
    - The current release must already be published on GitHub (so the asset URL exists)

.PARAMETER ApiKey
    Your Chocolatey API key. If not provided, will prompt securely.

.PARAMETER Source
    The Chocolatey source to push to. Defaults to 'https://push.chocolatey.org/'.

.EXAMPLE
    .\push-chocolatey.ps1 -ApiKey "your-api-key-here"

.EXAMPLE
    .\push-chocolatey.ps1  # Will prompt for API key
#>

[CmdletBinding()]
param(
    [Parameter(Mandatory=$false)]
    [string]$ApiKey,

    [Parameter(Mandatory=$false)]
    [string]$Source = 'https://push.chocolatey.org/'
)

$ErrorActionPreference = 'Stop'

# Determine paths
$repoRoot = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
$chocoDir = Join-Path $repoRoot 'packaging\chocolatey'
$nuspec   = Join-Path $chocoDir 'ps7ise.nuspec'

if (-not (Test-Path $nuspec)) {
    Write-Error "nuspec not found at $nuspec"
    exit 1
}

# Check for choco.exe
$chocoExe = Get-Command choco.exe -ErrorAction SilentlyContinue
if (-not $chocoExe) {
    Write-Error "choco.exe not found on PATH. Install Chocolatey CLI first."
    exit 1
}

# Get API key: the parameter, else the local .apikey file (gitignored - never commit a key), else prompt
if (-not $ApiKey) {
    $keyFile = Join-Path $PSScriptRoot '.apikey'
    if (Test-Path $keyFile) {
        $ApiKey = (Get-Content $keyFile -Raw).Trim()
        Write-Host "Using API key from $keyFile" -ForegroundColor DarkGray
    } else {
        $ApiKey = Read-Host "Enter your Chocolatey API key" -AsSecureString
        $ApiKey = [System.Runtime.InteropServices.Marshal]::PtrToStringAuto(
            [System.Runtime.InteropServices.Marshal]::SecureStringToBSTR($ApiKey)
        )
    }
}

Write-Host "Packing $nuspec..." -ForegroundColor Cyan
$packResult = & choco.exe pack $nuspec --output-directory $chocoDir 2>&1
$packResult
if ($LASTEXITCODE -ne 0) {
    Write-Error "choco pack failed"
    exit $LASTEXITCODE
}

# Find the generated .nupkg
$nupkg = Get-ChildItem $chocoDir -Filter 'ps7ise.*.nupkg' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if (-not $nupkg) {
    Write-Error "No .nupkg found in $chocoDir after pack"
    exit 1
}

Write-Host "Found package: $($nupkg.Name)" -ForegroundColor Green

# Verify the package contents briefly
Write-Host "Verifying package contents..." -ForegroundColor Cyan
& choco.exe list --local-only --source $chocoDir --exact --id ps7ise 2>&1

Write-Host "Pushing to $Source..." -ForegroundColor Cyan
$pushResult = & choco.exe push $nupkg.FullName --source $Source --api-key $ApiKey 2>&1
$pushResult
if ($LASTEXITCODE -ne 0) {
    Write-Error "choco push failed"
    exit $LASTEXITCODE
}

Write-Host "Push succeeded! Package will enter moderation queue." -ForegroundColor Green
Write-Host "Track status at: https://community.chocolatey.org/packages/ps7ise" -ForegroundColor Cyan