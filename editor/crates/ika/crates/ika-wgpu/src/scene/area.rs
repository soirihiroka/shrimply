//! Bin directed outline edges in device space. Each four-row strip carries
//! the signed winding to the next tile so long lines need only local edges.
use super::{FrameData, Geometry, Region, Vertex, gpu};
use crate::canvas::PreparedFill;
use panko::Vec2;
use std::{collections::BTreeMap, ops::Range};

const WIDTH: usize = 8;
const ROWS: usize = 4;
const MAX_EDGES: usize = 32 * 1024 * 1024 / size_of::<[f32; 4]>();

#[derive(Default)]
struct Bin {
    edges: Vec<[f32; 4]>,
    delta: [f32; ROWS],
}

impl FrameData {
    pub(super) fn area_fill(
        &mut self,
        shape: &Geometry,
        fill: &PreparedFill,
        region: Region,
    ) -> Result<Range<u32>, String> {
        let start = self.indices.len() as u32;
        let inverse = shape.transform.inverse();
        if !inverse.is_finite() {
            return Ok(start..start);
        }
        let origin = gpu::u32_vec2(region.origin);
        let size = gpu::u32_vec2(region.size);
        let mut strips = BTreeMap::new();
        let mut remaining = MAX_EDGES - self.edges.len();
        for &[ax, ay, bx, by] in fill.edges.iter() {
            let a = shape.transform.transform_point2(Vec2::new(ax, ay)) - origin;
            let b = shape.transform.transform_point2(Vec2::new(bx, by)) - origin;
            if a.y == b.y || a.x.max(b.x) <= 0. {
                continue;
            }
            let first = a.y.min(b.y).max(0.) as usize / ROWS;
            let end = (a.y.max(b.y).min(size.y).ceil() as usize).div_ceil(ROWS);
            for row in first..end {
                let top = (row * ROWS) as f32;
                let x_at = |y: f32| a.x + ((y - a.y) / (b.y - a.y)).clamp(0., 1.) * (b.x - a.x);
                let x0 = x_at(top);
                let x1 = x_at(top + ROWS as f32);
                let left = x0.min(x1).clamp(0., size.x) as usize / WIDTH;
                let right = (x0.max(x1).clamp(0., size.x).ceil() as usize).div_ceil(WIDTH);
                let bins = strips
                    .entry(row)
                    .or_insert_with(BTreeMap::<usize, Bin>::new);
                remaining = remaining
                    .checked_sub(right.saturating_sub(left) + 1)
                    .ok_or("Ika outline exceeds frame edge budget")?;
                for x in left..right {
                    bins.entry(x).or_default().edges.push([a.x, a.y, b.x, b.y]);
                }
                // Edges to the right contribute their full signed height.
                let bin = bins.entry(left).or_default();
                for (i, delta) in bin.delta.iter_mut().enumerate() {
                    let y = top + i as f32;
                    *delta += (b.y - y).clamp(0., 1.) - (a.y - y).clamp(0., 1.);
                }
            }
        }
        let draw = self.push_paint(shape, None, region, if fill.even_odd { 10 } else { 9 });
        let mut emit = |row: usize,
                        span: Range<usize>,
                        winding: [f32; ROWS],
                        edges: &[[f32; 4]]|
         -> Result<(), String> {
            if self.edges.len() + edges.len() + 1 > MAX_EDGES {
                return Err("Ika outline exceeds frame edge budget".into());
            }
            let uv = [self.edges.len() as f32, edges.len() as f32];
            self.edges.push(winding);
            self.edges.extend_from_slice(edges);
            let offset = Vec2::new(span.start as f32, (row * ROWS) as f32);
            let extent = Vec2::new(span.len() as f32, ROWS as f32);
            let vertices = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y].map(|corner| {
                let point = offset + corner * extent;
                let pos = point / gpu::u32_vec2(region.size);
                Vertex {
                    position: [pos.x * 2. - 1., 1. - pos.y * 2., 0.],
                    local: inverse
                        .transform_point2(point + gpu::u32_vec2(region.origin))
                        .to_array(),
                    uv,
                    draw,
                    normal: [0; 4],
                }
            });
            self.mesh(vertices, &gpu::QUAD_INDICES)?;
            Ok(())
        };
        for (row, bins) in strips {
            let mut winding = [0.; ROWS];
            let mut right = region.size[0] as usize;
            for (column, bin) in bins.into_iter().rev() {
                let left = column * WIDTH;
                if left < right {
                    let gap = (left + WIDTH).min(right);
                    if gap < right && winding.iter().any(|&v| v != 0.) {
                        emit(row, gap..right, winding, &[])?;
                    }
                    emit(row, left..gap, winding, &bin.edges)?;
                }
                for (value, delta) in winding.iter_mut().zip(bin.delta) {
                    *value += delta;
                }
                right = left;
            }
            if right > 0 && winding.iter().any(|&v| v.abs() > 0.001) {
                emit(row, 0..right, winding, &[])?;
            }
        }
        Ok(start..self.indices.len() as u32)
    }
}
