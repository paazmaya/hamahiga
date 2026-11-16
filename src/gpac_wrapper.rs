// ============================================================================
// src/gpac_wrapper.rs - GPAC/MP4Box Integration
// ============================================================================

use anyhow::{Result, anyhow};
use std::path::PathBuf;
use std::process::Command;

#[cfg(has_libgpac)]
mod ffi {
    use std::ffi::{CStr, CString, c_char, c_double, c_int, c_uint, c_void};
    use std::path::Path;

    pub type GfIsoFile = c_void;
    pub type GfErr = c_int;

    pub const GF_OK: GfErr = 0;
    pub const GF_MEM_TRACKER_NONE: c_uint = 0;
    pub const GF_ISOM_OPEN_EDIT: c_uint = 3;

    #[cfg_attr(target_os = "windows", link(name = "libgpac"))]
    #[cfg_attr(not(target_os = "windows"), link(name = "gpac"))]
    unsafe extern "C" {
        pub fn gf_sys_init(mem_tracker_type: c_uint, profile: *const c_char) -> GfErr;
        pub fn gf_sys_close();
        pub fn gf_error_to_string(err: GfErr) -> *const c_char;
        pub fn gf_isom_open(
            file_name: *const c_char,
            open_mode: c_uint,
            tmp_dir: *const c_char,
        ) -> *mut GfIsoFile;
        pub fn gf_isom_disable_inplace_rewrite(isom_file: *mut GfIsoFile);
        pub fn gf_isom_make_interleave(isom_file: *mut GfIsoFile, time_in_sec: c_double) -> GfErr;
        pub fn gf_isom_set_final_name(isom_file: *mut GfIsoFile, file_name: *const c_char)
        -> GfErr;
        pub fn gf_isom_close(isom_file: *mut GfIsoFile) -> GfErr;
        pub fn gf_isom_delete(isom_file: *mut GfIsoFile);
    }

    fn err_string(err: GfErr) -> String {
        unsafe {
            let ptr = gf_error_to_string(err);
            if ptr.is_null() {
                format!("GPAC error code {err}")
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        }
    }

    fn path_to_c_string(path: &Path) -> anyhow::Result<CString> {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            CString::new(path.as_os_str().as_bytes())
                .map_err(|e| anyhow::anyhow!("Null byte in path {}: {}", path.display(), e))
        }
        #[cfg(windows)]
        {
            CString::new(path.as_os_str().as_encoded_bytes())
                .map_err(|e| anyhow::anyhow!("Null byte in path {}: {}", path.display(), e))
        }
        #[cfg(not(any(unix, windows)))]
        {
            let s = path
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("Invalid UTF-8 path: {}", path.display()))?;
            CString::new(s)
                .map_err(|e| anyhow::anyhow!("Null byte in path {}: {}", path.display(), e))
        }
    }

    pub fn optimize_with_libgpac(input: &Path, output: &Path, inter_ms: u32) -> anyhow::Result<()> {
        let c_in_path = path_to_c_string(input)?;
        let c_out_path = path_to_c_string(output)?;

        unsafe {
            let init_err = gf_sys_init(GF_MEM_TRACKER_NONE, std::ptr::null());
            if init_err != GF_OK {
                return Err(anyhow::anyhow!(
                    "gf_sys_init failed: {}",
                    err_string(init_err)
                ));
            }

            let isom = gf_isom_open(c_in_path.as_ptr(), GF_ISOM_OPEN_EDIT, std::ptr::null());
            if isom.is_null() {
                gf_sys_close();
                return Err(anyhow::anyhow!(
                    "gf_isom_open failed on {}",
                    input.display()
                ));
            }

            gf_isom_disable_inplace_rewrite(isom);

            let name_err = gf_isom_set_final_name(isom, c_out_path.as_ptr());
            if name_err != GF_OK {
                gf_isom_delete(isom);
                gf_sys_close();
                return Err(anyhow::anyhow!(
                    "gf_isom_set_final_name failed: {}",
                    err_string(name_err)
                ));
            }

            let inter_sec = f64::from(inter_ms) / 1000.0;
            let inter_err = gf_isom_make_interleave(isom, inter_sec);
            if inter_err != GF_OK {
                gf_isom_delete(isom);
                gf_sys_close();
                return Err(anyhow::anyhow!(
                    "gf_isom_make_interleave failed: {}",
                    err_string(inter_err)
                ));
            }

            let close_err = gf_isom_close(isom);
            gf_sys_close();
            if close_err != GF_OK {
                return Err(anyhow::anyhow!(
                    "gf_isom_close failed: {}",
                    err_string(close_err)
                ));
            }
        }

        Ok(())
    }
}

pub struct GpacOptimizer;

impl GpacOptimizer {
    /// Resolve the MP4Box executable path, preferring Homebrew gpac on macOS if present
    fn mp4box_executable() -> &'static str {
        #[cfg(target_os = "macos")]
        {
            if std::path::Path::new("/opt/homebrew/opt/gpac/bin/MP4Box").exists() {
                return "/opt/homebrew/opt/gpac/bin/MP4Box";
            }
            if std::path::Path::new("/opt/homebrew/bin/MP4Box").exists() {
                return "/opt/homebrew/bin/MP4Box";
            }
        }
        "MP4Box"
    }

    /// Optimize using MP4Box subprocess
    pub fn optimize(input: &PathBuf, output: &PathBuf, inter: u32, verbose: bool) -> Result<()> {
        let mp4box_bin = Self::mp4box_executable();
        if verbose {
            println!("🔧 GPAC/MP4Box (subprocess: {})", mp4box_bin);
        }

        let cmd = Command::new(mp4box_bin)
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

/// Direct C bindings for GPAC library (`libgpac`)
pub fn optimize_c(input: &PathBuf, output: &PathBuf, inter: u32, verbose: bool) -> Result<()> {
    #[cfg(has_libgpac)]
    {
        if verbose {
            println!("⚙️  GPAC (direct libgpac C bindings)");
        }
        match ffi::optimize_with_libgpac(input, output, inter) {
            Ok(()) => {
                if verbose {
                    println!("  ✅ libgpac C optimization complete");
                }
                return Ok(());
            }
            Err(e) => {
                if verbose {
                    println!(
                        "⚠️  libgpac FFI failed ({}), falling back to MP4Box subprocess",
                        e
                    );
                }
            }
        }
    }

    #[cfg(not(has_libgpac))]
    if verbose {
        println!("⚙️  GPAC (libgpac not linked at build time, using MP4Box subprocess)");
    }

    GpacOptimizer::optimize(input, output, inter, verbose)
}
