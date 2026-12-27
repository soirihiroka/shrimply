use super::*;

const SCRATCH: &str = "depth_head.scratch";

fn upsample(g: &Gpu, x: &Tensor, index: usize, width: usize) -> Tensor {
    let key = format!("depth_head.resize_layers.{index}");
    let w = g.weight(&format!("{key}.weight"));
    let b = g.weight(&format!("{key}.bias"));
    let scale = 4 >> index;
    let y = g.mm(x, &g.swap(w, w.rows(), w.cols(), 1));
    let y = g.swap(&y, b.size(), scale * scale, 1);
    let y = g.swap(&y, width, scale, scale * b.size()).view(b.size());
    g.add(&y, b)
}

fn residual(g: &Gpu, x: &Tensor, key: &str, width: usize) -> Tensor {
    // The reference's first ReLU is in-place on the residual branch.
    let skip = g.act(x, Relu);
    let y = g.image_conv(&skip, &format!("{key}.conv1"), width, 1, [1, 1]);
    let y = g.image_conv(&g.act(&y, Relu), &format!("{key}.conv2"), width, 1, [1, 1]);
    g.add(&skip, &y)
}

impl Vggt {
    pub(super) fn depth(&self, taps: &[Tensor], frame: usize, h: usize) -> Vec<f32> {
        let g = &self.0;
        let aspect = 37. / h as f32;
        let mut prev = None;
        for i in (0..4).rev() {
            let token = taps[i].slice(frame * (37 * h + 5) + 5, 37 * h);
            let y = g.linear(
                &g.ln(&token, "depth_head.norm"),
                &format!("depth_head.projects.{i}"),
            );
            let y = g.vggt_grid(&y, 37, aspect);
            let (y, width) = match i {
                0 | 1 => (upsample(g, &y, i, 37), 37 * (4 >> i)),
                2 => (y, 37),
                _ => (
                    g.image_conv(&y, "depth_head.resize_layers.3", 37, 1, [2, 2]),
                    19,
                ),
            };
            let y = g.image_conv(
                &y,
                &format!("{SCRATCH}.layer{}_rn", i + 1),
                width,
                1,
                [1, 1],
            );
            let key = format!("{SCRATCH}.refinenet{}", i + 1);
            let y = if let Some(last) = prev {
                g.add(
                    &last,
                    &residual(g, &y, &format!("{key}.resConfUnit1"), width),
                )
            } else {
                y
            };
            let y = residual(g, &y, &format!("{key}.resConfUnit2"), width);
            let y = g.bilinear_corners(&y, width, 37 * (8 >> i), h * (8 >> i));
            prev = Some(g.linear(&y, &format!("{key}.out_conv")));
        }
        let y = g.image_conv(
            &prev.unwrap(),
            "depth_head.scratch.output_conv1",
            37 * 8,
            1,
            [1, 1],
        );
        let y = g.bilinear_corners(&y, 37 * 8, 518, h * 14);
        let y = g.vggt_grid(&y, 518, aspect);
        let y = g.image_conv(&y, "depth_head.scratch.output_conv2.0", 518, 1, [1, 1]);
        g.linear(&g.act(&y, Relu), "depth_head.scratch.output_conv2.2")
            .read()
    }
}
