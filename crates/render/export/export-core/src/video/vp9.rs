use super::{ExportRateControl, ExportSettings, configure_video_encoder, video_gop};
use ffmpeg_next as ffmpeg;
use rusty_vp9::{Error, Vp9Encoder, Vp9EncoderConfig};
use shrimply_project_document::{Project, project};

pub(super) struct Encoder {
    encoder: Vp9Encoder,
    pub metadata: ffmpeg::codec::encoder::video::Video,
}

impl Encoder {
    pub fn new(project: &Project, settings: &ExportSettings) -> Result<Self, String> {
        let mut metadata = ffmpeg::codec::Context::new()
            .encoder()
            .video()
            .map_err(|error| error.to_string())?;
        configure_video_encoder(
            &mut metadata,
            project,
            settings,
            ffmpeg::format::Pixel::YUV420P,
            false,
        )?;
        // rusty_vp9 writes the BT.601 matrix in its keyframe headers.
        unsafe {
            let context = &mut *metadata.as_mut_ptr();
            context.codec_id = ffmpeg::sys::AVCodecID::AV_CODEC_ID_VP9;
            context.colorspace = ffmpeg::sys::AVColorSpace::AVCOL_SPC_BT470BG;
        }
        let mut encoder = Vp9Encoder::default();
        encoder
            .configure(&Vp9EncoderConfig {
                speed: Some(6),
                lag: Some(0),
                keyframe_interval: Some(video_gop(settings)),
                crf: Some(settings.constant_qp),
                bitrate_bps: (settings.rate_control == ExportRateControl::VariableBitrate)
                    .then(|| f64::from(settings.bitrate_kbps) * 1_000.0),
                fps: Some(
                    project::fraction_numerator(settings.fps) as f64
                        / project::fraction_denominator(settings.fps) as f64,
                ),
                ..Default::default()
            })
            .map_err(|error| format!("Configure VP9 encoder: {error:?}"))?;
        Ok(Self { encoder, metadata })
    }

    pub fn frame(&mut self, frame: &ffmpeg::frame::Video) -> Result<ffmpeg::Packet, String> {
        self.encoder
            .push_frame(
                [frame.data(0), frame.data(1), frame.data(2)],
                [frame.stride(0), frame.stride(1), frame.stride(2)],
                frame.width(),
                frame.height(),
            )
            .map_err(|error| format!("Encode VP9 frame: {error:?}"))?;
        let encoded = self
            .encoder
            .next_packet()
            .map_err(|error| format!("Read VP9 packet: {error:?}"))?;
        let mut packet = ffmpeg::Packet::copy(&encoded.data);
        packet.set_pts(frame.pts());
        packet.set_dts(frame.pts());
        packet.set_duration(1);
        if encoded.keyframe {
            packet.set_flags(ffmpeg::packet::Flags::KEY);
        }
        Ok(packet)
    }

    pub fn finish(&mut self) -> Result<(), String> {
        self.encoder.flush();
        match self.encoder.next_packet() {
            Err(Error::Eof) => Ok(()),
            _ => Err("Unexpected delayed VP9 packet with lookahead disabled".into()),
        }
    }
}
