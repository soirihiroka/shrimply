use super::*;

impl Gpu {
    pub fn bilinear_corners(&self, x: &Tensor, width: usize, w: usize, h: usize) -> Tensor {
        assert!(x.rows.is_multiple_of(width));
        let output = self.alloc(w * h, x.cols);
        self.dispatch(
            kernel::BILINEAR_CORNERS,
            kernel::BilinearCornersParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                cols: output.cols as u32,
                width: w as u32,
                height: h as u32,
                src_width: width as u32,
                src_height: (x.rows / width) as u32,
            },
            output.size(),
        );
        output
    }
    pub fn vggt_grid(&self, x: &Tensor, width: usize, aspect: f32) -> Tensor {
        assert!(x.cols.is_multiple_of(4) && x.rows.is_multiple_of(width));
        let span = (aspect * aspect + 1.).sqrt().recip();
        let output = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::VGGT_GRID,
            kernel::VggtGridParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                cols: output.cols as u32,
                width: width as u32,
                height: (x.rows / width) as u32,
                span_x: aspect * span,
                span_y: span,
            },
            output.size(),
        );
        output
    }
    pub fn vggt_rotary(&self, x: &Tensor, rot: &Tensor) -> Tensor {
        assert!(x.cols.is_multiple_of(64) && rot.cols == 64);
        let output = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::VGGT_ROTARY,
            kernel::VggtRotaryParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                rotation: self.ptr(rot),
                count: output.size() as u32,
                cols: output.cols as u32,
                length: rot.rows as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
    pub fn softmax(&self, x: &Tensor) -> Tensor {
        let out = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::SOFTMAX,
            kernel::SoftmaxParams {
                dst: self.ptr(&out),
                logits: self.ptr(x),
                count: out.size() as u32,
                cols: out.cols as u32,
            },
            x.rows * 32,
        );
        out
    }
}

impl Gpu {
    pub fn match_ratios(&self, mean: &Tensor) -> Vec<f32> {
        assert!(mean.cols.is_multiple_of(2));
        let n = mean.cols / 2;
        let norm = self.alloc(mean.rows, 1);
        self.dispatch(
            kernel::MATCH_MAX,
            kernel::MatchMaxParams {
                dst: self.ptr(&norm),
                mean: self.ptr(mean),
                elements: norm.size() as u32,
                count: n as u32,
            },
            mean.rows * 32,
        );
        {
            let output = self.alloc(n, 1);
            self.dispatch(
                kernel::MATCH_RATIOS,
                kernel::MatchRatiosParams {
                    dst: self.ptr(&output),
                    mean: self.ptr(mean),
                    norm: self.ptr(&norm),
                    count: output.size() as u32,
                    rows: mean.rows as u32,
                },
                output.size(),
            );
            output
        }
        .read()
    }
}
