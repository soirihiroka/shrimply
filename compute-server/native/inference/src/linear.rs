use super::*;
impl Gpu {
    /// Shared input/output tables stay packed, including during autoregressive decoding.
    pub fn embedding(&self, name: &str, indices: &[usize]) -> Tensor {
        self.embedding_rows(name, |table| match indices {
            [id] => table.slice(*id, 1),
            _ => self.gather(table, indices),
        })
    }
    pub fn device_embedding(&self, name: &str, ids: &Tensor) -> Tensor {
        self.embedding_rows(name, |table| self.gather_rows(table, ids))
    }
    fn embedding_rows(&self, name: &str, rows: impl FnOnce(&Tensor) -> Tensor) -> Tensor {
        if let Some((table, format)) = self.packed.get(name) {
            self.expand_half(&rows(table), matches!(format, ReducedPrecision::Bf16))
        } else {
            rows(self.weight(name))
        }
    }
    pub(super) fn expand_half(&self, packed: &Tensor, bfloat: bool) -> Tensor {
        let output = self.alloc(packed.rows, packed.cols * 2);
        self.dispatch(
            kernel::EXPAND_HALF,
            kernel::ExpandHalfParams {
                dst: self.ptr(&output),
                input: self.ptr(packed),
                count: output.size() as u32,
                bfloat: bfloat as u32,
            },
            output.size(),
        );
        output
    }
    pub(super) fn pack(&self, x: &Tensor, format: ReducedPrecision) -> Tensor {
        assert!(x.cols.is_multiple_of(2));
        let output = self.alloc(x.rows, x.cols / 2);
        self.dispatch(
            kernel::PACK_HALF,
            kernel::PackHalfParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                count: output.size() as u32,
                bfloat: matches!(format, ReducedPrecision::Bf16) as u32,
            },
            output.size(),
        );
        output
    }
    /// The three-row reduction sums in a different order than cuBLAS.
    /// Use it only for sampled decoding, keeping deterministic logits stable.
    pub fn sampled_projection(&self, x: &Tensor, key: &str) -> Tensor {
        if x.rows == 3
            && self.device.sm < 70
            && let Some((w, ReducedPrecision::Fp16)) = self.packed.get(&format!("{key}.weight"))
        {
            assert_eq!(x.cols, 2 * w.cols);
            let input = self.pack(x, ReducedPrecision::Fp16);
            let out = self.alloc(x.rows, w.rows);
            self.dispatch(
                kernel::THREE_BEAM,
                kernel::ThreeBeamParams {
                    dst: self.ptr(&out),
                    input: self.ptr(&input),
                    weights: self.ptr(w),
                    cols: out.cols as u32,
                    packed_cols: w.cols as u32,
                },
                w.rows * 32,
            );
            self.bias(out, key)
        } else {
            self.linear(x, key)
        }
    }
    pub fn linear(&self, x: &Tensor, key: &str) -> Tensor {
        let name = format!("{key}.weight");
        let y = if let Some((w, format)) = self.packed.get(&name) {
            use cudarc::cublas::sys::cudaDataType_t::*;
            let dtype = match format {
                ReducedPrecision::Bf16 => CUDA_R_16BF,
                ReducedPrecision::Fp16 => CUDA_R_16F,
            };
            assert_eq!(x.cols, 2 * w.cols);
            let input = self.pack(x, *format);
            let y = self.alloc(x.rows, w.rows);
            unsafe {
                cublasGemmEx(
                    self.device.blas,
                    cublasOperation_t::CUBLAS_OP_T,
                    cublasOperation_t::CUBLAS_OP_N,
                    w.rows as _,
                    x.rows as _,
                    x.cols as _,
                    (&1f32 as *const f32).cast(),
                    w.ptr as _,
                    dtype,
                    x.cols as _,
                    input.ptr as _,
                    dtype,
                    x.cols as _,
                    (&0f32 as *const f32).cast(),
                    y.ptr as _,
                    CUDA_R_32F,
                    w.rows as _,
                    cublasComputeType_t::CUBLAS_COMPUTE_32F,
                    cublasGemmAlgo_t::CUBLAS_GEMM_DEFAULT,
                )
                .result()
                .unwrap_or_else(abort_graph);
            }
            y
        } else {
            self.mm(x, self.weight(&name))
        };
        self.bias(y, key)
    }
    pub(super) fn bias(&self, x: Tensor, key: &str) -> Tensor {
        if let Some(b) = self.weights.get(&format!("{key}.bias")) {
            self.add(&x, b)
        } else {
            x
        }
    }
}
