use anyhow::{Result, ensure};
use shrimply_inference::{
    Activation::{Elu, Gelu},
    Attention, Gpu, Tensor,
};

pub const GROUPS: usize = 16;
pub const SAMPLES: usize = 1920;

fn quantized(g: &Gpu, frames: &Tensor) -> Tensor {
    let decode = |group: &str, range: std::ops::Range<usize>| {
        let key = format!("decoder.quantizer.rvq_{group}");
        let codes = range
            .enumerate()
            .map(|(i, channel)| {
                let ids = g.cols(frames, channel, 1);
                g.decode_codebook(&format!("{key}.vq.layers.{i}._codebook"), &ids)
            })
            .reduce(|sum, v| g.add(&sum, &v))
            .unwrap();
        g.linear(&codes, &format!("{key}.output_proj"))
    };
    g.add(&decode("first", 0..1), &decode("rest", 1..GROUPS))
}

fn transformer(g: &Gpu, mut x: Tensor, encoder: bool) -> Tensor {
    let root = if encoder {
        "encoder.encoder_transformer"
    } else {
        "decoder.pre_transformer"
    };
    let norm = |x: &Tensor, key: &str| g.normalize(x, key, !encoder, 1e-5, x.cols());
    for i in 0..8 {
        let key = format!("{root}.layers.{i}");
        let residual = |x: &Tensor, v: &Tensor, name: &str| {
            g.add(
                x,
                &g.mul(v, g.weight(&format!("{key}.{name}_layer_scale.scale"))),
            )
        };
        let y = norm(&x, &format!("{key}.input_layernorm"));
        let proj = |name: &str| g.linear(&y, &format!("{key}.self_attn.{name}_proj"));
        let a = g.attention(
            &g.codec_rotary(&proj("q")),
            &g.codec_rotary(&proj("k")),
            &proj("v"),
            Attention {
                heads: if encoder { 8 } else { 16 },
                causal: true,
                window: if encoder { 250 } else { 72 },
                ..Default::default()
            },
        );
        x = residual(
            &x,
            &g.linear(&a, &format!("{key}.self_attn.o_proj")),
            "self_attn",
        );
        let y = norm(&x, &format!("{key}.post_attention_layernorm"));
        let mlp = if encoder {
            let y = g.act(&g.linear(&y, &format!("{key}.mlp.fc1")), Gelu);
            g.linear(&y, &format!("{key}.mlp.fc2"))
        } else {
            let gate = g.swiglu(
                &g.linear(&y, &format!("{key}.mlp.gate_proj")),
                &g.linear(&y, &format!("{key}.mlp.up_proj")),
            );
            g.linear(&gate, &format!("{key}.mlp.down_proj"))
        };
        x = residual(&x, &mlp, "mlp");
    }
    if encoder {
        x
    } else {
        g.linear(
            &norm(&x, &format!("{root}.norm")),
            &format!("{root}.output_proj"),
        )
    }
}

pub fn encode(g: &Gpu, wav: &[f32]) -> Tensor {
    let root = "encoder.encoder.layers";
    let layer =
        |x: &Tensor, i: usize, stride| g.causal_conv(x, &format!("{root}.{i}.conv"), stride, 1);
    let mut x = layer(&g.upload(wav, 1), 0, 1);
    for (i, stride) in [4, 5, 6, 8].into_iter().enumerate() {
        let key = format!("{root}.{}.block", 3 * i + 1);
        let y = g.causal_conv(&g.act(&x, Elu), &format!("{key}.1.conv"), 1, 1);
        let y = g.linear(&g.act(&y, Elu), &format!("{key}.3.conv"));
        x = layer(&g.act(&g.add(&x, &y), Elu), 3 * i + 3, stride);
    }
    x = transformer(g, layer(&g.act(&x, Elu), 14, 1), true);
    // The final stride-two convolution uses replicate padding on both ends.
    let mut padded = g.cat(&g.repeat_rows(&x.slice(0, 1), 2, 2), &x);
    if !x.rows().is_multiple_of(2) {
        padded = g.cat(&padded, &x.slice(x.rows() - 1, 1));
    }
    let x = g
        .causal_conv(&padded, "encoder.downsample.conv", 2, 1)
        .slice(1, x.rows().div_ceil(2));
    let frames = g.zeros(GROUPS, x.rows());
    for (name, range) in [("semantic", 0..1), ("acoustic", 1..GROUPS)] {
        let group = format!("encoder.quantizer.{name}_residual_vector_quantizer");
        let mut residual = g.linear(&x, &format!("{group}.input_proj"));
        for (i, channel) in range.enumerate() {
            let (next, ids) = g.encode_codebook(&residual, &format!("{group}.layers.{i}.codebook"));
            frames.slice(channel, 1).copy(&ids);
            residual = next;
        }
    }
    g.swap(&frames, GROUPS, x.rows(), 1).view(GROUPS)
}

fn waveform(g: &Gpu, frames: &Tensor) -> Tensor {
    let y = g.causal_conv(&quantized(g, frames), "decoder.pre_conv.conv", 1, 1);
    let mut x = transformer(g, g.linear(&y, "decoder.pre_transformer.input_proj"), false);
    for i in 0..2 {
        let name = format!("decoder.upsample.{i}");
        x = g.causal_upsample(&x, &format!("{name}.0.conv"), 2);
        let key = format!("{name}.1");
        let y = g.depthwise(&x, &format!("{key}.dwconv.conv"), true);
        let y = g.normalize(&y, &format!("{key}.norm"), false, 1e-6, y.cols());
        let y = g.act(&g.linear(&y, &format!("{key}.pwconv1")), Gelu);
        let y = g.linear(&y, &format!("{key}.pwconv2"));
        x = g.add(&x, &g.mul(&y, g.weight(&format!("{key}.gamma"))));
    }
    x = g.causal_conv(&x, "decoder.decoder.0.conv", 1, 1);
    for (i, stride) in [8, 5, 4, 3].into_iter().enumerate() {
        let block = format!("decoder.decoder.{}.block", i + 1);
        let y = g.snake_beta(&x, &format!("{block}.0"));
        x = g.causal_upsample(&y, &format!("{block}.1.conv"), stride);
        for (j, dilation) in [1, 3, 9].into_iter().enumerate() {
            let unit = format!("{block}.{}", j + 2);
            let y = g.snake_beta(&x, &format!("{unit}.act1"));
            let y = g.causal_conv(&y, &format!("{unit}.conv1.conv"), 1, dilation);
            let y = g.snake_beta(&y, &format!("{unit}.act2"));
            x = g.add(&x, &g.linear(&y, &format!("{unit}.conv2.conv")));
        }
    }
    g.causal_conv(
        &g.snake_beta(&x, "decoder.decoder.5"),
        "decoder.decoder.6.conv",
        1,
        1,
    )
}

pub fn decode(g: &Gpu, frames: &Tensor) -> Result<Vec<f32>> {
    // Preserve the reference decoder's 300-frame chunks and left context.
    let mut audio = Vec::with_capacity(frames.rows() * SAMPLES);
    for start in (0..frames.rows()).step_by(300) {
        let context = start.min(25);
        let end = (start + 300).min(frames.rows());
        let y = waveform(g, &frames.slice(start - context, end - start + context));
        let samples = y.slice(context * SAMPLES, (end - start) * SAMPLES).read();
        ensure!(
            samples.iter().all(|v| v.is_finite()),
            "non-finite Qwen audio"
        );
        audio.extend(samples.into_iter().map(|v| v.clamp(-1., 1.)));
    }
    Ok(audio)
}
