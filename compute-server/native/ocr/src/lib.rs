//! PP-OCRv6 small detector and recognizer. Images stay NHWC on the GPU.
use anyhow::{Result, ensure};
use shrimply_inference::{Activation::*, BatchPost, Gpu, ReducedPrecision, Storage, Tensor};
use std::path::Path;

pub const SCRATCH_BYTES: usize = 128 * 1024 * 1024;

pub struct Ocr(Gpu);
impl Ocr {
    pub fn new(device: i32, cache: &Path, detector: &Path, recognizer: &Path) -> Result<Self> {
        let mut gpu = Gpu::new(device, cache)?;
        // Keep detector scores in FP32. Rounding near the contour threshold
        // can split lines and change their reading order.
        gpu.load(detector, "det.")?;
        let mixed = gpu.compute_capability() >= 75;
        gpu.load_with(recognizer, "rec.", |name, shape| {
            // Pack dense and pointwise projections once. Squeeze-excitation
            // runs on one row per image and doesn't amortize input packing.
            if mixed
                && name.ends_with(".weight")
                && !name.contains("squeeze_excitation")
                && matches!(shape, [_, c, 1, 1] | [_, c] if c.is_multiple_of(8))
            {
                Storage::Packed(ReducedPrecision::Fp16)
            } else {
                Storage::Device
            }
        })?;
        gpu.pack_image_filters(|name| {
            !name.contains("head.conv_up") && !name.contains("head.conv_final")
        });
        Ok(Self(gpu))
    }
    fn se(&self, x: &Tensor, key: &str, batch: usize, neck: bool) -> Tensor {
        let g = &self.0;
        let (a, b) = if neck {
            ("conv1", "conv2")
        } else {
            ("convolutions.0", "convolutions.2")
        };
        let reduced = g.act(
            &g.linear(&g.image_mean(x, batch), &format!("{key}.{a}")),
            Relu,
        );
        g.excite(x, &g.linear(&reduced, &format!("{key}.{b}")), neck)
    }
    fn backbone(&self, input: Tensor, mut width: usize, batch: usize, rec: bool) -> Vec<Tensor> {
        let g = &self.0;
        let (prefix, blocks) = if rec {
            ("rec", [1, 2, 7, 3])
        } else {
            ("det", [2, 3, 5, 3])
        };
        let root = format!("{prefix}.model.backbone.encoder");
        let stem = |x: &Tensor, name: &str, w, stride| {
            let key = format!("{root}.convolution.stem{name}");
            let y = g.image_conv(x, &format!("{key}.convolution"), w, batch, [stride, stride]);
            g.batch_norm(&y, &format!("{key}.normalization"), BatchPost::Relu)
        };
        let mut x = stem(&input, "1", width, 2);
        drop(input);
        width = width.div_ceil(2);
        let y = stem(&stem(&x, "2a", width, 1), "2b", width, 1);
        x = stem(
            &g.join(&g.image_pool(&x, width, batch, false), &y),
            "3",
            width,
            2,
        );
        width = width.div_ceil(2);
        drop(y);
        x = stem(&x, "4", width, 1);
        let mut features = Vec::new();
        for (stage, count) in blocks.into_iter().enumerate() {
            for block in 0..count {
                let key = format!("{root}.blocks.{stage}.blocks.{block}");
                let down = block == 0 && stage > usize::from(rec);
                if down {
                    let sx = if rec { 1 } else { 2 };
                    x = g.image_conv(
                        &x,
                        &format!("{key}.token_conv.convolution"),
                        width,
                        batch,
                        [2, sx],
                    );
                    width /= sx;
                    x = g.batch_norm(
                        &x,
                        &format!("{key}.token_conv.normalization"),
                        BatchPost::Linear,
                    );
                } else {
                    x = g.image_conv(&x, &format!("{key}.token_conv"), width, batch, [1, 1]);
                    if (stage == 0 && block == 0) || (stage > usize::from(rec) && block % 2 == 1) {
                        x = self.se(&x, &format!("{key}.token_squeeze_excitation"), batch, false);
                    }
                }
                let channel = |x: &Tensor, i, post| {
                    let base = format!("{key}.channel_conv{i}");
                    g.batch_norm(
                        &g.linear(x, &format!("{base}.convolution")),
                        &format!("{base}.normalization"),
                        post,
                    )
                };
                let y = channel(&x, 1, BatchPost::Gelu);
                x = channel(
                    &y,
                    2,
                    if down {
                        BatchPost::Linear
                    } else {
                        BatchPost::Add(&x)
                    },
                );
            }
            if !rec || stage == 3 {
                features.push(x.clone())
            }
        }
        features
    }
    pub fn detect(
        &self,
        pixels: &[u8],
        src_width: usize,
        width: usize,
        height: usize,
    ) -> Result<Vec<f32>> {
        ensure!(
            !pixels.is_empty()
                && pixels.len() <= 8192 * 4320 * 3
                && src_width > 0
                && src_width <= pixels.len() / 3
                && pixels.len().is_multiple_of(src_width * 3)
                && [width, height]
                    .into_iter()
                    .all(|n| (32..=1536).contains(&n) && n.is_multiple_of(32)),
            "invalid detector shape"
        );
        let g = &self.0;
        let features = self.backbone(
            g.resize_rgb(pixels, src_width, width, height),
            width,
            1,
            false,
        );
        let mut last = None;
        let mut outputs = Vec::new();
        for (i, feature) in features.into_iter().enumerate().rev() {
            let scale = 1 << i;
            let w = width / 4 / scale;
            let key = format!("det.model.neck.insert_conv.{i}");
            let mut x = self.se(
                &g.linear(&feature, &format!("{key}.in_conv")),
                &format!("{key}.squeeze_excitation_block"),
                1,
                true,
            );
            if let Some(coarse) = last {
                x = g.add(&x, &g.nearest(&coarse, w / 2, 2))
            }
            let key = format!("det.model.neck.input_conv.{i}");
            let y = g.image_conv(&x, &format!("{key}.depthwise_convolution"), w, 1, [1, 1]);
            let y = self.se(
                &g.linear(&y, &format!("{key}.pointwise_convolution")),
                &format!("{key}.squeeze_excitation_module"),
                1,
                true,
            );
            outputs.push(y);
            last = Some(x);
        }
        drop(last);
        let merged = g.image_pyramid(&outputs, width / 4);
        drop(outputs);
        let mut x = g.image_conv(
            &merged,
            "det.head.conv_down.convolution",
            width / 4,
            1,
            [1, 1],
        );
        drop(merged);
        x = g.batch_norm(&x, "det.head.conv_down.norm", BatchPost::Relu);
        x = g.pixel_shuffle(&x, "det.head.conv_up.convolution", width / 4);
        x = g.batch_norm(&x, "det.head.conv_up.norm", BatchPost::Relu);
        let scores = g
            .act(
                &g.pixel_shuffle(&x, "det.head.conv_final", width / 2),
                Sigmoid,
            )
            .read();
        drop(x);
        g.trim_scratch(SCRATCH_BYTES);
        Ok(scores)
    }
    pub fn recognize<T: AsRef<[u8]>>(&self, lines: &[T], width: usize) -> Result<Vec<f32>> {
        const HEIGHT: usize = 48;
        let batch = lines.len();
        ensure!(
            (8..=3200).contains(&width) && (1..=3200 / width).contains(&batch),
            "invalid recognizer shape"
        );
        // One offset and one unpadded width per RGB line, then tightly packed pixels.
        let mut data = vec![0u8; batch * 8];
        for (i, line) in lines.iter().enumerate() {
            let line = line.as_ref();
            let w = line.len() / (3 * HEIGHT);
            ensure!(
                (1..=width).contains(&w) && line.len() == w * 3 * HEIGHT,
                "invalid OCR line"
            );
            let offset = data.len() as u32;
            data[8 * i..8 * i + 4].copy_from_slice(&offset.to_le_bytes());
            data[8 * i + 4..8 * i + 8].copy_from_slice(&(w as u32).to_le_bytes());
            data.extend_from_slice(line);
        }
        let g = &self.0;
        let scores =
            self.recognition_scores(g.ocr_lines(&data, width, HEIGHT, batch), width, batch);
        g.trim_scratch(SCRATCH_BYTES);
        Ok(scores)
    }

    fn recognition_scores(&self, input: Tensor, width: usize, batch: usize) -> Vec<f32> {
        let g = &self.0;
        let features = self.backbone(input, width, batch, true);
        let x = g.image_pool(&features[0], width.div_ceil(4), batch, true);
        let conv = |x: &Tensor, i| {
            let k = format!("rec.head.encoder.conv_block.{i}");
            let y = g.image_conv(
                x,
                &format!("{k}.convolution"),
                x.rows() / batch,
                batch,
                [1, 1],
            );
            g.batch_norm(&y, &format!("{k}.normalization"), BatchPost::Silu)
        };
        let skip = conv(&x, 0);
        let y = conv(&x, 1);
        let mut x = g.add(&y, &conv(&y, 2));
        let norm = |x: &Tensor, k: &str| g.normalize(x, k, false, 1e-6, 120);
        for i in 0..2 {
            let k = format!("rec.head.encoder.svtr_block.{i}");
            let linear = |x: &Tensor, name: &str| g.linear(x, &format!("{k}.{name}"));
            let qkv = linear(&norm(&x, &format!("{k}.layer_norm1")), "self_attn.qkv");
            let a = g.dense_attention(
                &g.cols(&qkv, 0, 120),
                &g.cols(&qkv, 120, 120),
                &g.cols(&qkv, 240, 120),
                batch,
                8,
            );
            x = g.add(&x, &linear(&a, "self_attn.projection"));
            let y = linear(&norm(&x, &format!("{k}.layer_norm2")), "mlp.fc1");
            x = g.add(&x, &linear(&g.act(&y, Silu), "mlp.fc2"));
        }
        let x = g.add(&norm(&x, "rec.head.encoder.norm"), &skip);
        g.row_argmax(&g.linear(&x, "rec.head.head"), true).read()
    }
}
