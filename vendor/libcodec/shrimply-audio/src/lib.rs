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
use crate::resample::{
    RESAMPLE_LOOKBEHIND_FRAMES, StereoResampler, downmix_planar_to_stereo,
    downmix_planar_to_stereo_slice,
};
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
    /// Leading samples to skip in `next_packet` after a seek (deferred decode avoids double-copy!).
    pending_skip: usize,
    /// Reusable buffer for stereo resampler output.
    resample_buf: Vec<f32>,
    resample_read: usize,
    resampler_flushed: bool,
    /// Reusable source staging buffer when resampling (avoids 16 KB stack allocation on WASM).
    resample_src_tmp: Vec<f32>,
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
        if output_rate == 0 {
            return Err(Error::InvalidData("output_sample_rate must be > 0".into()));
        }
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
        let resample_src_tmp = if resampler.is_passthrough() {
            Vec::new()
        } else {
            vec![0.0f32; 2048 * 2]
        };
        let resample_buf = if resampler.is_passthrough() {
            Vec::new()
        } else {
            Vec::with_capacity(8192 * 2)
        };
        let mut dec = Self {
            source,
            info: track.info,
            index: track.index,
            decoder,
            resampler,
            output_rate,
            source_pos: 0,
            next_packet: 0,
            pending_stereo: Vec::new(),
            pending_read: 0,
            pending_skip: 0,
            resample_buf,
            resample_read: 0,
            resampler_flushed: false,
            resample_src_tmp,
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
        self.output_pos = output_frame;
        self.resample_buf.clear();
        self.resample_read = 0;
        self.resampler_flushed = false;

        if self.resampler.is_passthrough() {
            return self.seek_source_sample(output_frame);
        }

        // Exact fractional source position + real lookbehind priming for click-free resampled seeks.
        let src_rate = self.info.sample_rate as u128;
        let dst_rate = self.output_rate.max(1) as u128;
        let num = output_frame as u128 * src_rate;
        let src_floor = (num / dst_rate) as u64;
        let frac = (num % dst_rate) as f64 / dst_rate as f64;

        let lookbehind = src_floor.min(RESAMPLE_LOOKBEHIND_FRAMES as u64) as usize;
        let prime_start = src_floor - lookbehind as u64;
        self.seek_source_sample(prime_start)?;

        let mut prime_buf = [0.0f32; RESAMPLE_LOOKBEHIND_FRAMES * 2];
        let mut got = 0usize;
        while got < lookbehind {
            let n = self.read_source_stereo_into(&mut prime_buf[got * 2..lookbehind * 2])?;
            if n == 0 {
                break;
            }
            got += n;
        }
        self.resampler
            .prime_seek(&prime_buf[..got * 2], output_frame, frac);
        Ok(())
    }

    /// Seek directly to an exact playable sample in source-rate coordinates.
    fn seek_source_sample(&mut self, target_sample: u64) -> Result<()> {
        self.pending_stereo.clear();
        self.pending_read = 0;
        self.pending_skip = 0;

        let total = self.index.total_samples();
        let clamped = target_sample.min(total);
        self.source_pos = clamped;

        if matches!(self.index, PacketIndex::UniformPcm { .. }) {
            return Ok(());
        }
        if clamped >= total {
            self.next_packet = self.index.packet_count();
            return Ok(());
        }

        let delay = self.index.encoder_delay() as u64;
        let raw_target = clamped.saturating_add(delay);
        let Some(pkt_idx) = self.index.find_packet(raw_target) else {
            self.next_packet = self.index.packet_count();
            return Ok(());
        };

        let (entry, preroll) = {
            let PacketIndex::Packets {
                entries, side_data, ..
            } = &self.index
            else {
                unreachable!()
            };
            let entry = entries[pkt_idx];
            let pkt_head = read_entry_bytes(&mut self.source, side_data, entry, 16)?;
            let pr = self.decoder.as_ref().unwrap().preroll_packets(pkt_head);
            (entry, pr)
        };

        let start_pkt = pkt_idx.saturating_sub(preroll);
        let skip = raw_target.saturating_sub(entry.sample_start) as usize;
        let dec = self.decoder.as_mut().unwrap();
        dec.reset();

        if let PacketIndex::Packets {
            entries, side_data, ..
        } = &self.index
        {
            for (p, &p_entry) in entries.iter().enumerate().take(pkt_idx).skip(start_pkt) {
                let bytes =
                    read_entry_bytes(&mut self.source, side_data, p_entry, p_entry.len as usize)?;
                let _ = dec.warmup_packet(bytes, pkt_idx - 1 - p, skip);
            }
        }

        // Defer decoding `pkt_idx` until `read_source_stereo_into` so samples decode directly into caller's buffer.
        self.next_packet = pkt_idx;
        self.pending_skip = skip;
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

        // Resampling path: pull chunks of source stereo frames into `resampler`, writing directly to `out`.
        let mut written = 0usize;
        let mut tmp_src = std::mem::take(&mut self.resample_src_tmp);
        if tmp_src.len() < 4096 * 2 {
            tmp_src.resize(4096 * 2, 0.0);
        }
        let res = (|| -> Result<usize> {
            while written < requested_frames {
                let taken =
                    self.drain_resample_buf(&mut out[written * 2..], requested_frames - written);
                if taken > 0 {
                    written += taken;
                    continue;
                }
                // Pull only the source frames needed to cover the remaining output frames (+ filter lookahead).
                let rem_out = requested_frames - written;
                let need_src = (((rem_out as u128 * self.info.sample_rate as u128)
                    .div_ceil(self.output_rate.max(1) as u128))
                    as usize
                    + RESAMPLE_LOOKBEHIND_FRAMES
                    + 4)
                .clamp(32, 4096);
                let got = self.read_source_stereo_into(&mut tmp_src[..need_src * 2])?;
                if got == 0 {
                    if !self.resampler_flushed {
                        self.resampler.flush(&mut self.resample_buf);
                        self.resampler_flushed = true;
                    }
                    written += self
                        .drain_resample_buf(&mut out[written * 2..], requested_frames - written);
                    break;
                }
                self.resample_buf.clear();
                self.resample_read = 0;
                written += self.resampler.process_to_slice(
                    &tmp_src[..got * 2],
                    &mut out[written * 2..requested_frames * 2],
                    &mut self.resample_buf,
                );
            }
            Ok(written)
        })();
        self.resample_src_tmp = tmp_src;
        let written = res?;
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
            #[cfg(target_endian = "little")]
            if fmt == PcmFormat::F32Le && self.info.channels == 2 && block_align == 8 {
                let dst = &mut out[..max_frames * 2];
                // SAFETY: `dst` is a valid mutable slice of `max_frames * 2` `f32` values
                // (`byte_len = max_frames * 8` bytes), and any byte pattern is valid for `f32`
                // before `sanitize_f32_slice` normalizes non-finite values to `0.0`.
                let dst_bytes = unsafe {
                    std::slice::from_raw_parts_mut(dst.as_mut_ptr() as *mut u8, byte_len)
                };
                self.source.read_exact_at(byte_off, dst_bytes)?;
                crate::math::sanitize_f32_slice(dst);
                self.source_pos += max_frames as u64;
                return Ok(max_frames);
            }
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
            // Fast zero-double-copy path: decode directly into `out`, applying any deferred seek skip.
            let remaining = max_frames - written;
            let skip = std::mem::take(&mut self.pending_skip);
            let decoded_direct =
                self.decode_next_packet_direct(&mut out[written * 2..], remaining, skip)?;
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

    fn decode_next_packet_direct(
        &mut self,
        out: &mut [f32],
        max_frames: usize,
        skip_frames: usize,
    ) -> Result<DirectDecode> {
        self.pending_stereo.clear();
        self.pending_read = 0;

        let PacketIndex::Packets {
            entries, side_data, ..
        } = &self.index
        else {
            return Ok(DirectDecode::Eof);
        };
        if self.next_packet >= entries.len() {
            return Ok(DirectDecode::Eof);
        }
        let entry = entries[self.next_packet];
        self.next_packet += 1;

        let bytes = read_entry_bytes(&mut self.source, side_data, entry, entry.len as usize)?;
        let dec = self.decoder.as_mut().unwrap();
        let frames = if skip_frames > 0 {
            dec.decode_packet_skip(bytes, skip_frames)?
        } else {
            dec.decode_packet(bytes)?
        };
        let start = skip_frames.min(frames);
        let avail = frames - start;
        if avail == 0 {
            return Ok(DirectDecode::Buffered);
        }
        let planes = dec.channels();
        let mut refs: [&[f32]; 8] = [&[]; 8];
        let n_ch = planes.len().min(8);
        debug_assert!(max_frames > 0);
        let direct = avail.min(max_frames);
        for (i, p) in planes.iter().take(n_ch).enumerate() {
            refs[i] = &p[start..start + direct];
        }
        downmix_planar_to_stereo_slice(&refs[..n_ch], direct, out);
        let rem = avail - direct;
        if rem > 0 {
            let tail_start = start + direct;
            for (i, p) in planes.iter().take(n_ch).enumerate() {
                refs[i] = &p[tail_start..frames];
            }
            downmix_planar_to_stereo(&refs[..n_ch], rem, &mut self.pending_stereo);
        }
        Ok(DirectDecode::Direct(direct))
    }

    #[inline]
    fn drain_resample_buf(&mut self, out: &mut [f32], max_frames: usize) -> usize {
        let avail = (self.resample_buf.len() - self.resample_read) / 2;
        if avail == 0 {
            return 0;
        }
        let take = avail.min(max_frames);
        out[..take * 2]
            .copy_from_slice(&self.resample_buf[self.resample_read..self.resample_read + take * 2]);
        self.resample_read += take * 2;
        if self.resample_read >= self.resample_buf.len() {
            self.resample_buf.clear();
            self.resample_read = 0;
        }
        take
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
    } else {
        source.slice_at(entry.offset, len).map_err(Error::Io)
    }
}
