# hamahiga (浜比嘉)

> MP4 stream optimizer - Make your video files streamable

A command-line tool that analyzes and optimizes MP4/MOV files for progressive streaming by relocating the moov atom to the beginning of the file. This enables videos to start playing before the entire file downloads.

![Atom arrow](./icon.png)

## Background for the project name

The name of the project is for honouring the legacy of a certain master from the Ryukyu archipelago who contributed to the martial arts that we today know as **karate** and **ryukyu kobujutsu**.

[Read more about why these martial arts are important for me at `karatejukka.fi`.](https://karatejukka.fi)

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
   - Verifies fast-start layout and track and chapter preservation before publishing a remux
   - Copies already-optimized files without re-encoding

## Quick Start

**Analyze a video file:**

```sh
hamahiga analyze video.mp4
```

**Optimize for streaming (automatic moov relocation):**

```sh
hamahiga optimize video.mp4 -o output.mp4
```

The output must not already exist. To replace an existing file after reviewing it,
pass `--force`:

```sh
hamahiga optimize video.mp4 -o output.mp4 --force
```

Optimization writes into a private directory next to the destination and only
exposes the final output after verification. A failed
optimization leaves the input and any previous destination unchanged. Input
and output paths that identify the same file (including symlinks and hard links)
are always rejected, even with `--force`. The output directory must not grant
directory-write/delete-child access to another principal; standard sticky
temporary directories are accepted.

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
The analyzer accepts standard 32-bit sizes, 64-bit extended sizes (including
media boxes larger than 4 GiB), and final boxes whose size extends to EOF.

```mermaid
flowchart LR
    subgraph Before["Before optimization"]
        direction LR
        B1["ftyp"] --> B2["free"] --> B3["mdat"] --> B4["moov"]
    end

    subgraph After["After optimization"]
        direction LR
        A1["ftyp"] --> A2["moov"] --> A3["free"] --> A4["mdat"]
    end
```

## Features

- 🔍 **Analyze**: Inspect MP4 atom structure and detect streaming issues
- ⚡ **Optimize**: Automatically relocate moov atom for progressive streaming
- 🛠️ **Multiple native backends**: Uses libgpac or FFmpeg libraries with in-process fallback
- 📊 **Detailed reports**: Shows file structure, atom positions, and optimization status
- 🎯 **Smart detection**: Copies already-optimized files without re-encoding
- 🛡️ **No accidental overwrite**: Refuses existing outputs unless `--force` is set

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

On Debian 13, install Clang, pkg-config, and FFmpeg development libraries:

```sh
sudo apt install -y \
  clang \
  libclang-dev \
  pkg-config \
  libavcodec-dev \
  libavformat-dev \
  libavutil-dev

HAMAHIGA_DISABLE_GPAC=1 cargo build --release --locked
```

On distributions that package `libgpac-dev`, you can install it and omit
`HAMAHIGA_DISABLE_GPAC` to build with GPAC.

### Building a Debian (`.deb`) Package via Docker

The Docker build uses a digest-pinned Debian 13 (trixie) Rust image and Debian's
shared FFmpeg libraries. GPAC is disabled for this package:

```sh
./build-deb-docker.sh
```

The source tree is mounted read-only; `target/debian` is the only writable host
mount. The script uses locked Cargo resolution and writes the `.deb` beside a
contents listing, a SHA-256 file, and `native-packages.lock` (the installed Debian
build package versions). Runtime dependencies are derived from the actual
release executable. Install the package on Debian 13 with `apt install ./hamahiga_*.deb`
from a directory containing just the package for your architecture. CI checks
installation and optimization in a clean Debian 13 container without a media CLI.

### Windows

#### MSVC Toolchain

1. **Run the setup helper** from the repository root:

   ```powershell
   .\windows-setup.ps1
   ```

   It uses an already-installed `winget`, Scoop, or Chocolatey client. It does
   not download and execute a package-manager bootstrap, does not change the
   PowerShell execution policy, and is not globally Administrator-only. The
   FFmpeg archive is pinned to an immutable release asset and verified by
   SHA-256 before extraction.

2. **Optionally enable GPAC** by setting `GPAC_DIR` to a separately provisioned,
   trusted development tree before running the helper. The script intentionally
   does not fetch mutable GPAC release assets.

3. **Run the project**:

   ```powershell
   cargo build --release --locked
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

## Native FFmpeg/GPAC backends

The GPAC path opens and rewrites the ISO BMFF file directly, applies the requested interleave interval, and writes a streamable output without launching MP4Box. The FFmpeg path uses raw `ffmpeg-sys-next` bindings to stream-copy packets through libavformat and request MP4 fast-start muxing.

`--use-ffmpeg` selects FFmpeg directly. Otherwise optimization uses GPAC first
and tries FFmpeg with fresh staging output if GPAC is unavailable, fails, or
produces output that fails verification. For remuxes, verification compares
track count, codecs, basic audio/video properties and track languages, plus
chapter titles and timing. If neither allowed backend passes, no output is
published. This is not a full playback check or a guarantee that proprietary
metadata or arbitrary private boxes survive a remux. Already optimized files
are copied without changing their bytes.

The former `--use-c-bindings` option was removed because direct native bindings
are now the only mode.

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

# Fail the build if libgpac cannot be linked (as in GPAC CI)
HAMAHIGA_REQUIRE_GPAC=1 cargo build --release
```

The static features require complete static archives and their transitive dependencies. When a static GPAC graph is incomplete, its build-time probe falls back to a validated dynamic libgpac; selecting `static-ffmpeg` requires a complete FFmpeg static dependency graph.

## Tests and coverage

Run the complete test suite with nextest:

```sh
cargo nextest run --workspace --profile ci
```

CI measures FFmpeg-only coverage with `cargo-llvm-cov` and runs the GPAC
round-trip tests separately on macOS. The small `chaptered.mp4` fixture contains
synthetic video, two differently tagged audio tracks, and QuickTime chapters.
The nightly toolchain supports coverage annotations on native FFI glue.

```sh
rustup toolchain install nightly-2026-12-01 --profile minimal --component llvm-tools-preview
HAMAHIGA_DISABLE_GPAC=1 cargo +nightly-2026-12-01 llvm-cov nextest \
  --profile ci \
  --workspace \
  --cobertura \
  --output-path unit-coverage.xml
```

## Powershell script helper

The PowerShell script uses an existing **winget/Scoop/Chocolatey** client.

**Package Manager Detection:**

- Auto-detects winget → scoop → choco (in preference order)
- Fails with manual installation guidance if no package manager is installed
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

# Downloads one pinned, checksummed FFmpeg development archive
# Uses GPAC only when GPAC_DIR already identifies a trusted installation
# Auto-detects best package manager
# Builds with --locked
```

**Advantages:**

- ✅ Does not execute a remote package-manager bootstrap
- ✅ Verifies the FFmpeg SHA-256 and archive layout before use
- ✅ Faster than Chocolatey
- ✅ Modern package managers on Windows
- ✅ Interactive prompts for native library support
- ✅ Selectable static or dynamic native linkage
- ✅ No FFmpeg or MP4Box executable required at runtime

## CI and release diagnostics

GitHub Actions and AppVeyor retain command output, native error codes, and
backtraces needed to diagnose failures, while checks use locked dependencies and
least-privilege repository access. Release workflows list artifact contents and
hashes without printing environment variables. Platform-level secret storage,
masking, retention periods, and AppVeyor project variables must still be reviewed
in each CI provider's project settings; those settings are not represented in
this repository.

## Version history

[Changes happening across different versions and upcoming changes are tracked in the `CHANGELOG.md` file.](CHANGELOG.md)

## License

Licensed under [the MIT license](LICENSE).

Copyright (c) [Juga Paazmaya](https://paazmaya.fi) <paazmaya@yahoo.com>
