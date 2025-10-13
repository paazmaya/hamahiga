# hamahiga (浜比嘉)

> Video file analyzer

Analyze

```sh
hamahiga analyze video.mp4 -v
```

Optimize (prefers GPAC, -inter 500ms)

```sh
hamahiga optimize video.mp4 -o optimized.mp4
```

Force FFmpeg

```sh
hamahiga optimize video.mp4 --use-ffmpeg
```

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

## Getting started (Windows / MSVC)

If you want the project to build with the built-in FFmpeg and GPAC bindings on
Windows (the default in this repository), you need a native toolchain: MSVC
build tools, the Windows SDK, and a compatible LLVM (libclang) so `bindgen`
can parse system headers. Below are two recommended approaches: (A) set up a
local environment that compiles the bindings with bindgen, or (B) vendor
pre-generated bindings so contributors don't need libclang.

Choose one of the two workflows below.

A) Local developer setup (recommended for development)

1. Install MSVC toolset (Visual Studio or Build Tools)

	- Install Visual Studio and select "Desktop development with C++" workload,
	  or install the "Build Tools for Visual Studio" and include the same
	  workload. See Microsoft docs for details.

2. Install LLVM (provides libclang)

	- Use winget (Windows 10/11) or download installer directly:

	```powershell
	winget install --id=LLVM.LLVM -e
	```

	- Typical install path: `C:\Program Files\LLVM`.

3. Set LIBCLANG_PATH to LLVM `bin` (session or system-wide)

	- Session-only (PowerShell):
	```powershell
	$env:LIBCLANG_PATH = 'C:\Program Files\LLVM\bin'
	```

	- Persist permanently (Admin PowerShell):
	```powershell
	setx LIBCLANG_PATH 'C:\Program Files\LLVM\bin' /M
	```

4. Install vcpkg and FFmpeg (optional but recommended)

	- Clone and bootstrap vcpkg, then install FFmpeg for x64:
	```powershell
	git clone https://github.com/microsoft/vcpkg.git C:\vcpkg
	cd C:\vcpkg
	.\bootstrap-vcpkg.bat
	.\vcpkg.exe install ffmpeg[core]:x64-windows
	.\vcpkg.exe integrate install
	```

5. Open an MSVC Developer PowerShell (x64 native) so INCLUDE/LIB/VCINSTALLDIR are set

	- Example (adjust path to your VS install):
	```powershell
	& 'C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat'
	```

6. (Optional) Set extra bindgen clang args to help with MSVC attributes

	```powershell
	$env:BINDGEN_EXTRA_CLANG_ARGS = '-fms-extensions -fdeclspec'
	```

7. Build the project

	```powershell
	cargo clean
	cargo build -v
	```

Troubleshooting notes:
 - If the build fails in `ffmpeg-sys-next` with libclang header parse errors,
	ensure `LIBCLANG_PATH` points to a libclang that matches the installed LLVM
	and that you ran `vcvars64.bat` in the same session so INCLUDE and LIB are set.
 - If errors persist, consider using the vendored bindings workflow below.

B) Vendored bindings (recommended for reproducible builds / CI)

1. On a machine that can run bindgen successfully (CI runner or a dev box with
	the environment from workflow A), generate bindings and commit them. Example
	(this repo will include wiring to prefer bundled bindings when present):

	- Generate bindings into `src/bindings/ffmpeg_bindings.rs` by running a small
	  generator or using the `bindgen` CLI with the correct header set and args.

2. Modify the repo (already wired by the build script) to prefer bundled
	bindings at build time. If the bindings file exists, bindgen will be skipped.

3. Commit `src/bindings/ffmpeg_bindings.rs` to the repo. Contributors and CI
	will not need libclang to build.

Tradeoffs:
 - Vendoring bindings is the most reproducible and CI-friendly option. It
	requires re-generating the bindings when you upgrade the ffmpeg native
	libraries or change APIs.
 - Building with a local environment is flexible and lets you regenerate
	bindings locally, but it's more fragile across machines.

Which approach to choose?
 - For a team/CI: vendor the bindings (B).
 - For active development and ABI tinkering: use local setup (A) and commit
	generated bindings to the repo once stable.

---

If you want, I can:
 - Add the build-time wiring that prefers a committed `src/bindings/ffmpeg_bindings.rs` and
	only runs bindgen when a `GENERATE_BINDINGS=1` env var is set (I can implement that now), or
 - Walk you through setting up LLVM + MSVC on this machine and attempt a build again.

