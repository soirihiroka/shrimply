//! Open local and remote media with cancellable FFmpeg stream probing.
use ffmpeg_next::{
    self as ffmpeg,
    format::context::{Input, StreamIo},
    media::Type,
    sys,
};
use shrimply_asset::AssetSnapshot;
use std::path::Path;

pub fn open(path: impl AsRef<Path>) -> Result<Input, ffmpeg::Error> {
    open_with_interrupt(path.as_ref(), || false)
}

pub fn open_with_interrupt(
    path: &Path,
    cancelled: impl FnMut() -> bool + Send + 'static,
) -> Result<Input, ffmpeg::Error> {
    // ffmpeg-next converts filenames to C strings internally. Reject unrepresentable
    // names before its unchecked conversion can panic on a user-selected file.
    let path = path
        .to_str()
        .filter(|name| !name.as_bytes().contains(&0))
        .ok_or(ffmpeg::Error::InvalidData)?;
    ffmpeg::format::input_with_interrupt(path, cancelled).and_then(finish_probe)
}

pub fn open_asset_with_interrupt(
    asset: &AssetSnapshot,
    cancelled: impl FnMut() -> bool + Send + 'static,
) -> Result<Input, String> {
    let reader = asset.seekable_reader().map_err(|error| error.to_string())?;
    let Some(reader) = reader else {
        return open_with_interrupt(asset.path(), cancelled).map_err(|error| error.to_string());
    };
    open_reader(reader, cancelled)
}

pub fn open_video_with_interrupt(
    asset: &AssetSnapshot,
    track: u32,
    isolated: bool,
    cancelled: impl FnMut() -> bool + Clone + Send + 'static,
) -> Result<(Input, usize), String> {
    let input = if isolated {
        open_reader(
            asset.open_reader().map_err(|error| error.to_string())?,
            cancelled.clone(),
        )?
    } else {
        open_asset_with_interrupt(asset, cancelled.clone())?
    };
    let stream = input
        .streams()
        .filter(|s| stream_kind(s) == StreamKind::Video)
        .nth(track as usize)
        .ok_or_else(|| format!("video stream {track} not found"))?;
    let index = stream.index();
    // Keep FFmpeg's file handling unless a local raw stream has large indexed packets.
    #[cfg(unix)]
    if !isolated
        && !asset.asset().has_bound_reader()
        && stream.parameters().id() == ffmpeg::codec::Id::RAWVIDEO
        && input
            .format()
            .name()
            .split(',')
            .any(|name| matches!(name, "mov" | "avi"))
        && unsafe { sys::avformat_index_get_entry(stream.as_ptr().cast_mut(), 0).as_ref() }
            .is_some_and(|entry| entry.size() > RAW_CHUNK_BYTES as i32)
    {
        let file = std::fs::File::open(asset.path()).map_err(|e| e.to_string())?;
        asset.verify_current()?;
        return Ok((open_reader(Box::new(RawVideoFile(file)), cancelled)?, index));
    }
    Ok((input, index))
}

#[cfg(unix)]
const RAW_CHUNK_BYTES: usize = 4 * 1024 * 1024;

#[cfg(unix)]
struct RawVideoFile(std::fs::File);

#[cfg(unix)]
impl std::io::Seek for RawVideoFile {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}

#[cfg(unix)]
impl std::io::Read for RawVideoFile {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        use rayon::prelude::*;
        use std::{io::Seek, os::unix::fs::FileExt};

        // A single 4K 4:2:2 frame is nearly 16 MiB. Split large requests into
        // at most four disjoint reads without changing FFmpeg's packet order.
        if buf.len() <= RAW_CHUNK_BYTES {
            return self.0.read(buf);
        }
        let start = self.0.stream_position()?;
        let chunk = RAW_CHUNK_BYTES.max(buf.len().div_ceil(4));
        let result = buf
            .par_chunks_mut(chunk)
            .enumerate()
            .try_for_each(|(i, part)| self.0.read_exact_at(part, start + (i * chunk) as u64));
        match result {
            Ok(()) => {
                self.0.seek_relative(buf.len() as i64)?;
                Ok(buf.len())
            }
            // Positional reads leave the cursor intact for a final short read.
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => self.0.read(buf),
            Err(e) => Err(e),
        }
    }
}

struct TrackedReader {
    inner: Box<dyn shrimply_asset::ReadSeek>,
    last_error: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

impl std::io::Read for TrackedReader {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf).inspect_err(|err| {
            *self.last_error.lock().expect("demux error lock") = Some(err.to_string());
        })
    }
}

impl std::io::Seek for TrackedReader {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos).inspect_err(|err| {
            *self.last_error.lock().expect("demux error lock") = Some(err.to_string());
        })
    }
}

fn open_reader(
    reader: Box<dyn shrimply_asset::ReadSeek>,
    cancelled: impl FnMut() -> bool + Send + 'static,
) -> Result<Input, String> {
    let last_error = std::sync::Arc::new(std::sync::Mutex::new(None));
    let tracked = TrackedReader {
        inner: reader,
        last_error: last_error.clone(),
    };
    let stream = StreamIo::from_read_seek(tracked).map_err(|error| error.to_string())?;
    // A bound asset supplies all of its bytes through the reader.
    let mut options = ffmpeg::Dictionary::new();
    options.set("protocol_whitelist", "none");
    ffmpeg::format::input_from_stream_with_interrupt(stream, None, Some(options), cancelled)
        .and_then(finish_probe)
        .map_err(|error| {
            if let Some(detail) = last_error.lock().expect("demux error lock").take() {
                format!("{error} ({detail})")
            } else {
                error.to_string()
            }
        })
}

fn finish_probe(mut input: Input) -> Result<Input, ffmpeg::Error> {
    for stream in input.streams() {
        // The parser can still have dimensions or pixel format that the probe left unset.
        unsafe {
            let stream = stream.as_ptr();
            let parameters = &mut *(*stream).codecpar;
            if parameters.codec_type == sys::AVMediaType::AVMEDIA_TYPE_VIDEO
                && let Some(parser) = sys::av_stream_get_parser(stream).as_ref()
            {
                if parameters.format < 0 {
                    parameters.format = parser.format;
                }
                if parameters.width <= 0 || parameters.height <= 0 {
                    parameters.width = parser.width;
                    parameters.height = parser.height;
                }
            }
        }
    }
    if input.format().name() == "apng" && input.duration() <= 0 {
        const MAX_ANIMATION_PACKETS: usize = 65_536;
        let mut duration = 0;
        let mut packet = ffmpeg::Packet::empty();
        for index in 0..=MAX_ANIMATION_PACKETS {
            match packet.read(&mut input) {
                Ok(()) if index < MAX_ANIMATION_PACKETS => {
                    let pts = packet.pts().unwrap_or(duration);
                    duration = duration.max(pts.saturating_add(packet.duration()));
                }
                Err(ffmpeg::Error::Eof) => break,
                Err(error) => return Err(error),
                Ok(()) => return Err(ffmpeg::Error::InvalidData),
            }
        }
        if duration == 0 {
            return Err(ffmpeg::Error::InvalidData);
        }
        input.seek(0, ..)?;
        // APNG packets carry frame delays, while the container only declares a count.
        let stream = input.stream(0).ok_or(ffmpeg::Error::StreamNotFound)?;
        unsafe { (*stream.as_ptr().cast_mut()).duration = duration };
    }
    Ok(input)
}

/// Stream order in the container, including cover pictures which some interchange formats
/// count as video streams and the editorial playback backend excludes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Video,
    Audio,
    Artwork,
    Other,
}

fn stream_kind(s: &ffmpeg::Stream<'_>) -> StreamKind {
    match s.parameters().medium() {
        Type::Audio => StreamKind::Audio,
        Type::Video
            if s.disposition()
                .contains(ffmpeg::format::stream::Disposition::ATTACHED_PIC) =>
        {
            StreamKind::Artwork
        }
        Type::Video => StreamKind::Video,
        _ => StreamKind::Other,
    }
}

pub fn stream_kinds(path: &Path) -> Result<Vec<StreamKind>, ffmpeg::Error> {
    ffmpeg::init()?;
    Ok(open(path)?.streams().map(|s| stream_kind(&s)).collect())
}
