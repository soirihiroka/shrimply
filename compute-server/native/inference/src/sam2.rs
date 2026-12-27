use super::*;

impl Gpu {
    /// Compose consecutive 1x1 affine projections at load time. The result
    /// gets a distinct name so the original checkpoint shapes stay valid.
    pub fn compose_linear(&mut self, key: &str, first: &str, second: &str) {
        let a = self.weight(&format!("{first}.weight"));
        let b = self.weight(&format!("{second}.weight"));
        let w = self.mm(b, &self.swap(a, a.rows, a.cols, 1));
        let bias = self.linear(&self.weight(&format!("{first}.bias")).view(a.rows), second);
        self.weights.insert(format!("{key}.weight"), w);
        self.weights.insert(format!("{key}.bias"), bias);
    }
    pub fn hiera_attention(
        &self,
        x: &Tensor,
        key: &str,
        window: usize,
        heads: usize,
        down: bool,
    ) -> Tensor {
        let projected = self.mm(x, self.weight(&format!("{key}.weight")));
        let bias = self.weight(&format!("{key}.bias"));
        let cols = projected.cols / 3;
        assert!(
            projected.cols == bias.size()
                && projected.cols == cols * 3
                && cols.is_multiple_of(heads * 4)
        );
        assert!(x.rows.is_multiple_of(window * window) && (!down || window.is_multiple_of(2)));
        let queries = if down { x.rows / 4 } else { x.rows };
        let packed = self.alloc(queries + 2 * x.rows, cols);
        self.dispatch(
            kernel::HIERA_QKV,
            kernel::HieraQkvParams {
                dst: self.ptr(&packed),
                projected: self.ptr(&projected),
                bias: self.ptr(bias),
                count: packed.size() as u32,
                cols: packed.cols as u32,
                window: window as u32,
                heads: heads as u32,
                rows: x.rows as u32,
                _padding_0: [0; 4],
            },
            packed.size() / 4,
        );
        drop(projected);
        self.head_attention(
            &packed.slice(0, queries),
            &packed.slice(queries, x.rows),
            &packed.slice(queries + x.rows, x.rows),
            x.rows / (window * window),
            heads,
        )
    }
    pub fn hiera_linear(&self, x: &Tensor, key: &str, residual: Option<&Tensor>) -> Tensor {
        let y = self.mm(x, self.weight(&format!("{key}.weight")));
        let bias = self.weight(&format!("{key}.bias"));
        assert!(y.cols == bias.size() && y.cols.is_multiple_of(4));
        if let Some(skip) = residual {
            assert_eq!(skip.size(), y.size());
        }
        self.dispatch(
            kernel::HIERA_LINEAR,
            kernel::HieraLinearParams {
                dst: self.ptr(&y),
                input: self.ptr(&y),
                bias: self.ptr(bias),
                residual: self.ptr(residual.unwrap_or(&y)),
                count: y.size() as u32,
                cols: y.cols as u32,
                has_residual: residual.is_some() as u32,
                _padding_0: [0; 4],
            },
            y.size() / 4,
        );
        y
    }

    pub fn sam_rgb(&self, rgb: &[u8]) -> Tensor {
        assert_eq!(rgb.len(), 1024 * 1024 * 3);
        let output = self.alloc(1024 * 1024, 3);
        self.dispatch(
            kernel::SAM_RGB,
            kernel::SamRgbParams {
                dst: self.ptr(&output),
                pixels: self.ptr(&self.upload_bytes(rgb)),
                count: output.size() as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
    pub fn hiera_position(&self, grid: &str, window: &str) -> Tensor {
        let &[1, c, n, m] = self.shape(grid) else {
            panic!("invalid Hiera position grid")
        };
        let &[1, k, w, h] = self.shape(window) else {
            panic!("invalid Hiera position window")
        };
        assert!(c == k && n == m && w == h && 256 % w == 0);
        let output = self.alloc(256 * 256, c);
        self.dispatch(
            kernel::HIERA_POSITION,
            kernel::HieraPositionParams {
                dst: self.ptr(&output),
                grid: self.ptr(self.weight(grid)),
                window: self.ptr(self.weight(window)),
                count: output.size() as u32,
                cols: output.cols as u32,
                side: n as u32,
                window_size: w as u32,
            },
            output.size(),
        );
        output
    }
    pub fn hiera_windows(&self, x: &Tensor, side: usize, window: usize, reverse: bool) -> Tensor {
        let padded = side.next_multiple_of(window);
        let (src, dst) = if reverse {
            (padded, side)
        } else {
            (side, padded)
        };
        assert_eq!(x.rows, src * src);
        let y = self.alloc(dst * dst, x.cols);
        self.dispatch(
            kernel::HIERA_WINDOWS,
            kernel::HieraWindowsParams {
                dst: self.ptr(&y),
                input: self.ptr(x),
                cols: y.cols as u32,
                side: side as u32,
                window: window as u32,
                padded: padded as u32,
                reverse: reverse as u32,
                _padding_0: [0; 4],
            },
            padded * padded * x.cols,
        );
        y
    }
    pub fn hiera_pool(&self, x: &Tensor, width: usize) -> Tensor {
        assert!(width.is_multiple_of(2) && x.rows.is_multiple_of(width * width));
        let output = self.alloc(x.rows / 4, x.cols);
        self.dispatch(
            kernel::HIERA_POOL,
            kernel::HieraPoolParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                cols: output.cols as u32,
                width: width as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
    pub fn sam_mask(&self, x: &Tensor, binary: bool) -> Tensor {
        assert_eq!(x.size(), 256 * 256);
        let output = self.alloc(1024 * 1024, 1);
        self.dispatch(
            kernel::SAM_MASK,
            kernel::SamMaskParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                binary: binary as u32,
            },
            output.size(),
        );
        output
    }
    /// Each memory frame repeats the spatial phases. Pointer rows at the end
    /// have only a temporal embedding and bypass the spatial rotation.
    pub fn spatial_rope(&self, x: &Tensor, rot: &Tensor) -> Tensor {
        assert!(x.cols == rot.cols && rot.cols.is_multiple_of(2));
        let rows = x.rows / rot.rows * rot.rows;
        let y = self.alloc(x.rows, x.cols);
        let head = y.slice(0, rows);
        self.dispatch(
            kernel::ROTARY,
            kernel::RotaryParams {
                dst: self.ptr(&head),
                input: self.ptr(x),
                rotation: self.ptr(rot),
                count: head.size() as u32,
                cols: head.cols as u32,
                head_width: x.cols as u32,
                length: rot.rows as u32,
                position: 0,
                mode: 0,
            },
            head.size(),
        );
        if rows < x.rows {
            y.slice(rows, x.rows - rows)
                .copy(&x.slice(rows, x.rows - rows));
        }
        y
    }
}

impl Gpu {
    pub fn sam_choice(&self, scores: &Tensor, primary: Option<&Tensor>) -> Tensor {
        assert_eq!(scores.size(), 4);
        if let Some(x) = primary {
            assert_eq!(x.size(), 256 * 256);
        }
        let output = self.alloc(2, 1);
        self.dispatch(
            kernel::SAM_CHOICE,
            kernel::SamChoiceParams {
                dst: self.ptr(&output),
                scores: self.ptr(scores),
                primary: self.ptr(primary.unwrap_or(scores)),
                has_primary: primary.is_some() as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
    pub fn sam_visible(&self, x: &Tensor, score: &Tensor, absent: Option<&Tensor>) -> Tensor {
        assert_eq!(score.size(), 1);
        let mode = if let Some(y) = absent {
            assert_eq!(y.size(), x.cols);
            if x.rows == 1 { 1 } else { 2 }
        } else {
            0
        };
        let output = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::SAM_VISIBILITY,
            kernel::SamVisibilityParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                score: self.ptr(score),
                absent: self.ptr(absent.unwrap_or(x)),
                count: output.size() as u32,
                cols: output.cols as u32,
                mode,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
    pub fn sam_pack(&self, logits: &Tensor) -> Result<Vec<u8>> {
        assert_eq!(logits.size(), 256 * 256);
        let words = logits.size() / 4;
        let packed = self.alloc(1, words + words / 32);
        self.dispatch(
            kernel::SAM_PACK,
            kernel::SamPackParams {
                dst: self.ptr(&packed),
                logits: self.ptr(logits),
                words: words as u32,
                _padding_0: [0; 4],
            },
            words,
        );
        let raw = packed.read();
        ensure!(
            raw[words..].iter().all(|&v| v == 1.),
            "non-finite SAM2 mask"
        );
        Ok(bytemuck::cast_slice(&raw[..words]).to_vec())
    }
    pub fn sam_pointer_time(&self, age: usize, count: usize, limit: usize) -> Tensor {
        let output = self.alloc(count + 1, 256);
        self.dispatch(
            kernel::SAM_POINTER_TIME,
            kernel::SamPointerTimeParams {
                dst: self.ptr(&output),
                count: output.size() as u32,
                age: age as u32,
                limit: limit as u32,
                _padding_0: [0; 4],
            },
            output.size(),
        );
        output
    }
}
