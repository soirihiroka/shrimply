//! Transition timing and spatial state shared by GPU backends.
use panko::{Mat3, Vec2};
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
    pub transform: Mat3,
}

impl Default for Spatial {
    fn default() -> Self {
        Self {
            opacity: 1.0,
            transform: Mat3::IDENTITY,
        }
    }
}

pub(crate) fn scale_around_center(scale: f32, rotation_radians: f32, center: Vec2) -> Mat3 {
    Mat3::from_scale_angle_translation(Vec2::splat(scale), rotation_radians, center)
        * Mat3::from_translation(-center)
}

pub fn spatial(transition: &VisualTransition, visible: f32, center: Vec2) -> Spatial {
    use VisualTransitionKind::*;
    let mut spatial = Spatial::default();
    match transition.kind {
        Fade => spatial.opacity = visible.clamp(0.0, 1.0),
        Slide | SlideFade => {
            if transition.kind == SlideFade {
                spatial.opacity = visible.clamp(0.0, 1.0);
            }
            spatial.transform = Mat3::from_translation(panko_media::polar_degrees(
                transition.slide_distance * (1.0 - visible),
                transition.slide_rotation_degrees,
            ));
        }
        Zoom | Spin => {
            let scale = panko_media::lerp(transition.effect_amount.clamp(0.0, 2.0), 1.0, visible);
            let rotation = if transition.kind == Spin {
                transition.effect_angle_degrees * (1.0 - visible)
            } else {
                0.0
            };
            spatial.transform = scale_around_center(scale, rotation.to_radians(), center);
        }
        Blur | Pixelate if transition.effect_fade => spatial.opacity = visible,
        _ => {}
    }
    spatial
}

use shrimply_project_document::project::{VisualClipTransition, VisualClipTransitionKind};
pub use shrimply_render_core::VisualTransitionMaskKind;
pub use shrimply_render_core::effects::PixelEffect;
use shrimply_render_core::effects::TransitionMask;

#[derive(Clone, Copy)]
pub struct Origami {
    pub visibility: f32,
    pub depth: f32,
    pub direction_degrees: f32,
    pub grid: u32,
}

impl Origami {
    pub fn vertices(self, [width, height]: [u32; 2]) -> Vec<f32> {
        panko_media::origami_mesh_vertices(
            width,
            height,
            self.grid,
            self.visibility,
            self.depth,
            self.direction_degrees,
        )
    }
}

#[derive(Clone, Copy)]
pub enum RasterTransition {
    Pixel(PixelEffect),
    Origami(Origami),
}

pub struct TransitionStage {
    pub transform: Mat3,
    pub effect: Option<RasterTransition>,
}

/// Stages run in clip-local then pair order. Retained canvases enter them in reverse.
pub fn raster_stages(
    visual: Option<(TransitionSide, &VisualTransition, f32, f32)>,
    clip: Option<crate::clip_transition::ActiveClipTransition>,
    center: Vec2,
    canvas: shrimply_project_document::project::CanvasSize,
    opacity: &mut f32,
) -> impl DoubleEndedIterator<Item = TransitionStage> + use<> {
    use crate::clip_transition::{self, ClipTransitionRole};
    let local = visual.map(|(side, transition, visible, _)| {
        let state = spatial(transition, visible, center);
        *opacity *= state.opacity;
        TransitionStage {
            transform: state.transform,
            effect: raster_plan(side, transition, visible, center),
        }
    });
    let pair = clip
        .filter(|t| t.definition.kind != VisualClipTransitionKind::Morph)
        .map(|t| {
            let state = clip_transition::spatial(t, canvas);
            *opacity *= state.opacity;
            TransitionStage {
                transform: state.transform,
                effect: if t.role == ClipTransitionRole::Incoming {
                    clip_mask(&t.definition, t.progress).map(RasterTransition::Pixel)
                } else {
                    None
                },
            }
        });
    [local, pair].into_iter().flatten()
}

fn base_mask(
    kind: VisualTransitionMaskKind,
    visibility: f32,
    angle_degrees: f32,
    softness: f32,
    center: Vec2,
) -> TransitionMask {
    TransitionMask {
        kind,
        visibility,
        angle_degrees,
        softness,
        center,
        normalized_center: false,
        grain_size: 1,
        line_variation: 0.0,
        circle_direction: Vec2::ZERO,
        circle_growth_feather: 0.0,
    }
}

pub fn raster_plan(
    side: TransitionSide,
    transition: &VisualTransition,
    visibility: f32,
    center: Vec2,
) -> Option<RasterTransition> {
    use VisualTransitionKind as Kind;
    let visibility = visibility.clamp(0.0, 1.0);
    if transition.kind == Kind::Origami && visibility < 0.98 {
        return Some(RasterTransition::Origami(Origami {
            visibility,
            depth: transition.effect_amount,
            direction_degrees: transition.effect_angle_degrees,
            grid: transition.effect_detail.round().clamp(2.0, 6.0) as u32,
        }));
    }
    let mut mask = base_mask(
        VisualTransitionMaskKind::Wipe,
        visibility,
        transition.effect_angle_degrees,
        transition.effect_detail,
        center,
    );
    mask.kind = match transition.kind {
        Kind::Wipe => VisualTransitionMaskKind::Wipe,
        Kind::Iris | Kind::ClockWipe => {
            mask.grain_size = u32::from(transition.effect_amount >= 0.5);
            if transition.kind == Kind::Iris {
                mask.angle_degrees = 0.0;
                mask.center = transition.iris_center;
                mask.normalized_center = true;
                VisualTransitionMaskKind::Iris
            } else {
                VisualTransitionMaskKind::ClockWipe
            }
        }
        Kind::Blur => {
            let radius = (transition.effect_amount * (1.0 - visibility))
                .round()
                .clamp(0.0, 100.0) as u32;
            return (radius > 0)
                .then_some(RasterTransition::Pixel(PixelEffect::TransitionBlur(radius)));
        }
        Kind::Pixelate => {
            let block_size =
                panko_media::lerp(transition.effect_amount.clamp(1.0, 512.0), 1.0, visibility)
                    .round() as u32;
            return (block_size > 1).then_some(RasterTransition::Pixel(
                PixelEffect::TransitionPixelate(block_size),
            ));
        }
        Kind::Dissolve => {
            mask.angle_degrees = 0.0;
            mask.softness = 0.0;
            mask.grain_size = transition.effect_detail.round().clamp(1.0, 64.0) as u32;
            VisualTransitionMaskKind::Dissolve
        }
        Kind::TriangularFold => {
            mask.softness = transition.effect_amount;
            mask.grain_size = transition.effect_detail.round().clamp(32.0, 512.0) as u32;
            VisualTransitionMaskKind::TriangularFold
        }
        Kind::StreakWipe => {
            mask.softness = transition.effect_softness;
            mask.grain_size = transition.effect_detail.round().clamp(1.0, 256.0) as u32;
            mask.line_variation = transition.effect_amount.clamp(0.0, 1.0);
            VisualTransitionMaskKind::StreakWipe
        }
        Kind::Circles => {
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
    Some(RasterTransition::Pixel(PixelEffect::TransitionMask(mask)))
}

pub fn clip_mask(transition: &VisualClipTransition, progress: f32) -> Option<PixelEffect> {
    let (kind, center, normalized_center, grain_size) = match transition.kind {
        VisualClipTransitionKind::Wipe => (VisualTransitionMaskKind::Wipe, Vec2::ZERO, false, 1),
        VisualClipTransitionKind::Iris => (
            VisualTransitionMaskKind::Iris,
            transition.center,
            true,
            u32::from(transition.iris_from_inside),
        ),
        VisualClipTransitionKind::Dissolve => (
            VisualTransitionMaskKind::Dissolve,
            Vec2::ZERO,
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
    let mut mask = base_mask(
        kind,
        progress.clamp(0.0, 1.0),
        transition.direction_degrees,
        transition.softness,
        center,
    );
    mask.normalized_center = normalized_center;
    mask.grain_size = grain_size;
    Some(PixelEffect::TransitionMask(mask))
}
