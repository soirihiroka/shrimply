use crate::{Activation::*, Gpu, Tensor, reference::Reference};
use anyhow::{Result, ensure};
use rand_distr::{Distribution, StandardNormal};

fn codec(g: &Gpu, x: &Tensor, key: &str) -> Tensor {
    let mut x = g.normalize(
        &g.conv(x, &format!("{key}.0.embed"), 1, 1, 0),
        &format!("{key}.0.norm"),
        false,
        1e-6,
        384,
    );
    for i in 0..12 {
        let k = format!("{key}.0.convnext.{i}");
        let y = g.normalize(
            &g.depthwise(&x, &format!("{k}.dwconv"), false),
            &format!("{k}.norm"),
            false,
            1e-6,
            384,
        );
        let y = g.act(&g.linear(&y, &format!("{k}.pwconv1")), Gelu);
        x = g.add(
            &x,
            &g.mul(
                &g.linear(&y, &format!("{k}.pwconv2")),
                g.weight(&format!("{k}.gamma")),
            ),
        );
    }
    g.linear(
        &g.normalize(&x, &format!("{key}.0.final_layer_norm"), false, 1e-6, 384),
        &format!("{key}.1"),
    )
}
pub fn quantize(g: &Gpu, cond: &Tensor) -> Tensor {
    let z = codec(g, cond, "c.encoder");
    let q = g.linear(&z, "c.quantizer.quantizers.0.in_project");
    let book = g.weight("c.quantizer.quantizers.0.codebook.weight");
    let codes = g.nearest_codes(&q, book);
    g.linear(&codes, "c.quantizer.quantizers.0.out_project")
}
pub fn decode(g: &Gpu, tokens: &[usize], latent: Option<Tensor>) -> Tensor {
    let codes = g.gather(g.weight("c.quantizer.quantizers.0.codebook.weight"), tokens);
    let x = g.linear(&codes, "c.quantizer.quantizers.0.out_project");
    if let Some(mut y) = latent {
        for i in 0..3 {
            y = g.linear(&y, &format!("a.models.gpt_layer.{i}"));
        }
        return g.add(&x, &y);
    }
    let x = codec(g, &x, "c.decoder");
    g.conv(&g.repeat_rows(&x, x.rows() * 2, 2), "c.up", 1, 1, 0)
}
pub fn regulate(g: &Gpu, x: &Tensor, len: usize) -> Tensor {
    let mut x = g.resize(
        &g.linear(x, "a.models.length_regulator.content_in_proj"),
        len,
    );
    for i in (0..12).step_by(3) {
        x = g.conv(&x, &format!("a.models.length_regulator.model.{i}"), 1, 1, 0);
        x = g.act(
            &g.normalize(
                &x,
                &format!("a.models.length_regulator.model.{}", i + 1),
                false,
                1e-5,
                x.size(),
            ),
            Mish,
        );
    }
    g.linear(&x, "a.models.length_regulator.model.12")
}
const ROOT: &str = "a.models.cfm.estimator";
const STEPS: usize = 25;

// The flow schedule and all its modulation projections depend only on the model.
// Project the timesteps in a batch and broadcast each row to both guidance branches.
pub struct Schedule {
    layers: [(Tensor, Tensor); 13],
    norm: Tensor,
    wavenet: Tensor,
    output: Tensor,
}
impl Schedule {
    pub fn new(g: &Gpu) -> Self {
        let freq = g.mapped_weight(&format!("{ROOT}.t_embedder.freqs"));
        let mut table = Vec::new();
        for i in 0..STEPS {
            let phase = |f: &f32| 1000. * (i as f32 / STEPS as f32) * f;
            table.extend(freq.iter().map(|f| phase(f).cos()));
            table.extend(freq.iter().map(|f| phase(f).sin()));
        }
        let table = g.upload(&table, 256);
        let embed = |suffix: &str| {
            let k = format!("{ROOT}.t_embedder{suffix}.mlp");
            let x = g.act(&g.linear(&table, &format!("{k}.0")), Silu);
            g.linear(&x, &format!("{k}.2"))
        };
        let (t1, t2) = (embed(""), embed("2"));

        let project = |key: &str| g.linear(&t1, &format!("{ROOT}.transformer.{key}.project_layer"));
        let layers = std::array::from_fn(|i| {
            (
                project(&format!("layers.{i}.attention_norm")),
                project(&format!("layers.{i}.ffn_norm")),
            )
        });
        Self {
            layers,
            norm: project("norm"),
            wavenet: g.linear(&t2, &format!("{ROOT}.wavenet.cond_layer.conv.conv")),
            output: g.linear(
                &g.act(&t1, Silu),
                &format!("{ROOT}.final_layer.adaLN_modulation.1"),
            ),
        }
    }
}
fn transformer(g: &Gpu, mut x: Tensor, schedule: &Schedule, step: usize) -> Tensor {
    let norm = |x: &Tensor, key: &str, wb: &Tensor| {
        g.adaptive(
            x,
            Some(g.weight(&format!("{key}.norm.weight"))),
            &wb.slice(step, 1),
        )
    };

    let mut skip = Vec::new();
    for (i, (attention, ffn)) in schedule.layers.iter().enumerate() {
        let k = format!("{ROOT}.transformer.layers.{i}");
        if i > 6 {
            x = g.linear(
                &g.join(&x, &skip.pop().unwrap()),
                &format!("{k}.skip_in_linear"),
            );
        }
        let input = norm(&x, &format!("{k}.attention_norm"), attention);
        let qkv = g.linear(&input, &format!("{k}.attention.wqkv"));
        let y = g.rotary_attention(&qkv, 2, 8);
        x = g.add(&x, &g.linear(&y, &format!("{k}.attention.wo")));
        let y = norm(&x, &format!("{k}.ffn_norm"), ffn);
        let ff = |x: &Tensor, j| g.linear(x, &format!("{k}.feed_forward.w{j}"));
        x = g.add(&x, &ff(&g.swiglu(&ff(&y, 1), &ff(&y, 3)), 2));
        if i < 6 {
            skip.push(x.clone())
        }
    }
    norm(&x, &format!("{ROOT}.transformer.norm"), &schedule.norm)
}
fn wavenet(g: &Gpu, x: &Tensor, cond: &Tensor) -> Tensor {
    let conv = |x: &Tensor, k: &str| g.conv(x, &format!("{ROOT}.wavenet.{k}.conv.conv"), 1, 1, 2);
    let mut x = g.linear(x, &format!("{ROOT}.conv1"));
    let mut out = g.zeros(x.rows(), 512);
    for i in 0..8 {
        let a = conv(&x, &format!("in_layers.{i}"));
        let b = conv(&g.tanh_gate(&a, cond, i), &format!("res_skip_layers.{i}"));
        if i < 7 {
            x = g.add(&x, &g.cols(&b, 0, 512));
            out = g.add(&out, &g.cols(&b, 512, 512));
        } else {
            out = g.add(&out, &b)
        }
    }
    out
}
fn vocoder(g: &Gpu, mel: &Tensor) -> Tensor {
    let mut x = g.conv(mel, "v.conv_pre", 1, 1, 0);
    for (i, s) in [4, 4, 2, 2, 2, 2].into_iter().enumerate() {
        x = g.upsample(&x, &format!("v.ups.{i}.0"), s);
        let block = |b| {
            let key = format!("v.resblocks.{}", 3 * i + b);
            let mut x = x.clone();
            for (j, d) in [1, 3, 5].into_iter().enumerate() {
                let act = |x: &Tensor, n| g.snake(x, &format!("{key}.activations.{n}"));
                let y = g.conv(&act(&x, 2 * j), &format!("{key}.convs1.{j}"), 1, d, 0);
                x = g.add(
                    &x,
                    &g.conv(&act(&y, 2 * j + 1), &format!("{key}.convs2.{j}"), 1, 1, 0),
                );
            }
            x
        };
        x = g.scale(
            &g.add(&g.add(&block(0usize), &block(1)), &block(2)),
            1. / 3.,
        );
    }
    g.act(
        &g.conv(&g.snake(&x, "v.activation_post"), "v.conv_post", 1, 1, 0),
        Clamp,
    )
}
pub fn render(
    g: &Gpu,
    schedule: &Schedule,
    emb: &Tensor,
    frames: usize,
    r: &Reference,
    noise: Option<&[f32]>,
) -> Result<Vec<f32>> {
    let plen = r.mel.rows();
    let n = plen + frames;
    ensure!(
        frames > 0 && n <= 8192,
        "acoustic length exceeds 8192 frames"
    );
    let fixed = {
        let condition = g.cat(&r.prompt, &regulate(g, emb, frames));
        let pair = |x: &Tensor| g.cat(x, &g.zeros(x.rows(), x.cols()));
        let prompt = pair(&g.cat(&r.mel, &g.zeros(frames, 80)));
        let style = g.repeat_rows(&pair(&r.style), 2 * n, n);
        let cond = g.linear(&pair(&condition), &format!("{ROOT}.cond_projection"));
        g.join(&g.join(&prompt, &cond), &style)
    };
    let mut rng = rand::rng();
    let mut samples = if let Some(data) = noise {
        ensure!(data.len() == n * 80, "noise length mismatch");
        data.to_vec()
    } else {
        (0..n * 80)
            .map(|_| StandardNormal.sample(&mut rng))
            .collect()
    };
    samples[..plen * 80].fill(0.);
    let mut sample = g.upload(&samples, 80);
    for step in 0..STEPS {
        let x = g.linear(
            &g.join(&sample, &fixed),
            &format!("{ROOT}.cond_x_merge_linear"),
        );
        let x = transformer(g, x, schedule, step);
        let x = g.linear(&g.join(&x, &sample), &format!("{ROOT}.skip_linear"));
        let y = g.add(
            &wavenet(g, &x, &schedule.wavenet.slice(step, 1)),
            &g.linear(&x, &format!("{ROOT}.res_projection")),
        );
        let y = g.adaptive(&y, None, &schedule.output.slice(step, 1));
        let y = g.linear(
            &g.linear(&y, &format!("{ROOT}.final_layer.linear")),
            &format!("{ROOT}.conv2"),
        );
        sample = g.flow_step(
            &sample,
            &y,
            plen,
            ((step + 1) as f32 / STEPS as f32) - (step as f32 / STEPS as f32),
        );
    }
    drop(fixed);
    g.trim_scratch(super::STAGE_SCRATCH);
    let audio = vocoder(g, &sample.slice(plen, frames)).read();
    g.trim_scratch(256 * 1024 * 1024);
    Ok(audio)
}
