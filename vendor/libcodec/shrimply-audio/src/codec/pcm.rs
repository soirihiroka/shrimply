// SPDX-License-Identifier: LGPL-3.0-or-later

//! High-throughput PCM sample decoder (8/16/24/32-bit int & 32/64-bit float, LE & BE).

use crate::codec::PacketDecoder;
use crate::container::{PcmFormat, Result};
use crate::math::{pcm_i16le_to_f32, sanitize_sample};

const INV_I8: f32 = 1.0 / 128.0;
const INV_I16: f32 = 1.0 / 32768.0;
const INV_I24: f32 = 1.0 / 8_388_608.0;
const INV_I32: f32 = 1.0 / 2_147_483_648.0;

pub struct PcmDecoder {
    format: PcmFormat,
    channels: usize,
    planes: Vec<Vec<f32>>,
}

impl PcmDecoder {
    pub fn new(format: PcmFormat, channels: usize) -> Self {
        let ch = channels.max(1);
        Self {
            format,
            channels: ch,
            planes: (0..ch).map(|_| Vec::with_capacity(4096)).collect(),
        }
    }

    /// Direct decode from raw PCM bytes into caller's interleaved stereo `f32` slice (zero double-copy!).
    pub fn decode_to_stereo_slice(
        format: PcmFormat,
        channels: usize,
        raw: &[u8],
        out: &mut [f32],
    ) -> usize {
        let bps = format.bytes_per_sample();
        let stride = bps * channels;
        if stride == 0 {
            return 0;
        }
        let frames = (raw.len() / stride).min(out.len() / 2);
        let data = &raw[..frames * stride];
        let dst = &mut out[..frames * 2];

        if channels == 2 {
            match format {
                PcmFormat::I16Le => {
                    pcm_i16le_to_f32(data, dst);
                    return frames;
                }
                PcmFormat::I16Be => {
                    for (chunk, pair) in data
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<2>().0.iter_mut())
                    {
                        pair[0] = i16::from_be_bytes([chunk[0], chunk[1]]) as f32 * INV_I16;
                        pair[1] = i16::from_be_bytes([chunk[2], chunk[3]]) as f32 * INV_I16;
                    }
                    return frames;
                }
                PcmFormat::F32Le => {
                    for (chunk, slot) in data.as_chunks::<4>().0.iter().zip(dst.iter_mut()) {
                        *slot = sanitize_sample(f32::from_le_bytes(*chunk));
                    }
                    return frames;
                }
                PcmFormat::F32Be => {
                    for (chunk, slot) in data.as_chunks::<4>().0.iter().zip(dst.iter_mut()) {
                        *slot = sanitize_sample(f32::from_be_bytes(*chunk));
                    }
                    return frames;
                }
                PcmFormat::I24Le => {
                    for (chunk, pair) in data
                        .as_chunks::<6>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<2>().0.iter_mut())
                    {
                        pair[0] = (i32::from_le_bytes([0, chunk[0], chunk[1], chunk[2]]) >> 8)
                            as f32
                            * INV_I24;
                        pair[1] = (i32::from_le_bytes([0, chunk[3], chunk[4], chunk[5]]) >> 8)
                            as f32
                            * INV_I24;
                    }
                    return frames;
                }
                PcmFormat::I24Be => {
                    for (chunk, pair) in data
                        .as_chunks::<6>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<2>().0.iter_mut())
                    {
                        pair[0] = (i32::from_be_bytes([chunk[0], chunk[1], chunk[2], 0]) >> 8)
                            as f32
                            * INV_I24;
                        pair[1] = (i32::from_be_bytes([chunk[3], chunk[4], chunk[5], 0]) >> 8)
                            as f32
                            * INV_I24;
                    }
                    return frames;
                }
                PcmFormat::I32Le => {
                    for (chunk, slot) in data.as_chunks::<4>().0.iter().zip(dst.iter_mut()) {
                        *slot = i32::from_le_bytes(*chunk) as f32 * INV_I32;
                    }
                    return frames;
                }
                _ => {}
            }
        } else if channels == 1 {
            match format {
                PcmFormat::I16Le => {
                    for (chunk, pair) in data
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<2>().0.iter_mut())
                    {
                        let s = i16::from_le_bytes(*chunk) as f32 * INV_I16;
                        pair[0] = s;
                        pair[1] = s;
                    }
                    return frames;
                }
                PcmFormat::F32Le => {
                    for (chunk, pair) in data
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<2>().0.iter_mut())
                    {
                        let s = sanitize_sample(f32::from_le_bytes(*chunk));
                        pair[0] = s;
                        pair[1] = s;
                    }
                    return frames;
                }
                PcmFormat::I24Be => {
                    for (chunk, pair) in data
                        .as_chunks::<3>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<2>().0.iter_mut())
                    {
                        let s = (i32::from_be_bytes([chunk[0], chunk[1], chunk[2], 0]) >> 8) as f32
                            * INV_I24;
                        pair[0] = s;
                        pair[1] = s;
                    }
                    return frames;
                }
                _ => {}
            }
        }

        // General path for all sample formats and channel counts.
        let mut frame_buf = [0.0f32; 16];
        let active_ch = channels.min(frame_buf.len());
        for (frame, pair) in data
            .chunks_exact(stride)
            .zip(dst.as_chunks_mut::<2>().0.iter_mut())
        {
            for (ch, slot) in frame_buf[..active_ch].iter_mut().enumerate() {
                *slot = read_sample(format, &frame[ch * bps..(ch + 1) * bps]);
            }
            match active_ch {
                1 => {
                    pair[0] = frame_buf[0];
                    pair[1] = frame_buf[0];
                }
                2 => {
                    pair[0] = frame_buf[0];
                    pair[1] = frame_buf[1];
                }
                6 => {
                    let s2 = std::f32::consts::FRAC_1_SQRT_2;
                    let norm = 1.0 / (1.0 + 2.0 * s2);
                    let c = frame_buf[2] * s2;
                    pair[0] = (frame_buf[0] + c + frame_buf[4] * s2) * norm;
                    pair[1] = (frame_buf[1] + c + frame_buf[5] * s2) * norm;
                }
                n => {
                    let scale = 1.0 / (n as f32).sqrt();
                    let (mut l, mut r) = (0.0f32, 0.0f32);
                    for (ch, &s) in frame_buf[..n].iter().enumerate() {
                        if ch % 2 == 0 {
                            l += s;
                        } else {
                            r += s;
                        }
                    }
                    pair[0] = l * scale;
                    pair[1] = r * scale;
                }
            }
        }
        frames
    }
}

#[inline(always)]
fn read_sample(format: PcmFormat, b: &[u8]) -> f32 {
    match format {
        PcmFormat::U8 => (b[0] as f32 - 128.0) * INV_I8,
        PcmFormat::I8 => (b[0] as i8 as f32) * INV_I8,
        PcmFormat::I16Le => i16::from_le_bytes([b[0], b[1]]) as f32 * INV_I16,
        PcmFormat::I16Be => i16::from_be_bytes([b[0], b[1]]) as f32 * INV_I16,
        PcmFormat::I24Le => (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 * INV_I24,
        PcmFormat::I24Be => (i32::from_be_bytes([b[0], b[1], b[2], 0]) >> 8) as f32 * INV_I24,
        PcmFormat::I32Le => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32 * INV_I32,
        PcmFormat::I32Be => i32::from_be_bytes([b[0], b[1], b[2], b[3]]) as f32 * INV_I32,
        PcmFormat::F32Le => sanitize_sample(f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        PcmFormat::F32Be => sanitize_sample(f32::from_be_bytes([b[0], b[1], b[2], b[3]])),
        PcmFormat::F64Le => {
            sanitize_sample(
                f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as f32,
            )
        }
        PcmFormat::F64Be => {
            sanitize_sample(
                f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as f32,
            )
        }
    }
}

impl PacketDecoder for PcmDecoder {
    fn decode_packet(&mut self, packet: &[u8]) -> Result<usize> {
        let bps = self.format.bytes_per_sample();
        let stride = bps * self.channels;
        if stride == 0 {
            return Ok(0);
        }
        let frames = packet.len() / stride;
        for plane in &mut self.planes {
            plane.resize(frames, 0.0);
        }
        for (i, frame) in packet[..frames * stride].chunks_exact(stride).enumerate() {
            for ch in 0..self.channels {
                self.planes[ch][i] = read_sample(self.format, &frame[ch * bps..(ch + 1) * bps]);
            }
        }
        Ok(frames)
    }

    fn channels(&self) -> &[Vec<f32>] {
        &self.planes
    }

    fn reset(&mut self) {}
}
