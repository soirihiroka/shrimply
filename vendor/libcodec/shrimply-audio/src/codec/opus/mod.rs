// SPDX-License-Identifier: LGPL-3.0-or-later

//! Pure-Rust RFC 6716 Opus decoder (CELT + SILK + Hybrid, multistream, zero alloc per packet).

pub mod celt;
pub mod range;
pub mod silk;
pub mod tables;

use crate::codec::PacketDecoder;
use crate::codec::opus::celt::{CELT_MAX_FRAME_SIZE, CeltDecoder, CeltScratch};
use crate::codec::opus::range::RangeDecoder;
use crate::codec::opus::silk::SilkDecoder;
use crate::codec::opus::tables::{CELT_BAND_END, CELT_WINDOW2, OPUS_FRAME_DURATION};
use crate::container::{Error, Result};
use crate::math::{bessel_i0, dot_f32_16, dual_dot_f32_16_shared_x, fill_kaiser_sinc_row};

const SILK_FRAME_DURATION_MS: [usize; 16] = [
    10, 20, 40, 60, 10, 20, 40, 60, 10, 20, 40, 60, 10, 20, 10, 20,
];
const SILK_RESAMPLE_DELAY: [usize; 5] = [4, 8, 11, 11, 11];
const OPUS_MAX_FRAME_SIZE: usize = 1275;
const OPUS_MAX_FRAMES: usize = 48;

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpusMode {
    Silk,
    Hybrid,
    Celt,
}

#[derive(Clone, Copy)]
struct ParsedPacket {
    stereo: bool,
    config: usize,
    mode: OpusMode,
    bandwidth: usize,
    frame_duration: usize,
    frame_count: usize,
    frame_offset: [usize; OPUS_MAX_FRAMES],
    frame_size: [usize; OPUS_MAX_FRAMES],
    packet_size: usize,
}

fn xiph_lacing_16bit(buf: &[u8], pos: &mut usize) -> Option<usize> {
    let b0 = *buf.get(*pos)? as usize;
    *pos += 1;
    if b0 < 252 {
        return Some(b0);
    }
    let b1 = *buf.get(*pos)? as usize;
    *pos += 1;
    Some(b0 + 4 * b1)
}

fn xiph_lacing_full(buf: &[u8], pos: &mut usize) -> Option<usize> {
    let mut val = 0usize;
    loop {
        let b = *buf.get(*pos)? as usize;
        *pos += 1;
        val = val.checked_add(b)?;
        if b < 255 {
            return Some(val);
        }
        val -= 1;
    }
}

fn parse_opus_packet(buf: &[u8], self_delimiting: bool) -> Result<ParsedPacket> {
    if buf.is_empty() {
        return Err(Error::InvalidData("empty Opus packet".into()));
    }
    let toc = buf[0];
    let code = toc & 3;
    let stereo = ((toc >> 2) & 1) != 0;
    let config = ((toc >> 3) & 31) as usize;
    let mode = if config < 12 {
        OpusMode::Silk
    } else if config < 16 {
        OpusMode::Hybrid
    } else {
        OpusMode::Celt
    };
    let bandwidth = match config {
        0..=3 => 0,   // NB
        4..=7 => 1,   // MB
        8..=11 => 2,  // WB
        12..=13 => 3, // SWB
        14..=15 => 4, // FB
        16..=19 => 0, // NB
        20..=23 => 2, // WB
        24..=27 => 3, // SWB
        _ => 4,       // FB
    };
    let frame_duration = OPUS_FRAME_DURATION[config] as usize;

    let mut pos = 1usize;
    let mut end = buf.len();
    let mut frame_offset = [0usize; OPUS_MAX_FRAMES];
    let mut frame_size = [0usize; OPUS_MAX_FRAMES];
    let frame_count;

    match code {
        0 => {
            frame_count = 1;
            if self_delimiting {
                let len = xiph_lacing_16bit(buf, &mut pos)
                    .ok_or_else(|| Error::InvalidData("Opus code 0 len".into()))?;
                if pos + len > end {
                    return Err(Error::InvalidData("Opus code 0 overflow".into()));
                }
                end = pos + len;
            }
            let fbytes = end - pos;
            if fbytes > OPUS_MAX_FRAME_SIZE {
                return Err(Error::InvalidData("Opus frame too large".into()));
            }
            frame_offset[0] = pos;
            frame_size[0] = fbytes;
        }
        1 => {
            frame_count = 2;
            if self_delimiting {
                let len = xiph_lacing_16bit(buf, &mut pos)
                    .ok_or_else(|| Error::InvalidData("Opus code 1 len".into()))?;
                if pos + 2 * len > end {
                    return Err(Error::InvalidData("Opus code 1 overflow".into()));
                }
                end = pos + 2 * len;
            }
            let fbytes = end - pos;
            if (fbytes & 1) != 0 || (fbytes >> 1) > OPUS_MAX_FRAME_SIZE {
                return Err(Error::InvalidData("Opus code 1 odd size".into()));
            }
            frame_offset[0] = pos;
            frame_size[0] = fbytes >> 1;
            frame_offset[1] = pos + (fbytes >> 1);
            frame_size[1] = fbytes >> 1;
        }
        2 => {
            frame_count = 2;
            let len0 = xiph_lacing_16bit(buf, &mut pos)
                .ok_or_else(|| Error::InvalidData("Opus code 2 len0".into()))?;
            if self_delimiting {
                let len1 = xiph_lacing_16bit(buf, &mut pos)
                    .ok_or_else(|| Error::InvalidData("Opus code 2 len1".into()))?;
                if pos + len0 + len1 > end {
                    return Err(Error::InvalidData("Opus code 2 overflow".into()));
                }
                end = pos + len0 + len1;
            }
            if pos + len0 > end || end - pos - len0 > OPUS_MAX_FRAME_SIZE {
                return Err(Error::InvalidData("Opus code 2 size".into()));
            }
            frame_offset[0] = pos;
            frame_size[0] = len0;
            frame_offset[1] = pos + len0;
            frame_size[1] = end - pos - len0;
        }
        3 => {
            let hdr = *buf
                .get(pos)
                .ok_or_else(|| Error::InvalidData("Opus code 3".into()))?;
            pos += 1;
            frame_count = (hdr & 0x3F) as usize;
            let has_pad = ((hdr >> 6) & 1) != 0;
            let vbr = ((hdr >> 7) & 1) != 0;
            if frame_count == 0 || frame_count > OPUS_MAX_FRAMES {
                return Err(Error::InvalidData("Opus code 3 count".into()));
            }
            let padding = if has_pad {
                xiph_lacing_full(buf, &mut pos)
                    .ok_or_else(|| Error::InvalidData("Opus code 3 pad".into()))?
            } else {
                0
            };
            if vbr {
                let mut total = 0usize;
                for s in frame_size.iter_mut().take(frame_count - 1) {
                    let l = xiph_lacing_16bit(buf, &mut pos)
                        .ok_or_else(|| Error::InvalidData("Opus code 3 vbr".into()))?;
                    *s = l;
                    total += l;
                }
                if self_delimiting {
                    let last = xiph_lacing_16bit(buf, &mut pos)
                        .ok_or_else(|| Error::InvalidData("Opus code 3 sd".into()))?;
                    if pos + total + last + padding > end {
                        return Err(Error::InvalidData("Opus code 3 sd overflow".into()));
                    }
                    end = pos + total + last + padding;
                }
                let avail = end
                    .checked_sub(pos + padding)
                    .ok_or_else(|| Error::InvalidData("Opus code 3 pad overflow".into()))?;
                if total > avail {
                    return Err(Error::InvalidData("Opus code 3 vbr total".into()));
                }
                frame_offset[0] = pos;
                for i in 1..frame_count {
                    frame_offset[i] = frame_offset[i - 1] + frame_size[i - 1];
                }
                frame_size[frame_count - 1] = avail - total;
            } else {
                let fbytes = if self_delimiting {
                    let l = xiph_lacing_16bit(buf, &mut pos)
                        .ok_or_else(|| Error::InvalidData("Opus code 3 cbr sd".into()))?;
                    if pos + frame_count * l + padding > end {
                        return Err(Error::InvalidData("Opus code 3 cbr overflow".into()));
                    }
                    end = pos + frame_count * l + padding;
                    l
                } else {
                    let avail = end
                        .checked_sub(pos + padding)
                        .ok_or_else(|| Error::InvalidData("Opus code 3 cbr pad".into()))?;
                    if !avail.is_multiple_of(frame_count) {
                        return Err(Error::InvalidData("Opus code 3 cbr indiv".into()));
                    }
                    avail / frame_count
                };
                for i in 0..frame_count {
                    frame_offset[i] = pos + i * fbytes;
                    frame_size[i] = fbytes;
                }
            }
        }
        _ => unreachable!(),
    }

    if frame_count * frame_duration > 5760 {
        return Err(Error::InvalidData(
            "Opus packet duration exceeds 120ms".into(),
        ));
    }

    Ok(ParsedPacket {
        stereo,
        config,
        mode,
        bandwidth,
        frame_duration,
        frame_count,
        frame_offset,
        frame_size,
        packet_size: end,
    })
}

/// Fast integer-ratio polyphase FIR upsampler (`8/12/16 kHz -> 48 kHz`) for SILK & Hybrid frames.
struct SilkUpsampler {
    ratio: usize, // 6 (8k), 4 (12k), 3 (16k), 0 (uninitialized)
    taps: usize,
    buf_len: usize,
    coeffs: Vec<f32>, // [phase][tap]
    /// Contiguous history + input work buffer `[ch][hist_keep + max_superframe]`.
    hist: [Vec<f32>; 2],
}

impl SilkUpsampler {
    fn new() -> Self {
        Self {
            ratio: 0,
            taps: 16,
            buf_len: 16,
            coeffs: Vec::new(),
            hist: [vec![0.0; 32 + 960], vec![0.0; 32 + 960]],
        }
    }

    fn reset(&mut self) {
        self.ratio = 0;
        self.hist[0][..32].fill(0.0);
        self.hist[1][..32].fill(0.0);
    }

    fn init(&mut self, silk_rate: usize, bandwidth: usize) {
        let ratio = 48_000 / silk_rate;
        if self.ratio == ratio {
            return;
        }
        self.ratio = ratio;
        let delay = SILK_RESAMPLE_DELAY[bandwidth.min(4)];
        let taps = if delay < 8 { 8 } else { 16 };
        let half = taps / 2;
        self.taps = taps;
        self.buf_len = half + delay;
        self.coeffs.resize(ratio * taps, 0.0);
        let beta = 9.0;
        let denom = bessel_i0(beta);
        for p in 0..ratio {
            let frac = p as f64 / ratio as f64;
            let row = &mut self.coeffs[p * taps..(p + 1) * taps];
            fill_kaiser_sinc_row(row, frac, 1.0, beta, denom);
        }
        self.hist[0][..self.buf_len].fill(0.0);
        self.hist[1][..self.buf_len].fill(0.0);
    }

    fn process(&mut self, in_ch: &[&[f32]], out_ch: &mut [&mut [f32]], in_samples: usize) -> usize {
        let ratio = self.ratio;
        let taps = self.taps;
        let hist_keep = self.buf_len - 1;
        let mut out_pos = 0usize;

        for ch in 0..in_ch.len() {
            let h = &mut self.hist[ch];
            if h.len() < hist_keep + in_samples {
                h.resize(hist_keep + in_samples, 0.0);
            }
            h[hist_keep..hist_keep + in_samples].copy_from_slice(&in_ch[ch][..in_samples]);
            let dst = &mut out_ch[ch];
            let max_in = in_samples.min(dst.len() / ratio);

            if taps == 16 && ratio == 3 {
                // Fast path for 16 kHz WB SILK/Hybrid (3x upsampling):
                // phase 0 has exact sinc(integer) = delta[7], saving 1/3 of all FIR work!
                let r1: &[f32; 16] = self.coeffs[16..32].try_into().unwrap();
                let r2: &[f32; 16] = self.coeffs[32..48].try_into().unwrap();
                for (i, triple) in dst[..max_in * 3]
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .enumerate()
                {
                    let win: &[f32; 16] = h[i..i + 16].try_into().unwrap();
                    let (s1, s2) = dual_dot_f32_16_shared_x(win, r1, r2);
                    triple[0] = win[7];
                    triple[1] = s1;
                    triple[2] = s2;
                }
                out_pos = max_in * 3;
            } else if taps == 16 {
                let mut o = 0usize;
                for i in 0..max_in {
                    let win: &[f32; 16] = h[i..i + 16].try_into().unwrap();
                    dst[o] = win[7];
                    o += 1;
                    for p in 1..ratio {
                        let row: &[f32; 16] = self.coeffs[p * 16..(p + 1) * 16].try_into().unwrap();
                        dst[o] = dot_f32_16(win, row);
                        o += 1;
                    }
                }
                out_pos = o;
            } else {
                let mut o = 0usize;
                let center = taps / 2 - 1;
                for i in 0..max_in {
                    let win = &h[i..i + taps];
                    dst[o] = win[center];
                    o += 1;
                    for p in 1..ratio {
                        let row = &self.coeffs[p * taps..(p + 1) * taps];
                        let mut sum = 0.0f32;
                        for (hv, rv) in win.iter().zip(row.iter()) {
                            sum += hv * rv;
                        }
                        dst[o] = sum;
                        o += 1;
                    }
                }
                out_pos = o;
            }
            h.copy_within(in_samples..in_samples + hist_keep, 0);
        }
        out_pos
    }
}

struct OpusStream {
    output_channels: usize,
    silk: SilkDecoder,
    celt: CeltDecoder,
    upsampler: SilkUpsampler,
    silk_rate: usize,
    // Reusable buffers
    silk_buf: [[f32; 960]; 2],
    celt_buf: [[f32; CELT_MAX_FRAME_SIZE]; 2],
    red_buf: [[f32; 240]; 2],
    celt_scratch: CeltScratch,
}

impl OpusStream {
    fn new(output_channels: usize) -> Self {
        Self {
            output_channels,
            silk: SilkDecoder::new(output_channels),
            celt: CeltDecoder::new(output_channels),
            upsampler: SilkUpsampler::new(),
            silk_rate: 0,
            silk_buf: [[0.0; 960]; 2],
            celt_buf: [[0.0; CELT_MAX_FRAME_SIZE]; 2],
            red_buf: [[0.0; 240]; 2],
            celt_scratch: CeltScratch::new(),
        }
    }

    fn reset(&mut self) {
        self.silk.flush();
        self.celt.flush();
        self.upsampler.reset();
        self.silk_rate = 0;
    }

    fn decode_subpacket(
        &mut self,
        data: &[u8],
        pkt: &ParsedPacket,
        out_planes: &mut [Vec<f32>],
    ) -> Result<usize> {
        let mut out_pos = 0usize;
        let coded_ch = if pkt.stereo { 2 } else { 1 };
        let new_silk_rate = if pkt.config < 4 {
            8_000
        } else if pkt.config < 8 {
            12_000
        } else {
            16_000
        };

        if pkt.mode == OpusMode::Celt || self.silk_rate != new_silk_rate {
            self.upsampler.reset();
        }

        for f_idx in 0..pkt.frame_count {
            let f_start = pkt.frame_offset[f_idx];
            let f_len = pkt.frame_size[f_idx];
            let frame_slice = &data[f_start..f_start + f_len];
            let dur = pkt.frame_duration;
            let mut eff_len = f_len;

            let mut rc = RangeDecoder::new(frame_slice);
            let mut redundancy = false;
            let mut red_pos = 0u32;
            let mut red_size = 0usize;

            if pkt.mode == OpusMode::Silk || pkt.mode == OpusMode::Hybrid {
                self.silk_rate = new_silk_rate;
                self.upsampler.init(new_silk_rate, pkt.bandwidth);
                let (sb0, sb1) = self.silk_buf.split_at_mut(1);
                let silk_samples = self.silk.decode_superframe(
                    &mut rc,
                    &mut sb0[0],
                    (self.output_channels == 2).then_some(&mut sb1[0][..]),
                    pkt.bandwidth.min(2),
                    coded_ch,
                    SILK_FRAME_DURATION_MS[pkt.config],
                )?;

                let (o0, o1) = out_planes.split_at_mut(1);
                if self.output_channels == 2 {
                    let in_refs: [&[f32]; 2] = [&self.silk_buf[0][..], &self.silk_buf[1][..]];
                    let mut out_refs: [&mut [f32]; 2] = [
                        &mut o0[0][out_pos..out_pos + dur],
                        &mut o1[0][out_pos..out_pos + dur],
                    ];
                    self.upsampler
                        .process(&in_refs, &mut out_refs, silk_samples);
                } else {
                    let in_refs: [&[f32]; 1] = [&self.silk_buf[0][..]];
                    let mut out_refs: [&mut [f32]; 1] = [&mut o0[0][out_pos..out_pos + dur]];
                    self.upsampler
                        .process(&in_refs, &mut out_refs, silk_samples);
                }
            } else {
                self.silk.flush();
            }

            let consumed = rc.tell() as usize;
            if pkt.mode == OpusMode::Hybrid && consumed + 37 <= eff_len * 8 {
                redundancy = rc.dec_log(12) != 0;
            } else if pkt.mode == OpusMode::Silk && consumed + 17 <= eff_len * 8 {
                redundancy = true;
            }

            if redundancy {
                red_pos = rc.dec_log(1);
                red_size = if pkt.mode == OpusMode::Hybrid {
                    rc.dec_uint(256) as usize + 2
                } else {
                    eff_len.saturating_sub(consumed.div_ceil(8))
                };
                if red_size > eff_len {
                    return Err(Error::InvalidData("invalid Opus redundancy size".into()));
                }
                eff_len -= red_size;
                if red_pos != 0 {
                    let mut rrc = RangeDecoder::new(&frame_slice[eff_len..eff_len + red_size]);
                    rrc.init_raw_end(red_size, red_size);
                    let (rb0, rb1) = self.red_buf.split_at_mut(1);
                    self.celt.decode_frame(
                        &mut rrc,
                        &mut rb0[0],
                        (self.output_channels == 2).then_some(&mut rb1[0][..]),
                        coded_ch,
                        240,
                        0,
                        CELT_BAND_END[pkt.bandwidth] as usize,
                        red_size,
                        &mut self.celt_scratch,
                    )?;
                    self.celt.flush();
                }
            }

            if pkt.mode == OpusMode::Celt || pkt.mode == OpusMode::Hybrid {
                rc.init_raw_end(eff_len, eff_len);
                let start_band = if pkt.mode == OpusMode::Hybrid { 17 } else { 0 };
                let end_band = CELT_BAND_END[pkt.bandwidth] as usize;
                if pkt.mode == OpusMode::Celt {
                    let (o0, o1) = out_planes.split_at_mut(1);
                    self.celt.decode_frame(
                        &mut rc,
                        &mut o0[0][out_pos..out_pos + dur],
                        (self.output_channels == 2).then(|| &mut o1[0][out_pos..out_pos + dur]),
                        coded_ch,
                        dur,
                        start_band,
                        end_band,
                        eff_len,
                        &mut self.celt_scratch,
                    )?;
                } else {
                    let (cb0, cb1) = self.celt_buf.split_at_mut(1);
                    self.celt.decode_frame(
                        &mut rc,
                        &mut cb0[0][..dur],
                        (self.output_channels == 2).then_some(&mut cb1[0][..dur]),
                        coded_ch,
                        dur,
                        start_band,
                        end_band,
                        eff_len,
                        &mut self.celt_scratch,
                    )?;
                    for (plane, cb) in out_planes
                        .iter_mut()
                        .zip(self.celt_buf.iter())
                        .take(self.output_channels)
                    {
                        let dst = &mut plane[out_pos..out_pos + dur];
                        for i in 0..dur {
                            dst[i] += cb[i];
                        }
                    }
                }
            } else {
                self.celt.flush();
            }

            if redundancy {
                if red_pos == 0 {
                    self.celt.flush();
                    let mut rrc = RangeDecoder::new(&frame_slice[eff_len..eff_len + red_size]);
                    rrc.init_raw_end(red_size, red_size);
                    let (rb0, rb1) = self.red_buf.split_at_mut(1);
                    self.celt.decode_frame(
                        &mut rrc,
                        &mut rb0[0],
                        (self.output_channels == 2).then_some(&mut rb1[0][..]),
                        coded_ch,
                        240,
                        0,
                        CELT_BAND_END[pkt.bandwidth] as usize,
                        red_size,
                        &mut self.celt_scratch,
                    )?;
                    for (plane, rb) in out_planes
                        .iter_mut()
                        .zip(self.red_buf.iter())
                        .take(self.output_channels)
                    {
                        let base = out_pos + dur.saturating_sub(120);
                        for i in 0..120.min(dur) {
                            let w = CELT_WINDOW2[i];
                            plane[base + i] = rb[120 + i] * w + plane[base + i] * (1.0 - w);
                        }
                    }
                } else {
                    for (plane, rb) in out_planes
                        .iter_mut()
                        .zip(self.red_buf.iter())
                        .take(self.output_channels)
                    {
                        let n120 = 120.min(dur);
                        plane[out_pos..out_pos + n120].copy_from_slice(&rb[..n120]);
                        if dur >= 240 {
                            for i in 0..120 {
                                let w = CELT_WINDOW2[i];
                                plane[out_pos + 120 + i] =
                                    plane[out_pos + 120 + i] * w + rb[120 + i] * (1.0 - w);
                            }
                        }
                    }
                }
            }

            out_pos += dur;
        }
        Ok(out_pos)
    }
}

pub struct OpusDecoder {
    channels: usize,
    gain: f32,
    coupled_count: usize,
    channel_mapping: Vec<u8>,
    direct_single_stream: bool,
    streams: Vec<OpusStream>,
    stream_scratch: Vec<Vec<Vec<f32>>>,
    planes: Vec<Vec<f32>>,
}

impl OpusDecoder {
    pub fn new(
        channels: u8,
        output_gain_db_q8: i16,
        stream_count: u8,
        coupled_count: u8,
        channel_mapping: &[u8],
    ) -> Result<Self> {
        let ch = channels as usize;
        let sc = stream_count.max(1) as usize;
        let cc = coupled_count as usize;
        if ch == 0 || cc > sc {
            return Err(Error::InvalidData(
                "invalid Opus multistream configuration".into(),
            ));
        }
        let max_mapped = sc + cc;
        for &idx in channel_mapping.iter().take(ch) {
            if idx != 255 && (idx as usize) >= max_mapped {
                return Err(Error::InvalidData(
                    "Opus channel mapping index out of range".into(),
                ));
            }
        }
        let gain = 10.0f64.powf(output_gain_db_q8 as f64 / (256.0 * 20.0)) as f32;
        let direct_single_stream = sc == 1
            && ((ch == 1 && cc == 0 && channel_mapping.first() == Some(&0))
                || (ch == 2 && cc == 1 && channel_mapping.get(..2) == Some(&[0, 1])));
        let streams: Vec<OpusStream> = (0..sc)
            .map(|i| OpusStream::new(if i < cc { 2 } else { 1 }))
            .collect();
        let stream_scratch = if direct_single_stream {
            Vec::new()
        } else {
            streams
                .iter()
                .map(|s| (0..s.output_channels).map(|_| vec![0.0f32; 5760]).collect())
                .collect()
        };
        let planes = (0..ch).map(|_| vec![0.0f32; 5760]).collect();

        Ok(Self {
            channels: ch,
            gain,
            coupled_count: cc,
            channel_mapping: channel_mapping.to_vec(),
            direct_single_stream,
            streams,
            stream_scratch,
            planes,
        })
    }
}

impl PacketDecoder for OpusDecoder {
    fn decode_packet(&mut self, packet: &[u8]) -> Result<usize> {
        let apply_gain = (self.gain - 1.0).abs() > 1e-6;
        if self.direct_single_stream {
            let parsed = parse_opus_packet(packet, false)?;
            let total_samples =
                self.streams[0].decode_subpacket(packet, &parsed, &mut self.planes)?;
            if apply_gain {
                let g = self.gain;
                for plane in &mut self.planes {
                    for s in &mut plane[..total_samples] {
                        *s *= g;
                    }
                }
            }
            return Ok(total_samples);
        }

        let mut cursor = 0usize;
        let mut total_samples = 0usize;
        let sc = self.streams.len();

        for (s_idx, (stream, scratch)) in self
            .streams
            .iter_mut()
            .zip(self.stream_scratch.iter_mut())
            .enumerate()
        {
            let self_delim = s_idx + 1 < sc;
            let slice = packet
                .get(cursor..)
                .ok_or_else(|| Error::InvalidData("truncated Opus multistream packet".into()))?;
            let parsed = parse_opus_packet(slice, self_delim)?;
            let decoded = stream.decode_subpacket(slice, &parsed, scratch)?;
            if s_idx == 0 {
                total_samples = decoded;
            }
            cursor += parsed.packet_size;
        }

        // Map decoded stream channels to output channels and apply OpusHead output gain.
        for out_ch in 0..self.channels {
            let map_idx = self.channel_mapping.get(out_ch).copied().unwrap_or(255);
            let dst = &mut self.planes[out_ch][..total_samples];
            if map_idx == 255 {
                dst.fill(0.0);
                continue;
            }
            let (s_idx, sub_ch) = if (map_idx as usize) < 2 * self.coupled_count {
                ((map_idx as usize) / 2, (map_idx as usize) & 1)
            } else {
                (map_idx as usize - self.coupled_count, 0)
            };
            let src = &self.stream_scratch[s_idx][sub_ch][..total_samples];
            if apply_gain {
                let g = self.gain;
                for i in 0..total_samples {
                    dst[i] = src[i] * g;
                }
            } else {
                dst.copy_from_slice(src);
            }
        }
        // Remap RFC 7845 Channel Mapping Family 1 (Vorbis order) to SMPTE/WAVE order in-place.
        if total_samples > 0 {
            if self.channels == 3 {
                // Vorbis: FL, FC, FR -> FL, FR, FC
                self.planes.swap(1, 2);
            } else if self.channels == 6 {
                // Vorbis: FL, FC, FR, BL, BR, LFE -> FL, FR, FC, LFE, BL, BR
                self.planes.swap(1, 2);
                self.planes.swap(3, 5);
                self.planes.swap(4, 5);
            }
        }
        Ok(total_samples)
    }

    fn channels(&self) -> &[Vec<f32>] {
        &self.planes
    }

    fn reset(&mut self) {
        for s in &mut self.streams {
            s.reset();
        }
    }

    fn preroll_packets(&self, packet_bytes: &[u8]) -> usize {
        // CELT-only (config >= 16): 5 packets (100ms) for >30 dB seek convergence;
        // SILK / Hybrid (config < 16): 4 packets (80ms per RFC 7845 Section 4.6).
        let config = packet_bytes.first().map_or(0, |&toc| (toc >> 3) & 31);
        if config >= 16 { 5 } else { 4 }
    }
}
