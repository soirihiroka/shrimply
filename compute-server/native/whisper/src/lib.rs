//! Greedy, timestamped Whisper decoding. One encoder window and decoder cache
//! are resident at a time, including when a recording spans multiple windows.
use anyhow::{Result, ensure};
use serde::Deserialize;
use shrimply_inference::{Activation, Gpu, KvCache, ReducedPrecision, Storage, Tensor};
use std::{collections::BTreeMap, fs, path::Path};

#[derive(Deserialize)]
struct Config {
    num_mel_bins: usize,
    d_model: usize,
    encoder_layers: usize,
    decoder_layers: usize,
    encoder_attention_heads: usize,
    decoder_attention_heads: usize,
    max_source_positions: usize,
    max_target_positions: usize,
}
#[derive(Deserialize)]
struct Generation {
    decoder_start_token_id: usize,
    eos_token_id: usize,
    no_timestamps_token_id: usize,
    max_initial_timestamp_index: usize,
    suppress_tokens: Vec<usize>,
    begin_suppress_tokens: Vec<usize>,
    lang_to_id: BTreeMap<String, usize>,
    task_to_id: BTreeMap<String, usize>,
    language: Option<String>,
}

pub struct Whisper {
    g: Gpu,
    config: Config,
    generation: Generation,
    masks: [Tensor; 2],
}
struct Layer {
    cross_keys: Tensor,
    cross_values: Tensor,
}
/// Start and end in 16 kHz samples, followed by tokenizer ids.
pub type Segment = (usize, usize, Vec<usize>);
const HOP: usize = 160;
const STRIDE: usize = 2;

impl Whisper {
    pub fn new(device: i32, cache: &Path, path: &Path, precision: &str) -> Result<Self> {
        let config: Config = serde_json::from_slice(&fs::read(path.join("config.json"))?)?;
        let generation: Generation =
            serde_json::from_slice(&fs::read(path.join("generation_config.json"))?)?;
        let precision = ReducedPrecision::parse(precision)?;
        let mut g = Gpu::new(device, cache)?;
        g.load_with(&path.join("model.safetensors"), "", |key, shape| {
            if shape.len() == 2 && key.contains(".layers.") {
                precision.map_or(Storage::Device, Storage::Packed)
            } else {
                Storage::Device
            }
        })?;
        g.pack_audio_filters(|_| true);
        let vocab = g.weight("model.decoder.embed_tokens.weight").rows();
        ensure!(
            generation.no_timestamps_token_id + 1 + config.max_source_positions < vocab
                && generation.eos_token_id < generation.no_timestamps_token_id
                && generation.decoder_start_token_id < vocab
                && generation.max_initial_timestamp_index <= config.max_source_positions
                && generation
                    .language
                    .as_ref()
                    .is_none_or(|s| generation.lang_to_id.contains_key(s))
                && !generation.lang_to_id.is_empty()
                && generation.task_to_id.contains_key("transcribe")
                && generation
                    .lang_to_id
                    .values()
                    .chain(generation.task_to_id.values())
                    .chain(&generation.suppress_tokens)
                    .chain(&generation.begin_suppress_tokens)
                    .all(|&i| i < vocab),
            "incompatible Whisper generation config"
        );
        let mut mask = vec![0.; vocab];
        mask[generation.no_timestamps_token_id] = f32::NEG_INFINITY;
        for &i in &generation.suppress_tokens {
            mask[i] = f32::NEG_INFINITY;
        }
        let regular = g.upload(&mask, vocab);
        for &i in &generation.begin_suppress_tokens {
            mask[i] = f32::NEG_INFINITY;
        }
        let masks = [regular, g.upload(&mask, vocab)];
        g.trim_scratch(0);
        Ok(Self {
            masks,
            g,
            config,
            generation,
        })
    }

    fn feed_forward(&self, x: &Tensor, key: &str) -> Tensor {
        let g = &self.g;
        let h = g.ln(x, &format!("{key}.final_layer_norm"));
        let h = g.linear(&h, &format!("{key}.fc1"));
        g.add(
            x,
            &g.linear(&g.act(&h, Activation::Gelu), &format!("{key}.fc2")),
        )
    }
    fn encode(&self, input: &Tensor) -> Tensor {
        let g = &self.g;
        let x = g.act(
            &g.conv(input, "model.encoder.conv1", 1, 1, 0),
            Activation::Gelu,
        );
        let x = g.act(
            &g.conv(&x, "model.encoder.conv2", STRIDE, 1, 0),
            Activation::Gelu,
        );
        let mut x = g.add(&x, g.weight("model.encoder.embed_positions.weight"));
        for i in 0..self.config.encoder_layers {
            let key = format!("model.encoder.layers.{i}");
            let h = g.ln(&x, &format!("{key}.self_attn_layer_norm"));
            let [q, k, v] =
                ["q", "k", "v"].map(|name| g.linear(&h, &format!("{key}.self_attn.{name}_proj")));
            let y = g.dense_attention(&q, &k, &v, 1, self.config.encoder_attention_heads);
            let y = g.add(&x, &g.linear(&y, &format!("{key}.self_attn.out_proj")));
            x = self.feed_forward(&y, &key);
        }
        g.ln(&x, "model.encoder.layer_norm")
    }
    fn layers(&self, encoded: &Tensor) -> Vec<Layer> {
        let g = &self.g;
        let c = &self.config;
        let heads = c.decoder_attention_heads;
        (0..c.decoder_layers)
            .map(|i| {
                let [cross_keys, cross_values] = ["k", "v"].map(|name| {
                    let x = g.linear(
                        encoded,
                        &format!("model.decoder.layers.{i}.encoder_attn.{name}_proj"),
                    );
                    g.swap(&x, x.rows(), heads, x.cols() / heads).view(x.cols())
                });
                Layer {
                    cross_keys,
                    cross_values,
                }
            })
            .collect()
    }
    fn step(&self, layers: &[Layer], cache: &mut KvCache, id: usize) -> Tensor {
        let pos = cache.used;
        let g = &self.g;
        let heads = self.config.decoder_attention_heads;
        let x = g.weight("model.decoder.embed_tokens.weight").slice(id, 1);
        let mut x = g.add(
            &x,
            &g.weight("model.decoder.embed_positions.weight")
                .slice(pos, 1),
        );
        for (i, layer) in layers.iter().enumerate() {
            let key = format!("model.decoder.layers.{i}");
            let h = g.ln(&x, &format!("{key}.self_attn_layer_norm"));
            let [q, k, v] =
                ["q", "k", "v"].map(|name| g.linear(&h, &format!("{key}.self_attn.{name}_proj")));
            let y = cache.attend(g, i, [&q, &k, &v], None, pos, self.config.d_model / heads);
            x = g.add(&x, &g.linear(&y, &format!("{key}.self_attn.out_proj")));
            let h = g.ln(&x, &format!("{key}.encoder_attn_layer_norm"));
            let q = g.linear(&h, &format!("{key}.encoder_attn.q_proj"));
            let y = g.head_attention(&q, &layer.cross_keys, &layer.cross_values, 1, heads);
            let y = g.add(&x, &g.linear(&y, &format!("{key}.encoder_attn.out_proj")));
            x = self.feed_forward(&y, &key);
        }
        cache.used += 1;
        g.ln(&x, "model.decoder.layer_norm")
    }
    fn logits(&self, x: &Tensor) -> Tensor {
        self.g
            .mm(x, self.g.weight("model.decoder.embed_tokens.weight"))
    }
    pub fn transcribe(&self, features: &[f32]) -> Result<Vec<Segment>> {
        let c = &self.config;
        let cfg = &self.generation;
        let n = c.max_source_positions * STRIDE;
        ensure!(
            !features.is_empty()
                && features.len().is_multiple_of(c.num_mel_bins)
                && features.iter().all(|v| v.is_finite()),
            "invalid Whisper input"
        );
        let mut language = cfg.language.as_ref().map(|s| cfg.lang_to_id[s]);
        let mut segments = Vec::new();
        let mut offset = 0;
        let rows = features.len() / c.num_mel_bins;
        while offset < rows {
            let size = (rows - offset).min(n);
            let input = self.g.zeros(n, c.num_mel_bins);
            input
                .slice(0, size)
                .write(&features[offset * c.num_mel_bins..(offset + size) * c.num_mel_bins]);
            let layers = self.layers(&self.encode(&input));
            let mut cache = KvCache::new(
                &self.g,
                c.decoder_layers,
                c.d_model,
                c.max_target_positions,
                0,
            )?;
            let start = self.step(&layers, &mut cache, cfg.decoder_start_token_id);
            let lang = if let Some(id) = language {
                id
            } else {
                let ids: Vec<_> = cfg.lang_to_id.values().copied().collect();
                let scores = self.g.gather(&self.logits(&start).view(1), &ids);
                let id = ids[self.g.argmax(&scores)?];
                language = Some(id);
                id
            };
            self.step(&layers, &mut cache, lang);
            let mut id = cfg.task_to_id["transcribe"];
            let mut tokens = Vec::new();
            while cache.used + 1 < c.max_target_positions {
                let scores = self.logits(&self.step(&layers, &mut cache, id));
                id = self.next_token(&scores, &tokens)?;
                if id == cfg.eos_token_id {
                    break;
                }
                tokens.push(id);
            }
            let advance = cfg.segments(&tokens, offset, size, &mut segments);
            ensure!(advance > 0, "Whisper decoder did not advance");
            offset += advance;
        }
        self.g.trim_scratch(128 * 1024 * 1024);
        Ok(segments)
    }
}
impl Whisper {
    fn next_token(&self, scores: &Tensor, ids: &[usize]) -> Result<usize> {
        let cfg = &self.generation;
        let ts = cfg.no_timestamps_token_id + 1;
        let mut text = 0..ts;
        let mut time = ts..scores.size();
        // A segment must have positive duration. Adjacent boundaries may coincide.
        if ids.is_empty() {
            text.start = ts;
            time.end = ts + cfg.max_initial_timestamp_index + 1;
        } else if let Some(&last) = ids.iter().rev().find(|&&i| i >= ts) {
            let end = ids.last() == Some(&last) && ids.len() >= 2 && ids[ids.len() - 2] < ts;
            if end {
                text.start = cfg.eos_token_id;
            } else if ids.last() == Some(&last) {
                time.end = ts;
            }
            time.start = last + usize::from(!end);
        }
        let masked = self.g.add(scores, &self.masks[usize::from(ids.is_empty())]);
        self.g.whisper_decision(&masked, text, time)
    }
}
impl Generation {
    fn segments(
        &self,
        tokens: &[usize],
        offset: usize,
        size: usize,
        out: &mut Vec<Segment>,
    ) -> usize {
        let ts = self.no_timestamps_token_id + 1;
        let sample = |id: usize| (offset + STRIDE * (id - ts)) * HOP;
        let mut start = 0;
        for (i, pair) in tokens.windows(2).enumerate() {
            if pair[0] >= ts && pair[1] >= ts {
                out.push((
                    sample(tokens[start]),
                    sample(pair[0]),
                    tokens[start..=i].to_vec(),
                ));
                start = i + 1;
            }
        }
        if start == 0 {
            let end = tokens
                .iter()
                .rev()
                .find(|&&id| id >= ts)
                .filter(|&&id| id > ts)
                .map_or((offset + size) * HOP, |&id| sample(id));
            out.push((offset * HOP, end, tokens.to_vec()));
        } else if let [.., word, last] = tokens
            && *word < ts
            && *last >= ts
        {
            out.push((
                sample(tokens[start]),
                sample(*last),
                tokens[start..].to_vec(),
            ));
        } else {
            return STRIDE * (tokens[start - 1] - ts);
        }
        size
    }
}
