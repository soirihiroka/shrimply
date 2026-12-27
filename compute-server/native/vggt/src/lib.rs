//! VGGT-1B inference used by the SLAM solver. Keep just the four depth
//! taps of the alternating-attention encoder and one submap at a time.
use anyhow::{Result, ensure};
use shrimply_inference::{
    Activation::{Gelu, Relu, Silu},
    Gpu, Tensor,
};
use std::path::Path;
mod depth;
mod math;

pub struct Vggt(Gpu);

pub struct Prediction {
    pub pose: Vec<f32>,
    pub depth: Vec<f32>,
    pub confidence: Vec<f32>,
    pub similarity: Option<f32>,
}

fn mlp(g: &Gpu, x: &Tensor, key: &str) -> Tensor {
    g.linear(
        &g.act(&g.linear(x, &format!("{key}.fc1")), Gelu),
        &format!("{key}.fc2"),
    )
}

impl Vggt {
    pub fn new(device: i32, cache: &Path, weights: &Path) -> Result<Self> {
        let mut g = Gpu::new(device, cache)?;
        g.load(weights, "")?;
        g.pack_image_filters(|key| {
            !matches!(
                key,
                "depth_head.resize_layers.0.weight" | "depth_head.resize_layers.1.weight"
            )
        });
        Ok(Self(g))
    }

    fn block(
        &self,
        x: &Tensor,
        key: &str,
        batch: usize,
        rotary: Option<&Tensor>,
        similarity: Option<&mut f32>,
    ) -> Tensor {
        let g = &self.0;
        let eps = if key.starts_with("aggregator.patch_embed.") {
            1e-6
        } else {
            1e-5
        };
        let norm = |x: &Tensor, i| g.normalize(x, &format!("{key}.norm{i}"), false, eps, x.cols());
        let residual = |x: &Tensor, y: &Tensor, i| {
            g.add(x, &g.mul(y, g.weight(&format!("{key}.ls{i}.gamma"))))
        };
        let qkv = g.linear(&norm(x, 1), &format!("{key}.attn.qkv"));
        let [q, k, v] = [0, 1, 2].map(|i| g.cols(&qkv, i * x.cols(), x.cols()));
        drop(qkv);
        let (q, k) = if let Some(rot) = rotary {
            let transform = |x: &Tensor, kind: &str| {
                let y = g
                    .ln(&x.view(64), &format!("{key}.attn.{kind}_norm"))
                    .view(x.cols());
                g.vggt_rotary(&y, rot)
            };
            (transform(&q, "q"), transform(&k, "k"))
        } else {
            (q, k)
        };
        if let Some(score) = similarity {
            *score = math::similarity(g, &q, &k);
        }
        let y = g.dense_attention(&q, &k, &v, batch, 16);
        drop((q, k, v));
        let x = residual(x, &g.linear(&y, &format!("{key}.attn.proj")), 1);
        residual(&x, &mlp(g, &norm(&x, 2), &format!("{key}.mlp")), 2)
    }

    fn backbone(&self, pixels: &[f32], batch: usize, h: usize) -> Tensor {
        let g = &self.0;
        let pixels = g.standardize(
            &g.upload(pixels, 3),
            &g.upload(&[0.485, 0.456, 0.406], 3),
            &g.upload(&[0.229, 0.224, 0.225], 3),
        );
        let patches = g.swap(&pixels, 14, 37, 14 * 3).view(14 * 14 * 3);
        let patches = g.linear(&patches, "aggregator.patch_embed.patch_embed.proj");
        let patches = g.add(&patches, &math::position(g, h));
        let cls = g.add(
            g.weight("aggregator.patch_embed.cls_token"),
            &g.weight("aggregator.patch_embed.pos_embed")
                .view(1024)
                .slice(0, 1),
        );
        let prefix = g.cat(
            &cls,
            &g.weight("aggregator.patch_embed.register_tokens")
                .view(1024),
        );
        let count = h * 37;
        let mut x = g
            .join(&prefix.view(5 * 1024), &patches.view(count * 1024))
            .view(1024);
        for i in 0..24 {
            x = self.block(
                &x,
                &format!("aggregator.patch_embed.blocks.{i}"),
                batch,
                None,
                None,
            );
        }
        let x = g.normalize(&x, "aggregator.patch_embed.norm", false, 1e-6, 1024);
        let camera = g.weight("aggregator.camera_token").view(1024);
        let registers = g.weight("aggregator.register_token").view(1024 * 4);
        let prefix = g.join(&camera, &registers).view(1024);
        for i in 0..batch {
            x.slice(i * (count + 5), 5)
                .copy(&prefix.slice(if i == 0 { 0 } else { 5 }, 5));
        }
        x
    }

    fn camera(&self, x: &Tensor, batch: usize) -> Vec<f32> {
        let g = &self.0;
        let cameras = g.gather(
            x,
            &(0..batch).map(|i| i * x.rows() / batch).collect::<Vec<_>>(),
        );
        let token = g.ln(&cameras, "camera_head.token_norm");
        let mut pose = g.weight("camera_head.empty_pose_tokens").clone();
        for i in 0..4 {
            let y = g.act(&g.linear(&pose, "camera_head.embed_pose"), Silu);
            let coeff = g.linear(&y, "camera_head.poseLN_modulation.1");
            let modulated = g.adaptive(&token, None, &g.cols(&coeff, 0, 4096));
            let mut y = g.add(&token, &g.mul(&modulated, &g.cols(&coeff, 4096, 2048)));
            for j in 0..4 {
                y = self.block(&y, &format!("camera_head.trunk.{j}"), 1, None, None);
            }
            let delta = mlp(
                g,
                &g.ln(&y, "camera_head.trunk_norm"),
                "camera_head.pose_branch",
            );
            pose = if i == 0 { delta } else { g.add(&pose, &delta) };
        }
        let mut pose = pose.read();
        for p in pose.as_chunks_mut::<9>().0 {
            p[7] = p[7].max(0.);
            p[8] = p[8].max(0.);
        }
        pose
    }

    pub fn predict(
        &self,
        pixels: &[f32],
        batch: usize,
        height: usize,
        width: usize,
        compare: bool,
    ) -> Result<Prediction> {
        ensure!(
            (2..=5).contains(&batch)
                && width == 518
                && (14..=518).contains(&height)
                && height.is_multiple_of(14)
                && pixels.len() == batch * width * height * 3,
            "invalid VGGT submap dimensions"
        );
        ensure!(!compare || batch == 2, "loop closure requires two frames");
        let h = height / 14;
        let mut x = self.backbone(pixels, batch, h);
        let rot = math::rotary(&self.0, h * 37);
        let mut taps = Vec::with_capacity(4);
        let mut similarity = compare.then_some(0.);
        for i in 0..24 {
            let local = self.block(
                &x,
                &format!("aggregator.frame_blocks.{i}"),
                batch,
                Some(&rot),
                None,
            );
            x = self.block(
                &local,
                &format!("aggregator.global_blocks.{i}"),
                1,
                Some(&rot),
                if i == 21 { similarity.as_mut() } else { None },
            );
            if [4, 11, 17, 23].contains(&i) {
                taps.push(self.0.join(&local, &x));
            }
        }
        let pose = self.camera(&taps[3], batch);
        let mut depth = Vec::with_capacity(batch * height * width);
        let mut confidence = Vec::with_capacity(depth.capacity());
        for i in 0..batch {
            let raw = self.depth(&taps, i, h);
            for pair in raw.as_chunks::<2>().0 {
                depth.push(pair[0].exp());
                confidence.push(1. + pair[1].exp());
            }
        }
        ensure!(
            pose.iter()
                .chain(&depth)
                .chain(&confidence)
                .all(|x| x.is_finite()),
            "non-finite VGGT output"
        );
        drop((taps, x, rot));
        self.0.trim_scratch(0);
        Ok(Prediction {
            pose,
            depth,
            confidence,
            similarity,
        })
    }
}
