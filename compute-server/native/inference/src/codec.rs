use super::*;

impl Gpu {
    /// Convert Conv1d OIK filters to the time-major window layout on load.
    pub fn pack_audio_filters(&mut self, include: impl Fn(&str) -> bool) {
        for (name, shape) in &self.shapes {
            if let &[_, channels, kernel] = shape.as_ref()
                && channels > 1
                && kernel > 1
                && name.ends_with(".weight")
                && include(name)
            {
                let w = self.weight(name);
                let packed = self.swap(w, channels, kernel, 1).view(channels * kernel);
                self.weights.insert(name.clone(), packed);
            }
        }
    }

    pub fn codec_rotary(&self, x: &Tensor) -> Tensor {
        assert!(x.cols.is_multiple_of(64));
        let output = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::ROTARY,
            kernel::RotaryParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                rotation: self.ptr(x),
                count: output.size() as u32,
                cols: output.cols as u32,
                head_width: 64,
                length: x.rows as u32,
                position: 0,
                mode: 2,
            },
            output.size(),
        );
        output
    }

    pub fn decode_codebook(&self, key: &str, ids: &Tensor) -> Tensor {
        let sums = self.weight(&format!("{key}.embedding_sum"));
        let counts = self.weight(&format!("{key}.cluster_usage"));
        assert_eq!(sums.rows, counts.size());
        assert_eq!(ids.cols, 1);
        let output = self.alloc(ids.rows, sums.cols);
        self.dispatch(
            kernel::DECODE_CODEBOOK,
            kernel::DecodeCodebookParams {
                dst: self.ptr(&output),
                sums: self.ptr(sums),
                counts: self.ptr(counts),
                indices: self.ptr(ids),
                count: output.size() as u32,
                cols: output.cols as u32,
                full_table: 0,
                codes: sums.rows as u32,
            },
            output.size(),
        );
        output
    }

    pub fn snake_beta(&self, x: &Tensor, key: &str) -> Tensor {
        let alpha = self.weight(&format!("{key}.alpha"));
        let beta = self.weight(&format!("{key}.beta"));
        assert_eq!(x.cols, alpha.size());
        assert_eq!(x.cols, beta.size());
        let output = self.alloc(x.rows, x.cols);
        self.dispatch(
            kernel::SNAKE_BETA,
            kernel::SnakeBetaParams {
                dst: self.ptr(&output),
                input: self.ptr(x),
                alpha: self.ptr(alpha),
                beta: self.ptr(beta),
                count: output.size() as u32,
                cols: output.cols as u32,
            },
            output.size(),
        );
        output
    }
}

impl Gpu {
    pub fn speaker_stats(&self, x: &Tensor, logits: Option<&Tensor>) -> Tensor {
        assert!(logits.is_none_or(|l| l.size() == x.size()));
        let stats = self.alloc(2, x.cols);
        self.dispatch(
            kernel::SPEAKER_STATS,
            kernel::SpeakerStatsParams {
                dst: self.ptr(&stats),
                input: self.ptr(x),
                logits: self.ptr(logits.unwrap_or(x)),
                cols: stats.cols as u32,
                rows: x.rows as u32,
                has_logits: logits.is_some() as u32,
                _padding_0: [0; 4],
            },
            x.cols * 32,
        );
        stats.view(x.cols * 2)
    }

    pub fn encode_codebook(&self, x: &Tensor, key: &str) -> (Tensor, Tensor) {
        let sums = self.weight(&format!("{key}.embed_sum"));
        let usage = self.weight(&format!("{key}.cluster_usage"));
        assert_eq!(sums.rows, usage.size());
        let table = {
            let output = self.alloc(sums.rows, sums.cols);
            self.dispatch(
                kernel::DECODE_CODEBOOK,
                kernel::DecodeCodebookParams {
                    dst: self.ptr(&output),
                    sums: self.ptr(sums),
                    counts: self.ptr(usage),
                    indices: self.ptr(usage),
                    count: output.size() as u32,
                    cols: output.cols as u32,
                    full_table: 1,
                    codes: 0,
                },
                output.size(),
            );
            output
        };
        // Argmin ||x-c||² = argmax x·c - ||c||²/2.
        let penalty = self.alloc(1, table.rows);
        self.dispatch(
            kernel::CODE_PENALTY,
            kernel::CodePenaltyParams {
                dst: self.ptr(&penalty),
                table: self.ptr(&table),
                count: penalty.size() as u32,
                codes: table.cols as u32,
            },
            table.rows * 32,
        );
        let ids = self.row_argmax(&self.add(&self.mm(x, &table), &penalty), false);
        let selected = self.gather_rows(&table, &ids);
        (self.add_scaled(x, &selected, -1.), ids)
    }
}

pub struct CodecSampling {
    pub top_k: usize,
    pub temperature: f32,
    pub draw: f32,
    pub eos: Option<(usize, bool, f32)>,
}
impl Gpu {
    pub fn codec_pick(
        &self,
        logits: &Tensor,
        seen: &Tensor,
        dst: &Tensor,
        settings: CodecSampling,
    ) {
        let (eos, enabled, penalty) = settings.eos.unwrap_or((0, false, 1.));
        assert_eq!(seen.size(), 2049);
        assert_eq!(dst.size(), 1);
        assert!(if eos == 0 {
            logits.size() == 2048
        } else {
            eos >= 2048 && eos < logits.size()
        });
        let count = 2048 + usize::from(enabled);
        let k = if settings.top_k == 0 {
            count
        } else {
            settings.top_k.min(count)
        };
        self.dispatch(
            kernel::CODEC_PICK,
            kernel::CodecPickParams {
                dst: self.ptr(dst),
                logits: self.ptr(logits),
                seen: self.ptr(seen),
                top_k: k as u32,
                eos: eos as u32,
                enabled: enabled as u32,
                penalty,
                temperature: settings.temperature,
                draw: settings.draw,
            },
            1,
        );
    }
}
