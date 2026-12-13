// SPDX-License-Identifier: LGPL-3.0-or-later

//! High-throughput PCM sample decoder (8/16/24/32-bit int & 32/64-bit float, LE & BE).

use crate::codec::PacketDecoder;
use crate::container::{PcmFormat, Result};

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

    /// Direct decode from raw PCM bytes into interleaved stereo `f32` (zero intermediate planar copy).
    pub fn decode_to_stereo_interleaved(
        format: PcmFormat,
        channels: usize,
        raw: &[u8],
        out: &mut Vec<f32>,
    ) -> usize {
        let bps = format.bytes_per_sample();
        let stride = bps * channels;
        if stride == 0 {
            return 0;
        }
        let frames = raw.len() / stride;
        let data = &raw[..frames * stride];
        out.reserve(frames * 2);

        // Ultra-fast specialized paths for the most common formats (16-bit LE stereo/mono & f32le stereo).
        if channels == 2 {
            match format {
                PcmFormat::I16Le => {
                    for chunk in data.chunks_exact(4) {
                        let l = i16::from_le_bytes([chunk[0], chunk[1]]) as f32 * INV_I16;
                        let r = i16::from_le_bytes([chunk[2], chunk[3]]) as f32 * INV_I16;
                        out.push(l);
                        out.push(r);
                    }
                    return frames;
                }
                PcmFormat::I16Be => {
                    for chunk in data.chunks_exact(4) {
                        let l = i16::from_be_bytes([chunk[0], chunk[1]]) as f32 * INV_I16;
                        let r = i16::from_be_bytes([chunk[2], chunk[3]]) as f32 * INV_I16;
                        out.push(l);
                        out.push(r);
                    }
                    return frames;
                }
                PcmFormat::F32Le => {
                    for chunk in data.chunks_exact(8) {
                        let l = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                        let r = f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
                        out.push(if l.is_finite() { l } else { 0.0 });
                        out.push(if r.is_finite() { r } else { 0.0 });
                    }
                    return frames;
                }
                PcmFormat::I24Le => {
                    for chunk in data.chunks_exact(6) {
                        let l = (i32::from_le_bytes([0, chunk[0], chunk[1], chunk[2]]) >> 8) as f32
                            * INV_I24;
                        let r = (i32::from_le_bytes([0, chunk[3], chunk[4], chunk[5]]) >> 8) as f32
                            * INV_I24;
                        out.push(l);
                        out.push(r);
                    }
                    return frames;
                }
                _ => {}
            }
        } else if channels == 1 {
            match format {
                PcmFormat::I16Le => {
                    for chunk in data.chunks_exact(2) {
                        let s = i16::from_le_bytes([chunk[0], chunk[1]]) as f32 * INV_I16;
                        out.push(s);
                        out.push(s);
                    }
                    return frames;
                }
                PcmFormat::F32Le => {
                    for chunk in data.chunks_exact(4) {
                        let s = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                        let s = if s.is_finite() { s } else { 0.0 };
                        out.push(s);
                        out.push(s);
                    }
                    return frames;
                }
                _ => {}
            }
        }

        // General path for all sample formats and channel counts.
        let mut frame_buf = [0.0f32; 16];
        let active_ch = channels.min(frame_buf.len());
        for frame in data.chunks_exact(stride) {
            for (ch, slot) in frame_buf[..active_ch].iter_mut().enumerate() {
                *slot = read_sample(format, &frame[ch * bps..(ch + 1) * bps]);
            }
            match active_ch {
                1 => {
                    out.push(frame_buf[0]);
                    out.push(frame_buf[0]);
                }
                2 => {
                    out.push(frame_buf[0]);
                    out.push(frame_buf[1]);
                }
                6 => {
                    let s2 = std::f32::consts::FRAC_1_SQRT_2;
                    let norm = 1.0 / (1.0 + 2.0 * s2);
                    let c = frame_buf[2] * s2;
                    out.push((frame_buf[0] + c + frame_buf[4] * s2) * norm);
                    out.push((frame_buf[1] + c + frame_buf[5] * s2) * norm);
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
                    out.push(l * scale);
                    out.push(r * scale);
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
        PcmFormat::F32Le => {
            let v = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            if v.is_finite() { v } else { 0.0 }
        }
        PcmFormat::F32Be => {
            let v = f32::from_be_bytes([b[0], b[1], b[2], b[3]]);
            if v.is_finite() { v } else { 0.0 }
        }
        PcmFormat::F64Le => {
            let v = f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as f32;
            if v.is_finite() { v } else { 0.0 }
        }
        PcmFormat::F64Be => {
            let v = f64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as f32;
            if v.is_finite() { v } else { 0.0 }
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
