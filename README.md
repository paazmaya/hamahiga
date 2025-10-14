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

### Windows

1. **Install FFmpeg 7.1 LGPL Shared** (required for the binary to run):

   ```powershell
   winget install BtbN.FFmpeg.LGPL.Shared.7.1
   ```

2. **Build the project**:

   ```powershell
   cargo build --release
   ```

3. **Run the application**:

   ```powershell
   # Option 1: Use the helper script (automatically sets PATH)
   .\run.ps1 analyze video.mp4
   .\run.ps1 optimize video.mp4 -o output.mp4

   # Option 2: Add FFmpeg to PATH manually and run directly
   .\target\release\hamahiga.exe analyze video.mp4
   ```

### Note About Dependencies

This application links dynamically to FFmpeg 7.1 libraries. The FFmpeg DLLs must be in your system PATH or in the same directory as the executable. The helper script `run.ps1` automatically configures the PATH for you.

**License Note**: This project is licensed under MIT/GPL-3.0-or-later; FFmpeg is a separate project under LGPL/GPL — see their license at https://ffmpeg.org/legal.html.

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
