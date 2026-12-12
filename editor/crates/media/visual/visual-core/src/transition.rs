//! Transition timing and spatial state shared by GPU backends.
use shrimply_project_document::project::{
    Time, TransitionSide, VideoItem, VisualTransition, VisualTransitionKind,
};

pub fn active_visual_transition(
    item: &VideoItem,
    position: Time,
) -> Option<(TransitionSide, &VisualTransition, f32, f32)> {
    for (side, transition) in [
        (TransitionSide::Intro, item.transitions.intro.as_ref()),
        (TransitionSide::Outro, item.transitions.outro.as_ref()),
    ] {
        let Some(transition) = transition else {
            continue;
        };
        if let Some(progress) = panko_media::transition_progress(
            item.start,
            item.end,
            transition.duration,
            side,
            position,
        ) {
            let eased = transition.interpolation.value(f64::from(progress)) as f32;
            let visible = match side {
                TransitionSide::Intro => eased,
                TransitionSide::Outro => 1.0 - eased,
            };
            return Some((side, transition, visible, progress));
        }
    }
    None
}

#[derive(Clone, Copy)]
pub struct Spatial {
    pub opacity: f32,
    pub transform: panko::Mat3,
}

pub fn spatial(transition: &VisualTransition, visible: f32, center: panko::Vec2) -> Spatial {
    let mut spatial = Spatial {
        opacity: 1.0,
        transform: panko::Mat3::IDENTITY,
    };
    if matches!(
        transition.kind,
        VisualTransitionKind::Fade | VisualTransitionKind::SlideFade
    ) {
        spatial.opacity *= visible.clamp(0.0, 1.0);
    }
    if matches!(
        transition.kind,
        VisualTransitionKind::Slide | VisualTransitionKind::SlideFade
    ) {
        let offset = panko_media::polar_degrees(
            transition.slide_distance * (1.0 - visible),
            transition.slide_rotation_degrees,
        );
        spatial.transform = panko::Mat3::from_translation(offset);
    }
    if matches!(
        transition.kind,
        VisualTransitionKind::Zoom | VisualTransitionKind::Spin
    ) {
        let scale = panko_media::lerp(transition.effect_amount.clamp(0.0, 2.0), 1.0, visible);
        let rotation = if transition.kind == VisualTransitionKind::Spin {
            transition.effect_angle_degrees * (1.0 - visible)
        } else {
            0.0
        };
        spatial.transform = panko::Mat3::from_scale_angle_translation(
            panko::Vec2::splat(scale),
            rotation.to_radians(),
            center,
        ) * panko::Mat3::from_translation(-center);
    }
    if transition.effect_fade
        && matches!(
            transition.kind,
            VisualTransitionKind::Blur | VisualTransitionKind::Pixelate
        )
    {
        spatial.opacity *= visible;
    }
    spatial
}

#[cfg(not(target_arch = "wasm32"))]
pub use desktop::*;
#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::*;
    use shrimply_project_document::project::{VisualClipTransition, VisualClipTransitionKind};
    use shrimply_render_core::{
        VisualTransitionMaskKind,
        effects::{PixelEffect, TransitionMask},
    };
    fn raster(
        side: TransitionSide,
        transition: &VisualTransition,
        visibility: f32,
        center: panko::Vec2,
    ) -> Option<PixelEffect> {
        let mut mask = TransitionMask {
            kind: VisualTransitionMaskKind::Wipe,
            visibility,
            angle_degrees: transition.effect_angle_degrees,
            softness: transition.effect_detail,
            center,
            normalized_center: false,
            grain_size: 1,
            line_variation: 0.0,
            circle_direction: panko::Vec2::ZERO,
            circle_growth_feather: 0.0,
        };
        mask.kind = match transition.kind {
            VisualTransitionKind::Wipe => VisualTransitionMaskKind::Wipe,
            VisualTransitionKind::Iris | VisualTransitionKind::ClockWipe => {
                mask.grain_size = u32::from(transition.effect_amount >= 0.5);
                if transition.kind == VisualTransitionKind::Iris {
                    mask.angle_degrees = 0.0;
                    mask.center = transition.iris_center;
                    mask.normalized_center = true;
                    VisualTransitionMaskKind::Iris
                } else {
                    VisualTransitionMaskKind::ClockWipe
                }
            }
            VisualTransitionKind::Blur => {
                let radius = (transition.effect_amount * (1.0 - visibility))
                    .round()
                    .clamp(0.0, 100.0) as u32;
                return (radius > 0).then_some(PixelEffect::TransitionBlur(radius));
            }
            VisualTransitionKind::Pixelate => {
                let block_size =
                    panko_media::lerp(transition.effect_amount.clamp(1.0, 512.0), 1.0, visibility)
                        .round() as u32;
                return (block_size > 1).then_some(PixelEffect::TransitionPixelate(block_size));
            }
            VisualTransitionKind::Dissolve => {
                mask.angle_degrees = 0.0;
                mask.softness = 0.0;
                mask.grain_size = transition.effect_detail.round().clamp(1.0, 64.0) as u32;
                VisualTransitionMaskKind::Dissolve
            }
            VisualTransitionKind::TriangularFold => {
                mask.softness = transition.effect_amount;
                mask.grain_size = transition.effect_detail.round().clamp(32.0, 512.0) as u32;
                VisualTransitionMaskKind::TriangularFold
            }
            VisualTransitionKind::StreakWipe => {
                mask.softness = transition.effect_softness;
                mask.grain_size = transition.effect_detail.round().clamp(1.0, 256.0) as u32;
                mask.line_variation = transition.effect_amount.clamp(0.0, 1.0);
                VisualTransitionMaskKind::StreakWipe
            }
            VisualTransitionKind::Circles => {
                mask.softness = 0.0;
                mask.center = transition.iris_center;
                mask.normalized_center = true;
                mask.grain_size = transition.effect_detail.round().clamp(4.0, 1024.0) as u32;
                mask.line_variation = transition.effect_amount.clamp(0.0, 1.0);
                let direction = panko_media::polar_degrees(
                    transition.circle_direction_strength,
                    transition.effect_angle_degrees.rem_euclid(360.0),
                );
                // Visibility runs backwards on the outro, so reverse the sweep as well.
                mask.circle_direction = match side {
                    TransitionSide::Intro => direction,
                    TransitionSide::Outro => -direction,
                };
                mask.circle_growth_feather = transition.circle_growth_feather;
                VisualTransitionMaskKind::Circles
            }
            _ => return None,
        };
        Some(PixelEffect::TransitionMask(mask))
    }

    #[derive(Clone, Copy)]
    pub struct Origami {
        pub visibility: f32,
        pub depth: f32,
        pub direction_degrees: f32,
        pub grid: u32,
    }

    #[derive(Clone, Copy)]
    pub enum RasterTransition {
        Pixel(PixelEffect),
        Origami(Origami),
    }

    pub fn raster_plan(
        side: TransitionSide,
        transition: &VisualTransition,
        visibility: f32,
        center: panko::Vec2,
    ) -> Option<RasterTransition> {
        let visibility = visibility.clamp(0.0, 1.0);
        if transition.kind == VisualTransitionKind::Origami && visibility < 0.98 {
            return Some(RasterTransition::Origami(Origami {
                visibility,
                depth: transition.effect_amount,
                direction_degrees: transition.effect_angle_degrees,
                grid: transition.effect_detail.round().clamp(2.0, 6.0) as u32,
            }));
        }
        raster(side, transition, visibility, center).map(RasterTransition::Pixel)
    }

    pub fn clip_mask(transition: &VisualClipTransition, progress: f32) -> Option<PixelEffect> {
        let (kind, center, normalized_center, grain_size) = match transition.kind {
            VisualClipTransitionKind::Wipe => {
                (VisualTransitionMaskKind::Wipe, panko::Vec2::ZERO, false, 1)
            }
            VisualClipTransitionKind::Iris => (
                VisualTransitionMaskKind::Iris,
                transition.center,
                true,
                u32::from(transition.iris_from_inside),
            ),
            VisualClipTransitionKind::Dissolve => (
                VisualTransitionMaskKind::Dissolve,
                panko::Vec2::ZERO,
                false,
                transition.dissolve_grain_size,
            ),
            VisualClipTransitionKind::ClockWipe => (
                VisualTransitionMaskKind::ClockWipe,
                transition.center,
                true,
                u32::from(transition.clockwise),
            ),
            _ => return None,
        };
        Some(PixelEffect::TransitionMask(TransitionMask {
            kind,
            visibility: progress.clamp(0.0, 1.0),
            angle_degrees: transition.direction_degrees,
            softness: transition.softness,
            center,
            normalized_center,
            grain_size,
            line_variation: 0.0,
            circle_direction: panko::Vec2::ZERO,
            circle_growth_feather: 0.0,
        }))
    }
}
