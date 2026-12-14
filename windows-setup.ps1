# MP4 Stream Optimizer - Windows Build Setup
# Uses installed package managers and verifies all downloaded archives before use.

$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest

Write-Host "=== MP4 Stream Optimizer - Windows Setup ===" -ForegroundColor Cyan
Write-Host ""

$projectRoot = (Get-Location).Path
if (-not (Test-Path (Join-Path $projectRoot "Cargo.toml"))) {
    throw "Cargo.toml was not found. Run this script from the repository root."
}

function Install-WithPackageManager {
    param(
        [Parameter(Mandatory)]
        [string] $PackageManager,
        [Parameter(Mandatory)]
        [string[]] $WingetPackages,
        [Parameter(Mandatory)]
        [string[]] $ScoopPackages,
        [Parameter(Mandatory)]
        [string[]] $ChocoPackages
    )

    switch ($PackageManager) {
        "winget" {
            foreach ($package in $WingetPackages) {
                & winget install $package --exact --accept-source-agreements --accept-package-agreements --silent
                if ($LASTEXITCODE -ne 0) {
                    throw "winget failed to install $package"
                }
            }
        }
        "scoop" {
            foreach ($package in $ScoopPackages) {
                & scoop install $package
                if ($LASTEXITCODE -ne 0) {
                    throw "scoop failed to install $package"
                }
            }
        }
        "choco" {
            foreach ($package in $ChocoPackages) {
                & choco install $package --yes --no-progress
                if ($LASTEXITCODE -ne 0) {
                    throw "Chocolatey failed to install $package"
                }
            }
        }
    }
}

Write-Host "Step 1: Detecting installed package manager..." -ForegroundColor Yellow
$packageManager = if (Get-Command winget -ErrorAction SilentlyContinue) {
    "winget"
} elseif (Get-Command scoop -ErrorAction SilentlyContinue) {
    "scoop"
} elseif (Get-Command choco -ErrorAction SilentlyContinue) {
    "choco"
} else {
    throw "Install winget, Scoop, or Chocolatey first. The script intentionally does not execute a remotely downloaded package-manager installer."
}
Write-Host "Using $packageManager" -ForegroundColor Green

Write-Host "Step 2: Checking Rust..." -ForegroundColor Yellow
if (-not (Get-Command rustc -ErrorAction SilentlyContinue)) {
    Install-WithPackageManager `
        -PackageManager $packageManager `
        -WingetPackages @("Rustlang.Rust.MSVC") `
        -ScoopPackages @("rust") `
        -ChocoPackages @("rust-msvc")
}

Write-Host "Step 3: Checking build tools..." -ForegroundColor Yellow
$missingWingetTools = @()
$missingScoopTools = @()
$missingChocoTools = @()
if (-not (Get-Command clang -ErrorAction SilentlyContinue)) {
    $missingWingetTools += "LLVM.LLVM"
    $missingScoopTools += "llvm"
    $missingChocoTools += "llvm"
}
if (-not (Get-Command pkg-config -ErrorAction SilentlyContinue)) {
    $missingWingetTools += "pkgconfiglite.pkgconfiglite"
    $missingScoopTools += "pkg-config"
    $missingChocoTools += "pkgconfiglite"
}
if ($missingWingetTools.Count -gt 0) {
    Install-WithPackageManager `
        -PackageManager $packageManager `
        -WingetPackages $missingWingetTools `
        -ScoopPackages $missingScoopTools `
        -ChocoPackages $missingChocoTools
}

$machinePath = [System.Environment]::GetEnvironmentVariable("Path", "Machine")
$userPath = [System.Environment]::GetEnvironmentVariable("Path", "User")
$env:Path = "$machinePath;$userPath;$env:Path"

Write-Host "Step 4: Installing a verified FFmpeg development build..." -ForegroundColor Yellow
$libDir = Join-Path $env:USERPROFILE ".cargo\mp4-libs"
$ffmpegDir = Join-Path $libDir "ffmpeg"
$ffmpegReleaseTag = "autobuild-2026-02-28-12-59"
$ffmpegArchive = "ffmpeg-n8.0.1-66-g27b8d1a017-win64-lgpl-shared-8.0.zip"
$ffmpegSha256 = "e7b1087c310cf8b91f5467b8ada6d7e47ce26f2777efa2317c7cc271087e5100"
$ffmpegUrl = "https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/$ffmpegReleaseTag/$ffmpegArchive"
$downloadPath = Join-Path $env:TEMP "hamahiga-$ffmpegSha256.zip"
$stagingPath = Join-Path $env:TEMP "hamahiga-ffmpeg-$ffmpegSha256"

Remove-Item $downloadPath -Force -ErrorAction SilentlyContinue
Remove-Item $stagingPath -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $libDir -Force | Out-Null
New-Item -ItemType Directory -Path $stagingPath -Force | Out-Null

try {
    Invoke-WebRequest -Uri $ffmpegUrl -OutFile $downloadPath -UseBasicParsing -TimeoutSec 300
    $actualHash = (Get-FileHash $downloadPath -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($actualHash -ne $ffmpegSha256) {
        throw "FFmpeg SHA-256 mismatch: expected $ffmpegSha256, got $actualHash"
    }

    Expand-Archive -Path $downloadPath -DestinationPath $stagingPath -Force
    $extractedDirectories = @(Get-ChildItem $stagingPath -Directory)
    if ($extractedDirectories.Count -ne 1) {
        throw "FFmpeg archive layout was not the expected single top-level directory."
    }

    $validatedFfmpeg = $extractedDirectories[0].FullName
    foreach ($required in @(
        "include\libavformat\avformat.h",
        "lib\avformat.lib",
        "bin\avformat-*.dll"
    )) {
        if (-not (Test-Path (Join-Path $validatedFfmpeg $required))) {
            throw "Verified FFmpeg archive is missing $required"
        }
    }

    Remove-Item $ffmpegDir -Recurse -Force -ErrorAction SilentlyContinue
    Move-Item $validatedFfmpeg $ffmpegDir
} finally {
    Remove-Item $downloadPath -Force -ErrorAction SilentlyContinue
    Remove-Item $stagingPath -Recurse -Force -ErrorAction SilentlyContinue
}

$env:FFMPEG_DIR = $ffmpegDir
$env:Path = "$ffmpegDir\bin;$env:Path"
Write-Host "Verified FFmpeg ready: $ffmpegDir" -ForegroundColor Green

$buildGPAC = Read-Host "Build with an existing, trusted GPAC installation? (y/n)"
if ($buildGPAC -eq "y") {
    if (-not $env:GPAC_DIR) {
        throw "GPAC_DIR must point to a separately provisioned and trusted GPAC development tree. The script does not download mutable GPAC release assets."
    }
    if (-not (Test-Path (Join-Path $env:GPAC_DIR "lib\libgpac.lib"))) {
        throw "GPAC_DIR does not contain lib\libgpac.lib."
    }
}

Write-Host "Step 5: Building the project..." -ForegroundColor Yellow
$cargoArgs = @("build", "--release", "--locked")
if ($buildGPAC -eq "y") {
    $cargoArgs += @("--features", "static-gpac")
}
& cargo @cargoArgs
if ($LASTEXITCODE -ne 0) {
    throw "Cargo build failed."
}

$binaryPath = "target\release\hamahiga.exe"
$binarySize = [math]::Round((Get-Item $binaryPath).Length / 1MB, 2)
Copy-Item "$ffmpegDir\bin\*.dll" "target\release\" -Force

Write-Host "Build successful: $binaryPath ($binarySize MB)" -ForegroundColor Green
Write-Host "FFmpeg DLLs were copied beside the executable." -ForegroundColor Gray
