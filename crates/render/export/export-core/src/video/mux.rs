//! Container headers and timestamp conversion, independent of the GPU backend.
use super::{
    check_cancelled, ffmpeg_check,
    packets::{PacketReader, PacketWriter},
};
use ffmpeg_next::{
    self as ffmpeg,
    packet::{Mut as _, Ref as _},
    sys,
};
use std::{ptr, sync::atomic::AtomicBool};

pub(crate) struct Muxer {
    destination: VideoDestination,
    needs_video_header: bool,
    video_header: Option<Vec<u8>>,
    decode_order: Option<crate::math::decode_order::DecodeOrder>,
}

pub(super) enum VideoDestination<Staged = PacketWriter> {
    Direct(ffmpeg::format::context::Output, usize),
    Staged(Staged),
}

pub(super) struct StagedTrack {
    pub index: usize,
    pub time_base: ffmpeg::Rational,
    pub packets: PacketReader,
}

impl StagedTrack {
    fn timestamp(&self, packet: &ffmpeg::Packet) -> (i64, i32, i32) {
        let timestamp = packet.dts().or_else(|| packet.pts()).unwrap_or(0);
        (timestamp, self.time_base.0, self.time_base.1)
    }
}

impl Muxer {
    #[cfg(target_os = "android")]
    pub(crate) fn recording(
        output: ffmpeg::format::context::Output,
        video_index: usize,
    ) -> Result<Self, String> {
        Self::new(VideoDestination::Direct(output, video_index), true, None)
    }

    pub(super) fn new(
        mut destination: VideoDestination,
        needs_video_header: bool,
        decode_order: Option<crate::math::decode_order::DecodeOrder>,
    ) -> Result<Self, String> {
        if let VideoDestination::Direct(output, _) = &mut destination
            && !needs_video_header
        {
            write_header(output)?;
        }
        Ok(Self {
            destination,
            needs_video_header,
            video_header: None,
            decode_order,
        })
    }

    pub fn write_video(
        &mut self,
        mut packet: ffmpeg::Packet,
        encoder: &ffmpeg::codec::encoder::video::Encoder,
    ) -> Result<(), String> {
        if let Some(clock) = &mut self.decode_order {
            let pts = packet
                .pts()
                .ok_or("Encoder returned a video packet without a presentation timestamp")?;
            let dts = clock
                .next(pts, packet.dts())
                .map_err(|error| format!("{error} (PTS {pts})"))?;
            packet.set_dts(Some(dts));
        }
        if self.needs_video_header {
            let header = extract_header(encoder, &packet)?;
            match &mut self.destination {
                VideoDestination::Direct(output, index) => {
                    let mut stream = output
                        .stream_mut(*index)
                        .ok_or("Video stream disappeared before writing the header")?;
                    set_video_header(&mut stream, &header)?;
                    write_header(output)?;
                }
                VideoDestination::Staged(_) => self.video_header = Some(header),
            }
            self.needs_video_header = false;
        }
        if packet.duration() == 0 {
            packet.set_duration(1);
        }
        match &mut self.destination {
            VideoDestination::Staged(writer) => writer.write(&packet),
            VideoDestination::Direct(output, index) => {
                let time_base = stream_time_base(output, *index)?;
                crate::write_packet(output, packet, *index, encoder.time_base(), time_base)
                    .map_err(|error| format!("Write video packet: {error}"))
            }
        }
    }

    pub(super) fn finish_video(
        self,
    ) -> Result<(VideoDestination<PacketReader>, Option<Vec<u8>>), String> {
        if let Some(clock) = &self.decode_order {
            clock.finish().map_err(str::to_owned)?;
        }
        if self.needs_video_header {
            return Err("Video encoder produced no codec header".into());
        }
        let destination = match self.destination {
            VideoDestination::Direct(output, index) => VideoDestination::Direct(output, index),
            VideoDestination::Staged(writer) => VideoDestination::Staged(writer.finish()?),
        };
        Ok((destination, self.video_header))
    }

    #[cfg(target_os = "android")]
    pub(crate) fn finish_recording(self) -> Result<(), String> {
        let (VideoDestination::Direct(mut output, _), _) = self.finish_video()? else {
            unreachable!("recording uses direct output");
        };
        write_trailer(&mut output)
    }
}

pub(super) fn set_video_header(
    stream: &mut ffmpeg::StreamMut<'_>,
    header: &[u8],
) -> Result<(), String> {
    let mut parameters = stream.parameters();
    unsafe {
        let parameters = &mut *parameters.as_mut_ptr();
        let size = i32::try_from(header.len()).map_err(|_| "Video codec header is too large")?;
        let data =
            sys::av_mallocz(header.len() + sys::AV_INPUT_BUFFER_PADDING_SIZE as usize).cast::<u8>();
        if data.is_null() {
            return Err("Allocate video codec header".into());
        }
        ptr::copy_nonoverlapping(header.as_ptr(), data, header.len());
        sys::av_free(parameters.extradata.cast());
        parameters.extradata = data;
        parameters.extradata_size = size;
    }
    Ok(())
}

pub(super) fn remux(
    mut output: ffmpeg::format::context::Output,
    mut video: StagedTrack,
    mut audio: StagedTrack,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(u64, u64) -> Result<(), String>,
) -> Result<(), String> {
    check_cancelled(cancelled)?;
    let total = video
        .packets
        .remaining
        .saturating_add(audio.packets.remaining);
    progress(0, total)?;
    write_header(&mut output)?;
    let video_time_base = stream_time_base(&output, video.index)?;
    let audio_time_base = stream_time_base(&output, audio.index)?;
    let mut next_video = video.packets.next()?;
    let mut next_audio = audio.packets.next()?;
    let mut written = 0_u64;
    while next_video.is_some() || next_audio.is_some() {
        check_cancelled(cancelled)?;
        let write_audio = next_audio.as_ref().is_some_and(|packet| {
            next_video.as_ref().is_none_or(|picture| {
                !crate::math::compare_timestamps(audio.timestamp(packet), video.timestamp(picture))
                    .is_gt()
            })
        });
        let (track, next, time_base) = if write_audio {
            (&mut audio, &mut next_audio, audio_time_base)
        } else {
            (&mut video, &mut next_video, video_time_base)
        };
        crate::write_packet(
            &mut output,
            next.take().expect("selected staged packet"),
            track.index,
            track.time_base,
            time_base,
        )
        .map_err(|error| format!("Remux encoded packet: {error}"))?;
        *next = track.packets.next()?;
        written += 1;
        if written == total || written.is_multiple_of(64) {
            progress(written, total)?;
        }
    }
    check_cancelled(cancelled)?;
    write_trailer(&mut output)
}

pub(super) fn write_trailer(output: &mut ffmpeg::format::context::Output) -> Result<(), String> {
    output
        .write_trailer()
        .map_err(|error| format!("Could not write export trailer: {error}"))
}

fn write_header(output: &mut ffmpeg::format::context::Output) -> Result<(), String> {
    output
        .write_header()
        .map(|_| ())
        .map_err(|error| format!("Write media header: {error}"))
}

fn stream_time_base(
    output: &ffmpeg::format::context::Output,
    index: usize,
) -> Result<ffmpeg::Rational, String> {
    output
        .stream(index)
        .map(|stream| stream.time_base())
        .ok_or_else(|| "Export stream disappeared after writing the header".into())
}

struct Filter(*mut sys::AVBSFContext);
impl Drop for Filter {
    fn drop(&mut self) {
        unsafe { sys::av_bsf_free(&mut self.0) };
    }
}

/// Surface encoders can deliver SPS/PPS/VPS with the first compressed packet,
/// after the encoder was opened. Let FFmpeg parse those bytes for all backends.
fn extract_header(
    encoder: &ffmpeg::codec::encoder::video::Encoder,
    packet: &ffmpeg::Packet,
) -> Result<Vec<u8>, String> {
    let mut filter = Filter(ptr::null_mut());
    unsafe {
        let kind = sys::av_bsf_get_by_name(c"extract_extradata".as_ptr());
        if kind.is_null() {
            return Err("FFmpeg codec-header extraction is unavailable".into());
        }
        ffmpeg_check(
            sys::av_bsf_alloc(kind, &mut filter.0),
            "Allocate codec-header extractor",
        )?;
        ffmpeg_check(
            sys::avcodec_parameters_from_context((*filter.0).par_in, encoder.as_ptr()),
            "Read encoded video parameters",
        )?;
        (*filter.0).time_base_in = encoder.time_base().into();
        ffmpeg_check(
            sys::av_bsf_init(filter.0),
            "Initialize codec-header extractor",
        )?;
        let mut input = packet.clone();
        ffmpeg_check(
            sys::av_bsf_send_packet(filter.0, input.as_mut_ptr()),
            "Read first encoded video packet",
        )?;
        let mut output = ffmpeg::Packet::empty();
        ffmpeg_check(
            sys::av_bsf_receive_packet(filter.0, output.as_mut_ptr()),
            "Extract video codec header",
        )?;
        let mut length = 0;
        let data = sys::av_packet_get_side_data(
            output.as_ptr(),
            sys::AVPacketSideDataType::AV_PKT_DATA_NEW_EXTRADATA,
            &mut length,
        );
        if data.is_null() || length == 0 {
            return Err("First encoded packet did not contain a video codec header".into());
        }
        Ok(std::slice::from_raw_parts(data, length).to_vec())
    }
}
