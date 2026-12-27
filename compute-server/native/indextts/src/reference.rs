use crate::{Activation::*, Attention, Gpu, Tensor};
use anyhow::{Result, ensure};
use rustfft::{FftPlanner, num_complex::Complex32};
use shrimply_inference::BatchPost;

fn resample(g: &Gpu, samples: &[f32], bank: &str, step: usize) -> Vec<f32> {
    let fir = g.mapped_weight(bank);
    let phases = g.shape(bank)[0];
    let taps = fir.len() / phases;
    let width = (taps - step) / 2;
    let len = (samples.len() * phases).div_ceil(step);
    let mut output = Vec::with_capacity(len);
    for i in (0..samples.len()).step_by(step) {
        for row in fir.chunks_exact(taps) {
            let mut value = 0.;
            for (j, &w) in row.iter().enumerate() {
                if let Some(&s) = samples.get((i + j).wrapping_sub(width)) {
                    value += w * s;
                }
            }
            output.push(value);
        }
    }
    output.truncate(len);
    output
}
fn features(g: &Gpu, samples: &[f32], bank: &str) -> Tensor {
    let mel = bank == "mel";
    let speaker = bank == "speaker_bank";
    let (fft, hop, window) = if mel {
        (1024, 256, g.mapped_weight("hann"))
    } else {
        (512, 160, g.mapped_weight("povey"))
    };
    let fft_plan = FftPlanner::new().plan_fft_forward(fft);
    let filters = g.weight(bank);
    let mut frames = Vec::new();
    let mut spec = vec![Complex32::default(); fft];
    for frame in samples.windows(window.len()).step_by(hop) {
        let mean = if mel {
            0.
        } else {
            frame.iter().sum::<f32>() / frame.len() as f32
        };
        for (i, &w) in window.iter().enumerate() {
            let mut v = frame[i] - mean;
            if !mel {
                v -= 0.97 * (frame[i.saturating_sub(1)] - mean);
                if !speaker {
                    v *= 32768.;
                }
            }
            spec[i] = Complex32::new(v * w, 0.);
        }
        spec[window.len()..].fill(Complex32::default());
        fft_plan.process(&mut spec);
        frames.extend(spec[..filters.cols()].iter().map(|x| {
            if mel {
                (x.norm_sqr() + 1e-9).sqrt()
            } else {
                x.norm_sqr()
            }
        }));
    }
    let data = g.mm(&g.upload(&frames, filters.cols()), filters);
    g.log_filterbank(&data, mel, speaker)
}
fn conformer(g: &Gpu, mut x: Tensor, pos: Option<&Tensor>, padded: bool, prefix: &str) -> Tensor {
    let valid = x.rows();
    let padding = padded.then(|| g.zeros(1, x.cols()));
    if let Some(row) = &padding {
        x = g.cat(&x, row);
    }
    let bert = pos.is_none();
    let speaker = prefix == "g.";
    for i in 0..if bert {
        17
    } else if speaker {
        6
    } else {
        4
    } {
        let key = if bert {
            format!("b.encoder.layers.{i}")
        } else {
            format!("{prefix}conditioning_encoder.encoders.{i}")
        };
        let stage = bert.then(|| g.stage(&format!("{key}.")));
        let g = stage.as_ref().unwrap_or(g);
        let norm = |x: &Tensor, k: &str| g.ln(x, &format!("{key}.{k}"));
        let feed = |x: &Tensor, k: &str| {
            let y = norm(x, &format!("{k}_layer_norm"));
            let y = g.act(
                &g.linear(&y, &format!("{key}.{k}.intermediate_dense")),
                Silu,
            );
            g.add_scaled(x, &g.linear(&y, &format!("{key}.{k}.output_dense")), 0.5)
        };
        if bert {
            x = feed(&x, "ffn1");
        }
        let y = norm(
            &x,
            if bert {
                "self_attn_layer_norm"
            } else {
                "norm_mha"
            },
        );
        let attn = format!("{key}.self_attn");
        let linear = |x: &Tensor, n: &str| g.linear(x, &format!("{attn}.linear_{n}"));
        let biases = pos.map(|_| {
            g.cat(
                g.weight(&format!("{attn}.pos_bias_u")),
                g.weight(&format!("{attn}.pos_bias_v")),
            )
        });
        let pp = pos.map(|p| linear(p, "pos"));
        let distance = pp
            .as_ref()
            .unwrap_or_else(|| g.weight(&format!("{attn}.distance_embedding.weight")));
        let kv = y.slice(0, valid);
        let z = g.attention(
            &linear(&y, "q"),
            &linear(&kv, "k"),
            &linear(&kv, "v"),
            Attention {
                heads: if bert {
                    16
                } else if speaker {
                    8
                } else {
                    4
                },
                distance: Some(distance),
                biases: biases.as_ref(),
                ..Default::default()
            },
        );
        x = g.add(&x, &linear(&z, "out"));
        let conv = format!("{key}.conv_module");
        let y = norm(
            &x,
            if bert {
                "conv_module.layer_norm"
            } else {
                "norm_conv"
            },
        );
        if let Some(row) = &padding {
            y.slice(valid, 1).copy(row);
        }
        let y = g.glu(&g.linear(&y, &format!("{conv}.pointwise_conv1")), false);
        let y = g.depthwise(&y, &format!("{conv}.depthwise_conv"), bert);
        let y = g.act(
            &norm(
                &y,
                if bert {
                    "conv_module.depthwise_layer_norm"
                } else {
                    "conv_module.norm"
                },
            ),
            Silu,
        );
        x = g.add(&x, &g.linear(&y, &format!("{conv}.pointwise_conv2")));
        x = if bert {
            norm(&feed(&x, "ffn2"), "final_layer_norm")
        } else {
            let y = g.act(
                &g.linear(&norm(&x, "norm_ff"), &format!("{key}.feed_forward.w_1")),
                Silu,
            );
            norm(
                &g.add(&x, &g.linear(&y, &format!("{key}.feed_forward.w_2"))),
                "norm_final",
            )
        };
    }
    x
}
fn conditioning(g: &Gpu, x: &Tensor, prefix: &str) -> Tensor {
    let root = format!("{prefix}conditioning_encoder");
    let y = g.conv2d(&x.view(1), &format!("{root}.embed.conv.0"), 1024, [2, 2], 0);
    let y = g.swap(&g.act(&y, Relu), 511, 512, 1).view(511 * 512);
    let y = g.scale(&g.linear(&y, &format!("{root}.embed.out.0")), 512f32.sqrt());
    let pos = g
        .weight(&format!("{root}.embed.pos_enc.pe"))
        .view(512)
        .slice(0, y.rows());
    let y = g.ln(
        &conformer(g, y, Some(&pos), false, prefix),
        &format!("{root}.after_norm"),
    );
    let key = format!("{prefix}perceiver_encoder");
    let ctx = g.linear(&y, &format!("{key}.proj_context"));
    let mut lat = g.weight(&format!("{key}.latents")).clone();
    for i in 0..2 {
        let layer = format!("{key}.layers.{i}");
        let linear = |x: &Tensor, k: &str| g.linear(x, &format!("{layer}.{k}"));
        let kv = linear(&g.cat(&lat, &ctx), "0.to_kv");
        let width = kv.cols() / 2;
        let v = g.attention(
            &linear(&lat, "0.to_q"),
            &g.cols(&kv, 0, width),
            &g.cols(&kv, width, width),
            Attention {
                heads: width / 64,
                ..Default::default()
            },
        );
        lat = g.add(&lat, &linear(&v, "0.to_out"));
        lat = g.add(&lat, &linear(&g.glu(&linear(&lat, "1.0"), true), "1.2"));
    }
    g.mul(
        &g.normalize(&lat, "", true, 0., lat.cols()),
        g.weight(&format!("{key}.norm.gamma")),
    )
}
fn emotion(g: &Gpu, x: &Tensor) -> Tensor {
    let y = conditioning(g, x, "g.emo_");
    g.linear(&g.linear(&y, "g.emovec_layer"), "g.emo_layer")
}
fn speaker(g: &Gpu, x: &Tensor) -> Tensor {
    let time = x.rows();
    let bn = |x: &Tensor, k: &str| g.batch_norm(x, &format!("s.head.{k}"), BatchPost::Linear);
    let conv = |x: &Tensor, k: &str, s: usize, p: usize| {
        g.conv2d(x, &format!("s.head.{k}"), time, [s, 1], p)
    };
    let y = g.swap(x, time, 80, 1).view(1);
    let mut y = g.act(&bn(&conv(&y, "conv1", 1, 1), "bn1"), Relu);
    for i in 1..=2 {
        for j in 0..2 {
            let block = format!("layer{i}.{j}.");
            let c = |x: &Tensor, k: &str, s, p| conv(x, &format!("{block}{k}"), s, p);
            let b = |x: &Tensor, k: &str| bn(x, &format!("{block}{k}"));
            let skip = if j == 0 {
                b(&c(&y, "shortcut.0", 2, 0), "shortcut.1")
            } else {
                y.clone()
            };
            let z = g.act(
                &b(&c(&y, "conv1", if j == 0 { 2 } else { 1 }, 1), "bn1"),
                Relu,
            );
            y = g.act(&g.add(&b(&c(&z, "conv2", 1, 1), "bn2"), &skip), Relu);
        }
    }
    let y = g.act(&bn(&conv(&y, "conv2", 2, 1), "bn2"), Relu);
    let y = g.swap(&g.swap(&y, 10, time, 32), 10, 32, 1).view(320);
    let norm =
        |x: &Tensor, k: &str| g.batch_norm(x, &format!("s.xvector.{k}.batchnorm"), BatchPost::Relu);
    let mut x = norm(
        &g.conv(&y, "s.xvector.tdnn.linear", 2, 1, 0),
        "tdnn.nonlinear",
    );
    for (i, (count, dilation)) in [(12, 1), (24, 2), (16, 2)].into_iter().enumerate() {
        for j in 1..=count {
            let key = format!("block{}.tdnnd{j}", i + 1);
            let y = g.linear(
                &norm(&x, &format!("{key}.nonlinear1")),
                &format!("s.xvector.{key}.linear1"),
            );
            let y = norm(&y, &format!("{key}.nonlinear2"));
            let k = format!("s.xvector.{key}.cam_layer");
            let local = g.conv(&y, &format!("{k}.linear_local"), 1, dilation, 0);
            let pooled = g.act(&g.linear(&g.stats(&y, 100), &format!("{k}.linear1")), Relu);
            let gates = g.act(&g.linear(&pooled, &format!("{k}.linear2")), Sigmoid);
            x = g.join(&x, &g.mul(&local, &g.repeat_rows(&gates, x.rows(), 100)));
        }
        let k = format!("transit{}", i + 1);
        x = g.linear(
            &norm(&x, &format!("{k}.nonlinear")),
            &format!("s.xvector.{k}.linear"),
        );
    }
    let x = g.stats(&norm(&x, "out_nonlinear"), 0);
    let x = g.linear(&x.view(x.size()), "s.xvector.dense.linear");
    g.batch_norm(&x, "s.xvector.dense.nonlinear.batchnorm", BatchPost::Linear)
}
pub struct Reference {
    pub nearest: std::cell::OnceCell<Tensor>,
    pub projected: Tensor,
    pub emotion: Tensor,
    pub style: Tensor,
    pub prompt: Tensor,
    pub mel: Tensor,
}
fn semantic(g: &Gpu, pcm: &[f32]) -> Result<(Vec<f32>, Tensor)> {
    ensure!(
        (2400..=360000).contains(&pcm.len()) && pcm.iter().all(|s| s.is_finite()),
        "expected finite mono audio between 0.1 and 15 seconds"
    );
    let audio = resample(g, pcm, "resample16000", 3);
    let features16 = features(g, &audio, "fbank");
    // SeamlessM4T pairs adjacent frames. An incomplete pair has a masked
    // projection but still occupies a query position in the encoder output.
    let padded = features16.rows() % 2 != 0;
    let features16 = features16.slice(0, features16.rows() & !1).view(160);
    let projection = g.linear(
        &g.ln(&features16, "b.feature_projection.layer_norm"),
        "b.feature_projection.projection",
    );
    let x = conformer(g, projection, None, padded, "b.");
    let cond = g.standardize(&x, g.weight("mean"), g.weight("std"));
    Ok((audio, cond))
}
pub fn audio_emotion(g: &Gpu, pcm: &[f32]) -> Result<Tensor> {
    let (_, cond) = semantic(g, pcm)?;
    Ok(emotion(&g.stage("g.emo"), &cond))
}
pub fn encode(
    g: &Gpu,
    pcm: &[f32],
    precision: Option<crate::ReducedPrecision>,
    multilingual: bool,
) -> Result<Reference> {
    let (audio, cond) = semantic(g, pcm)?;
    let emotion = emotion(&g.stage("g.emo"), &cond);
    let style = speaker(g, &features(g, &audio, "speaker_bank"));
    let audio = resample(g, pcm, "resample22050", 160);
    let padded = audio[1..385]
        .iter()
        .rev()
        .chain(&audio)
        .chain(audio[audio.len() - 385..audio.len() - 1].iter().rev())
        .copied()
        .collect::<Vec<_>>();
    let mel = features(g, &padded, "mel");
    let (projected, condition) = if multilingual {
        (g.linear(&style, "g.spk_emb_proj"), cond)
    } else {
        (
            conditioning(g, &cond, "g."),
            crate::render::quantize(g, &cond),
        )
    };
    let prompt = crate::render::regulate(g, &condition, mel.rows());
    Ok(Reference {
        nearest: Default::default(),
        projected: crate::decoder::rounded(g, projected, precision),
        emotion,
        style,
        prompt,
        mel,
    })
}
