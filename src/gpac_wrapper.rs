// ============================================================================
// src/gpac_wrapper.rs - GPAC/MP4Box Integration
// ============================================================================

use anyhow::{Result, anyhow};
use std::path::PathBuf;
use std::process::Command;

pub struct GpacOptimizer;

impl GpacOptimizer {
    /// Optimize using MP4Box subprocess
    pub fn optimize(input: &PathBuf, output: &PathBuf, inter: u32, verbose: bool) -> Result<()> {
        if verbose {
            println!("🔧 GPAC/MP4Box (subprocess)");
        }

        let cmd = Command::new("MP4Box")
            .arg("-inter")
            .arg(inter.to_string())
            .arg(input)
            .arg("-out")
            .arg(output)
            .output()
            .map_err(|e| anyhow!("MP4Box execution failed: {}", e))?;

        if !cmd.status.success() {
            let stderr = String::from_utf8_lossy(&cmd.stderr);
            return Err(anyhow!("MP4Box error: {}", stderr));
        }

        if verbose {
            println!("  ✅ Optimization complete");
        }

        Ok(())
    }
}

/// Direct C bindings for GPAC library
pub fn optimize_c(input: &PathBuf, output: &PathBuf, inter: u32, verbose: bool) -> Result<()> {
    if verbose {
        println!("⚙️  GPAC (direct C bindings)");
    }

    // Would use gpac-sys crate for unsafe C interop
    // For now, delegate to subprocess
    GpacOptimizer::optimize(input, output, inter, verbose)
}
