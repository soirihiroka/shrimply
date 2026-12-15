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

pub fn open_isolated_asset_with_interrupt(
    asset: &AssetSnapshot,
    cancelled: impl FnMut() -> bool + Send + 'static,
) -> Result<Input, String> {
    open_reader(
        asset.open_reader().map_err(|error| error.to_string())?,
        cancelled,
    )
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

pub fn stream_kinds(path: &Path) -> Result<Vec<StreamKind>, ffmpeg::Error> {
    ffmpeg::init()?;
    let input = open(path)?;
    Ok(input
        .streams()
        .map(|s| match s.parameters().medium() {
            Type::Audio => StreamKind::Audio,
            Type::Video
                if s.disposition()
                    .contains(ffmpeg::format::stream::Disposition::ATTACHED_PIC) =>
            {
                StreamKind::Artwork
            }
            Type::Video => StreamKind::Video,
            _ => StreamKind::Other,
        })
        .collect())
}
