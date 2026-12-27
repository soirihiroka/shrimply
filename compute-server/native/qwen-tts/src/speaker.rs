//! ECAPA-TDNN speaker embedding from a 24 kHz, 128-bin log-mel reference.
use shrimply_inference::{
    Activation::{Relu, Sigmoid, Tanh},
    Gpu, Tensor,
};

pub fn encode(g: &Gpu, mel: &[f32]) -> Tensor {
    let conv = |x: &Tensor, key: &str, dilation| {
        g.act(
            &g.conv(x, &format!("speaker_encoder.{key}.conv"), 1, dilation, 1),
            Relu,
        )
    };
    let mut x = conv(&g.upload(mel, 128), "blocks.0", 1);
    let mut levels = Vec::new();
    for i in 1..=3 {
        let key = format!("blocks.{i}");
        let y = conv(&x, &format!("{key}.tdnn1"), 1);
        let mut chunks = vec![g.cols(&y, 0, 64)];
        for j in 0..7 {
            let mut z = g.cols(&y, (j + 1) * 64, 64);
            if j > 0 {
                z = g.add(&z, &chunks[j]);
            }
            chunks.push(conv(&z, &format!("{key}.res2net_block.blocks.{j}"), i + 1));
        }
        let joined = chunks.into_iter().reduce(|a, b| g.join(&a, &b)).unwrap();
        let y = conv(&joined, &format!("{key}.tdnn2"), 1);
        let se = format!("speaker_encoder.{key}.se_block");
        let mean = g.image_mean(&y, 1);
        let h = g.act(&g.linear(&mean, &format!("{se}.conv1")), Relu);
        let scale = g.act(&g.linear(&h, &format!("{se}.conv2")), Sigmoid);
        x = g.add(&x, &g.mul(&y, &scale));
        levels.push(x.clone());
    }
    let joined = levels.into_iter().reduce(|a, b| g.join(&a, &b)).unwrap();
    let feats = conv(&joined, "mfa", 1);
    let context = g.join(&feats, &g.speaker_stats(&feats, None));
    let a = g.act(&conv(&context, "asp.tdnn", 1), Tanh);
    let logits = g.linear(&a, "speaker_encoder.asp.conv");
    g.linear(
        &g.speaker_stats(&feats, Some(&logits)),
        "speaker_encoder.fc",
    )
}
