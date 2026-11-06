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
    /// Optimize MP4 for streaming using FFmpeg
    ///
    /// Uses FFmpeg's `-movflags +faststart` to relocate the moov atom
    /// to the beginning of the file for progressive streaming.
    pub fn optimize(input: &PathBuf, output: &PathBuf, verbose: bool) -> Result<()> {
        // Initialize FFmpeg library (required for ffmpeg-next dependency)
        let _ = ffmpeg::init();

        // Use subprocess approach for reliable moov atom relocation
        // The ffmpeg-next Rust API for format manipulation is complex and
        // the subprocess approach with faststart is the recommended method
        Self::run_ffmpeg_faststart(input, output, verbose)
    }

    /// Resolve the ffmpeg executable path, preferring keg-only Homebrew ffmpeg-full on macOS if present
    fn ffmpeg_executable() -> &'static str {
        #[cfg(target_os = "macos")]
        {
            if std::path::Path::new("/opt/homebrew/opt/ffmpeg-full/bin/ffmpeg").exists() {
                return "/opt/homebrew/opt/ffmpeg-full/bin/ffmpeg";
            }
        }
        "ffmpeg"
    }

    /// Run FFmpeg subprocess with faststart flag
    fn run_ffmpeg_faststart(input: &PathBuf, output: &PathBuf, verbose: bool) -> Result<()> {
        let ffmpeg_bin = Self::ffmpeg_executable();
        if verbose {
            println!("🔧 FFmpeg (subprocess: {})", ffmpeg_bin);
        }

        let cmd = Command::new(ffmpeg_bin)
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
///
/// Note: Currently delegates to the same subprocess implementation.
/// Future enhancement could use ffmpeg_sys_next for direct FFI calls.
pub fn optimize_c(input: &PathBuf, output: &PathBuf, _inter: u32, verbose: bool) -> Result<()> {
    if verbose {
        println!("⚙️  FFmpeg (C bindings mode - using subprocess)");
    }

    // Currently uses subprocess for reliability
    // TODO: Implement direct ffmpeg_sys_next FFI for lower overhead
    FfmpegOptimizer::run_ffmpeg_faststart(input, output, verbose)
}
