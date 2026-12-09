use ika::draw::{self, Corners, FillRule, Path, Rect, ResolvedShakyPath, StrokeOptions};
use ika::gpu::canvas::Canvas;
use ika::svg::{Svg, VectorPath};
use panko::Color;
use shrimply_project_document::project::{CanvasSize, TransitionSide, VisualTransitionKind};
use std::{cell::OnceCell, sync::Arc};

use crate::generated::{self, GeneratedTransition, VectorOperation};
use crate::vector_effects::{self as effects, EffectPath};
use crate::vector_morph::{MorphObject, MorphPaintLayer, MorphScene};

pub struct PreparedSvg {
    source: Arc<Svg>,
    revision: u64,
}

impl PreparedSvg {
    pub fn new(source: String) -> Result<Self, String> {
        let media = ika::media::prepare(source.as_bytes())?;
        let source = media.svg().ok_or("source is not SVG artwork")?.clone();
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_REVISION: AtomicU64 = AtomicU64::new(0);
        let revision = NEXT_REVISION.fetch_add(1, Ordering::Relaxed);
        Ok(Self { source, revision })
    }

    pub fn cache_key(&self, root_size: CanvasSize) -> generated::CanvasContentKey {
        generated::CanvasContentKey::Svg(self.revision, generated::size(root_size))
    }

    pub fn record(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        root_size: CanvasSize,
        transition: Option<GeneratedTransition>,
        operations: &[VectorOperation],
    ) -> Result<Canvas, String> {
        let canvas = generated::ika_canvas(render_size, canvas_size);
        let root = bounds(root_size);
        let effects = effects::shaky_paths(operations);
        generated::draw_ika_operations(&canvas, operations, &mut || {
            self.draw(&canvas, root, transition, &effects)
        })?;
        Ok(canvas)
    }

    pub fn morph_scene(
        &self,
        root_size: CanvasSize,
        canvas_size: CanvasSize,
        evaluation: &shrimply_project_evaluation::VisualEvaluation,
    ) -> Option<MorphScene> {
        let paths = self.source.vector_paths(bounds(root_size)).ok()?;
        let objects = paths
            .into_iter()
            .map(|geometry| {
                let rule = if geometry.fill_rule == FillRule::EvenOdd {
                    panko_geometry::MorphFillType::EvenOdd
                } else {
                    panko_geometry::MorphFillType::Winding
                };
                let mut appearance = Vec::new();
                if let Some(color) = geometry.fill {
                    appearance.push(MorphPaintLayer::fill(color));
                }
                if let Some((color, width)) = geometry.stroke {
                    appearance.push(MorphPaintLayer::stroke(color, width));
                }
                MorphObject {
                    path: panko_geometry::morph_path(&geometry.path, rule),
                    appearance,
                }
            })
            .collect();
        Some(MorphScene {
            objects,
            evaluation: evaluation.clone(),
            canvas_size,
        })
    }

    fn draw(
        &self,
        canvas: &Canvas,
        root: Rect,
        transition: Option<GeneratedTransition>,
        shaky: &[ResolvedShakyPath],
    ) -> Result<(), String> {
        let transition = transition.filter(|transition| {
            !(matches!(transition.side, TransitionSide::Intro) && transition.progress >= 1.
                || matches!(transition.side, TransitionSide::Outro) && transition.progress <= 0.)
        });
        let paint = || self.source.draw(canvas, root, 1.);
        if transition.is_none() && shaky.is_empty() {
            return paint();
        }
        let mut paths = self.source.vector_paths(root)?;
        if paths.is_empty() {
            return paint();
        }
        let mut work = 1_048_576;
        if !shaky.is_empty() {
            for path in &mut paths {
                path.path = draw::shake(&path.path, shaky, &mut work)?.into_owned();
            }
        }
        let Some(transition) = transition else {
            return canvas.mask(paint, || {
                for geometry in &paths {
                    silhouette(canvas, geometry, &geometry.path, 1.);
                }
            });
        };
        let error = OnceCell::new();
        let trace_width = (root.height() * (2. / 1080.)).max(1.);
        let paint_mask = matches!(
            transition.kind,
            VisualTransitionKind::FacetAssembly
                | VisualTransitionKind::SoftRefraction
                | VisualTransitionKind::MorphologicalResolve
        );
        let mut draw_transition = || -> Result<(), String> {
            for (index, geometry) in paths.iter().enumerate() {
                let progress = effects::submobject_progress(transition, index, paths.len());
                let effect = EffectPath {
                    path: &geometry.path,
                    bounds: draw::bounds(&geometry.path),
                    transition,
                    progress,
                    trace_width,
                    draw_finished_facet: false,
                };
                if paint_mask {
                    effect.draw(
                        canvas,
                        |path, alpha| {
                            if let Err(failure) =
                                canvas.mask(paint, || silhouette(canvas, geometry, path, alpha))
                            {
                                let _ = error.set(failure);
                            }
                        },
                        &mut work,
                    )?;
                } else {
                    draw_transition_mask(canvas, geometry, effect, root, &mut work)?;
                }
            }
            Ok(())
        };
        if paint_mask {
            draw_transition()?;
        } else {
            let result = OnceCell::new();
            canvas.mask(paint, || {
                let _ = result.set(draw_transition());
            })?;
            result.into_inner().unwrap_or(Ok(()))?;
        }
        error.into_inner().map_or(Ok(()), Err)
    }
}

fn bounds(size: CanvasSize) -> Rect {
    draw::rect([0., 0., size.width.max(1) as f32, size.height.max(1) as f32])
}

fn silhouette(canvas: &Canvas, choice: &VectorPath, path: &Path, opacity: f32) {
    let (fill, stroke) = (
        choice.fill.is_some(),
        choice.stroke.map_or(0., |(_, width)| width),
    );
    let color = Color::<f32>::WHITE.with_alpha(opacity);
    if fill && stroke > 0. && opacity < 1. {
        canvas.save_layer(opacity);
        canvas.fill(path, Color::WHITE, choice.fill_rule);
        canvas.stroke(
            path,
            Color::WHITE,
            StrokeOptions::default().with_line_width(stroke),
        );
        canvas.restore();
    } else {
        if fill {
            canvas.fill(path, color, choice.fill_rule);
        }
        canvas.stroke(
            path,
            color,
            StrokeOptions::default().with_line_width(stroke),
        );
    }
}

fn draw_transition_mask(
    canvas: &Canvas,
    geometry: &VectorPath,
    effect: EffectPath<'_>,
    root: Rect,
    work: &mut usize,
) -> Result<(), String> {
    use VisualTransitionKind::*;
    let EffectPath {
        path,
        bounds,
        transition,
        progress,
        trace_width,
        ..
    } = effect;
    let tolerance = 0.2 / canvas.pixel_scale().max_element().max(1.);
    let options = |width| StrokeOptions::default().with_line_width(width);
    match transition.kind {
        Write if progress < 0.5 => {
            let extent = progress * 2.;
            let range = if transition.side == TransitionSide::Outro {
                (1. - extent)..1.
            } else {
                0. ..extent
            };
            let partial = draw::trim(path, range, tolerance)?;
            canvas.stroke(&partial, Color::WHITE, options(trace_width));
        }
        Write => {
            canvas.stroke(path, Color::WHITE, options(trace_width));
            silhouette(canvas, geometry, path, (progress * 2. - 1.).clamp(0., 1.));
        }
        Create => {
            let partial = draw::trim(path, 0. ..progress, tolerance)?;
            if geometry.fill.is_some() {
                canvas.fill(&partial, Color::WHITE, geometry.fill_rule);
            }
            let width = geometry
                .stroke
                .map_or(trace_width, |(_, width)| width.max(trace_width));
            canvas.stroke(&partial, Color::WHITE, options(width));
        }
        Coalesce => effects::coalesce(canvas, bounds, progress, transition, || {
            canvas.rect(root, Corners::Round(0.), Color::WHITE);
        }),
        LivingFill => {
            let brush = || effects::living_fill(bounds, progress, transition);
            if geometry.fill.is_some() {
                canvas.fill_brush(path, brush(), geometry.fill_rule, None);
            }
            if let Some((_, width)) = geometry.stroke {
                canvas.stroke_brush(path, brush(), options(width));
            }
        }
        _ => {
            effect.draw(
                canvas,
                |path, alpha| silhouette(canvas, geometry, path, alpha),
                work,
            )?;
        }
    }
    Ok(())
}
