use super::*;
impl Gpu {
    pub fn rotate(&self, x: &Tensor, length: usize, pos: usize, qwen: bool) -> Tensor {
        let hd = if qwen { 128 } else { 64 };
        let rot = if qwen { x } else { self.weight("rot") };
        assert!(
            x.cols.is_multiple_of(hd) && (qwen || (rot.cols == hd && rot.rows >= length + pos))
        );
        let output = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::ROTARY,
            kernel::RotaryParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                rotation: self.ptr(rot),
                count: output.size() as u32,
                cols: output.cols as u32,
                head_width: hd as u32,
                length: length as u32,
                position: pos as u32,
                mode: qwen as u32,
            },
            output.size(),
        );
        output
    }
    pub fn rotary_attention(&self, qkv: &Tensor, b: usize, heads: usize) -> Tensor {
        let d = heads * 64;
        assert_eq!(qkv.cols, 3 * d);
        assert!(qkv.rows.is_multiple_of(b));
        let n = qkv.rows / b;
        let rot = self.weight("rot");
        assert!(rot.cols == 64 && rot.rows >= n);
        if n > 2048 {
            // Bound workspace for long sequences using tiled online softmax.
            let rotate = |i| self.rotate(&self.cols(qkv, i, d), n, 0, false);
            let out = self.alloc(qkv.rows, d);
            self.dispatch(
                kernel::FLASH64,
                kernel::Flash64Params {
                    dst: self.ptr(&out),
                    query: self.ptr(&rotate(0)),
                    keys: self.ptr(&rotate(d)),
                    values: self.ptr(&self.cols(qkv, 2 * d, d)),
                    cols: out.cols as u32,
                    heads: heads as u32,
                    length: n as u32,
                    _padding_0: [0; 4],
                },
                n.div_ceil(32) * heads * b * kernel::FLASH64.block[0] as usize,
            );
            return out;
        }
        let packed = {
            let output = self.alloc(3 * qkv.rows, d);
            self.dispatch(
                kernel::PACK_ROTARY,
                kernel::PackRotaryParams {
                    dst: self.ptr(&output),
                    qkv: self.ptr(qkv),
                    rotation: self.ptr(rot),
                    count: output.size() as u32,
                    length: n as u32,
                    heads: heads as u32,
                    _padding_0: [0; 4],
                },
                output.size(),
            );
            output
        };
        let [q, k, v] = [0, 1, 2].map(|i| packed.slice(i * qkv.rows, qkv.rows));
        self.head_attention(&q, &k, &v, b, heads)
    }

    /// Unmasked attention for image windows, encoder blocks and cross-attention.
    /// Inputs are [batch * tokens, heads * width]. Query and key lengths may differ.
    pub fn dense_attention(
        &self,
        q: &Tensor,
        k: &Tensor,
        v: &Tensor,
        batch: usize,
        heads: usize,
    ) -> Tensor {
        assert!(q.cols.is_multiple_of(heads));
        let pack = |x: &Tensor| {
            if heads == 1 {
                x.clone()
            } else {
                self.swap(x, x.rows / batch, heads, x.cols / heads)
                    .view(x.cols)
            }
        };
        self.head_attention(&pack(q), &pack(k), &pack(v), batch, heads)
    }

    // Operands are contiguous [batch, heads, tokens, width]. Limit score
    // storage by tiling over independent heads, then over query rows.
    pub fn head_attention(
        &self,
        q: &Tensor,
        k: &Tensor,
        v: &Tensor,
        batch: usize,
        heads: usize,
    ) -> Tensor {
        assert!(q.rows.is_multiple_of(batch) && k.rows.is_multiple_of(batch));
        assert!(q.cols == k.cols && k.cols == v.cols && k.rows == v.rows);
        let (n, m, d) = (q.rows / batch, k.rows / batch, q.cols / heads);
        assert!(d * heads == q.cols);
        let out = self.alloc(q.rows, q.cols);
        let q = q.view(d);
        let k = k.view(d);
        let v = v.view(d);
        let y = out.view(d);
        let scale = 1. / (d as f32).sqrt();
        const MAX_SCORES: usize = 64 * 1024 * 1024 / size_of::<f32>();
        let tile = (MAX_SCORES / m).clamp(1, n);
        // Keep cuBLAS query tiles aligned when the attention map spans several launches.
        let tile = if tile < n && tile >= 128 {
            tile / 128 * 128
        } else {
            tile
        };
        let (softmax, threads) = match m {
            1..=256 => (kernel::SHORT_SOFTMAX, 32),
            2049..=4096 => (kernel::SOFTMAX4K, kernel::SOFTMAX4K.block[0] as usize),
            4097..=16384 => (kernel::SOFTMAX16K, kernel::SOFTMAX16K.block[0] as usize),
            16385..=32768 => (kernel::SOFTMAX32K, kernel::SOFTMAX32K.block[0] as usize),
            _ => (kernel::SOFTMAX, 32),
        };
        let group = (MAX_SCORES / m / n).clamp(1, batch * heads);
        use cublasOperation_t::*;
        for h in (0..batch * heads).step_by(group) {
            let count = group.min(batch * heads - h);
            let k = k.slice(h * m, count * m);
            let v = v.slice(h * m, count * m);
            for i in (0..n).step_by(tile) {
                let rows = tile.min(n - i);
                let q = q.slice(h * n + i, count * rows);
                let y = y.slice(h * n + i, count * rows);
                let att = self.alloc(count * rows, m);
                let area = (m * rows) as i64;
                let stride = (rows * d) as i64;
                let kv = (m * d) as i64;
                unsafe {
                    cublasSgemmStridedBatched(
                        self.device.blas,
                        CUBLAS_OP_T,
                        CUBLAS_OP_N,
                        m as _,
                        rows as _,
                        d as _,
                        &scale,
                        k.ptr as _,
                        d as _,
                        kv,
                        q.ptr as _,
                        d as _,
                        stride,
                        &0.,
                        att.ptr as _,
                        m as _,
                        area,
                        count as _,
                    )
                    .result()
                    .unwrap_or_else(abort_graph);
                    self.dispatch(
                        softmax,
                        kernel::SoftmaxParams {
                            dst: self.ptr(&att),
                            logits: self.ptr(&att),
                            count: att.size() as u32,
                            cols: att.cols as u32,
                        },
                        att.rows * threads,
                    );
                    cublasSgemmStridedBatched(
                        self.device.blas,
                        CUBLAS_OP_N,
                        CUBLAS_OP_N,
                        d as _,
                        rows as _,
                        m as _,
                        &1.,
                        v.ptr as _,
                        d as _,
                        kv,
                        att.ptr as _,
                        m as _,
                        area,
                        &0.,
                        y.ptr as _,
                        d as _,
                        stride,
                        count as _,
                    )
                    .result()
                    .unwrap_or_else(abort_graph);
                }
            }
        }
        if heads == 1 {
            out
        } else {
            self.swap(&out, heads, n, d)
        }
    }
    pub fn attention(&self, q: &Tensor, k: &Tensor, v: &Tensor, config: Attention) -> Tensor {
        let Attention {
            heads,
            kv_heads,
            batch,
            causal,
            position,
            distance,
            biases,
            relative_shift,
            window,
            indices,
        } = config;
        let b = batch.max(1);
        let kv = if kv_heads == 0 { heads } else { kv_heads };
        let hd = q.cols / heads;
        assert!(hd <= 128 && hd * heads == q.cols && hd * kv == k.cols && k.size() == v.size());
        let n = indices.unwrap_or(k).rows / b;
        let out = self.alloc(q.rows, q.cols);
        assert!(
            heads.is_multiple_of(kv)
                && q.rows.is_multiple_of(b)
                && indices.unwrap_or(k).rows.is_multiple_of(b)
        );
        if let Some(bias) = biases {
            assert!(bias.size() >= 2 * q.cols && distance.unwrap().size() >= n * q.cols);
        } else if let Some(dist) = distance {
            assert!(dist.size() >= 73 * hd);
        }
        let relative = if relative_shift {
            assert!(biases.is_some() && position == 0 && b == 1 && n == q.rows);
            assert_eq!(distance.unwrap().size(), (2 * n - 1) * q.cols);
            3
        } else if biases.is_some() {
            2
        } else {
            distance.is_some() as u32
        };
        let decode = hd == 64
            && heads == kv
            && window == 0
            && (indices.is_some() || (b == 1 && causal && position > 0))
            && q.rows == b
            && n == position + 1
            && relative == 0;
        let kernel = if decode {
            kernel::DECODE64
        } else {
            kernel::ATTENTION
        };
        self.dispatch(
            kernel,
            kernel::AttentionParams {
                dst: self.ptr(&out),
                query: self.ptr(q),
                keys: self.ptr(k),
                values: self.ptr(v),
                distance: self.ptr(distance.unwrap_or(q)),
                biases: self.ptr(biases.unwrap_or(q)),
                indices: self.ptr(indices.unwrap_or(q)),
                count: out.size() as u32,
                cols: out.cols as u32,
                heads: heads as u32,
                query_length: (q.rows / b) as u32,
                key_length: n as u32,
                position: position as u32,
                kv_heads: kv as u32,
                causal: causal as u32,
                relative,
                indexed: indices.is_some() as u32,
                window: window as u32,
                _padding_0: [0; 4],
            },
            q.rows * heads * if decode { kernel.block[0] as usize } else { 32 },
        );
        out
    }
}
