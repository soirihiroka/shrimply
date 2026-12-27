use super::*;
impl Gpu {
    fn token_candidates(&self, x: &Tensor, start: usize) -> Tensor {
        const TILE: usize = 1024;
        assert!(x.size() <= 1 << 24);
        let groups = x.size().div_ceil(TILE);
        let out = self.alloc(groups, 2);
        self.dispatch(
            kernel::MAX_CANDIDATES,
            kernel::MaxCandidatesParams {
                dst: self.ptr(&out),
                logits: self.ptr(x),
                tile_size: TILE as u32,
                vocab_size: x.size() as u32,
                start: start as u32,
                _padding_0: [0; 4],
            },
            groups * kernel::MAX_CANDIDATES.block[0] as usize,
        );
        out
    }
    pub fn argmax(&self, x: &Tensor) -> Result<usize> {
        let top = self.token_candidates(x, 0);
        let id = {
            let output = self.alloc(1, 1);
            self.dispatch(
                kernel::TOKEN_DECISION,
                kernel::TokenDecisionParams {
                    dst: self.ptr(&output),
                    candidates: self.ptr(&top),
                    scores: std::ptr::null(),
                    cols: output.cols as u32,
                    groups: top.rows as u32,
                    start: 0,
                    end: 0,
                    offset: 0,
                    _padding_0: [0; 4],
                },
                output.size(),
            );
            output
        }
        .read()[0];
        ensure!(id >= 0. && id < x.size() as f32, "invalid token logits");
        Ok(id as usize)
    }
    pub fn tdt_decision(&self, scores: &Tensor, durations: &Tensor) -> Result<(usize, usize)> {
        let top = self.token_candidates(scores, 0);
        let result = {
            let output = self.alloc(1, 2);
            self.dispatch(
                kernel::TOKEN_DECISION,
                kernel::TokenDecisionParams {
                    dst: self.ptr(&output),
                    candidates: self.ptr(&top),
                    scores: self.ptr(durations),
                    cols: output.cols as u32,
                    groups: top.rows as u32,
                    start: 0,
                    end: durations.size() as u32,
                    offset: 0,
                    _padding_0: [0; 4],
                },
                output.size(),
            );
            output
        }
        .read();
        ensure!(
            result.iter().all(|&id| id >= 0.),
            "invalid transducer logits"
        );
        Ok((result[0] as usize, result[1] as usize))
    }
    pub fn whisper_decision(
        &self,
        scores: &Tensor,
        text: std::ops::Range<usize>,
        time: std::ops::Range<usize>,
    ) -> Result<usize> {
        let ts = text.end;
        assert!(ts > 0 && ts < scores.size() && time.start >= ts && time.end <= scores.size());
        let scores = scores.view(1);
        let top = self.token_candidates(&scores.slice(0, ts), text.start);
        let timestamps = scores.slice(ts, scores.rows - ts);
        let id = {
            let output = self.alloc(1, 1);
            self.dispatch(
                kernel::TOKEN_DECISION,
                kernel::TokenDecisionParams {
                    dst: self.ptr(&output),
                    candidates: self.ptr(&top),
                    scores: self.ptr(&timestamps),
                    cols: output.cols as u32,
                    groups: top.rows as u32,
                    start: (time.start - ts) as u32,
                    end: (time.end - ts) as u32,
                    offset: ts as u32,
                    _padding_0: [0; 4],
                },
                output.size(),
            );
            output
        }
        .read()[0];
        ensure!(id >= 0., "invalid Whisper logits");
        Ok(id as usize)
    }
    pub fn row_argmax(&self, x: &Tensor, probability: bool) -> Tensor {
        let out = self.alloc(x.rows, 1 + usize::from(probability));
        self.dispatch(
            kernel::ROW_ARGMAX,
            kernel::RowArgmaxParams {
                dst: self.ptr(&out),
                logits: self.ptr(x),
                cols: out.cols as u32,
                classes: x.cols as u32,
            },
            x.rows * kernel::ROW_ARGMAX.block[0] as usize,
        );
        out
    }
    pub fn mel_candidates(
        &self,
        x: &Tensor,
        history: Option<&Tensor>,
        last_token: Option<usize>,
        penalty: f32,
        limit: usize,
    ) -> Tensor {
        assert_eq!(x.cols, 8194);
        let many = last_token.is_none();
        let steps = history.map_or(0, |t| {
            assert_eq!(t.rows, x.rows);
            if many {
                t.cols
            } else {
                assert_eq!(t.cols, 8194);
                0
            }
        });
        let result = self.alloc(x.rows, if limit == 0 { x.cols } else { limit * 2 });
        self.dispatch(
            kernel::MEL_CANDIDATES,
            kernel::MelCandidatesParams {
                dst: self.ptr(&result),
                logits: self.ptr(x),
                history: self.ptr(history.unwrap_or(x)),
                cols: result.cols as u32,
                steps: steps as u32,
                many: many as u32,
                penalty,
                limit: limit as u32,
                last_token: last_token.unwrap_or_default() as u32,
            },
            x.rows * kernel::MEL_CANDIDATES.block[0] as usize,
        );
        result
    }
}
