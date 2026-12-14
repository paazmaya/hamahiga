use anyhow::{Result, anyhow};
use ffmpeg_sys_next as ffi;
use std::ffi::{CStr, CString, c_char};
use std::path::Path;
use std::ptr;

pub struct FfmpegOptimizer;

impl FfmpegOptimizer {
    pub fn optimize(input: &Path, output: &Path, verbose: bool) -> Result<()> {
        if verbose {
            println!("⚙️  FFmpeg (direct libavformat bindings)");
        }

        optimize_mp4(input, output)
    }
}

struct InputContext(*mut ffi::AVFormatContext);

impl Drop for InputContext {
    #[cfg_attr(coverage, coverage(off))]
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ffi::avformat_close_input(&mut self.0);
            }
        }
    }
}

struct OutputContext {
    ptr: *mut ffi::AVFormatContext,
    io_opened: bool,
}

impl Drop for OutputContext {
    #[cfg_attr(coverage, coverage(off))]
    fn drop(&mut self) {
        if self.ptr.is_null() {
            return;
        }

        unsafe {
            if self.io_opened && !(*self.ptr).pb.is_null() {
                ffi::avio_closep(&raw mut (*self.ptr).pb);
            }
            ffi::avformat_free_context(self.ptr);
        }
    }
}

struct Packet(*mut ffi::AVPacket);

impl Packet {
    #[cfg_attr(coverage, coverage(off))]
    fn allocate() -> Result<Self> {
        let ptr = unsafe { ffi::av_packet_alloc() };
        if ptr.is_null() {
            Err(anyhow!("FFmpeg could not allocate a packet"))
        } else {
            Ok(Self(ptr))
        }
    }
}

impl Drop for Packet {
    #[cfg_attr(coverage, coverage(off))]
    fn drop(&mut self) {
        unsafe {
            ffi::av_packet_free(&mut self.0);
        }
    }
}

#[cfg_attr(coverage, coverage(off))]
fn ffmpeg_error(operation: &str, code: i32) -> anyhow::Error {
    let mut buffer = [0 as c_char; 256];
    let result = unsafe { ffi::av_strerror(code, buffer.as_mut_ptr(), buffer.len()) };
    if result == 0 {
        let message = unsafe { CStr::from_ptr(buffer.as_ptr()) }
            .to_string_lossy()
            .into_owned();
        anyhow!("{operation}: {message} (FFmpeg error {code})")
    } else {
        anyhow!("{operation}: FFmpeg error {code}")
    }
}

fn path_to_c_string(path: &Path) -> Result<CString> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        CString::new(path.as_os_str().as_bytes())
            .map_err(|_| anyhow!("Path contains a null byte: {}", path.display()))
    }

    #[cfg(windows)]
    {
        CString::new(path.as_os_str().as_encoded_bytes())
            .map_err(|_| anyhow!("Path contains a null byte: {}", path.display()))
    }

    #[cfg(not(any(unix, windows)))]
    {
        let value = path
            .to_str()
            .ok_or_else(|| anyhow!("Path is not valid UTF-8: {}", path.display()))?;
        CString::new(value).map_err(|_| anyhow!("Path contains a null byte: {}", path.display()))
    }
}

#[cfg_attr(coverage, coverage(off))]
fn copy_streams(input: *mut ffi::AVFormatContext, output: *mut ffi::AVFormatContext) -> Result<()> {
    unsafe {
        for index in 0..(*input).nb_streams {
            let input_stream = *(*input).streams.add(index as usize);
            let output_stream = ffi::avformat_new_stream(output, ptr::null());
            if output_stream.is_null() {
                return Err(anyhow!("FFmpeg could not create output stream {}", index));
            }

            let result =
                ffi::avcodec_parameters_copy((*output_stream).codecpar, (*input_stream).codecpar);
            if result < 0 {
                return Err(ffmpeg_error(
                    &format!("copying stream {} codec parameters", index),
                    result,
                ));
            }

            (*output_stream).time_base = (*input_stream).time_base;
            (*output_stream).avg_frame_rate = (*input_stream).avg_frame_rate;
            (*output_stream).r_frame_rate = (*input_stream).r_frame_rate;
            (*output_stream).sample_aspect_ratio = (*input_stream).sample_aspect_ratio;
            (*output_stream).disposition = (*input_stream).disposition;

            let result = ffi::av_dict_copy(
                &raw mut (*output_stream).metadata,
                (*input_stream).metadata,
                0,
            );
            if result < 0 {
                return Err(ffmpeg_error(
                    &format!("copying stream {} metadata", index),
                    result,
                ));
            }
        }

        let result = ffi::av_dict_copy(&raw mut (*output).metadata, (*input).metadata, 0);
        if result < 0 {
            return Err(ffmpeg_error("copying container metadata", result));
        }

        Ok(())
    }
}

#[cfg_attr(coverage, coverage(off))]
fn optimize_mp4(input: &Path, output: &Path) -> Result<()> {
    let input_path = path_to_c_string(input)?;
    let output_path = path_to_c_string(output)?;
    let format_name = CString::new("mp4")?;
    let movflags = CString::new("movflags")?;
    let faststart = CString::new("+faststart")?;

    let mut input_ctx = InputContext(ptr::null_mut());
    let result = unsafe {
        ffi::avformat_open_input(
            &mut input_ctx.0,
            input_path.as_ptr(),
            ptr::null(),
            ptr::null_mut(),
        )
    };
    if result < 0 {
        return Err(ffmpeg_error("opening input with FFmpeg", result));
    }

    let result = unsafe { ffi::avformat_find_stream_info(input_ctx.0, ptr::null_mut()) };
    if result < 0 {
        return Err(ffmpeg_error("reading input stream information", result));
    }

    let mut output_ptr = ptr::null_mut();
    let result = unsafe {
        ffi::avformat_alloc_output_context2(
            &mut output_ptr,
            ptr::null(),
            format_name.as_ptr(),
            output_path.as_ptr(),
        )
    };
    if result < 0 || output_ptr.is_null() {
        return Err(ffmpeg_error("creating the output MP4 context", result));
    }
    let mut output_ctx = OutputContext {
        ptr: output_ptr,
        io_opened: false,
    };

    copy_streams(input_ctx.0, output_ctx.ptr)?;

    let output_flags = unsafe { (*(*output_ctx.ptr).oformat).flags };
    if output_flags & ffi::AVFMT_NOFILE == 0 {
        let result = unsafe {
            ffi::avio_open(
                &raw mut (*output_ctx.ptr).pb,
                output_path.as_ptr(),
                ffi::AVIO_FLAG_WRITE,
            )
        };
        if result < 0 {
            return Err(ffmpeg_error("opening FFmpeg output", result));
        }
        output_ctx.io_opened = true;
    }

    let mut options = ptr::null_mut();
    let result =
        unsafe { ffi::av_dict_set(&mut options, movflags.as_ptr(), faststart.as_ptr(), 0) };
    if result < 0 {
        unsafe {
            ffi::av_dict_free(&mut options);
        }
        return Err(ffmpeg_error("setting FFmpeg fast-start options", result));
    }

    let result = unsafe { ffi::avformat_write_header(output_ctx.ptr, &mut options) };
    unsafe {
        ffi::av_dict_free(&mut options);
    }
    if result < 0 {
        return Err(ffmpeg_error("writing the output MP4 header", result));
    }
    let packet = Packet::allocate()?;
    loop {
        let result = unsafe { ffi::av_read_frame(input_ctx.0, packet.0) };
        if result == ffi::AVERROR_EOF {
            break;
        }
        if result < 0 {
            return Err(ffmpeg_error("reading an input packet", result));
        }

        let stream_index = unsafe { (*packet.0).stream_index };
        if stream_index < 0 || stream_index as u32 >= unsafe { (*input_ctx.0).nb_streams } {
            return Err(anyhow!(
                "FFmpeg returned packet for invalid stream index {stream_index}"
            ));
        }

        unsafe {
            let input_stream = *(*input_ctx.0).streams.add(stream_index as usize);
            let output_stream = *(*output_ctx.ptr).streams.add(stream_index as usize);
            ffi::av_packet_rescale_ts(
                packet.0,
                (*input_stream).time_base,
                (*output_stream).time_base,
            );
            (*packet.0).pos = -1;

            let result = ffi::av_interleaved_write_frame(output_ctx.ptr, packet.0);
            if result < 0 {
                return Err(ffmpeg_error("writing an output packet", result));
            }
        }
    }

    let result = unsafe { ffi::av_interleaved_write_frame(output_ctx.ptr, ptr::null_mut()) };
    if result < 0 {
        return Err(ffmpeg_error("flushing FFmpeg packet queues", result));
    }

    let result = unsafe { ffi::av_write_trailer(output_ctx.ptr) };
    if result < 0 {
        return Err(ffmpeg_error("writing the output MP4 trailer", result));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{ffmpeg_error, path_to_c_string};
    use std::ffi::OsString;

    #[test]
    fn error_message_contains_operation_and_ffmpeg_code() {
        let error = ffmpeg_error("opening test input", -1);
        let message = error.to_string();

        assert!(message.contains("opening test input"));
        assert!(message.contains("FFmpeg error -1"));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_paths_containing_null_bytes() {
        use std::os::unix::ffi::OsStringExt;

        let path = std::path::PathBuf::from(OsString::from_vec(b"bad\0path".to_vec()));
        assert!(
            path_to_c_string(&path)
                .unwrap_err()
                .to_string()
                .contains("null byte")
        );
    }

    #[test]
    fn converts_normal_paths_for_ffi() {
        assert_eq!(
            path_to_c_string(std::path::Path::new("input.mp4"))
                .unwrap()
                .to_bytes(),
            b"input.mp4"
        );
    }
}
