//! Qwen3 ASR and forced alignment. Both use an audio tower feeding a Qwen3 decoder.
use anyhow::{Result, ensure};
use shrimply_inference::{
    Activation::Gelu, Attention, Gpu, KvCache, ReducedPrecision, Storage, Tensor,
};
use std::path::Path;

const MEL_BINS: usize = 128;
const CHUNK: usize = 100;
const STEPS: usize = CHUNK.div_ceil(8);
const WINDOW: usize = 8;
const AUDIO: usize = 151676;
pub const TIMESTAMP: usize = 151705;
const LANGUAGE: &str = "model.language_model";
const EMBEDDING: &str = "model.language_model.embed_tokens.weight";
const MAX_TOKENS: usize = 1024;

pub struct QwenAsr {
    g: Gpu,
    positions: Tensor,
    layers: usize,
}
impl QwenAsr {
    pub fn new(device: i32, cache: &Path, path: &Path, precision: &str) -> Result<Self> {
        let mut g = Gpu::new(device, cache)?;
        let precision = ReducedPrecision::parse(precision)?;
        g.load_with(&path.join("model.safetensors"), "", |_, shape| {
            if let Some(format) = precision
                && shape.len() == 2
            {
                Storage::Packed(format)
            } else {
                Storage::Device
            }
        })?;
        g.pack_image_filters(|key| key != "model.audio_tower.conv2d1.weight");
        let dim = g.shape("model.audio_tower.conv_out.weight")[0];
        let layers = match dim {
            896 => 18,
            1024 => 24,
            _ => anyhow::bail!("unexpected Qwen ASR audio width"),
        };
        let half = dim / 2;
        let mut pos = Vec::with_capacity(STEPS * dim);
        for t in 0..STEPS {
            let angles =
                (0..half).map(|i| t as f32 * 10000_f32.powf(-(i as f32) / ((half - 1) as f32)));
            pos.extend(angles.clone().map(f32::sin));
            pos.extend(angles.map(f32::cos));
        }
        let positions = g.upload(&pos, dim);
        g.trim_scratch(0);
        Ok(Self {
            g,
            positions,
            layers,
        })
    }

    /// Each CNN chunk is independent. The transformer attends across eight chunks.
    fn audio_window(&self, input: &Tensor, batch: usize, valid: usize) -> Tensor {
        let g = &self.g;
        let mut x = input.clone();
        let mut width = CHUNK;
        for i in 1..=3 {
            x = g.act(
                &g.image_conv(
                    &x,
                    &format!("model.audio_tower.conv2d{i}"),
                    width,
                    batch,
                    [2, 2],
                ),
                Gelu,
            );
            width = width.div_ceil(2);
        }
        // NHWC -> [chunk, time, channel, frequency]
        let freq = MEL_BINS / 8;
        let y = g.swap(&x, freq, STEPS, x.cols());
        let flat = g.swap(&y, freq, x.cols(), 1).view(freq * x.cols());
        let mut x = g
            .add(
                &g.linear(&flat, "model.audio_tower.conv_out"),
                &self.positions,
            )
            .slice(0, valid);
        for i in 0..self.layers {
            let base = format!("model.audio_tower.layers.{i}");
            let y = g.ln(&x, &format!("{base}.self_attn_layer_norm"));
            let proj = |v: &Tensor, n: &str| g.linear(v, &format!("{base}.self_attn.{n}_proj"));
            let a = g.attention(
                &proj(&y, "q"),
                &proj(&y, "k"),
                &proj(&y, "v"),
                Attention {
                    heads: x.cols() / 64,
                    ..Default::default()
                },
            );
            x = g.add(&x, &proj(&a, "out"));
            let y = g.ln(&x, &format!("{base}.final_layer_norm"));
            let y = g.act(&g.linear(&y, &format!("{base}.fc1")), Gelu);
            x = g.add(&x, &g.linear(&y, &format!("{base}.fc2")));
        }
        let y = g.ln(&x, "model.audio_tower.ln_post");
        let y = g.act(&g.linear(&y, "model.multi_modal_projector.linear_1"), Gelu);
        g.linear(&y, "model.multi_modal_projector.linear_2")
    }

    fn prompt(&self, features: &[f32], ids: &[usize]) -> Result<Tensor> {
        let g = &self.g;
        ensure!(
            !features.is_empty()
                && features.len().is_multiple_of(MEL_BINS * CHUNK)
                && features.iter().all(|x| x.is_finite()),
            "invalid Qwen ASR mel features"
        );
        ensure!(
            ids.iter().all(|id| *id < g.shape(EMBEDDING)[0]),
            "invalid Qwen ASR token"
        );
        let first = ids
            .iter()
            .position(|id| *id == AUDIO)
            .ok_or_else(|| anyhow::anyhow!("missing audio prompt"))?;
        let valid = ids.iter().filter(|id| **id == AUDIO).count();
        let chunks = features.len() / (MEL_BINS * CHUNK);
        ensure!(
            ids[first..first + valid].iter().all(|id| *id == AUDIO)
                && valid.div_ceil(STEPS) <= chunks,
            "invalid Qwen audio span"
        );
        let input = g
            .swap(&g.upload(features, CHUNK), MEL_BINS, chunks, CHUNK)
            .view(1);
        let x = g.embedding(EMBEDDING, ids);
        let size = MEL_BINS * CHUNK;
        for start in (0..valid).step_by(STEPS * WINDOW) {
            let n = (valid - start).min(STEPS * WINDOW);
            let batch = n.div_ceil(STEPS);
            let window = input.slice(start / STEPS * size, batch * size);
            x.slice(first + start, n)
                .copy(&self.audio_window(&window, batch, n));
        }
        Ok(x)
    }

    pub fn generate(&self, features: &[f32], ids: &[usize]) -> Result<Vec<usize>> {
        let g = &self.g;
        let mut x = self.prompt(features, ids)?;
        let mut cache = KvCache::new(g, 28, 1024, ids.len(), 128)?;
        let mut out = Vec::new();
        for _ in 0..MAX_TOKENS {
            let h = cache.qwen(g, x, LANGUAGE, ids.len() + MAX_TOKENS)?;
            let logits = g.linear(
                &h.slice(h.rows() - 1, 1),
                "model.language_model.embed_tokens",
            );
            let token = g.argmax(&logits)?;
            out.push(token);
            if matches!(token, 151643 | 151645) {
                break;
            }
            x = g.embedding(EMBEDDING, &[token]);
        }
        drop(cache);
        g.trim_scratch(64 * 1024 * 1024);
        Ok(out)
    }

    pub fn align(&self, features: &[f32], ids: &[usize]) -> Result<Vec<f32>> {
        let g = &self.g;
        let x = self.prompt(features, ids)?;
        let rows: Vec<_> = ids
            .iter()
            .enumerate()
            .filter_map(|(i, t)| (*t == TIMESTAMP).then_some(i))
            .collect();
        ensure!(
            !rows.is_empty() && rows.len().is_multiple_of(2),
            "expected paired timestamp markers"
        );
        let h = g.qwen_context(x, LANGUAGE, 28, None);
        let scores = g.linear(&g.gather(&h, &rows), "score");
        let timestamps = g.row_argmax(&scores, false).read();
        drop(scores);
        drop(h);
        g.trim_scratch(64 * 1024 * 1024);
        Ok(timestamps)
    }
}
