// ============================================================================
// src/main.rs - Main Application Logic
// ============================================================================

use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use std::fs;
use std::path::PathBuf;

mod ffmpeg_wrapper;
mod gpac_wrapper;
mod mp4_parser;

use ffmpeg_wrapper::FfmpegOptimizer;
use gpac_wrapper::GpacOptimizer;
use mp4_parser::Mp4Parser;

#[derive(Parser)]
#[command(name = "mp4-stream-optimizer")]
#[command(about = "Optimize MP4 files for streaming")]
#[command(long_about = "Statically-linked FFmpeg and GPAC tool for MP4 streaming optimization")]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    #[arg(global = true, short, long)]
    verbose: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Analyze MP4 file structure
    Analyze {
        /// Input MP4 file
        input: PathBuf,
    },

    /// Optimize MP4 for streaming
    Optimize {
        /// Input MP4 file
        input: PathBuf,

        /// Output optimized file
        #[arg(short, long)]
        output: Option<PathBuf>,

        /// Interleave interval in milliseconds (GPAC only, default: 500)
        #[arg(short, long, default_value = "500")]
        inter: u32,

        /// Force FFmpeg instead of GPAC
        #[arg(long)]
        use_ffmpeg: bool,

        /// Use direct C library bindings (faster, less overhead)
        #[arg(long)]
        use_c_bindings: bool,
    },
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Analyze { input } => {
            analyze_file(&input, cli.verbose)?;
        }

        Commands::Optimize {
            input,
            output,
            inter,
            use_ffmpeg,
            use_c_bindings,
        } => {
            let output_file = output.unwrap_or_else(|| {
                let mut out = input.clone();
                out.set_extension("optimized.mp4");
                out
            });

            optimize_file(
                &input,
                &output_file,
                inter,
                use_ffmpeg,
                use_c_bindings,
                cli.verbose,
            )?;
        }
    }

    Ok(())
}

fn analyze_file(path: &PathBuf, verbose: bool) -> Result<()> {
    if !path.exists() {
        return Err(anyhow!("File not found: {}", path.display()));
    }

    let metadata = fs::metadata(path)?;
    let file_size = metadata.len();

    // Check if it's likely an MP4/MOV file
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();

    if !["mp4", "m4v", "m4a", "mov", "3gp"].contains(&extension.as_str()) {
        println!(
            "⚠️  Warning: File extension '{}' is not a typical MP4 container format",
            extension
        );
        println!("   Supported: .mp4, .m4v, .m4a, .mov, .3gp");
    }

    let file =
        fs::File::open(path).with_context(|| format!("Failed to open {}", path.display()))?;

    let mut parser = Mp4Parser::new(file)?;

    println!("=== MP4 Structure Analysis ===");
    println!("File: {}", path.display());
    println!(
        "Size: {} bytes ({:.2} MB)",
        file_size,
        file_size as f64 / 1_048_576.0
    );
    println!();

    parser.parse_atoms()?;
    parser.print_summary()?;
    parser.print_detailed()?;

    if verbose {
        println!();
        println!("=== Verbose Details ===");
        println!("Use 'optimize' command to fix streaming issues");
    }

    Ok(())
}

fn optimize_file(
    input: &PathBuf,
    output: &PathBuf,
    inter: u32,
    use_ffmpeg: bool,
    use_c_bindings: bool,
    verbose: bool,
) -> Result<()> {
    if !input.exists() {
        return Err(anyhow!("Input file not found: {}", input.display()));
    }

    println!("=== MP4 Optimization ===");
    println!("Input:  {}", input.display());
    println!("Output: {}", output.display());

    // Check input file size
    let input_size = fs::metadata(input)?.len();
    println!(
        "Size:   {} bytes ({:.2} MB)",
        input_size,
        input_size as f64 / 1_048_576.0
    );
    println!();

    // Analyze first
    let file =
        fs::File::open(input).with_context(|| format!("Failed to open {}", input.display()))?;

    let mut parser = Mp4Parser::new(file)?;
    parser.parse_atoms()?;

    if parser.is_optimized() {
        println!("✅ File already optimized for streaming (moov before mdat)");
        println!();

        if input == output {
            println!("ℹ️  No changes needed");
            return Ok(());
        }

        println!("Copying file to output location...");
        fs::copy(input, output).with_context(|| "Failed to copy file".to_string())?;
        println!("✅ File copied successfully");
        return Ok(());
    }

    println!("❌ File needs optimization - moov atom is after mdat");
    println!("   This prevents progressive streaming/download");
    println!();

    // ====================================================================
    // Optimization Strategy
    // ====================================================================

    println!(
        "Optimizing with {}...",
        if use_ffmpeg {
            "FFmpeg"
        } else {
            "GPAC/MP4Box (fallback to FFmpeg)"
        }
    );

    if use_c_bindings {
        // Direct C library bindings (unsafe but faster)
        if verbose {
            println!("🔧 Using direct C bindings (low-level)...");
        }

        if !use_ffmpeg {
            match gpac_wrapper::optimize_c(input, output, inter, verbose) {
                Ok(_) => {
                    println!("✅ GPAC C bindings: optimization complete");
                }
                Err(e) => {
                    if verbose {
                        println!("⚠️  GPAC C failed: {}, trying FFmpeg", e);
                    } else {
                        println!("⚠️  GPAC not available, using FFmpeg");
                    }
                    ffmpeg_wrapper::optimize_c(input, output, inter, verbose)?;
                }
            }
        } else {
            ffmpeg_wrapper::optimize_c(input, output, inter, verbose)?;
        }
    } else {
        // High-level Rust wrappers (safer, some overhead)
        if verbose {
            println!("🔧 Using high-level Rust bindings...");
        }

        if !use_ffmpeg {
            match GpacOptimizer::optimize(input, output, inter, verbose) {
                Ok(_) => {
                    println!("✅ GPAC optimization complete");
                }
                Err(e) => {
                    if verbose {
                        println!("⚠️  GPAC failed: {}, trying FFmpeg", e);
                    } else {
                        println!("⚠️  GPAC not available, using FFmpeg");
                    }
                    FfmpegOptimizer::optimize(input, output, verbose)?;
                }
            }
        } else {
            FfmpegOptimizer::optimize(input, output, verbose)?;
        }
    }

    // Verify the optimization worked
    let output_size = fs::metadata(output)?.len();
    println!();
    println!("✅ Optimization complete!");
    println!(
        "   Output size: {} bytes ({:.2} MB)",
        output_size,
        output_size as f64 / 1_048_576.0
    );

    if output_size > input_size * 110 / 100 {
        println!("   ⚠️  Warning: Output file is >10% larger than input");
    }

    println!();
    println!("=== Verifying Optimized File ===");

    let verify_file = fs::File::open(output)
        .with_context(|| format!("Failed to open output {}", output.display()))?;
    let mut verify_parser = Mp4Parser::new(verify_file)?;
    verify_parser.parse_atoms()?;
    verify_parser.print_detailed()?;

    Ok(())
}
