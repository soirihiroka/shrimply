use crate::video::ExportProgress;
use ffmpeg_next::{self as ffmpeg, format::Sample, format::sample::Type, packet::Mut as _, sys};
use libc::EAGAIN;
use serde::{Deserialize, Serialize};
use shrimply_audio_engine::streaming;
use shrimply_project_document::project::{AssetSnapshot, Project};
use std::{collections::VecDeque, path::Path, time::Instant};

const CHANNELS: usize = 2;
pub const DEFAULT_SAMPLE_RATE: u32 = 48_000;
pub const DEFAULT_BITRATE_KBPS: u32 = 192;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum OpusBitrateMode {
    #[default]
    Variable,
    Constrained,
    Constant,
}

#[derive(Clone, Copy)]
pub(crate) enum Bitrate {
    Range([u32; 3]),
    Choices(&'static [u32]),
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Codec {
    #[default]
    Opus,
    ShrimplyAac,
    Aac,
    #[cfg(target_os = "macos")]
    AudioToolboxAac,
    Pcm,
    Flac,
    Mp3,
    Vorbis,
}

const MP3_BITRATES: &[u32] = &[
    32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
];

impl Codec {
    fn info(
        self,
    ) -> (
        &'static str,
        Option<(&'static str, Sample)>,
        Option<Bitrate>,
    ) {
        let range = Some(Bitrate::Range([32, 512, 8]));
        match self {
            Self::Opus => ("Opus", Some(("libopus", Sample::F32(Type::Packed))), range),
            Self::ShrimplyAac => ("Shrimply AAC", None, range),
            Self::Aac => ("AAC", Some(("aac", Sample::F32(Type::Planar))), range),
            #[cfg(target_os = "macos")]
            Self::AudioToolboxAac => (
                "AudioToolbox AAC",
                Some(("aac_at", Sample::I16(Type::Packed))),
                range,
            ),
            Self::Pcm => (
                "PCM (16-bit)",
                Some(("pcm_s16le", Sample::I16(Type::Packed))),
                None,
            ),
            Self::Flac => ("FLAC", Some(("flac", Sample::I16(Type::Packed))), None),
            Self::Mp3 => (
                "MP3",
                Some(("libmp3lame", Sample::F32(Type::Planar))),
                Some(Bitrate::Choices(MP3_BITRATES)),
            ),
            Self::Vorbis => (
                "Vorbis",
                Some(("libvorbis", Sample::F32(Type::Planar))),
                Some(Bitrate::Range([64, 256, 8])),
            ),
        }
    }

    pub fn label(self) -> &'static str {
        self.info().0
    }
    pub(crate) fn bitrate(self) -> Option<Bitrate> {
        self.info().2
    }
    pub(crate) fn available(self) -> bool {
        self.info()
            .1
            .is_none_or(|(name, _)| ffmpeg::codec::encoder::find_by_name(name).is_some())
    }

    pub(crate) fn sample_rates(self) -> Vec<u32> {
        let rates = self
            .info()
            .1
            .and_then(|(n, _)| ffmpeg::codec::encoder::find_by_name(n))
            .and_then(|c| c.audio().ok())
            .and_then(|c| c.rates());
        if self == Self::Opus {
            return rates.map_or_else(
                || vec![DEFAULT_SAMPLE_RATE],
                |r| r.map(|v| v as u32).collect(),
            );
        }
        let advertised: &[u32] = match self {
            Self::Mp3 => &[32_000, 44_100, DEFAULT_SAMPLE_RATE],
            Self::Vorbis => &[44_100, DEFAULT_SAMPLE_RATE],
            _ => &[44_100, DEFAULT_SAMPLE_RATE, 96_000],
        };
        rates.map_or_else(
            || advertised.to_vec(),
            |r| {
                let supported: Vec<_> = r.map(|v| v as u32).collect();
                advertised
                    .iter()
                    .copied()
                    .filter(|v| supported.contains(v))
                    .collect()
            },
        )
    }

    pub(crate) fn open(
        self,
        sample_rate: u32,
        bitrate_kbps: u32,
        opus_bitrate_mode: OpusBitrateMode,
        global_header: bool,
    ) -> Result<Encoder, String> {
        let (label, ffmpeg_info, bitrate_control) = self.info();
        if let Some(Bitrate::Choices(choices)) = bitrate_control
            && !choices.contains(&bitrate_kbps)
        {
            return Err(format!("{label} does not support {bitrate_kbps} kbps"));
        }
        let bitrate = bitrate_kbps
            .checked_mul(1_000)
            .ok_or("Audio bitrate out of range")?;
        let Some((name, sample_format)) = ffmpeg_info else {
            return Encoder::shrimply(sample_rate, bitrate);
        };
        let codec = ffmpeg::codec::encoder::find_by_name(name)
            .ok_or_else(|| format!("FFmpeg encoder {name} was not found"))?;
        let mut options = ffmpeg::Dictionary::new();
        if self == Self::Opus {
            options.set(
                "vbr",
                match opus_bitrate_mode {
                    OpusBitrateMode::Variable => "on",
                    OpusBitrateMode::Constrained => "constrained",
                    OpusBitrateMode::Constant => "off",
                },
            );
        }
        let mut encoder = ffmpeg::codec::Context::new_with_codec(codec)
            .encoder()
            .audio()
            .map_err(|e| format!("Configure {} audio encoder: {e}", codec.name()))?;
        encoder.set_rate(sample_rate as i32);
        encoder.set_channel_layout(ffmpeg::channel_layout::ChannelLayout::STEREO);
        encoder.set_format(sample_format);
        encoder.set_time_base(ffmpeg::Rational(1, sample_rate as i32));
        if bitrate_control.is_some() {
            encoder.set_bit_rate(bitrate as usize);
        }
        if global_header {
            unsafe { (*encoder.as_mut_ptr()).flags |= sys::AV_CODEC_FLAG_GLOBAL_HEADER as i32 };
        }
        encoder
            .open_as_with(codec, options)
            .map(Encoder::Ffmpeg)
            .map_err(|e| format!("Open {} audio encoder: {e}", codec.name()))
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub enum Format {
    Wav,
    Flac,
    Mp3,
    Ogg,
    #[default]
    Opus,
}

impl Format {
    pub const ALL: [Self; 5] = [Self::Opus, Self::Wav, Self::Flac, Self::Mp3, Self::Ogg];

    fn info(self) -> (&'static str, &'static str, &'static str, &'static [Codec]) {
        use Codec::*;
        match self {
            Self::Wav => ("wav", "WAV", "wav", &[Pcm]),
            Self::Flac => ("flac", "FLAC", "flac", &[Flac]),
            Self::Mp3 => ("mp3", "MP3", "mp3", &[Mp3]),
            Self::Ogg => ("ogg", "Ogg", "ogg", &[Vorbis, Opus, Flac]),
            Self::Opus => ("opus", "Opus", "ogg", &[Opus]),
        }
    }

    pub fn extension(self) -> &'static str {
        self.info().0
    }
    pub fn label(self) -> &'static str {
        self.info().1
    }
    pub fn audio_codecs(self) -> &'static [Codec] {
        self.info().3
    }
}

#[derive(Clone, Copy)]
pub struct ExportSettings {
    pub format: Format,
    pub codec: Codec,
    pub sample_rate: u32,
    pub bitrate_kbps: u32,
    pub opus_bitrate_mode: OpusBitrateMode,
}

impl From<Format> for ExportSettings {
    fn from(format: Format) -> Self {
        Self {
            format,
            codec: format.audio_codecs()[0],
            sample_rate: DEFAULT_SAMPLE_RATE,
            bitrate_kbps: DEFAULT_BITRATE_KBPS,
            opus_bitrate_mode: OpusBitrateMode::default(),
        }
    }
}

pub fn export_with_progress(
    project: &Project,
    path: &Path,
    settings: impl Into<ExportSettings>,
    mut progress: impl FnMut(ExportProgress) -> bool,
) -> Result<(), String> {
    let ExportSettings {
        format,
        codec,
        sample_rate,
        bitrate_kbps,
        opus_bitrate_mode,
    } = settings.into();
    if !format.audio_codecs().contains(&codec) {
        return Err("The audio codec is incompatible with this container".into());
    }
    if project.has_unrecorded_live_clips() {
        return Err("Record all live clips before exporting".into());
    }
    crate::ensure_output_is_not_an_asset(project, path)?;
    let assets = crate::snapshot_assets(project)?;
    ffmpeg::init().map_err(|e| format!("Could not initialize FFmpeg: {e}"))?;
    let total_frames = project.duration().as_sample_frame(sample_rate);
    if total_frames == 0 {
        return Err("The selected audio has no duration.".into());
    }
    let muxer = format.info().2;
    let temporary = crate::output::temporary_sibling(path)
        .map_err(|e| format!("Could not prepare audio export: {e}"))?;
    let mut rate = crate::video::progress::Rate::new();
    let mut report = |current, total| {
        progress(ExportProgress::EncodingAudio {
            samples: rate.count(current, total),
            sample_rate,
        })
    };
    if !report(0, total_frames) {
        return Err("Export cancelled".into());
    }
    let encoder = codec.open(
        sample_rate,
        bitrate_kbps,
        opus_bitrate_mode,
        crate::output::needs_global_header(muxer)?,
    )?;
    let mut packets = AudioPackets::new(encoder, project, &assets);
    let mut packet = packets
        .next(&mut report)?
        .ok_or("Audio encoder produced no packets")?;
    let mut output = ffmpeg::format::output_as(&temporary, muxer)
        .map_err(|e| format!("Could not create the {format:?} output file: {e}"))?;
    let stream_index = packets.encoder.add_stream(&mut output)?;
    output
        .write_header()
        .map_err(|e| format!("Could not write the {format:?} file header: {e}"))?;
    let dst_tb = output.stream(stream_index).unwrap().time_base();
    loop {
        crate::write_packet(
            &mut output,
            packet,
            stream_index,
            packets.encoder.time_base(),
            dst_tb,
        )
        .map_err(|e| format!("Could not write {format:?} audio data: {e}"))?;
        let Some(next) = packets.next(&mut report)? else {
            break;
        };
        packet = next;
    }
    crate::verify_assets_current(&assets)?;
    output
        .write_trailer()
        .map_err(|e| format!("Could not finalize the {format:?} file: {e}"))?;
    drop(output);
    temporary
        .persist(path)
        .map_err(|e| format!("Could not save audio export: {e}"))
}

pub(crate) enum Encoder {
    Ffmpeg(ffmpeg::codec::encoder::audio::Encoder),
    Shrimply {
        codec: Box<shrimply_aac::Encoder>,
        rate: u32,
        bitrate: u32,
        pts: i64,
    },
}

impl Encoder {
    pub fn shrimply(rate: u32, bitrate: u32) -> Result<Self, String> {
        Ok(Self::Shrimply {
            codec: Box::new(shrimply_aac::Encoder::new(rate, bitrate)?),
            rate,
            bitrate,
            pts: -(shrimply_aac::FRAME_SAMPLES as i64),
        })
    }

    pub fn add_stream(
        &self,
        output: &mut ffmpeg::format::context::Output,
    ) -> Result<usize, String> {
        let mut stream = match self {
            Self::Ffmpeg(codec) => output.add_stream_with(codec.as_ref()),
            Self::Shrimply { .. } => output.add_stream(None),
        }
        .map_err(|e| format!("Could not add audio stream: {e}"))?;
        stream.set_time_base(self.time_base());
        if let Self::Shrimply {
            codec,
            rate,
            bitrate,
            ..
        } = self
        {
            unsafe {
                let mut parameters = stream.parameters();
                let p = &mut *parameters.as_mut_ptr();
                crate::set_extradata(
                    p,
                    &codec.configuration(),
                    "Could not allocate Shrimply AAC configuration",
                )?;
                p.codec_type = sys::AVMediaType::AVMEDIA_TYPE_AUDIO;
                p.codec_id = sys::AVCodecID::AV_CODEC_ID_AAC;
                p.profile = sys::AV_PROFILE_AAC_LOW;
                p.sample_rate = *rate as i32;
                p.bit_rate = i64::from(*bitrate);
                p.frame_size = shrimply_aac::FRAME_SAMPLES as i32;
                p.initial_padding = p.frame_size;
                sys::av_channel_layout_default(&mut p.ch_layout, CHANNELS as i32);
            }
        }
        Ok(stream.index())
    }

    pub(crate) fn time_base(&self) -> ffmpeg::Rational {
        match self {
            Self::Ffmpeg(c) => c.time_base(),
            Self::Shrimply { rate, .. } => ffmpeg::Rational(1, *rate as i32),
        }
    }
}

pub(crate) struct AudioPackets<'a> {
    pub(crate) encoder: Encoder,
    mixer: streaming::OfflineProjectMix<'a>,
    assets: &'a [AssetSnapshot],
    samples: VecDeque<f32>,
    reusable_frame: Option<ffmpeg::frame::Audio>,
    frame_size: usize,
    submitted: u64,
    draining: bool,
    pub mix_ns: u128,
    pub encode_ns: u128,
}

impl<'a> AudioPackets<'a> {
    pub fn new(encoder: Encoder, project: &'a Project, assets: &'a [AssetSnapshot]) -> Self {
        let (rate, frame_size) = match &encoder {
            Encoder::Ffmpeg(c) => (
                c.rate(),
                usize::try_from(c.frame_size())
                    .ok()
                    .filter(|&s| s > 0)
                    .unwrap_or(1024),
            ),
            Encoder::Shrimply { rate, .. } => (*rate, shrimply_aac::FRAME_SAMPLES),
        };
        Self {
            mixer: streaming::OfflineProjectMix::new(project, rate),
            frame_size,
            encoder,
            assets,
            samples: VecDeque::new(),
            reusable_frame: None,
            submitted: 0,
            draining: false,
            mix_ns: 0,
            encode_ns: 0,
        }
    }

    pub fn next(
        &mut self,
        mut progress: impl FnMut(u64, u64) -> bool,
    ) -> Result<Option<ffmpeg::Packet>, String> {
        let (started, initial_mix_ns) = (Instant::now(), self.mix_ns);
        let mut packet = ffmpeg::Packet::empty();
        let result = loop {
            if let Encoder::Ffmpeg(codec) = &mut self.encoder {
                match codec.receive_packet(&mut packet) {
                    Ok(()) => break Some(packet),
                    Err(ffmpeg::Error::Eof) if self.draining => break None,
                    Err(ffmpeg::Error::Other { errno }) if errno == EAGAIN && !self.draining => {}
                    Err(e) => return Err(format!("Receive encoded audio: {e}")),
                }
            }
            while !self.draining && self.samples.len() < self.frame_size * CHANNELS {
                crate::ensure_assets_current(self.assets)?;
                let t = Instant::now();
                let total = self.mixer.total_frames();
                let chunk = self
                    .mixer
                    .next_chunk(|_, _| progress(self.submitted, total))?;
                self.mix_ns += t.elapsed().as_nanos();
                let Some(chunk) = chunk else { break };
                self.samples.extend(chunk);
            }
            let frames = self.frame_size.min(self.samples.len() / CHANNELS);
            self.draining = frames == 0;
            let source_pts = i64::try_from(self.submitted)
                .map_err(|_| "Audio timestamp exceeds the exact range")?;
            let samples = &self.samples.make_contiguous()[..frames * CHANNELS];
            let encoded = match &mut self.encoder {
                Encoder::Ffmpeg(codec) if self.draining => {
                    codec
                        .send_eof()
                        .map_err(|e| format!("Finalize audio encoder: {e}"))?;
                    continue;
                }
                Encoder::Ffmpeg(codec) => {
                    let reuse = self.reusable_frame.as_mut().is_some_and(|f| {
                        f.samples() == frames
                            && unsafe { sys::av_frame_is_writable(f.as_mut_ptr()) != 0 }
                    });
                    let frame = if reuse {
                        self.reusable_frame.as_mut().unwrap()
                    } else {
                        let mut f = ffmpeg::frame::Audio::new(
                            codec.format(),
                            frames,
                            ffmpeg::channel_layout::ChannelLayout::STEREO,
                        );
                        f.set_rate(codec.rate());
                        self.reusable_frame.insert(f)
                    };
                    frame.set_pts(Some(source_pts));
                    fill_frame(frame, samples);
                    codec
                        .send_frame(frame)
                        .map_err(|e| format!("Encode audio frame: {e}"))?;
                    None
                }
                Encoder::Shrimply { codec, pts, .. } => {
                    if self.draining && (source_pts == 0 || *pts >= source_pts) {
                        break None;
                    }
                    let mut block = [[0.0; CHANNELS]; shrimply_aac::FRAME_SAMPLES];
                    block[..frames].copy_from_slice(samples.as_chunks::<CHANNELS>().0);
                    codec
                        .encode(&block)
                        .map(|data| {
                            let pkt = aac_packet(
                                &data,
                                *pts,
                                if self.draining { source_pts } else { i64::MAX },
                            );
                            *pts += shrimply_aac::FRAME_SAMPLES as i64;
                            pkt
                        })
                        .transpose()?
                }
            };
            drop(self.samples.drain(..frames * CHANNELS));
            self.submitted += frames as u64;
            if !progress(self.submitted, self.mixer.total_frames()) {
                return Err("Export cancelled".into());
            }
            if encoded.is_some() {
                break encoded;
            }
        };
        self.encode_ns += started
            .elapsed()
            .as_nanos()
            .saturating_sub(self.mix_ns - initial_mix_ns);
        Ok(result)
    }
}

fn aac_packet(data: &[u8], pts: i64, total: i64) -> Result<ffmpeg::Packet, String> {
    let frame_size = shrimply_aac::FRAME_SAMPLES as i64;
    let duration = total.saturating_sub(pts).min(frame_size);
    let mut packet = ffmpeg::Packet::copy(data);
    packet.set_pts(Some(pts));
    packet.set_dts(Some(pts));
    packet.set_duration(duration);
    packet.set_flags(ffmpeg::packet::Flags::KEY);
    let (leading, trailing) = (
        if pts < 0 { frame_size as u32 } else { 0 },
        (frame_size - duration) as u32,
    );
    if leading != 0 || trailing != 0 {
        unsafe {
            let skip = sys::av_packet_new_side_data(
                packet.as_mut_ptr(),
                sys::AVPacketSideDataType::AV_PKT_DATA_SKIP_SAMPLES,
                10,
            );
            if skip.is_null() {
                return Err("Could not allocate Shrimply AAC packet padding information".into());
            }
            let skip = std::slice::from_raw_parts_mut(skip, 10);
            skip[..4].copy_from_slice(&leading.to_le_bytes());
            skip[4..8].copy_from_slice(&trailing.to_le_bytes());
            skip[8..].fill(0);
        }
    }
    Ok(packet)
}

fn fill_frame(frame: &mut ffmpeg::frame::Audio, samples: &[f32]) {
    let clamp = |s: f32| s.clamp(-1.0, 1.0);
    let pairs = samples.as_chunks::<CHANNELS>().0;
    match frame.format() {
        Sample::I16(Type::Packed) => {
            let i16s = |s: f32| (clamp(s) * i16::MAX as f32).round() as i16;
            for (dst, s) in frame.plane_mut::<(i16, i16)>(0).iter_mut().zip(pairs) {
                *dst = (i16s(s[0]), i16s(s[1]));
            }
        }
        Sample::F32(Type::Planar) => {
            for ch in 0..CHANNELS {
                for (dst, s) in frame.plane_mut::<f32>(ch).iter_mut().zip(pairs) {
                    *dst = clamp(s[ch]);
                }
            }
        }
        Sample::F32(Type::Packed) => {
            for (dst, s) in frame.plane_mut::<(f32, f32)>(0).iter_mut().zip(pairs) {
                *dst = (clamp(s[0]), clamp(s[1]));
            }
        }
        _ => unreachable!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shrimply_project_document::project::{
        AudioItem, AudioTrack, Project, RepeatStrategy, Time,
    };

    #[test]
    fn exports_all_audio_formats() {
        let directory =
            std::env::temp_dir().join(format!("shrimply-audio-export-test-{}", std::process::id()));
        std::fs::create_dir_all(&directory).unwrap();
        let source_path = directory.join("source.wav");
        let mut source = hound::WavWriter::create(
            &source_path,
            hound::WavSpec {
                channels: CHANNELS as u16,
                sample_rate: DEFAULT_SAMPLE_RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        let duration = Time::from_fraction(5, 4);
        let sample_frames = duration.as_sample_frame(DEFAULT_SAMPLE_RATE);
        let mut random = fastrand::Rng::with_seed(0);
        for _ in 0..sample_frames as usize * CHANNELS {
            let sample = random.f32() * 4.0 - 2.0;
            source
                .write_sample((sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16)
                .unwrap();
        }
        source.finalize().unwrap();

        let item = AudioItem::builder(Time::ZERO, duration)
            .id(Default::default())
            .source_duration(duration)
            .repeat_strategy(RepeatStrategy::Empty)
            .file(&source_path)
            .build();
        let project = Project {
            name: "Audio export test".to_string(),
            audio_tracks: vec![
                AudioTrack {
                    items: vec![item.clone()].into(),
                    ..Default::default()
                },
                AudioTrack {
                    items: vec![item].into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mixed =
            streaming::mix_project_offline(&project, DEFAULT_SAMPLE_RATE, |_, _| true).unwrap();
        assert!(mixed.iter().any(|sample| !(-1.0..=1.0).contains(sample)));
        for (format, encoder_name, container_name) in [
            (Format::Wav, "pcm_s16le", "wav"),
            (Format::Flac, "flac", "flac"),
            (Format::Mp3, "libmp3lame", "mp3"),
            (Format::Ogg, "libvorbis", "ogg"),
            (Format::Opus, "libopus", "ogg"),
        ] {
            let path = directory.join(format!("audio.{}", format.extension()));
            export_with_progress(&project, &path, format, |_| true).unwrap();
            if matches!(format, Format::Wav) {
                assert_eq!(
                    u64::from(hound::WavReader::open(&path).unwrap().duration()),
                    sample_frames
                );
            }
            let input = ffmpeg::format::input(&path).unwrap();
            assert_eq!(input.format().name(), container_name);
            let stream = input.streams().best(ffmpeg::media::Type::Audio).unwrap();
            let parameters = stream.parameters();
            assert_eq!(
                parameters.id(),
                ffmpeg::codec::encoder::find_by_name(encoder_name)
                    .unwrap()
                    .id()
            );
            unsafe {
                assert_eq!(
                    (*parameters.as_ptr()).sample_rate,
                    DEFAULT_SAMPLE_RATE as i32
                );
                assert_eq!(
                    (*parameters.as_ptr()).ch_layout.nb_channels,
                    CHANNELS as i32
                );
                if matches!(format, Format::Wav | Format::Flac) {
                    assert_eq!(
                        (*parameters.as_ptr())
                            .bits_per_raw_sample
                            .max((*parameters.as_ptr()).bits_per_coded_sample),
                        16
                    );
                }
            }
            assert!(input.duration() > 0);
        }

        let path = directory.join("audio.mp4");
        let assets = crate::snapshot_assets(&project).unwrap();
        let encoder = Encoder::shrimply(DEFAULT_SAMPLE_RATE, 192_000).unwrap();
        let mut output = ffmpeg::format::output_as(&path, "mp4").unwrap();
        let index = encoder.add_stream(&mut output).unwrap();
        output.write_header().unwrap();
        let time_base = output.stream(index).unwrap().time_base();
        let mut packets = AudioPackets::new(encoder, &project, &assets);
        let mut pts = -(shrimply_aac::FRAME_SAMPLES as i64);
        while let Some(packet) = packets.next(|_, _| true).unwrap() {
            assert_eq!(packet.pts(), Some(pts));
            pts += packet.duration();
            crate::write_packet(
                &mut output,
                packet,
                index,
                packets.encoder.time_base(),
                time_base,
            )
            .unwrap();
        }
        assert_eq!(pts, sample_frames as i64);
        output.write_trailer().unwrap();
        drop(output);

        let mut input = ffmpeg::format::input(&path).unwrap();
        let stream = input.streams().best(ffmpeg::media::Type::Audio).unwrap();
        assert_eq!(stream.parameters().id(), ffmpeg::codec::Id::AAC);
        assert_eq!(
            stream.time_base(),
            ffmpeg::Rational(1, DEFAULT_SAMPLE_RATE as i32)
        );
        assert_eq!(stream.duration(), sample_frames as i64);
        let mut decoder = ffmpeg::codec::Context::from_parameters(stream.parameters())
            .unwrap()
            .decoder()
            .audio()
            .unwrap();
        let mut decoded = 0;
        let mut frame = ffmpeg::frame::Audio::empty();
        for (_, packet) in input.packets() {
            decoder.send_packet(&packet).unwrap();
            while decoder.receive_frame(&mut frame).is_ok() {
                decoded += frame.samples();
            }
        }
        decoder.send_eof().unwrap();
        while decoder.receive_frame(&mut frame).is_ok() {
            decoded += frame.samples();
        }
        assert!(decoded >= sample_frames as usize);
        let _ = std::fs::remove_dir_all(&directory);
    }
}
