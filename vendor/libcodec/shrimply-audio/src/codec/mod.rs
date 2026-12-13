// SPDX-License-Identifier: LGPL-3.0-or-later

//! Pure-Rust audio packet decoders.

pub mod aac;
pub mod alac;
pub mod flac;
pub mod mp3;
pub mod opus;
pub mod pcm;
pub mod vorbis;

use crate::container::{CodecConfig, CodecId, Error, Result};

/// Unified interface implemented by all packetized audio codecs.
pub trait PacketDecoder: Send {
    /// Decode one encoded packet into planar `f32` channel buffers (normalized to `[-1.0, 1.0]`).
    /// Returns the number of decoded PCM frames per channel.
    fn decode_packet(&mut self, packet: &[u8]) -> Result<usize>;

    /// Decode one packet when the caller will discard the leading `skip_frames` samples
    /// (lets multi-granule codecs such as MP3 skip unused synthesis windows on seeks).
    fn decode_packet_skip(&mut self, packet: &[u8], _skip_frames: usize) -> Result<usize> {
        self.decode_packet(packet)
    }

    /// Borrow decoded planar channel slices (`channels().len()` channels, each length >= returned frames).
    fn channels(&self) -> &[Vec<f32>];

    /// Reset internal stateful buffers (overlap, bit reservoir, predictors) for a cold seek.
    fn reset(&mut self);

    /// Number of preceding packets required for overlap/state convergence when seeking.
    /// Default is 0 (independently decodable codecs: PCM, FLAC, ALAC).
    fn preroll_packets(&self, _packet_bytes: &[u8]) -> usize {
        0
    }

    /// Optional fast warmup hook for predecessor packets during a seek (skips unused output work).
    /// `remaining_preroll` is the number of preroll packets still to come after this one
    /// (`0` = the final preroll packet immediately before the target packet).
    /// `target_skip` is the number of leading samples that will be skipped in the target packet.
    fn warmup_packet(
        &mut self,
        packet: &[u8],
        _remaining_preroll: usize,
        _target_skip: usize,
    ) -> Result<()> {
        let _ = self.decode_packet(packet)?;
        Ok(())
    }
}

pub fn create_decoder(
    codec: CodecId,
    sample_rate: u32,
    channels: u16,
    config: &CodecConfig,
) -> Result<Box<dyn PacketDecoder>> {
    match codec {
        CodecId::Pcm(fmt) => Ok(Box::new(pcm::PcmDecoder::new(fmt, channels as usize))),
        CodecId::Flac => {
            let (max_block, ch, bps) = match config {
                CodecConfig::FlacStreamInfo {
                    max_block_size,
                    channels,
                    bits_per_sample,
                    ..
                } => (
                    *max_block_size as usize,
                    *channels as usize,
                    *bits_per_sample,
                ),
                _ => (4096, channels as usize, 16),
            };
            Ok(Box::new(flac::FlacDecoder::new(max_block, ch, bps)))
        }
        CodecId::Alac => {
            let CodecConfig::AlacCookie(cookie) = config else {
                return Err(Error::InvalidData(
                    "ALAC decoder requires magic cookie".into(),
                ));
            };
            Ok(Box::new(alac::AlacDecoder::new(cookie)?))
        }
        CodecId::Mp3 => Ok(Box::new(mp3::Mp3Decoder::new(channels as usize))),
        CodecId::AacLc => {
            let CodecConfig::AacConfig {
                audio_specific_config,
                is_adts,
            } = config
            else {
                return Err(Error::InvalidData(
                    "AAC-LC requires AudioSpecificConfig".into(),
                ));
            };
            Ok(Box::new(aac::AacDecoder::new(
                audio_specific_config,
                *is_adts,
            )?))
        }
        CodecId::Vorbis => {
            let CodecConfig::VorbisSetup(setup) = config else {
                return Err(Error::InvalidData(
                    "Vorbis requires parsed setup data".into(),
                ));
            };
            Ok(Box::new(vorbis::VorbisDecoder::from_setup(
                std::sync::Arc::clone(setup),
            )))
        }
        CodecId::Opus => {
            let CodecConfig::OpusHead {
                channels,
                output_gain_db_q8,
                stream_count,
                coupled_count,
                channel_mapping,
                ..
            } = config
            else {
                return Err(Error::InvalidData("Opus requires OpusHead config".into()));
            };
            let _ = sample_rate;
            Ok(Box::new(opus::OpusDecoder::new(
                *channels,
                *output_gain_db_q8,
                *stream_count,
                *coupled_count,
                channel_mapping,
            )?))
        }
    }
}
