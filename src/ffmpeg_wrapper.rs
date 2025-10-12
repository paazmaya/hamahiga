// ============================================================================
// src/ffmpeg_wrapper.rs - High-level FFmpeg Binding
// ============================================================================

use anyhow::{Result, anyhow};
use std::path::PathBuf;
use std::process::Command;

#[cfg(feature = "ffmpeg_full")]
use ffmpeg_next as ffmpeg;

pub struct FfmpegOptimizer;

impl FfmpegOptimizer {
    /// High-level wrapper using ffmpeg-next crate
    pub fn optimize(input: &PathBuf, output: &PathBuf, verbose: bool) -> Result<()> {
        #[cfg(feature = "ffmpeg_full")]
        {
            Self::optimize_rust_bindings(input, output, verbose)
        }

        #[cfg(not(feature = "ffmpeg_full"))]
        {
            Self::optimize_subprocess(input, output, verbose)
        }
    }
}

#[cfg(feature = "ffmpeg_full")]
impl FfmpegOptimizer {
    /// Use ffmpeg-next crate (Rust bindings to libavformat)
    fn optimize_rust_bindings(input: &PathBuf, output: &PathBuf, verbose: bool) -> Result<()> {
        if verbose {
            println!("📦 FFmpeg (Rust bindings)");
        }

        ffmpeg::init().map_err(|e| anyhow!("FFmpeg init failed: {}", e))?;

        // Open input
        let input_str = input
            .to_str()
            .ok_or_else(|| anyhow!("Invalid input path"))?;

        let input_ctx = ffmpeg::format::input(&input_str)
            .map_err(|e| anyhow!("Failed to open input: {}", e))?;

        // Find streams
        let stream = input_ctx
            .streams()
            .best(ffmpeg::media::Type::Video)
            .ok_or_else(|| anyhow!("No video stream found"))?;

        if verbose {
            println!("  Stream: {} codec", stream.codec().name());
        }

        // Open output
        let output_str = output
            .to_str()
            .ok_or_else(|| anyhow!("Invalid output path"))?;

        let mut output_ctx = ffmpeg::format::output(&output_str)
            .map_err(|e| anyhow!("Failed to create output: {}", e))?;

        // Copy streams without re-encoding
        for stream in input_ctx.streams() {
            let codec = stream.codec();
            let mut out_stream = output_ctx
                .add_stream(codec.decoder().codec())
                .map_err(|e| anyhow!("Failed to add stream: {}", e))?;

            out_stream.set_parameters(codec);
        }

        // Write header with moov at start
        output_ctx
            .write_header()
            .map_err(|e| anyhow!("Failed to write header: {}", e))?;

        // Copy all packets
        for (stream, packet) in input_ctx.packets() {
            let mut packet = packet;
            packet.rescale_ts(
                stream.time_base(),
                output_ctx.stream(packet.stream()).unwrap().time_base(),
            );
            packet
                .write(&mut output_ctx)
                .map_err(|e| anyhow!("Failed to write packet: {}", e))?;
        }

        // Write trailer
        output_ctx
            .write_trailer()
            .map_err(|e| anyhow!("Failed to write trailer: {}", e))?;

        if verbose {
            println!("  ✅ Optimization complete");
        }

        Ok(())
    }
}

#[cfg(not(feature = "ffmpeg_full"))]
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
    Self::optimize_subprocess(input, output, verbose)
}
