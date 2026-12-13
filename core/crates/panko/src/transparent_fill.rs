// Gap closing follows the endpoint pairing described by Fourey, Tschumperle, and Revoy:
// https://gmic.eu/publications/vmv18.pdf
// and GIMP's GPL-3.0-or-later line-art bucket-fill implementation:
// https://gitlab.gnome.org/GNOME/gimp/-/blob/master/app/core/gimplineart.c

use std::{collections::HashMap, sync::LazyLock};

use crate::{Color, IVec2, Oklab, Vec2};

const MINIMUM_LINE_AREA: usize = 5;
const NORMAL_ESTIMATE_DISTANCE: usize = 5;
const ENDPOINT_RATE: f32 = 0.85;
const MAXIMUM_SPLINE_ANGLE_COS: f32 = 0.0;
const ENDPOINT_CONNECTIVITY: i32 = 2;
const SPLINE_ROUNDNESS: f32 = 1.0;
const SIGNIFICANT_CREATED_AREA: usize = 4;
const MINIMUM_ENDPOINT_BUCKET_SIZE: usize = 16;
const COLOR_QUANTIZATION_BITS: usize = 6;
const COLOR_QUANTIZATION_SHIFT: usize = u8::BITS as usize - COLOR_QUANTIZATION_BITS;
const COLOR_LEVELS: usize = 1 << COLOR_QUANTIZATION_BITS;

static OKLAB_LOOKUP: LazyLock<Box<[Oklab]>> = LazyLock::new(|| {
    let half_step = 1 << COLOR_QUANTIZATION_SHIFT.saturating_sub(1);
    let level =
        |v: usize| ((v << COLOR_QUANTIZATION_SHIFT) + half_step).min(u8::MAX as usize) as u8;
    (0..COLOR_LEVELS.pow(3))
        .map(|i| {
            let r = i / (COLOR_LEVELS * COLOR_LEVELS);
            let g = (i / COLOR_LEVELS) % COLOR_LEVELS;
            let b = i % COLOR_LEVELS;
            Color::<u8>::from_rgb(level(r), level(g), level(b)).to_oklab()
        })
        .collect()
});

#[derive(Clone, Copy)]
struct Grid {
    width: usize,
    height: usize,
}

impl Grid {
    #[inline]
    fn index(self, pos: IVec2) -> Option<usize> {
        (pos.x >= 0
            && pos.y >= 0
            && (pos.x as usize) < self.width
            && (pos.y as usize) < self.height)
            .then_some(pos.y as usize * self.width + pos.x as usize)
    }

    #[inline]
    fn pos(self, index: usize) -> IVec2 {
        IVec2::new((index % self.width) as i32, (index / self.width) as i32)
    }

    #[inline]
    fn is_interior(self, index: usize) -> bool {
        let (x, y) = (index % self.width, index / self.width);
        x > 0 && x + 1 < self.width && y > 0 && y + 1 < self.height
    }

    fn neighbors8(self, index: usize, mut visit: impl FnMut(usize)) {
        let pos = self.pos(index);
        for dy in -1..=1 {
            for dx in -1..=1 {
                if (dx != 0 || dy != 0)
                    && let Some(neighbor) = self.index(pos + IVec2::new(dx, dy))
                {
                    visit(neighbor);
                }
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Endpoint {
    index: usize,
    pos: IVec2,
    outward: Vec2,
}

pub fn transparent_fill_mask(
    rgba: &[u8],
    width: u32,
    height: u32,
    seeds: &[(u32, u32)],
    tolerance: f32,
    maximum_gap: u32,
) -> Result<Vec<u8>, String> {
    let grid = Grid {
        width: usize::try_from(width).map_err(|_| "transparent fill width is too large")?,
        height: usize::try_from(height).map_err(|_| "transparent fill height is too large")?,
    };
    let pixels = grid
        .width
        .checked_mul(grid.height)
        .ok_or("transparent fill dimensions overflow")?;
    if rgba.len() != pixels.saturating_mul(4) {
        return Err("transparent fill RGBA frame has the wrong length".to_string());
    }
    let stride = grid.width.div_ceil(8);
    let mut selected = vec![0_u8; stride.saturating_mul(grid.height)];
    if grid.width == 0 || grid.height == 0 {
        return Ok(selected);
    }
    let tolerance = tolerance.clamp(0.0, 1.0);
    let tolerance_squared = tolerance * tolerance;
    let mut barrier = vec![0_u8; pixels];
    let mut visited = vec![0_u8; pixels];
    let mut flood_stack = Vec::with_capacity(4096);
    for &(seed_x, seed_y) in seeds {
        let seed_index = (seed_y as usize).min(grid.height - 1) * grid.width
            + (seed_x as usize).min(grid.width - 1);
        if rgba[seed_index * 4 + 3] == 0 {
            continue;
        }
        let seed = quantized_oklab(&rgba[seed_index * 4..]);
        for (cell, pixel) in barrier.iter_mut().zip(rgba.as_chunks::<4>().0) {
            let color = quantized_oklab(pixel);
            let (dl, da, db) = (color.l - seed.l, color.a - seed.a, color.b - seed.b);
            *cell = u8::from(dl * dl + da * da + db * db > tolerance_squared);
        }
        if maximum_gap > 0 {
            close_line_art_gaps(&mut barrier, grid, maximum_gap as usize);
        }
        if barrier[seed_index] != 0 {
            continue;
        }
        visited.fill(0);
        flood_stack.clear();
        flood_into(
            &barrier,
            grid.width,
            seed_index,
            &mut selected,
            stride,
            &mut visited,
            &mut flood_stack,
        );
    }
    Ok(selected)
}

#[inline]
fn quantized_oklab(pixel: &[u8]) -> Oklab {
    let q = |c: u8| c as usize >> COLOR_QUANTIZATION_SHIFT;
    OKLAB_LOOKUP[(q(pixel[0]) * COLOR_LEVELS + q(pixel[1])) * COLOR_LEVELS + q(pixel[2])]
}

fn close_line_art_gaps(barrier: &mut [u8], grid: Grid, maximum_gap: usize) {
    remove_small_components(barrier, grid);
    let mut skeleton = barrier.to_vec();
    thin(&mut skeleton, grid.width, grid.height);
    let endpoints = endpoints(&skeleton, grid);
    let bucket_size = maximum_gap.max(MINIMUM_ENDPOINT_BUCKET_SIZE);
    let bucket_of = |pos: IVec2| (pos.x as usize / bucket_size, pos.y as usize / bucket_size);
    let mut buckets: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (index, endpoint) in endpoints.iter().enumerate() {
        buckets
            .entry(bucket_of(endpoint.pos))
            .or_default()
            .push(index);
    }
    let mut pairs = Vec::new();
    for (left, &a) in endpoints.iter().enumerate() {
        let (bx, by) = bucket_of(a.pos);
        for ny in by.saturating_sub(1)..=by.saturating_add(1) {
            for nx in bx.saturating_sub(1)..=bx.saturating_add(1) {
                for &right in buckets
                    .get(&(nx, ny))
                    .into_iter()
                    .flatten()
                    .filter(|&&right| right > left)
                {
                    let b = endpoints[right];
                    let delta = (b.pos - a.pos).as_vec2();
                    let distance = delta.length();
                    if distance > maximum_gap as f32 || distance < ENDPOINT_CONNECTIVITY as f32 {
                        continue;
                    }
                    let direction = delta / distance;
                    let (facing_a, facing_b) =
                        (a.outward.dot(direction), -b.outward.dot(direction));
                    if facing_a >= MAXIMUM_SPLINE_ANGLE_COS && facing_b >= MAXIMUM_SPLINE_ANGLE_COS
                    {
                        pairs.push((
                            distance / (ENDPOINT_RATE + facing_a + facing_b),
                            left,
                            right,
                        ));
                    }
                }
            }
        }
    }
    pairs.sort_by(|l, r| {
        l.0.total_cmp(&r.0)
            .then_with(|| l.1.cmp(&r.1))
            .then_with(|| l.2.cmp(&r.2))
    });
    let mut used = vec![false; endpoints.len()];
    for (_, left, right) in pairs {
        if used[left] || used[right] {
            continue;
        }
        let (a, b) = (endpoints[left], endpoints[right]);
        let bridge = spline(a, b);
        if bridge.len() < SIGNIFICANT_CREATED_AREA
            || intersects_barrier(&bridge, barrier, grid, a.index, b.index)
        {
            continue;
        }
        for pos in bridge {
            if let Some(index) = grid.index(pos) {
                barrier[index] = 1;
            }
        }
        (used[left], used[right]) = (true, true);
    }
    for (index, endpoint) in endpoints.into_iter().enumerate() {
        if !used[index] {
            extend_endpoint(barrier, grid, endpoint, maximum_gap);
        }
    }
}

fn remove_small_components(barrier: &mut [u8], grid: Grid) {
    let mut visited = vec![0_u8; barrier.len()];
    let (mut component, mut stack) = (Vec::new(), Vec::new());
    for start in 0..barrier.len() {
        if barrier[start] == 0 || visited[start] != 0 {
            continue;
        }
        component.clear();
        stack.push(start);
        visited[start] = 1;
        while let Some(index) = stack.pop() {
            component.push(index);
            grid.neighbors8(index, |neighbor| {
                if barrier[neighbor] != 0 && visited[neighbor] == 0 {
                    visited[neighbor] = 1;
                    stack.push(neighbor);
                }
            });
        }
        if component.len() < MINIMUM_LINE_AREA {
            for &index in &component {
                barrier[index] = 0;
            }
        }
    }
}

fn thin(image: &mut [u8], width: usize, height: usize) {
    let grid = Grid { width, height };
    if width < 3 || height < 3 {
        return;
    }
    let mut active: Vec<_> = (1..height - 1)
        .flat_map(|y| (1..width - 1).map(move |x| y * width + x))
        .filter(|&index| image[index] != 0)
        .collect();
    let (mut candidates, mut first_removed, mut second_removed) =
        (Vec::new(), Vec::new(), Vec::new());
    let mut marks = vec![0_u8; image.len()];
    let mut generation = 0_u8;
    let next_mark = |generation: &mut u8, marks: &mut [u8]| {
        *generation = generation.wrapping_add(1);
        if *generation == 0 {
            marks.fill(0);
            *generation = 1;
        }
        *generation
    };
    let push_neighbors = |index, image: &[u8], out: &mut Vec<usize>, marks: &mut [u8], mark| {
        grid.neighbors8(index, |neighbor| {
            if grid.is_interior(neighbor) && image[neighbor] != 0 && marks[neighbor] != mark {
                marks[neighbor] = mark;
                out.push(neighbor);
            }
        });
    };
    let apply_pass = |image: &mut [u8], source: &[usize], second_pass, removed: &mut Vec<usize>| {
        removed.clear();
        for &index in source {
            if image[index] != 0 && thinning_candidate(image, width, index, second_pass) {
                removed.push(index);
            }
        }
        for &index in removed.iter() {
            image[index] = 0;
        }
    };
    loop {
        apply_pass(image, &active, false, &mut first_removed);

        let mark = next_mark(&mut generation, &mut marks);
        candidates.clear();
        for &index in &active {
            if image[index] != 0 && marks[index] != mark {
                marks[index] = mark;
                candidates.push(index);
            }
        }
        for &index in &first_removed {
            push_neighbors(index, image, &mut candidates, &mut marks, mark);
        }
        apply_pass(image, &candidates, true, &mut second_removed);
        if first_removed.is_empty() && second_removed.is_empty() {
            break;
        }

        let mark = next_mark(&mut generation, &mut marks);
        active.clear();
        for &index in first_removed.iter().chain(&second_removed) {
            push_neighbors(index, image, &mut active, &mut marks, mark);
        }
    }
}

fn thinning_candidate(image: &[u8], width: usize, index: usize, second_pass: bool) -> bool {
    let p = neighbors_clockwise(image, width, index % width, index / width);
    let count = p.iter().filter(|&&value| value != 0).count();
    let transitions = (0..8).filter(|&i| p[i] == 0 && p[(i + 1) % 8] != 0).count();
    let clear = if second_pass {
        p[0] == 0 || p[6] == 0 || (p[2] == 0 && p[4] == 0)
    } else {
        p[2] == 0 || p[4] == 0 || (p[0] == 0 && p[6] == 0)
    };
    (2..=6).contains(&count) && transitions == 1 && clear
}

fn endpoints(skeleton: &[u8], grid: Grid) -> Vec<Endpoint> {
    let mut result = Vec::new();
    for (index, &value) in skeleton.iter().enumerate() {
        if value == 0 {
            continue;
        }
        let (mut count, mut first_neighbor) = (0, 0);
        grid.neighbors8(index, |neighbor| {
            if skeleton[neighbor] != 0 {
                if count == 0 {
                    first_neighbor = neighbor;
                }
                count += 1;
            }
        });
        if count != 1 {
            continue;
        }
        let (mut previous, mut current) = (index, first_neighbor);
        for _ in 1..NORMAL_ESTIMATE_DISTANCE {
            let mut next = None;
            grid.neighbors8(current, |neighbor| {
                if skeleton[neighbor] != 0 && neighbor != previous && next.is_none() {
                    next = Some(neighbor);
                }
            });
            let Some(next) = next else { break };
            (previous, current) = (current, next);
        }
        let pos = grid.pos(index);
        let delta = (pos - grid.pos(current)).as_vec2();
        let outward = delta / delta.length().max(f32::EPSILON);
        result.push(Endpoint {
            index,
            pos,
            outward,
        });
    }
    result
}

fn spline(a: Endpoint, b: Endpoint) -> Vec<IVec2> {
    let (pa, pb) = (a.pos.as_vec2(), b.pos.as_vec2());
    let distance = pa.distance(pb);
    let ctrl_dist = distance * 0.5 * SPLINE_ROUNDNESS;
    let (a_ctrl, b_ctrl) = (pa + a.outward * ctrl_dist, pb + b.outward * ctrl_dist);
    let steps = distance.ceil().max(1.0) as usize;
    let mut result = Vec::with_capacity(steps + 1);
    for step in 0..=steps {
        let t = step as f32 / steps as f32;
        let u = 1.0 - t;
        let p = pa * u.powi(3)
            + a_ctrl * (3.0 * u * u * t)
            + b_ctrl * (3.0 * u * t * t)
            + pb * t.powi(3);
        let point = p.round().as_ivec2();
        if result.last().copied() != Some(point) {
            result.push(point);
        }
    }
    result
}

fn intersects_barrier(
    bridge: &[IVec2],
    barrier: &[u8],
    grid: Grid,
    start: usize,
    end: usize,
) -> bool {
    let skip = ENDPOINT_CONNECTIVITY as usize;
    bridge
        .iter()
        .skip(skip)
        .take(bridge.len().saturating_sub(skip * 2))
        .any(|&pos| match grid.index(pos) {
            Some(index) => index != start && index != end && barrier[index] != 0,
            None => true,
        })
}

fn extend_endpoint(barrier: &mut [u8], grid: Grid, endpoint: Endpoint, maximum_gap: usize) {
    let mut pending = Vec::new();
    for step in 1..=maximum_gap {
        let pos = (endpoint.pos.as_vec2() + endpoint.outward * step as f32)
            .round()
            .as_ivec2();
        let Some(index) = grid.index(pos) else {
            return;
        };
        if barrier[index] != 0 {
            if pending.len() >= SIGNIFICANT_CREATED_AREA {
                for index in pending {
                    barrier[index] = 1;
                }
            }
            return;
        }
        pending.push(index);
    }
}

fn flood_into(
    barrier: &[u8],
    width: usize,
    start: usize,
    selected: &mut [u8],
    stride: usize,
    visited: &mut [u8],
    stack: &mut Vec<usize>,
) {
    let height = barrier.len() / width;
    stack.push(start);
    while let Some(start) = stack.pop() {
        if barrier[start] != 0 || visited[start] != 0 {
            continue;
        }
        let y = start / width;
        let row = y * width;
        let mut x = start - row;
        while x > 0 && barrier[row + x - 1] == 0 && visited[row + x - 1] == 0 {
            x -= 1;
        }
        let (mut open_above, mut open_below) = (false, false);
        while x < width && barrier[row + x] == 0 && visited[row + x] == 0 {
            let index = row + x;
            visited[index] = 1;
            selected[y * stride + x / 8] |= 0x80 >> (x % 8);
            for (cond, neighbor, open_flag) in [
                (y > 0, index.wrapping_sub(width), &mut open_above),
                (y + 1 < height, index + width, &mut open_below),
            ] {
                if cond {
                    let open = barrier[neighbor] == 0 && visited[neighbor] == 0;
                    if open && !*open_flag {
                        stack.push(neighbor);
                    }
                    *open_flag = open;
                }
            }
            x += 1;
        }
    }
}

fn neighbors_clockwise(image: &[u8], width: usize, x: usize, y: usize) -> [u8; 8] {
    [
        image[(y - 1) * width + x],
        image[(y - 1) * width + x + 1],
        image[y * width + x + 1],
        image[(y + 1) * width + x + 1],
        image[(y + 1) * width + x],
        image[(y + 1) * width + x - 1],
        image[y * width + x - 1],
        image[(y - 1) * width + x - 1],
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::{flood_into, neighbors_clockwise, thin};

    #[test]
    fn active_thinning_matches_full_image_passes() {
        let mut random = 0x93d7_65a4_u32;
        for size in 3..40 {
            for density in [2_u32, 3, 5, 8] {
                let mut actual = Vec::with_capacity(size * size);
                for _ in 0..size * size {
                    random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    actual.push(u8::from(!random.is_multiple_of(density)));
                }
                let mut expected = actual.clone();
                thin_reference(&mut expected, size, size);
                thin(&mut actual, size, size);
                assert_eq!(actual, expected, "size {size}, density 1/{density}");
            }
        }
    }

    #[test]
    fn scanline_flood_matches_pixel_flood() {
        const WIDTH: usize = 79;
        const HEIGHT: usize = 53;
        let stride = WIDTH.div_ceil(8);
        let mut random = 0x3a1f_95c7_u32;
        for _ in 0..40 {
            let mut barrier = Vec::with_capacity(WIDTH * HEIGHT);
            for _ in 0..WIDTH * HEIGHT {
                random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                barrier.push(u8::from(random % 7 == 0));
            }
            let start = random as usize % barrier.len();
            barrier[start] = 0;
            let mut actual = vec![0; stride * HEIGHT];
            let mut visited = vec![0; barrier.len()];
            let mut stack = Vec::new();
            flood_into(
                &barrier,
                WIDTH,
                start,
                &mut actual,
                stride,
                &mut visited,
                &mut stack,
            );
            assert_eq!(actual, flood_reference(&barrier, WIDTH, HEIGHT, start));
        }
    }

    fn thin_reference(image: &mut [u8], width: usize, height: usize) {
        if width < 3 || height < 3 {
            return;
        }
        loop {
            let mut changed = false;
            for second_pass in [false, true] {
                let mut remove = Vec::new();
                for y in 1..height - 1 {
                    for x in 1..width - 1 {
                        let index = y * width + x;
                        if image[index] == 0 {
                            continue;
                        }
                        let p = neighbors_clockwise(image, width, x, y);
                        let count = p.iter().filter(|value| **value != 0).count();
                        let transitions = (0..8)
                            .filter(|i| p[*i] == 0 && p[(*i + 1) % 8] != 0)
                            .count();
                        let clear = if second_pass {
                            p[0] == 0 || p[6] == 0 || p[2] == 0 && p[4] == 0
                        } else {
                            p[2] == 0 || p[4] == 0 || p[0] == 0 && p[6] == 0
                        };
                        if (2..=6).contains(&count) && transitions == 1 && clear {
                            remove.push(index);
                        }
                    }
                }
                changed |= !remove.is_empty();
                for index in remove {
                    image[index] = 0;
                }
            }
            if !changed {
                break;
            }
        }
    }

    fn flood_reference(barrier: &[u8], width: usize, height: usize, start: usize) -> Vec<u8> {
        let stride = width.div_ceil(8);
        let mut selected = vec![0; stride * height];
        let mut visited = vec![false; barrier.len()];
        let mut queue = VecDeque::from([start]);
        visited[start] = true;
        while let Some(index) = queue.pop_front() {
            let x = index % width;
            let y = index / width;
            selected[y * stride + x / 8] |= 0x80 >> (x % 8);
            for neighbor in [
                x.checked_sub(1).map(|_| index - 1),
                (x + 1 < width).then_some(index + 1),
                y.checked_sub(1).map(|_| index - width),
                (y + 1 < height).then_some(index + width),
            ]
            .into_iter()
            .flatten()
            {
                if barrier[neighbor] == 0 && !visited[neighbor] {
                    visited[neighbor] = true;
                    queue.push_back(neighbor);
                }
            }
        }
        selected
    }
}
