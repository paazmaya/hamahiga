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
   - Uses native libgpac APIs or FFmpeg's libavformat API
   - Falls back from GPAC to FFmpeg in-process
   - Never invokes `MP4Box`, `ffmpeg`, or another media CLI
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
- 🛠️ **Multiple native backends**: Uses libgpac or FFmpeg libraries with in-process fallback
- 📊 **Detailed reports**: Shows file structure, atom positions, and optimization status
- 🎯 **Smart detection**: Skips already-optimized files

## Installation & Setup

The build uses the [`ffmpeg-sys-next`](https://docs.rs/ffmpeg-sys-next/latest/ffmpeg_sys_next/) low-level bindings and requires FFmpeg headers/libraries plus `bindgen`'s Clang dependency.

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
  libgpac-dev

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
   - Add FFmpeg's `bin` directory to `PATH` or place its DLLs beside `hamahiga.exe`.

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

This application links directly to FFmpeg and, when detected at build time, GPAC libraries. The default build may dynamically link native libraries. No FFmpeg or GPAC command-line executable is required at runtime. On Windows, dynamically linked FFmpeg/GPAC DLLs must be in `PATH` or beside `hamahiga.exe`.

**License Note**: This project is licensed under MIT; FFmpeg is a separate project under LGPL/GPL — see their license at https://ffmpeg.org/legal.html.

## Background for the project name

The name of the project is for honouring the legacy of a certain master from the Ryukyu archipelago who contributed to the martial arts that we today know as **karate** and **ryukyu kobujutsu**.

[Read more about why these martial arts are important for me at `karatejukka.fi`.](https://karatejukka.fi)

## Native FFmpeg/GPAC backends

The GPAC path opens and rewrites the ISO BMFF file directly, applies the requested interleave interval, and writes a streamable output without launching MP4Box. The FFmpeg path uses raw `ffmpeg-sys-next` bindings to stream-copy packets through libavformat and request MP4 fast-start muxing.

`--use-ffmpeg` selects FFmpeg directly. Otherwise optimization uses GPAC first and falls back to FFmpeg in-process if GPAC is unavailable or fails. The former `--use-c-bindings` option was removed because direct native bindings are now the only mode.

## Build and linkage

```sh
# Dynamic native libraries
cargo build --release

# Prefer static FFmpeg and GPAC archives
cargo build --release --features static-native

# Select static archives independently
cargo build --release --features static-ffmpeg
cargo build --release --features static-gpac

# Build an FFmpeg-only binary when libgpac should not be linked or loaded
HAMAHIGA_DISABLE_GPAC=1 cargo build --release
```

The static features require complete static archives and their transitive dependencies. When a static GPAC graph is incomplete, its build-time probe falls back to a validated dynamic libgpac; selecting `static-ffmpeg` requires a complete FFmpeg static dependency graph.

## Tests and coverage

Run the complete test suite with nextest:

```sh
cargo nextest run --workspace --profile ci
```

LLVM source coverage is measured by `cargo-llvm-cov` and enforced at 100% line
coverage. The nightly toolchain is used so that failure-only FFmpeg/GPAC FFI
glue, which cannot be reached without inducing native-library failures, can be
excluded from instrumentation while the real backends remain exercised by the
integration fixture.

```sh
rustup toolchain install nightly --profile minimal --component llvm-tools-preview
HAMAHIGA_DISABLE_GPAC=1 cargo +nightly llvm-cov nextest \
  --profile ci \
  --workspace \
  --fail-under-lines 100 \
  --cobertura \
  --output-path unit-coverage.xml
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

# Locates or downloads native FFmpeg/GPAC development libraries
# Auto-detects best package manager
# Builds binary
```

**Advantages:**

- ✅ No admin needed for scoop (user-level install)
- ✅ Faster than Chocolatey
- ✅ Modern package managers on Windows
- ✅ Interactive prompts for native library support
- ✅ Selectable static or dynamic native linkage
- ✅ No FFmpeg or MP4Box executable required at runtime

## License

Licensed under [the MIT license](LICENSE).

Copyright (c) [Juga Paazmaya](https://paazmaya.fi) <paazmaya@yahoo.com>
