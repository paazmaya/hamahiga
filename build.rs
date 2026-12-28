use pkg_config::Config;
use std::env;
use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::Command;

fn emit_check_cfg() {
    println!("cargo:rustc-check-cfg=cfg(has_libgpac)");
    println!("cargo:rustc-check-cfg=cfg(coverage)");
    println!("cargo:rustc-check-cfg=cfg(coverage_nightly)");
}

fn prefer_static_gpac() -> bool {
    env::var_os("CARGO_FEATURE_STATIC_GPAC").is_some()
}

fn native_library_path(library: &pkg_config::Library) -> Option<PathBuf> {
    let name = library.libs.first()?;
    library.link_paths.iter().find_map(|dir| {
        ["dylib", "so", "dll"].into_iter().find_map(|extension| {
            let path = dir.join(format!("lib{name}.{extension}"));
            path.is_file().then_some(path)
        })
    })
}

#[cfg(target_os = "macos")]
fn validate_dynamic_library(path: &Path) -> bool {
    use std::ffi::{CString, c_char, c_int, c_void};
    use std::os::unix::ffi::OsStrExt;

    unsafe extern "C" {
        fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
        fn dlclose(handle: *mut c_void) -> c_int;
    }

    // dyld resolves system dependencies from its shared cache, not just from disk.
    const RTLD_NOW: c_int = 0x2;
    const RTLD_LOCAL: c_int = 0x4;
    let Ok(path) = CString::new(path.as_os_str().as_bytes()) else {
        return false;
    };
    let handle = unsafe { dlopen(path.as_ptr(), RTLD_NOW | RTLD_LOCAL) };
    if handle.is_null() {
        return false;
    }
    unsafe { dlclose(handle) == 0 }
}

#[cfg(target_os = "linux")]
fn validate_dynamic_library(path: &Path) -> bool {
    let Ok(output) = Command::new("ldd").arg(path).output() else {
        return false;
    };
    output.status.success() && !String::from_utf8_lossy(&output.stdout).contains("not found")
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn validate_dynamic_library(_path: &Path) -> bool {
    true
}

fn dynamic_gpac_is_loadable(library: &pkg_config::Library) -> bool {
    native_library_path(library).is_some_and(|path| validate_dynamic_library(&path))
}

fn gpac_from_directory(library_dir: &Path, prefer_static: bool) -> bool {
    if !library_dir.is_dir() {
        return false;
    }

    if prefer_static {
        let has_static_archive = ["libgpac.a", "libgpac.lib", "gpac.lib"]
            .into_iter()
            .any(|name| library_dir.join(name).is_file());
        if !has_static_archive {
            return gpac_from_directory(library_dir, false);
        }
    } else {
        #[cfg(target_os = "macos")]
        {
            let path = library_dir.join("libgpac.dylib");
            if !path.is_file() || !validate_dynamic_library(&path) {
                return false;
            }
        }
        #[cfg(target_os = "linux")]
        {
            let path = library_dir.join("libgpac.so");
            if !path.is_file() || !validate_dynamic_library(&path) {
                return false;
            }
        }
    }

    println!("cargo:rustc-link-search=native={}", library_dir.display());
    let kind = if prefer_static { "static" } else { "dylib" };
    let windows = env::var("CARGO_CFG_TARGET_FAMILY").as_deref() == Ok("windows");
    let name = if windows { "libgpac" } else { "gpac" };
    println!("cargo:rustc-link-lib={kind}={name}");
    println!("cargo:rustc-cfg=has_libgpac");
    true
}

fn probe_gpac(prefer_static: bool) -> bool {
    if prefer_static {
        let mut inspection = Config::new();
        inspection.cargo_metadata(false).statik(true);
        if let Ok(library) = inspection.probe("gpac") {
            let paths_exist = library.link_paths.iter().all(|path| path.exists());
            let archives_exist = library.libs.iter().all(|lib| {
                library.link_paths.iter().any(|path| {
                    path.join(format!("lib{lib}.a")).is_file()
                        || path.join(format!("{lib}.lib")).is_file()
                })
            });
            if paths_exist && archives_exist && Config::new().statik(true).probe("gpac").is_ok() {
                println!("cargo:rustc-cfg=has_libgpac");
                return true;
            }
            println!(
                "cargo:warning=Static libgpac metadata references a missing directory; using dynamic libgpac"
            );
        }
    } else {
        let mut inspection = Config::new();
        inspection.cargo_metadata(false);
        if let Ok(library) = inspection.probe("gpac") {
            if dynamic_gpac_is_loadable(&library) && Config::new().probe("gpac").is_ok() {
                println!("cargo:rustc-cfg=has_libgpac");
                return true;
            }
            println!("cargo:warning=libgpac has unresolved native dependencies; using FFmpeg only");
        }
    }

    if prefer_static {
        let mut inspection = Config::new();
        inspection.cargo_metadata(false);
        if inspection
            .probe("gpac")
            .is_ok_and(|library| dynamic_gpac_is_loadable(&library))
            && Config::new().probe("gpac").is_ok()
        {
            println!("cargo:rustc-cfg=has_libgpac");
            return true;
        }
        println!("cargo:warning=libgpac has unresolved native dependencies; using FFmpeg only");
    }

    false
}

fn configured_gpac_dir() -> Option<PathBuf> {
    env::var_os("GPAC_DIR")
        .map(PathBuf::from)
        .map(|root| root.join("lib"))
}

fn conventional_gpac_dirs() -> Vec<PathBuf> {
    let target_windows = env::var("CARGO_CFG_TARGET_FAMILY").as_deref() == Ok("windows");
    if target_windows {
        let home = env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .map(PathBuf::from);
        return home
            .map(|root| root.join(".cargo/mp4-libs/gpac/lib"))
            .into_iter()
            .collect();
    }

    [
        "/opt/homebrew/opt/gpac/lib",
        "/opt/homebrew/lib",
        "/usr/local/opt/gpac/lib",
        "/usr/local/lib",
        "/usr/lib",
        "/usr/lib/x86_64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
    ]
    .into_iter()
    .map(PathBuf::from)
    .collect()
}

fn main() {
    emit_check_cfg();

    for variable in [
        "FFMPEG_DIR",
        "GPAC_DIR",
        "PKG_CONFIG_PATH",
        "LDFLAGS",
        "CPPFLAGS",
        "LIBRARY_PATH",
        "HAMAHIGA_DISABLE_GPAC",
        "HAMAHIGA_REQUIRE_GPAC",
    ] {
        println!("cargo:rerun-if-env-changed={variable}");
    }

    if let Ok(ldflags) = env::var("LDFLAGS") {
        for token in ldflags.split_whitespace() {
            if let Some(path) = token.strip_prefix("-L")
                && !path.is_empty()
                && Path::new(path).is_dir()
            {
                println!("cargo:rustc-link-search=native={path}");
            }
        }
    }

    let require_gpac = env::var_os("HAMAHIGA_REQUIRE_GPAC").is_some();
    if env::var_os("HAMAHIGA_DISABLE_GPAC").is_some() {
        assert!(
            !require_gpac,
            "HAMAHIGA_REQUIRE_GPAC and HAMAHIGA_DISABLE_GPAC cannot both be set"
        );
        println!("cargo:warning=libgpac disabled by HAMAHIGA_DISABLE_GPAC");
        return;
    }

    let prefer_static = prefer_static_gpac();
    if probe_gpac(prefer_static) {
        return;
    }

    let dirs = configured_gpac_dir()
        .into_iter()
        .chain(conventional_gpac_dirs())
        .collect::<Vec<_>>();
    for dir in &dirs {
        if gpac_from_directory(dir, prefer_static) {
            return;
        }
    }

    assert!(
        !require_gpac,
        "HAMAHIGA_REQUIRE_GPAC is set, but libgpac could not be linked"
    );
    println!(
        "cargo:warning=libgpac was not found; GPAC will fall back to the FFmpeg backend at runtime"
    );
}
