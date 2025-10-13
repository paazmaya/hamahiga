// ============================================================================
// build.rs - Custom Build Script for Static Linking
// ============================================================================

use std::env;

fn main() {
    let user_profile = env::var("USERPROFILE").unwrap_or_default();
    let cargo_dir = if user_profile.is_empty() {
        env::var("HOME").unwrap_or_default()
    } else {
        user_profile
    };

    let os = env::var("OS").unwrap_or_default();
    let target = env::var("TARGET").unwrap();

    // Always configure linking for baked-in ffmpeg/gpac. The project assumes
    // the native ffmpeg and gpac libraries are available in the configured
    // search directories (or via pkg-config/vcpkg). This removes feature
    // gating so the binary always builds with ffmpeg/GPAC support.

    // ====================================================================
    // Windows Configuration
    // ====================================================================
    if os.contains("Windows") || target.contains("windows") {
        let lib_dir = format!("{}/.cargo/mp4-libs", cargo_dir);
        let ffmpeg_lib = format!("{}/ffmpeg/lib", lib_dir);
        let gpac_lib = format!("{}/gpac/lib", lib_dir);

        println!("cargo:rustc-link-search=native={}", ffmpeg_lib);
        println!("cargo:rustc-link-search=native={}", gpac_lib);

        // FFmpeg libraries (order critical!)
        // FFmpeg deps MUST be in this order: avformat → avcodec → avutil → swscale
        println!("cargo:rustc-link-lib=static=avformat");
        println!("cargo:rustc-link-lib=static=avcodec");
        println!("cargo:rustc-link-lib=static=avutil");
        println!("cargo:rustc-link-lib=static=swscale");

        // GPAC (optional, only if present)
        if std::path::Path::new(&gpac_lib).exists() {
            println!("cargo:rustc-link-lib=static=libgpac");
        }

        // Windows system libraries
        println!("cargo:rustc-link-lib=dylib=ws2_32");
        println!("cargo:rustc-link-lib=dylib=winmm");
        println!("cargo:rustc-link-lib=dylib=user32");
        println!("cargo:rustc-link-lib=dylib=ole32");
        println!("cargo:rustc-link-lib=dylib=shell32");
        println!("cargo:rustc-link-lib=dylib=advapi32");
    }
    // ====================================================================
    // macOS Configuration
    // ====================================================================
    else if cfg!(target_os = "macos") {
        println!("cargo:rustc-link-search=native=/opt/homebrew/lib");
        println!("cargo:rustc-link-search=native=/usr/local/lib");

        println!("cargo:rustc-link-lib=static=avformat");
        println!("cargo:rustc-link-lib=static=avcodec");
        println!("cargo:rustc-link-lib=static=avutil");
        println!("cargo:rustc-link-lib=static=swscale");

        println!("cargo:rustc-link-lib=static=gpac");

        // macOS system frameworks
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
        println!("cargo:rustc-link-lib=framework=Security");
    }
    // ====================================================================
    // Linux Configuration
    // ====================================================================
    else if cfg!(target_os = "linux") {
        println!("cargo:rustc-link-search=native=/usr/local/lib");
        println!("cargo:rustc-link-search=native=/usr/lib");

        println!("cargo:rustc-link-lib=static=avformat");
        println!("cargo:rustc-link-lib=static=avcodec");
        println!("cargo:rustc-link-lib=static=avutil");
        println!("cargo:rustc-link-lib=static=swscale");

        println!("cargo:rustc-link-lib=static=gpac");

        // Linux system libraries
        println!("cargo:rustc-link-lib=dylib=z");
        println!("cargo:rustc-link-lib=dylib=bz2");
        println!("cargo:rustc-link-lib=dylib=pthread");
    }

    // ====================================================================
    // FFmpeg Header Detection
    // ====================================================================
    if pkg_config::probe_library("libavformat").is_ok() {
        println!("cargo:rustc-cfg=feature=\"ffmpeg_pkg_config\"");
    }

    println!("cargo:rerun-if-changed=build.rs");
}
