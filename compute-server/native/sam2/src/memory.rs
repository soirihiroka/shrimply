use super::*;
use decoder::Mask;
use shrimply_inference::Activation::{Bfloat, Gelu, Relu};
use std::collections::VecDeque;

const MAX_RECENT_MASKS: usize = 6;

struct Entry {
    mask: Tensor,
    pointer: Tensor,
}

#[derive(Default)]
pub(super) struct History {
    seed: Option<Entry>,
    masks: VecDeque<Tensor>,
    pointers: VecDeque<Tensor>,
    age: usize,
}

impl History {
    pub fn rewind(&mut self) {
        self.age = 0;
        self.masks.clear();
        self.pointers.clear();
    }
    fn push(&mut self, entry: Entry, seed: bool) {
        if seed {
            self.rewind();
            self.seed = Some(entry);
        } else {
            self.masks.push_front(entry.mask);
            self.pointers.push_front(entry.pointer);
            self.masks.truncate(MAX_RECENT_MASKS);
            self.pointers.truncate(MAX_RECENT_POINTERS);
            self.age += 1;
        }
    }
    fn inputs(&self, g: &Gpu, pos: &Tensor) -> Result<(Tensor, Tensor)> {
        let seed = self.seed.as_ref().context("missing SAM2 seed")?;
        let count = self.pointers.len();
        let rows = (1 + self.masks.len()) * GRID;
        let memory = g.zeros(rows + 4 * (1 + count), 64);
        let position = g.zeros(memory.rows(), 64);
        let temporal = g.weight("memory_temporal_positional_encoding");
        // Keep the conditioning frame first, then chronological spatial
        // memories. Pointers follow in order of increasing distance.
        let frames = std::iter::once((MAX_RECENT_MASKS, &seed.mask))
            .chain(self.masks.iter().enumerate().rev());
        for (i, (offset, mask)) in frames.enumerate() {
            memory.slice(i * GRID, GRID).copy(mask);
            position
                .slice(i * GRID, GRID)
                .copy(&g.add(pos, &temporal.slice(offset, 1)));
        }
        for (i, pointer) in std::iter::once(&seed.pointer)
            .chain(&self.pointers)
            .enumerate()
        {
            memory.slice(rows + i * 4, 4).copy(pointer);
        }
        position
            .slice(rows, 4 * (count + 1))
            .copy(&math::pointer_positions(g, self.age + 1, count));
        Ok((memory, position))
    }
}

impl Sam2 {
    pub(super) fn condition(&self, x: &Tensor) -> Result<Tensor> {
        let g = &self.g;
        let (memory, pos) = self.history.inputs(g, &self.position.memory)?;
        let keys = g.add(&memory, &pos);
        let mut x = g.add_scaled(x, &self.position.vision, 0.1);
        for i in 0..4 {
            let key = format!("memory_attention.layers.{i}");
            let norm = |x: &Tensor, n| g.ln(x, &format!("{key}.layer_norm{n}"));
            let attention = |kind: &str, q: &Tensor, k: &Tensor, v: &Tensor| {
                let project = |x, name: &str| g.linear(x, &format!("{key}.{kind}.{name}_proj"));
                let rotate = |x, name| g.spatial_rope(&project(x, name), &self.position.rotary);
                let y = g.dense_attention(&rotate(q, "q"), &rotate(k, "k"), &project(v, "v"), 1, 1);
                project(&y, "o")
            };
            let q = norm(&x, 1);
            x = g.add(&x, &attention("self_attn", &q, &q, &q));
            x = g.add(
                &x,
                &attention("cross_attn_image", &norm(&x, 2), &keys, &memory),
            );
            let hidden = g.act(&g.linear(&norm(&x, 3), &format!("{key}.linear1")), Relu);
            x = g.add(&x, &g.linear(&hidden, &format!("{key}.linear2")));
        }
        Ok(g.ln(&x, "memory_attention.layer_norm"))
    }

    pub(super) fn remember(&mut self, x: &Tensor, mask: Mask, seed: bool) {
        let g = &self.g;
        let mut y = g.sam_mask(&mask.logits, seed);
        for i in 0..4 {
            let key = format!("memory_encoder.mask_downsampler.layers.{i}");
            y = g.image_conv(&y, &format!("{key}.conv"), 1024 >> i, 1, [2, 2]);
            y = g.act(&norm_layer(g, &y, &format!("{key}.layer_norm")), Gelu);
        }
        let mut x = g.add(
            &g.linear(x, "memory_encoder.feature_projection"),
            &g.linear(&y, "memory_encoder.mask_downsampler.final_conv"),
        );
        for i in 0..2 {
            let key = format!("memory_encoder.memory_fuser.layers.{i}");
            let y = g.image_conv(&x, &format!("{key}.depthwise_conv"), 64, 1, [1, 1]);
            let y = norm_layer(g, &y, &format!("{key}.layer_norm"));
            let y = g.act(&g.linear(&y, &format!("{key}.pointwise_conv1")), Gelu);
            let y = g.linear(&y, &format!("{key}.pointwise_conv2"));
            x = g.add(&x, &g.mul(&y, g.weight(&format!("{key}.scale"))));
        }
        let y = g.sam_visible(
            &g.linear(&x, "memory_encoder.projection"),
            &mask.score,
            Some(g.weight("occlusion_spatial_embedding_parameter")),
        );
        // Match the BF16 memory write in SAM2, even for FP32 inference.
        self.history.push(
            Entry {
                mask: g.act(&y, Bfloat),
                pointer: mask.pointer,
            },
            seed,
        );
    }
}
