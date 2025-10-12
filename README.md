# hamahiga (浜比嘉)

> Video file analyzer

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

# Default (safe Rust bindings)

cargo build --release

# Direct C bindings (faster)

cargo build --release --features ffmpeg-sys

# Both modes available at runtime:

./mp4-optimizer optimize video.mp4 # Uses Rust bindings
./mp4-optimizer optimize video.mp4 --use-c-bindings # Uses C bindings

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
