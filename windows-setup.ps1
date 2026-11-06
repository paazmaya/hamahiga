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

# Step 4: Install FFmpeg (optional, for runtime use)
Write-Host ""
Write-Host "Step 4: Installing FFmpeg (optional)..." -ForegroundColor Yellow

if (Get-Command ffmpeg -ErrorAction SilentlyContinue) {
    Write-Host "✅ FFmpeg already installed" -ForegroundColor Green
} else {
    $installFFmpeg = Read-Host "Install FFmpeg for runtime? (y/n)"
    if ($installFFmpeg -eq "y") {
        Write-Host "📥 Installing FFmpeg via $packageManager..." -ForegroundColor Cyan
        
        switch ($packageManager) {
            "winget" {
                winget install Gyan.FFmpeg -e --silent
            }
            "scoop" {
                scoop install ffmpeg
            }
            "choco" {
                choco install ffmpeg -y --no-progress
            }
        }
        Write-Host "✅ FFmpeg installed" -ForegroundColor Green
    } else {
        Write-Host "⏭️  Skipping FFmpeg installation" -ForegroundColor Gray
    }
}

# Step 5: Install MP4Box/GPAC (optional)
Write-Host ""
Write-Host "Step 5: Installing MP4Box/GPAC (optional)..." -ForegroundColor Yellow

if (Get-Command MP4Box -ErrorAction SilentlyContinue) {
    Write-Host "✅ MP4Box already installed" -ForegroundColor Green
} else {
    $installGPAC = Read-Host "Install MP4Box for runtime? (y/n)"
    if ($installGPAC -eq "y") {
        Write-Host "📥 Installing GPAC/MP4Box via $packageManager..." -ForegroundColor Cyan
        
        switch ($packageManager) {
            "winget" {
                winget install GPAC.GPAC -e --silent
            }
            "scoop" {
                scoop install gpac
            }
            "choco" {
                choco install gpac -y --no-progress
            }
        }
        Write-Host "✅ GPAC/MP4Box installed" -ForegroundColor Green
    } else {
        Write-Host "⏭️  Skipping MP4Box installation" -ForegroundColor Gray
    }
}

# Step 6: Download pre-built static libraries
Write-Host ""
Write-Host "Step 6: Downloading pre-built static libraries..." -ForegroundColor Yellow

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
} else {
    Write-Host "⏭️  Building without GPAC (FFmpeg-only mode)" -ForegroundColor Gray
}

# Step 7: Create build.rs
Write-Host ""
Write-Host "Step 7: Creating build.rs..." -ForegroundColor Yellow

$buildRsContent = @"
use std::env;

fn main() {
    let user_profile = env::var("USERPROFILE").unwrap();
    let lib_dir = format!("{}\.cargo\mp4-libs", user_profile);
    
    // FFmpeg static libs
    let ffmpeg_lib = format!("{}\ffmpeg\lib", lib_dir);
    println!("cargo:rustc-link-search=native={}", ffmpeg_lib);
    
    // GPAC static libs (if available)
    let gpac_lib = format!("{}\gpac\lib", lib_dir);
    if std::path::Path::new(&gpac_lib).exists() {
        println!("cargo:rustc-link-search=native={}", gpac_lib);
    }
    
    // FFmpeg libraries (must be in order)
    println!("cargo:rustc-link-lib=static=avformat");
    println!("cargo:rustc-link-lib=static=avcodec");
    println!("cargo:rustc-link-lib=static=avutil");
    println!("cargo:rustc-link-lib=static=swscale");
    
    // GPAC (if available)
    if std::path::Path::new(&gpac_lib).exists() {
        println!("cargo:rustc-link-lib=static=gpac");
    }
    
    // Windows system libraries
    println!("cargo:rustc-link-lib=dylib=ws2_32");
    println!("cargo:rustc-link-lib=dylib=winmm");
    println!("cargo:rustc-link-lib=dylib=user32");
    println!("cargo:rustc-link-lib=dylib=ole32");
    println!("cargo:rustc-link-lib=dylib=shell32");
    
    println!("cargo:rerun-if-changed=build.rs");
}
"@

if (Test-Path "build.rs") {
    $backup = Read-Host "Overwrite existing build.rs? (y/n)"
    if ($backup -ne "y") {
        Write-Host "⏭️  Keeping existing build.rs" -ForegroundColor Gray
    } else {
        $buildRsContent | Out-File -FilePath "build.rs" -Encoding UTF8 -Force
        Write-Host "✅ build.rs created" -ForegroundColor Green
    }
} else {
    $buildRsContent | Out-File -FilePath "build.rs" -Encoding UTF8
    Write-Host "✅ build.rs created" -ForegroundColor Green
}

# Step 8: Refresh environment
Write-Host ""
Write-Host "Step 8: Refreshing environment..." -ForegroundColor Yellow

$env:Path = [System.Environment]::GetEnvironmentVariable("Path","Machine") + ";" + [System.Environment]::GetEnvironmentVariable("Path","User")
Write-Host "✅ Environment variables loaded" -ForegroundColor Green

# Step 9: Build project
Write-Host ""
Write-Host "Step 9: Building Rust project..." -ForegroundColor Yellow

if (Test-Path "Cargo.toml") {
    Write-Host "📦 Compiling in release mode..." -ForegroundColor Cyan
    Write-Host "   (This may take 3-5 minutes on first build)" -ForegroundColor Gray
    Write-Host ""
    
    cargo build --release
    
    if ($LASTEXITCODE -eq 0) {
        $binaryPath = "target\release\hamahiga.exe"
        $binarySize = [math]::Round((Get-Item $binaryPath).Length / 1MB, 2)
        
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

# Step 10: Verify installations
Write-Host ""
Write-Host "Step 10: Verifying setup..." -ForegroundColor Yellow

$checks = @(
    @{ Name = "Rust"; Cmd = "rustc"; Args = "--version" },
    @{ Name = "Cargo"; Cmd = "cargo"; Args = "--version" },
    @{ Name = "LLVM"; Cmd = "clang"; Args = "--version" },
    @{ Name = "FFmpeg"; Cmd = "ffmpeg"; Args = "-version" },
    @{ Name = "MP4Box"; Cmd = "MP4Box"; Args = "-version" }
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
Write-Host "   - Binary is fully static; no runtime DLLs needed" -ForegroundColor Gray
Write-Host "   - Can distribute single .exe file independently" -ForegroundColor Gray
Write-Host "   - Restart terminal to ensure all PATH updates" -ForegroundColor Gray
Write-Host ""