// SPDX-License-Identifier: LGPL-3.0-or-later

//! In-process video codec sessions.

mod decoder;
mod rgb;

pub use decoder::{DecoderOptions, HardwareDevice, VideoDecoder};
pub use rgb::RgbFrameConverter;

use ffmpeg::codec::encoder::video::{Encoder, Video};
use ffmpeg_next as ffmpeg;

pub enum VideoEncoder {
    Ffmpeg(Encoder),
    ProRes {
        video: Video,
        encoder: Box<shrimply_prores::Encoder>,
        pending: Option<ffmpeg::Packet>,
        eof: bool,
    },
}

const AGAIN: ffmpeg::Error = ffmpeg::Error::Other {
    errno: ffmpeg::error::EAGAIN,
};

impl VideoEncoder {
    pub fn info(&self) -> &Video {
        match self {
            Self::Ffmpeg(e) => e,
            Self::ProRes { video, .. } => video,
        }
    }

    pub fn submit(&mut self, frame: Option<&ffmpeg::frame::Video>) -> Result<(), ffmpeg::Error> {
        match self {
            Self::Ffmpeg(e) => match frame {
                Some(frame) => e.send_frame(frame),
                None => e.send_eof(),
            },
            Self::ProRes {
                video,
                encoder,
                pending,
                eof,
            } => {
                if *eof {
                    return Err(ffmpeg::Error::Eof);
                }
                if pending.is_some() {
                    return Err(AGAIN);
                }
                let Some(frame) = frame else {
                    *eof = true;
                    return Ok(());
                };
                if frame.format() != video.format()
                    || frame.width() != video.width()
                    || frame.height() != video.height()
                {
                    return Err(ffmpeg::Error::InvalidData);
                }
                let mut planes = [shrimply_prores::Plane {
                    data: &[],
                    stride: 0,
                }; 4];
                let planes = planes
                    .get_mut(..frame.planes())
                    .ok_or(ffmpeg::Error::InvalidData)?;
                for (i, plane) in planes.iter_mut().enumerate() {
                    let stride = frame.stride(i);
                    if stride > i32::MAX as usize || !stride.is_multiple_of(2) {
                        return Err(ffmpeg::Error::InvalidData);
                    }
                    plane.stride = stride / 2;
                    plane.data = bytemuck::try_cast_slice(frame.data(i))
                        .map_err(|_| ffmpeg::Error::InvalidData)?;
                }
                let color = [
                    ffmpeg::sys::AVColorPrimaries::from(frame.color_primaries()) as u8,
                    ffmpeg::sys::AVColorTransferCharacteristic::from(
                        frame.color_transfer_characteristic(),
                    ) as u8,
                    ffmpeg::sys::AVColorSpace::from(frame.color_space()) as u8,
                ];
                let data = encoder
                    .encode(planes, color)
                    .map_err(|_| ffmpeg::Error::InvalidData)?;
                let mut packet = ffmpeg::Packet::copy(data);
                packet.set_flags(ffmpeg::packet::Flags::KEY);
                packet.set_pts(frame.pts());
                packet.set_dts(frame.pts());
                packet.set_duration(frame.duration().max(1));
                *pending = Some(packet);
                Ok(())
            }
        }
    }

    pub fn receive(&mut self) -> Result<ffmpeg::Packet, ffmpeg::Error> {
        match self {
            Self::Ffmpeg(e) => {
                let mut packet = ffmpeg::Packet::empty();
                e.receive_packet(&mut packet)?;
                Ok(packet)
            }
            Self::ProRes { pending, eof, .. } => {
                pending
                    .take()
                    .ok_or(if *eof { ffmpeg::Error::Eof } else { AGAIN })
            }
        }
    }
}

/// Configure and open a native encoder. The caller supplies its codec options
/// and attaches any hardware frame context before FFmpeg opens the session.
pub fn open_video_encoder(
    name: &str,
    configure: impl FnOnce(&mut Video, &mut ffmpeg::Dictionary<'static>) -> Result<(), String>,
) -> Result<VideoEncoder, String> {
    let codec = if name == "shrimply-prores" {
        None
    } else {
        Some(
            ffmpeg::codec::encoder::find_by_name(name)
                .ok_or_else(|| format!("FFmpeg encoder {name} is unavailable"))?,
        )
    };
    let mut video = codec
        .map_or_else(
            ffmpeg::codec::Context::new,
            ffmpeg::codec::Context::new_with_codec,
        )
        .encoder()
        .video()
        .map_err(|error| format!("Configure {name} encoder: {error}"))?;
    let mut options = ffmpeg::Dictionary::new();
    configure(&mut video, &mut options)?;
    let Some(codec) = codec else {
        let profile = options
            .get("profile")
            .and_then(shrimply_prores::Profile::named)
            .ok_or("Missing or invalid ProRes profile")?;
        use ffmpeg::format::Pixel;
        let expected = if profile.alpha() {
            Pixel::YUVA444P10LE
        } else {
            Pixel::YUV422P10LE
        };
        if video.format() != expected {
            return Err("Unexpected pixel format for ProRes profile".into());
        }
        let encoder = shrimply_prores::Encoder::new(profile, video.width(), video.height())?;
        unsafe {
            let ctx = &mut *video.as_mut_ptr();
            ctx.codec_id = ffmpeg::codec::Id::PRORES.into();
            ctx.codec_tag = u32::from_le_bytes(profile.tag);
            ctx.profile = profile.id;
            ctx.bits_per_raw_sample = 10;
        }
        return Ok(VideoEncoder::ProRes {
            video,
            encoder: Box::new(encoder),
            pending: None,
            eof: false,
        });
    };
    #[cfg(target_os = "android")]
    let fixed_qp = name.ends_with("_mediacodec")
        && unsafe {
            let context = &*video.as_ptr();
            context.qmin >= 0 && context.qmin == context.qmax
        };
    video
        .open_as_with(codec, options)
        .map(VideoEncoder::Ffmpeg)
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
