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

pub struct MediaProperties {
    tracks: Vec<Track>,
    chapters: Vec<Chapter>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Track {
    kind: u32,
    codec: u32,
    width: i32,
    height: i32,
    channels: i32,
    sample_rate: i32,
    language: Vec<u8>,
}

struct Chapter {
    start: i64,
    end: i64,
    time_base: ffi::AVRational,
    title: Vec<u8>,
}

impl MediaProperties {
    pub fn read(path: &Path) -> Result<Self> {
        let input = InputContext::open(path)?;
        let mut tracks = Vec::new();
        let mut chapters = Vec::new();
        unsafe {
            let ctx = &*input.0;
            for index in 0..ctx.nb_streams as usize {
                let stream = &**ctx.streams.add(index);
                if is_chapter_carrier(stream, ctx.nb_chapters) {
                    continue;
                }
                let codec = &*stream.codecpar;
                let mut language = metadata_value(stream.metadata, c"language");
                if language == b"und" {
                    language.clear();
                }
                tracks.push(Track {
                    kind: codec.codec_type as u32,
                    codec: codec.codec_id as u32,
                    width: codec.width,
                    height: codec.height,
                    channels: codec.ch_layout.nb_channels,
                    sample_rate: codec.sample_rate,
                    language,
                });
            }
            for index in 0..ctx.nb_chapters as usize {
                let chapter = &**ctx.chapters.add(index);
                chapters.push(Chapter {
                    start: chapter.start,
                    end: chapter.end,
                    time_base: chapter.time_base,
                    title: metadata_value(chapter.metadata, c"title"),
                });
            }
        }
        if tracks.is_empty() {
            return Err(anyhow!("No media tracks found in {}", path.display()));
        }
        tracks.sort_unstable();
        Ok(Self { tracks, chapters })
    }

    pub fn verify(&self, output: &Self) -> Result<()> {
        if self.tracks != output.tracks {
            return Err(anyhow!(
                "Media track count or properties changed ({} input, {} output)",
                self.tracks.len(),
                output.tracks.len()
            ));
        }
        if self.chapters.len() != output.chapters.len() {
            return Err(anyhow!(
                "Chapter count changed ({} input, {} output)",
                self.chapters.len(),
                output.chapters.len()
            ));
        }
        for (index, (input, output)) in self.chapters.iter().zip(&output.chapters).enumerate() {
            if input.title != output.title
                || !same_timestamp(input.start, input.time_base, output.start, output.time_base)
                || !same_timestamp(input.end, input.time_base, output.end, output.time_base)
            {
                return Err(anyhow!("Title or timing changed for chapter {}", index + 1));
            }
        }
        Ok(())
    }
}

unsafe fn metadata_value(metadata: *const ffi::AVDictionary, key: &CStr) -> Vec<u8> {
    let entry = unsafe { ffi::av_dict_get(metadata, key.as_ptr(), ptr::null(), 0) };
    if entry.is_null() {
        Vec::new()
    } else {
        unsafe { CStr::from_ptr((*entry).value).to_bytes().to_vec() }
    }
}

fn same_timestamp(a: i64, a_base: ffi::AVRational, b: i64, b_base: ffi::AVRational) -> bool {
    if a == ffi::AV_NOPTS_VALUE || b == ffi::AV_NOPTS_VALUE {
        return a == b;
    }
    if a_base.num <= 0 || a_base.den <= 0 || b_base.num <= 0 || b_base.den <= 0 {
        return false;
    }
    // Compare in a common time base, allowing half a tick of the coarser clock.
    let a_tick = i128::from(a_base.num) * i128::from(b_base.den);
    let b_tick = i128::from(b_base.num) * i128::from(a_base.den);
    (i128::from(a) * a_tick - i128::from(b) * b_tick).abs() <= a_tick.max(b_tick) / 2
}

impl InputContext {
    fn open(path: &Path) -> Result<Self> {
        let path = path_to_c_string(path)?;
        let mut input = Self(ptr::null_mut());
        let result = unsafe {
            ffi::avformat_open_input(&mut input.0, path.as_ptr(), ptr::null(), ptr::null_mut())
        };
        if result < 0 {
            return Err(ffmpeg_error("opening input with FFmpeg", result));
        }
        let result = unsafe { ffi::avformat_find_stream_info(input.0, ptr::null_mut()) };
        if result < 0 {
            return Err(ffmpeg_error("reading input stream information", result));
        }
        Ok(input)
    }
}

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
fn copy_streams(
    input: *mut ffi::AVFormatContext,
    output: *mut ffi::AVFormatContext,
) -> Result<Vec<Option<usize>>> {
    unsafe {
        let mut stream_map = Vec::with_capacity((*input).nb_streams as usize);
        for index in 0..(*input).nb_streams {
            let input_stream = *(*input).streams.add(index as usize);
            if is_chapter_carrier(&*input_stream, (*input).nb_chapters) {
                stream_map.push(None);
                continue;
            }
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

            stream_map.push(Some((*output_stream).index as usize));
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

        Ok(stream_map)
    }
}

fn is_chapter_carrier(stream: &ffi::AVStream, chapter_count: u32) -> bool {
    // The MOV demuxer marks chapter text tracks as discarded binary data.
    let codec = unsafe { &*stream.codecpar };
    chapter_count != 0
        && codec.codec_type == ffi::AVMediaType::AVMEDIA_TYPE_DATA
        && codec.codec_id == ffi::AVCodecID::AV_CODEC_ID_BIN_DATA
        && codec.codec_tag == u32::from_le_bytes(*b"text")
        && stream.discard == ffi::AVDiscard::AVDISCARD_ALL
}

fn copy_chapters(input: &InputContext, output: &mut OutputContext) -> Result<()> {
    unsafe {
        let input = &*input.0;
        if input.nb_chapters == 0 {
            return Ok(());
        }
        let output = &mut *output.ptr;
        output.chapters =
            ffi::av_calloc(input.nb_chapters as usize, size_of::<*mut ffi::AVChapter>()).cast();
        if output.chapters.is_null() {
            return Err(anyhow!("FFmpeg could not allocate the output chapter list"));
        }
        for index in 0..input.nb_chapters as usize {
            let source = &**input.chapters.add(index);
            let chapter = ffi::av_mallocz(size_of::<ffi::AVChapter>()).cast::<ffi::AVChapter>();
            if chapter.is_null() {
                return Err(anyhow!("FFmpeg could not allocate chapter {}", index + 1));
            }
            chapter.write(ffi::AVChapter {
                id: source.id,
                time_base: source.time_base,
                start: source.start,
                end: source.end,
                metadata: ptr::null_mut(),
            });
            output.chapters.add(index).write(chapter);
            output.nb_chapters += 1;
            let result = ffi::av_dict_copy(&raw mut (*chapter).metadata, source.metadata, 0);
            if result < 0 {
                return Err(ffmpeg_error(
                    &format!("copying metadata for chapter {}", index + 1),
                    result,
                ));
            }
        }
        Ok(())
    }
}

#[cfg_attr(coverage, coverage(off))]
fn optimize_mp4(input: &Path, output: &Path) -> Result<()> {
    let output_path = path_to_c_string(output)?;
    let format_name = CString::new("mp4")?;
    let movflags = CString::new("movflags")?;
    let faststart = CString::new("+faststart")?;

    let input_ctx = InputContext::open(input)?;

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

    let stream_map = copy_streams(input_ctx.0, output_ctx.ptr)?;
    copy_chapters(&input_ctx, &mut output_ctx)?;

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

        let stream_index = unsafe { (*packet.0).stream_index } as usize;
        let output_index = stream_map.get(stream_index).ok_or_else(|| {
            anyhow!("FFmpeg returned packet for invalid stream index {stream_index}")
        })?;

        unsafe {
            let Some(output_index) = *output_index else {
                ffi::av_packet_unref(packet.0);
                continue;
            };
            let input_stream = *(*input_ctx.0).streams.add(stream_index);
            let output_stream = *(*output_ctx.ptr).streams.add(output_index);
            (*packet.0).stream_index = (*output_stream).index;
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
    if output_ctx.io_opened {
        let io_error = unsafe {
            let io = (*output_ctx.ptr).pb;
            ffi::avio_flush(io);
            (*io).error
        };
        let result = unsafe { ffi::avio_closep(&raw mut (*output_ctx.ptr).pb) };
        output_ctx.io_opened = false;
        if io_error < 0 {
            return Err(ffmpeg_error("flushing the output MP4", io_error));
        }
        if result < 0 {
            return Err(ffmpeg_error("closing the output MP4", result));
        }
    }
    Ok(())
}

#[cfg(test)]
pub fn assert_fixture_tracks_preserved(input: &Path, output: &Path) {
    fn packets(path: &Path) -> Vec<Vec<Vec<u8>>> {
        let input = InputContext::open(path).unwrap();
        let packet = Packet::allocate().unwrap();
        let mut packets = vec![Vec::new(); unsafe { (*input.0).nb_streams } as usize];
        unsafe {
            let ctx = input.0;
            assert_eq!(
                metadata_value((*ctx).metadata, c"title"),
                b"Hamahiga preservation fixture"
            );
            assert_eq!((*ctx).nb_chapters, 2);
            for (index, title) in [b"Opening", b"Closing"].into_iter().enumerate() {
                assert_eq!(
                    metadata_value((**(*ctx).chapters.add(index)).metadata, c"title"),
                    title
                );
            }
            loop {
                let result = ffi::av_read_frame(input.0, packet.0);
                if result == ffi::AVERROR_EOF {
                    break;
                }
                assert!(result >= 0, "{}", ffmpeg_error("reading packet", result));
                let pkt = &*packet.0;
                let stream = &**(*ctx).streams.add(pkt.stream_index as usize);
                let kind = (*stream.codecpar).codec_type;
                if pkt.size > 0
                    && matches!(
                        kind,
                        ffi::AVMediaType::AVMEDIA_TYPE_AUDIO | ffi::AVMediaType::AVMEDIA_TYPE_VIDEO
                    )
                {
                    let bytes = std::slice::from_raw_parts(pkt.data, pkt.size as usize);
                    packets[pkt.stream_index as usize].push(bytes.to_vec());
                }
                ffi::av_packet_unref(packet.0);
            }
        }
        packets.retain(|stream| !stream.is_empty());
        assert_eq!(packets.len(), 3, "a video track and two audio tracks");
        packets
    }

    assert_eq!(packets(input), packets(output));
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
