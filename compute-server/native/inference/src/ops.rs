use super::*;
pub use kernel::Activation;
pub enum BatchPost<'a> {
    Linear,
    Relu,
    Gelu,
    Silu,
    Add(&'a Tensor),
}
#[derive(Default)]
pub struct Attention<'a> {
    pub heads: usize,
    pub kv_heads: usize,
    pub batch: usize,
    pub causal: bool,
    pub position: usize,
    pub distance: Option<&'a Tensor>,
    pub biases: Option<&'a Tensor>,
    pub relative_shift: bool,
    pub window: usize,
    pub indices: Option<&'a Tensor>,
}
impl Gpu {
    fn element(
        &self,
        x: &Tensor,
        op: Activation,
        scale: f32,
        y: Option<&Tensor>,
        z: Option<&Tensor>,
    ) -> Tensor {
        let out = self.alloc(x.rows, x.cols);
        let period = y.map_or(0, Tensor::size);
        assert!(period == 0 || x.size().is_multiple_of(period));
        self.dispatch(
            kernel::ELEMENT,
            kernel::ElementParams {
                dst: self.ptr(&out),
                x: self.ptr(x),
                y: self.ptr(y.unwrap_or(x)),
                z: self.ptr(z.unwrap_or(x)),
                n: x.size() as u32,
                period: period as u32,
                op,
                scale,
            },
            x.size(),
        );
        out
    }
    pub fn add_scaled(&self, x: &Tensor, y: &Tensor, s: f32) -> Tensor {
        self.element(x, Activation::AddScaled, s, Some(y), None)
    }
    pub fn add(&self, x: &Tensor, y: &Tensor) -> Tensor {
        self.add_scaled(x, y, 1.)
    }
    pub fn mul(&self, x: &Tensor, y: &Tensor) -> Tensor {
        self.element(x, Activation::Multiply, 0., Some(y), None)
    }
    pub fn scale(&self, x: &Tensor, s: f32) -> Tensor {
        self.element(x, Activation::Scale, s, None, None)
    }
    pub fn act(&self, x: &Tensor, f: Activation) -> Tensor {
        assert!(!matches!(
            f,
            Activation::Standardize
                | Activation::Multiply
                | Activation::AddScaled
                | Activation::Swiglu
                | Activation::Scale
        ));
        self.element(x, f, 0., None, None)
    }
    pub fn standardize(&self, x: &Tensor, mean: &Tensor, std: &Tensor) -> Tensor {
        assert_eq!(mean.size(), std.size());
        assert_eq!(x.cols, mean.size());
        self.element(x, Activation::Standardize, 0., Some(mean), Some(std))
    }
    pub fn swiglu(&self, x: &Tensor, y: &Tensor) -> Tensor {
        assert_eq!(x.size(), y.size());
        self.element(x, Activation::Swiglu, 0., Some(y), None)
    }
    pub fn glu(&self, x: &Tensor, gelu: bool) -> Tensor {
        let output = self.alloc(x.rows, x.cols / 2);
        self.dispatch(
            kernel::GATE,
            kernel::GateParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                condition: std::ptr::null(),
                count: output.size() as u32,
                cols: output.cols as u32,
                mode: gelu as u32,
                repeat_rows: 0,
                condition_cols: 0,
                offset: 0,
            },
            output.size(),
        );
        output
    }
    pub fn tanh_gate(&self, x: &Tensor, cond: &Tensor, i: usize) -> Tensor {
        assert!(x.rows.is_multiple_of(cond.rows) && x.cols.is_multiple_of(2));
        assert!(i < cond.cols / x.cols);
        let output = self.alloc(x.rows, x.cols / 2);
        self.dispatch(
            kernel::GATE,
            kernel::GateParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                condition: self.ptr(cond),
                count: output.size() as u32,
                cols: output.cols as u32,
                mode: 2,
                repeat_rows: (x.rows / cond.rows) as u32,
                condition_cols: cond.cols as u32,
                offset: (i * x.cols) as u32,
            },
            output.size(),
        );
        output
    }
    pub fn cat(&self, x: &Tensor, y: &Tensor) -> Tensor {
        assert_eq!(x.cols, y.cols);
        let t = self.alloc(x.rows + y.rows, x.cols);
        t.slice(0, x.rows).copy(x);
        t.slice(x.rows, y.rows).copy(y);
        t
    }
    pub fn join(&self, x: &Tensor, y: &Tensor) -> Tensor {
        let output = self.alloc(x.rows.max(y.rows), x.cols + y.cols);
        self.dispatch(
            kernel::JOIN_COLS,
            kernel::JoinColsParams {
                dst: self.ptr(&output),
                left: self.ptr(x),
                right: self.ptr(y),
                count: output.size() as u32,
                cols: output.cols as u32,
                left_cols: x.cols as u32,
                right_cols: y.cols as u32,
                left_rows: x.rows as u32,
                right_rows: y.rows as u32,
            },
            output.size(),
        );
        output
    }
    pub fn cols(&self, x: &Tensor, start: usize, len: usize) -> Tensor {
        assert!(start + len <= x.cols);
        let output = self.alloc(x.rows, len);
        self.dispatch(
            kernel::STRIDED,
            kernel::StridedParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                cols: output.cols as u32,
                scale_factor: 0.,
                stride: x.cols as u32,
                offset: start as u32,
                source_rows: 0,
            },
            output.size(),
        );
        output
    }
    pub fn resize(&self, x: &Tensor, rows: usize) -> Tensor {
        let output = self.alloc(rows, x.cols);
        self.dispatch(
            kernel::STRIDED,
            kernel::StridedParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                cols: output.cols as u32,
                scale_factor: x.rows as f32 / rows as f32,
                stride: x.cols as u32,
                offset: 0,
                source_rows: x.rows as u32,
            },
            output.size(),
        );
        output
    }
    pub fn swap(&self, x: &Tensor, a: usize, b: usize, c: usize) -> Tensor {
        assert!(x.size().is_multiple_of(a * b * c));
        let output = self.alloc(x.size() / (a * c), a * c);
        self.dispatch(
            kernel::SWAP_AXES,
            kernel::SwapAxesParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                first: a as u32,
                second: b as u32,
                inner: c as u32,
            },
            output.size(),
        );
        output
    }
    pub fn nearest_codes(&self, query: &Tensor, book: &Tensor) -> Tensor {
        assert_eq!((query.cols, book.cols), (8, 8));
        let out = self.alloc(query.rows, 8);
        self.dispatch(
            kernel::NEAREST_CODES,
            kernel::NearestCodesParams {
                dst: self.ptr(&out),
                query: self.ptr(query),
                codebook: self.ptr(book),
                count: out.size() as u32,
                cols: out.cols as u32,
                codes: book.rows as u32,
                _padding_0: [0; 4],
            },
            query.rows * 32,
        );
        out
    }
    pub fn nearest_rows(
        &self,
        query: &Tensor,
        keys: &Tensor,
        values: &Tensor,
        ends: [u32; 8],
    ) -> Tensor {
        assert_eq!(query.size(), keys.cols);
        assert_eq!(keys.rows, values.rows);
        assert!(ends[0] > 0 && ends.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(ends[7] as usize, values.rows);
        let out = self.alloc(ends.len(), values.cols);
        self.dispatch(
            kernel::NEAREST_ROWS,
            kernel::NearestParams {
                dst: self.ptr(&out),
                query: self.ptr(query),
                keys: self.ptr(keys),
                values: self.ptr(values),
                features: keys.cols as u32,
                width: values.cols as u32,
                ends,
            },
            ends.len() * kernel::NEAREST_ROWS.block[0] as usize,
        );
        out
    }
    pub fn blend_rows(
        &self,
        base: &Tensor,
        rows: &Tensor,
        residual: f32,
        weights: [f32; 8],
        precision: Option<ReducedPrecision>,
    ) -> Tensor {
        assert_eq!((rows.rows, rows.cols), (weights.len(), base.size()));
        let out = self.alloc(base.rows, base.cols);
        self.dispatch(
            kernel::BLEND_ROWS,
            kernel::BlendParams {
                dst: self.ptr(&out),
                base: self.ptr(base),
                rows: self.ptr(rows),
                width: base.size() as u32,
                residual,
                weights,
                rounding: precision.map_or(Activation::Identity, ReducedPrecision::activation),
                _padding_0: [0; 4],
            },
            base.size(),
        );
        out
    }
    pub fn gather(&self, x: &Tensor, indices: &[usize]) -> Tensor {
        assert!(indices.iter().all(|&i| i < x.rows));
        let ids = self.upload(&indices.iter().map(|&i| i as f32).collect::<Vec<_>>(), 1);
        self.gather_rows(x, &ids)
    }
    pub fn gather_rows(&self, x: &Tensor, ids: &Tensor) -> Tensor {
        assert_eq!(ids.cols, 1);
        let output = self.alloc(ids.rows, x.cols);
        self.dispatch(
            kernel::GATHER,
            kernel::GatherParams {
                dst: self.ptr(&output),
                table: self.ptr(x),
                indices: self.ptr(ids),
                count: output.size() as u32,
                cols: output.cols as u32,
                rows: x.rows as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
    pub fn normalize(&self, x: &Tensor, key: &str, rms: bool, eps: f32, group: usize) -> Tensor {
        let w = self.weights.get(&format!("{key}.weight"));
        let b = self.weights.get(&format!("{key}.bias"));
        if let Some(w) = w {
            assert_eq!(w.size(), x.cols)
        }
        if let Some(b) = b {
            assert_eq!(b.size(), x.cols)
        }
        assert!(x.size().is_multiple_of(group));
        let out = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::ROW_NORM,
            kernel::RowNormParams {
                dst: self.ptr(&out),
                input: self.ptr(x),
                weights: self.ptr(w.unwrap_or(x)),
                bias: self.ptr(b.unwrap_or(x)),
                modulation: std::ptr::null(),
                count: out.size() as u32,
                cols: out.cols as u32,
                group_size: group as u32,
                rms: rms as u32,
                epsilon: eps,
                has_weight: w.is_some() as u32,
                has_bias: b.is_some() as u32,
                rows_per_group: 0,
                final_layer: 0,
                _padding_0: [0; 4],
            },
            x.size() / group * 32,
        );
        out
    }
    pub fn ln(&self, x: &Tensor, key: &str) -> Tensor {
        self.normalize(x, key, false, 1e-5, x.cols)
    }
    pub fn adaptive(&self, x: &Tensor, weight: Option<&Tensor>, wb: &Tensor) -> Tensor {
        let final_layer = weight.is_none();
        let eps = if final_layer { 1e-6f32 } else { 1e-5f32 };
        let w = weight.unwrap_or(x);
        assert!(final_layer || w.size() == x.cols);
        assert_eq!(wb.cols, 2 * x.cols);
        assert!(x.rows.is_multiple_of(wb.rows));
        let out = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::ROW_NORM,
            kernel::RowNormParams {
                dst: self.ptr(&out),
                input: self.ptr(x),
                weights: self.ptr(w),
                bias: self.ptr(x),
                modulation: self.ptr(wb),
                count: out.size() as u32,
                cols: out.cols as u32,
                group_size: x.cols as u32,
                rms: !final_layer as u32,
                epsilon: eps,
                has_weight: !final_layer as u32,
                has_bias: 0,
                rows_per_group: (x.rows / wb.rows) as u32,
                final_layer: final_layer as u32,
                _padding_0: [0; 4],
            },
            x.rows * 32,
        );
        out
    }
}
impl Gpu {
    pub fn batch_norm(&self, x: &Tensor, key: &str, post: BatchPost) -> Tensor {
        let w = self.weights.get(&format!("{key}.weight"));
        let b = self.weights.get(&format!("{key}.bias"));
        let mean = self.weight(&format!("{key}.running_mean"));
        let var = self.weight(&format!("{key}.running_var"));
        assert_eq!(mean.size(), x.cols);
        assert_eq!(var.size(), x.cols);
        if let Some(w) = w {
            assert_eq!(w.size(), x.cols);
            assert_eq!(b.unwrap().size(), x.cols);
        }
        let (mode, residual) = match post {
            BatchPost::Linear => (0, x),
            BatchPost::Relu => (1, x),
            BatchPost::Gelu => (2, x),
            BatchPost::Silu => (3, x),
            BatchPost::Add(r) => {
                assert_eq!(x.size(), r.size());
                (4, r)
            }
        };
        let out = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::BATCH_NORM,
            kernel::BatchNormParams {
                dst: self.ptr(&out),
                input: self.ptr(x),
                mean: self.ptr(mean),
                variance: self.ptr(var),
                scale: self.ptr(w.unwrap_or(x)),
                bias: self.ptr(b.unwrap_or(x)),
                residual: self.ptr(residual),
                count: out.size() as u32,
                cols: out.cols as u32,
                affine: w.is_some() as u32,
                mode,
            },
            x.rows.div_ceil(4) * x.cols,
        );
        out
    }
    pub fn stats(&self, x: &Tensor, window: usize) -> Tensor {
        let rows = if window == 0 {
            2
        } else {
            x.rows.div_ceil(window)
        };
        let output = self.alloc(rows, x.cols);
        self.dispatch(
            kernel::CHANNEL_STATS,
            kernel::ChannelStatsParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                cols: output.cols as u32,
                rows: x.rows as u32,
                window: window as u32,
            },
            output.size(),
        );
        output
    }
    pub fn repeat_rows(&self, x: &Tensor, rows: usize, window: usize) -> Tensor {
        assert!(rows <= x.rows * window);
        let output = self.alloc(rows, x.cols);
        self.dispatch(
            kernel::REPEAT_ROWS,
            kernel::RepeatRowsParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                cols: output.cols as u32,
                window: window as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
}
