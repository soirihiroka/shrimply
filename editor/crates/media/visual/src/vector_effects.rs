use ika::draw::{self, FillRule, Path, Rect, ResolvedShakyPath, StrokeOptions};
use ika::gpu::{
    canvas::Canvas,
    scene::{Brush, LayerEffect, Spread},
};
use panko::{Affine2, Color, Vec2};
use shrimply_project_document::project::{TransitionSide, VisualTransitionKind, WriteOrdering};

use crate::generated::{GeneratedTransition, VectorOperation};

pub(crate) const SHAKY_WORK_BUDGET: usize = 1_048_576;

fn pt(p: ika::draw::Point) -> Vec2 {
    Vec2::from_array(p.to_array())
}

pub(crate) fn stroke_opts(width: f32) -> StrokeOptions {
    StrokeOptions::default().with_line_width(width)
}

pub(crate) fn trim_tolerance(canvas: &Canvas) -> f32 {
    0.2 / canvas.pixel_scale().max_element().max(1.)
}

pub(crate) fn trace_width(height: f32) -> f32 {
    height.max(1.) * (2. / 1080.)
}

pub(crate) fn write_range(side: TransitionSide, progress: f32) -> std::ops::Range<f32> {
    let visible = progress * 2.;
    if side == TransitionSide::Outro {
        (1. - visible)..1.
    } else {
        0. ..visible
    }
}

pub fn shaky_paths(operations: &[VectorOperation]) -> Vec<ResolvedShakyPath> {
    operations
        .iter()
        .filter_map(|op| match *op {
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

pub fn silhouette(
    canvas: &Canvas,
    path: &Path,
    color: Color,
    fill_rule: Option<FillRule>,
    stroke_width: f32,
) {
    let draw = |c: Color| {
        if let Some(rule) = fill_rule {
            canvas.fill(path, c, rule);
        }
        if stroke_width > 0. {
            canvas.stroke(path, c, stroke_opts(stroke_width));
        }
    };
    if fill_rule.is_some() && stroke_width > 0. && color.a < 1. {
        canvas.save_layer(color.a);
        draw(Color { a: 1., ..color });
        canvas.restore();
    } else {
        draw(color);
    }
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
    let sigma = (extent * 0.018 * transition.effect_amount.clamp(0.25, 2.5)).clamp(0.5, 28.);
    let size = Vec2::new(bounds.width(), bounds.height());
    let origin = pt(bounds.min);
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
                    canvas.fill(
                        &draw::ellipse(origin + center * size, size * radius),
                        Color::WHITE,
                        FillRule::NonZero,
                    );
                }
            }
        });
        canvas.restore();
    });
}

pub fn living_fill(bounds: Rect, progress: f32, transition: GeneratedTransition) -> Brush {
    let size = Vec2::new(bounds.width(), bounds.height());
    let band = size.max_element() * transition.effect_amount.clamp(0.03, 0.6);
    let direction = panko_media::polar_degrees(1., transition.effect_angle_degrees);
    let span = direction.abs().dot(size) * 0.5 + band;
    let center =
        pt(bounds.center()) + direction * panko_media::lerp(-span, span, progress.clamp(0., 1.));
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
                let center = pt(bounds.center());
                let slice_w = bounds.width() / COUNT as f32;
                let slant = bounds.height() * 0.16;
                for index in 0..COUNT {
                    let (offset, angle, scale, opacity) =
                        panko_media::facet_transform(progress, index, COUNT, extent);
                    let clip = trapezoid(
                        bounds,
                        bounds.min.x + index as f32 * slice_w,
                        slice_w,
                        slant,
                    );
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
                let gp = ((progress - 0.62) / 0.28).clamp(0., 1.);
                if gp > 0. && gp < 1. {
                    let w = bounds.width() * 0.1;
                    let cx = panko_media::lerp(bounds.min.x - w, bounds.max.x + w, gp);
                    let glint = trapezoid(bounds, cx - w, w * 2., bounds.height() * 0.18);
                    let alpha = (std::f32::consts::PI * gp).sin() * 0.42;
                    canvas.mask(
                        || {
                            canvas.fill(
                                path,
                                Color::<f32>::WHITE.with_alpha(alpha),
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
                let partial = draw::trim(
                    path,
                    (progress - trail).max(0.)..progress,
                    trim_tolerance(canvas),
                )?;
                let alpha = panko_media::transition_accent(progress) * 0.72;
                let width = (trace_width * 1.6 * transition.effect_amount).max(1.);
                canvas.stroke(
                    &partial,
                    Color::<f32>::WHITE.with_alpha(alpha),
                    stroke_opts(width),
                );
            }
            SoftRefraction => {
                let scale = canvas.pixel_scale();
                let amp = extent
                    * 0.035
                    * transition.effect_amount.clamp(0., 3.)
                    * (1. - progress.clamp(0., 1.)).powi(2);
                let freq = 0.015 / transition.effect_detail.clamp(0.25, 3.);
                canvas.save_layer_with(
                    panko_media::vector_reveal_opacity(progress),
                    LayerEffect::Displace {
                        amplitude: scale * amp,
                        frequency: Vec2::new(freq, freq * 1.2)
                            / scale.max(Vec2::splat(f32::EPSILON)),
                    },
                );
                draw(1.);
                canvas.restore();
            }
            MorphologicalResolve => {
                let rem = 1. - progress.clamp(0., 1.);
                let radius = (extent * 0.035 * transition.effect_amount.clamp(0., 3.) * rem)
                    .clamp(0.01, 42.);
                let sigma =
                    (extent * 0.006 * transition.effect_detail.clamp(0., 2.) * rem).clamp(0., 12.);
                let spread = (canvas.pixel_scale() * radius).min(Vec2::splat(64.));
                canvas.save_layer(panko_media::vector_reveal_opacity(progress));
                canvas.blur(sigma, || {
                    canvas.morphology([Vec2::X * spread.x, Vec2::Y * spread.y], false, || draw(1.));
                });
                canvas.restore();
            }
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
                let reverse = (transition.kind == ReverseDiffusion)
                    != (transition.side == TransitionSide::Outro);
                let roughness = if reverse { 1. - progress } else { progress }.clamp(0., 1.);
                let diffused = draw::shake(
                    path,
                    &[ResolvedShakyPath {
                        amplitude: extent
                            * 3.
                            * 0.032
                            * transition.effect_amount.clamp(0., 3.)
                            * roughness,
                        step_size: (extent * 3. * 0.035 / transition.effect_detail.clamp(0.25, 3.))
                            .max(1.),
                        seed: transition.effect_seed,
                    }],
                    work,
                )?;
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
    let from_center = pt(draw::bounds(from).center());
    let to_center = pt(draw::bounds(to).center());
    let (from, to) = (draw::contours(from), draw::contours(to));
    let mut result = Path::builder();
    for index in 0..from.len().max(to.len()) {
        let (a, b) = (from.get(index), to.get(index));
        let count = a
            .map_or(0, |p| p.iter().count())
            .max(b.map_or(0, |p| p.iter().count()))
            .max(4);
        let sample = |path: Option<&Path>, center| match path {
            Some(p) => draw::sample_closed(p, count, 0.2),
            None => Ok(vec![center; count]),
        };
        let source = sample(a, from_center)?;
        let mut target = sample(b, to_center)?;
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
    use VisualTransitionKind::*;
    let n = count.max(1) as f32;
    let lag_ratio = match transition.ordering {
        WriteOrdering::Simultaneous => 0.0,
        WriteOrdering::Sequential => match transition.kind {
            Create => 1.0,
            Write => (4.0 / n).min(0.2),
            FacetAssembly => (2.0 / n).min(0.12),
            Coalesce => (1.5 / n).min(0.08),
            ContourCurrent | SoftRefraction | MorphologicalResolve | LivingFill | Diffusion
            | ReverseDiffusion => (1.0 / n).min(0.06),
            _ => 0.0,
        },
    };
    let index = if transition.side == TransitionSide::Outro && transition.kind == Write {
        count.saturating_sub(index + 1)
    } else {
        index
    };
    let progress =
        panko_media::lagged_transition_progress(transition.progress, index, count, lag_ratio);
    let directed = match transition.side {
        TransitionSide::Intro => progress,
        TransitionSide::Outro => 1.0 - progress,
    };
    transition.interpolation.value(f64::from(directed)) as f32
}
