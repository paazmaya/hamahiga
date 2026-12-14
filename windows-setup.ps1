# MP4 Stream Optimizer - Windows Build Setup
# PowerShell script using winget or scoop for dependency installation
# Run as Administrator

Write-Host "=== MP4 Stream Optimizer - Windows Setup ===" -ForegroundColor Cyan
Write-Host ""

# Check if running as Administrator
$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "❌ ERROR: This script must be run as Administrator" -ForegroundColor Red
    exit 1
}

# Step 1: Detect package manager preference
Write-Host "Step 1: Detecting package manager..." -ForegroundColor Yellow

$hasWinget = Get-Command winget -ErrorAction SilentlyContinue
$hasScoop = Get-Command scoop -ErrorAction SilentlyContinue
$hasChoco = Get-Command choco -ErrorAction SilentlyContinue

$packageManager = $null

if ($hasWinget) {
    Write-Host "✅ winget detected" -ForegroundColor Green
    $packageManager = "winget"
} elseif ($hasScoop) {
    Write-Host "✅ scoop detected" -ForegroundColor Green
    $packageManager = "scoop"
} elseif ($hasChoco) {
    Write-Host "✅ chocolatey detected" -ForegroundColor Green
    $packageManager = "choco"
} else {
    Write-Host "No package manager found. Installing winget..." -ForegroundColor Yellow
    # winget comes with Windows 11, but try to install for older versions
    try {
        Add-AppxPackage -RegisterByFamilyName -MainPackage
        $packageManager = "winget"
        Write-Host "✅ winget installed" -ForegroundColor Green
    } catch {
        Write-Host "Installing scoop as fallback..." -ForegroundColor Cyan
        Set-ExecutionPolicy -ExecutionPolicy RemoteSigned -Scope CurrentUser -Force
        iex "& {$(irm get.scoop.sh)}"
        $packageManager = "scoop"
        Write-Host "✅ scoop installed" -ForegroundColor Green
    }
}

# Step 2: Install Rust
Write-Host ""
Write-Host "Step 2: Installing Rust..." -ForegroundColor Yellow

if (Get-Command rustc -ErrorAction SilentlyContinue) {
    Write-Host "✅ Rust already installed: $(rustc --version)" -ForegroundColor Green
} else {
    Write-Host "📥 Installing Rust via $packageManager..." -ForegroundColor Cyan
    
    switch ($packageManager) {
        "winget" {
            winget install Rustlang.Rust.MSVC -e --silent
        }
        "scoop" {
            scoop install rust
        }
        "choco" {
            choco install rust-msvc -y --no-progress
        }
    }
    
    # Refresh PATH
    $env:Path = [System.Environment]::GetEnvironmentVariable("Path","Machine") + ";" + [System.Environment]::GetEnvironmentVariable("Path","User")
    Write-Host "✅ Rust installed" -ForegroundColor Green
}

# Step 3: Install build tools
Write-Host ""
Write-Host "Step 3: Installing build dependencies..." -ForegroundColor Yellow

$tools = @()

# LLVM/Clang
if (Get-Command clang -ErrorAction SilentlyContinue) {
    Write-Host "✅ LLVM/Clang already installed" -ForegroundColor Green
} else {
    Write-Host "📥 Installing LLVM..." -ForegroundColor Cyan
    
    switch ($packageManager) {
        "winget" {
            winget install LLVM.LLVM -e --silent
        }
        "scoop" {
            scoop install llvm
        }
        "choco" {
            choco install llvm -y --no-progress
        }
    }
    Write-Host "✅ LLVM installed" -ForegroundColor Green
}

# pkg-config
if (Get-Command pkg-config -ErrorAction SilentlyContinue) {
    Write-Host "✅ pkg-config already installed" -ForegroundColor Green
} else {
    Write-Host "📥 Installing pkg-config..." -ForegroundColor Cyan
    
    switch ($packageManager) {
        "winget" {
            winget install pkgconfiglite.pkgconfiglite -e --silent
        }
        "scoop" {
            scoop install pkg-config
        }
        "choco" {
            choco install pkgconfiglite -y --no-progress
        }
    }
    Write-Host "✅ pkg-config installed" -ForegroundColor Green
}

# Step 4: Download pre-built native libraries
Write-Host ""
Write-Host "Step 4: Downloading native libraries..." -ForegroundColor Yellow

$libDir = "$env:USERPROFILE\.cargo\mp4-libs"
New-Item -ItemType Directory -Path $libDir -Force | Out-Null

# FFmpeg pre-built (shared build with headers and import libraries)
# Per https://github.com/zmwangx/rust-ffmpeg/wiki/Notes-on-building:
# Set FFMPEG_DIR to the directory containing 'include' and 'lib', and add 'bin' to PATH
$ffmpegDir = "$libDir\ffmpeg"
$ffmpegZip = "$libDir\ffmpeg.zip"

if (-not (Test-Path "$ffmpegDir\lib\avformat.lib")) {
    Write-Host "📥 Downloading FFmpeg shared libraries (with headers)..." -ForegroundColor Cyan
    $ffmpegUrl = "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-lgpl-shared.zip"
    
    try {
        $ProgressPreference = 'SilentlyContinue'
        Invoke-WebRequest -Uri $ffmpegUrl -OutFile $ffmpegZip -TimeoutSec 300
        
        Write-Host "📦 Extracting FFmpeg..." -ForegroundColor Cyan
        Expand-Archive -Path $ffmpegZip -DestinationPath $libDir -Force
        
        # Rename to consistent path
        Get-ChildItem -Path $libDir -Filter "ffmpeg-*" -Directory | 
            Rename-Item -NewName "ffmpeg" -Force
        
        Remove-Item $ffmpegZip -Force
        Write-Host "✅ FFmpeg libraries ready" -ForegroundColor Green
    } catch {
        Write-Host "⚠️  Could not download FFmpeg: $_" -ForegroundColor Yellow
        Write-Host "   Manual: Download shared build from https://github.com/BtbN/FFmpeg-Builds" -ForegroundColor Gray
    }
} else {
    Write-Host "✅ FFmpeg libraries already present" -ForegroundColor Green
}

$env:FFMPEG_DIR = $ffmpegDir
if (Test-Path "C:\Program Files\LLVM\bin") {
    $env:LIBCLANG_PATH = "C:\Program Files\LLVM\bin"
}
if (Test-Path "$ffmpegDir\bin") {
    $env:Path = "$ffmpegDir\bin;$env:Path"
}

# GPAC pre-built (optional)
Write-Host ""
$buildGPAC = Read-Host "Build with GPAC support? (y/n)"

if ($buildGPAC -eq "y") {
    $gpacDir = "$libDir\gpac"
    $gpacZip = "$libDir\gpac.zip"
    
    if (-not (Test-Path "$gpacDir\lib\libgpac.lib")) {
        Write-Host "📥 Downloading GPAC libraries..." -ForegroundColor Cyan
        $gpacUrl = "https://github.com/gpac/gpac/releases/download/latest/gpac_static_libs_win64.zip"
        
        try {
            $ProgressPreference = 'SilentlyContinue'
            Invoke-WebRequest -Uri $gpacUrl -OutFile $gpacZip -TimeoutSec 300
            
            Write-Host "📦 Extracting GPAC..." -ForegroundColor Cyan
            Expand-Archive -Path $gpacZip -DestinationPath $gpacDir -Force
            
            Remove-Item $gpacZip -Force
            Write-Host "✅ GPAC libraries ready" -ForegroundColor Green
        } catch {
            Write-Host "⚠️  Could not download GPAC: $_" -ForegroundColor Yellow
            Write-Host "   Manual: Download from https://github.com/gpac/gpac/releases" -ForegroundColor Gray
        }
    } else {
        Write-Host "✅ GPAC libraries already present" -ForegroundColor Green
    }
    if (Test-Path "$gpacDir\lib") {
        $env:GPAC_DIR = $gpacDir
    }
} else {
    Write-Host "⏭️  Building without GPAC (FFmpeg-only mode)" -ForegroundColor Gray
}

# Step 5: Refresh environment
Write-Host ""
Write-Host "Step 5: Refreshing environment..." -ForegroundColor Yellow

$env:Path = [System.Environment]::GetEnvironmentVariable("Path","Machine") + ";" + [System.Environment]::GetEnvironmentVariable("Path","User")
Write-Host "✅ Environment variables loaded" -ForegroundColor Green

# Step 6: Build project
Write-Host ""
Write-Host "Step 6: Building Rust project..." -ForegroundColor Yellow

if (Test-Path "Cargo.toml") {
    Write-Host "📦 Compiling in release mode..." -ForegroundColor Cyan
    Write-Host "   (This may take 3-5 minutes on first build)" -ForegroundColor Gray
    Write-Host ""
    
    $cargoArgs = @("build", "--release")
    if ($env:GPAC_DIR) {
        $cargoArgs += @("--features", "static-gpac")
    }
    cargo @cargoArgs
    
    if ($LASTEXITCODE -eq 0) {
        $binaryPath = "target\release\hamahiga.exe"
        $binarySize = [math]::Round((Get-Item $binaryPath).Length / 1MB, 2)
        if (Test-Path "$ffmpegDir\bin") {
            Copy-Item "$ffmpegDir\bin\*.dll" "target\release\" -Force
        }
        
        Write-Host ""
        Write-Host "✅ Build successful!" -ForegroundColor Green
        Write-Host "   Binary: $binaryPath" -ForegroundColor Cyan
        Write-Host "   Size: $binarySize MB" -ForegroundColor Gray
        Write-Host ""
        Write-Host "📋 Usage:" -ForegroundColor Cyan
        Write-Host "   .\target\release\hamahiga.exe analyze video.mp4" -ForegroundColor White
        Write-Host "   .\target\release\hamahiga.exe optimize video.mp4 -o out.mp4" -ForegroundColor White
    } else {
        Write-Host ""
        Write-Host "❌ Build failed. Check error messages above." -ForegroundColor Red
        Write-Host ""
        Write-Host "Troubleshooting:" -ForegroundColor Yellow
        Write-Host "  - Verify LLVM/pkg-config installed: llvm-config --version" -ForegroundColor Gray
        Write-Host "  - Check lib directory: $libDir" -ForegroundColor Gray
        Write-Host "  - Try: cargo clean && cargo build --release" -ForegroundColor Gray
        exit 1
    }
} else {
    Write-Host "❌ Cargo.toml not found." -ForegroundColor Red
    Write-Host "   Run from project directory containing Cargo.toml" -ForegroundColor Gray
    exit 1
}

# Step 7: Verify the build toolchain
Write-Host ""
Write-Host "Step 7: Verifying setup..." -ForegroundColor Yellow

$checks = @(
    @{ Name = "Rust"; Cmd = "rustc"; Args = "--version" },
    @{ Name = "Cargo"; Cmd = "cargo"; Args = "--version" },
    @{ Name = "LLVM"; Cmd = "clang"; Args = "--version" }
)

foreach ($check in $checks) {
    $installed = Get-Command $check.Cmd -ErrorAction SilentlyContinue
    if ($installed) {
        $version = & $check.Cmd $check.Args 2>&1 | Select-Object -First 1
        Write-Host "✅ $($check.Name): $version" -ForegroundColor Green
    } else {
        Write-Host "⏭️  $($check.Name): Not in PATH (optional)" -ForegroundColor Gray
    }
}

Write-Host ""
Write-Host "=== Setup Complete ===" -ForegroundColor Green
Write-Host ""
Write-Host "📦 Package Manager Used: $packageManager" -ForegroundColor Cyan
Write-Host "📚 Library Location: $libDir" -ForegroundColor Cyan
Write-Host ""
Write-Host "💡 Notes:" -ForegroundColor Cyan
Write-Host "   - No ffmpeg.exe or MP4Box.exe is required at runtime" -ForegroundColor Gray
Write-Host "   - FFmpeg DLLs are copied beside the dynamically linked executable" -ForegroundColor Gray
Write-Host "   - Restart terminal to ensure all PATH updates" -ForegroundColor Gray
Write-Host ""