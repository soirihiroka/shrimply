//! Bin directed outline edges in device space. Each four-row strip carries
//! the signed winding to the next tile so long lines need only local edges.
use super::{FrameData, Geometry, Region, Vertex, gpu};
use crate::canvas::PreparedFill;
use panko::Vec2;
use std::{collections::HashMap, ops::Range, sync::Arc};

const WIDTH: usize = 32;
const ROWS: usize = 4;
const MAX_EDGES: usize = 32 * 1024 * 1024 / size_of::<[f32; 4]>();
const HAS_EDGE: u32 = 1;
const HAS_DELTA: u32 = 2;
#[cfg(target_os = "android")]
const AREA_CACHE_MAX_BYTES: usize = 16 * 1024 * 1024;
#[cfg(not(target_os = "android"))]
const AREA_CACHE_MAX_BYTES: usize = 48 * 1024 * 1024;
const AREA_CACHE_MAX_ENTRIES: usize = 1024;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct AreaCacheKey {
    edges_ptr: usize,
    edges_len: usize,
    matrix: [u32; 4],
    translation: [u32; 2],
    region_size: [u32; 2],
    subpixel: [u32; 2],
    even_odd: bool,
}

#[derive(Clone, Copy)]
struct AreaStrip {
    row: u16,
    x0: u16,
    x1: u16,
    rel_base: u32,
    edge_count: u32,
}

struct CachedArea {
    _keepalive: Arc<Vec<[f32; 4]>>,
    edges: Vec<[f32; 4]>,
    strips: Vec<AreaStrip>,
    bytes: usize,
    stamp: u64,
}

#[derive(Default)]
struct AreaCache {
    entries: HashMap<AreaCacheKey, CachedArea>,
    bytes: usize,
    clock: u64,
}

impl AreaCache {
    fn get(&mut self, key: &AreaCacheKey) -> Option<&CachedArea> {
        self.clock = self.clock.wrapping_add(1);
        let stamp = self.clock;
        let entry = self.entries.get_mut(key)?;
        entry.stamp = stamp;
        Some(entry)
    }

    fn insert(
        &mut self,
        key: AreaCacheKey,
        keepalive: Arc<Vec<[f32; 4]>>,
        edges: Vec<[f32; 4]>,
        strips: Vec<AreaStrip>,
    ) {
        let bytes = edges.len() * size_of::<[f32; 4]>()
            + strips.len() * size_of::<AreaStrip>()
            + size_of::<CachedArea>();
        if bytes > AREA_CACHE_MAX_BYTES / 4 {
            return;
        }
        if let Some(prev) = self.entries.remove(&key) {
            self.bytes = self.bytes.saturating_sub(prev.bytes);
        }
        while (self.bytes + bytes > AREA_CACHE_MAX_BYTES
            || self.entries.len() >= AREA_CACHE_MAX_ENTRIES)
            && !self.entries.is_empty()
        {
            let Some(&oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.stamp)
                .map(|(k, _)| k)
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(removed.bytes);
            }
        }
        self.clock = self.clock.wrapping_add(1);
        self.bytes += bytes;
        self.entries.insert(
            key,
            CachedArea {
                _keepalive: keepalive,
                edges,
                strips,
                bytes,
                stamp: self.clock,
            },
        );
    }
}

#[derive(Default)]
pub(super) struct AreaScratch {
    edges: Vec<[f32; 4]>,
    entries: Vec<u64>,
    sorted: Vec<u64>,
    row_counts: Vec<u32>,
    row_offsets: Vec<u32>,
    row_first_col: Vec<u32>,
    cache: AreaCache,
}

impl AreaScratch {
    pub(super) fn clear(&mut self) {
        self.edges.clear();
        self.entries.clear();
        self.sorted.clear();
        self.row_counts.clear();
        self.row_offsets.clear();
        self.row_first_col.clear();
    }
}

#[inline(always)]
fn f32_bits(value: f32) -> u32 {
    if value == 0. { 0 } else { value.to_bits() }
}

#[inline(always)]
fn ceil_nonneg(value: f32) -> usize {
    let i = value as usize;
    i + usize::from(value > i as f32)
}

#[inline(always)]
fn pack_entry(row: usize, col: usize, packed: u32) -> u64 {
    ((row as u64) << 48) | (((u16::MAX as usize - col) as u64) << 32) | u64::from(packed)
}

#[inline(always)]
fn entry_row(entry: u64) -> usize {
    (entry >> 48) as usize
}

#[inline(always)]
fn entry_col(entry: u64) -> usize {
    u16::MAX as usize - ((entry >> 32) & 0xffff) as usize
}

#[inline(always)]
fn entry_key(entry: u64) -> u64 {
    entry >> 32
}

#[inline(always)]
fn entry_packed(entry: u64) -> u32 {
    entry as u32
}

struct QuadEmitter {
    draw: u32,
    rows: f32,
    inv_w2: f32,
    inv_h2: f32,
    origin_local: Vec2,
    step_x: Vec2,
    step_y: Vec2,
}

impl QuadEmitter {
    fn emit_strips(
        &self,
        frame: &mut FrameData,
        base_edge: usize,
        strips: &[AreaStrip],
    ) -> Result<(), String> {
        let strip_count = strips.len();
        if strip_count == 0 {
            return Ok(());
        }
        let v_add = strip_count
            .checked_mul(4)
            .ok_or("too many WebGPU vertices")?;
        let i_add = strip_count
            .checked_mul(6)
            .ok_or("too many WebGPU indices")?;
        if frame.vertices.len().saturating_add(v_add) > u32::MAX as usize {
            return Err("too many WebGPU vertices".into());
        }
        if frame.indices.len().saturating_add(i_add) > u32::MAX as usize {
            return Err("too many WebGPU indices".into());
        }
        frame.vertices.reserve(v_add);
        frame.indices.reserve(i_add);
        let draw = self.draw;
        let rows = self.rows;
        let inv_w2 = self.inv_w2;
        let inv_h2 = self.inv_h2;
        let origin_local = self.origin_local;
        let step_x = self.step_x;
        let step_y = self.step_y;
        let mut v_base = frame.vertices.len() as u32;
        for s in strips {
            let uv = [(base_edge + s.rel_base as usize) as f32, s.edge_count as f32];
            let x0 = s.x0 as f32;
            let x1 = s.x1 as f32;
            let y0 = s.row as f32 * rows;
            let y1 = y0 + rows;

            let nx0 = x0 * inv_w2 - 1.;
            let nx1 = x1 * inv_w2 - 1.;
            let ny0 = 1. - y0 * inv_h2;
            let ny1 = 1. - y1 * inv_h2;

            let lx0 = step_x * x0;
            let lx1 = step_x * x1;
            let ly0 = origin_local + step_y * y0;
            let ly1 = origin_local + step_y * y1;

            frame.vertices.extend_from_slice(&[
                Vertex {
                    position: [nx0, ny0, 0.],
                    local: (lx0 + ly0).to_array(),
                    uv,
                    draw,
                    normal: [0; 4],
                },
                Vertex {
                    position: [nx1, ny0, 0.],
                    local: (lx1 + ly0).to_array(),
                    uv,
                    draw,
                    normal: [0; 4],
                },
                Vertex {
                    position: [nx1, ny1, 0.],
                    local: (lx1 + ly1).to_array(),
                    uv,
                    draw,
                    normal: [0; 4],
                },
                Vertex {
                    position: [nx0, ny1, 0.],
                    local: (lx0 + ly1).to_array(),
                    uv,
                    draw,
                    normal: [0; 4],
                },
            ]);
            frame.indices.extend_from_slice(&[
                v_base,
                v_base + 1,
                v_base + 2,
                v_base,
                v_base + 2,
                v_base + 3,
            ]);
            v_base += 4;
        }
        Ok(())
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
        if fill.edges.is_empty() {
            return Ok(start..start);
        }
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
        let m = shape.transform.matrix2;
        let t = shape.transform.translation - origin;

        let mode = match (subpixel.is_some(), fill.even_odd) {
            (false, false) => 9,
            (false, true) => 10,
            (true, false) => 11,
            (true, true) => 12,
        };
        let key = AreaCacheKey {
            edges_ptr: Arc::as_ptr(&fill.edges) as usize,
            edges_len: fill.edges.len(),
            matrix: [
                f32_bits(m.x_axis.x),
                f32_bits(m.x_axis.y),
                f32_bits(m.y_axis.x),
                f32_bits(m.y_axis.y),
            ],
            translation: [f32_bits(t.x), f32_bits(t.y)],
            region_size: region.size,
            subpixel: subpixel.map_or([0, 0], |s| [f32_bits(s.axis.x), f32_bits(s.axis.y)]),
            even_odd: fill.even_odd,
        };
        if let Some(cached) = scratch.cache.get(&key) {
            if cached.strips.is_empty() {
                return Ok(start..start);
            }
            if self.edges.len() + cached.edges.len() > MAX_EDGES {
                return Err("Ika outline exceeds frame edge budget".into());
            }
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
            let base_edge = self.edges.len();
            self.edges.extend_from_slice(&cached.edges);
            let emitter = QuadEmitter {
                draw,
                rows: rows as f32,
                inv_w2: 2.0 / size.x,
                inv_h2: 2.0 / size.y,
                origin_local: inverse.transform_point2(origin),
                step_x: inverse.matrix2.x_axis,
                step_y: inverse.matrix2.y_axis,
            };
            emitter.emit_strips(self, base_edge, &cached.strips)?;
            return Ok(start..self.indices.len() as u32);
        }

        // Quick O(1) bounds reject before touching any edge.
        let b = fill.bounds();
        let c0 = m.x_axis * b.min.x + m.y_axis * b.min.y + t;
        let c1 = m.x_axis * b.max.x + m.y_axis * b.min.y + t;
        let c2 = m.x_axis * b.max.x + m.y_axis * b.max.y + t;
        let c3 = m.x_axis * b.min.x + m.y_axis * b.max.y + t;
        let min_y = c0.y.min(c1.y).min(c2.y).min(c3.y);
        let max_y = c0.y.max(c1.y).max(c2.y).max(c3.y);
        let max_x = c0.x.max(c1.x).max(c2.x).max(c3.x);
        if max_x + pad_x <= 0. || max_y + pad_y <= 0. || min_y - pad_y >= size.y {
            return Ok(start..start);
        }

        let max_row_limit = (region.size[1] as usize).div_ceil(rows);
        if max_row_limit > u16::MAX as usize
            || (region.size[0] as usize).div_ceil(WIDTH) >= u16::MAX as usize
            || region.size[0] as usize > u16::MAX as usize
        {
            return Err("Ika outline target exceeds tile coordinate range".into());
        }

        let row_base = ((min_y - pad_y).max(0.) as usize / rows).min(max_row_limit);
        let row_cap = (ceil_nonneg((max_y + pad_y).min(size.y)).div_ceil(rows)).min(max_row_limit);
        if row_base >= row_cap {
            return Ok(start..start);
        }
        let num_rows = row_cap - row_base;
        scratch.row_counts.resize(num_rows, 0);
        scratch.row_first_col.resize(num_rows, u32::MAX);

        let mut remaining = MAX_EDGES - self.edges.len();
        let rows_f = rows as f32;
        for &[ax, ay, bx, by] in fill.edges.iter() {
            let a = m.x_axis * ax + m.y_axis * ay + t;
            let b = m.x_axis * bx + m.y_axis * by + t;
            if a.y == b.y
                || a.x.max(b.x) + pad_x <= 0.
                || a.y.max(b.y) + pad_y <= 0.
                || a.y.min(b.y) - pad_y >= size.y
            {
                continue;
            }
            let first = ((a.y.min(b.y) - pad_y).max(0.) as usize / rows).clamp(row_base, row_cap);
            let end = ceil_nonneg((a.y.max(b.y) + pad_y).min(size.y))
                .div_ceil(rows)
                .clamp(row_base, row_cap);
            if first >= end {
                continue;
            }
            let edge_idx = scratch.edges.len() as u32;
            scratch.edges.push([a.x, a.y, b.x, b.y]);
            let packed_base = edge_idx << 2;
            if first + 1 == end {
                // Fast path for single-strip edges (>80% of glyph edges): skip 1/(by-ay).
                let row = first;
                let left = (a.x.min(b.x) - pad_x).clamp(0., size.x) as usize / WIDTH;
                let right = ceil_nonneg((a.x.max(b.x) + pad_x).clamp(0., size.x)).div_ceil(WIDTH);
                let count = right.saturating_sub(left).max(1);
                remaining = remaining
                    .checked_sub(right.saturating_sub(left) + 1)
                    .ok_or("Ika outline exceeds frame edge budget")?;
                let r_idx = row - row_base;
                scratch.row_counts[r_idx] += count as u32;
                let first_col = &mut scratch.row_first_col[r_idx];
                let c = left as u32;
                if left < right {
                    if *first_col == u32::MAX {
                        *first_col = if left + 1 == right { c } else { u32::MAX - 1 };
                    } else if *first_col != c || left + 1 < right {
                        *first_col = u32::MAX - 1;
                    }
                    scratch
                        .entries
                        .push(pack_entry(row, left, packed_base | HAS_EDGE | HAS_DELTA));
                    for x in (left + 1)..right {
                        scratch
                            .entries
                            .push(pack_entry(row, x, packed_base | HAS_EDGE));
                    }
                } else {
                    if *first_col == u32::MAX {
                        *first_col = c;
                    } else if *first_col != c {
                        *first_col = u32::MAX - 1;
                    }
                    scratch
                        .entries
                        .push(pack_entry(row, left, packed_base | HAS_DELTA));
                }
                continue;
            }
            let inv_dy = 1.0 / (b.y - a.y);
            let dx = b.x - a.x;
            for row in first..end {
                let top = (row * rows) as f32;
                let t0 = ((top - pad_y - a.y) * inv_dy).clamp(0., 1.);
                let t1 = ((top + rows_f + pad_y - a.y) * inv_dy).clamp(0., 1.);
                let x0 = a.x + t0 * dx;
                let x1 = a.x + t1 * dx;
                let left = (x0.min(x1) - pad_x).clamp(0., size.x) as usize / WIDTH;
                let right = ceil_nonneg((x0.max(x1) + pad_x).clamp(0., size.x)).div_ceil(WIDTH);
                let count = right.saturating_sub(left).max(1);
                remaining = remaining
                    .checked_sub(right.saturating_sub(left) + 1)
                    .ok_or("Ika outline exceeds frame edge budget")?;
                let r_idx = row - row_base;
                scratch.row_counts[r_idx] += count as u32;
                let first_col = &mut scratch.row_first_col[r_idx];
                if left < right {
                    let c = left as u32;
                    if *first_col == u32::MAX {
                        *first_col = if left + 1 == right { c } else { u32::MAX - 1 };
                    } else if *first_col != c || left + 1 < right {
                        *first_col = u32::MAX - 1;
                    }
                    scratch
                        .entries
                        .push(pack_entry(row, left, packed_base | HAS_EDGE | HAS_DELTA));
                    for x in (left + 1)..right {
                        scratch
                            .entries
                            .push(pack_entry(row, x, packed_base | HAS_EDGE));
                    }
                } else {
                    let c = left as u32;
                    if *first_col == u32::MAX {
                        *first_col = c;
                    } else if *first_col != c {
                        *first_col = u32::MAX - 1;
                    }
                    scratch
                        .entries
                        .push(pack_entry(row, left, packed_base | HAS_DELTA));
                }
            }
        }
        if scratch.entries.is_empty() {
            return Ok(start..start);
        }

        // O(N) counting sort by row; only sort within rows that span multiple columns.
        let total = scratch.entries.len();
        scratch.row_offsets.resize(num_rows + 1, 0);
        let mut sum = 0u32;
        for (r, &cnt) in scratch.row_counts.iter().enumerate() {
            scratch.row_offsets[r] = sum;
            sum += cnt;
        }
        scratch.row_offsets[num_rows] = sum;
        scratch.sorted.resize(total, 0);
        scratch
            .row_counts
            .copy_from_slice(&scratch.row_offsets[..num_rows]);
        for &entry in &scratch.entries {
            let r_idx = entry_row(entry) - row_base;
            let dst = scratch.row_counts[r_idx] as usize;
            scratch.row_counts[r_idx] = (dst + 1) as u32;
            scratch.sorted[dst] = entry;
        }
        for r in 0..num_rows {
            if scratch.row_first_col[r] == u32::MAX - 1 {
                let lo = scratch.row_offsets[r] as usize;
                let hi = scratch.row_offsets[r + 1] as usize;
                if hi - lo > 1 {
                    scratch.sorted[lo..hi].sort_unstable();
                }
            }
        }

        let entries = scratch.sorted.as_slice();
        let edges = scratch.edges.as_slice();
        let mut packed_edges = Vec::with_capacity(entries.len() + num_rows * 2);
        let mut strips = Vec::with_capacity(num_rows * 2);
        let max_edges_for_shape = MAX_EDGES - self.edges.len();
        let mut i = 0;
        while i < entries.len() {
            let row = entry_row(entries[i]);
            let top = (row * rows) as f32;
            let mut winding = [0.; ROWS];
            let mut right = region.size[0] as usize;
            while i < entries.len() && entry_row(entries[i]) == row {
                let entry_k = entry_key(entries[i]);
                let column = entry_col(entries[i]);
                let mut j = i + 1;
                while j < entries.len() && entry_key(entries[j]) == entry_k {
                    j += 1;
                }
                let bin_entries = &entries[i..j];
                i = j;
                let left = column * WIDTH;
                if left < right {
                    let edge_count = bin_entries
                        .iter()
                        .filter(|&&e| entry_packed(e) & HAS_EDGE != 0)
                        .count();
                    if edge_count == 0 {
                        if winding.iter().any(|&v| v != 0.) {
                            if packed_edges.len() + 1 > max_edges_for_shape {
                                return Err("Ika outline exceeds frame edge budget".into());
                            }
                            let rel_base = packed_edges.len() as u32;
                            packed_edges.push(winding);
                            strips.push(AreaStrip {
                                row: row as u16,
                                x0: left as u16,
                                x1: right as u16,
                                rel_base,
                                edge_count: 0,
                            });
                        }
                    } else {
                        let gap = (left + WIDTH).min(right);
                        if gap < right && winding.iter().any(|&v| v != 0.) {
                            if packed_edges.len() + 1 > max_edges_for_shape {
                                return Err("Ika outline exceeds frame edge budget".into());
                            }
                            let rel_base = packed_edges.len() as u32;
                            packed_edges.push(winding);
                            strips.push(AreaStrip {
                                row: row as u16,
                                x0: gap as u16,
                                x1: right as u16,
                                rel_base,
                                edge_count: 0,
                            });
                        }
                        if packed_edges.len() + edge_count + 1 > max_edges_for_shape {
                            return Err("Ika outline exceeds frame edge budget".into());
                        }
                        let rel_base = packed_edges.len() as u32;
                        packed_edges.push(winding);
                        for &e in bin_entries {
                            let packed = entry_packed(e);
                            if packed & HAS_EDGE != 0 {
                                packed_edges.push(edges[(packed >> 2) as usize]);
                            }
                        }
                        strips.push(AreaStrip {
                            row: row as u16,
                            x0: left as u16,
                            x1: gap as u16,
                            rel_base,
                            edge_count: edge_count as u32,
                        });
                    }
                }
                // Edges to the right contribute their full signed height.
                for &e in bin_entries {
                    let packed = entry_packed(e);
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
                if packed_edges.len() + 1 > max_edges_for_shape {
                    return Err("Ika outline exceeds frame edge budget".into());
                }
                let rel_base = packed_edges.len() as u32;
                packed_edges.push(winding);
                strips.push(AreaStrip {
                    row: row as u16,
                    x0: 0,
                    x1: right as u16,
                    rel_base,
                    edge_count: 0,
                });
            }
        }
        if strips.is_empty() {
            scratch
                .cache
                .insert(key, Arc::clone(&fill.edges), Vec::new(), Vec::new());
            return Ok(start..start);
        }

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
        let base_edge = self.edges.len();
        self.edges.extend_from_slice(&packed_edges);
        let emitter = QuadEmitter {
            draw,
            rows: rows_f,
            inv_w2: 2.0 / size.x,
            inv_h2: 2.0 / size.y,
            origin_local: inverse.transform_point2(origin),
            step_x: inverse.matrix2.x_axis,
            step_y: inverse.matrix2.y_axis,
        };
        emitter.emit_strips(self, base_edge, &strips)?;
        scratch
            .cache
            .insert(key, Arc::clone(&fill.edges), packed_edges, strips);
        Ok(start..self.indices.len() as u32)
    }
}
