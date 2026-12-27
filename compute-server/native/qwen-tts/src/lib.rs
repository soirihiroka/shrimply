//! Qwen3-TTS 12 Hz talker, residual codec predictor and waveform decoder.
mod codec;
mod speaker;
use anyhow::{Context, Result, ensure};
use codec::GROUPS;
use rand::Rng;
use serde::Deserialize;
use shrimply_inference::CodecSampling;
use shrimply_inference::{Activation::Silu, Gpu, KvCache, ReducedPrecision, Storage, Tensor};
use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::Path,
};

#[derive(Deserialize)]
struct Config {
    tts_model_type: String,
    tts_bos_token_id: usize,
    tts_eos_token_id: usize,
    tts_pad_token_id: usize,
    talker_config: Talker,
}
#[derive(Deserialize)]
struct Talker {
    hidden_size: usize,
    num_hidden_layers: usize,
    num_key_value_heads: usize,
    head_dim: usize,
    codec_bos_id: usize,
    codec_eos_token_id: usize,
    codec_nothink_id: usize,
    codec_think_id: usize,
    codec_think_bos_id: usize,
    codec_think_eos_id: usize,
    codec_pad_id: usize,
    codec_language_id: HashMap<String, usize>,
    #[serde(default)]
    spk_id: HashMap<String, usize>,
    #[serde(default)]
    spk_is_dialect: HashMap<String, serde_json::Value>,
}
#[derive(Deserialize)]
struct Generation {
    max_new_tokens: usize,
    repetition_penalty: f32,
    temperature: f32,
    top_k: usize,
    subtalker_temperature: f32,
    subtalker_top_k: usize,
}
#[derive(Clone)]
struct Reference {
    embedding: Tensor,
    codes: Option<Tensor>,
}
pub struct Qwen {
    g: Gpu,
    config: Config,
    generation: Generation,
    voices: VecDeque<(Box<[f32]>, Reference)>,
}
#[derive(Deserialize)]
pub struct Prompt {
    pub ids: Vec<usize>,
    pub instruction: Vec<usize>,
    pub speaker: Option<String>,
    pub language: String,
    #[serde(default)]
    pub reference: Vec<usize>,
}

impl Generation {
    fn sampling(&self, sample: bool, frame: Option<(usize, usize)>) -> CodecSampling {
        let (k, temperature) = if frame.is_some() {
            (self.top_k, self.temperature)
        } else {
            (self.subtalker_top_k, self.subtalker_temperature)
        };
        CodecSampling {
            top_k: if sample { k } else { 1 },
            temperature,
            draw: if sample { rand::rng().random() } else { 0. },
            eos: frame.map(|(stop, index)| (stop, index >= 2, self.repetition_penalty)),
        }
    }
}

impl Qwen {
    pub fn new(device: i32, cache: &Path, path: &Path, precision: &str) -> Result<Self> {
        let config: Config = serde_json::from_slice(&fs::read(path.join("config.json"))?)?;
        let generation: Generation =
            serde_json::from_slice(&fs::read(path.join("generation_config.json"))?)?;
        let t = &config.talker_config;
        ensure!(
            matches!(t.hidden_size, 1024 | 2048)
                && t.num_hidden_layers == 28
                && t.num_key_value_heads == 8
                && t.head_dim == 128,
            "unsupported Qwen3-TTS architecture"
        );
        let precision = ReducedPrecision::parse(precision)?;
        let mut g = Gpu::new(device, cache)?;
        g.load_with(&path.join("model.safetensors"), "", |key, shape| {
            if let Some(fmt) = precision
                && key.starts_with("talker.")
                // The residual codec predictor's gated MLP can exceed 147k
                // before its down projection, outside FP16's finite range.
                && !(matches!(fmt, ReducedPrecision::Fp16)
                    && key.starts_with("talker.code_predictor.") && key.ends_with(".mlp.down_proj.weight"))
                && shape.len() == 2
                && key.ends_with(".weight")
            {
                Storage::Packed(fmt)
            } else {
                Storage::Device
            }
        })?;
        g.trim_scratch(0);
        g.load_with(
            &path.join("speech_tokenizer/model.safetensors"),
            "",
            |k, _| {
                if k.starts_with("decoder.") || config.tts_model_type == "base" {
                    Storage::Device
                } else {
                    Storage::Skip
                }
            },
        )?;
        g.pack_audio_filters(|name| {
            !name.starts_with("decoder.upsample.")
                && !(name.starts_with("decoder.decoder.") && name.ends_with("block.1.conv.weight"))
        });
        g.trim_scratch(0);
        Ok(Self {
            g,
            config,
            generation,
            voices: VecDeque::new(),
        })
    }
    fn codec_input(&self, ids: &[usize]) -> Tensor {
        self.g.embedding("talker.model.codec_embedding.weight", ids)
    }
    fn text(&self, ids: &[usize]) -> Tensor {
        let g = &self.g;
        let x = g.embedding("talker.model.text_embedding.weight", ids);
        let y = g.linear(&x, "talker.text_projection.linear_fc1");
        g.linear(&g.act(&y, Silu), "talker.text_projection.linear_fc2")
    }
    fn reference(&mut self, audio: Vec<f32>, mel: &[f32], icl: bool) -> Result<Option<Reference>> {
        if self.config.tts_model_type != "base" {
            ensure!(
                audio.is_empty() && mel.is_empty() && !icl,
                "unexpected voice reference"
            );
            return Ok(None);
        }
        ensure!(
            (1280..=24000 * 15).contains(&audio.len()) && mel.len() == audio.len() / 256 * 128,
            "invalid voice reference"
        );
        let entry = if let Some(i) = self
            .voices
            .iter()
            .position(|(pcm, r)| pcm.as_ref() == audio && r.codes.is_some() == icl)
        {
            self.voices.remove(i).unwrap()
        } else {
            let embedding = speaker::encode(&self.g, mel);
            let codes = icl.then(|| codec::encode(&self.g, &audio));
            self.g.trim_scratch(0);
            (audio.into_boxed_slice(), Reference { embedding, codes })
        };
        let result = entry.1.clone();
        self.voices.push_front(entry);
        self.voices.truncate(8);
        Ok(Some(result))
    }
    fn residual_input(&self, index: usize, ids: &Tensor) -> Tensor {
        self.g.device_embedding(
            &format!("talker.code_predictor.model.codec_embedding.{index}.weight"),
            ids,
        )
    }
    fn prompt(&self, req: &Prompt, voice: Option<&Reference>) -> Result<(Tensor, Tensor, Tensor)> {
        let g = &self.g;
        let c = &self.config;
        let t = &c.talker_config;
        let speaker = req.speaker.as_deref().unwrap_or("").to_lowercase();
        let language = req.language.to_lowercase();
        let language = if matches!(language.as_str(), "chinese" | "auto") {
            t.spk_is_dialect
                .get(&speaker)
                .and_then(serde_json::Value::as_str)
                .unwrap_or(&language)
        } else {
            &language
        };
        let mut tags = if language == "auto" {
            vec![t.codec_nothink_id, t.codec_think_bos_id]
        } else {
            vec![
                t.codec_think_id,
                t.codec_think_bos_id,
                *t.codec_language_id
                    .get(language)
                    .context("unknown Qwen language")?,
            ]
        };
        tags.push(t.codec_think_eos_id);
        if !speaker.is_empty() {
            tags.push(*t.spk_id.get(&speaker).context("unknown Qwen speaker")?)
        }
        let mut role = req.instruction.clone();
        ensure!(req.ids.len() > 8, "empty Qwen text");
        role.extend_from_slice(&req.ids[..3]);
        let specials = self.text(&[c.tts_bos_token_id, c.tts_eos_token_id, c.tts_pad_token_id]);
        let [bos, eos, pad] = [0, 1, 2].map(|i| specials.slice(i, 1));
        let codec_pad = self.codec_input(&[t.codec_pad_id]);
        let mut x = g.cat(&self.text(&role), &g.add(&self.codec_input(&tags), &pad));
        if let Some(v) = voice {
            x = g.cat(&x, &g.add(&v.embedding, &pad));
        }
        x = g.cat(&x, &g.add(&codec_pad, &bos));
        let mut ids = req.reference.clone();
        ids.extend_from_slice(&req.ids[3..req.ids.len() - 5]);
        let words = g.cat(&self.text(&ids), &eos);
        let start = self.codec_input(&[t.codec_bos_id]);
        let Some(v) = voice else {
            x = g.cat(&x, &g.add(&words, &codec_pad));
            x = g.cat(&x, &g.add(&start, &pad));
            return Ok((x, pad.clone(), pad));
        };
        // Base aligns reference codes with the transcript and feeds any
        // remaining text alongside newly generated codec frames.
        let codec = if let Some(codes) = &v.codes {
            let mut sum =
                g.device_embedding("talker.model.codec_embedding.weight", &g.cols(codes, 0, 1));
            for i in 1..GROUPS {
                sum = g.add(&sum, &self.residual_input(i - 1, &g.cols(codes, i, 1)));
            }
            g.cat(&start, &sum)
        } else {
            start
        };
        let rows = codec.rows();
        let n = words.rows();
        let trailing = if n > rows {
            words.slice(rows, n - rows)
        } else {
            pad.clone()
        };
        let aligned = if rows <= n {
            words.slice(0, rows)
        } else {
            g.cat(&words, &g.repeat_rows(&pad, rows - n, rows - n))
        };
        Ok((g.cat(&x, &g.add(&aligned, &codec)), trailing, pad))
    }
    fn predict(
        &self,
        cache: &mut KvCache,
        hidden: &Tensor,
        frame: &Tensor,
        seen: &Tensor,
        sample: bool,
    ) -> Result<Tensor> {
        let g = &self.g;
        let mut sum = g.device_embedding("talker.model.codec_embedding.weight", &frame.slice(0, 1));
        let mut x = g.cat(hidden, &sum);
        cache.reset();
        for index in 0..GROUPS - 1 {
            if x.cols() != 1024 {
                x = g.linear(&x, "talker.code_predictor.small_to_mtp_projection");
            }
            let y = cache.qwen(g, x, "talker.code_predictor.model", GROUPS)?;
            let logits = g.linear(
                &y.slice(y.rows() - 1, 1),
                &format!("talker.code_predictor.lm_head.{index}"),
            );
            let id = frame.slice(index + 1, 1);
            g.codec_pick(&logits, seen, &id, self.generation.sampling(sample, None));
            x = self.residual_input(index, &id);
            sum = g.add(&sum, &x);
        }
        Ok(sum)
    }
    fn generate(&self, req: &Prompt, sample: bool, voice: Option<&Reference>) -> Result<Tensor> {
        let g = &self.g;
        let (mut x, trailing, pad) = self.prompt(req, voice)?;
        let cfg = &self.config.talker_config;
        let params = &self.generation;
        let max = x.rows() + params.max_new_tokens;
        let mut cache = KvCache::new(
            g,
            cfg.num_hidden_layers,
            cfg.num_key_value_heads * cfg.head_dim,
            x.rows(),
            128,
        )?;
        let mut predictor = KvCache::new(g, 5, 1024, GROUPS, 0)?;
        let codes = g.zeros(params.max_new_tokens, GROUPS);
        let seen = g.zeros(1, 2049);
        for i in 0..params.max_new_tokens {
            let y = cache.qwen(g, x, "talker.model", max)?;
            let hidden = y.slice(y.rows() - 1, 1);
            let logits = g.linear(&hidden, "talker.codec_head");
            let frame = codes.slice(i, 1).view(1);
            let first = frame.slice(0, 1);
            let eos = cfg.codec_eos_token_id;
            g.codec_pick(
                &logits,
                &seen,
                &first,
                params.sampling(sample, Some((eos, i))),
            );
            // Only the stop decision crosses the device boundary per audio frame.
            let token = first.read()[0];
            ensure!(token >= 0., "empty Qwen token distribution");
            if token as usize == eos {
                return Ok(codes.slice(0, i));
            }
            let embed = self.predict(&mut predictor, &hidden, &frame, &seen, sample)?;
            x = if i < trailing.rows() {
                g.add(&embed, &trailing.slice(i, 1))
            } else {
                g.add(&embed, &pad)
            };
        }
        anyhow::bail!("Qwen3-TTS generation exceeded the model token limit")
    }
    pub fn synthesize(
        &mut self,
        req: &Prompt,
        sample: bool,
        audio: Vec<f32>,
        mel: &[f32],
    ) -> Result<Vec<f32>> {
        let voice = self.reference(audio, mel, !req.reference.is_empty())?;
        let codes = self.generate(req, sample, voice.as_ref())?;
        let (previous, skip) = if let Some(reference) = voice.and_then(|v| v.codes) {
            (
                self.g.cat(&reference, &codes),
                reference.rows() * codec::SAMPLES,
            )
        } else {
            (codes, 0)
        };
        self.g.trim_scratch(0);
        let mut audio = codec::decode(&self.g, &previous)?;
        audio.drain(..skip);
        self.g.trim_scratch(64 * 1024 * 1024);
        Ok(audio)
    }
}
