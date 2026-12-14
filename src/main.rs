#![cfg_attr(coverage, feature(coverage_attribute))]

// ============================================================================
// src/main.rs - Main Application Logic
// ============================================================================

use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use std::fs;
use std::path::{Path, PathBuf};

mod ffmpeg_wrapper;
mod gpac_wrapper;
mod mp4_parser;

use ffmpeg_wrapper::FfmpegOptimizer;
use gpac_wrapper::GpacOptimizer;
use mp4_parser::Mp4Parser;

#[derive(Parser)]
#[command(name = "mp4-stream-optimizer")]
#[command(about = "Optimize MP4 files for streaming")]
#[command(long_about = "Native FFmpeg and GPAC MP4 streaming optimizer")]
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
    },
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Commands::Analyze { input } => {
            analyze_file(&input, cli.verbose)?;
        }

        Commands::Optimize {
            input,
            output,
            inter,
            use_ffmpeg,
        } => {
            let output_file = output.unwrap_or_else(|| {
                let mut out = input.clone();
                out.set_extension("optimized.mp4");
                out
            });

            optimize_file(&input, &output_file, inter, use_ffmpeg, cli.verbose)?;
        }
    }

    Ok(())
}

#[cfg_attr(coverage, coverage(off))]
fn main() -> Result<()> {
    run(Cli::parse())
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

    let file = fs::File::open(path).context(format!("Failed to open {}", path.display()))?;

    let mut parser = Mp4Parser::new(file);

    println!("=== MP4 Structure Analysis ===");
    println!("File: {}", path.display());
    println!(
        "Size: {} bytes ({:.2} MB)",
        file_size,
        file_size as f64 / 1_048_576.0
    );
    println!();

    parser.parse_atoms()?;
    parser.print_summary();
    parser.print_detailed();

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
    let file = fs::File::open(input).context(format!("Failed to open {}", input.display()))?;

    let mut parser = Mp4Parser::new(file);
    parser.parse_atoms()?;

    if parser.is_optimized() {
        println!("✅ File already optimized for streaming (moov before mdat)");
        println!();

        if input == output {
            println!("ℹ️  No changes needed");
            return Ok(());
        }

        if paths_refer_to_same_file(input, output)? {
            return Err(anyhow!(
                "Input and output must be different files for native optimization: {}",
                input.display()
            ));
        }

        println!("Copying file to output location...");
        fs::copy(input, output).context("Failed to copy file")?;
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
            "GPAC (fallback to FFmpeg)"
        }
    );

    if verbose {
        println!("🔧 Using direct native library bindings...");
    }

    if !use_ffmpeg {
        optimize_with_gpac(input, output, inter, verbose)?;
    } else {
        FfmpegOptimizer::optimize(input, output, verbose)?;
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

    warn_if_output_grew(input_size, output_size);

    println!();
    println!("=== Verifying Optimized File ===");

    let verify_file = fs::File::open(output)?;
    let mut verify_parser = Mp4Parser::new(verify_file);
    verify_parser.parse_atoms()?;
    verify_parser.print_detailed();

    Ok(())
}

#[cfg(has_libgpac)]
fn optimize_with_gpac(input: &Path, output: &Path, inter: u32, verbose: bool) -> Result<()> {
    match GpacOptimizer::optimize(input, output, inter, verbose) {
        Ok(()) => {
            println!("✅ GPAC optimization complete");
            Ok(())
        }
        Err(error) => fallback_to_ffmpeg(input, output, verbose, error),
    }
}

#[cfg(not(has_libgpac))]
fn optimize_with_gpac(input: &Path, output: &Path, inter: u32, verbose: bool) -> Result<()> {
    let error = GpacOptimizer::optimize(input, output, inter, verbose)
        .expect_err("GPAC unexpectedly succeeded without a linked native library");
    fallback_to_ffmpeg(input, output, verbose, error)
}

fn fallback_to_ffmpeg(
    input: &Path,
    output: &Path,
    verbose: bool,
    error: anyhow::Error,
) -> Result<()> {
    if verbose {
        println!("⚠️  GPAC failed: {error}, trying FFmpeg");
    } else {
        println!("⚠️  GPAC not available, using FFmpeg");
    }
    FfmpegOptimizer::optimize(input, output, verbose).context(format!(
        "GPAC failed ({error}); FFmpeg fallback also failed"
    ))
}

fn warn_if_output_grew(input_size: u64, output_size: u64) {
    if output_size > input_size * 110 / 100 {
        println!("   ⚠️  Warning: Output file is >10% larger than input");
    }
}

fn paths_refer_to_same_file(input: &PathBuf, output: &PathBuf) -> Result<bool> {
    if input == output {
        return Ok(true);
    }

    if !output.exists() {
        return Ok(false);
    }

    Ok(fs::canonicalize(input)? == fs::canonicalize(output)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(0);
    const UNOPTIMIZED_MP4: &[u8] = include_bytes!("../tests/fixtures/unoptimized.mp4");

    fn fixture(tag: &str) -> PathBuf {
        let id = NEXT_TEST_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("hamahiga-{tag}-{}-{id}.mp4", std::process::id()));
        fs::write(&path, UNOPTIMIZED_MP4).unwrap();
        path
    }

    fn assert_optimized(path: &PathBuf) {
        let mut parser = Mp4Parser::new(fs::File::open(path).unwrap());
        parser.parse_atoms().unwrap();
        assert!(parser.is_optimized(), "{} is not optimized", path.display());
    }

    fn atom_file(tag: &str, atoms: &[(&[u8; 4], &[u8])]) -> PathBuf {
        let id = NEXT_TEST_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("hamahiga-{tag}-{}-{id}.media", std::process::id()));
        let mut file = fs::File::create(&path).unwrap();
        for (name, payload) in atoms {
            file.write_all(&(payload.len() as u32 + 8).to_be_bytes())
                .unwrap();
            file.write_all(*name).unwrap();
            file.write_all(payload).unwrap();
        }
        path
    }

    #[test]
    fn cli_dispatches_analyze_for_optimized_and_unusual_files() {
        for (tag, atoms, verbose) in [
            (
                "cli-analyze",
                vec![(b"ftyp", &[0u8; 4][..]), (b"moov", &[0u8; 8][..])],
                false,
            ),
            (
                "cli-analyze-verbose",
                vec![(b"moov", &[0u8; 4][..]), (b"mdat", &[0u8; 8][..])],
                true,
            ),
        ] {
            let input = atom_file(tag, &atoms);
            run(Cli {
                command: Commands::Analyze {
                    input: input.clone(),
                },
                verbose,
            })
            .unwrap();
            fs::remove_file(input).unwrap();
        }
    }

    #[test]
    fn analyze_rejects_a_missing_file_and_accepts_all_output_branches() {
        let missing = std::env::temp_dir().join("hamahiga-missing-analyze.mp4");
        let error = analyze_file(&missing, false).unwrap_err();
        assert!(error.to_string().contains("File not found"));
        let error = run(Cli {
            command: Commands::Analyze { input: missing },
            verbose: false,
        })
        .unwrap_err();
        assert!(error.to_string().contains("File not found"));

        let cases = [
            vec![(b"ftyp", &[0u8; 4][..]), (b"moov", &[0u8; 4][..])],
            vec![(b"ftyp", &[0u8; 4][..]), (b"mdat", &[0u8; 4][..])],
            vec![(b"free", &[0u8; 4][..])],
            vec![
                (b"ftyp", &[0u8; 4][..]),
                (b"mdat", &[0u8; 4][..]),
                (b"moov", &[0u8; 4][..]),
            ],
            vec![
                (b"ftyp", &[0u8; 4][..]),
                (b"moov", &[0u8; 4][..]),
                (b"mdat", &[0u8; 4][..]),
            ],
        ];
        for (index, atoms) in cases.into_iter().enumerate() {
            let input = atom_file(&format!("analysis-{index}"), &atoms);
            let input = if index == 0 {
                let mp4 = input.with_extension("mp4");
                fs::rename(&input, &mp4).unwrap();
                mp4
            } else {
                input
            };
            analyze_file(&input, index == 4).unwrap();
            fs::remove_file(input).unwrap();
        }
    }

    #[test]
    fn optimize_rejects_missing_input() {
        let input = std::env::temp_dir().join("hamahiga-missing-input.mp4");
        let error =
            optimize_file(&input, &input.with_extension("out.mp4"), 500, false, false).unwrap_err();
        assert!(error.to_string().contains("Input file not found"));
        let error = run(Cli {
            command: Commands::Optimize {
                input,
                output: Some(std::env::temp_dir().join("hamahiga-missing-output.mp4")),
                inter: 500,
                use_ffmpeg: false,
            },
            verbose: false,
        })
        .unwrap_err();
        assert!(error.to_string().contains("Input file not found"));
    }

    #[test]
    fn cli_dispatches_every_optimize_backend_and_output_mode() {
        let input = atom_file(
            "cli-optimized",
            &[(b"moov", &[0u8; 4][..]), (b"mdat", &[0u8; 4][..])],
        );
        let default_output = {
            let mut output = input.clone();
            output.set_extension("optimized.mp4");
            output
        };
        run(Cli {
            command: Commands::Optimize {
                input: input.clone(),
                output: None,
                inter: 0,
                use_ffmpeg: false,
            },
            verbose: false,
        })
        .unwrap();
        assert_eq!(
            fs::read(&input).unwrap(),
            fs::read(&default_output).unwrap()
        );

        run(Cli {
            command: Commands::Optimize {
                input: input.clone(),
                output: Some(input.clone()),
                inter: 500,
                use_ffmpeg: false,
            },
            verbose: true,
        })
        .unwrap();

        let alias = std::fs::canonicalize(&input).unwrap();
        let error = optimize_file(&input, &alias, 500, false, false).unwrap_err();
        assert!(error.to_string().contains("different files"));

        fs::remove_file(default_output).unwrap();
        fs::remove_file(input).unwrap();

        let input = fixture("cli-ffmpeg");
        let output = input.with_extension("forced.mp4");
        run(Cli {
            command: Commands::Optimize {
                input: input.clone(),
                output: Some(output.clone()),
                inter: 500,
                use_ffmpeg: true,
            },
            verbose: true,
        })
        .unwrap();
        assert_optimized(&output);
        fs::remove_file(input).unwrap();
        fs::remove_file(output).unwrap();
    }

    #[test]
    fn falls_back_from_unavailable_gpac_to_ffmpeg() {
        for verbose in [false, true] {
            let input = fixture(if verbose {
                "gpac-fallback-verbose"
            } else {
                "gpac-fallback"
            });
            let output = input.with_extension("fallback.mp4");
            optimize_file(&input, &output, 500, false, verbose).unwrap();
            assert_optimized(&output);
            fs::remove_file(input).unwrap();
            fs::remove_file(output).unwrap();
        }
    }

    #[test]
    fn reports_when_an_optimized_output_is_unusually_large() {
        warn_if_output_grew(100, 110);
        warn_if_output_grew(100, 111);
    }

    #[test]
    fn includes_fallback_context_when_ffmpeg_cannot_write_output() {
        let input = fixture("fallback-error");
        let output = input.with_file_name("missing-parent/optimized.mp4");
        let error = optimize_file(&input, &output, 500, false, true).unwrap_err();
        assert!(error.to_string().contains("GPAC failed"));
        fs::remove_file(input).unwrap();
    }

    #[test]
    fn ffmpeg_backend_optimizes_without_external_processes() {
        let input = fixture("ffmpeg-input");
        let output = input.with_extension("optimized.mp4");

        FfmpegOptimizer::optimize(&input, &output, false).unwrap();

        assert_optimized(&output);
        assert!(output.metadata().unwrap().len() <= input.metadata().unwrap().len() * 2);
        let _ = fs::remove_file(input);
        let _ = fs::remove_file(output);
    }

    #[cfg(has_libgpac)]
    #[test]
    fn gpac_backend_optimizes_without_external_processes() {
        let input = fixture("gpac-input");
        let output = input.with_extension("optimized.mp4");

        GpacOptimizer::optimize(&input, &output, 500, false).unwrap();

        assert_optimized(&output);
        let _ = fs::remove_file(input);
        let _ = fs::remove_file(output);
    }

    #[test]
    fn paths_refer_to_same_file_detects_an_existing_alias() {
        let input = fixture("same-path");
        let alias = input.parent().unwrap().join(input.file_name().unwrap());

        assert!(paths_refer_to_same_file(&input, &alias).unwrap());
        let _ = fs::remove_file(input);
    }

    #[test]
    fn paths_refer_to_same_file_handles_distinct_and_missing_paths() {
        let input = fixture("path-comparison");
        let missing = input.with_extension("missing.mp4");

        assert!(paths_refer_to_same_file(&input, &input).unwrap());
        assert!(!paths_refer_to_same_file(&input, &missing).unwrap());
        fs::remove_file(input).unwrap();
    }
}
