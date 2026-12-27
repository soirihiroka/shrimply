use panko_core::{Fraction, Time};

#[derive(Clone, Debug)]
pub enum Animation {
    FixedRate {
        fps: Fraction,
        start: u32,
        end: u32,
        current: u32,
    },
    Variable {
        frame_ends: Box<[Fraction]>,
        current: u32,
    },
}

impl Animation {
    pub fn duration(&self) -> Time {
        match self {
            Self::FixedRate {
                fps, start, end, ..
            } => panko_core::time_from_frame(u64::from(*end - *start) + 1, *fps)
                .expect("validated fixed-rate playback range"),
            Self::Variable { frame_ends, .. } => Time {
                seconds: frame_ends.last().copied().unwrap_or_default(),
            },
        }
    }

    pub fn fps(&self) -> Fraction {
        match self {
            Self::FixedRate { fps, .. } => *fps,
            Self::Variable { frame_ends, .. } => {
                let total = self.duration().seconds;
                if total > Fraction::from(0) && !frame_ends.is_empty() {
                    Fraction::from(frame_ends.len() as u64) / total
                } else {
                    Fraction::from(24)
                }
            }
        }
    }

    pub fn current(&self) -> u32 {
        match self {
            Self::FixedRate { current, .. } | Self::Variable { current, .. } => *current,
        }
    }

    pub fn frame_at(&self, time: Time) -> u32 {
        match self {
            Self::FixedRate {
                fps, start, end, ..
            } => *start + time.as_frame(*fps).min(u64::from(*end - *start)) as u32,
            Self::Variable { frame_ends, .. } => frame_ends
                .partition_point(|&end| end <= time.seconds)
                .min(frame_ends.len().saturating_sub(1))
                as u32,
        }
    }
}
