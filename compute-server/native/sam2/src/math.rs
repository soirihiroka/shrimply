use super::*;
use std::f32::consts::TAU;

pub(super) struct Position {
    pub patch: Tensor,
    pub image: Tensor,
    pub vision: Tensor,
    pub memory: Tensor,
    pub rotary: Tensor,
    point_projection: Box<[f32]>,
}

fn frequency(pair: usize, count: usize) -> f32 {
    1.0 / 10000f32.powf(pair as f32 / count as f32)
}

// SAM2 uses three distinct position encodings. The mask decoder takes
// random Fourier features, the memory encoder uses sine grids and the
// temporal attention layers rotate pairs along each spatial axis.
fn fourier(out: &mut Vec<f32>, projection: &[f32], x: f32, y: f32) {
    let offset = out.len();
    out.resize(offset + 256, 0.);
    for i in 0..128 {
        let angle = TAU * ((x * 2. - 1.) * projection[i] + (y * 2. - 1.) * projection[i + 128]);
        (out[offset + i], out[offset + i + 128]) = angle.sin_cos();
    }
}

fn grid(g: &Gpu, dim: usize, rotary: bool) -> Tensor {
    let mut values = Vec::with_capacity(GRID * dim);
    let rates: Vec<_> = (0..dim / 4).map(|i| frequency(i, dim / 4)).collect();
    for t in 0..GRID {
        let (x, y) = ((t % 64) as f32, (t / 64) as f32);
        for a in if rotary { [x, y] } else { [y, x] } {
            let a = if rotary { a } else { (a + 1.) * (TAU / 64.) };
            for rate in &rates {
                let (sin, cos) = (a * rate).sin_cos();
                values.extend(if rotary { [cos, sin] } else { [sin, cos] });
            }
        }
    }
    g.upload(&values, dim)
}

impl Position {
    pub fn new(g: &Gpu) -> Self {
        let projection = g.mapped_weight("shared_image_embedding.positional_embedding");
        let mut image = Vec::with_capacity(GRID * 256);
        for t in 0..GRID {
            fourier(
                &mut image,
                projection,
                ((t % 64) as f32 + 0.5) / 64.,
                ((t / 64) as f32 + 0.5) / 64.,
            );
        }
        Self {
            patch: g.hiera_position(
                "vision_encoder.backbone.pos_embed",
                "vision_encoder.backbone.pos_embed_window",
            ),
            image: g.upload(&image, 256),
            vision: grid(g, 256, false),
            memory: grid(g, 64, false),
            rotary: grid(g, 256, true),
            point_projection: g
                .mapped_weight("prompt_encoder.shared_embedding.positional_embedding")
                .into(),
        }
    }

    pub fn prompts(&self, g: &Gpu, points: &[Point]) -> Tensor {
        let pad = g.weight("prompt_encoder.not_a_point_embed.weight");
        if points.is_empty() {
            return g.cat(pad, pad);
        }
        let mut embedding = Vec::with_capacity(points.len() * 256);
        let mut labels = Vec::with_capacity(points.len());
        for &(x, y, label) in points {
            fourier(
                &mut embedding,
                &self.point_projection,
                x + 0.5 / 1024.,
                y + 0.5 / 1024.,
            );
            labels.push(label);
        }
        let offsets = g.gather(g.weight("prompt_encoder.point_embed.weight"), &labels);
        g.cat(&g.add(&g.upload(&embedding, 256), &offsets), pad)
    }
}

pub(super) fn pointer_positions(g: &Gpu, age: usize, history: usize) -> Tensor {
    let pos = g.linear(
        &g.sam_pointer_time(age, history, MAX_RECENT_POINTERS),
        "temporal_positional_encoding_projection_layer",
    );
    g.repeat_rows(&pos, pos.rows() * 4, 4)
}
