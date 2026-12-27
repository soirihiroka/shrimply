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

impl Muxer {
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
        encoder: &ffmpeg::codec::Context,
    ) -> Result<(), String> {
        if let Some(clock) = &mut self.decode_order {
            let pts = packet
                .pts()
                .ok_or("Encoder returned a video packet without a presentation timestamp")?;
            let dts = clock
                .next(pts, packet.dts())
                .map_err(|e| format!("{e} (PTS {pts})"))?;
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
                let tb = stream_time_base(output, *index)?;
                crate::write_packet(output, packet, *index, encoder.time_base(), tb)
                    .map_err(|e| format!("Write video packet: {e}"))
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
            VideoDestination::Direct(o, i) => VideoDestination::Direct(o, i),
            VideoDestination::Staged(w) => VideoDestination::Staged(w.finish()?),
        };
        Ok((destination, self.video_header))
    }
}

pub(super) fn set_video_header(
    stream: &mut ffmpeg::StreamMut<'_>,
    header: &[u8],
) -> Result<(), String> {
    let mut params = stream.parameters();
    unsafe {
        crate::set_extradata(
            &mut *params.as_mut_ptr(),
            header,
            "Allocate video codec header",
        )
    }
}

pub(super) fn remux(
    mut output: ffmpeg::format::context::Output,
    tracks: Vec<StagedTrack>,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(u64, u64) -> Result<(), String>,
) -> Result<(), String> {
    check_cancelled(cancelled)?;
    let total: u64 = tracks.iter().map(|t| t.packets.remaining).sum();
    progress(0, total)?;
    write_header(&mut output)?;
    let mut tracks: Vec<_> = tracks
        .into_iter()
        .map(|mut t| {
            let tb = stream_time_base(&output, t.index)?;
            let pkt = t.packets.next()?;
            Ok::<_, String>((t, pkt, tb))
        })
        .collect::<Result<_, _>>()?;
    let mut written = 0_u64;
    while let Some(index) = tracks
        .iter()
        .enumerate()
        .filter_map(|(i, (t, pkt, _))| {
            let ts = pkt
                .as_ref()
                .map(|p| p.dts().or_else(|| p.pts()).unwrap_or(0))?;
            Some((i, (ts, t.time_base.0, t.time_base.1)))
        })
        .min_by(|(_, l), (_, r)| crate::math::compare_timestamps(*l, *r))
        .map(|(i, _)| i)
    {
        check_cancelled(cancelled)?;
        let (track, next, tb) = &mut tracks[index];
        let pkt = next.take().expect("selected staged packet");
        crate::write_packet(&mut output, pkt, track.index, track.time_base, *tb)
            .map_err(|e| format!("Remux encoded packet: {e}"))?;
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
        .map_err(|e| format!("Could not write export trailer: {e}"))
}

fn write_header(output: &mut ffmpeg::format::context::Output) -> Result<(), String> {
    output
        .write_header()
        .map(|_| ())
        .map_err(|e| format!("Write media header: {e}"))
}

fn stream_time_base(
    output: &ffmpeg::format::context::Output,
    index: usize,
) -> Result<ffmpeg::Rational, String> {
    output
        .stream(index)
        .map(|s| s.time_base())
        .ok_or_else(|| "Export stream disappeared after writing the header".into())
}

struct Filter(*mut sys::AVBSFContext);
impl Drop for Filter {
    fn drop(&mut self) {
        unsafe { sys::av_bsf_free(&mut self.0) };
    }
}

/// Surface encoders can deliver SPS/PPS/VPS with the first compressed packet.
fn extract_header(
    encoder: &ffmpeg::codec::Context,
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
        let mut len = 0;
        let data = sys::av_packet_get_side_data(
            output.as_ptr(),
            sys::AVPacketSideDataType::AV_PKT_DATA_NEW_EXTRADATA,
            &mut len,
        );
        if data.is_null() || len == 0 {
            return Err("First encoded packet did not contain a video codec header".into());
        }
        Ok(std::slice::from_raw_parts(data, len).to_vec())
    }
}
