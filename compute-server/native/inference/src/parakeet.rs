use super::*;

impl Gpu {
    pub fn relative_positions(&self, length: usize, dim: usize) -> Tensor {
        assert!(length > 0 && dim.is_multiple_of(2));
        let out = self.alloc(2 * length - 1, dim);
        self.dispatch(
            kernel::RELATIVE_POSITIONS,
            kernel::RelativePositionsParams {
                dst: self.ptr(&out),
                count: out.size() as u32,
                cols: out.cols as u32,
            },
            out.size(),
        );
        out
    }

    /// The two rows of state hold the previous hidden and cell vectors.
    pub fn lstm_step(&self, input: &Tensor, state: &Tensor, key: &str, layer: usize) -> Tensor {
        assert_eq!(state.rows, 2);
        assert_eq!(input.rows, 1);
        let weight = |name: &str| self.weight(&format!("{key}.{name}_l{layer}"));
        let x = self.mm(input, weight("weight_ih"));
        let h = self.mm(&state.slice(0, 1), weight("weight_hh"));
        let bx = weight("bias_ih");
        let bh = weight("bias_hh");
        for a in [&x, &h, bx, bh] {
            assert_eq!(a.size(), 4 * state.cols);
        }
        let out = self.alloc(2, state.cols);
        self.dispatch(
            kernel::LSTM_STEP,
            kernel::LstmStepParams {
                dst: self.ptr(&out),
                input: self.ptr(&x),
                hidden: self.ptr(&h),
                input_bias: self.ptr(bx),
                hidden_bias: self.ptr(bh),
                cell: self.ptr(&state.slice(1, 1)),
                cols: out.cols as u32,
                _padding_0: [0; 4],
            },
            state.cols,
        );
        out
    }
}
