//! SAM2.1 single-object video tracking. The seed is shared across both
//! directions and only the recent memory window lives on the device.
use anyhow::{Context, Result, ensure};
use shrimply_inference::{Gpu, Storage, Tensor};
use std::{fs::File, path::Path};
mod decoder;
mod math;
mod memory;
mod vision;

// Measured on Hiera Tiny through Large. The pool is released between archives.
const TRACKING_SCRATCH_BYTES: usize = 896 * 1024 * 1024;
const GRID: usize = 64 * 64;
const MAX_RECENT_POINTERS: usize = 15;
type Point = (f32, f32, usize);

pub struct Sam2 {
    g: Gpu,
    config: vision::Backbone,
    position: math::Position,
    output_tokens: Tensor,
    history: memory::History,
}

fn norm_layer(g: &Gpu, x: &Tensor, key: &str) -> Tensor {
    g.normalize(x, key, false, 1e-6, x.cols())
}

impl Sam2 {
    pub fn new(device: i32, cache: &Path, config: &Path, weights: &Path) -> Result<Self> {
        let mut metadata: serde_json::Value = serde_json::from_reader(File::open(config)?)?;
        ensure!(
            metadata["model_type"] == "sam2_video" && metadata["image_size"] == 1024,
            "unsupported SAM2 configuration"
        );
        let config = serde_json::from_value(metadata["vision_config"]["backbone_config"].take())?;
        let mut g = Gpu::new(device, cache)?;
        g.load_with(weights, "", |key, _| {
            if key.ends_with("positional_embedding") {
                Storage::Mapped
            } else {
                Storage::Device
            }
        })?;
        g.pack_image_filters(|k| {
            k.starts_with("vision_encoder.backbone.patch_embed.")
                || (k.starts_with("memory_encoder.")
                    && !k.ends_with("mask_downsampler.layers.0.conv.weight"))
        });
        for i in 0..2 {
            g.compose_linear(
                &format!("sam.high_res.{i}"),
                &format!("vision_encoder.neck.convs.{}", 3 - i),
                &format!("mask_decoder.conv_s{i}"),
            );
        }
        let output_tokens = g.cat(
            &g.cat(
                g.weight("mask_decoder.obj_score_token.weight"),
                g.weight("mask_decoder.iou_token.weight"),
            ),
            g.weight("mask_decoder.mask_tokens.weight"),
        );
        let position = math::Position::new(&g);
        Ok(Self {
            g,
            config,
            position,
            output_tokens,
            history: Default::default(),
        })
    }

    pub fn frame(
        &mut self,
        rgb: &[u8],
        points: &[Point],
        rewind: bool,
        terminal: bool,
    ) -> Result<Vec<u8>> {
        ensure!(rgb.len() == 1024 * 1024 * 3, "invalid SAM2 RGB frame");
        ensure!(
            points
                .iter()
                .all(|&(x, y, id)| (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) && id < 4),
            "invalid SAM2 prompt"
        );
        if rewind {
            self.history.rewind();
        }
        let seed = !points.is_empty();
        let features = self.features(rgb);
        let x = &features[2];
        let conditioned = if seed {
            self.g.add(x, self.g.weight("no_memory_embedding"))
        } else {
            self.condition(x)?
        };
        let mask = self.decode(&features, &conditioned, points);
        let logits = mask.logits.clone();
        if !terminal {
            self.remember(x, mask, seed);
        }
        let output = self.g.sam_pack(&logits)?;
        self.g.trim_scratch(TRACKING_SCRATCH_BYTES);
        Ok(output)
    }
    pub fn reset(&mut self) {
        self.history = Default::default();
        self.g.trim_scratch(0);
    }
}
