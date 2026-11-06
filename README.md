# hamahiga (浜比嘉)

> MP4 stream optimizer - Make your video files streamable

A command-line tool that analyzes and optimizes MP4/MOV files for progressive streaming by relocating the moov atom to the beginning of the file. This enables videos to start playing before the entire file downloads.

## Core Functionality

1. **MP4 Analysis** (`analyze` command)
   - Parses MP4 atom structure
   - Detects moov/mdat atom positions
   - Determines if file is optimized for streaming
   - Shows file size and structure details
   - Warns about non-standard file extensions

2. **MP4 Optimization** (`optimize` command)
   - Automatically relocates moov atom to file beginning
   - Enables progressive streaming/download
   - Uses FFmpeg's `-movflags faststart` feature
   - Falls back from GPAC to FFmpeg automatically
   - Verifies optimization after completion
   - Skips already-optimized files

## Quick Start

**Analyze a video file:**

```sh
hamahiga analyze video.mp4
```

**Optimize for streaming (automatic moov relocation):**

```sh
hamahiga optimize video.mp4 -o output.mp4
```

**Force FFmpeg (default tries GPAC first):**

```sh
hamahiga optimize video.mp4 -o output.mp4 --use-ffmpeg
```

**Verbose output:**

```sh
hamahiga analyze video.mp4 --verbose
hamahiga optimize video.mp4 -o output.mp4 --verbose
```

## What It Does

MP4 files contain a "moov" atom (metadata) and "mdat" atom (media data). For streaming:

- ✅ **Optimized**: `moov` before `mdat` - video starts playing immediately
- ❌ **Not optimized**: `mdat` before `moov` - entire file must download first

This tool automatically detects and fixes non-streaming MP4 files by moving the moov atom to the beginning.

## Features

- 🔍 **Analyze**: Inspect MP4 atom structure and detect streaming issues
- ⚡ **Optimize**: Automatically relocate moov atom for progressive streaming
- 🛠️ **Multiple backends**: Uses GPAC/MP4Box or FFmpeg (with automatic fallback)
- 📊 **Detailed reports**: Shows file structure, atom positions, and optimization status
- 🎯 **Smart detection**: Skips already-optimized files

## Installation & Setup

See [rust-ffmpeg Notes on building](https://github.com/zmwangx/rust-ffmpeg/wiki/Notes-on-building) and [ffmpeg-next docs](https://docs.rs/ffmpeg-next/latest/ffmpeg_next/) for upstream binding requirements.

### macOS

On macOS, `pkg-config`, FFmpeg (`ffmpeg-full`), and GPAC (`gpac`) are used:

```sh
brew install pkg-config ffmpeg-full gpac
export LDFLAGS="-L/opt/homebrew/opt/ffmpeg-full/lib -L/opt/homebrew/opt/gpac/lib"
export CPPFLAGS="-I/opt/homebrew/opt/ffmpeg-full/include -I/opt/homebrew/opt/gpac/include"
export PKG_CONFIG_PATH="/opt/homebrew/opt/ffmpeg-full/lib/pkgconfig:/opt/homebrew/opt/gpac/lib/pkgconfig"
cargo build --release
```

### Linux (Debian / Ubuntu)

On Debian-based systems, install `clang`, `pkg-config`, FFmpeg, and GPAC development libraries:

```sh
sudo apt install -y \
  clang \
  pkg-config \
  libavcodec-dev \
  libavformat-dev \
  libavutil-dev \
  libswscale-dev \
  libgpac-dev \
  ffmpeg \
  gpac
cargo build --release
```

### Building a Debian (`.deb`) Package via Docker

To build a Linux release binary and `.deb` package inside Docker using Chainguard's Wolfi-based [`cgr.dev/chainguard/rust:latest-dev`](https://images.chainguard.dev/directory/image/rust/overview) image:

```sh
./build-deb-docker.sh
```

The resulting `.deb` package is written to `target/debian/hamahiga_<version>_<arch>.deb`.

### Windows

#### MSVC Toolchain

1. **Install LLVM** (required by `bindgen` / `clang-sys`) and **FFmpeg shared build** (complete with `include` and `lib`):

   ```powershell
   winget install LLVM.LLVM
   winget install BtbN.FFmpeg.LGPL.Shared.8.0
   ```

2. **Configure environment variables**:
   - Add LLVM's `bin` directory to `PATH` or set `LIBCLANG_PATH`:
     ```powershell
     $env:LIBCLANG_PATH = 'C:\Program Files\LLVM\bin'
     ```
   - Set `FFMPEG_DIR` to the FFmpeg directory containing `include` and `lib`:
     ```powershell
     $env:FFMPEG_DIR = 'C:\path\to\ffmpeg-shared'
     ```
   - Add FFmpeg's `bin` directory to `PATH` so runtime DLLs and `ffmpeg.exe` are found.

3. **Build and run the project**:

   ```powershell
   cargo build --release
   .\target\release\hamahiga.exe analyze video.mp4
   .\target\release\hamahiga.exe optimize video.mp4 -o output.mp4
   ```

#### GNU Toolchain (MSYS2)

1. Install MSYS2 and required packages:
   ```sh
   pacman -S mingw-w64-x86_64-toolchain mingw-w64-x86_64-ffmpeg mingw-w64-x86_64-clang
   ```
2. Add `C:\msys64\mingw64\bin` to `PATH` and configure `.cargo/config.toml` if targeting `x86_64-pc-windows-gnu`:
   ```toml
   [target.x86_64-pc-windows-gnu]
   linker = "C:\\msys64\\mingw64\\bin\\gcc.exe"
   ```

### Note About Dependencies

This application links dynamically to FFmpeg libraries (`ffmpeg-next = "9.0.0"`). On Windows, the FFmpeg DLLs must be in your system `PATH` or in the same directory as the executable.

**License Note**: This project is licensed under MIT; FFmpeg is a separate project under LGPL/GPL — see their license at https://ffmpeg.org/legal.html.

## Background for the project name

The name of the project is for honouring the legacy of a certain master from the Ryukyu archipelago who contributed to the martial arts that we today know as **karate** and **ryukyu kobujutsu**.

[Read more about why these martial arts are important for me at `karatejukka.fi`.](https://karatejukka.fi)

## How Rust Uses Static FFmpeg/GPAC

Three integration approaches:

1. High-Level Rust Bindings (ffmpeg-next crate)

Safe abstractions over C libraries
Some performance overhead
Used in FfmpegOptimizer::optimize_rust_bindings()
Requires feature flag: ffmpeg_full

2. Direct C Bindings (ffmpeg_sys_next)

Unsafe raw FFI calls
Maximum performance
Low overhead
Used via optimize_c() functions

3. Subprocess Fallback

Spawns external ffmpeg/MP4Box processes
Used when Rust bindings unavailable
Simplest but slowest

## Build

Default (safe Rust bindings)

```sh
cargo build --release
```

Direct C bindings (faster)

```sh
cargo build --release --features ffmpeg-sys
```

Both modes available at runtime:

```sh
hamahiga optimize video.mp4 # Uses Rust bindings
hamahiga optimize video.mp4 --use-c-bindings # Uses C bindings
```

## Powershell script helper

Powershell script uses **winget/scoop first**, with fallback to chocolatey.

**Package Manager Detection:**

- Auto-detects winget → scoop → choco (in preference order)
- Installs scoop if nothing found
- Winget is default on Windows 11+

**Installation comparison:**

| Tool       | Install                             | Speed | Pre-installed   |
| ---------- | ----------------------------------- | ----- | --------------- |
| **winget** | `winget install Rustlang.Rust.MSVC` | Fast  | Windows 11+     |
| **scoop**  | `scoop install rust`                | Fast  | User-level only |
| **choco**  | `choco install rust-msvc`           | Slow  | Legacy          |

**Usage:**

```powershell
# Just run the script
.\windows-setup.ps1

# Prompts for optional components (FFmpeg, MP4Box)
# Auto-detects best package manager
# Downloads static libs
# Builds binary
```

**Advantages:**

- ✅ No admin needed for scoop (user-level install)
- ✅ Faster than Chocolatey
- ✅ Modern package managers on Windows
- ✅ Interactive prompts for optional deps
- ✅ Single ~60MB static binary output

## License

Licensed under [the MIT license](LICENSE).

Copyright (c) [Juga Paazmaya](https://paazmaya.fi) <paazmaya@yahoo.com>
