use super::*;

// DINOv2 resamples the 37x37 learned grid vertically for cropped frames.
// This is PyTorch's antialiased bicubic filter with boundary renormalization.
pub fn position(g: &Gpu, height: usize) -> Tensor {
    let pos = g.weight("aggregator.patch_embed.pos_embed").view(1024);
    let grid = pos.slice(1, 37 * 37);
    if height == 37 {
        return grid;
    }
    let scale = 37. / height as f32;
    let mut filter = Vec::with_capacity(height * 37);
    for y in 0..height {
        let start = filter.len();
        for j in 0..37 {
            let x = ((j as f32 + 0.5) / scale - (y as f32 + 0.5)).abs();
            filter.push(if x < 1. {
                (1.5 * x - 2.5) * x * x + 1.
            } else if x < 2. {
                ((-0.5 * x + 2.5) * x - 4.) * x + 2.
            } else {
                0.
            });
        }
        let sum: f32 = filter[start..].iter().sum();
        for v in &mut filter[start..] {
            *v /= sum;
        }
    }
    g.mm(&g.upload(&filter, 37), &g.swap(&grid, 37, 37 * 1024, 1))
        .view(1024)
}

pub fn rotary(g: &Gpu, patches: usize) -> Tensor {
    let mut table = Vec::with_capacity((patches + 5) * 64);
    for i in 0..patches + 5 {
        let positions = if i < 5 {
            [0, 0]
        } else {
            [(i - 5) / 37 + 1, (i - 5) % 37 + 1]
        };
        for t in positions {
            let start = table.len();
            table.resize(start + 32, 0.);
            for j in 0..16 {
                let phase = t as f32 * 100f32.powf(-(j as f32) / 16.);
                (table[start + j + 16], table[start + j]) = phase.sin_cos();
            }
        }
    }
    g.upload(&table, 64)
}

// The loop-closure score uses attention in the opposite direction to
// the feature update. Only first-image patch keys participate.
pub fn similarity(g: &Gpu, q: &Tensor, k: &Tensor) -> f32 {
    let n = q.rows() / 2;
    let k = k.slice(5, n - 5);
    let mut mean = g.zeros(n - 5, q.rows());
    for h in 0..16 {
        let score = g.mm(&g.cols(&k, h * 64, 64), &g.cols(q, h * 64, 64));
        mean = g.add_scaled(&mean, &g.softmax(&g.scale(&score, 0.125)), 1. / 16.);
    }
    let mut ratios = g.match_ratios(&mean);
    ratios.sort_unstable_by(f32::total_cmp);
    let lower = (n - 1) * 3 / 4;
    let higher = ((n - 1) * 3).div_ceil(4);
    let first = if ratios[lower] == ratios[higher] {
        ratios.partition_point(|&x| x < ratios[lower])
    } else {
        higher
    };
    ratios[first..].iter().sum::<f32>() / (n - first) as f32
}
