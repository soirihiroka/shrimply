use ika::draw::{self, FillRule, Path, Rect, ResolvedShakyPath};
use ika::gpu::{
    canvas::Canvas,
    scene::{Brush, LayerEffect, Spread},
};
use panko::{Affine2, Color, Vec2};
use shrimply_project_document::project::{TransitionSide, VisualTransitionKind, WriteOrdering};

use crate::generated::{GeneratedTransition, VectorOperation};

pub fn shaky_paths(operations: &[VectorOperation]) -> Vec<ResolvedShakyPath> {
    operations
        .iter()
        .filter_map(|operation| match *operation {
            VectorOperation::ShakyPath {
                amplitude,
                step_size,
                seed,
            } => Some(ResolvedShakyPath {
                amplitude,
                step_size,
                seed,
            }),
            _ => None,
        })
        .collect()
}

pub fn silhouette(canvas: &Canvas, path: &Path, fill: Color, stroke: f32) {
    let draw = |color| {
        canvas.fill(path, color, FillRule::NonZero);
        canvas.stroke(
            path,
            color,
            draw::StrokeOptions::default().with_line_width(stroke),
        );
    };
    if stroke > 0. && fill.a < 1. {
        canvas.save_layer(fill.a);
        draw(Color { a: 1., ..fill });
        canvas.restore();
    } else {
        draw(fill);
    }
}

pub fn facet_clip(bounds: Rect, index: usize, count: usize) -> Path {
    let width = bounds.width() / count.max(1) as f32;
    let slant = bounds.height() * 0.16;
    trapezoid(bounds, bounds.min.x + index as f32 * width, width, slant)
}

pub fn facet_glint(bounds: Rect, progress: f32) -> Option<(Path, f32)> {
    let progress = ((progress - 0.62) / 0.28).clamp(0., 1.);
    (progress > 0. && progress < 1.).then(|| {
        let width = bounds.width() * 0.1;
        let center = panko_media::lerp(bounds.min.x - width, bounds.max.x + width, progress);
        (
            trapezoid(bounds, center - width, width * 2., bounds.height() * 0.18),
            (std::f32::consts::PI * progress).sin() * 0.42,
        )
    })
}

fn trapezoid(bounds: Rect, x: f32, width: f32, slant: f32) -> Path {
    let mut path = Path::builder();
    path.begin([x + slant, bounds.min.y].into());
    path.line_to([x + width + slant, bounds.min.y].into());
    path.line_to([x + width - slant, bounds.max.y].into());
    path.line_to([x - slant, bounds.max.y].into());
    path.close();
    path.build()
}

pub fn coalesce(
    canvas: &Canvas,
    bounds: Rect,
    progress: f32,
    transition: GeneratedTransition,
    draw: impl FnOnce(),
) {
    let extent = bounds.width().max(bounds.height());
    let softness = transition.effect_amount;
    let sigma = (extent * 0.018 * softness.clamp(0.25, 2.5)).clamp(0.5, 28.);
    let size = Vec2::new(bounds.width(), bounds.height());
    let origin = Vec2::from_array(bounds.min.to_array());
    canvas.mask(draw, || {
        canvas.save_layer_with(
            1.,
            LayerEffect::AlphaThreshold {
                lower: 82. / 255.,
                upper: 144. / 255.,
            },
        );
        canvas.blur(sigma, || {
            for index in 0..(transition.effect_detail.round() as usize).clamp(2, 5) {
                let (center, radius) = panko_media::coalesce_pool(progress, index);
                if radius > 0. {
                    let center = origin + center * size;
                    let radii = size * radius;
                    canvas.fill(
                        &draw::ellipse(center, radii),
                        Color::WHITE,
                        FillRule::NonZero,
                    );
                }
            }
        });
        canvas.restore();
    });
}

pub fn refraction(
    canvas: &Canvas,
    extent: f32,
    progress: f32,
    transition: GeneratedTransition,
    draw: impl FnOnce(),
) {
    let scale = canvas.pixel_scale();
    let strength = transition.effect_amount.clamp(0., 3.);
    let frequency = 0.015 / transition.effect_detail.clamp(0.25, 3.);
    let amplitude = extent * 0.035 * strength * (1. - progress.clamp(0., 1.)).powi(2);
    canvas.save_layer_with(
        panko_media::vector_reveal_opacity(progress),
        LayerEffect::Displace {
            amplitude: scale * amplitude,
            frequency: Vec2::new(frequency, frequency * 1.2) / scale.max(Vec2::splat(f32::EPSILON)),
        },
    );
    draw();
    canvas.restore();
}

pub fn resolve(
    canvas: &Canvas,
    extent: f32,
    progress: f32,
    transition: GeneratedTransition,
    draw: impl FnOnce(),
) {
    let remaining = 1. - progress.clamp(0., 1.);
    let radius =
        (extent * 0.035 * transition.effect_amount.clamp(0., 3.) * remaining).clamp(0.01, 42.);
    let sigma =
        (extent * 0.006 * transition.effect_detail.clamp(0., 2.) * remaining).clamp(0., 12.);
    let scale = canvas.pixel_scale();
    canvas.save_layer(panko_media::vector_reveal_opacity(progress));
    canvas.blur(sigma, || {
        let spread = (scale * radius).min(Vec2::splat(64.));
        canvas.morphology([Vec2::X * spread.x, Vec2::Y * spread.y], false, draw);
    });
    canvas.restore();
}

pub fn living_fill(bounds: Rect, progress: f32, transition: GeneratedTransition) -> Brush {
    let size = Vec2::new(bounds.width(), bounds.height());
    let band = size.max_element() * transition.effect_amount.clamp(0.03, 0.6);
    let direction = panko_media::polar_degrees(1., transition.effect_angle_degrees);
    let span = direction.abs().dot(size) * 0.5 + band;
    let center = Vec2::from_array(bounds.center().to_array())
        + direction * panko_media::lerp(-span, span, progress.clamp(0., 1.));
    let offset = direction * band;
    Brush::linear(
        vec![
            [1., 1., 1., 1., 0.],
            [
                1.,
                1.,
                1.,
                0.78,
                1. - transition.effect_detail.clamp(0.05, 1.) * 0.7,
            ],
            [1., 1., 1., 0., 1.],
        ],
        Brush::linear_axis(center - offset, center + offset, Affine2::IDENTITY),
        Spread::Pad,
    )
}

pub fn diffuse<'a>(
    path: &'a Path,
    extent: f32,
    progress: f32,
    transition: GeneratedTransition,
    work: &mut usize,
) -> Result<std::borrow::Cow<'a, Path>, String> {
    let reverse = (transition.kind == VisualTransitionKind::ReverseDiffusion)
        != (transition.side == TransitionSide::Outro);
    let roughness = if reverse { 1. - progress } else { progress }.clamp(0., 1.);
    draw::shake(
        path,
        &[ResolvedShakyPath {
            amplitude: extent * 0.032 * transition.effect_amount.clamp(0., 3.) * roughness,
            step_size: (extent * 0.035 / transition.effect_detail.clamp(0.25, 3.)).max(1.),
            seed: transition.effect_seed,
        }],
        work,
    )
}

pub struct EffectPath<'a> {
    pub path: &'a Path,
    pub bounds: Rect,
    pub transition: GeneratedTransition,
    pub progress: f32,
    pub trace_width: f32,
    pub draw_finished_facet: bool,
}

impl EffectPath<'_> {
    pub fn draw(
        &self,
        canvas: &Canvas,
        paint: impl Fn(&Path, f32),
        work: &mut usize,
    ) -> Result<bool, String> {
        use VisualTransitionKind::*;
        let Self {
            path,
            bounds,
            transition,
            progress,
            trace_width,
            draw_finished_facet,
        } = *self;
        let extent = bounds.width().max(bounds.height());
        let draw = |opacity| paint(path, opacity);
        match transition.kind {
            FacetAssembly => {
                const COUNT: usize = 7;
                let center = Vec2::from_array(bounds.center().to_array());
                for index in 0..COUNT {
                    let (offset, angle, scale, opacity) =
                        panko_media::facet_transform(progress, index, COUNT, extent);
                    let clip = facet_clip(bounds, index, COUNT);
                    canvas.save();
                    canvas.translate(center + offset);
                    canvas.transform(Affine2::from_scale_angle_translation(
                        Vec2::splat(scale),
                        angle.to_radians(),
                        Vec2::ZERO,
                    ));
                    canvas.translate(-center);
                    canvas.mask(
                        || draw(opacity),
                        || canvas.fill(&clip, Color::WHITE, FillRule::NonZero),
                    );
                    canvas.restore();
                }
                if draw_finished_facet {
                    draw(((progress - 0.82) / 0.18).clamp(0., 1.));
                }
                if let Some((glint, opacity)) = facet_glint(bounds, progress) {
                    canvas.mask(
                        || {
                            canvas.fill(
                                path,
                                Color::<f32>::WHITE.with_alpha(opacity),
                                FillRule::NonZero,
                            )
                        },
                        || canvas.fill(&glint, Color::WHITE, FillRule::NonZero),
                    );
                }
            }
            Coalesce => coalesce(canvas, bounds, progress, transition, || draw(1.)),
            ContourCurrent => {
                draw(panko_media::vector_reveal_opacity(progress));
                let trail = transition.effect_detail.clamp(0.04, 0.7);
                let tolerance = 0.2 / canvas.pixel_scale().max_element().max(1.);
                let partial = draw::trim(path, (progress - trail).max(0.)..progress, tolerance)?;
                let opacity = panko_media::transition_accent(progress) * 0.72;
                let width = (trace_width * 1.6 * transition.effect_amount).max(1.);
                canvas.stroke(
                    &partial,
                    Color::<f32>::WHITE.with_alpha(opacity),
                    draw::StrokeOptions::default().with_line_width(width),
                );
            }
            SoftRefraction => refraction(canvas, extent, progress, transition, || draw(1.)),
            MorphologicalResolve => resolve(canvas, extent, progress, transition, || draw(1.)),
            LivingFill => canvas.mask(
                || draw(1.),
                || {
                    canvas.fill_brush(
                        path,
                        living_fill(bounds, progress, transition),
                        FillRule::NonZero,
                        None,
                    )
                },
            ),
            Diffusion | ReverseDiffusion => {
                let diffused = diffuse(path, extent * 3., progress, transition, work)?;
                let opacity = if transition.effect_fade {
                    panko_media::vector_reveal_opacity(progress)
                } else {
                    1.
                };
                paint(&diffused, opacity);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}

pub fn morph_path(from: &Path, to: &Path, progress: f32) -> Result<Path, String> {
    let progress = progress.clamp(0., 1.);
    if progress <= f32::EPSILON {
        return Ok(from.clone());
    }
    if progress >= 1. - f32::EPSILON {
        return Ok(to.clone());
    }
    let from_center = Vec2::from_array(draw::bounds(from).center().to_array());
    let to_center = Vec2::from_array(draw::bounds(to).center().to_array());
    let from = draw::contours(from);
    let to = draw::contours(to);
    let mut result = Path::builder();
    let size = |path: &Path| path.iter().count();
    for index in 0..from.len().max(to.len()) {
        let a = from.get(index);
        let b = to.get(index);
        let count = a.map_or(0, size).max(b.map_or(0, size)).max(4);
        let points = |path: Option<&Path>, center| match path {
            Some(path) => draw::sample_closed(path, count, 0.2),
            None => Ok(vec![center; count]),
        };
        let source = points(a, from_center)?;
        let mut target = points(b, to_center)?;
        let shift = panko_media::closest_cyclic_shift(&source, &target);
        target.rotate_left(shift);
        let mut curve = source
            .into_iter()
            .zip(target)
            .map(|(a, b)| a.lerp(b, progress).to_array().into());
        result.begin(curve.next().expect("morph contour has keypoints"));
        for point in curve {
            result.line_to(point);
        }
        result.close();
    }
    Ok(result.build())
}

pub fn submobject_progress(transition: GeneratedTransition, index: usize, count: usize) -> f32 {
    let lag_ratio = match transition.ordering {
        WriteOrdering::Simultaneous => 0.0,
        WriteOrdering::Sequential => match transition.kind {
            VisualTransitionKind::Write => (4.0 / count.max(1) as f32).min(0.2),
            VisualTransitionKind::Create => 1.0,
            VisualTransitionKind::FacetAssembly => (2.0 / count.max(1) as f32).min(0.12),
            VisualTransitionKind::Coalesce => (1.5 / count.max(1) as f32).min(0.08),
            VisualTransitionKind::ContourCurrent
            | VisualTransitionKind::SoftRefraction
            | VisualTransitionKind::MorphologicalResolve
            | VisualTransitionKind::LivingFill => (1.0 / count.max(1) as f32).min(0.06),
            VisualTransitionKind::Diffusion | VisualTransitionKind::ReverseDiffusion => {
                (1.0 / count.max(1) as f32).min(0.06)
            }
            _ => 0.0,
        },
    };
    let index = if transition.side == TransitionSide::Outro
        && transition.kind == VisualTransitionKind::Write
    {
        count.saturating_sub(index + 1)
    } else {
        index
    };
    let progress =
        panko_media::lagged_transition_progress(transition.progress, index, count, lag_ratio);
    transition
        .interpolation
        .value(f64::from(match transition.side {
            TransitionSide::Intro => progress,
            TransitionSide::Outro => 1.0 - progress,
        })) as f32
}
