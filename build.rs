// ============================================================================
// build.rs - Custom Build Script for FFmpeg / GPAC Linking
// ============================================================================

use std::env;
use std::path::Path;

fn add_ldflags_search_paths() {
    if let Ok(ldflags) = env::var("LDFLAGS") {
        for token in ldflags.split_whitespace() {
            if let Some(path) = token.strip_prefix("-L")
                && !path.is_empty()
                && Path::new(path).exists()
            {
                println!("cargo:rustc-link-search=native={path}");
            }
        }
    }
}

fn main() {
    let user_profile = env::var("USERPROFILE").unwrap_or_default();
    let cargo_dir = if user_profile.is_empty() {
        env::var("HOME").unwrap_or_default()
    } else {
        user_profile
    };

    let os = env::var("OS").unwrap_or_default();
    let target = env::var("TARGET").unwrap_or_default();

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=FFMPEG_DIR");
    println!("cargo:rerun-if-env-changed=GPAC_DIR");
    println!("cargo:rerun-if-env-changed=PKG_CONFIG_PATH");
    println!("cargo:rerun-if-env-changed=LDFLAGS");
    println!("cargo:rerun-if-env-changed=CPPFLAGS");
    println!("cargo:rustc-check-cfg=cfg(has_libgpac)");

    add_ldflags_search_paths();

    // ====================================================================
    // Windows Configuration
    // ====================================================================
    if os.contains("Windows") || target.contains("windows") {
        let lib_dir = format!("{}/.cargo/mp4-libs", cargo_dir);
        let ffmpeg_lib = format!("{}/ffmpeg/lib", lib_dir);
        let gpac_lib = format!("{}/gpac/lib", lib_dir);

        if let Ok(ffmpeg_dir) = env::var("FFMPEG_DIR") {
            let dir_lib = format!("{}/lib", ffmpeg_dir);
            if Path::new(&dir_lib).exists() {
                println!("cargo:rustc-link-search=native={}", dir_lib);
            }
        }

        if Path::new(&ffmpeg_lib).exists() {
            println!("cargo:rustc-link-search=native={}", ffmpeg_lib);
        }

        // FFmpeg libraries (order critical!)
        // FFmpeg deps MUST be in this order: avformat → avcodec → avutil → swscale
        println!("cargo:rustc-link-lib=avformat");
        println!("cargo:rustc-link-lib=avcodec");
        println!("cargo:rustc-link-lib=avutil");
        println!("cargo:rustc-link-lib=swscale");

        // GPAC (optional, if present via GPAC_DIR or .cargo/mp4-libs/gpac/lib)
        if let Ok(gpac_dir) = env::var("GPAC_DIR") {
            let dir_lib = format!("{}/lib", gpac_dir);
            if Path::new(&dir_lib).exists() {
                println!("cargo:rustc-link-search=native={}", dir_lib);
                println!("cargo:rustc-link-lib=libgpac");
                println!("cargo:rustc-cfg=has_libgpac");
            }
        } else if Path::new(&gpac_lib).exists() {
            println!("cargo:rustc-link-search=native={}", gpac_lib);
            println!("cargo:rustc-link-lib=static=libgpac");
            println!("cargo:rustc-cfg=has_libgpac");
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
    else if target.contains("darwin") || cfg!(target_os = "macos") {
        for dir in [
            "/opt/homebrew/opt/ffmpeg-full/lib",
            "/opt/homebrew/opt/gpac/lib",
            "/opt/homebrew/lib",
            "/usr/local/opt/ffmpeg-full/lib",
            "/usr/local/opt/gpac/lib",
            "/usr/local/lib",
        ] {
            if Path::new(dir).exists() {
                println!("cargo:rustc-link-search=native={dir}");
            }
        }

        if pkg_config::probe_library("libavformat").is_err() {
            println!("cargo:rustc-link-lib=dylib=avformat");
            println!("cargo:rustc-link-lib=dylib=avcodec");
            println!("cargo:rustc-link-lib=dylib=avutil");
            println!("cargo:rustc-link-lib=dylib=swscale");
        }

        if pkg_config::probe_library("gpac").is_ok() {
            println!("cargo:rustc-cfg=has_libgpac");
        } else if Path::new("/opt/homebrew/opt/gpac/lib/libgpac.dylib").exists()
            || Path::new("/opt/homebrew/lib/libgpac.dylib").exists()
            || Path::new("/usr/local/lib/libgpac.dylib").exists()
        {
            println!("cargo:rustc-link-lib=dylib=gpac");
            println!("cargo:rustc-cfg=has_libgpac");
        }

        // macOS system frameworks
        println!("cargo:rustc-link-lib=framework=CoreFoundation");
        println!("cargo:rustc-link-lib=framework=Security");
    }
    // ====================================================================
    // Linux Configuration
    // ====================================================================
    else if target.contains("linux") || cfg!(target_os = "linux") {
        for dir in [
            "/usr/local/lib",
            "/usr/lib",
            "/usr/lib/x86_64-linux-gnu",
            "/usr/lib/aarch64-linux-gnu",
        ] {
            if Path::new(dir).exists() {
                println!("cargo:rustc-link-search=native={dir}");
            }
        }

        if pkg_config::probe_library("libavformat").is_err() {
            println!("cargo:rustc-link-lib=dylib=avformat");
            println!("cargo:rustc-link-lib=dylib=avcodec");
            println!("cargo:rustc-link-lib=dylib=avutil");
            println!("cargo:rustc-link-lib=dylib=swscale");
        }

        if pkg_config::probe_library("gpac").is_ok() {
            println!("cargo:rustc-cfg=has_libgpac");
        } else if Path::new("/usr/lib/libgpac.so").exists()
            || Path::new("/usr/local/lib/libgpac.so").exists()
            || Path::new("/usr/lib/x86_64-linux-gnu/libgpac.so").exists()
            || Path::new("/usr/lib/aarch64-linux-gnu/libgpac.so").exists()
        {
            println!("cargo:rustc-link-lib=dylib=gpac");
            println!("cargo:rustc-cfg=has_libgpac");
        }

        // Linux system libraries
        println!("cargo:rustc-link-lib=dylib=pthread");
    }
}
