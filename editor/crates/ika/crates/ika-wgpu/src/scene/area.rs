//! Bin directed outline edges in device space. Each four-row strip carries
//! the signed winding to the next tile so long lines need only local edges.
use super::{FrameData, Geometry, Region, Vertex, gpu};
use crate::canvas::PreparedFill;
use panko::{Affine2, Vec2};
use std::ops::Range;

const WIDTH: usize = 8;
const ROWS: usize = 4;
const MAX_EDGES: usize = 32 * 1024 * 1024 / size_of::<[f32; 4]>();
const HAS_EDGE: u32 = 1;
const HAS_DELTA: u32 = 2;

#[derive(Default)]
pub(super) struct AreaScratch {
    edges: Vec<[f32; 4]>,
    entries: Vec<(u64, u32)>,
}

impl AreaScratch {
    pub(super) fn clear(&mut self) {
        self.edges.clear();
        self.entries.clear();
    }
}

#[inline]
fn bin_key(row: usize, col: usize) -> u64 {
    ((row as u64) << 32) | (u32::MAX as u64 - col as u64)
}

#[inline]
fn unpack_key(key: u64) -> (usize, usize) {
    ((key >> 32) as usize, (u32::MAX - key as u32) as usize)
}

struct QuadEmitter {
    draw: u32,
    rows: usize,
    origin: Vec2,
    viewport: Vec2,
    inverse: Affine2,
}

impl QuadEmitter {
    fn emit(
        &self,
        frame: &mut FrameData,
        row: usize,
        span: Range<usize>,
        base: usize,
        edge_count: usize,
    ) -> Result<(), String> {
        let uv = [base as f32, edge_count as f32];
        let offset = Vec2::new(span.start as f32, (row * self.rows) as f32);
        let extent = Vec2::new(span.len() as f32, self.rows as f32);
        let vertices = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y].map(|corner| {
            let point = offset + corner * extent;
            let pos = point / self.viewport;
            Vertex {
                position: [pos.x * 2. - 1., 1. - pos.y * 2., 0.],
                local: self
                    .inverse
                    .transform_point2(point + self.origin)
                    .to_array(),
                uv,
                draw: self.draw,
                normal: [0; 4],
            }
        });
        frame.mesh(vertices, &gpu::QUAD_INDICES)?;
        Ok(())
    }

    fn emit_solid(
        &self,
        frame: &mut FrameData,
        row: usize,
        span: Range<usize>,
        winding: [f32; ROWS],
    ) -> Result<(), String> {
        if frame.edges.len() + 1 > MAX_EDGES {
            return Err("Ika outline exceeds frame edge budget".into());
        }
        let base = frame.edges.len();
        frame.edges.push(winding);
        self.emit(frame, row, span, base, 0)
    }
}

impl FrameData {
    pub(super) fn area_fill(
        &mut self,
        shape: &Geometry,
        fill: &PreparedFill,
        region: Region,
    ) -> Result<Range<u32>, String> {
        let mut scratch = std::mem::take(&mut self.area);
        let result = self.area_fill_with(shape, fill, region, &mut scratch);
        scratch.clear();
        self.area = scratch;
        result
    }

    fn area_fill_with(
        &mut self,
        shape: &Geometry,
        fill: &PreparedFill,
        region: Region,
        scratch: &mut AreaScratch,
    ) -> Result<Range<u32>, String> {
        let start = self.indices.len() as u32;
        let inverse = shape.transform.inverse();
        if !inverse.is_finite() {
            return Ok(start..start);
        }
        let subpixel = fill.subpixel;
        let vertical = subpixel.is_some_and(|s| s.axis.y != 0.);
        let rows = if vertical { 1 } else { ROWS };
        let pad_x = subpixel.map_or(0., |s| s.axis.x.abs() / 3.);
        let pad_y = subpixel.map_or(0., |s| s.axis.y.abs() / 3.);
        let origin = gpu::u32_vec2(region.origin);
        let size = gpu::u32_vec2(region.size);
        let mut remaining = MAX_EDGES - self.edges.len();
        for &[ax, ay, bx, by] in fill.edges.iter() {
            let a = shape.transform.transform_point2(Vec2::new(ax, ay)) - origin;
            let b = shape.transform.transform_point2(Vec2::new(bx, by)) - origin;
            if a.y == b.y
                || a.x.max(b.x) + pad_x <= 0.
                || a.y.max(b.y) + pad_y <= 0.
                || a.y.min(b.y) - pad_y >= size.y
            {
                continue;
            }
            let first = (a.y.min(b.y) - pad_y).max(0.) as usize / rows;
            let end = ((a.y.max(b.y) + pad_y).min(size.y).ceil() as usize).div_ceil(rows);
            if first >= end {
                continue;
            }
            let edge_idx = scratch.edges.len() as u32;
            scratch.edges.push([a.x, a.y, b.x, b.y]);
            let packed_base = edge_idx << 2;
            for row in first..end {
                let top = (row * rows) as f32;
                let x_at = |y: f32| a.x + ((y - a.y) / (b.y - a.y)).clamp(0., 1.) * (b.x - a.x);
                let x0 = x_at(top - pad_y);
                let x1 = x_at(top + rows as f32 + pad_y);
                let left = (x0.min(x1) - pad_x).clamp(0., size.x) as usize / WIDTH;
                let right =
                    ((x0.max(x1) + pad_x).clamp(0., size.x).ceil() as usize).div_ceil(WIDTH);
                remaining = remaining
                    .checked_sub(right.saturating_sub(left) + 1)
                    .ok_or("Ika outline exceeds frame edge budget")?;
                if left < right {
                    scratch
                        .entries
                        .push((bin_key(row, left), packed_base | HAS_EDGE | HAS_DELTA));
                    for x in (left + 1)..right {
                        scratch
                            .entries
                            .push((bin_key(row, x), packed_base | HAS_EDGE));
                    }
                } else {
                    scratch
                        .entries
                        .push((bin_key(row, left), packed_base | HAS_DELTA));
                }
            }
        }
        if scratch.entries.is_empty() {
            return Ok(start..start);
        }
        scratch.entries.sort_unstable();
        let mode = match (subpixel.is_some(), fill.even_odd) {
            (false, false) => 9,
            (false, true) => 10,
            (true, false) => 11,
            (true, true) => 12,
        };
        let draw = self.push_paint(shape, None, region, mode);
        if let Some(sub) = subpixel {
            let paint = &mut self.paints[draw as usize];
            paint.projection[0] = [sub.background[0], sub.background[1], sub.background[2], 0.];
            paint.projection[1] = [
                sub.axis.x / 3.,
                sub.axis.y / 3.,
                if vertical { 1. } else { 0. },
                0.,
            ];
        }
        let emitter = QuadEmitter {
            draw,
            rows,
            origin,
            viewport: size,
            inverse,
        };
        let entries = scratch.entries.as_slice();
        let edges = scratch.edges.as_slice();
        let mut i = 0;
        while i < entries.len() {
            let (row, _) = unpack_key(entries[i].0);
            let top = (row * rows) as f32;
            let mut winding = [0.; ROWS];
            let mut right = region.size[0] as usize;
            while i < entries.len() && (entries[i].0 >> 32) as usize == row {
                let key = entries[i].0;
                let (_, column) = unpack_key(key);
                let mut j = i + 1;
                while j < entries.len() && entries[j].0 == key {
                    j += 1;
                }
                let bin_entries = &entries[i..j];
                i = j;
                let left = column * WIDTH;
                if left < right {
                    let edge_count = bin_entries
                        .iter()
                        .filter(|&&(_, packed)| packed & HAS_EDGE != 0)
                        .count();
                    if edge_count == 0 {
                        if winding.iter().any(|&v| v != 0.) {
                            emitter.emit_solid(self, row, left..right, winding)?;
                        }
                    } else {
                        let gap = (left + WIDTH).min(right);
                        if gap < right && winding.iter().any(|&v| v != 0.) {
                            emitter.emit_solid(self, row, gap..right, winding)?;
                        }
                        if self.edges.len() + edge_count + 1 > MAX_EDGES {
                            return Err("Ika outline exceeds frame edge budget".into());
                        }
                        let base = self.edges.len();
                        self.edges.push(winding);
                        for &(_, packed) in bin_entries {
                            if packed & HAS_EDGE != 0 {
                                self.edges.push(edges[(packed >> 2) as usize]);
                            }
                        }
                        emitter.emit(self, row, left..gap, base, edge_count)?;
                    }
                }
                // Edges to the right contribute their full signed height.
                for &(_, packed) in bin_entries {
                    if packed & HAS_DELTA != 0 {
                        let [_, ay, _, by] = edges[(packed >> 2) as usize];
                        if let Some(sub) = subpixel.filter(|_| vertical) {
                            let shift = sub.axis.y / 3.;
                            for (k, y) in [top - shift, top, top + shift].into_iter().enumerate() {
                                winding[k] += (by - y).clamp(0., 1.) - (ay - y).clamp(0., 1.);
                            }
                        } else {
                            for (k, value) in winding.iter_mut().enumerate() {
                                let y = top + k as f32;
                                *value += (by - y).clamp(0., 1.) - (ay - y).clamp(0., 1.);
                            }
                        }
                    }
                }
                right = left;
            }
            if right > 0 && winding.iter().any(|&v| v.abs() > 0.001) {
                emitter.emit_solid(self, row, 0..right, winding)?;
            }
        }
        Ok(start..self.indices.len() as u32)
    }
}
