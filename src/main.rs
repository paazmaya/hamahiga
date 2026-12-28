#![cfg_attr(coverage, feature(coverage_attribute))]

// ============================================================================
// src/main.rs - Main Application Logic
// ============================================================================

use anyhow::{Context, Result, anyhow};
use clap::{Parser, Subcommand};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

mod ffmpeg_wrapper;
mod gpac_wrapper;
mod mp4_parser;

use ffmpeg_wrapper::{FfmpegOptimizer, MediaProperties};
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

        /// Replace an existing output file
        #[arg(long)]
        force: bool,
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
            force,
        } => {
            let output_file = output.unwrap_or_else(|| {
                let mut out = input.clone();
                out.set_extension("optimized.mp4");
                out
            });

            optimize_file(&input, &output_file, inter, use_ffmpeg, force, cli.verbose)?;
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
    input: &Path,
    output: &Path,
    inter: u32,
    use_ffmpeg: bool,
    force: bool,
    verbose: bool,
) -> Result<()> {
    if !input.exists() {
        return Err(anyhow!("Input file not found: {}", input.display()));
    }

    validate_output_path(input, output, force)?;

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

        println!("Copying file to temporary output...");
        let temporary = TemporaryOutput::create(output)?;
        fs::copy(input, temporary.path()).context("Failed to copy file")?;
        verify_optimized_output(temporary.path())?;
        temporary.commit(output, force)?;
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

    let source = MediaProperties::read(input)
        .with_context(|| format!("Failed to inspect input media {}", input.display()))?;
    let ffmpeg = || {
        stage_optimized_output(output, &source, |path| {
            FfmpegOptimizer::optimize(input, path, verbose)
        })
    };
    let (temporary, verify_parser, backend) = if use_ffmpeg {
        let (temporary, parser) = ffmpeg()?;
        (temporary, parser, "FFmpeg")
    } else {
        match stage_optimized_output(output, &source, |path| {
            GpacOptimizer::optimize(input, path, inter, verbose)
        }) {
            Ok((temporary, parser)) => (temporary, parser, "GPAC"),
            Err(error) => {
                eprintln!("⚠️  GPAC attempt failed: {error:#}; trying FFmpeg");
                let (temporary, parser) = ffmpeg().with_context(|| {
                    format!("GPAC attempt failed ({error:#}); FFmpeg fallback also failed")
                })?;
                (temporary, parser, "FFmpeg")
            }
        }
    };

    let output_size = fs::metadata(temporary.path())?.len();
    temporary.commit(output, force)?;
    println!();
    println!("✅ Optimized with {backend}");
    println!(
        "   Output size: {} bytes ({:.2} MB)",
        output_size,
        output_size as f64 / 1_048_576.0
    );

    warn_if_output_grew(input_size, output_size);

    println!();
    println!("=== Verified Output ===");
    verify_parser.print_detailed();

    Ok(())
}

fn validate_output_path(input: &Path, output: &Path, force: bool) -> Result<()> {
    if paths_refer_to_same_file(input, output)? {
        return Err(anyhow!(
            "Input and output must be different files: {}",
            input.display()
        ));
    }

    if output.exists() && !force {
        return Err(anyhow!(
            "Output already exists: {} (use --force to replace it)",
            output.display()
        ));
    }

    let parent = output_parent(output);
    if !parent.is_dir() {
        return Err(anyhow!(
            "Output directory does not exist: {}",
            parent.display()
        ));
    }
    validate_output_parent(parent)?;

    Ok(())
}

#[cfg(unix)]
fn validate_output_parent(parent: &Path) -> Result<()> {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    const STICKY: u32 = 0o1000;
    const GROUP_WRITE: u32 = 0o020;
    const OTHER_WRITE: u32 = 0o002;
    let canonical = fs::canonicalize(parent)?;
    let effective_uid = effective_uid();

    for path in parent
        .ancestors()
        .chain(canonical.ancestors())
        .filter(|path| !path.as_os_str().is_empty())
    {
        let metadata = fs::metadata(path)?;
        let mode = metadata.permissions().mode();
        validate_unix_owner(path, metadata.uid(), effective_uid)?;
        if mode & (GROUP_WRITE | OTHER_WRITE) != 0 && mode & STICKY == 0 {
            return Err(anyhow!(
                "Output path ancestor is writable by another principal: {}",
                path.display()
            ));
        }
    }
    Ok(())
}

#[cfg(unix)]
fn validate_unix_owner(path: &Path, owner_uid: u32, effective_uid: u32) -> Result<()> {
    if owner_uid != effective_uid && owner_uid != 0 {
        return Err(anyhow!(
            "Output path ancestor is owned by another principal: {}",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(unix)]
fn effective_uid() -> u32 {
    unsafe extern "C" {
        fn geteuid() -> u32;
    }

    unsafe { geteuid() }
}

#[cfg(windows)]
fn validate_output_parent(parent: &Path) -> Result<()> {
    let canonical = fs::canonicalize(parent)?;
    let current_sid = current_user_sddl_sid()?;
    for path in parent
        .ancestors()
        .chain(canonical.ancestors())
        .filter(|path| !path.as_os_str().is_empty())
    {
        validate_windows_output_directory(path, &current_sid)?;
    }
    Ok(())
}

#[cfg(windows)]
fn current_user_sddl_sid() -> Result<String> {
    use std::ffi::c_void;

    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER: u32 = 1;

    #[repr(C)]
    struct SidAndAttributes {
        sid: *mut c_void,
        attributes: u32,
    }

    #[repr(C)]
    struct TokenUser {
        user: SidAndAttributes,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
        fn GetTokenInformation(
            token: *mut c_void,
            information_class: u32,
            information: *mut c_void,
            size: u32,
            required_size: *mut u32,
        ) -> i32;
        fn ConvertSidToStringSidW(sid: *mut c_void, string: *mut *mut u16) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    let mut token = std::ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
        return Err(std::io::Error::last_os_error())
            .context("Failed to open the current process token");
    }

    let mut required = 0u32;
    let first = unsafe {
        GetTokenInformation(
            token,
            TOKEN_USER,
            std::ptr::null_mut(),
            0,
            &raw mut required,
        )
    };
    if first != 0 || required == 0 {
        let error = std::io::Error::last_os_error();
        unsafe {
            CloseHandle(token);
        }
        return Err(error).context("Failed to size current process token information");
    }

    let mut buffer = vec![0u8; required as usize];
    let succeeded = unsafe {
        GetTokenInformation(
            token,
            TOKEN_USER,
            buffer.as_mut_ptr().cast(),
            required,
            &raw mut required,
        )
    };
    if succeeded == 0 {
        let error = std::io::Error::last_os_error();
        unsafe {
            CloseHandle(token);
        }
        return Err(error).context("Failed to read current process token information");
    }

    let token_user = unsafe { &*(buffer.as_ptr().cast::<TokenUser>()) };
    let mut text = std::ptr::null_mut();
    let converted = unsafe { ConvertSidToStringSidW(token_user.user.sid, &raw mut text) };
    if converted == 0 {
        let error = std::io::Error::last_os_error();
        unsafe {
            CloseHandle(token);
        }
        return Err(error).context("Failed to format the current process SID");
    }

    let mut length = 0usize;
    unsafe {
        while *text.add(length) != 0 {
            length += 1;
        }
    }
    let sid = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) });
    unsafe {
        LocalFree(text.cast());
        CloseHandle(token);
    }
    Ok(sid)
}

#[cfg(windows)]
fn validate_windows_output_directory(parent: &Path, current_sid: &str) -> Result<()> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    const SE_FILE_OBJECT: u32 = 1;
    const OWNER_SECURITY_INFORMATION: u32 = 0x0000_0001;
    const DACL_SECURITY_INFORMATION: u32 = 0x0000_0004;
    const DIRECTORY_SECURITY_INFORMATION: u32 =
        OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION;
    const SDDL_REVISION_1: u32 = 1;
    const WRITE_ACCESS: u32 = 0x4000_0002
        | 0x4000_0004
        | 0x0000_0010
        | 0x0000_0040
        | 0x0001_0000
        | 0x0004_0000
        | 0x0008_0000
        | 0x1000_0000;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn GetNamedSecurityInfoW(
            object_name: *const u16,
            object_type: u32,
            information: u32,
            owner: *mut *mut c_void,
            group: *mut *mut c_void,
            dacl: *mut *mut c_void,
            sacl: *mut *mut c_void,
            security_descriptor: *mut *mut c_void,
        ) -> u32;
        fn ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor: *mut c_void,
            revision: u32,
            information: u32,
            string: *mut *mut u16,
            string_length: *mut u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    fn grants_directory_write(
        ace: &str,
        owner: &str,
        owner_is_trusted: bool,
        current_sid: &str,
    ) -> bool {
        let fields = ace.trim_matches(['(', ')']).split(';').collect::<Vec<_>>();
        if fields.len() != 6 || !matches!(fields[0], "A" | "OA") {
            return false;
        }
        let trustee_is_trusted = fields[5] == current_sid
            || matches!(fields[5], "SY" | "BA")
            || (owner_is_trusted && (matches!(fields[5], "OW") || fields[5] == owner));
        if fields[5].is_empty() || trustee_is_trusted {
            return false;
        }
        let rights = fields[2];
        let mask = rights
            .strip_prefix("0x")
            .and_then(|value| u32::from_str_radix(value, 16).ok());
        mask.is_some_and(|mask| mask & WRITE_ACCESS != 0)
            || ["GA", "GW", "WD", "WO", "DC", "SD"]
                .iter()
                .any(|right| rights.contains(right))
    }

    let path = parent
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let mut descriptor = std::ptr::null_mut();
    let status = unsafe {
        GetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DIRECTORY_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut descriptor,
        )
    };
    if status != 0 {
        return Err(std::io::Error::from_raw_os_error(status as i32)).with_context(|| {
            format!(
                "Failed to inspect output directory ACL {}",
                parent.display()
            )
        });
    }

    let mut text = std::ptr::null_mut();
    let converted = unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            descriptor,
            SDDL_REVISION_1,
            DIRECTORY_SECURITY_INFORMATION,
            &raw mut text,
            std::ptr::null_mut(),
        )
    };
    if converted == 0 {
        let error = std::io::Error::last_os_error();
        unsafe {
            LocalFree(descriptor);
        }
        return Err(error).with_context(|| {
            format!(
                "Failed to inspect output directory ACL {}",
                parent.display()
            )
        });
    }

    let mut length = 0usize;
    unsafe {
        while *text.add(length) != 0 {
            length += 1;
        }
    }
    let sddl = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) });
    unsafe {
        LocalFree(text.cast());
        LocalFree(descriptor);
    }

    let owner = sddl
        .strip_prefix("O:")
        .and_then(|rest| rest.find("G:").map(|end| &rest[..end]))
        .unwrap_or("");
    let owner_is_trusted = owner == current_sid || matches!(owner, "SY" | "BA");
    if !owner_is_trusted {
        return Err(anyhow!(
            "Output path ancestor is owned by another principal: {}",
            parent.display()
        ));
    }
    let broad_write = sddl
        .match_indices("(A;")
        .chain(sddl.match_indices("(OA;"))
        .any(|(start, _)| {
            let rest = &sddl[start..];
            rest.find(')').is_some_and(|end| {
                grants_directory_write(&rest[..=end], owner, owner_is_trusted, current_sid)
            })
        });
    if broad_write {
        return Err(anyhow!(
            "Output directory ACL allows another principal to add or remove children: {}",
            parent.display()
        ));
    }
    Ok(())
}

#[cfg(not(any(unix, windows)))]
fn validate_output_parent(_parent: &Path) -> Result<()> {
    Err(anyhow!(
        "Safe output-directory permission validation is unsupported on this platform"
    ))
}

fn output_parent(output: &Path) -> &Path {
    output
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}

fn verify_optimized_output(output: &Path) -> Result<Mp4Parser> {
    let verify_file = fs::File::open(output)
        .with_context(|| format!("Failed to open optimized output {}", output.display()))?;
    let mut verify_parser = Mp4Parser::new(verify_file);
    verify_parser
        .parse_atoms()
        .with_context(|| format!("Optimized output is not a valid MP4: {}", output.display()))?;
    if !verify_parser.is_optimized() {
        return Err(anyhow!(
            "Optimized output still has no moov atom before mdat: {}",
            output.display()
        ));
    }
    Ok(verify_parser)
}

fn stage_optimized_output(
    output: &Path,
    source: &MediaProperties,
    optimize: impl FnOnce(&Path) -> Result<()>,
) -> Result<(TemporaryOutput, Mp4Parser)> {
    let temporary = TemporaryOutput::create(output)?;
    optimize(temporary.path())?;
    temporary.verify_identity()?;
    let parser = verify_optimized_output(temporary.path())?;
    let actual =
        MediaProperties::read(temporary.path()).context("Failed to inspect optimized media")?;
    source.verify(&actual)?;
    temporary.verify_identity()?;
    Ok((temporary, parser))
}

struct TemporaryOutput {
    directory: PathBuf,
    path: PathBuf,
    identity: FileIdentity,
    file: Option<fs::File>,
    committed: bool,
}

impl TemporaryOutput {
    fn create(output: &Path) -> Result<Self> {
        let parent = output_parent(output);
        let directory = create_temporary_directory(parent)?;
        let path = directory.join("output.mp4");
        let file = create_temporary_file(&path)?;
        let identity = file_identity(&path)?;
        Ok(Self {
            directory,
            path,
            identity,
            file: Some(file),
            committed: false,
        })
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn verify_identity(&self) -> Result<()> {
        if file_identity(&self.path)? != self.identity {
            return Err(anyhow!(
                "Temporary output was replaced during optimization: {}",
                self.path.display()
            ));
        }
        Ok(())
    }

    fn commit(mut self, output: &Path, force: bool) -> Result<()> {
        self.verify_identity()?;
        drop(self.file.take());
        if force {
            replace_file(&self.path, output)?;
        } else {
            fs::hard_link(&self.path, output).with_context(|| {
                format!(
                    "Output appeared while optimization was running: {}",
                    output.display()
                )
            })?;
            self.committed = true;
        }
        self.committed = true;
        remove_committed_temporary(&self.path, &self.directory);
        Ok(())
    }
}

impl Drop for TemporaryOutput {
    fn drop(&mut self) {
        if !self.committed {
            drop(self.file.take());
            remove_uncommitted_temporary(&self.path, &self.directory);
        }
    }
}

#[cfg_attr(coverage, coverage(off))]
fn create_temporary_file(path: &Path) -> Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_WRITE: u32 = 0x2;
        options.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE);
    }
    options
        .open(path)
        .with_context(|| format!("Failed to create temporary output {}", path.display()))
}

#[cfg_attr(coverage, coverage(off))]
fn remove_uncommitted_temporary(path: &Path, directory: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != ErrorKind::NotFound
    {
        eprintln!(
            "Warning: failed to remove temporary output {}: {}",
            path.display(),
            error
        );
    }
    if let Err(error) = fs::remove_dir(directory)
        && error.kind() != ErrorKind::NotFound
    {
        eprintln!(
            "Warning: failed to remove temporary output directory {}: {}",
            directory.display(),
            error
        );
    }
}

#[cfg_attr(coverage, coverage(off))]
fn remove_committed_temporary(path: &Path, directory: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != ErrorKind::NotFound
    {
        eprintln!(
            "Warning: completed output was committed, but temporary file {} could not be removed: {}",
            path.display(),
            error
        );
    }
    if let Err(error) = fs::remove_dir(directory) {
        eprintln!(
            "Warning: completed output was committed, but temporary directory {} could not be removed: {}",
            directory.display(),
            error
        );
    }
}

#[cfg_attr(coverage, coverage(off))]
fn create_temporary_directory(parent: &Path) -> Result<PathBuf> {
    for _ in 0..1000 {
        let random_id = random_directory_id()?;
        let directory = parent.join(format!(".hamahiga-{random_id}"));
        let result = create_private_directory(&directory);
        match result {
            Ok(()) => return Ok(directory),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(error).with_context(|| {
                    format!(
                        "Failed to create private temporary directory in {}",
                        parent.display()
                    )
                });
            }
        }
    }
    Err(anyhow!(
        "Could not create a unique temporary directory in {}",
        parent.display()
    ))
}

#[cfg(unix)]
fn create_private_directory(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(path)
}

#[cfg(windows)]
fn create_private_directory(path: &Path) -> std::io::Result<()> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct SecurityAttributes {
        length: u32,
        descriptor: *mut c_void,
        inherit_handle: i32,
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn ConvertStringSecurityDescriptorToSecurityDescriptorW(
            string: *const u16,
            revision: u32,
            descriptor: *mut *mut c_void,
            descriptor_size: *mut u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateDirectoryW(path: *const u16, attributes: *const SecurityAttributes) -> i32;
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    let path = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let sddl = "D:P(A;OICI;GA;;;SY)(A;OICI;GA;;;OW)"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect::<Vec<_>>();
    let mut descriptor = std::ptr::null_mut();
    let converted = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &raw mut descriptor,
            std::ptr::null_mut(),
        )
    };
    if converted == 0 {
        return Err(std::io::Error::last_os_error());
    }

    let attributes = SecurityAttributes {
        length: std::mem::size_of::<SecurityAttributes>() as u32,
        descriptor,
        inherit_handle: 0,
    };
    let created = unsafe { CreateDirectoryW(path.as_ptr(), &attributes) };
    let error = std::io::Error::last_os_error();
    unsafe {
        LocalFree(descriptor);
    }
    if created == 0 { Err(error) } else { Ok(()) }
}

#[cfg(not(any(unix, windows)))]
fn create_private_directory(path: &Path) -> std::io::Result<()> {
    let _ = path;
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "private temporary directories are unsupported on this platform",
    ))
}

#[cfg(unix)]
fn random_directory_id() -> Result<String> {
    use std::io::Read;

    let mut random = [0u8; 16];
    fs::File::open("/dev/urandom")
        .context("Failed to open the operating-system random source")?
        .read_exact(&mut random)
        .context("Failed to read from the operating-system random source")?;
    Ok(encode_hex(&random))
}

#[cfg(windows)]
fn random_directory_id() -> Result<String> {
    use std::ffi::c_void;

    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x2;

    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(algorithm: *mut c_void, buffer: *mut u8, size: u32, flags: u32) -> i32;
    }

    let mut random = [0u8; 16];
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            random.as_mut_ptr(),
            random.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status < 0 {
        return Err(anyhow!("BCryptGenRandom failed with status 0x{status:08X}"));
    }
    Ok(encode_hex(&random))
}

#[cfg(not(any(unix, windows)))]
fn random_directory_id() -> Result<String> {
    Err(anyhow!(
        "Secure temporary directory generation is not supported on this platform"
    ))
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut encoded = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        encoded.push(char::from(HEX[usize::from(byte >> 4)]));
        encoded.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    encoded
}

#[cfg(not(windows))]
fn replace_file(source: &Path, destination: &Path) -> Result<()> {
    fs::rename(source, destination).with_context(|| {
        format!(
            "Failed to replace {} with {}",
            destination.display(),
            source.display()
        )
    })
}

#[cfg(windows)]
fn replace_file(source: &Path, destination: &Path) -> Result<()> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

    unsafe extern "system" {
        fn MoveFileExW(
            existing_file_name: *const u16,
            new_file_name: *const u16,
            flags: u32,
        ) -> i32;
    }

    fn wide(value: &OsStr) -> Vec<u16> {
        value.encode_wide().chain(std::iter::once(0)).collect()
    }

    let destination_display = destination.display().to_string();
    let source = wide(source.as_os_str());
    let destination = wide(destination.as_os_str());
    let succeeded = unsafe {
        MoveFileExW(
            source.as_ptr(),
            destination.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if succeeded == 0 {
        return Err(std::io::Error::last_os_error())
            .with_context(|| format!("Failed to atomically replace {}", destination_display));
    }
    Ok(())
}

fn warn_if_output_grew(input_size: u64, output_size: u64) {
    if output_size > input_size.saturating_add(input_size / 10) {
        println!("   ⚠️  Warning: Output file is >10% larger than input");
    }
}

fn paths_refer_to_same_file(input: &Path, output: &Path) -> Result<bool> {
    if input == output {
        return Ok(true);
    }

    if !output.exists() {
        return Ok(false);
    }

    if fs::canonicalize(input)? == fs::canonicalize(output)? {
        return Ok(true);
    }

    Ok(file_identity(input)? == file_identity(output)?)
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FileIdentity {
    device: u64,
    inode: u64,
}

#[cfg(unix)]
fn file_identity(path: &Path) -> Result<FileIdentity> {
    use std::os::unix::fs::MetadataExt;
    let metadata = fs::metadata(path)?;
    Ok(FileIdentity {
        device: metadata.dev(),
        inode: metadata.ino(),
    })
}

#[cfg(windows)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FileIdentity {
    volume_serial: u32,
    file_index_high: u32,
    file_index_low: u32,
}

#[cfg(windows)]
fn file_identity(path: &Path) -> Result<FileIdentity> {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    struct ByHandleFileInformation {
        attributes: u32,
        creation_time: FileTime,
        last_access_time: FileTime,
        last_write_time: FileTime,
        volume_serial: u32,
        file_size_high: u32,
        file_size_low: u32,
        links: u32,
        file_index_high: u32,
        file_index_low: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandle(
            file: *mut c_void,
            information: *mut ByHandleFileInformation,
        ) -> i32;
    }

    let file = fs::File::open(path)?;
    let mut information = unsafe { std::mem::zeroed::<ByHandleFileInformation>() };
    let succeeded =
        unsafe { GetFileInformationByHandle(file.as_raw_handle(), &raw mut information) };
    if succeeded == 0 {
        return Err(std::io::Error::last_os_error())
            .with_context(|| format!("Failed to identify file {}", path.display()));
    }
    Ok(FileIdentity {
        volume_serial: information.volume_serial,
        file_index_high: information.file_index_high,
        file_index_low: information.file_index_low,
    })
}

#[cfg(not(any(unix, windows)))]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct FileIdentity {
    canonical_path: PathBuf,
}

#[cfg(not(any(unix, windows)))]
fn file_identity(path: &Path) -> Result<FileIdentity> {
    Ok(FileIdentity {
        canonical_path: fs::canonicalize(path)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(0);
    const UNOPTIMIZED_MP4: &[u8] = include_bytes!("../tests/fixtures/unoptimized.mp4");
    const CHAPTERED_MP4: &[u8] = include_bytes!("../tests/fixtures/chaptered.mp4");

    fn fixture(tag: &str) -> PathBuf {
        media_fixture(tag, UNOPTIMIZED_MP4)
    }

    fn media_fixture(tag: &str, bytes: &[u8]) -> PathBuf {
        let id = NEXT_TEST_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("hamahiga-{tag}-{}-{id}.mp4", std::process::id()));
        fs::write(&path, bytes).unwrap();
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
        let error = optimize_file(
            &input,
            &input.with_extension("out.mp4"),
            500,
            false,
            false,
            false,
        )
        .unwrap_err();
        assert!(error.to_string().contains("Input file not found"));
        let error = run(Cli {
            command: Commands::Optimize {
                input,
                output: Some(std::env::temp_dir().join("hamahiga-missing-output.mp4")),
                inter: 500,
                use_ffmpeg: false,
                force: false,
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
                force: false,
            },
            verbose: false,
        })
        .unwrap();
        assert_eq!(
            fs::read(&input).unwrap(),
            fs::read(&default_output).unwrap()
        );

        let error = run(Cli {
            command: Commands::Optimize {
                input: input.clone(),
                output: Some(input.clone()),
                inter: 500,
                use_ffmpeg: false,
                force: true,
            },
            verbose: true,
        })
        .unwrap_err();
        assert!(error.to_string().contains("different files"));

        let alias = std::fs::canonicalize(&input).unwrap();
        let error = optimize_file(&input, &alias, 500, false, true, false).unwrap_err();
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
                force: false,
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
            optimize_file(&input, &output, 0, false, false, verbose).unwrap();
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
    fn ffmpeg_backend_optimizes_without_external_processes() {
        let input = media_fixture("ffmpeg-input", CHAPTERED_MP4);
        let output = input.with_extension("optimized.mp4");

        optimize_file(&input, &output, 500, true, false, false).unwrap();

        assert_optimized(&output);
        ffmpeg_wrapper::assert_fixture_tracks_preserved(&input, &output);
        let _ = fs::remove_file(input);
        let _ = fs::remove_file(output);
    }

    #[test]
    fn ffmpeg_preserves_nero_chapters_and_does_not_publish_a_lossy_result() {
        let mut bytes = UNOPTIMIZED_MP4.to_vec();
        let moov = bytes
            .windows(4)
            .rposition(|window| window == b"moov")
            .unwrap()
            - 4;
        assert_eq!(
            u32::from_be_bytes(bytes[moov..moov + 4].try_into().unwrap()) as usize,
            bytes.len() - moov
        );
        // A version-one Nero chapter list with a single chapter starting at zero.
        bytes.extend_from_slice(
            b"\0\0\0\x29udta\0\0\0\x21chpl\x01\0\0\0\0\0\0\0\x01\0\0\0\0\0\0\0\0\x07Opening",
        );
        let size = u32::try_from(bytes.len() - moov).unwrap();
        bytes[moov..moov + 4].copy_from_slice(&size.to_be_bytes());
        let input = media_fixture("nero-chapters", &bytes);
        let no_chapters = fixture("without-chapters");
        let output = input.with_extension("optimized.mp4");
        fs::write(&output, b"existing destination").unwrap();

        let source = MediaProperties::read(&input).unwrap();
        let error = stage_optimized_output(&output, &source, |path| {
            FfmpegOptimizer::optimize(&no_chapters, path, false)
        })
        .err()
        .expect("a backend result without the chapter must fail verification");
        assert!(error.to_string().contains("Chapter count changed"));
        assert_eq!(fs::read(&output).unwrap(), b"existing destination");
        assert_eq!(fs::read(&input).unwrap(), bytes);

        optimize_file(&input, &output, 500, true, true, false).unwrap();
        assert_optimized(&output);
        fs::remove_file(no_chapters).unwrap();
        fs::remove_file(input).unwrap();
        fs::remove_file(output).unwrap();
    }

    #[cfg(has_libgpac)]
    #[test]
    fn gpac_backend_optimizes_without_external_processes() {
        let input = media_fixture("gpac-input", CHAPTERED_MP4);
        let output = input.with_extension("optimized.mp4");

        let source = MediaProperties::read(&input).unwrap();
        let (temporary, _) = stage_optimized_output(&output, &source, |path| {
            GpacOptimizer::optimize(&input, path, 500, false)
        })
        .unwrap();
        temporary.commit(&output, false).unwrap();
        assert_optimized(&output);
        ffmpeg_wrapper::assert_fixture_tracks_preserved(&input, &output);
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

    #[test]
    fn existing_output_requires_force_and_is_replaced_only_after_success() {
        let input = atom_file(
            "existing-output-input",
            &[(b"moov", &[1u8; 4][..]), (b"mdat", &[2u8; 8][..])],
        );
        let output = input.with_extension("existing.mp4");
        fs::write(&output, b"keep me").unwrap();

        let error = optimize_file(&input, &output, 500, false, false, false).unwrap_err();
        assert!(error.to_string().contains("--force"));
        assert_eq!(fs::read(&output).unwrap(), b"keep me");

        optimize_file(&input, &output, 500, false, true, false).unwrap();
        assert_eq!(fs::read(&output).unwrap(), fs::read(&input).unwrap());
        fs::remove_file(input).unwrap();
        fs::remove_file(output).unwrap();
    }

    #[test]
    fn rejects_hard_link_alias_even_with_force() {
        let input = fixture("hardlink-alias");
        let hard_link = input.with_extension("hardlink.mp4");
        fs::hard_link(&input, &hard_link).unwrap();

        let error = optimize_file(&input, &hard_link, 500, true, true, false).unwrap_err();
        assert!(error.to_string().contains("different files"));

        fs::remove_file(hard_link).unwrap();
        fs::remove_file(input).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_alias_even_with_force() {
        use std::os::unix::fs::symlink;

        let input = fixture("symlink-alias");
        let symbolic_link = input.with_extension("symlink.mp4");
        symlink(&input, &symbolic_link).unwrap();

        let error = optimize_file(&input, &symbolic_link, 500, true, true, false).unwrap_err();
        assert!(error.to_string().contains("different files"));

        fs::remove_file(symbolic_link).unwrap();
        fs::remove_file(input).unwrap();
    }

    #[test]
    fn temporary_output_is_removed_when_it_is_not_committed() {
        let input = fixture("temporary-cleanup");
        let output = input.with_extension("temporary-output.mp4");
        let temporary_path = {
            let temporary = TemporaryOutput::create(&output).unwrap();
            temporary.path().to_path_buf()
        };
        assert!(!temporary_path.exists());
        assert!(
            output
                .parent()
                .unwrap()
                .read_dir()
                .unwrap()
                .all(|entry| { entry.unwrap().path() != temporary_path })
        );
        fs::remove_file(input).unwrap();
    }

    #[test]
    fn output_directory_and_verification_fail_closed() {
        let input = fixture("fail-closed-input");
        let missing_parent = input.with_file_name("missing-parent/optimized.mp4");
        let error = optimize_file(&input, &missing_parent, 500, true, false, false).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Output directory does not exist")
        );

        let missing = input.with_extension("missing.mp4");
        assert!(verify_optimized_output(&missing).is_err());

        let malformed = input.with_extension("malformed.mp4");
        fs::write(&malformed, b"bad").unwrap();
        assert!(verify_optimized_output(&malformed).is_err());

        let unoptimized = input.with_extension("unoptimized-copy.mp4");
        fs::copy(&input, &unoptimized).unwrap();
        assert!(verify_optimized_output(&unoptimized).is_err());

        fs::remove_file(unoptimized).unwrap();
        fs::remove_file(malformed).unwrap();
        fs::remove_file(input).unwrap();
    }

    #[test]
    fn temporary_output_creation_and_commit_reject_races() {
        let input = fixture("commit-race");
        let output = input.with_extension("commit-race-output.mp4");

        let missing_parent = input.with_file_name("missing-temp-parent/output.mp4");
        assert!(TemporaryOutput::create(&missing_parent).is_err());

        let temporary = TemporaryOutput::create(&output).unwrap();
        fs::write(&output, b"created by another process").unwrap();
        assert!(temporary.commit(&output, false).is_err());
        assert_eq!(fs::read(&output).unwrap(), b"created by another process");

        assert!(replace_file(Path::new("missing-source.mp4"), &output).is_err());
        assert_eq!(fs::read(&output).unwrap(), b"created by another process");

        fs::remove_file(output).unwrap();
        fs::remove_file(input).unwrap();
    }

    #[test]
    fn relative_output_uses_current_directory() {
        assert_eq!(output_parent(Path::new("output.mp4")), Path::new("."));
        assert_eq!(
            output_parent(Path::new("directory/output.mp4")),
            Path::new("directory")
        );
    }

    #[cfg(unix)]
    #[test]
    fn rejects_output_directory_writable_by_another_principal() {
        use std::os::unix::fs::PermissionsExt;

        assert!(
            validate_unix_owner(Path::new("/owned-by-another-user"), 1234, 5678)
                .unwrap_err()
                .to_string()
                .contains("owned by another principal")
        );
        validate_unix_owner(Path::new("/trusted-root"), 0, 5678).unwrap();
        validate_unix_owner(Path::new("/owned-by-process"), 5678, 5678).unwrap();

        let id = NEXT_TEST_ID.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "hamahiga-directory-permissions-{}-{id}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o770)).unwrap();

        let error = validate_output_parent(&root).unwrap_err();
        assert!(error.to_string().contains("writable by another principal"));

        fs::set_permissions(&root, fs::Permissions::from_mode(0o1770)).unwrap();
        validate_output_parent(&root).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn temporary_output_detects_file_replacement() {
        let input = fixture("temporary-replacement");
        let output = input.with_extension("temporary-replacement-output.mp4");
        let temporary = TemporaryOutput::create(&output).unwrap();
        fs::remove_file(temporary.path()).unwrap();
        fs::write(temporary.path(), b"substitute").unwrap();

        let error = temporary.verify_identity().unwrap_err();
        assert!(error.to_string().contains("replaced during optimization"));

        fs::remove_file(input).unwrap();
    }

    #[test]
    fn random_temporary_directory_ids_are_hex_and_nonempty() {
        let first = random_directory_id().unwrap();
        let second = random_directory_id().unwrap();
        assert_eq!(first.len(), 32);
        assert!(first.bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(first, second);
    }

    #[cfg(unix)]
    #[test]
    fn temporary_directory_is_private() {
        use std::os::unix::fs::PermissionsExt;

        let input = fixture("private-temporary");
        let output = input.with_extension("private-output.mp4");
        let temporary = TemporaryOutput::create(&output).unwrap();
        let mode = fs::metadata(&temporary.directory)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700);

        fs::remove_file(input).unwrap();
    }
}
