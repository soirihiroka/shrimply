//! Offline fit of the two-layer decoder used by Ika's analytic landscape.
//! The output contains only dense weights. No image or spatial feature grid is stored.
use std::{array, env, fs};

type Sample = [f32; 8];
type Model = [f32; 280];

fn infer(w: &Model, x: Sample) -> ([f32; 16], Sample) {
    let mut h = [0.; 16];
    for (i, v) in h.iter_mut().enumerate() {
        *v = (w[128 + i] + (0..8).map(|j| w[i * 8 + j] * x[j]).sum::<f32>()).max(0.);
    }
    let y =
        array::from_fn(|i| w[272 + i] + (0..16).map(|j| w[144 + 16 * i + j] * h[j]).sum::<f32>());
    (h, y)
}

fn main() {
    let [color, normal, arm, height, encoding, output]: [String; 6] = env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .expect("albedo normals ARM displacement linear|srgb output.json");
    assert!(matches!(encoding.as_str(), "linear" | "srgb"));
    let maps = [color, normal, arm, height]
        .map(|path| image::open(path).expect("material scan").into_rgb8());
    assert!(
        maps.iter()
            .all(|im| im.dimensions() == maps[0].dimensions())
    );
    let mut state = 6571u32;
    let mut random = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 / 16777216.
    };
    let linear = |v: f32| {
        if v < 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    const N: usize = 32768;
    let mut data = Vec::with_capacity(N);
    for _ in 0..N {
        let x = (random() * maps[0].width() as f32) as u32;
        let y = (random() * maps[0].height() as f32) as u32;
        let [c, mut n, a, d] = maps
            .each_ref()
            .map(|im| im.get_pixel(x, y).0.map(|v| v as f32 / 255.));
        if encoding == "srgb" {
            n = n.map(linear);
        }
        let [r, g, b] = c.map(linear);
        let target = [r, g, b, a[0], n[0], n[1], a[1], d[0]];
        let latent = [
            d[0],
            r + 2. * g + b,
            r - b,
            r + b - 2. * g,
            a[0],
            a[1],
            n[0],
            n[1],
        ];
        data.push((latent, target));
    }
    // Transform ranks into normal scores and remove linear correlation. During
    // synthesis, band-limited 3D fields replace these eight latent coordinates.
    let mut scores: Vec<_> = (0..N)
        .map(|_| (0..12).map(|_| random()).sum::<f32>() - 6.)
        .collect();
    scores.sort_unstable_by(f32::total_cmp);
    let mut indices: Vec<_> = (0..N).collect();
    for i in 0..8 {
        indices.sort_unstable_by(|&a, &b| data[a].0[i].total_cmp(&data[b].0[i]));
        for (&k, &score) in indices.iter().zip(&scores) {
            data[k].0[i] = score;
        }
        for j in 0..i {
            let dot = data.iter().map(|(x, _)| x[i] * x[j]).sum::<f32>() / N as f32;
            for (x, _) in &mut data {
                x[i] -= dot * x[j];
            }
        }
        let rms = (data.iter().map(|(x, _)| x[i] * x[i]).sum::<f32>() / N as f32).sqrt();
        for (x, _) in &mut data {
            x[i] /= rms.max(1e-5);
        }
    }

    let mut w: Model = array::from_fn(|_| (random() - 0.5) * 0.45);
    let (mut m, mut v) = ([0.; 280], [0.; 280]);
    let (train, validation) = data.split_at(N - 2048);
    for step in 1..=4500 {
        let mut grad = [0.; 280];
        for _ in 0..64 {
            let (x, y) = train[(random() * train.len() as f32) as usize];
            let (h, p) = infer(&w, x);
            let mut hidden_grad = [0.; 16];
            for (j, (&prediction, &target)) in p.iter().zip(&y).enumerate() {
                let err = (prediction - target) / 64.;
                grad[272 + j] += err;
                for (k, &hidden) in h.iter().enumerate() {
                    if hidden == 0. {
                        continue;
                    }
                    let row = 144 + 16 * j + k;
                    grad[row] += err * hidden;
                    hidden_grad[k] += err * w[row];
                }
            }
            for (k, delta) in hidden_grad.into_iter().enumerate() {
                grad[128 + k] += delta;
                for (l, &input) in x.iter().enumerate() {
                    grad[k * 8 + l] += delta * input;
                }
            }
        }
        let rate = if step <= 3500 { 0.004 } else { 0.0007 };
        let alpha = rate * (1. - 0.999_f32.powi(step)).sqrt() / (1. - 0.9_f32.powi(step));
        for i in 0..w.len() {
            m[i] = 0.9 * m[i] + 0.1 * grad[i];
            v[i] = 0.999 * v[i] + 0.001 * grad[i] * grad[i];
            w[i] -= alpha * m[i] / (v[i].sqrt() + 1e-8);
        }
    }
    let mse = validation
        .iter()
        .map(|&(x, y)| {
            infer(&w, x)
                .1
                .into_iter()
                .zip(y)
                .map(|(a, b)| (a - b).powi(2))
                .sum::<f32>()
        })
        .sum::<f32>()
        / (8 * validation.len()) as f32;
    assert!(mse.is_finite());
    eprintln!("Validation reconstruction RMSE {:.5}", mse.sqrt());
    fs::write(output, serde_json::to_vec(w.as_slice()).unwrap()).unwrap();
}
