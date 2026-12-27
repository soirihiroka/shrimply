//! MediaPipe Face Landmarker (full-range detector, 478-point mesh, blendshapes).
use anyhow::{Result, ensure};
use shrimply_inference::{Activation::*, Gpu, Storage, Tensor};
use std::path::Path;

pub struct MediaPipeFaceLandmarker {
    gpu: Gpu,
    expression: Tensor,
    pose: Tensor,
}
impl MediaPipeFaceLandmarker {
    pub fn new(
        device: i32,
        cache: &Path,
        weights: &Path,
        expression: &[usize],
        pose: &[usize],
    ) -> Result<Self> {
        let mut gpu = Gpu::new(device, cache)?;
        gpu.load_with(weights, "", |key, _| {
            if key.starts_with("mesh.")
                || key.starts_with("detector_full.")
                || key.starts_with("blendshapes.")
                || key == "canonical_vertices"
            {
                Storage::Device
            } else {
                Storage::Skip
            }
        })?;
        gpu.pack_image_filters(|_| true);
        ensure!(
            expression.len() == 146 && expression.iter().all(|&i| i < 478),
            "invalid expression landmarks"
        );
        ensure!(
            (1..=32).contains(&pose.len()) && pose.iter().all(|&i| i < 468),
            "invalid pose landmarks"
        );
        let upload = |indices: &[usize]| {
            gpu.upload(&indices.iter().map(|&i| i as f32).collect::<Vec<_>>(), 1)
        };
        Ok(Self {
            expression: upload(expression),
            pose: upload(pose),
            gpu,
        })
    }

    fn detect(&self, square: &Tensor, batch: usize) -> Tensor {
        let g = &self.gpu;
        let conv = |x: &Tensor, key: &str, stride| {
            let side = (x.rows() / batch).isqrt();
            g.image_conv(x, key, side, batch, [stride, stride])
        };
        let block = |x: &Tensor, key: &str, stride| {
            let y = conv(x, &format!("{key}.dw1"), stride);
            let y = g.act(&g.linear(&y, &format!("{key}.pw1")), Relu);
            let y = conv(&y, &format!("{key}.dw2"), 1);
            let y = g.linear(&y, &format!("{key}.pw2"));
            if x.rows() == y.rows() && x.cols() == y.cols() {
                g.act(&g.add(x, &y), Relu)
            } else {
                g.act(&y, Relu)
            }
        };
        let mut x = g.act(&conv(square, "detector_full.stem", 2), Relu);
        let mut levels = Vec::new();
        for i in 0..15 {
            let stride = if matches!(i, 2 | 5 | 8 | 11) { 2 } else { 1 };
            x = block(&x, &format!("detector_full.backbone.{i}"), stride);
            if matches!(i, 4 | 7 | 10) {
                levels.push(x.clone())
            }
        }
        x = g.act(&g.linear(&x, "detector_full.top_conv"), Relu);
        for (level, skip) in levels.into_iter().rev().enumerate() {
            let lateral = g.linear(&skip, &format!("detector_full.lateral_convs.{}", 2 - level));
            x = g.bilinear_residual(&x, &lateral, (x.rows() / batch).isqrt());
            for i in 0..if level < 2 { 2 } else { 1 } {
                x = block(&x, &format!("detector_full.decoder_levels.{level}.{i}"), 1);
            }
            if level < 2 {
                x = g.act(
                    &g.linear(&x, &format!("detector_full.decoder_reduce_convs.{level}")),
                    Relu,
                );
            }
        }
        let head = |name: &str| {
            let y = g.linear(&x, &format!("detector_full.{name}_conv"));
            conv(&y, &format!("detector_full.{name}_dw"), 2)
        };
        g.face_region(&head("reg"), &head("cls"))
    }

    fn mesh(&self, crop: &Tensor, batch: usize) -> (Tensor, Tensor) {
        let g = &self.gpu;
        let conv = |x: &Tensor, key: &str, down: bool| {
            let stride = if down { 2 } else { 1 };
            g.image_conv_padded(
                x,
                key,
                (x.rows() / batch).isqrt(),
                batch,
                [stride, stride],
                !down,
            )
        };
        let block = |x: &Tensor, key: &str, down: bool| {
            let y = conv(x, &format!("{key}.depthwise"), down);
            let y = g.prelu_residual(&y, &format!("{key}.prelu_dwise"), None, 0);
            let y = g.linear(&y, &format!("{key}.pointwise"));
            let pool_width = if down { (y.rows() / batch).isqrt() } else { 0 };
            g.prelu_residual(&y, &format!("{key}.prelu_out"), Some(x), pool_width)
        };
        let mut x = g.prelu_residual(&conv(crop, "mesh.stem", true), "mesh.prelu_stem", None, 0);
        for i in 0..17 {
            x = block(&x, &format!("mesh.blocks.{i}"), i % 3 == 2);
        }
        let x = g.prelu_residual(
            &g.linear(&x, "mesh.head_reduce"),
            "mesh.prelu_head_reduce",
            None,
            0,
        );
        // The final valid convolutions span the entire 3×3 feature map.
        let x = block(&x, "mesh.head_block", false).view(3 * 3 * 8);
        (
            g.linear(&x, "mesh.head_landmarks"),
            g.linear(&x, "mesh.head_presence"),
        )
    }

    fn blendshapes(&self, points: &Tensor) -> Tensor {
        let g = &self.gpu;
        let input = g.face_expression(points, &self.expression);
        let x = g.linear(&input, "blendshapes.token_reduce");
        let x = g.linear(&g.swap(&x, 2, x.cols(), 1), "blendshapes.token_embed");
        let batch = points.rows();
        let channels = x.cols();
        let mut x = g
            .join(g.weight("blendshapes.cls_token"), &x.view(x.size() / batch))
            .view(channels);
        let tokens = x.rows() / batch;
        for i in 0..4 {
            for (axis, kind) in ["token", "channel"].into_iter().enumerate() {
                let key = format!("blendshapes.blocks.{i}");
                let y = g.normalize(&x, &format!("{key}.ln{}", axis + 1), false, 1e-6, channels);
                let y = if axis == 0 {
                    g.swap(&y, tokens, channels, 1)
                } else {
                    y
                };
                let y = g.act(&g.linear(&y, &format!("{key}.{kind}_mlp1")), Relu);
                let y = g.linear(&y, &format!("{key}.{kind}_mlp2"));
                let y = if axis == 0 {
                    g.swap(&y, channels, tokens, 1)
                } else {
                    y
                };
                x = g.add(&x, &y);
            }
        }
        let cls = g.cols(&x.view(tokens * channels), 0, channels);
        g.act(&g.linear(&cls, "blendshapes.head"), Sigmoid)
    }

    pub fn reconstruct(&self, pixels: &[u8], width: usize, height: usize) -> Result<Vec<f32>> {
        let area = width.checked_mul(height).unwrap_or(0);
        ensure!(
            (1..=2048 * 2048).contains(&area) && pixels.len().is_multiple_of(area * 3),
            "invalid face image dimensions"
        );
        let batch = pixels.len() / (area * 3);
        ensure!(
            (1..=16).contains(&batch) && batch * area <= 16 * 768 * 768,
            "invalid face batch size"
        );
        let result = self.infer(pixels, width, height, batch);
        self.gpu.trim_scratch(128 * 1024 * 1024);
        Ok(result)
    }
    fn infer(&self, pixels: &[u8], width: usize, height: usize, batch: usize) -> Vec<f32> {
        let g = &self.gpu;
        let input = g.upload_bytes(pixels);
        let square = g.face_sample(&input, [width, height], batch, None);
        let region = self.detect(&square, batch);
        let crop = g.face_sample(&input, [width, height], batch, Some(&region));
        let (points, presence) = self.mesh(&crop, batch);
        let pose = g.face_pose(&points, &self.pose, &region, &presence);
        let expressions = self.blendshapes(&points);
        g.join(&pose, &expressions).read()
    }
}
