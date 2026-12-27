mod decoder;
pub use decoder::KV_ROW_BYTES;
mod math;
mod reference;
mod render;
mod text;
use anyhow::{Context, Result, ensure};
use math::{HOP, RATE, Time};
use rand::Rng;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use shrimply_inference::{Activation, Attention, Gpu, ReducedPrecision, Storage, Tensor};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    rc::Rc,
};

// A decoder KV cache and vocoder activations use different buffer sizes.
// Return large blocks to CUDA between stages, keeping small reusable ones.
const STAGE_SCRATCH: usize = 64 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
enum Emotion {
    Speaker,
    Audio {
        strength: f32,
    },
    Factors {
        factors: HashMap<String, f32>,
        strength: f32,
        randomize: bool,
    },
    Text {
        text: Option<String>,
        strength: f32,
        randomize: bool,
    },
}
#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
enum Timing {
    SpeedFactor { factor: String },
    Duration { seconds: String },
}
#[derive(Deserialize)]
pub struct Request {
    text: String,
    language: Option<String>,
    segments: Option<Vec<Vec<usize>>>,
    glossary: Vec<text::Term>,
    max_text_tokens_per_segment: usize,
    sampling: decoder::Sampling,
    emotion: Emotion,
    timing: Timing,
    intersegment_silence: String,
}
pub struct Speech {
    pub audio: Vec<f32>,
    pub rate: usize,
    pub speed: Time,
    pub tokens: Vec<Vec<usize>>,
}
type Recent<T> = VecDeque<([u8; 32], T)>;

fn cached<T: Clone>(
    cache: &mut Recent<T>,
    bytes: &[u8],
    compute: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let hash = Sha256::digest(bytes).into();
    let result = if let Some(i) = cache.iter().position(|(key, _)| *key == hash) {
        cache.remove(i).unwrap().1
    } else {
        compute()?
    };
    cache.push_front((hash, result.clone()));
    cache.truncate(4);
    Ok(result)
}

pub struct Engine {
    root: PathBuf,
    g: Gpu,
    schedule: render::Schedule,
    front: Option<text::Frontend>,
    precision: Option<ReducedPrecision>,
    references: Recent<Rc<reference::Reference>>,
    audio_emotions: Recent<Tensor>,
    text_emotions: Recent<[f32; 8]>,
    classifier: Option<tokenizers::Tokenizer>,
}
impl Engine {
    pub fn new(dir: &Path, cache: &Path, device: i32, precision: &str) -> Result<Self> {
        let precision = ReducedPrecision::parse(precision)?;
        let revision = std::fs::read_to_string(dir.join("current"))?;
        ensure!(
            revision.len() == 64 && revision.bytes().all(|v| v.is_ascii_hexdigit()),
            "invalid asset revision"
        );
        let root = dir.join(revision);
        let manifest: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("manifest.json"))?)?;
        ensure!(
            manifest["version"] == 1,
            "unsupported IndexTTS asset version"
        );
        let front = if root.join("bpe.model").is_file() {
            None
        } else {
            Some(text::Frontend::new(&root)?)
        };
        let mut g = Gpu::new(device, cache)?;
        g.load_with(&root.join("model.safetensors"), "", |k, shape| {
            if k.starts_with("b.encoder.layers.")
                || k.starts_with("g.emo")
                || matches!(
                    k,
                    "g.text_embedding.weight"
                        | "hann"
                        | "povey"
                        | "resample16000"
                        | "resample22050"
                        | "a.models.cfm.estimator.t_embedder.freqs"
                )
            {
                Storage::Mapped
            } else if let Some(format) = precision
                && (k.starts_with("g.gpt.h.")
                    || k == "g.mel_head.weight"
                    || k == "g.spk_emb_proj.weight")
                && k.ends_with(".weight")
                && shape.len() == 2
            {
                Storage::Packed(format)
            } else if let Some(format) = precision
                && (k.starts_with("g.") || k == "emotions")
            {
                Storage::Rounded(format)
            } else {
                Storage::Device
            }
        })?;
        Ok(Self {
            schedule: render::Schedule::new(&g),
            root,
            g,
            front,
            precision,
            references: VecDeque::new(),
            audio_emotions: VecDeque::new(),
            text_emotions: VecDeque::new(),
            classifier: None,
        })
    }
    fn analyze(&mut self, text: &str) -> Result<[f32; 8]> {
        let g = &mut self.g;
        let classifier = &mut self.classifier;
        cached(&mut self.text_emotions, text.as_bytes(), || {
            if classifier.is_none() {
                let tokenizer =
                    tokenizers::Tokenizer::from_file(self.root.join("emotion-tokenizer.json"))
                        .map_err(anyhow::Error::from_boxed)?;
                g.trim_scratch(0);
                g.load_with(
                    &self.root.join("emotion-model.safetensors"),
                    "q.",
                    |key, shape| {
                        if let Some(format) = self.precision
                            && key.starts_with("q.model.layers.")
                            && shape.len() == 2
                        {
                            Storage::Packed(format)
                        } else {
                            Storage::Device
                        }
                    },
                )?;
                *classifier = Some(tokenizer);
            }
            let tokenizer = classifier.as_ref().unwrap();
            let prompt = format!(
                "System: 文本情感分类<|endoftext|>\nHuman: {text}<|endoftext|>\nAssistant:"
            );
            let ids = tokenizer
                .encode(prompt, false)
                .map_err(anyhow::Error::from_boxed)?;
            let out = decoder::classify(
                g,
                &ids.get_ids()
                    .iter()
                    .map(|i| *i as usize)
                    .collect::<Vec<_>>(),
            )?;
            let decoded = tokenizer
                .decode(&out, true)
                .map_err(anyhow::Error::from_boxed)?;
            let map = match serde_json::from_str::<HashMap<String, f32>>(&decoded) {
                Ok(m) => m,
                Err(_) => {
                    let mut m = HashMap::new();
                    for cap in fancy_regex::Regex::new(r#"([^\s":.,]+?)"?\s*:\s*([\d.]+)"#)?
                        .captures_iter(&decoded)
                    {
                        let c = cap?;
                        m.insert(c[1].to_owned(), c[2].parse()?);
                    }
                    m
                }
            };
            let mut values = [
                "高兴", "愤怒", "悲伤", "恐惧", "反感", "低落", "惊讶", "自然",
            ]
            .map(|k| map.get(k).copied().unwrap_or(0.));
            ensure!(
                values.iter().all(|v| (0.0..=1.2).contains(v)),
                "invalid emotion response"
            );
            let lower = text.to_lowercase();
            if [
                "低落",
                "melancholy",
                "melancholic",
                "depression",
                "depressed",
                "gloomy",
            ]
            .iter()
            .any(|k| lower.contains(k))
            {
                values.swap(2, 5);
            }
            if values == [0.; 8] {
                values[7] = 1.;
            }
            Ok(values)
        })
    }
    fn emotion(
        &mut self,
        r: &reference::Reference,
        req: &Request,
        audio: Option<&[f32]>,
    ) -> Result<Tensor> {
        let (mut values, strength, randomize) = match &req.emotion {
            Emotion::Speaker => return Ok(r.emotion.clone()),
            Emotion::Audio { strength } => {
                let pcm = audio.context("missing emotion audio")?;
                if *strength == 0. {
                    return Ok(r.emotion.clone());
                }
                let g = &self.g;
                let other = cached(&mut self.audio_emotions, bytemuck::cast_slice(pcm), || {
                    let result = reference::audio_emotion(g, pcm)?;
                    g.trim_scratch(STAGE_SCRATCH);
                    Ok(result)
                })?;
                if *strength == 1. {
                    return Ok(other);
                }
                return Ok(g.add_scaled(
                    &r.emotion,
                    &g.add_scaled(&other, &r.emotion, -1.),
                    *strength,
                ));
            }
            Emotion::Factors { strength: 0., .. } | Emotion::Text { strength: 0., .. } => {
                return Ok(r.emotion.clone());
            }
            Emotion::Factors {
                factors,
                strength,
                randomize,
            } => (
                [
                    "happy",
                    "angry",
                    "sad",
                    "afraid",
                    "disgusted",
                    "melancholic",
                    "surprised",
                    "calm",
                ]
                .map(|k| factors.get(k).copied().unwrap_or(0.)),
                strength,
                randomize,
            ),
            Emotion::Text {
                text,
                strength,
                randomize,
            } => (
                self.analyze(
                    text.as_deref()
                        .filter(|s| !s.is_empty())
                        .unwrap_or(&req.text),
                )?,
                strength,
                randomize,
            ),
        };
        for (v, bias) in values
            .iter_mut()
            .zip([0.9375, 0.875, 1., 1., 0.9375, 0.9375, 0.6875, 0.5625])
        {
            *v = v.max(0.) * bias;
        }
        let sum = values.iter().sum::<f32>();
        if sum == 0. {
            return Ok(r.emotion.clone());
        }
        let scale = strength * (0.8 / sum.max(0.8));
        let g = &self.g;
        // Exclusive ends of the eight prototype groups in model order.
        let ends = [3, 20, 22, 30, 34, 39, 49, 73];
        let prototypes = g.weight("emotions");
        let sampled;
        let rows = if *randomize {
            let mut begin = 0;
            let mut rng = rand::rng();
            let ids = ends.map(|end| {
                let i = rng.random_range(begin..end);
                begin = end;
                i as usize
            });
            sampled = g.gather(prototypes, &ids);
            &sampled
        } else {
            r.nearest
                .get_or_init(|| g.nearest_rows(&r.style, g.weight("styles"), prototypes, ends))
        };
        Ok(g.blend_rows(
            &r.emotion,
            rows,
            1. - sum * scale,
            values.map(|v| v * scale),
            self.precision,
        ))
    }
    pub fn synthesize(
        &mut self,
        mut req: Request,
        voice: &[f32],
        emotion: Option<&[f32]>,
        mut noise: Option<&[f32]>,
    ) -> Result<Speech> {
        let (lang, segments) = if let Some(front) = &mut self.front {
            let (lang, segments) = front.segments(
                &self.root,
                &req.text,
                req.language.as_deref().context("language required")?,
                &req.glossary,
                req.max_text_tokens_per_segment,
            )?;
            (Some(lang), segments)
        } else {
            let segments = req
                .segments
                .take()
                .context("missing IndexTTS 2.0 tokenization")?;
            ensure!(
                segments.iter().all(|ids| !ids.is_empty()
                    && ids.len() <= 600
                    && ids.iter().all(|&id| id <= 12000)),
                "invalid text tokens"
            );
            (None, segments)
        };
        ensure!(!segments.is_empty(), "no text tokens");
        let silence = req.intersegment_silence.parse::<Time>()?;
        ensure!(
            (Time::from_integer(0)..=Time::from_integer(10)).contains(&silence),
            "invalid silence"
        );
        let pause = math::round(silence * RATE as i128);
        let (speed, durations) = match req.timing {
            Timing::SpeedFactor { ref factor } => (factor.parse::<Time>()?, None),
            Timing::Duration { ref seconds } => (
                Time::from_integer(1),
                Some(math::durations(seconds.parse()?, silence, &segments)?),
            ),
        };
        ensure!(speed > Time::from_integer(0), "invalid speed");
        let r = cached(&mut self.references, bytemuck::cast_slice(voice), || {
            let r = Rc::new(reference::encode(
                &self.g,
                voice,
                self.precision,
                lang.is_some(),
            )?);
            self.g.trim_scratch(STAGE_SCRATCH);
            Ok(r)
        })?;
        let emo = if matches!(req.emotion, Emotion::Audio { .. }) && emotion == Some(voice) {
            r.emotion.clone()
        } else {
            self.emotion(&r, &req, emotion)?
        };
        let g = &self.g;
        let speed_tokens = if lang.is_some() {
            g.zeros(2, 1280)
        } else {
            g.gather(g.weight("g.speed_emb.weight"), &[1, 0])
        };
        let prefix = g.cat(
            &g.add(&r.projected, &decoder::rounded(g, emo, self.precision)),
            &speed_tokens,
        );
        let mut audio = Vec::new();
        let mut tokens = Vec::new();
        let mut natural_samples = pause * (segments.len() - 1);
        for (i, ids) in segments.iter().enumerate() {
            let (codes, latent) =
                decoder::generate(g, ids, lang, &prefix, &req.sampling, self.precision)?;
            let emb = render::decode(g, &codes, latent);
            g.trim_scratch(STAGE_SCRATCH);
            let natural = (emb.rows() * 43 / 25).max(1);
            natural_samples += natural * HOP;
            let target = durations.as_ref().map_or_else(
                || math::round(Time::from_integer(natural as i128) / speed).max(1),
                |d| d[i],
            );
            ensure!(
                target <= 8192 - r.mel.rows(),
                "duration exceeds acoustic model sequence limit"
            );
            let emb = if durations.is_some() && target != natural {
                let wav = render::render(g, &self.schedule, &emb, natural, &r, None)?;
                g.gather(&emb, &math::warp(&wav, emb.rows(), natural, target))
            } else {
                emb
            };
            if i > 0 {
                audio.resize(audio.len() + pause, 0.);
            }
            let segment_noise = if let Some(samples) = noise {
                let (segment, rest) = samples
                    .split_at_checked((r.mel.rows() + target) * 80)
                    .context("missing segment noise")?;
                noise = Some(rest);
                Some(segment)
            } else {
                None
            };
            audio.extend(render::render(
                g,
                &self.schedule,
                &emb,
                target,
                &r,
                segment_noise,
            )?);
            tokens.push(codes);
        }
        ensure!(noise.is_none_or(<[f32]>::is_empty), "unused acoustic noise");
        ensure!(audio.iter().all(|v| v.is_finite()), "non-finite output");
        Ok(Speech {
            speed: Time::new(natural_samples as i128, audio.len() as i128),
            audio,
            rate: RATE,
            tokens,
        })
    }
}
