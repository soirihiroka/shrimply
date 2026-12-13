// SPDX-License-Identifier: LGPL-3.0-or-later

//! Pure-Rust high-speed audio decoders and sample-accurate random-seek engine for `libcodec`.
//!
//! Supported codecs: AAC-LC, MP3, Opus, Vorbis, FLAC, ALAC, and uncompressed PCM.
//! Supported containers: WAV/RF64, AIFF/AIFC, FLAC, MP3 (ID3 + Xing/Info/VBRI), ADTS,
//! Ogg (Vorbis, Opus, OggFLAC), and ISO BMFF (MP4, M4A, MOV).

pub mod bits;
pub mod codec;
pub mod container;
pub mod index;
pub mod math;
pub mod resample;
pub mod source;

use std::path::Path;
use std::sync::Arc;

use crate::codec::{PacketDecoder, create_decoder};
use crate::container::parse_container;
use crate::index::{PacketEntry, PacketIndex};
use crate::resample::{StereoResampler, downmix_planar_to_stereo, downmix_planar_to_stereo_slice};
use crate::source::{MediaSource, ReadSeek};

pub use crate::container::{AudioStreamInfo, CodecConfig, CodecId, Error, PcmFormat, Result};

/// High-performance random-access audio decoder outputting interleaved stereo `f32` PCM.
pub struct AudioDecoder {
    source: MediaSource,
    info: AudioStreamInfo,
    index: PacketIndex,
    decoder: Option<Box<dyn PacketDecoder>>,
    resampler: StereoResampler,
    output_rate: u32,
    /// Current sequential playback position in source-rate playable samples.
    source_pos: u64,
    /// Next packet index expected during continuous playback (avoids redundant seek/preroll!).
    next_packet: usize,
    /// Decoded source-rate interleaved stereo ring/window for current packet remainder.
    pending_stereo: Vec<f32>,
    pending_read: usize,
    /// Reusable packet scratch buffer for zero-alloc reads.
    pkt_scratch: Vec<u8>,
    /// Reusable buffer for stereo resampler output.
    resample_buf: Vec<f32>,
    resample_read: usize,
    /// Current position in output-rate samples (when resampling).
    output_pos: u64,
}

/// Builder for opening an [`AudioDecoder`] with optional target track and output sample rate.
pub struct DecoderBuilder {
    track_index: usize,
    output_sample_rate: Option<u32>,
}

impl Default for DecoderBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl DecoderBuilder {
    pub fn new() -> Self {
        Self {
            track_index: 0,
            output_sample_rate: None,
        }
    }

    pub fn track_index(mut self, track_index: usize) -> Self {
        self.track_index = track_index;
        self
    }

    pub fn output_sample_rate(mut self, sample_rate: u32) -> Self {
        self.output_sample_rate = Some(sample_rate);
        self
    }

    pub fn open_file(self, path: &Path) -> Result<AudioDecoder> {
        let source = MediaSource::open_file(path)?;
        AudioDecoder::open_source(source, self.track_index, self.output_sample_rate)
    }

    pub fn open_bytes(self, bytes: impl Into<Arc<[u8]>>) -> Result<AudioDecoder> {
        let source = MediaSource::from_bytes(bytes);
        AudioDecoder::open_source(source, self.track_index, self.output_sample_rate)
    }

    pub fn open_reader(self, reader: Box<dyn ReadSeek>) -> Result<AudioDecoder> {
        let source = MediaSource::from_reader(reader)?;
        AudioDecoder::open_source(source, self.track_index, self.output_sample_rate)
    }
}

impl AudioDecoder {
    pub fn builder() -> DecoderBuilder {
        DecoderBuilder::new()
    }

    pub fn open_file(path: &Path) -> Result<Self> {
        Self::builder().open_file(path)
    }

    pub fn open_bytes(bytes: impl Into<Arc<[u8]>>) -> Result<Self> {
        Self::builder().open_bytes(bytes)
    }

    pub fn open_reader(reader: Box<dyn ReadSeek>) -> Result<Self> {
        Self::builder().open_reader(reader)
    }

    fn open_source(
        mut source: MediaSource,
        track_index: usize,
        output_sample_rate: Option<u32>,
    ) -> Result<Self> {
        let track = parse_container(&mut source, track_index)?;
        let output_rate = output_sample_rate.unwrap_or(track.info.sample_rate);
        let decoder = match track.index {
            PacketIndex::UniformPcm { .. } => None,
            PacketIndex::Packets { .. } => Some(create_decoder(
                track.info.codec,
                track.info.sample_rate,
                track.info.channels,
                &track.config,
            )?),
        };
        let resampler = StereoResampler::new(track.info.sample_rate, output_rate);
        let mut dec = Self {
            source,
            info: track.info,
            index: track.index,
            decoder,
            resampler,
            output_rate,
            source_pos: 0,
            next_packet: 0,
            pending_stereo: Vec::with_capacity(8192 * 2),
            pending_read: 0,
            pkt_scratch: Vec::with_capacity(8192),
            resample_buf: Vec::with_capacity(8192 * 2),
            resample_read: 0,
            output_pos: 0,
        };
        // Position cleanly at playable sample 0 (skipping any encoder delay / priming).
        dec.seek_source_sample(0)?;
        Ok(dec)
    }

    #[inline]
    pub fn info(&self) -> &AudioStreamInfo {
        &self.info
    }

    #[inline]
    pub fn output_sample_rate(&self) -> u32 {
        self.output_rate
    }

    /// Total playable frames at `output_sample_rate()`.
    #[inline]
    pub fn total_output_frames(&self) -> u64 {
        if self.output_rate == self.info.sample_rate {
            self.info.total_samples
        } else {
            ((self.info.total_samples as u128 * self.output_rate as u128)
                / self.info.sample_rate.max(1) as u128) as u64
        }
    }

    /// Seek to an exact frame in `output_sample_rate()` coordinates.
    pub fn seek(&mut self, output_frame: u64) -> Result<()> {
        let target_src = if self.output_rate == self.info.sample_rate {
            output_frame
        } else {
            ((output_frame as u128 * self.info.sample_rate as u128)
                / self.output_rate.max(1) as u128) as u64
        };
        self.output_pos = output_frame;
        self.resampler.reset();
        self.resample_buf.clear();
        self.resample_read = 0;
        self.seek_source_sample(target_src)
    }

    /// Seek directly to an exact playable sample in source-rate coordinates.
    fn seek_source_sample(&mut self, target_sample: u64) -> Result<()> {
        self.pending_stereo.clear();
        self.pending_read = 0;

        let total = self.index.total_samples();
        let clamped = target_sample.min(total);
        self.source_pos = clamped;

        if matches!(self.index, PacketIndex::UniformPcm { .. }) {
            return Ok(());
        }

        let delay = self.index.encoder_delay() as u64;
        let raw_target = clamped.saturating_add(delay);
        let Some(pkt_idx) = self.index.find_packet(raw_target) else {
            self.next_packet = self.index.packet_count();
            return Ok(());
        };

        // Determine minimal codec preroll for `pkt_idx`.
        let (entry, preroll) = {
            let PacketIndex::Packets { entries, side_data, .. } = &self.index else {
                unreachable!()
            };
            let entry = entries[pkt_idx];
            let pkt_head = read_entry_bytes(&mut self.source, side_data, entry, &mut self.pkt_scratch, 16)?;
            let pr = self.decoder.as_ref().unwrap().preroll_packets(pkt_head);
            (entry, pr)
        };

        let start_pkt = pkt_idx.saturating_sub(preroll);
        let dec = self.decoder.as_mut().unwrap();
        dec.reset();

        // Warm up predecessor packets (for MP3, only the final preroll packet runs full IMDCT/synth!).
        for p in start_pkt..pkt_idx {
            let p_entry = match &self.index {
                PacketIndex::Packets { entries, .. } => entries[p],
                _ => unreachable!(),
            };
            let PacketIndex::Packets { side_data, .. } = &self.index else {
                unreachable!()
            };
            let bytes = read_entry_bytes(
                &mut self.source,
                side_data,
                p_entry,
                &mut self.pkt_scratch,
                p_entry.len as usize,
            )?;
            let remaining_preroll = pkt_idx - 1 - p;
            let _ = dec.warmup_packet(bytes, remaining_preroll);
        }

        // Decode target packet `pkt_idx` and trim leading samples up to `raw_target`.
        self.next_packet = pkt_idx;
        let skip = raw_target.saturating_sub(entry.sample_start) as usize;
        self.decode_next_packet_into_pending()?;
        let avail = self.pending_stereo.len() / 2;
        self.pending_read = skip.min(avail) * 2;
        Ok(())
    }

    /// Decode up to `out_frames` stereo frames into `out` (length `>= out_frames * 2`),
    /// returning the number of stereo frames actually written (0 at EOF).
    pub fn read_stereo_into(&mut self, out: &mut [f32]) -> Result<usize> {
        let requested_frames = out.len() / 2;
        if requested_frames == 0 {
            return Ok(0);
        }

        // Fast zero-overhead passthrough when output_rate == source_rate!
        if self.resampler.is_passthrough() {
            let frames = self.read_source_stereo_into(&mut out[..requested_frames * 2])?;
            self.output_pos += frames as u64;
            return Ok(frames);
        }

        // Resampling path: pull chunks of source stereo frames into `resampler` until we fill `out`.
        let mut written = 0usize;
        let mut tmp_src = [0.0f32; 2048 * 2];
        while written < requested_frames {
            let avail = (self.resample_buf.len() - self.resample_read) / 2;
            if avail > 0 {
                let take = avail.min(requested_frames - written);
                out[written * 2..(written + take) * 2].copy_from_slice(
                    &self.resample_buf[self.resample_read..self.resample_read + take * 2],
                );
                self.resample_read += take * 2;
                written += take;
                if self.resample_read >= self.resample_buf.len() {
                    self.resample_buf.clear();
                    self.resample_read = 0;
                }
                continue;
            }
            let got = self.read_source_stereo_into(&mut tmp_src)?;
            if got == 0 {
                self.resampler.flush(&mut self.resample_buf);
                let avail_end = (self.resample_buf.len() - self.resample_read) / 2;
                if avail_end == 0 {
                    break;
                }
                let take = avail_end.min(requested_frames - written);
                out[written * 2..(written + take) * 2].copy_from_slice(
                    &self.resample_buf[self.resample_read..self.resample_read + take * 2],
                );
                self.resample_read += take * 2;
                written += take;
                break;
            }
            self.resampler
                .process(&tmp_src[..got * 2], &mut self.resample_buf);
        }
        self.output_pos += written as u64;
        Ok(written)
    }

    /// Seek to `start_frame` and read `frames` stereo samples (interleaved `[L, R, ...]`) into `out`.
    pub fn decode_range_into(&mut self, start_frame: u64, out: &mut [f32]) -> Result<usize> {
        if self.output_pos != start_frame {
            self.seek(start_frame)?;
        }
        self.read_stereo_into(out)
    }

    fn read_source_stereo_into(&mut self, out: &mut [f32]) -> Result<usize> {
        let req = out.len() / 2;
        let total = self.index.total_samples();
        if self.source_pos >= total || req == 0 {
            return Ok(0);
        }
        let max_frames = (total - self.source_pos).min(req as u64) as usize;

        // Ultra-fast direct PCM path (0 intermediate allocations, 0 packet overhead!).
        if let PacketIndex::UniformPcm {
            data_offset,
            block_align,
            ..
        } = self.index
        {
            let CodecId::Pcm(fmt) = self.info.codec else {
                unreachable!()
            };
            let byte_off = data_offset + self.source_pos * u64::from(block_align);
            let byte_len = max_frames * block_align as usize;
            let raw = self.source.slice_at(byte_off, byte_len)?;
            let take = crate::codec::pcm::PcmDecoder::decode_to_stereo_slice(
                fmt,
                self.info.channels as usize,
                raw,
                &mut out[..max_frames * 2],
            );
            self.source_pos += take as u64;
            return Ok(take);
        }

        // Packetized codec path.
        let mut written = 0usize;
        while written < max_frames {
            let avail = (self.pending_stereo.len() - self.pending_read) / 2;
            if avail > 0 {
                let take = avail.min(max_frames - written);
                out[written * 2..(written + take) * 2].copy_from_slice(
                    &self.pending_stereo[self.pending_read..self.pending_read + take * 2],
                );
                self.pending_read += take * 2;
                written += take;
                self.source_pos += take as u64;
                continue;
            }
            // Fast zero-double-copy path: decode directly into `out` when enough room remains.
            let remaining = max_frames - written;
            let decoded_direct = self.decode_next_packet_direct(&mut out[written * 2..], remaining)?;
            match decoded_direct {
                DirectDecode::Eof => break,
                DirectDecode::Direct(frames) => {
                    written += frames;
                    self.source_pos += frames as u64;
                }
                DirectDecode::Buffered => {}
            }
        }
        Ok(written)
    }

    fn decode_next_packet_direct(&mut self, out: &mut [f32], max_frames: usize) -> Result<DirectDecode> {
        self.pending_stereo.clear();
        self.pending_read = 0;

        let PacketIndex::Packets { entries, side_data, .. } = &self.index else {
            return Ok(DirectDecode::Eof);
        };
        if self.next_packet >= entries.len() {
            return Ok(DirectDecode::Eof);
        }
        let entry = entries[self.next_packet];
        self.next_packet += 1;

        let bytes = read_entry_bytes(
            &mut self.source,
            side_data,
            entry,
            &mut self.pkt_scratch,
            entry.len as usize,
        )?;
        let dec = self.decoder.as_mut().unwrap();
        let frames = dec.decode_packet(bytes)?;
        if frames == 0 {
            return Ok(DirectDecode::Buffered);
        }
        let planes = dec.channels();
        let mut refs: [&[f32]; 8] = [&[]; 8];
        let n_ch = planes.len().min(8);
        for (i, p) in planes.iter().take(n_ch).enumerate() {
            refs[i] = &p[..frames];
        }
        if frames <= max_frames {
            downmix_planar_to_stereo_slice(&refs[..n_ch], frames, out);
            Ok(DirectDecode::Direct(frames))
        } else {
            downmix_planar_to_stereo(&refs[..n_ch], frames, &mut self.pending_stereo);
            Ok(DirectDecode::Buffered)
        }
    }

    fn decode_next_packet_into_pending(&mut self) -> Result<bool> {
        Ok(!matches!(
            self.decode_next_packet_direct(&mut [], 0)?,
            DirectDecode::Eof
        ))
    }
}

enum DirectDecode {
    Eof,
    Direct(usize),
    Buffered,
}

#[inline]
fn read_entry_bytes<'a>(
    source: &'a mut MediaSource,
    side_data: &'a [u8],
    entry: PacketEntry,
    scratch: &'a mut Vec<u8>,
    max_len: usize,
) -> Result<&'a [u8]> {
    let len = (entry.len as usize).min(max_len);
    if entry.is_side_data() {
        let start = entry.byte_offset() as usize;
        let end = start + len;
        if end > side_data.len() {
            return Err(Error::InvalidData("side_data packet out of bounds".into()));
        }
        Ok(&side_data[start..end])
    } else if let Some(mem) = source.as_slice() {
        let start = entry.offset as usize;
        let end = start + len;
        if end > mem.len() {
            return Err(Error::InvalidData("packet offset out of bounds".into()));
        }
        Ok(&mem[start..end])
    } else {
        scratch.resize(len, 0);
        source.read_exact_at(entry.offset, &mut scratch[..len])?;
        Ok(&scratch[..len])
    }
}
