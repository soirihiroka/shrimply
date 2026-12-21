//! Transition timing and spatial state shared by GPU backends.
use panko::{Mat3, Vec2};
use panko_geometry::Size2D;
use shrimply_project_document::project::{
    CanvasSize, Time, TransitionSide, VideoItem, VisualTransition, VisualTransitionKind,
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

pub fn spatial(
    transition: &VisualTransition,
    visible: f32,
    center: Vec2,
    canvas: CanvasSize,
) -> Spatial {
    use VisualTransitionKind::*;
    let mut spatial = Spatial::default();
    let fade = match transition.kind {
        Fade | SlideFade | Rise => true,
        Blur | Pixelate | ZoomBlur | Whip | Glitch => transition.effect_fade,
        _ => false,
    };
    if fade {
        spatial.opacity = visible.clamp(0.0, 1.0);
    }
    match transition.kind {
        Slide | SlideFade | Whip | Drop | Rise => {
            let (distance, angle) = if matches!(transition.kind, Slide | SlideFade) {
                (transition.slide_distance, transition.slide_rotation_degrees)
            } else {
                let angle = transition.effect_angle_degrees;
                (
                    panko_media::clip_transition_travel_distance(canvas, angle)
                        * transition.effect_amount,
                    angle,
                )
            };
            spatial.transform = Mat3::from_translation(panko_media::polar_degrees(
                distance * (1.0 - visible),
                angle,
            ));
        }
        Zoom | Spin | Pop | ZoomBlur => {
            let scale = panko_media::lerp(transition.effect_amount.clamp(0.0, 2.0), 1.0, visible);
            let rotation = if matches!(transition.kind, Spin | Pop) {
                transition.effect_angle_degrees * (1.0 - visible)
            } else {
                0.0
            };
            let pivot = if transition.kind == ZoomBlur {
                transition.iris_center * canvas.size_2d()
            } else {
                center
            };
            spatial.transform =
                panko_media::scale_around_center(Vec2::splat(scale), rotation.to_radians(), pivot);
        }
        Flip if visible <= 0.0 => spatial.opacity = 0.0,
        TvPower => {
            let scale = panko_media::tv_power_scale(visible, transition.effect_amount);
            spatial.transform = panko_media::scale_around_center(scale, 0.0, center);
        }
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
    canvas: CanvasSize,
    opacity: &mut f32,
) -> impl DoubleEndedIterator<Item = TransitionStage> + use<> {
    use crate::clip_transition::{self, ClipTransitionRole};
    let mut stage = |state: Spatial, effect| {
        *opacity *= state.opacity;
        TransitionStage {
            transform: state.transform,
            effect,
        }
    };
    let local = visual.map(|(side, transition, visible, _)| {
        stage(
            spatial(transition, visible, center, canvas),
            raster_plan(side, transition, visible, center),
        )
    });
    let pair = clip
        .filter(|t| t.definition.kind != VisualClipTransitionKind::Morph)
        .map(|t| {
            if t.definition.kind.is_motion() {
                let (state, effect) = paired_motion(t, canvas);
                return stage(state, effect);
            }
            let state = clip_transition::spatial(t, canvas);
            let mask = (t.role == ClipTransitionRole::Incoming)
                .then(|| clip_mask(&t.definition, t.progress))
                .flatten();
            stage(state, mask.map(RasterTransition::Pixel))
        });
    [local, pair].into_iter().flatten()
}

/// Use the same transforms and pixel filters on both sides of a cut as at a clip edge.
fn paired_motion(
    t: crate::clip_transition::ActiveClipTransition,
    canvas: CanvasSize,
) -> (Spatial, Option<RasterTransition>) {
    use crate::clip_transition::ClipTransitionRole;
    use VisualClipTransitionKind as Cut;
    use VisualTransitionKind as Edge;
    let incoming = t.role == ClipTransitionRole::Incoming;
    let (side, visible) = if incoming {
        (TransitionSide::Intro, t.progress)
    } else {
        (TransitionSide::Outro, 1.0 - t.progress)
    };
    let motion = t.motion();
    let mut edge = VisualTransition {
        effect_fade: incoming,
        iris_center: t.definition.center,
        ..Default::default()
    };
    edge.kind = match motion.kind {
        Cut::WhipPan | Cut::BouncePush => {
            edge.effect_angle_degrees =
                motion.direction_degrees + if incoming { 0.0 } else { 180.0 };
            edge.effect_fade = false;
            edge.effect_detail = motion.strength * 100.0;
            if motion.kind == Cut::WhipPan {
                Edge::Whip
            } else {
                Edge::Drop
            }
        }
        Cut::CrashZoom => {
            let zoom = 1.0 + motion.strength;
            edge.effect_amount = if incoming { zoom.recip() } else { zoom };
            edge.effect_detail = motion.strength;
            Edge::ZoomBlur
        }
        Cut::Spin => {
            let angle = motion.direction_degrees.to_radians()
                * if incoming { -1.0 } else { 1.0 }
                * (1.0 - visible);
            let size = canvas.size_2d();
            let scale = panko_media::rotation_cover(size, angle) * (2.0 * visible).min(1.0);
            return (
                Spatial {
                    transform: panko_media::scale_around_center(
                        Vec2::splat(scale),
                        angle,
                        t.definition.center * size,
                    ),
                    opacity: 1.0,
                },
                None,
            );
        }
        Cut::Glitch | Cut::Flip => {
            edge.effect_amount = motion.strength;
            if motion.kind == Cut::Flip {
                Edge::Flip
            } else {
                Edge::Glitch
            }
        }
        _ => unreachable!("non-motion cut"),
    };
    let center = t.definition.center * canvas.size_2d();
    let mut state = spatial(&edge, visible, center, canvas);
    // Cover the trailing edge during the incoming push's overshoot.
    if incoming && t.progress > 1.0 {
        state.transform *=
            panko_media::scale_around_center(Vec2::splat(2.0 * t.progress - 1.0), 0.0, center);
    }
    if !incoming && t.progress >= 1.0 {
        state.opacity = 0.0;
    }
    // Blur and tearing peak at the cut and vanish at both ends.
    let filter_visibility = if matches!(edge.kind, Edge::Whip | Edge::ZoomBlur | Edge::Glitch) {
        (2.0 * t.progress - 1.0).powi(2)
    } else {
        visible
    };
    let effect = raster_plan(side, &edge, filter_visibility, center);
    // Overlap the two blur kernels so a full-frame pan never exposes the background.
    if !incoming
        && let Some(RasterTransition::Pixel(PixelEffect::DirectionalBlur { radius, .. })) = effect
    {
        let travel = state.transform.z_axis.truncate();
        let overlap = travel.length().min(2.0 * radius as f32);
        state.transform.z_axis -= (travel.normalize_or_zero() * overlap).extend(0.0);
    }
    (state, effect)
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
        grid_direction: Vec2::ZERO,
        grid_midpoint_radius: 0.0,
        grid_shape: Default::default(),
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
        Kind::Flip => {
            if visibility == 0.0 || visibility == 1.0 {
                return None;
            }
            let depth = transition.effect_amount.clamp(0.0, 1.0);
            let corners = panko_media::flip_corners(
                visibility.max(0.0001),
                if side == TransitionSide::Intro {
                    depth
                } else {
                    -depth
                },
            );
            let pin = crate::modifiers::pin_quad(corners, 1.0).expect("convex flip projection");
            return Some(RasterTransition::Pixel(pin));
        }
        Kind::Glitch => {
            let strength = transition.effect_amount.clamp(0.0, 1.0) * (1.0 - visibility);
            return (strength > 0.0).then_some(RasterTransition::Pixel(PixelEffect::Glitch {
                color_split: 1.0,
                blocks: 0.0,
                strength,
                seed: (visibility * 24.0) as u32,
            }));
        }
        Kind::Blur | Kind::Whip => {
            let maximum = if transition.kind == Kind::Whip {
                transition.effect_detail
            } else {
                transition.effect_amount
            };
            let radius = (maximum * (1.0 - visibility)).round().clamp(0.0, 100.0) as u32;
            if radius == 0 {
                return None;
            }
            return Some(RasterTransition::Pixel(if transition.kind == Kind::Whip {
                PixelEffect::DirectionalBlur {
                    radius,
                    angle: transition.effect_angle_degrees.to_radians(),
                }
            } else {
                PixelEffect::TransitionBlur(radius)
            }));
        }
        Kind::ZoomBlur => {
            let strength = transition.effect_detail.clamp(0.0, 1.0) * (1.0 - visibility);
            return (strength > 0.0).then_some(RasterTransition::Pixel(PixelEffect::ZoomBlur(
                shrimply_render_core::ZoomBlurParams {
                    center: transition.iris_center,
                    strength,
                    color_split: 0.0,
                    samples: 16,
                },
            )));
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
        Kind::Grid => {
            mask.grid_shape = transition.grid_shape;
            mask.grid_midpoint_radius = transition.grid_midpoint_radius;
            mask.softness = transition.grid_growth_feather;
            mask.center = transition.iris_center;
            mask.normalized_center = true;
            mask.grain_size = transition.effect_detail.round().clamp(4.0, 1024.0) as u32;
            mask.line_variation = transition.effect_amount.clamp(0.0, 1.0);
            let direction = panko_media::polar_degrees(
                transition.grid_direction_strength,
                transition.effect_angle_degrees.rem_euclid(360.0),
            );
            // Visibility runs backwards on the outro, so reverse the sweep as well.
            mask.grid_direction = match side {
                TransitionSide::Intro => direction,
                TransitionSide::Outro => -direction,
            };
            VisualTransitionMaskKind::Grid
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
