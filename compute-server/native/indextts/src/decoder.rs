use crate::{Activation, Gpu, ReducedPrecision, Tensor};
use anyhow::{Result, ensure};
use rand::Rng;
use serde::Deserialize;
use shrimply_inference::KvCache;

const LAYERS: usize = 24;
const WIDTH: usize = 1280;
pub const KV_ROW_BYTES: usize = KvCache::row_bytes(LAYERS, WIDTH);

#[derive(Deserialize)]
pub struct Sampling {
    pub do_sample: bool,
    pub num_beams: usize,
    pub temperature: f32,
    pub top_k: usize,
    pub top_p: f32,
    pub typical_sampling: bool,
    pub typical_mass: f32,
    pub length_penalty: f32,
    pub repetition_penalty: f32,
    pub max_mel_tokens: usize,
}
#[derive(Clone, Default)]
struct Beam {
    tokens: Vec<usize>,
    rows: Vec<f32>,
    score: f32,
}
fn log_softmax(scores: &mut [f32]) {
    let max = scores.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let norm = scores.iter().map(|s| (s - max).exp()).sum::<f32>().ln();
    for x in scores {
        *x = (*x - max) - norm;
    }
}
fn candidates(logits: &[f32], cfg: &Sampling, limit: usize) -> Vec<(usize, f32)> {
    let min = if cfg.num_beams > 1 { 2 } else { 1 };
    let mut pairs = if limit != 0 {
        logits
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| (pair[0] as usize, pair[1]))
            .collect::<Vec<_>>()
    } else {
        let mut ids: Vec<_> = (0..logits.len()).collect();
        if cfg.typical_sampling {
            let mut lp = logits.to_vec();
            log_softmax(&mut lp);
            let h = -lp.iter().map(|s| s.exp() * s).sum::<f32>();
            ids.sort_unstable_by(|&a, &b| (lp[a] + h).abs().total_cmp(&(lp[b] + h).abs()));
            cut(&mut ids, cfg.typical_mass, min, |i| logits[i]);
        }
        ids.sort_unstable_by(|&a, &b| logits[b].total_cmp(&logits[a]).then(a.cmp(&b)));
        if cfg.top_k != 0 {
            ids.truncate(cfg.top_k.max(min));
        }
        ids.into_iter().map(|i| (i, logits[i])).collect()
    };
    if cfg.do_sample {
        for (_, score) in &mut pairs {
            *score /= cfg.temperature;
        }
        cut(&mut pairs, cfg.top_p, min, |(_, score)| score);
    }
    pairs
}
fn cut<T: Copy>(items: &mut Vec<T>, mass: f32, min: usize, score: impl Fn(T) -> f32) {
    let max = items
        .iter()
        .map(|&item| score(item))
        .fold(f32::NEG_INFINITY, f32::max);
    let weight = |&item: &T| (score(item) - max).exp();
    let mut left = mass * items.iter().map(weight).sum::<f32>();
    for (i, item) in items.iter().enumerate() {
        left -= weight(item);
        if left <= 0. && i + 1 >= min {
            items.truncate(i + 1);
            break;
        }
    }
}
pub fn rounded(g: &Gpu, x: Tensor, precision: Option<ReducedPrecision>) -> Tensor {
    match precision {
        Some(format) => g.act(&x, format.activation()),
        None => x,
    }
}
pub fn generate(
    g: &Gpu,
    text: &[usize],
    lang: Option<usize>,
    prefix: &Tensor,
    cfg: &Sampling,
    precision: Option<ReducedPrecision>,
) -> Result<(Vec<usize>, Option<Tensor>)> {
    ensure!(
        (1..=20).contains(&cfg.num_beams) && (1..=1815).contains(&cfg.max_mel_tokens),
        "invalid generation limits"
    );
    let cast = |x| rounded(g, x, precision);
    let projection = if cfg.do_sample {
        Gpu::sampled_projection
    } else {
        Gpu::linear
    };
    let mel = g.weight("g.mel_embedding.weight");
    let mpos = g.weight("g.mel_pos_embedding.emb.weight");
    let mut ids = vec![0];
    ids.extend(text.iter().copied().filter(|&v| v > 1));
    ids.push(1);
    let emb = cast(g.mapped_rows("g.text_embedding.weight", &ids));
    let emb = g.add(
        &emb,
        &g.weight("g.text_pos_embedding.emb.weight")
            .slice(0, ids.len()),
    );
    let emb = if let Some(lang) = lang {
        g.add(
            &cast(emb),
            &g.weight("g.lang_embedding.weight").slice(lang, 1),
        )
    } else {
        emb
    };
    let prefix = g.cat(prefix, &emb);
    let mut x = cast(g.cat(&prefix, &g.add(&mel.slice(8192, 1), &mpos.slice(0, 1))));
    let n = x.rows();
    let max_rows = n + cfg.max_mel_tokens * cfg.num_beams;
    let mut cache = KvCache::new(g, LAYERS, WIDTH, n, (max_rows - n).min(256))?;
    let mut beams = vec![Beam {
        rows: (0..n).map(|i| i as f32).collect(),
        ..Default::default()
    }];
    // IndexTTS 2.0 projects the GPT state before each winning token.
    // Record states in KV order to avoid replaying the entire transformer.
    let history = lang
        .is_none()
        .then(|| g.zeros(1 + (cfg.max_mel_tokens - 1) * cfg.num_beams, WIDTH));
    let mut done = Vec::<(f32, Beam)>::new();
    let mut rng = rand::rng();
    // Unbounded and typical sampling need the complete distribution.
    let many = cfg.num_beams > 1;
    let keep = if many { 2 * cfg.num_beams } else { 1 };
    let seen = (!many).then(|| g.zeros(1, mel.rows()));
    let limit = if !cfg.do_sample {
        keep
    } else if cfg.typical_sampling || cfg.top_k == 0 || cfg.top_k > 64 {
        0
    } else {
        cfg.top_k.max(if many { 2 } else { 1 })
    };
    for step in 0..cfg.max_mel_tokens {
        cache.reserve(g, x.rows(), max_rows)?;
        // Share one transfer for the beam ancestry and its acoustic tokens.
        let input = (many && step != 0).then(|| {
            let mut data = Vec::with_capacity(beams.len() * (n + 2 * step));
            for b in &beams {
                data.extend_from_slice(&b.rows);
            }
            for b in &beams {
                data.extend(b.tokens.iter().map(|&i| i as f32));
            }
            g.upload(&data, 1)
        });
        let count = beams.len() * (n + step);
        let idx = input.as_ref().map(|v| v.slice(0, count));
        let previous = input
            .as_ref()
            .map(|v| v.slice(count, step * beams.len()).view(step));
        for i in 0..LAYERS {
            let key = format!("g.gpt.h.{i}");
            // Packed projections already convert their inputs. Round their
            // outputs before residual addition or the GELU nonlinearity.
            let ln = |x: &Tensor, k| g.ln(x, &format!("{key}.ln_{k}"));
            let fc = |x: &Tensor, k: &str| cast(projection(g, x, &format!("{key}.{k}")));
            let qkv = fc(&ln(&x, 1), "attn.c_attn");
            let split = |j| g.cols(&qkv, j * WIDTH, WIDTH);
            let a = cache.attend(
                g,
                i,
                [&split(0usize), &split(1), &split(2)],
                idx.as_ref(),
                if step == 0 { 0 } else { n + step - 1 },
                64,
            );
            x = cast(g.add(&x, &fc(&a, "attn.c_proj")));
            let y = g.act(&fc(&ln(&x, 2), "mlp.c_fc"), Activation::GeluNew);
            x = cast(g.add(&x, &fc(&y, "mlp.c_proj")));
        }
        cache.used += x.rows();
        let last = if step == 0 { x.slice(n - 1, 1) } else { x };
        let hidden = g.ln(&cast(g.ln(&last, "g.gpt.ln_f")), "g.final_norm");
        if let Some(states) = &history {
            states
                .slice(cache.used - n + 1 - hidden.rows(), hidden.rows())
                .copy(&hidden);
        }
        let logits = cast(projection(g, &hidden, "g.mel_head"));
        let shortlist = g.mel_candidates(
            &logits,
            previous.as_ref().or(seen.as_ref()),
            (!many).then(|| beams[0].tokens.last().copied().unwrap_or(8192)),
            cfg.repetition_penalty,
            limit,
        );
        let values = shortlist.read();
        ensure!(
            values.iter().all(|v| v.is_finite()),
            "non-finite GPT output"
        );
        let mut choices = Vec::new();
        for (b, chunk) in values.chunks_exact(shortlist.cols()).enumerate() {
            for (id, prob) in candidates(chunk, cfg, limit) {
                let score = prob + beams[b].score;
                let rank = if cfg.do_sample {
                    score - (-rng.random_range(f32::MIN_POSITIVE..1.).ln()).ln()
                } else {
                    score
                };
                choices.push((rank, score, b, id));
            }
        }
        choices.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        choices.truncate(keep);
        choices.sort_unstable_by(|a, b| b.1.total_cmp(&a.1));
        let mut next = Vec::new();
        let mut tokens = Vec::new();
        for (rank, (_, score, b, id)) in choices.into_iter().enumerate() {
            let mut beam = beams[b].clone();
            beam.score = score;
            if id == 8193 || step + 1 == cfg.max_mel_tokens {
                if rank < cfg.num_beams {
                    if id != 8193 {
                        beam.tokens.push(id);
                    }
                    done.push((score / ((step + 1) as f32).powf(cfg.length_penalty), beam));
                }
            } else if next.len() < cfg.num_beams {
                beam.rows.push((cache.used + next.len()) as f32);
                beam.tokens.push(id);
                tokens.push(id);
                next.push(beam);
            }
        }
        done.sort_by(|a, b| b.0.total_cmp(&a.0));
        done.truncate(cfg.num_beams);
        if next.is_empty()
            || (done.len() == cfg.num_beams
                && done.last().unwrap().0
                    >= next[0].score / ((step + 1) as f32).powf(cfg.length_penalty))
        {
            break;
        }
        beams = next;
        x = cast(g.add(
            &g.embedding("g.mel_embedding.weight", &tokens),
            &mpos.slice(step + 1, 1),
        ));
    }
    let (_, winner) = done
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("no completed beams"))?;
    let out = winner.tokens;
    ensure!(!out.is_empty(), "no semantic tokens");
    let latent = history.map(|states| {
        let ids = winner.rows[n - 1..n - 1 + out.len()]
            .iter()
            .map(|&row| row as usize + 1 - n)
            .collect::<Vec<_>>();
        g.gather(&states, &ids)
    });
    Ok((out, latent))
}
pub fn classify(g: &Gpu, ids: &[usize]) -> Result<Vec<u32>> {
    ensure!(
        !ids.is_empty() && ids.len() < 32768,
        "emotion prompt too long"
    );
    let mut cache = KvCache::new(g, 28, 1024, ids.len(), 128)?;
    let table = g.weight("q.model.embed_tokens.weight");
    let mut x = g.gather(table, ids);
    let mut out = Vec::new();
    let max_rows = ids.len() + 2048;
    for _ in 0..2048 {
        let y = cache.qwen(g, x, "q.model", max_rows)?;
        let h = y.slice(y.rows() - 1, 1);
        let id = g.argmax(&g.mm(&h, table))?;
        if id == 151643 {
            break;
        }
        if id == 151668 {
            out.clear()
        } else {
            out.push(id as u32)
        }
        x = table.slice(id, 1);
    }
    Ok(out)
}
