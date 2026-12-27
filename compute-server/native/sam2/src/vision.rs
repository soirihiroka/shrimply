use super::*;

#[derive(serde::Deserialize)]
pub(super) struct Backbone {
    blocks_per_stage: [usize; 4],
    window_size_per_stage: [usize; 4],
    global_attention_blocks: Box<[usize]>,
    num_attention_heads_per_stage: [usize; 4],
}

impl Sam2 {
    fn block(&self, x: Tensor, side: usize, stage: usize, block: usize, down: bool) -> Tensor {
        let g = &self.g;
        let key = format!("vision_encoder.backbone.blocks.{block}");
        let norm = norm_layer(g, &x, &format!("{key}.layer_norm1"));
        let residual = if down {
            g.hiera_pool(&g.linear(&norm, &format!("{key}.proj")), side)
        } else {
            x
        };
        // A transition attends in the previous stage's windows and pools only Q.
        let window = if self.config.global_attention_blocks.contains(&block) {
            side
        } else {
            self.config.window_size_per_stage[stage - usize::from(down)]
        };
        let x = if window == side {
            norm
        } else {
            g.hiera_windows(&norm, side, window, false)
        };
        let heads = self.config.num_attention_heads_per_stage[stage];
        let y = g.hiera_attention(&x, &format!("{key}.attn.qkv"), window, heads, down);
        drop(x);
        let mut y = g.linear(&y, &format!("{key}.attn.proj"));
        if window != side {
            let stride = if down { 2 } else { 1 };
            y = g.hiera_windows(&y, side / stride, window / stride, true);
        }
        let x = g.add(&residual, &y);
        drop((residual, y));
        let y = norm_layer(g, &x, &format!("{key}.layer_norm2"));
        let y = g.hiera_linear(&y, &format!("{key}.mlp.proj_in"), None);
        g.hiera_linear(&y, &format!("{key}.mlp.proj_out"), Some(&x))
    }

    pub(super) fn features(&self, rgb: &[u8]) -> [Tensor; 3] {
        let g = &self.g;
        let patch = g.image_conv(
            &g.sam_rgb(rgb),
            "vision_encoder.backbone.patch_embed.projection",
            1024,
            1,
            [4, 4],
        );
        let mut x = g.add(&patch, &self.position.patch);
        drop(patch);
        let mut block = 0;
        let mut side = 256;
        let mut features = Vec::with_capacity(3);
        for (stage, count) in self.config.blocks_per_stage.into_iter().enumerate() {
            for i in 0..count {
                let down = stage > 0 && i == 0;
                x = self.block(x, side, stage, block, down);
                if down {
                    side /= 2;
                }
                block += 1;
            }
            match stage {
                0 | 1 => features.push(g.linear(&x, &format!("sam.high_res.{stage}"))),
                2 => features.push(g.linear(&x, "vision_encoder.neck.convs.1")),
                _ => {
                    let lateral = g.linear(&x, "vision_encoder.neck.convs.0");
                    features[2] = g.add(&features[2], &g.nearest(&lateral, side, 2));
                }
            }
        }
        features.try_into().ok().unwrap()
    }
}
