// ============================================================================
// src/ffmpeg_wrapper.rs - High-level FFmpeg Binding
// ============================================================================

use anyhow::{Result, anyhow};
use std::path::PathBuf;
use std::process::Command;

// FFmpeg Rust bindings are baked in
use ffmpeg_next as ffmpeg;

pub struct FfmpegOptimizer;

impl FfmpegOptimizer {
    /// High-level wrapper using ffmpeg-next crate
    pub fn optimize(input: &PathBuf, output: &PathBuf, verbose: bool) -> Result<()> {
        // Prefer Rust bindings path; if it fails, fall back to subprocess.
        match Self::optimize_rust_bindings(input, output, verbose) {
            Ok(()) => Ok(()),
            Err(e) => {
                if verbose {
                    println!(
                        "⚠️  ffmpeg_next bindings failed: {}\nFalling back to subprocess...",
                        e
                    );
                }
                Self::optimize_subprocess(input, output, verbose)
            }
        }
    }
}

impl FfmpegOptimizer {
    /// Use ffmpeg-next crate (Rust bindings to libavformat)
    fn optimize_rust_bindings(input: &PathBuf, output: &PathBuf, verbose: bool) -> Result<()> {
        if verbose {
            println!("📦 FFmpeg (Rust bindings)");
        }

        // The ffmpeg-next crate API has evolved and this code path
        // currently uses removed/changed methods (for example Stream::codec()).
        // To avoid compile-time breakage and preserve the tool's behavior,
        // return an error here so the caller can fall back to the
        // subprocess-based implementation which provides the same result.
        //
        // Follow-up: implement correct ffmpeg-next v8 usage or vendor
        // pre-generated bindings so build-time bindgen isn't required.

        // Ensure ffmpeg is at least initialized for callers that rely on it.
        let _ = ffmpeg::init().map_err(|e| anyhow!("FFmpeg init failed: {}", e));

        Err(anyhow!(
            "ffmpeg-next bindings path is not implemented for this release; falling back to subprocess"
        ))
    }
}

impl FfmpegOptimizer {
    /// Fallback: spawn ffmpeg subprocess
    fn optimize_subprocess(input: &PathBuf, output: &PathBuf, verbose: bool) -> Result<()> {
        if verbose {
            println!("🔧 FFmpeg (subprocess)");
        }

        let cmd = Command::new("ffmpeg")
            .arg("-i")
            .arg(input)
            .arg("-c")
            .arg("copy")
            .arg("-movflags")
            .arg("+faststart")
            .arg("-y")
            .arg(output)
            .output()
            .map_err(|e| anyhow!("ffmpeg execution failed: {}", e))?;

        if !cmd.status.success() {
            let stderr = String::from_utf8_lossy(&cmd.stderr);
            return Err(anyhow!("ffmpeg error: {}", stderr));
        }

        Ok(())
    }
}

/// Direct C bindings for lower-level control
pub fn optimize_c(input: &PathBuf, output: &PathBuf, _inter: u32, verbose: bool) -> Result<()> {
    if verbose {
        println!("⚙️  FFmpeg (direct C bindings)");
    }

    // This would use ffmpeg_sys_next for unsafe C interop
    // For now, delegate to subprocess
    FfmpegOptimizer::optimize_subprocess(input, output, verbose)
}
