use super::*;
impl Gpu {
    pub fn depthwise(&self, x: &Tensor, key: &str, causal: bool) -> Tensor {
        let w = self.weight(&format!("{key}.weight"));
        assert_eq!(w.rows, x.cols);
        self.bias(
            {
                let output = self.alloc(x.rows, x.cols);
                self.dispatch(
                    kernel::DEPTHWISE,
                    kernel::DepthwiseParams {
                        dst: self.ptr(&output),
                        input: self.ptr(x),
                        weights: self.ptr(w),
                        count: output.size() as u32,
                        cols: output.cols as u32,
                        kernel_size: w.cols as u32,
                        padding: (if causal { w.cols - 1 } else { w.cols / 2 }) as u32,
                    },
                    output.size(),
                );
                output
            },
            key,
        )
    }
    pub fn conv(
        &self,
        x: &Tensor,
        key: &str,
        stride: usize,
        dilation: usize,
        reflect_batch: usize,
    ) -> Tensor {
        self.conv_window(x, key, stride, dilation, reflect_batch, false)
    }

    pub fn causal_conv(&self, x: &Tensor, key: &str, stride: usize, dilation: usize) -> Tensor {
        // Materializing all waveform windows can consume >1 GiB for a
        // single codec chunk. Keep only a tile and its left context live.
        let weight = self.weight(&format!("{key}.weight"));
        let tile = (32 * 1024 * 1024 / size_of::<f32>() / weight.cols).max(1);
        let taps = weight.cols / x.cols;
        if stride != 1 || x.rows <= tile || taps == 1 {
            return self.conv_window(x, key, stride, dilation, 0, true);
        }
        let y = self.alloc(x.rows, weight.rows);
        for start in (0..x.rows).step_by(tile) {
            let left = start.min((taps - 1) * dilation);
            let rows = tile.min(x.rows - start);
            let input = x.slice(start - left, rows + left);
            let v = self.conv_window(&input, key, stride, dilation, 0, true);
            y.slice(start, rows).copy(&v.slice(left, rows));
        }
        y
    }

    fn conv_window(
        &self,
        x: &Tensor,
        key: &str,
        stride: usize,
        dilation: usize,
        reflect_batch: usize,
        causal: bool,
    ) -> Tensor {
        let weight = self.weight(&format!("{key}.weight"));
        let k = weight.cols / x.cols;
        if k == 1 && stride == 1 {
            return self.linear(x, key);
        }
        let batch = reflect_batch.max(1);
        let rows = x.rows / batch;
        let n = rows.div_ceil(stride);
        assert!(reflect_batch == 0 || rows > k / 2 * dilation);
        let window = {
            let output = self.alloc(batch * n, k * x.cols);
            self.dispatch(
                kernel::WINDOW1D,
                kernel::Window1dParams {
                    dst: self.ptr(&output),
                    input: self.ptr(x),
                    count: output.size() as u32,
                    cols: output.cols as u32,
                    channels: x.cols as u32,
                    output_rows: n as u32,
                    input_rows: rows as u32,
                    stride: stride as u32,
                    dilation: dilation as u32,
                    padding: (if causal {
                        (k - 1) * dilation + 1 - stride
                    } else {
                        k / 2 * dilation
                    }) as u32,
                    reflect_batch: reflect_batch as u32,
                    _padding_0: [0; 4],
                },
                output.size(),
            );
            output
        };
        self.bias(self.mm(&window, weight), key)
    }
    pub fn conv2d(
        &self,
        x: &Tensor,
        key: &str,
        width: usize,
        strides: [usize; 2],
        pad: usize,
    ) -> Tensor {
        let k = self.shape(&format!("{key}.weight"))[2];
        let height = x.rows / width;
        let h = (height + 2 * pad - k) / strides[0] + 1;
        let w = (width + 2 * pad - k) / strides[1] + 1;
        let cols = {
            let output = self.alloc(h * w, x.cols * k * k);
            self.dispatch(
                kernel::WINDOW2D,
                kernel::Window2dParams {
                    dst: self.ptr(&output),
                    input: self.ptr(x),
                    count: output.size() as u32,
                    cols: output.cols as u32,
                    output_width: w as u32,
                    stride_y: strides[0] as u32,
                    kernel_size: k as u32,
                    padding: pad as u32,
                    stride_x: strides[1] as u32,
                    height: height as u32,
                    width: width as u32,
                    channels: x.cols as u32,
                    output_height: h as u32,
                    _padding_0: [0; 4],
                },
                output.size(),
            );
            output
        };
        self.linear(&cols, key)
    }
    pub fn upsample(&self, x: &Tensor, key: &str, stride: usize) -> Tensor {
        self.upsample_shifted(x, key, stride, false)
    }
    pub fn causal_upsample(&self, x: &Tensor, key: &str, stride: usize) -> Tensor {
        self.upsample_shifted(x, key, stride, true)
    }
    fn upsample_shifted(&self, x: &Tensor, key: &str, stride: usize, causal: bool) -> Tensor {
        let weight = self.weight(&format!("{key}.weight"));
        let bias = self.weight(&format!("{key}.bias"));
        let k = weight.cols / bias.size();
        let cols = self.swap(weight, weight.rows, weight.cols, 1);
        let y = self.mm(x, &cols);
        let output = self.alloc(x.rows * stride, bias.size());
        self.dispatch(
            kernel::UPSAMPLE,
            kernel::UpsampleParams {
                dst: self.ptr(&output),
                input: self.ptr(&y),
                bias: self.ptr(bias),
                count: output.size() as u32,
                cols: output.cols as u32,
                kernel_size: k as u32,
                offset: (if causal { 0 } else { (k - stride) / 2 }) as u32,
                stride: stride as u32,
                rows: x.rows as u32,
            },
            output.size(),
        );
        output
    }
    pub fn snake(&self, x: &Tensor, key: &str) -> Tensor {
        let alpha = self.weight(&format!("{key}.act.alpha"));
        let beta = self.weight(&format!("{key}.act.beta"));
        assert_eq!(x.cols, alpha.size());
        assert_eq!(x.cols, beta.size());
        let up = self.weight(&format!("{key}.upsample.filter"));
        let down = self.weight(&format!("{key}.downsample.lowpass.filter"));
        assert!(up.size() == 12 && down.size() == 12);
        let y = self.alloc(2 * x.rows, x.cols);
        self.dispatch(
            kernel::SNAKE_UP,
            kernel::SnakeUpParams {
                dst: self.ptr(&y),
                input: self.ptr(x),
                filter_weights: self.ptr(up),
                alpha: self.ptr(alpha),
                beta: self.ptr(beta),
                count: y.size() as u32,
                cols: y.cols as u32,
                rows: x.rows as u32,
                _padding_0: [0; 4],
            },
            x.size(),
        );
        let out = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::SNAKE_DOWN,
            kernel::SnakeDownParams {
                dst: self.ptr(&out),
                input: self.ptr(&y),
                filter_weights: self.ptr(down),
                count: out.size() as u32,
                cols: out.cols as u32,
                rows: y.rows as u32,
                _padding_0: [0; 4],
            },
            x.rows.div_ceil(4) * x.cols,
        );
        out
    }
    pub fn flow_step(&self, x: &Tensor, y: &Tensor, prompt: usize, dt: f32) -> Tensor {
        assert_eq!(x.size() * 2, y.size());
        let output = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::FLOW,
            kernel::FlowParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                delta: self.ptr(y),
                count: output.size() as u32,
                prompt_size: (prompt * x.cols) as u32,
                step_size: dt,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
    pub fn log_filterbank(&self, x: &Tensor, mel: bool, speaker: bool) -> Tensor {
        assert_eq!(x.cols, 80);
        let y = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::LOG_FILTERBANK,
            kernel::LogFilterbankParams {
                dst: self.ptr(&y),
                input: self.ptr(x),
                count: y.size() as u32,
                cols: y.cols as u32,
                mel: mel as u32,
                speaker: speaker as u32,
            },
            x.cols,
        );
        y
    }
}
