use std::borrow::Cow;
use std::fs;
use std::path::Path;

use ffmpeg::packet::Mut as _;
use ffmpeg::{ChannelLayout, codec, encoder, format, frame};
use ffmpeg_next as ffmpeg;
use libc::EAGAIN;
use panko_core::time_from_sample_frame;
use shrimply_project_document::project::Time;

use super::CHANNELS;

const OPUS_RATE: u32 = 48_000;
const OPUS_DEFAULT_FRAME_SIZE: usize = 960;
const FLAC_DEFAULT_FRAME_SIZE: usize = 1024;

pub(crate) const F32_PACKED: format::Sample = format::Sample::F32(format::sample::Type::Packed);
pub(crate) const F32_PLANAR: format::Sample = format::Sample::F32(format::sample::Type::Planar);
const I32_PACKED: format::Sample = format::Sample::I32(format::sample::Type::Packed);

#[derive(Clone, Copy)]
pub(crate) enum EncodeCodec {
    Opus { bit_rate: usize },
    Flac,
}

pub(crate) struct OpenedAudioDecoder {
    pub(crate) stream_index: usize,
    pub(crate) time_base: ffmpeg::Rational,
    pub(crate) start_time: i64,
    pub(crate) decoder: ffmpeg::decoder::Audio,
    pub(crate) resampler: ffmpeg::software::resampling::Context,
    pub(crate) output_rate: u32,
}

pub(crate) fn open_audio_decoder(
    input: &format::context::Input,
    track_index: usize,
    sample_format: format::Sample,
    output_rate: Option<u32>,
) -> Result<OpenedAudioDecoder, String> {
    let stream = input
        .streams()
        .filter(|s| s.parameters().medium() == ffmpeg::media::Type::Audio)
        .nth(track_index)
        .ok_or_else(|| format!("audio stream {track_index} not found"))?;
    let (stream_index, time_base, start_time, parameters) = (
        stream.index(),
        stream.time_base(),
        stream.start_time(),
        stream.parameters(),
    );
    let mut decoder = codec::context::Context::from_parameters(parameters)
        .map_err(|error| error.to_string())?
        .decoder()
        .audio()
        .map_err(|error| error.to_string())?;
    if decoder.channel_layout().is_empty() {
        decoder.set_channel_layout(ChannelLayout::default(decoder.channels() as i32));
    }
    let output_rate = output_rate.unwrap_or_else(|| decoder.rate().max(1));
    let resampler = stereo_resampler(&decoder, sample_format, output_rate)?;
    Ok(OpenedAudioDecoder {
        stream_index,
        time_base,
        start_time,
        decoder,
        resampler,
        output_rate,
    })
}

pub(crate) fn ensure_frame_layout(frame: &mut frame::Audio) {
    if frame.channel_layout().is_empty() {
        frame.set_channel_layout(ChannelLayout::default(frame.channels() as i32));
    }
}

pub(crate) fn stereo_resampler(
    decoder: &ffmpeg::decoder::Audio,
    sample_format: format::Sample,
    sample_rate: u32,
) -> Result<ffmpeg::software::resampling::Context, String> {
    decoder
        .resampler(sample_format, ChannelLayout::STEREO, sample_rate)
        .map_err(|error| error.to_string())
}

pub(crate) fn flush_resampler(
    resampler: &mut ffmpeg::software::resampling::Context,
    sample_format: format::Sample,
    sample_rate: u32,
    mut on_frame: impl FnMut(&frame::Audio) -> Result<bool, String>,
) -> Result<(), String> {
    while let Some(delay_before) = resampler.delay() {
        if delay_before.output <= 0 {
            break;
        }
        let mut flushed = frame::Audio::new(
            sample_format,
            delay_before.output as usize,
            ChannelLayout::STEREO,
        );
        flushed.set_rate(sample_rate);
        let delay = resampler
            .flush(&mut flushed)
            .map_err(|error| format!("could not flush audio resampler: {error}"))?;
        if !on_frame(&flushed)? {
            break;
        }
        match delay {
            Some(remaining) if remaining.output < delay_before.output => {}
            Some(remaining) => {
                tracing::debug!(
                    before = delay_before.output,
                    after = remaining.output,
                    "Audio resampler retained a non-draining filter delay"
                );
                break;
            }
            None => break,
        }
    }
    Ok(())
}

pub(crate) fn append_frame_f32(
    frame: &frame::Audio,
    skip_frames: usize,
    sanitize: bool,
    out: &mut impl Extend<f32>,
) -> Result<usize, String> {
    let clean = |s: f32| if sanitize && !s.is_finite() { 0.0 } else { s };
    let count = frame.samples();
    let start = skip_frames.min(count);
    match frame.format() {
        F32_PACKED => {
            for &(l, r) in &frame.plane::<(f32, f32)>(0)[start..count] {
                out.extend([clean(l), clean(r)]);
            }
        }
        F32_PLANAR => {
            if frame.planes() < CHANNELS {
                return Err(format!(
                    "expected {CHANNELS} audio planes, got {}",
                    frame.planes()
                ));
            }
            let (left, right) = (frame.plane::<f32>(0), frame.plane::<f32>(1));
            for i in start..count {
                out.extend([clean(left[i]), clean(right[i])]);
            }
        }
        other => return Err(format!("Unsupported audio frame format {other:?}")),
    }
    Ok(count)
}

pub(crate) struct ResampleScratch {
    pub(crate) decoded: frame::Audio,
    pub(crate) resampled: frame::Audio,
    cap: usize,
}

impl ResampleScratch {
    pub(crate) fn new() -> Self {
        Self {
            decoded: frame::Audio::empty(),
            resampled: frame::Audio::empty(),
            cap: 0,
        }
    }

    pub(crate) fn resample(
        &mut self,
        resampler: &mut ffmpeg::software::resampling::Context,
        input: &frame::Audio,
    ) -> Result<&frame::Audio, String> {
        let in_rate = resampler.input().rate.max(1);
        let out_def = *resampler.output();
        let needed = (input.samples() as u128 * u128::from(out_def.rate))
            .div_ceil(u128::from(in_rate))
            .saturating_add(256)
            .min(usize::MAX as u128) as usize;
        if needed > self.cap {
            self.resampled = frame::Audio::new(out_def.format, needed, out_def.channel_layout);
            self.resampled.set_rate(out_def.rate);
            self.cap = needed;
        } else {
            self.resampled.set_samples(self.cap);
        }
        resampler
            .run(input, &mut self.resampled)
            .map_err(|error| format!("could not resample audio: {error}"))?;
        Ok(&self.resampled)
    }

    pub(crate) fn resample_decoded(
        &mut self,
        resampler: &mut ffmpeg::software::resampling::Context,
    ) -> Result<&frame::Audio, String> {
        let in_rate = resampler.input().rate.max(1);
        let out_def = *resampler.output();
        let needed = (self.decoded.samples() as u128 * u128::from(out_def.rate))
            .div_ceil(u128::from(in_rate))
            .saturating_add(256)
            .min(usize::MAX as u128) as usize;
        if needed > self.cap {
            self.resampled = frame::Audio::new(out_def.format, needed, out_def.channel_layout);
            self.resampled.set_rate(out_def.rate);
            self.cap = needed;
        } else {
            self.resampled.set_samples(self.cap);
        }
        resampler
            .run(&self.decoded, &mut self.resampled)
            .map_err(|error| format!("could not resample audio: {error}"))?;
        Ok(&self.resampled)
    }
}

fn decode_stereo(input_path: &Path, output_rate: Option<u32>) -> Result<(Vec<f32>, u32), String> {
    ffmpeg::init().map_err(|error| error.to_string())?;
    let mut input = shrimply_media_info::demux::open(input_path)
        .map_err(|error| format!("could not open {}: {error}", input_path.display()))?;
    let mut opened = open_audio_decoder(&input, 0, F32_PACKED, output_rate)?;
    let mut samples = Vec::new();
    let mut scratch = ResampleScratch::new();
    let mut drain =
        |opened: &mut OpenedAudioDecoder, samples: &mut Vec<f32>| -> Result<(), String> {
            while opened.decoder.receive_frame(&mut scratch.decoded).is_ok() {
                ensure_frame_layout(&mut scratch.decoded);
                let stereo = scratch.resample_decoded(&mut opened.resampler)?;
                append_frame_f32(stereo, 0, false, samples)?;
            }
            Ok(())
        };

    for (stream, packet) in input.packets() {
        if stream.index() != opened.stream_index {
            continue;
        }
        opened
            .decoder
            .send_packet(&packet)
            .map_err(|e| e.to_string())?;
        drain(&mut opened, &mut samples)?;
    }
    opened.decoder.send_eof().map_err(|e| e.to_string())?;
    drain(&mut opened, &mut samples)?;
    flush_resampler(
        &mut opened.resampler,
        F32_PACKED,
        opened.output_rate,
        |frame| {
            append_frame_f32(frame, 0, false, &mut samples)?;
            Ok(true)
        },
    )?;
    if samples.is_empty() {
        return Err(format!("{} decoded no audio", input_path.display()));
    }
    Ok((samples, opened.output_rate))
}

/// Stage an Opus file in a hidden sibling directory (preserving the `.opus` muxer hint)
/// before atomically publishing it to `path`.
pub(crate) fn stage_opus_file<T>(
    path: &Path,
    noclobber: bool,
    encode: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let parent = path
        .parent()
        .ok_or("audio destination has no parent directory")?;
    fs::create_dir_all(parent)
        .map_err(|e| format!("Could not create {}: {e}", parent.display()))?;
    let staging = tempfile::Builder::new()
        .prefix(&format!(".incoming-{}", uuid::Uuid::new_v4()))
        .rand_bytes(0)
        .tempdir_in(parent)
        .map_err(|e| format!("Could not stage audio: {e}"))?;
    let encoded = staging.path().join("audio.opus");
    let result = encode(&encoded)?;
    if noclobber {
        tempfile::TempPath::try_from_path(encoded)
            .map_err(|e| e.to_string())?
            .persist_noclobber(path)
            .map_err(|e| format!("Could not publish {}: {e}", path.display()))?;
    } else {
        fs::rename(&encoded, path)
            .map_err(|e| format!("Could not publish {}: {e}", path.display()))?;
    }
    Ok(result)
}

pub(crate) fn transcode_bytes_to_opus(
    bytes: &[u8],
    extension: &str,
    output_path: &Path,
    output_rate: Option<u32>,
    bit_rate: usize,
) -> Result<Time, String> {
    let input_path = output_path.with_file_name(format!("input.{extension}"));
    fs::write(&input_path, bytes).map_err(|e| format!("Could not save temporary audio: {e}"))?;
    let result = (|| {
        let (samples, sample_rate) = decode_stereo(&input_path, Some(output_rate.unwrap_or(OPUS_RATE)))?;
        encode_audio(
            output_path,
            &samples,
            sample_rate,
            EncodeCodec::Opus { bit_rate },
        )?;
        Ok(time_from_sample_frame(
            (samples.len() / CHANNELS) as u64,
            sample_rate,
        ))
    })();
    let _ = fs::remove_file(&input_path);
    result
}

pub(crate) fn encode_audio(
    path: &Path,
    samples: &[f32],
    input_rate: u32,
    target: EncodeCodec,
) -> Result<(), String> {
    ffmpeg::init().map_err(|error| format!("Could not initialize FFmpeg: {error}"))?;
    let (encoder_name, default_frame_size) = match target {
        EncodeCodec::Opus { .. } => ("libopus", OPUS_DEFAULT_FRAME_SIZE),
        EncodeCodec::Flac => ("flac", FLAC_DEFAULT_FRAME_SIZE),
    };
    let codec = encoder::find_by_name(encoder_name)
        .ok_or_else(|| format!("FFmpeg encoder {encoder_name} not found"))?;
    let (encoder_format, encoder_rate) = match target {
        EncodeCodec::Opus { .. } => {
            let audio_codec = codec.audio().map_err(|e| e.to_string())?;
            let format = preferred_opus_format(audio_codec)?;
            let rate = audio_codec
                .rates()
                .and_then(|mut rates| rates.find(|&r| r == OPUS_RATE as i32))
                .map(|r| r as u32)
                .unwrap_or(OPUS_RATE);
            (format, rate)
        }
        EncodeCodec::Flac => (I32_PACKED, input_rate),
    };

    let mut output = format::output(path)
        .map_err(|error| format!("Could not create {}: {error}", path.display()))?;
    let mut enc_ctx = codec::Context::new_with_codec(codec)
        .encoder()
        .audio()
        .map_err(|error| format!("Could not configure {encoder_name} encoder: {error}"))?;
    if output
        .format()
        .flags()
        .contains(format::flag::Flags::GLOBAL_HEADER)
    {
        enc_ctx.set_flags(codec::flag::Flags::GLOBAL_HEADER);
    }
    enc_ctx.set_rate(encoder_rate as i32);
    enc_ctx.set_channel_layout(ChannelLayout::STEREO);
    enc_ctx.set_format(encoder_format);
    enc_ctx.set_time_base((1, encoder_rate as i32));
    if let EncodeCodec::Opus { bit_rate } = target {
        enc_ctx.set_bit_rate(bit_rate);
    }
    let mut encoder = enc_ctx
        .open_as(codec)
        .map_err(|error| format!("Could not open {encoder_name} encoder: {error}"))?;

    let stream_index = {
        let mut stream = output
            .add_stream_with(encoder.as_ref())
            .map_err(|error| format!("Could not add {encoder_name} stream: {error}"))?;
        stream.set_time_base((1, encoder_rate as i32));
        stream.index()
    };
    output
        .write_header()
        .map_err(|error| format!("Could not write {} header: {error}", path.display()))?;
    let stream_time_base = output
        .stream(stream_index)
        .expect("audio stream disappeared")
        .time_base();

    let resampled = if input_rate != encoder_rate {
        Cow::Owned(resample_stereo_f32(samples, input_rate, encoder_rate)?)
    } else {
        Cow::Borrowed(samples)
    };
    let frame_size = usize::try_from(encoder.frame_size())
        .ok()
        .filter(|&size| size > 0)
        .unwrap_or(default_frame_size);
    let mut pts = 0_i64;
    let mut frame = frame::Audio::new(encoder_format, frame_size, ChannelLayout::STEREO);
    frame.set_rate(encoder_rate);
    let mut packet = ffmpeg::Packet::empty();
    for chunk in resampled.chunks(frame_size * CHANNELS) {
        let frames = chunk.len() / CHANNELS;
        if frames == 0 {
            continue;
        }
        frame.set_pts(Some(pts));
        fill_encoder_frame(&mut frame, chunk, frames)?;
        encoder
            .send_frame(&frame)
            .map_err(|error| format!("Could not encode {encoder_name} frame: {error}"))?;
        write_packets(
            &mut encoder,
            &mut output,
            stream_index,
            stream_time_base,
            &mut packet,
        )?;
        pts += frame_size as i64;
    }
    encoder
        .send_eof()
        .map_err(|error| format!("Could not finalize {encoder_name} encoder: {error}"))?;
    write_packets(
        &mut encoder,
        &mut output,
        stream_index,
        stream_time_base,
        &mut packet,
    )?;
    output
        .write_trailer()
        .map_err(|error| format!("Could not write {} trailer: {error}", path.display()))
}

fn resample_stereo_f32(
    samples: &[f32],
    input_rate: u32,
    output_rate: u32,
) -> Result<Vec<f32>, String> {
    let mut resampler = ffmpeg::software::resampling::Context::get(
        F32_PACKED,
        ChannelLayout::STEREO,
        input_rate,
        F32_PACKED,
        ChannelLayout::STEREO,
        output_rate,
    )
    .map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let mut input = frame::Audio::new(F32_PACKED, OPUS_DEFAULT_FRAME_SIZE, ChannelLayout::STEREO);
    input.set_rate(input_rate);
    let mut scratch = ResampleScratch::new();
    for chunk in samples.chunks(OPUS_DEFAULT_FRAME_SIZE * CHANNELS) {
        let frames = chunk.len() / CHANNELS;
        if frames == 0 {
            continue;
        }
        input.set_samples(frames);
        fill_encoder_frame(&mut input, chunk, frames)?;
        let resampled = scratch.resample(&mut resampler, &input)?;
        append_frame_f32(resampled, 0, false, &mut out)?;
    }
    flush_resampler(&mut resampler, F32_PACKED, output_rate, |frame| {
        append_frame_f32(frame, 0, false, &mut out)?;
        Ok(true)
    })?;
    Ok(out)
}

fn preferred_opus_format(codec: ffmpeg::codec::Audio) -> Result<format::Sample, String> {
    let formats: Vec<_> = codec
        .formats()
        .ok_or("Opus encoder did not report supported sample formats")?
        .collect();
    [
        F32_PACKED,
        F32_PLANAR,
        format::Sample::I16(format::sample::Type::Packed),
        format::Sample::I16(format::sample::Type::Planar),
    ]
    .into_iter()
    .find(|fmt| formats.contains(fmt))
    .ok_or_else(|| "Opus encoder does not support f32 or i16 audio".to_string())
}

fn fill_packed<T: ffmpeg::frame::audio::Sample + Copy>(
    frame: &mut frame::Audio,
    samples: &[f32],
    valid: usize,
    convert: impl Fn(f32) -> T,
) where
    (T, T): ffmpeg::frame::audio::Sample,
{
    let total = frame.samples();
    let dst = &mut frame.plane_mut::<(T, T)>(0)[..total];
    for (out, ch) in dst.iter_mut().zip(samples[..valid * CHANNELS].as_chunks::<CHANNELS>().0) {
        *out = (
            convert(ch[0].clamp(-1.0, 1.0)),
            convert(ch[1].clamp(-1.0, 1.0)),
        );
    }
    let zero = convert(0.0);
    dst[valid.min(total)..].fill((zero, zero));
}

fn fill_planar<T: ffmpeg::frame::audio::Sample + Copy>(
    frame: &mut frame::Audio,
    samples: &[f32],
    valid: usize,
    convert: impl Fn(f32) -> T,
) {
    let total = frame.samples();
    let zero = convert(0.0);
    let pairs = samples[..valid * CHANNELS].as_chunks::<CHANNELS>().0;
    for ch in 0..CHANNELS {
        let dst = &mut frame.plane_mut::<T>(ch)[..total];
        for (out, pair) in dst.iter_mut().zip(pairs) {
            *out = convert(pair[ch].clamp(-1.0, 1.0));
        }
        dst[valid.min(total)..].fill(zero);
    }
}

fn fill_encoder_frame(
    frame: &mut frame::Audio,
    samples: &[f32],
    valid_frames: usize,
) -> Result<(), String> {
    let to_i16 = |s: f32| (s * i16::MAX as f32) as i16;
    let to_i32 = |s: f32| (s * i32::MAX as f32).round() as i32;
    match frame.format() {
        F32_PACKED => fill_packed(frame, samples, valid_frames, |s| s),
        F32_PLANAR => fill_planar(frame, samples, valid_frames, |s| s),
        format::Sample::I16(format::sample::Type::Packed) => {
            fill_packed(frame, samples, valid_frames, to_i16);
        }
        format::Sample::I16(format::sample::Type::Planar) => {
            fill_planar(frame, samples, valid_frames, to_i16);
        }
        I32_PACKED => fill_packed(frame, samples, valid_frames, to_i32),
        other => return Err(format!("Unsupported audio encoder format {other:?}")),
    }
    Ok(())
}

fn write_packets(
    encoder: &mut ffmpeg::codec::encoder::audio::Encoder,
    output: &mut format::context::Output,
    stream_index: usize,
    stream_time_base: ffmpeg::Rational,
    packet: &mut ffmpeg::Packet,
) -> Result<(), String> {
    loop {
        match encoder.receive_packet(packet) {
            Ok(()) => {
                packet.set_stream(stream_index);
                packet.rescale_ts(encoder.time_base(), stream_time_base);
                if packet.size() == 0 {
                    let result = unsafe {
                        ffmpeg::sys::av_interleaved_write_frame(
                            output.as_mut_ptr(),
                            packet.as_mut_ptr(),
                        )
                    };
                    if result != 0 {
                        return Err(format!(
                            "Could not write audio packet: {}",
                            ffmpeg::Error::from(result)
                        ));
                    }
                } else {
                    packet
                        .write_interleaved(output)
                        .map_err(|error| format!("Could not write audio packet: {error}"))?;
                }
            }
            Err(ffmpeg::Error::Other { errno }) if errno == EAGAIN => return Ok(()),
            Err(ffmpeg::Error::Eof) => return Ok(()),
            Err(error) => return Err(format!("Could not receive audio packet: {error}")),
        }
    }
}
