//! NVIDIA Parakeet TDT 0.6B v3, single-utterance FastConformer and greedy transducer.
use anyhow::{Result, ensure};
use shrimply_inference::{
    Activation::*, Attention, BatchPost, Gpu, ReducedPrecision, Storage, Tensor,
};
use std::path::Path;

const MELS: usize = 128;
const STRIDE: usize = 8;
const HIDDEN: usize = 1024;
const DECODER: usize = 640;
const LAYERS: usize = 24;
const BLANK: usize = 8192;
const EOS: usize = 3;
const DURATIONS: usize = 5;
const MAX_SYMBOLS_PER_STEP: usize = 10;

pub struct Parakeet(Gpu);
impl Parakeet {
    pub fn new(device: i32, cache: &Path, path: &Path, precision: &str) -> Result<Self> {
        let mut g = Gpu::new(device, cache)?;
        let precision = ReducedPrecision::parse(precision)?;
        g.load_with(&path.join("model.safetensors"), "", |k, shape| {
            if k.ends_with(".num_batches_tracked") {
                Storage::Skip
            } else if let Some(format) = precision
                && k.starts_with("encoder.")
                && k.ends_with(".weight")
                && (shape.len() == 2 || shape.ends_with(&[1]) && shape.len() == 3)
            {
                Storage::Packed(format)
            } else {
                Storage::Device
            }
        })?;
        ensure!(
            g.shape("joint.head.weight") == [BLANK + 1 + DURATIONS, DECODER]
                && g.shape("decoder.embedding.weight") == [BLANK + 1, DECODER],
            "unexpected Parakeet vocabulary"
        );
        g.pack_image_filters(|key| key != "encoder.subsampling.layers.0.weight");
        g.trim_scratch(0);
        Ok(Self(g))
    }
    fn subsample(&self, features: &[f32]) -> Tensor {
        // Three stride-2 convolutions see a radius of seven input frames.
        // Include a full stride on both sides to keep chunk boundaries exact.
        const TILE: usize = 128;
        let g = &self.0;
        let frames = features.len() / MELS;
        let output = g.zeros(frames.div_ceil(STRIDE), HIDDEN);
        for start in (0..output.rows()).step_by(TILE) {
            let end = (start + TILE).min(output.rows());
            let first = start.saturating_sub(1);
            let last = ((end + 1) * STRIDE).min(frames);
            let input = g.upload(&features[first * STRIDE * MELS..last * MELS], 1);
            let mut x = g.act(
                &g.image_conv(&input, "encoder.subsampling.layers.0", MELS, 1, [2, 2]),
                Relu,
            );
            for (i, width) in [(2, MELS / 2), (5, MELS / 4)] {
                let y = g.image_conv(
                    &x,
                    &format!("encoder.subsampling.layers.{i}"),
                    width,
                    1,
                    [2, 2],
                );
                x = g.act(
                    &g.linear(&y, &format!("encoder.subsampling.layers.{}", i + 1)),
                    Relu,
                );
            }
            let flat = g
                .swap(&x, MELS / STRIDE, x.cols(), 1)
                .view(x.cols() * (MELS / STRIDE));
            let projected = g.linear(
                &flat.slice(start - first, end - start),
                "encoder.subsampling.linear",
            );
            output.slice(start, end - start).copy(&projected);
        }
        output
    }

    fn encode(&self, features: &[f32]) -> Tensor {
        let g = &self.0;
        let mut x = self.subsample(features);
        let positions = g.relative_positions(x.rows(), HIDDEN);
        for i in 0..LAYERS {
            let key = format!("encoder.layers.{i}");
            let norm = |x: &Tensor, k: &str| g.ln(x, &format!("{key}.norm_{k}"));
            let feed = |x: &Tensor, k: &str| {
                let y = norm(x, k);
                let y = g.act(&g.linear(&y, &format!("{key}.{k}.linear1")), Silu);
                g.add_scaled(x, &g.linear(&y, &format!("{key}.{k}.linear2")), 0.5)
            };
            x = feed(&x, "feed_forward1");
            let y = norm(&x, "self_att");
            let attn = format!("{key}.self_attn");
            let proj = |x: &Tensor, k: &str| g.linear(x, &format!("{attn}.{k}_proj"));
            let biases = g.cat(
                g.weight(&format!("{attn}.bias_u")),
                g.weight(&format!("{attn}.bias_v")),
            );
            let a = g.attention(
                &proj(&y, "q"),
                &proj(&y, "k"),
                &proj(&y, "v"),
                Attention {
                    heads: 8,
                    distance: Some(&proj(&positions, "relative_k")),
                    biases: Some(&biases),
                    relative_shift: true,
                    ..Default::default()
                },
            );
            x = g.add(&x, &proj(&a, "o"));
            let y = g.glu(
                &g.linear(&norm(&x, "conv"), &format!("{key}.conv.pointwise_conv1")),
                false,
            );
            let y = g.depthwise(&y, &format!("{key}.conv.depthwise_conv"), false);
            let y = g.batch_norm(&y, &format!("{key}.conv.norm"), BatchPost::Silu);
            x = g.add(&x, &g.linear(&y, &format!("{key}.conv.pointwise_conv2")));
            x = norm(&feed(&x, "feed_forward2"), "out");
        }
        g.linear(&x, "encoder_projector")
    }

    pub fn transcribe(&self, features: &[f32]) -> Result<(Vec<usize>, Vec<usize>)> {
        ensure!(
            !features.is_empty()
                && features.len().is_multiple_of(MELS)
                && features.iter().all(|x| x.is_finite()),
            "invalid Parakeet mel features"
        );
        let g = &self.0;
        let encoded = self.encode(features);
        let mut states = [g.zeros(2, DECODER), g.zeros(2, DECODER)];
        let mut predict = |token| {
            let mut x = g.weight("decoder.embedding.weight").slice(token, 1);
            for (layer, state) in states.iter_mut().enumerate() {
                *state = g.lstm_step(&x, state, "decoder.lstm", layer);
                x = state.slice(0, 1);
            }
            g.linear(&x, "decoder.decoder_projector")
        };
        let mut prediction = predict(BLANK);
        let mut tokens = vec![BLANK];
        let mut durations = vec![0];
        let mut frame = 0;
        for _ in 0..encoded.rows() * MAX_SYMBOLS_PER_STEP {
            let joint = g.act(&g.add(&prediction, &encoded.slice(frame, 1)), Relu);
            let logits = g.linear(&joint, "joint.head").view(1);
            let (token, duration) = g.tdt_decision(
                &logits.slice(0, BLANK + 1),
                &logits.slice(BLANK + 1, DURATIONS),
            )?;
            let duration = duration.max(usize::from(token == BLANK));
            tokens.push(token);
            durations.push(duration);
            frame += duration;
            if frame >= encoded.rows() || token == EOS {
                break;
            }
            // A blank advances time but does not update the prediction network.
            if token != BLANK {
                prediction = predict(token)
            }
        }
        drop(encoded);
        g.trim_scratch(64 * 1024 * 1024);
        Ok((tokens, durations))
    }
}
