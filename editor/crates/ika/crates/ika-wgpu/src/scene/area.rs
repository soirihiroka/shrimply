//! Bin directed outline edges in device space. Each four-row strip carries
//! the signed winding to the next tile so long lines need only local edges.
use super::{FrameData, Geometry, Region, Vertex, gpu};
use crate::canvas::PreparedFill;
use panko::Vec2;
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

const WIDTH: usize = 16;
const LOCAL_MAX_WIDTH: f32 = 48.;
const ROWS: usize = 4;
const MAX_EDGES: usize = 32 * 1024 * 1024 / size_of::<[f32; 4]>();
const HAS_EDGE: u32 = 1;
const HAS_DELTA: u32 = 2;
const AREA_CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;
const AREA_CACHE_MAX_ENTRIES: usize = 2048;
const LOCAL_CACHE_MAX_ENTRIES: usize = 4096;
const SEEN_CAP: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct AreaCacheKey {
    edges_ptr: usize,
    edges_len: usize,
    matrix: [u32; 4],
    translation: [u32; 2],
    region_size: [u32; 2],
    clip_rect: [u32; 4],
    subpixel: [u32; 2],
    even_odd: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct TiledLocalKey {
    edges_ptr: usize,
    edges_len: usize,
    matrix: [u32; 4],
    fy_bits: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct LocalAreaKey {
    edges_ptr: usize,
    edges_len: usize,
    matrix: [u32; 4],
}

#[derive(Clone, Copy)]
struct AreaStrip {
    row: u16,
    x0: u16,
    x1: u16,
    rel_base: u32,
    edge_count: u32,
}

#[derive(Clone, Copy)]
struct LocalStrip {
    row: u16,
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

struct LocalCachedArea {
    _keepalive: Arc<Vec<[f32; 4]>>,
    local_w: f32,
    edges: Vec<[f32; 4]>,
    strips: Vec<LocalStrip>,
    bytes: usize,
    stamp: u64,
}

#[derive(Default)]
struct AreaCache {
    entries: HashMap<AreaCacheKey, CachedArea>,
    tiled: HashMap<TiledLocalKey, CachedArea>,
    local: HashMap<LocalAreaKey, LocalCachedArea>,
    frame_bases: HashMap<LocalAreaKey, usize>,
    frame_tiled_bases: HashMap<TiledLocalKey, usize>,
    last_edges_len: usize,
    last_paints_len: usize,
    seen: HashSet<AreaCacheKey>,
    seen_tiled: HashSet<TiledLocalKey>,
    bytes: usize,
    clock: u64,
}

impl AreaCache {
    fn sync_frame(&mut self, edges_len: usize, paints_len: usize) {
        if edges_len < self.last_edges_len || paints_len < self.last_paints_len {
            self.frame_bases.clear();
            self.frame_tiled_bases.clear();
        }
        self.last_edges_len = edges_len;
        self.last_paints_len = paints_len;
    }

    fn get(&mut self, key: &AreaCacheKey) -> Option<&CachedArea> {
        self.clock = self.clock.wrapping_add(1);
        let stamp = self.clock;
        let entry = self.entries.get_mut(key)?;
        entry.stamp = stamp;
        Some(entry)
    }

    fn get_tiled(&mut self, key: &TiledLocalKey) -> Option<&CachedArea> {
        self.clock = self.clock.wrapping_add(1);
        let stamp = self.clock;
        let entry = self.tiled.get_mut(key)?;
        entry.stamp = stamp;
        Some(entry)
    }

    fn get_local(&mut self, key: &LocalAreaKey) -> Option<&LocalCachedArea> {
        self.clock = self.clock.wrapping_add(1);
        let stamp = self.clock;
        let entry = self.local.get_mut(key)?;
        entry.stamp = stamp;
        Some(entry)
    }

    fn should_admit(&mut self, key: AreaCacheKey) -> bool {
        if self.seen.contains(&key) {
            return true;
        }
        if self.seen.len() >= SEEN_CAP {
            self.seen.clear();
        }
        self.seen.insert(key);
        false
    }

    fn should_admit_tiled(&mut self, key: TiledLocalKey) -> bool {
        if key.fy_bits == 0 || self.seen_tiled.contains(&key) {
            return true;
        }
        if self.seen_tiled.len() >= SEEN_CAP {
            self.seen_tiled.clear();
        }
        self.seen_tiled.insert(key);
        false
    }

    fn evict_to_fit(&mut self, incoming_bytes: usize) {
        while self.bytes + incoming_bytes > AREA_CACHE_MAX_BYTES
            && (!self.entries.is_empty() || !self.tiled.is_empty() || !self.local.is_empty())
        {
            let o_entries = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.stamp)
                .map(|(&k, v)| (k, v.stamp));
            let o_tiled = self
                .tiled
                .iter()
                .min_by_key(|(_, v)| v.stamp)
                .map(|(&k, v)| (k, v.stamp));
            let o_local = self
                .local
                .iter()
                .min_by_key(|(_, v)| v.stamp)
                .map(|(&k, v)| (k, v.stamp));
            let min_stamp = [
                o_entries.map(|x| x.1),
                o_tiled.map(|x| x.1),
                o_local.map(|x| x.1),
            ]
            .into_iter()
            .flatten()
            .min();
            let Some(min_stamp) = min_stamp else { break };
            if let Some((k, s)) = o_entries
                && s == min_stamp
            {
                if let Some(removed) = self.entries.remove(&k) {
                    self.bytes = self.bytes.saturating_sub(removed.bytes);
                }
            } else if let Some((k, s)) = o_tiled
                && s == min_stamp
            {
                if let Some(removed) = self.tiled.remove(&k) {
                    self.bytes = self.bytes.saturating_sub(removed.bytes);
                }
            } else if let Some((k, _)) = o_local
                && let Some(removed) = self.local.remove(&k)
            {
                self.bytes = self.bytes.saturating_sub(removed.bytes);
            }
        }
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
        while self.entries.len() >= AREA_CACHE_MAX_ENTRIES {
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
        self.evict_to_fit(bytes);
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

    fn insert_tiled(
        &mut self,
        key: TiledLocalKey,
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
        if let Some(prev) = self.tiled.remove(&key) {
            self.bytes = self.bytes.saturating_sub(prev.bytes);
        }
        while self.tiled.len() >= AREA_CACHE_MAX_ENTRIES {
            let Some(&oldest) = self
                .tiled
                .iter()
                .min_by_key(|(_, v)| v.stamp)
                .map(|(k, _)| k)
            else {
                break;
            };
            if let Some(removed) = self.tiled.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(removed.bytes);
            }
        }
        self.evict_to_fit(bytes);
        self.clock = self.clock.wrapping_add(1);
        self.bytes += bytes;
        self.tiled.insert(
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

    fn insert_local(
        &mut self,
        key: LocalAreaKey,
        keepalive: Arc<Vec<[f32; 4]>>,
        local_w: f32,
        edges: Vec<[f32; 4]>,
        strips: Vec<LocalStrip>,
    ) {
        let bytes = edges.len() * size_of::<[f32; 4]>()
            + strips.len() * size_of::<LocalStrip>()
            + size_of::<LocalCachedArea>();
        if let Some(prev) = self.local.remove(&key) {
            self.bytes = self.bytes.saturating_sub(prev.bytes);
        }
        while self.local.len() >= LOCAL_CACHE_MAX_ENTRIES {
            let Some(&oldest) = self
                .local
                .iter()
                .min_by_key(|(_, v)| v.stamp)
                .map(|(k, _)| k)
            else {
                break;
            };
            if let Some(removed) = self.local.remove(&oldest) {
                self.bytes = self.bytes.saturating_sub(removed.bytes);
            }
        }
        self.evict_to_fit(bytes);
        self.clock = self.clock.wrapping_add(1);
        self.bytes += bytes;
        self.local.insert(
            key,
            LocalCachedArea {
                _keepalive: keepalive,
                local_w,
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
    bins: Bins,
    cache: AreaCache,
    #[cfg(not(target_arch = "wasm32"))]
    bands: Vec<Band>,
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct Band {
    bins: Bins,
    packed: Vec<[f32; 4]>,
}

#[derive(Default)]
struct Bins {
    edges: Vec<[f32; 4]>,
    entries: Vec<u64>,
    sorted: Vec<u64>,
    row_counts: Vec<u32>,
    offsets: Vec<u32>,
    row_columns: Vec<[u16; 2]>,
    strips: Vec<AreaStrip>,
}

impl Bins {
    fn clear(&mut self) {
        self.edges.clear();
        self.entries.clear();
        self.sorted.clear();
        self.row_counts.clear();
        self.offsets.clear();
        self.row_columns.clear();
        self.strips.clear();
    }
}

#[inline(always)]
fn f32_bits(value: f32) -> u32 {
    if value == 0. { 0 } else { value.to_bits() }
}

#[inline(always)]
fn ceil_nonneg(value: f32) -> usize {
    // Pixel coordinates fit in u32. Widen only after converting from float.
    let i = value as u32;
    i as usize + usize::from(value > i as f32)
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
    #[inline(always)]
    fn push_quad(
        &self,
        frame: &mut FrameData,
        v_base: &mut u32,
        [x0, x1, y0, y1]: [f32; 4],
        uv: [f32; 2],
    ) {
        let nx0 = x0 * self.inv_w2 - 1.;
        let nx1 = x1 * self.inv_w2 - 1.;
        let ny0 = 1. - y0 * self.inv_h2;
        let ny1 = 1. - y1 * self.inv_h2;

        let lx0 = self.step_x * x0;
        let lx1 = self.step_x * x1;
        let ly0 = self.origin_local + self.step_y * y0;
        let ly1 = self.origin_local + self.step_y * y1;
        let draw = self.draw;
        let vb = *v_base;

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
        frame
            .indices
            .extend_from_slice(&[vb, vb + 1, vb + 2, vb, vb + 2, vb + 3]);
        *v_base = vb + 4;
    }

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
        let rows = self.rows;
        let mut v_base = frame.vertices.len() as u32;
        for s in strips {
            let uv = [
                (base_edge + s.rel_base as usize) as f32,
                s.edge_count as f32,
            ];
            let y0 = s.row as f32 * rows;
            self.push_quad(
                frame,
                &mut v_base,
                [s.x0 as f32, s.x1 as f32, y0, y0 + rows],
                uv,
            );
        }
        Ok(())
    }

    fn emit_shifted_strips(
        &self,
        frame: &mut FrameData,
        base_edge: usize,
        strips: &[AreaStrip],
        sx_base: f32,
        sy_base: f32,
        size: Vec2,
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
        let rows = self.rows;
        let mut v_base = frame.vertices.len() as u32;
        for s in strips {
            let y0 = (sy_base + s.row as f32 * rows).clamp(0., size.y);
            let y1 = (sy_base + (s.row as f32 + 1.) * rows).clamp(0., size.y);
            if y0 >= y1 {
                continue;
            }
            let x0 = (sx_base + s.x0 as f32).clamp(0., size.x);
            let x1 = (sx_base + s.x1 as f32).clamp(0., size.x);
            if x0 >= x1 {
                continue;
            }
            let uv = [
                (base_edge + s.rel_base as usize) as f32,
                s.edge_count as f32,
            ];
            self.push_quad(frame, &mut v_base, [x0, x1, y0, y1], uv);
        }
        Ok(())
    }

    fn emit_local_strips(
        &self,
        frame: &mut FrameData,
        base_edge: usize,
        strips: &[LocalStrip],
        [sx0, sx1, sy_base, size_y]: [f32; 4],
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
        let rows = self.rows;
        let mut v_base = frame.vertices.len() as u32;
        for s in strips {
            let y0 = (sy_base + s.row as f32 * rows).clamp(0., size_y);
            let y1 = (sy_base + (s.row as f32 + 1.) * rows).clamp(0., size_y);
            if y0 >= y1 {
                continue;
            }
            let uv = [
                (base_edge + s.rel_base as usize) as f32,
                s.edge_count as f32,
            ];
            self.push_quad(frame, &mut v_base, [sx0, sx1, y0, y1], uv);
        }
        Ok(())
    }
}

fn build_local_area(
    fill: &PreparedFill,
    m: panko::Mat2,
    local_min: Vec2,
    local_h: f32,
    scratch: &mut Bins,
) -> (Vec<[f32; 4]>, Vec<LocalStrip>) {
    let num_rows = (ceil_nonneg((local_h + 1e-3).max(0.)) + 1).div_ceil(ROWS);
    if num_rows == 0 || num_rows > u16::MAX as usize {
        return (Vec::new(), Vec::new());
    }
    scratch.row_counts.resize(num_rows, 0);
    for &[ax, ay, bx, by] in fill.edges.iter() {
        let a = m.x_axis * ax + m.y_axis * ay - local_min;
        let b = m.x_axis * bx + m.y_axis * by - local_min;
        if a.y == b.y {
            continue;
        }
        let ey_min = a.y.min(b.y);
        let ey_max = a.y.max(b.y);
        let first = (ey_min as u32 as usize / ROWS).min(num_rows);
        let end = ceil_nonneg((ey_max + 1.).max(0.))
            .div_ceil(ROWS)
            .min(num_rows);
        if first >= end {
            continue;
        }
        let edge_idx = scratch.edges.len() as u32;
        scratch.edges.push([a.x, a.y, b.x, b.y]);
        for row in first..end {
            scratch.row_counts[row] += 1;
            scratch
                .entries
                .push(((row as u64) << 32) | u64::from(edge_idx));
        }
    }
    if scratch.entries.is_empty() {
        return (Vec::new(), Vec::new());
    }
    scratch.offsets.resize(num_rows, 0);
    let mut strips = Vec::new();
    let mut total_edges = 0usize;
    for (row, &cnt) in scratch.row_counts.iter().enumerate() {
        if cnt == 0 {
            continue;
        }
        let rel_base = total_edges as u32;
        strips.push(LocalStrip {
            row: row as u16,
            rel_base,
            edge_count: cnt,
        });
        scratch.offsets[row] = rel_base + 1;
        total_edges += cnt as usize + 1;
    }
    let mut packed_edges = vec![[0.; 4]; total_edges];
    for &entry in &scratch.entries {
        let row = (entry >> 32) as usize;
        let edge_idx = entry as u32 as usize;
        let dst = scratch.offsets[row] as usize;
        scratch.offsets[row] = (dst + 1) as u32;
        packed_edges[dst] = scratch.edges[edge_idx];
    }
    (packed_edges, strips)
}

/// Stable counting pass. Counts become exclusive bucket ends for the next pass.
fn scatter(entries: &[u64], output: &mut [u64], counts: &mut [u32], bucket: impl Fn(u64) -> usize) {
    let mut offset = 0;
    for count in counts.iter_mut() {
        let len = *count;
        *count = offset;
        offset += len;
    }
    for &entry in entries {
        let dst = &mut counts[bucket(entry)];
        output[*dst as usize] = entry;
        *dst += 1;
    }
}

struct Tiling<'a> {
    fill: &'a PreparedFill,
    m: panko::Mat2,
    t: Vec2,
    min_x_px: usize,
    target_size: [usize; 2],
    rows: usize,
    pad_x: f32,
    pad_y: f32,
    vertical_shift: Option<f32>,
}

impl Tiling<'_> {
    fn strip_range(&self, min: f32, max: f32) -> Range<usize> {
        // Strip heights are one pixel or ROWS, both powers of two.
        let shift = self.rows.trailing_zeros();
        let first = ((min - self.pad_y) as u32 >> shift) as usize;
        let end = (ceil_nonneg((max + self.pad_y).min(self.target_size[1] as f32))
            + (self.rows - 1))
            >> shift;
        first..end
    }

    fn bin(
        &self,
        edges_out: &mut Vec<[f32; 4]>,
        bounds_y: (f32, f32),
        scratch: &mut AreaScratch,
    ) -> Result<usize, String> {
        let Self {
            target_size,
            rows,
            min_x_px,
            ..
        } = *self;
        debug_assert!(rows.is_power_of_two());
        let max_row_limit = target_size[1].div_ceil(rows);
        if max_row_limit > u16::MAX as usize
            || target_size[0].div_ceil(WIDTH) >= u16::MAX as usize
            || target_size[0] > u16::MAX as usize
        {
            return Err("Ika outline target exceeds tile coordinate range".into());
        }

        let base = edges_out.len();
        let visible = self.strip_range(bounds_y.0, bounds_y.1);
        let visible = visible.start..visible.end.min(max_row_limit);
        if visible.is_empty() || min_x_px >= target_size[0] {
            return Ok(base);
        }

        // Amortize dispatch over at least four 16 KiB edge blocks and 16
        // strips per band. Bound scratch storage on high core count machines.
        #[cfg(not(target_arch = "wasm32"))]
        const MAX_BANDS: usize = 4;
        // Rows carry winding horizontally only. Split large axis-aligned fills
        // where the Y index lets each worker skip the other bands' glyphs.
        #[cfg(not(target_arch = "wasm32"))]
        if self.m.x_axis.y == 0.
            && self.fill.edges.len() >= MAX_BANDS * 4 * PreparedFill::EDGES_PER_BLOCK
            && visible.len() >= MAX_BANDS * 16
            && rayon::current_num_threads() > 1
        {
            use rayon::prelude::*;
            let count = rayon::current_num_threads().min(MAX_BANDS);
            scratch.bands.resize_with(count, Band::default);
            let boundary = |i: usize| visible.start + visible.len() * i / count;
            let share = (MAX_EDGES - base) / count;
            // For unevenly distributed edges retry serially with the full budget.
            let fits = scratch.bands.par_iter_mut().enumerate().all(|(i, band)| {
                band.bins.clear();
                band.packed.clear();
                self.bin_rows(
                    &visible,
                    boundary(i)..boundary(i + 1),
                    &mut band.bins,
                    &mut band.packed,
                    share,
                )
                .is_ok()
            });
            if fits {
                for band in &scratch.bands {
                    let offset = (edges_out.len() - base) as u32;
                    scratch
                        .bins
                        .strips
                        .extend(band.bins.strips.iter().map(|strip| AreaStrip {
                            rel_base: strip.rel_base + offset,
                            ..*strip
                        }));
                    edges_out.extend_from_slice(&band.packed);
                }
                return Ok(base);
            }
        }
        self.bin_rows(
            &visible,
            visible.clone(),
            &mut scratch.bins,
            edges_out,
            MAX_EDGES,
        )?;
        Ok(base)
    }

    fn bin_rows(
        &self,
        visible: &Range<usize>,
        band: Range<usize>,
        scratch: &mut Bins,
        edges_out: &mut Vec<[f32; 4]>,
        limit: usize,
    ) -> Result<(), String> {
        let Self {
            fill,
            m,
            t,
            target_size,
            rows,
            min_x_px,
            pad_x,
            pad_y,
            vertical_shift,
        } = *self;
        let min_x_f = min_x_px as f32;
        let size = Vec2::new(target_size[0] as f32, target_size[1] as f32);
        let row_base = band.start;
        let row_cap = band.end;
        let row_y0 = (row_base * rows) as f32;
        let row_y1 = (row_cap * rows) as f32;
        let num_rows = row_cap - row_base;
        scratch.row_counts.resize(num_rows, 0);
        scratch.row_columns.resize(num_rows, [u16::MAX, 0]);

        let mut remaining = limit - edges_out.len();
        let rows_f = rows as f32;
        let outside = |a: f32, b: f32| a.max(b) + pad_y <= row_y0 || a.min(b) - pad_y >= row_y1;
        // Preserve edge order and winding. Only skip blocks for which both
        // transformed Y extrema fail the same padded row test as each edge.
        let block_y = fill.block_y.as_deref().filter(|_| m.x_axis.y == 0.);
        let edges = fill
            .edges
            .chunks(PreparedFill::EDGES_PER_BLOCK)
            .enumerate()
            .filter_map(|(i, block)| {
                if let Some(bounds) = block_y {
                    let [a, b] = bounds[i].map(|y| m.y_axis.y * y + t.y);
                    if outside(a, b) {
                        return None;
                    }
                }
                Some(block)
            });
        for &[ax, ay, bx, by] in edges.flatten() {
            let a = m.x_axis * ax + m.y_axis * ay + t;
            let b = m.x_axis * bx + m.y_axis * by + t;
            if a.y == b.y || a.x.max(b.x) + pad_x <= min_x_f || outside(a.y, b.y) {
                continue;
            }
            let range = self.strip_range(a.y.min(b.y), a.y.max(b.y));
            let first = range.start.max(row_base);
            let end = range.end.min(row_cap);
            if first >= end {
                continue;
            }
            let edge_idx = scratch.edges.len() as u32;
            scratch.edges.push([a.x, a.y, b.x, b.y]);
            let packed_base = edge_idx << 2;
            let mut insert = |row: usize, x0: f32, x1: f32| -> Result<(), String> {
                let left = (x0.min(x1) - pad_x).clamp(min_x_f, size.x) as u32 as usize / WIDTH;
                let right =
                    ceil_nonneg((x0.max(x1) + pad_x).clamp(min_x_f, size.x)).div_ceil(WIDTH);
                let span = right.saturating_sub(left);
                remaining = remaining
                    .checked_sub(span + 1)
                    .ok_or("Ika outline exceeds frame edge budget")?;

                // An edge past the right boundary still contributes its winding delta.
                let count = span.max(1);
                let r = row - row_base;
                scratch.row_counts[r] += count as u32;
                let [min, max] = &mut scratch.row_columns[r];
                *min = (*min).min(left as u16);
                *max = (*max).max((left + count - 1) as u16);
                let flags = if span == 0 {
                    HAS_DELTA
                } else {
                    HAS_DELTA | HAS_EDGE
                };
                scratch
                    .entries
                    .push(pack_entry(row, left, packed_base | flags));
                for x in (left + 1)..right {
                    scratch
                        .entries
                        .push(pack_entry(row, x, packed_base | HAS_EDGE));
                }
                Ok(())
            };
            // Only use the endpoint shortcut for a single row in the full
            // viewport. A worker boundary must not change clipping arithmetic.
            if range.start.max(visible.start) + 1 == range.end.min(visible.end) {
                insert(first, a.x, b.x)?;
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
                insert(row, x0, x1)?;
            }
        }
        if scratch.entries.is_empty() {
            return Ok(());
        }

        scratch.sorted.resize(scratch.entries.len(), 0);
        scatter(
            &scratch.entries,
            &mut scratch.sorted,
            &mut scratch.row_counts,
            |entry| entry_row(entry) - row_base,
        );

        // Within each row, visit columns right to left. Each edge contributes at
        // most once per column, so stable scatter preserves packed edge order.
        let mut start = 0;
        for (&end, &[min, max]) in scratch.row_counts.iter().zip(&scratch.row_columns) {
            let range = start..end as usize;
            start = range.end;
            let row = &scratch.sorted[range.clone()];
            let output = &mut scratch.entries[range];
            if row.is_empty() {
                continue;
            }
            let columns = usize::from(max - min) + 1;
            if columns == 1 || row.len() <= columns {
                output.copy_from_slice(row);
                if columns > 1 {
                    output.sort_unstable();
                }
                continue;
            }
            let bucket = |entry| usize::from(max) - entry_col(entry);
            scratch.offsets.clear();
            scratch.offsets.resize(columns, 0);
            for &entry in row.iter() {
                scratch.offsets[bucket(entry)] += 1;
            }
            scatter(row, output, &mut scratch.offsets, bucket);
        }

        let base_edge = edges_out.len();
        let entries = scratch.entries.as_slice();
        let edges = scratch.edges.as_slice();
        let mut i = 0;
        while i < entries.len() {
            let row = entry_row(entries[i]);
            let top = (row * rows) as f32;
            let mut winding = [0.; ROWS];
            let mut emit = |x: Range<usize>,
                            winding,
                            entries: &[u64],
                            edge_count: usize|
             -> Result<(), String> {
                if edges_out.len() + edge_count + 1 > limit {
                    edges_out.truncate(base_edge);
                    return Err("Ika outline exceeds frame edge budget".into());
                }
                scratch.strips.push(AreaStrip {
                    row: row as u16,
                    x0: x.start as u16,
                    x1: x.end as u16,
                    rel_base: (edges_out.len() - base_edge) as u32,
                    edge_count: edge_count as u32,
                });
                edges_out.push(winding);
                for &entry in entries {
                    let packed = entry_packed(entry);
                    if packed & HAS_EDGE != 0 {
                        edges_out.push(edges[(packed >> 2) as usize]);
                    }
                }
                Ok(())
            };
            let mut right = target_size[0];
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
                    let gap = if edge_count == 0 {
                        left
                    } else {
                        (left + WIDTH).min(right)
                    };
                    if gap < right && winding.iter().any(|&v| v != 0.) {
                        emit(gap..right, winding, &[], 0)?;
                    }
                    if edge_count != 0 {
                        emit(left..gap, winding, bin_entries, edge_count)?;
                    }
                }
                for &e in bin_entries {
                    let packed = entry_packed(e);
                    if packed & HAS_DELTA != 0 {
                        let [_, ay, _, by] = edges[(packed >> 2) as usize];
                        if let Some(shift) = vertical_shift {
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
            if right > min_x_px && winding.iter().any(|&v| v.abs() > 0.001) {
                emit(min_x_px..right, winding, &[], 0)?;
            }
        }
        Ok(())
    }
}

fn clip_visible_rect(clips: &[super::Clip], region: Region) -> Option<[f32; 4]> {
    let origin = gpu::u32_vec2(region.origin);
    let size = gpu::u32_vec2(region.size);
    let mut min_x = 0.0f32;
    let mut min_y = 0.0f32;
    let mut max_x = size.x;
    let mut max_y = size.y;
    'clips: for clip in clips {
        if clip.exclude {
            continue;
        }
        let forward = clip.inverse.inverse();
        if !forward.is_finite() {
            continue;
        }
        let mut cx0 = f32::INFINITY;
        let mut cy0 = f32::INFINITY;
        let mut cx1 = f32::NEG_INFINITY;
        let mut cy1 = f32::NEG_INFINITY;
        for p in gpu::transformed_corners(clip.bounds, forward) {
            let q = p - origin;
            if !q.is_finite() {
                continue 'clips;
            }
            cx0 = cx0.min(q.x);
            cy0 = cy0.min(q.y);
            cx1 = cx1.max(q.x);
            cy1 = cy1.max(q.y);
        }
        min_x = min_x.max(cx0 - 1.0);
        min_y = min_y.max(cy0 - 1.0);
        max_x = max_x.min(cx1 + 1.0);
        max_y = max_y.min(cy1 + 1.0);
        if min_x >= max_x || min_y >= max_y {
            return None;
        }
    }
    Some([min_x, min_y, max_x, max_y])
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
        scratch.bins.clear();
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
        scratch
            .cache
            .sync_frame(self.edges.len(), self.paints.len());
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
        let matrix_bits = [
            f32_bits(m.x_axis.x),
            f32_bits(m.x_axis.y),
            f32_bits(m.y_axis.x),
            f32_bits(m.y_axis.y),
        ];

        // Quick O(1) bounds reject before touching any cache or edge.
        let b = fill.bounds();
        let u0 = m.x_axis * b.min.x + m.y_axis * b.min.y;
        let u1 = m.x_axis * b.max.x + m.y_axis * b.min.y;
        let u2 = m.x_axis * b.max.x + m.y_axis * b.max.y;
        let u3 = m.x_axis * b.min.x + m.y_axis * b.max.y;
        let local_min = u0.min(u1).min(u2).min(u3);
        let local_max = u0.max(u1).max(u2).max(u3);
        let Some([vis_x0, vis_y0, vis_x1, vis_y1]) = clip_visible_rect(&shape.clips, region) else {
            return Ok(start..start);
        };
        let min_y = local_min.y + t.y;
        let max_y = local_max.y + t.y;
        let max_x = local_max.x + t.x;
        if max_x + pad_x <= vis_x0 || max_y + pad_y <= vis_y0 || min_y - pad_y >= vis_y1 {
            return Ok(start..start);
        }

        let local_w = local_max.x - local_min.x;
        let local_h = local_max.y - local_min.y;
        let shift = t + local_min;

        // 1. Translation-invariant single-column fast path: every glyph and compact
        // shape bins once per (outline, linear matrix) and reuses its edges across
        // arbitrary fractional translations and repeated shapes in the same frame.
        if subpixel.is_none()
            && local_w.is_finite()
            && local_h.is_finite()
            && local_w > 0.
            && local_h > 0.
            && local_w <= 2048.
            && local_h <= 1024.
            && ((local_w <= LOCAL_MAX_WIDTH && fill.edges.len() <= 64)
                || (fill.edges.len() <= 48 && local_h <= 512.))
        {
            let sx0 = shift.x.floor().clamp(0., size.x);
            let sx1 = (shift.x + local_w + 1e-3).ceil().clamp(0., size.x);
            if sx0 >= sx1 {
                return Ok(start..start);
            }
            let local_key = LocalAreaKey {
                edges_ptr: Arc::as_ptr(&fill.edges) as usize,
                edges_len: fill.edges.len(),
                matrix: matrix_bits,
            };
            if scratch.cache.get_local(&local_key).is_none() {
                let (packed_edges, strips) =
                    build_local_area(fill, m, local_min, local_h, &mut scratch.bins);
                scratch.cache.insert_local(
                    local_key,
                    Arc::clone(&fill.edges),
                    local_w,
                    packed_edges,
                    strips,
                );
            }
            let existing_base = scratch.cache.frame_bases.get(&local_key).copied();
            let cached = scratch
                .cache
                .local
                .get(&local_key)
                .expect("local area cached");
            if cached.strips.is_empty() {
                return Ok(start..start);
            }
            let base_edge = if let Some(base) = existing_base
                && base + cached.edges.len() <= self.edges.len()
            {
                base
            } else {
                if self.edges.len() + cached.edges.len() > MAX_EDGES {
                    return Err("Ika outline exceeds frame edge budget".into());
                }
                let base = self.edges.len();
                self.edges.extend_from_slice(&cached.edges);
                base
            };
            let draw = self.push_paint(shape, None, region, mode);
            self.paints[draw as usize].projection[2] = [shift.x, shift.y, 0., 0.];
            let emitter = QuadEmitter {
                draw,
                rows: ROWS as f32,
                inv_w2: 2.0 / size.x,
                inv_h2: 2.0 / size.y,
                origin_local: inverse.transform_point2(origin),
                step_x: inverse.matrix2.x_axis,
                step_y: inverse.matrix2.y_axis,
            };
            let sy_base = shift.y.floor();
            let sx1_cached = (shift.x + cached.local_w + 1e-3).ceil().clamp(0., size.x);
            emitter.emit_local_strips(
                self,
                base_edge,
                &cached.strips,
                [sx0, sx1_cached, sy_base, size.y],
            )?;
            scratch.cache.frame_bases.insert(local_key, base_edge);
            scratch.cache.last_edges_len = self.edges.len();
            scratch.cache.last_paints_len = self.paints.len();
            return Ok(start..self.indices.len() as u32);
        }

        // 2. Translation-invariant tiled path for moderate non-subpixel outlines
        // (and integer-Y scrolling): deterministic per (extent, visible rect, fy)
        // so repeated frames are bit-exact while tall fractional-Y scrolling text
        // always takes the viewport/clip-culled device-space path below.
        let vis_w = vis_x1 - vis_x0;
        let vis_h = vis_y1 - vis_y0;
        let sy_base = shift.y.floor();
        let fy = shift.y - sy_base;
        if subpixel.is_none()
            && local_w.is_finite()
            && local_h.is_finite()
            && local_w > 0.
            && local_h > 0.
            && local_w <= 8192.
            && local_h <= 8192.
            && (fy == 0. || (local_w <= vis_w * 1.5 && local_h <= vis_h * 1.5))
        {
            let sx_base = shift.x.floor();
            let tiled_key = TiledLocalKey {
                edges_ptr: Arc::as_ptr(&fill.edges) as usize,
                edges_len: fill.edges.len(),
                matrix: matrix_bits,
                fy_bits: f32_bits(fy),
            };
            let existing_base = scratch.cache.frame_tiled_bases.get(&tiled_key).copied();
            if let Some(cached) = scratch.cache.get_tiled(&tiled_key) {
                if cached.strips.is_empty() {
                    return Ok(start..start);
                }
                let base_edge = if let Some(base) = existing_base
                    && base + cached.edges.len() <= self.edges.len()
                {
                    base
                } else {
                    if self.edges.len() + cached.edges.len() > MAX_EDGES {
                        return Err("Ika outline exceeds frame edge budget".into());
                    }
                    let base = self.edges.len();
                    self.edges.extend_from_slice(&cached.edges);
                    base
                };
                let draw = self.push_paint(shape, None, region, mode);
                self.paints[draw as usize].projection[2] = [shift.x, sy_base, sy_base, 0.];
                let emitter = QuadEmitter {
                    draw,
                    rows: ROWS as f32,
                    inv_w2: 2.0 / size.x,
                    inv_h2: 2.0 / size.y,
                    origin_local: inverse.transform_point2(origin),
                    step_x: inverse.matrix2.x_axis,
                    step_y: inverse.matrix2.y_axis,
                };
                emitter.emit_shifted_strips(
                    self,
                    base_edge,
                    &cached.strips,
                    sx_base,
                    sy_base,
                    size,
                )?;
                scratch.cache.frame_tiled_bases.insert(tiled_key, base_edge);
                scratch.cache.last_edges_len = self.edges.len();
                scratch.cache.last_paints_len = self.paints.len();
                return Ok(start..self.indices.len() as u32);
            }
            let local_tw = ceil_nonneg(local_w + 1e-3) + 2;
            let local_th = ceil_nonneg(local_h + 1. + 1e-3) + 1;
            let local_t = Vec2::new(-local_min.x, fy - local_min.y);
            let base_edge = Tiling {
                fill,
                m,
                t: local_t,
                min_x_px: 0,
                target_size: [local_tw, local_th],
                rows: ROWS,
                pad_x: 1.,
                pad_y: 0.,
                vertical_shift: None,
            }
            .bin(&mut self.edges, (0., local_h + 1. + 1e-3), scratch)?;
            if scratch.bins.strips.is_empty() {
                if scratch.cache.should_admit_tiled(tiled_key) {
                    scratch.cache.insert_tiled(
                        tiled_key,
                        Arc::clone(&fill.edges),
                        Vec::new(),
                        Vec::new(),
                    );
                }
                return Ok(start..start);
            }
            let draw = self.push_paint(shape, None, region, mode);
            self.paints[draw as usize].projection[2] = [shift.x, sy_base, sy_base, 0.];
            let emitter = QuadEmitter {
                draw,
                rows: ROWS as f32,
                inv_w2: 2.0 / size.x,
                inv_h2: 2.0 / size.y,
                origin_local: inverse.transform_point2(origin),
                step_x: inverse.matrix2.x_axis,
                step_y: inverse.matrix2.y_axis,
            };
            emitter.emit_shifted_strips(
                self,
                base_edge,
                &scratch.bins.strips,
                sx_base,
                sy_base,
                size,
            )?;
            if scratch.cache.should_admit_tiled(tiled_key) {
                scratch.cache.insert_tiled(
                    tiled_key,
                    Arc::clone(&fill.edges),
                    self.edges[base_edge..].to_vec(),
                    scratch.bins.strips.clone(),
                );
                scratch.cache.frame_tiled_bases.insert(tiled_key, base_edge);
            }
            scratch.cache.last_edges_len = self.edges.len();
            scratch.cache.last_paints_len = self.paints.len();
            return Ok(start..self.indices.len() as u32);
        }

        // 3. Device-space tiled path clipped to both the viewport and shape clips
        // (subpixel outlines, huge documents, and smoothly scrolling tall text).
        let min_x_px =
            (vis_x0.floor().max(0.) as usize / WIDTH * WIDTH).min(region.size[0] as usize);
        let target_w = (ceil_nonneg(vis_x1).div_ceil(WIDTH) * WIDTH).min(region.size[0] as usize);
        let clipped_y = (min_y.max(vis_y0), max_y.min(vis_y1));
        let clip_rect = [
            min_x_px as u32,
            ((vis_y0 - pad_y).max(0.) as usize / rows) as u32,
            target_w as u32,
            ceil_nonneg((vis_y1 + pad_y).min(size.y)).div_ceil(rows) as u32,
        ];
        let key = AreaCacheKey {
            edges_ptr: Arc::as_ptr(&fill.edges) as usize,
            edges_len: fill.edges.len(),
            matrix: matrix_bits,
            translation: [f32_bits(t.x), f32_bits(t.y)],
            region_size: region.size,
            clip_rect,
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
            scratch.cache.last_edges_len = self.edges.len();
            scratch.cache.last_paints_len = self.paints.len();
            return Ok(start..self.indices.len() as u32);
        }

        let base_edge = Tiling {
            fill,
            m,
            t,
            min_x_px,
            target_size: [target_w, region.size[1] as usize],
            rows,
            pad_x,
            pad_y,
            vertical_shift: subpixel.filter(|_| vertical).map(|s| s.axis.y / 3.),
        }
        .bin(&mut self.edges, clipped_y, scratch)?;
        if scratch.bins.strips.is_empty() {
            if scratch.cache.should_admit(key) {
                scratch
                    .cache
                    .insert(key, Arc::clone(&fill.edges), Vec::new(), Vec::new());
            }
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
        let emitter = QuadEmitter {
            draw,
            rows: rows as f32,
            inv_w2: 2.0 / size.x,
            inv_h2: 2.0 / size.y,
            origin_local: inverse.transform_point2(origin),
            step_x: inverse.matrix2.x_axis,
            step_y: inverse.matrix2.y_axis,
        };
        emitter.emit_strips(self, base_edge, &scratch.bins.strips)?;
        if scratch.cache.should_admit(key) {
            scratch.cache.insert(
                key,
                Arc::clone(&fill.edges),
                self.edges[base_edge..].to_vec(),
                scratch.bins.strips.clone(),
            );
        }
        scratch.cache.last_edges_len = self.edges.len();
        scratch.cache.last_paints_len = self.paints.len();
        Ok(start..self.indices.len() as u32)
    }
}
