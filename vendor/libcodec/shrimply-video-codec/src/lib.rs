// SPDX-License-Identifier: LGPL-3.0-or-later

//! In-process FFmpeg video codec sessions.

mod decoder;
mod rgb;

pub use decoder::{DecoderOptions, HardwareDevice, VideoDecoder};
pub use rgb::RgbFrameConverter;

use ffmpeg::codec::encoder::video::{Encoder, Video};
use ffmpeg_next as ffmpeg;

pub struct VideoEncoder(Encoder);

impl VideoEncoder {
    pub fn info(&self) -> &Encoder {
        &self.0
    }

    pub fn submit(&mut self, frame: Option<&ffmpeg::frame::Video>) -> Result<(), ffmpeg::Error> {
        match frame {
            Some(frame) => self.0.send_frame(frame),
            None => self.0.send_eof(),
        }
    }

    pub fn receive(&mut self) -> Result<ffmpeg::Packet, ffmpeg::Error> {
        let mut packet = ffmpeg::Packet::empty();
        self.0.receive_packet(&mut packet)?;
        Ok(packet)
    }
}

/// Configure and open a native encoder. The caller supplies its codec options
/// and attaches any hardware frame context before FFmpeg opens the session.
pub fn open_video_encoder(
    name: &str,
    configure: impl FnOnce(&mut Video, &mut ffmpeg::Dictionary<'static>) -> Result<(), String>,
) -> Result<VideoEncoder, String> {
    let codec = ffmpeg::codec::encoder::find_by_name(name)
        .ok_or_else(|| format!("FFmpeg encoder {name} is unavailable"))?;
    let mut video = ffmpeg::codec::Context::new_with_codec(codec)
        .encoder()
        .video()
        .map_err(|error| format!("Configure {name} encoder: {error}"))?;
    let mut options = ffmpeg::Dictionary::new();
    configure(&mut video, &mut options)?;
    #[cfg(target_os = "android")]
    let fixed_qp = name.ends_with("_mediacodec")
        && unsafe {
            let context = &*video.as_ptr();
            context.qmin >= 0 && context.qmin == context.qmax
        };
    video
        .open_as_with(codec, options)
        .map(VideoEncoder)
        .map_err(|error| {
            #[cfg(target_os = "android")]
            if fixed_qp
                && matches!(error, ffmpeg::Error::Other { errno } if errno == ffmpeg::error::ENOSYS)
            {
                return format!(
                    "MediaCodec encoder {name} does not support the requested fixed QP"
                );
            }
            format!("Open {name} encoder: {error}")
        })
}
