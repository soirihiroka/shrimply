use crate::video::ExportProgress;
use std::{collections::VecDeque, path::Path, time::Instant};

use ffmpeg_next::{self as ffmpeg, packet::Mut as _, sys};
use libc::EAGAIN;
use serde::{Deserialize, Serialize};

use shrimply_audio_engine::streaming;
use shrimply_project_document::project::Project;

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

impl Codec {
    pub fn label(self) -> &'static str {
        match self {
            Self::Opus => "Opus",
            Self::ShrimplyAac => "Shrimply AAC",
            Self::Aac => "AAC",
            #[cfg(target_os = "macos")]
            Self::AudioToolboxAac => "AudioToolbox AAC",
            Self::Pcm => "PCM (16-bit)",
            Self::Flac => "FLAC",
            Self::Mp3 => "MP3",
            Self::Vorbis => "Vorbis",
        }
    }

    fn ffmpeg(self) -> Option<(&'static str, ffmpeg::format::Sample)> {
        use ffmpeg::format::{Sample, sample::Type};
        Some(match self {
            Self::ShrimplyAac => return None,
            Self::Opus => ("libopus", Sample::F32(Type::Packed)),
            Self::Aac => ("aac", Sample::F32(Type::Planar)),
            #[cfg(target_os = "macos")]
            Self::AudioToolboxAac => ("aac_at", Sample::I16(Type::Packed)),
            Self::Pcm => ("pcm_s16le", Sample::I16(Type::Packed)),
            Self::Flac => ("flac", Sample::I16(Type::Packed)),
            Self::Mp3 => ("libmp3lame", Sample::F32(Type::Planar)),
            Self::Vorbis => ("libvorbis", Sample::F32(Type::Planar)),
        })
    }

    pub(crate) fn available(self) -> bool {
        self.ffmpeg()
            .is_none_or(|(name, _)| ffmpeg::codec::encoder::find_by_name(name).is_some())
    }

    pub(crate) fn sample_rates(self) -> Vec<u32> {
        let rates = self
            .ffmpeg()
            .and_then(|(name, _)| ffmpeg::codec::encoder::find_by_name(name))
            .and_then(|codec| codec.audio().ok())
            .and_then(|codec| codec.rates());
        if self == Self::Opus {
            return rates.map_or_else(
                || vec![DEFAULT_SAMPLE_RATE],
                |rates| rates.map(|rate| rate as u32).collect(),
            );
        }
        // Stereo MP3 at the export bitrate requires MPEG-1 sample rates.
        let advertised: &[u32] = match self {
            Self::Mp3 => &[32_000, 44_100, DEFAULT_SAMPLE_RATE],
            // Managed Vorbis does not accept the same bitrates at 96 kHz.
            Self::Vorbis => &[44_100, DEFAULT_SAMPLE_RATE],
            _ => &[44_100, DEFAULT_SAMPLE_RATE, 96_000],
        };
        rates.map_or_else(
            || advertised.to_vec(),
            |rates| {
                let rates: Vec<_> = rates.map(|rate| rate as u32).collect();
                advertised
                    .iter()
                    .copied()
                    .filter(|rate| rates.contains(rate))
                    .collect()
            },
        )
    }

    pub(crate) fn bitrate(self) -> Option<Bitrate> {
        match self {
            Self::Pcm | Self::Flac => None,
            Self::Mp3 => Some(Bitrate::Choices(&[
                32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
            ])),
            Self::Vorbis => Some(Bitrate::Range([64, 256, 8])),
            _ => Some(Bitrate::Range([32, 512, 8])),
        }
    }

    pub(crate) fn open(
        self,
        sample_rate: u32,
        bitrate_kbps: u32,
        opus_bitrate_mode: OpusBitrateMode,
        global_header: bool,
    ) -> Result<Encoder, String> {
        let bitrate_control = self.bitrate();
        if let Some(Bitrate::Choices(choices)) = bitrate_control
            && !choices.contains(&bitrate_kbps)
        {
            return Err(format!(
                "{} does not support {bitrate_kbps} kbps",
                self.label()
            ));
        }
        let bitrate = bitrate_kbps
            .checked_mul(1_000)
            .ok_or("Audio bitrate out of range")?;
        let Some((name, sample_format)) = self.ffmpeg() else {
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
        open_encoder(
            codec,
            sample_rate,
            sample_format,
            bitrate_control.map(|_| bitrate as usize),
            global_header,
            options,
        )
        .map(Encoder::Ffmpeg)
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

struct Container {
    extension: &'static str,
    label: &'static str,
    mime: &'static str,
    muxer: &'static str,
    codecs: &'static [Codec],
}

impl Format {
    pub const ALL: [Self; 5] = [Self::Opus, Self::Wav, Self::Flac, Self::Mp3, Self::Ogg];

    fn container(self) -> Container {
        use Codec::*;
        let (extension, label, mime, muxer, codecs): (_, _, _, _, &'static [Codec]) = match self {
            Self::Wav => ("wav", "WAV", "audio/wav", "wav", &[Pcm]),
            Self::Flac => ("flac", "FLAC", "audio/flac", "flac", &[Flac]),
            Self::Mp3 => ("mp3", "MP3", "audio/mpeg", "mp3", &[Mp3]),
            Self::Ogg => ("ogg", "Ogg", "audio/ogg", "ogg", &[Vorbis, Opus, Flac]),
            Self::Opus => ("opus", "Opus", "audio/ogg", "ogg", &[Opus]),
        };
        Container {
            extension,
            label,
            mime,
            muxer,
            codecs,
        }
    }

    pub fn label(self) -> &'static str {
        self.container().label
    }

    pub fn mime_type(self) -> &'static str {
        self.container().mime
    }

    pub fn extension(self) -> &'static str {
        self.container().extension
    }

    pub fn audio_codecs(self) -> &'static [Codec] {
        self.container().codecs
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
    let settings = settings.into();
    let format = settings.format;
    crate::ensure_output_is_not_an_asset(project, path)?;
    let assets = crate::snapshot_assets(project)?;
    let temporary = crate::output::temporary_sibling(path)
        .map_err(|error| format!("Could not prepare audio export: {error}"))?;
    export_inner(
        project,
        settings,
        &assets,
        || {
            ffmpeg::format::output_as(&temporary, format.container().muxer)
                .map_err(|error| format!("Could not create the {format:?} output file: {error}"))
        },
        &mut progress,
    )?;
    temporary
        .persist(path)
        .map_err(|error| format!("Could not save audio export: {error}"))
}

pub fn export_to_stream(
    project: &Project,
    settings: impl Into<ExportSettings>,
    open: impl FnOnce() -> Result<ffmpeg::format::context::StreamIo, String>,
    mut progress: impl FnMut(ExportProgress) -> bool,
) -> Result<(), String> {
    let settings = settings.into();
    let format = settings.format;
    let assets = crate::snapshot_assets(project)?;
    export_inner(
        project,
        settings,
        &assets,
        || {
            ffmpeg::format::output_to_stream(open()?, None, Some(format.container().muxer))
                .map_err(|error| format!("Could not create the {format:?} output file: {error}"))
        },
        &mut progress,
    )
}

fn export_inner(
    project: &Project,
    settings: ExportSettings,
    assets: &[shrimply_project_document::project::AssetSnapshot],
    open: impl FnOnce() -> Result<ffmpeg::format::context::Output, String>,
    progress: &mut impl FnMut(ExportProgress) -> bool,
) -> Result<(), String> {
    let ExportSettings {
        format,
        codec,
        sample_rate,
        bitrate_kbps,
        opus_bitrate_mode,
    } = settings;
    if !format.audio_codecs().contains(&codec) {
        return Err("The audio codec is incompatible with this container".into());
    }
    if project.has_unrecorded_live_clips() {
        return Err("Record all live clips before exporting".into());
    }
    ffmpeg::init().map_err(|error| format!("Could not initialize FFmpeg: {error}"))?;
    let total_frames = project.duration().as_sample_frame(sample_rate);
    if total_frames == 0 {
        return Err("The selected audio has no duration.".to_string());
    }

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
        crate::output::needs_global_header(format.container().muxer)?,
    )?;
    let mut packets = AudioPackets::new(encoder, project, assets);
    let mut packet = packets
        .next(&mut report)?
        .ok_or("Audio encoder produced no packets")?;
    let mut output = open()?;
    let stream_index = packets.encoder.add_stream(&mut output)?;
    output
        .write_header()
        .map_err(|error| format!("Could not write the {format:?} file header: {error}"))?;
    let stream_time_base = output.stream(stream_index).unwrap().time_base();
    loop {
        crate::write_packet(
            &mut output,
            packet,
            stream_index,
            packets.encoder.time_base(),
            stream_time_base,
        )
        .map_err(|error| format!("Could not write {format:?} audio data: {error}"))?;
        let Some(next) = packets.next(&mut report)? else {
            break;
        };
        packet = next;
    }
    crate::verify_assets_current(assets)?;
    output
        .write_trailer()
        .map_err(|error| format!("Could not finalize the {format:?} file: {error}"))
}

fn open_encoder(
    codec: ffmpeg::Codec,
    sample_rate: u32,
    sample_format: ffmpeg::format::Sample,
    bitrate: Option<usize>,
    global_header: bool,
    options: ffmpeg::Dictionary<'_>,
) -> Result<ffmpeg::codec::encoder::audio::Encoder, String> {
    let mut encoder = ffmpeg::codec::Context::new_with_codec(codec)
        .encoder()
        .audio()
        .map_err(|error| format!("Configure {} audio encoder: {error}", codec.name()))?;
    encoder.set_rate(sample_rate as i32);
    encoder.set_channel_layout(ffmpeg::channel_layout::ChannelLayout::STEREO);
    encoder.set_format(sample_format);
    encoder.set_time_base(ffmpeg::Rational(1, sample_rate as i32));
    if let Some(bitrate) = bitrate {
        encoder.set_bit_rate(bitrate);
    }
    if global_header {
        unsafe {
            (*encoder.as_mut_ptr()).flags |= ffmpeg::sys::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
        }
    }
    encoder
        .open_as_with(codec, options)
        .map_err(|error| format!("Open {} audio encoder: {error}", codec.name()))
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
        .map_err(|error| format!("Could not add audio stream: {error}"))?;
        stream.set_time_base(self.time_base());
        if let Self::Shrimply {
            codec,
            rate,
            bitrate,
            ..
        } = self
        {
            let configuration = codec.configuration();
            // The AVStream owns codecpar, including the padded FFmpeg allocation.
            unsafe {
                let mut parameters = stream.parameters();
                let parameters = &mut *parameters.as_mut_ptr();
                parameters.extradata = sys::av_mallocz(
                    configuration.len() + sys::AV_INPUT_BUFFER_PADDING_SIZE as usize,
                )
                .cast();
                if parameters.extradata.is_null() {
                    return Err("Could not allocate Shrimply AAC configuration".into());
                }
                std::ptr::copy_nonoverlapping(
                    configuration.as_ptr(),
                    parameters.extradata,
                    configuration.len(),
                );
                parameters.extradata_size = configuration.len() as i32;
                parameters.codec_type = sys::AVMediaType::AVMEDIA_TYPE_AUDIO;
                parameters.codec_id = sys::AVCodecID::AV_CODEC_ID_AAC;
                parameters.profile = sys::AV_PROFILE_AAC_LOW;
                parameters.sample_rate = *rate as i32;
                parameters.bit_rate = i64::from(*bitrate);
                parameters.frame_size = shrimply_aac::FRAME_SAMPLES as i32;
                parameters.initial_padding = parameters.frame_size;
                sys::av_channel_layout_default(&mut parameters.ch_layout, CHANNELS as i32);
            }
        }
        Ok(stream.index())
    }

    pub(crate) fn time_base(&self) -> ffmpeg::Rational {
        match self {
            Self::Ffmpeg(codec) => codec.time_base(),
            Self::Shrimply { rate, .. } => ffmpeg::Rational(1, *rate as i32),
        }
    }
}

pub(crate) struct AudioPackets<'a> {
    pub(crate) encoder: Encoder,
    mixer: streaming::OfflineProjectMix<'a>,
    assets: &'a [shrimply_project_document::project::AssetSnapshot],
    samples: VecDeque<f32>,
    frame_size: usize,
    submitted: u64,
    draining: bool,
    pub mix_ns: u128,
    pub encode_ns: u128,
}

impl<'a> AudioPackets<'a> {
    pub fn new(
        encoder: Encoder,
        project: &'a Project,
        assets: &'a [shrimply_project_document::project::AssetSnapshot],
    ) -> Self {
        let (rate, frame_size) = match &encoder {
            Encoder::Ffmpeg(codec) => (
                codec.rate(),
                usize::try_from(codec.frame_size())
                    .ok()
                    .filter(|&size| size > 0)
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
        let started = Instant::now();
        let initial_mix_ns = self.mix_ns;
        let mut packet = ffmpeg::Packet::empty();
        let packet = loop {
            if let Encoder::Ffmpeg(codec) = &mut self.encoder {
                match codec.receive_packet(&mut packet) {
                    Ok(()) => break Some(packet),
                    Err(ffmpeg::Error::Eof) if self.draining => break None,
                    Err(ffmpeg::Error::Other { errno }) if errno == EAGAIN && !self.draining => {}
                    Err(error) => return Err(format!("Receive encoded audio: {error}")),
                }
            }
            while !self.draining && self.samples.len() < self.frame_size * CHANNELS {
                crate::ensure_assets_current(self.assets)?;
                let started = Instant::now();
                let total_frames = self.mixer.total_frames();
                let samples = self
                    .mixer
                    .next_chunk(|_, _| progress(self.submitted, total_frames))?;
                self.mix_ns += started.elapsed().as_nanos();
                let Some(samples) = samples else {
                    break;
                };
                self.samples.extend(samples);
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
                        .map_err(|error| format!("Finalize audio encoder: {error}"))?;
                    continue;
                }
                Encoder::Ffmpeg(codec) => {
                    let mut frame = ffmpeg::frame::Audio::new(
                        codec.format(),
                        frames,
                        ffmpeg::channel_layout::ChannelLayout::STEREO,
                    );
                    frame.set_rate(codec.rate());
                    frame.set_pts(Some(source_pts));
                    fill_frame(&mut frame, samples);
                    codec
                        .send_frame(&frame)
                        .map_err(|error| format!("Encode audio frame: {error}"))?;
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
                            let total = if self.draining { source_pts } else { i64::MAX };
                            let result = aac_packet(&data, *pts, total);
                            *pts += shrimply_aac::FRAME_SAMPLES as i64;
                            result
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
        Ok(packet)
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

    let leading = if pts < 0 { frame_size as u32 } else { 0 };
    let trailing = (frame_size - duration) as u32;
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
    match frame.format() {
        ffmpeg::format::Sample::I16(ffmpeg::format::sample::Type::Packed) => {
            for (sample, stereo) in frame
                .plane_mut::<(i16, i16)>(0)
                .iter_mut()
                .zip(samples.as_chunks::<CHANNELS>().0.iter())
            {
                *sample = (to_i16(stereo[0]), to_i16(stereo[1]));
            }
        }
        ffmpeg::format::Sample::F32(ffmpeg::format::sample::Type::Planar) => {
            for channel in 0..CHANNELS {
                for (sample, value) in frame
                    .plane_mut::<f32>(channel)
                    .iter_mut()
                    .zip(samples[channel..].iter().step_by(CHANNELS))
                {
                    *sample = value.clamp(-1.0, 1.0);
                }
            }
        }
        ffmpeg::format::Sample::F32(ffmpeg::format::sample::Type::Packed) => {
            for (sample, stereo) in frame
                .plane_mut::<(f32, f32)>(0)
                .iter_mut()
                .zip(samples.as_chunks::<CHANNELS>().0.iter())
            {
                *sample = (stereo[0].clamp(-1.0, 1.0), stereo[1].clamp(-1.0, 1.0));
            }
        }
        _ => unreachable!(),
    }
}

fn to_i16(sample: f32) -> i16 {
    (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16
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
        let second_item = item.clone();
        let project = Project {
            name: "Audio export test".to_string(),
            audio_tracks: vec![
                AudioTrack {
                    items: vec![item],
                    ..Default::default()
                },
                AudioTrack {
                    items: vec![second_item],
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
            let expected_codec = ffmpeg::codec::encoder::find_by_name(encoder_name)
                .unwrap()
                .id();
            assert_eq!(parameters.id(), expected_codec);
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
                decoded += frame.samples() as u64;
            }
        }
        decoder.send_eof().unwrap();
        while decoder.receive_frame(&mut frame).is_ok() {
            decoded += frame.samples() as u64;
        }
        assert!(
            (sample_frames..sample_frames + shrimply_aac::FRAME_SAMPLES as u64).contains(&decoded)
        );

        std::fs::remove_dir_all(directory).unwrap();
    }
}
