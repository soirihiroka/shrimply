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
    ffmpeg::format::input_with_interrupt(path, cancelled).map(finish_probe)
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

fn open_reader(
    reader: Box<dyn shrimply_asset::ReadSeek>,
    cancelled: impl FnMut() -> bool + Send + 'static,
) -> Result<Input, String> {
    let stream = StreamIo::from_read_seek(reader).map_err(|error| error.to_string())?;
    // A bound asset supplies all of its bytes through the reader.
    let mut options = ffmpeg::Dictionary::new();
    options.set("protocol_whitelist", "none");
    ffmpeg::format::input_from_stream_with_interrupt(stream, None, Some(options), cancelled)
        .map(finish_probe)
        .map_err(|error| error.to_string())
}

fn finish_probe(input: Input) -> Input {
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
    input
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
