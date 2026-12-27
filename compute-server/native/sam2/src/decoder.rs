use super::*;
use shrimply_inference::Activation::{Gelu, Relu};

fn mlp(g: &Gpu, key: &str, x: &Tensor, deep: bool) -> Tensor {
    let mut y = g.act(&g.linear(x, &format!("{key}.proj_in")), Relu);
    if deep {
        y = g.act(&g.linear(&y, &format!("{key}.layers.0")), Relu);
    }
    g.linear(&y, &format!("{key}.proj_out"))
}

fn attend(g: &Gpu, key: &str, q: &Tensor, k: &Tensor, v: &Tensor) -> Tensor {
    let q = g.linear(q, &format!("{key}.q_proj"));
    let k = g.linear(k, &format!("{key}.k_proj"));
    let v = g.linear(v, &format!("{key}.v_proj"));
    let out = g.dense_attention(&q, &k, &v, 1, 8);
    g.linear(&out, &format!("{key}.o_proj"))
}

pub(super) struct Mask {
    pub logits: Tensor,
    pub pointer: Tensor,
    pub score: Tensor,
}

impl Sam2 {
    fn two_way(&self, image: &Tensor, points: &[Point]) -> (Tensor, Tensor) {
        let g = &self.g;
        let position = &self.position.image;
        let tokens = g.cat(&self.output_tokens, &self.position.prompts(g, points));
        let mut q = tokens.clone();
        let mut k = g.add(image, g.weight("prompt_encoder.no_mask_embed.weight"));
        for layer in 0..2 {
            let base = format!("mask_decoder.transformer.layers.{layer}");
            let attention = |name: &str, q: &Tensor, k: &Tensor, v: &Tensor| {
                attend(g, &format!("{base}.{name}"), q, k, v)
            };
            let norm = |x: &Tensor, i| g.ln(x, &format!("{base}.layer_norm{i}"));
            if layer == 0 {
                q = attention("self_attn", &q, &q, &q);
            } else {
                let pos = g.add(&q, &tokens);
                q = g.add(&q, &attention("self_attn", &pos, &pos, &q));
            }
            q = norm(&q, 1);
            let spatial = g.add(&k, position);
            let y = attention(
                "cross_attn_token_to_image",
                &g.add(&q, &tokens),
                &spatial,
                &k,
            );
            q = norm(&g.add(&q, &y), 2);
            q = norm(&g.add(&q, &mlp(g, &format!("{base}.mlp"), &q, false)), 3);
            let y = attention(
                "cross_attn_image_to_token",
                &spatial,
                &g.add(&q, &tokens),
                &q,
            );
            k = norm(&g.add(&k, &y), 4);
        }
        let y = attend(
            g,
            "mask_decoder.transformer.final_attn_token_to_image",
            &g.add(&q, &tokens),
            &g.add(&k, position),
            &k,
        );
        (
            g.ln(
                &g.add(&q, &y),
                "mask_decoder.transformer.layer_norm_final_attn",
            ),
            k,
        )
    }

    pub(super) fn decode(&self, features: &[Tensor; 3], image: &Tensor, points: &[Point]) -> Mask {
        let g = &self.g;
        let (q, k) = self.two_way(image, points);
        let head = |name: &str, i| mlp(g, &format!("mask_decoder.{name}"), &q.slice(i, 1), true);
        let score = head("pred_obj_score_head", 0);
        let y = g.add(
            &g.pixel_shuffle(&k, "mask_decoder.upscale_conv1", 64),
            &features[1],
        );
        let y = g.act(&norm_layer(g, &y, "mask_decoder.upscale_layer_norm"), Gelu);
        let y = g.act(
            &g.add(
                &g.pixel_shuffle(&y, "mask_decoder.upscale_conv2", 128),
                &features[0],
            ),
            Gelu,
        );
        let hyper = |i: usize| head(&format!("output_hypernetworks_mlps.{i}"), i + 2);
        let primary = (points.len() > 1).then(|| hyper(0));
        let check = primary.as_ref().map(|h| g.mm(&y, h));
        let choice = g.sam_choice(&head("iou_prediction_head", 1), check.as_ref());
        let candidates = g.cat(&g.cat(&hyper(1), &hyper(2)), &hyper(3));
        let all = if let Some(primary) = primary {
            g.cat(&primary, &candidates)
        } else {
            candidates
        };
        let logits = g.mm(&y, &g.gather_rows(&all, &choice.slice(0, 1)));
        let token = g.gather_rows(&q.slice(2, 4), &choice.slice(1, 1));
        let pointer = mlp(g, "object_pointer_proj", &token, true);
        Mask {
            logits: g.sam_visible(&logits, &score, None),
            pointer: g.sam_visible(&pointer, &score, Some(g.weight("no_object_pointer"))),
            score,
        }
    }
}
