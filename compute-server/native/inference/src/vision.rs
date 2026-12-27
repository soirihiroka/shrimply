use super::*;
impl Gpu {
    pub fn upload_bytes(&self, bytes: &[u8]) -> Tensor {
        let packed = self.alloc(bytes.len().div_ceil(4), 1);
        unsafe {
            cudarc::driver::sys::cuMemcpyHtoD_v2(packed.ptr, bytes.as_ptr().cast(), bytes.len())
                .result()
                .unwrap_or_else(abort_graph)
        }
        packed
    }
    pub fn ocr_lines(&self, data: &[u8], width: usize, height: usize, batch: usize) -> Tensor {
        let output = self.alloc(width * height * batch, 3);
        self.dispatch(
            kernel::OCR_LINES,
            kernel::OcrLinesParams {
                dst: self.ptr(&output),
                pixels: self.ptr(&self.upload_bytes(data)),
                count: output.size() as u32,
                width: width as u32,
                height: height as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
    pub fn resize_rgb(&self, rgb: &[u8], src_width: usize, width: usize, height: usize) -> Tensor {
        let packed = self.upload_bytes(rgb);
        let output = self.alloc(width * height, 3);
        self.dispatch(
            kernel::RESIZE_RGB,
            kernel::ResizeRgbParams {
                dst: self.ptr(&output),
                pixels: self.ptr(&packed),
                count: output.size() as u32,
                src_width: src_width as u32,
                src_height: (rgb.len() / 3 / src_width) as u32,
                width: width as u32,
                height: height as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
    pub fn pack_image_filters(&mut self, include: impl Fn(&str) -> bool) {
        for (name, shape) in &self.shapes {
            if let &[out, c, h, w] = shape.as_ref()
                && h * w > 1
                && name.ends_with(".weight")
                && include(name)
            {
                let weights = self.weight(name);
                let packed = if c == 1 {
                    self.swap(weights, out, h * w, 1)
                } else {
                    self.swap(weights, c, h * w, 1).view(c * h * w)
                };
                self.weights.insert(name.clone(), packed);
            }
        }
    }
    pub fn image_conv(
        &self,
        x: &Tensor,
        key: &str,
        width: usize,
        batch: usize,
        strides: [usize; 2],
    ) -> Tensor {
        self.image_conv_padded(x, key, width, batch, strides, true)
    }
    /// Centered windows use symmetric padding. The face mesh's downsampling
    /// windows instead start at the top-left and pad the right and bottom.
    pub fn image_conv_padded(
        &self,
        x: &Tensor,
        key: &str,
        width: usize,
        batch: usize,
        strides: [usize; 2],
        centered: bool,
    ) -> Tensor {
        let name = format!("{key}.weight");
        let &[out, channels, kh, kw] = self.shape(&name) else {
            panic!("expected 2D weight {name}")
        };
        let height = x.rows / (batch * width);
        assert!(
            centered
                || (kh == 3
                    && kw == 3
                    && strides == [2, 2]
                    && width.is_multiple_of(2)
                    && height.is_multiple_of(2))
        );
        assert_eq!(batch * height * width, x.rows);
        let [sy, sx] = strides;
        let (h, w) = (height.div_ceil(sy), width.div_ceil(sx));
        if channels == 1 && x.cols > 1 {
            assert_eq!(out, x.cols);
            let bias = self.weights.get(&format!("{key}.bias"));
            if let Some(b) = bias {
                assert_eq!(b.size(), out)
            }
            if kh == 7
                && kw == 7
                && width.is_multiple_of(4)
                && batch == 1
                && strides == [1, 1]
                && let Some(bias) = bias
            {
                let y = self.alloc(x.rows, x.cols);
                self.dispatch(
                    kernel::DEPTHWISE7,
                    kernel::Depthwise7Params {
                        dst: self.ptr(&y),
                        input: self.ptr(x),
                        weights: self.ptr(self.weight(&name)),
                        bias: self.ptr(bias),
                        count: y.size() as u32,
                        cols: y.cols as u32,
                        width: width as u32,
                        height: height as u32,
                    },
                    y.size() / 4,
                );
                return y;
            }
            let vector = kh == 3
                && kw == 3
                && out.is_multiple_of(4)
                && width.is_multiple_of(sx)
                && height.is_multiple_of(sy);
            let y = self.alloc(batch * h * w, out);
            self.dispatch(
                if vector {
                    kernel::DEPTHWISE3
                } else {
                    kernel::IMAGE_DEPTHWISE
                },
                kernel::ImageDepthwiseParams {
                    dst: self.ptr(&y),
                    input: self.ptr(x),
                    weights: self.ptr(self.weight(&name)),
                    bias: self.ptr(bias.unwrap_or(x)),
                    count: y.size() as u32,
                    cols: y.cols as u32,
                    width: width as u32,
                    height: height as u32,
                    stride_y: sy as u32,
                    stride_x: sx as u32,
                    kernel_height: kh as u32,
                    kernel_width: kw as u32,
                    has_bias: bias.is_some() as u32,
                    centered: centered as u32,
                },
                if vector { y.size() / 4 } else { y.size() },
            );
            return y;
        }
        assert_eq!(channels, x.cols);
        assert_eq!(kh, kw);
        if kh == 1 {
            assert_eq!(strides, [1, 1]);
            return self.linear(x, key);
        }
        // Stream im2col tiles through a single workspace. Slang indexes
        // the original image, so tiles don't need overlapping border rows.
        const TILE_BYTES: usize = 16 * 1024 * 1024;
        let filter = self.weight(&name);
        let rows = batch * h * w;
        let depth = x.cols * kh * kw;
        let tile = rows.min((TILE_BYTES / (depth * size_of::<f32>())).max(1));
        let workspace = self.alloc(tile, depth);
        let y = self.alloc(rows, out);
        let lanes = if x.cols.is_multiple_of(4) { 4 } else { 1 };
        for start in (0..rows).step_by(tile) {
            let count = tile.min(rows - start);
            let cols = workspace.slice(0, count);
            self.dispatch(
                kernel::IMAGE_WINDOWS,
                kernel::ImageWindowsParams {
                    dst: self.ptr(&cols),
                    input: self.ptr(x),
                    count: cols.size() as u32,
                    cols: cols.cols as u32,
                    output_width: w as u32,
                    stride_y: sy as u32,
                    kernel_size: kh as u32,
                    padding: (if centered { (kh - 1) / 2 } else { 0 }) as u32,
                    stride_x: sx as u32,
                    height: height as u32,
                    width: width as u32,
                    channels: x.cols as u32,
                    output_height: h as u32,
                    start: start as u32,
                },
                cols.size() / lanes,
            );
            self.mm_into(&cols, filter, &y.slice(start, count));
        }
        self.bias(y, key)
    }
    pub fn image_pool(&self, x: &Tensor, width: usize, batch: usize, average: bool) -> Tensor {
        let h = x.rows / (batch * width);
        assert_eq!(x.rows, batch * h * width);
        let rows = if average {
            batch * (width / 2) * (h / 3)
        } else {
            x.rows
        };
        let output = self.alloc(rows, x.cols);
        self.dispatch(
            kernel::POOL2D,
            kernel::Pool2dParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                cols: output.cols as u32,
                width: width as u32,
                height: h as u32,
                average: average as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
    pub fn image_mean(&self, x: &Tensor, batch: usize) -> Tensor {
        assert!(x.rows.is_multiple_of(batch));
        const TILE: usize = 64;
        let area = x.rows / batch;
        let partial;
        let input = if area > TILE * TILE {
            let tiles = area.div_ceil(TILE);
            partial = {
                let output = self.alloc(batch * tiles, x.cols);
                self.dispatch(
                    kernel::IMAGE_PARTIAL_SUM,
                    kernel::ImagePartialSumParams {
                        dst: self.ptr(&output),
                        input: self.ptr(x),
                        count: output.size() as u32,
                        cols: output.cols as u32,
                        area: area as u32,
                        tiles: tiles as u32,
                        tile_size: TILE as u32,
                        _padding_0: [0; 4],
                    },
                    output.size(),
                );
                output
            };
            &partial
        } else {
            x
        };
        let mean = self.alloc(batch, x.cols);
        self.dispatch(
            kernel::IMAGE_MEAN,
            kernel::ImageMeanParams {
                dst: self.ptr(&mean),
                input: self.ptr(input),
                count: mean.size() as u32,
                cols: mean.cols as u32,
                rows: (input.rows / batch) as u32,
                area: area as u32,
            },
            mean.size() * 32,
        );
        mean
    }
    pub fn excite(&self, x: &Tensor, s: &Tensor, residual: bool) -> Tensor {
        assert_eq!(x.cols, s.cols);
        assert!(x.rows.is_multiple_of(s.rows));
        let output = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::EXCITE,
            kernel::ExciteParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                scale: self.ptr(s),
                count: output.size() as u32,
                cols: output.cols as u32,
                rows: (x.rows / s.rows) as u32,
                residual: residual as u32,
            },
            output.size(),
        );
        output
    }
    pub fn nearest(&self, x: &Tensor, width: usize, scale: usize) -> Tensor {
        assert!(x.rows.is_multiple_of(width));
        let output = self.alloc(x.rows * scale * scale, x.cols);
        self.dispatch(
            kernel::NEAREST2D,
            kernel::Nearest2dParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                cols: output.cols as u32,
                width: (width * scale) as u32,
                scale: scale as u32,
            },
            output.size(),
        );
        output
    }
    pub fn image_pyramid(&self, levels: &[Tensor], width: usize) -> Tensor {
        let [a, b, c, d] = levels else {
            panic!("expected four pyramid levels")
        };
        assert!(width.is_multiple_of(8) && d.rows.is_multiple_of(8 * width));
        for (i, t) in levels.iter().rev().enumerate() {
            assert_eq!((t.rows, t.cols), (d.rows >> (2 * i), d.cols));
        }
        let out = self.alloc(d.rows, d.cols * 4);
        self.dispatch(
            kernel::IMAGE_PYRAMID,
            kernel::ImagePyramidParams {
                dst: self.ptr(&out),
                coarse: self.ptr(a),
                middle: self.ptr(b),
                fine: self.ptr(c),
                base: self.ptr(d),
                count: out.size() as u32,
                cols: out.cols as u32,
                width: width as u32,
                _padding_0: [0; 4],
            },
            d.size(),
        );
        out
    }
    pub fn pixel_shuffle(&self, x: &Tensor, key: &str, width: usize) -> Tensor {
        let w = self.weight(&format!("{key}.weight"));
        let b = self.weight(&format!("{key}.bias"));
        assert_eq!(w.cols, 4 * b.size());
        assert!(x.rows.is_multiple_of(width));
        let y = self.mm(x, &self.swap(w, w.rows, w.cols, 1));
        let output = self.alloc(x.rows * 4, b.size());
        self.dispatch(
            kernel::PIXEL_SHUFFLE,
            kernel::PixelShuffleParams {
                dst: self.ptr(&output),
                input: self.ptr(&y),
                bias: self.ptr(b),
                count: output.size() as u32,
                cols: output.cols as u32,
                width: (width * 2) as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
}
