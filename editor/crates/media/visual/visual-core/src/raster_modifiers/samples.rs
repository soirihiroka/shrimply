//! Ordered, two-input passes. Resolve times from the playhead, never from
//! the previous presentation, so export, playback and random seeks agree.
use super::{ChainRequest, Eval, ExternalDependency, Operation, RasterModifierEffect as Effect};
use uuid::Uuid;

pub struct FrameSample {
    /// None reuses the current input (spatial pass).
    pub source: Option<ExternalDependency>,
    pub pass: SamplePass,
}

#[derive(Clone, Copy)]
pub enum SamplePass {
    Displace {
        amount: f32,
        scale: f32,
        angle: f32,
    },
    Echo {
        mix: f32,
    },
    Scan {
        angle: f32,
        span: f32,
        frame: u32,
    },
    Denoise {
        mix: f32,
        threshold: f32,
        temporal: bool,
    },
}

impl SamplePass {
    pub fn kernel(self) -> &'static str {
        match self {
            Self::Displace { .. } => "clip_displacement",
            Self::Echo { .. } => "frame_echo",
            Self::Scan { .. } => "time_displacement",
            Self::Denoise { .. } => "video_denoise",
        }
    }

    pub fn needs_flow(self) -> bool {
        matches!(self, Self::Denoise { temporal: true, .. })
    }

    pub fn params(self) -> [f32; 4] {
        match self {
            Self::Displace {
                amount,
                scale,
                angle,
            } => [amount, scale, angle, 0.0],
            Self::Echo { mix } => [mix, 0.0, 0.0, 0.0],
            Self::Scan { angle, span, frame } => [angle.cos(), angle.sin(), span, frame as f32],
            Self::Denoise {
                mix,
                threshold,
                temporal,
            } => [mix, threshold, u32::from(temporal) as f32, 0.0],
        }
    }
}

impl ChainRequest<'_> {
    fn previous(self, before: Uuid, frames: u32) -> Result<Option<ExternalDependency>, String> {
        if self.item.is_live() && !self.item.has_recorded_live_media() {
            return Err("Temporal effects require recorded media".into());
        }
        let offset = panko_core::time_from_frame(u64::from(frames), self.project.fps)
            .ok_or("Temporal effects require a positive frame rate")?;
        // Content can be snapped independently (for example by Transparent Fill).
        // Sample the same project clock during dependency discovery and rendering.
        let mut positions = self.scope_positions.to_vec();
        let position = positions
            .last_mut()
            .ok_or("Missing temporal sample scope")?;
        let time = self.item.playback_sample_time(*position).signed_sub(offset);
        if time < self.item.start {
            return Ok(None);
        }
        *position = time;
        Ok(Some(ExternalDependency {
            before: Some(before),
            address: self.address.clone(),
            scope_positions: positions,
        }))
    }

    pub(super) fn inputs(
        self,
        id: Uuid,
        effect: &Effect,
        e: &mut Eval<'_, '_>,
    ) -> Result<Option<Operation>, String> {
        let source = |item_id| {
            super::external_clip_source(self.project, self.address, self.scope_positions, item_id)
        };
        let mut samples = Vec::new();
        match effect {
            Effect::Mask(mask) => {
                return Ok(Some(Operation::Mask(super::ExternalMask {
                    source: source(mask.item_id),
                    luminance: e.resolve(&mask.mode)
                        == shrimply_visual_modifiers::mask::MaskMode::Luminance,
                    invert: mask.invert,
                })));
            }
            Effect::DisplacementMap(m) if m.item_id.is_some() => {
                if let Some(map) = source(m.item_id) {
                    samples.push(FrameSample {
                        source: Some(map),
                        pass: SamplePass::Displace {
                            amount: e.sc(&m.amount, -512.0, 512.0)
                                / self.project.canvas_size.width.max(1) as f32,
                            scale: e.sc(&m.scale, 1.0, 4096.0)
                                / shrimply_visual_modifiers::displacement_map::DEFAULT_SCALE,
                            angle: e.rad(&m.phase),
                        },
                    });
                }
            }
            Effect::Echo(m) => {
                let decay = e.s01(&m.decay);
                let spacing = e.u(&m.spacing, 1.0, 120.0);
                let mut weight = 1.0;
                let mut total = 1.0;
                for frame in 1..=e.u(&m.count, 1.0, 12.0) {
                    weight *= decay;
                    if weight == 0.0 {
                        break;
                    }
                    let Some(source) = self.previous(id, frame * spacing)? else {
                        break;
                    };
                    total += weight;
                    samples.push(FrameSample {
                        source: Some(source),
                        pass: SamplePass::Echo {
                            mix: weight / total,
                        },
                    });
                }
            }
            Effect::TimeDisplacement(m) => {
                let span = e.s01(&m.amount) * e.u(&m.frames, 1.0, 16.0) as f32;
                let angle = e.rad(&m.angle_degrees);
                for frame in 1..=span.ceil() as u32 {
                    let Some(source) = self.previous(id, frame)? else {
                        break;
                    };
                    samples.push(FrameSample {
                        source: Some(source),
                        pass: SamplePass::Scan { angle, span, frame },
                    });
                }
            }
            Effect::VideoDenoise(m) => {
                let threshold = e.s01(&m.threshold);
                let temporal = e.s01(&m.temporal);
                if temporal > 0.0 && threshold > 0.0 {
                    for frame in 1..=e.u(&m.frames, 1.0, 4.0) {
                        let Some(source) = self.previous(id, frame)? else {
                            break;
                        };
                        samples.push(FrameSample {
                            source: Some(source),
                            pass: SamplePass::Denoise {
                                mix: temporal / (1.0 + temporal * frame as f32),
                                threshold,
                                temporal: true,
                            },
                        });
                    }
                }
                let mix = e.s01(&m.spatial);
                if mix > 0.0 && threshold > 0.0 {
                    samples.push(FrameSample {
                        source: None,
                        pass: SamplePass::Denoise {
                            mix,
                            threshold,
                            temporal: false,
                        },
                    });
                }
            }
            _ => return Ok(None),
        }
        Ok(Some(Operation::Sampled(samples.into_boxed_slice())))
    }
}
