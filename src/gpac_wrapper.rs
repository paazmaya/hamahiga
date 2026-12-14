use anyhow::Result;
#[cfg(not(has_libgpac))]
use anyhow::anyhow;
use std::path::Path;

pub struct GpacOptimizer;

impl GpacOptimizer {
    pub fn optimize(input: &Path, output: &Path, inter: u32, verbose: bool) -> Result<()> {
        #[cfg(has_libgpac)]
        {
            if verbose {
                println!("⚙️  GPAC (direct libgpac bindings)");
            }
            ffi::optimize_with_libgpac(input, output, inter)
        }

        #[cfg(not(has_libgpac))]
        {
            let _ = (input, output, inter, verbose);
            Err(anyhow!(
                "GPAC support was not linked into this build; use a build with libgpac or --use-ffmpeg"
            ))
        }
    }
}

#[cfg(test)]
mod optimizer_tests {
    use super::GpacOptimizer;

    #[cfg(not(has_libgpac))]
    #[test]
    fn reports_when_native_gpac_is_unavailable() {
        let error = GpacOptimizer::optimize(
            std::path::Path::new("input.mp4"),
            std::path::Path::new("output.mp4"),
            500,
            true,
        )
        .unwrap_err();

        assert!(error.to_string().contains("not linked into this build"));
    }
}

#[cfg(has_libgpac)]
mod ffi {
    use std::ffi::{CStr, CString, c_char, c_double, c_int, c_uint, c_void};
    use std::path::Path;
    use std::ptr;

    type GfIsoFile = c_void;
    type GfErr = c_int;

    const GF_OK: GfErr = 0;
    const GF_MEM_TRACKER_NONE: c_uint = 0;
    const GF_ISOM_OPEN_EDIT: c_uint = 3;

    unsafe extern "C" {
        fn gf_sys_init(mem_tracker_type: c_uint, profile: *const c_char) -> GfErr;
        fn gf_sys_close();
        fn gf_error_to_string(err: GfErr) -> *const c_char;
        fn gf_isom_open(
            file_name: *const c_char,
            open_mode: c_uint,
            tmp_dir: *const c_char,
        ) -> *mut GfIsoFile;
        fn gf_isom_disable_inplace_rewrite(isom_file: *mut GfIsoFile);
        fn gf_isom_make_interleave(isom_file: *mut GfIsoFile, time_in_sec: c_double) -> GfErr;
        fn gf_isom_set_final_name(isom_file: *mut GfIsoFile, file_name: *mut c_char) -> GfErr;
        fn gf_isom_close(isom_file: *mut GfIsoFile) -> GfErr;
        fn gf_isom_delete(isom_file: *mut GfIsoFile);
    }

    struct System {
        initialized: bool,
    }

    impl System {
        fn initialize() -> anyhow::Result<Self> {
            let result = unsafe { gf_sys_init(GF_MEM_TRACKER_NONE, ptr::null()) };
            if result != GF_OK {
                return Err(anyhow::anyhow!(
                    "initializing libgpac failed: {}",
                    error_message(result)
                ));
            }
            Ok(Self { initialized: true })
        }
    }

    impl Drop for System {
        fn drop(&mut self) {
            if self.initialized {
                unsafe {
                    gf_sys_close();
                }
                self.initialized = false;
            }
        }
    }

    struct IsoFile(*mut GfIsoFile);

    impl Drop for IsoFile {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    gf_isom_delete(self.0);
                }
                self.0 = ptr::null_mut();
            }
        }
    }

    fn error_message(error: GfErr) -> String {
        unsafe {
            let message = gf_error_to_string(error);
            if message.is_null() {
                format!("GPAC error {error}")
            } else {
                CStr::from_ptr(message).to_string_lossy().into_owned()
            }
        }
    }

    fn path_to_c_string(path: &Path) -> anyhow::Result<CString> {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            CString::new(path.as_os_str().as_bytes())
                .map_err(|_| anyhow::anyhow!("Path contains a null byte: {}", path.display()))
        }

        #[cfg(windows)]
        {
            CString::new(path.as_os_str().as_encoded_bytes())
                .map_err(|_| anyhow::anyhow!("Path contains a null byte: {}", path.display()))
        }

        #[cfg(not(any(unix, windows)))]
        {
            let value = path
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("Path is not valid UTF-8: {}", path.display()))?;
            CString::new(value)
                .map_err(|_| anyhow::anyhow!("Path contains a null byte: {}", path.display()))
        }
    }

    #[cfg_attr(coverage, coverage(off))]
    pub fn optimize_with_libgpac(input: &Path, output: &Path, inter_ms: u32) -> anyhow::Result<()> {
        if inter_ms == 0 {
            return Err(anyhow::anyhow!(
                "GPAC interleave interval must be greater than zero"
            ));
        }

        let input_name = path_to_c_string(input)?;
        let output_name = path_to_c_string(output)?;
        let _system = System::initialize()?;
        let mut file =
            IsoFile(unsafe { gf_isom_open(input_name.as_ptr(), GF_ISOM_OPEN_EDIT, ptr::null()) });

        if file.0.is_null() {
            return Err(anyhow::anyhow!(
                "libgpac could not open {}",
                input.display()
            ));
        }

        unsafe {
            gf_isom_disable_inplace_rewrite(file.0);
        }

        let result = unsafe { gf_isom_set_final_name(file.0, output_name.as_ptr().cast_mut()) };
        if result != GF_OK {
            return Err(anyhow::anyhow!(
                "setting the GPAC output path failed: {}",
                error_message(result)
            ));
        }

        let interval_seconds = f64::from(inter_ms) / 1000.0;
        let result = unsafe { gf_isom_make_interleave(file.0, interval_seconds) };
        if result != GF_OK {
            return Err(anyhow::anyhow!(
                "interleaving with GPAC failed: {}",
                error_message(result)
            ));
        }

        let result = unsafe { gf_isom_close(file.0) };
        file.0 = ptr::null_mut();
        if result != GF_OK {
            return Err(anyhow::anyhow!(
                "writing the GPAC output failed: {}",
                error_message(result)
            ));
        }

        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::path_to_c_string;
        use std::path::Path;

        #[test]
        fn converts_normal_path_for_ffi() {
            assert!(path_to_c_string(Path::new("input.mp4")).is_ok());
        }
    }
}
