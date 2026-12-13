use ika::draw::{self, Corners, FillRule, Path, Rect, ResolvedShakyPath, StrokeOptions};
use ika::gpu::canvas::Canvas;
use ika::svg::{Svg, VectorPath};
use panko::Color;
use shrimply_project_document::project::{CanvasSize, TransitionSide, VisualTransitionKind};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

use crate::generated::{self, GeneratedTransition, VectorOperation};
use crate::vector_effects::{self as effects, EffectPath};
use crate::vector_morph::{MorphObject, MorphPaintLayer, MorphScene};

pub struct PreparedSvg {
    source: Arc<Svg>,
    revision: u64,
}

impl PreparedSvg {
    pub fn new(source: String) -> Result<Self, String> {
        static NEXT_REVISION: AtomicU64 = AtomicU64::new(0);
        let media = ika::media::prepare(source.as_bytes())?;
        let source = media.svg().ok_or("source is not SVG artwork")?.clone();
        Ok(Self {
            source,
            revision: NEXT_REVISION.fetch_add(1, Ordering::Relaxed),
        })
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
        let shaky = effects::shaky_paths(operations);
        generated::draw_ika_operations(&canvas, operations, &mut || {
            self.draw(&canvas, root, transition, &shaky)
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
            .map(|g| {
                let rule = if g.fill_rule == FillRule::EvenOdd {
                    panko_geometry::MorphFillType::EvenOdd
                } else {
                    panko_geometry::MorphFillType::Winding
                };
                let mut appearance = Vec::new();
                if let Some(color) = g.fill {
                    appearance.push(MorphPaintLayer::fill(color));
                }
                if let Some((color, width)) = g.stroke {
                    appearance.push(MorphPaintLayer::stroke(color, width));
                }
                MorphObject {
                    path: panko_geometry::morph_path(&g.path, rule),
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
        let transition = transition.filter(|t| {
            !(matches!(t.side, TransitionSide::Intro) && t.progress >= 1.
                || matches!(t.side, TransitionSide::Outro) && t.progress <= 0.)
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
                for g in &paths {
                    svg_silhouette(canvas, g, &g.path, 1.);
                }
            });
        };
        let trace_width = (root.height() * (2. / 1080.)).max(1.);
        let paint_mask = matches!(
            transition.kind,
            VisualTransitionKind::FacetAssembly
                | VisualTransitionKind::SoftRefraction
                | VisualTransitionKind::MorphologicalResolve
        );
        if paint_mask {
            let err = std::cell::Cell::new(None);
            for (index, g) in paths.iter().enumerate() {
                let effect = EffectPath {
                    path: &g.path,
                    bounds: draw::bounds(&g.path),
                    transition,
                    progress: effects::submobject_progress(transition, index, paths.len()),
                    trace_width,
                    draw_finished_facet: false,
                };
                effect.draw(
                    canvas,
                    |path, alpha| {
                        if let Err(e) =
                            canvas.mask(paint, || svg_silhouette(canvas, g, path, alpha))
                        {
                            err.set(Some(e));
                        }
                    },
                    &mut work,
                )?;
            }
            return err.into_inner().map_or(Ok(()), Err);
        }
        let mut result = Ok(());
        canvas.mask(paint, || {
            for (index, g) in paths.iter().enumerate() {
                let effect = EffectPath {
                    path: &g.path,
                    bounds: draw::bounds(&g.path),
                    transition,
                    progress: effects::submobject_progress(transition, index, paths.len()),
                    trace_width,
                    draw_finished_facet: false,
                };
                if let Err(e) = draw_transition_mask(canvas, g, effect, root, &mut work) {
                    result = Err(e);
                    break;
                }
            }
        })?;
        result
    }
}

fn bounds(size: CanvasSize) -> Rect {
    let [w, h] = generated::size(size);
    draw::rect([0., 0., w as f32, h as f32])
}

fn svg_silhouette(canvas: &Canvas, choice: &VectorPath, path: &Path, opacity: f32) {
    effects::silhouette(
        canvas,
        path,
        Color::<f32>::WHITE.with_alpha(opacity),
        choice.fill.is_some().then_some(choice.fill_rule),
        choice.stroke.map_or(0., |(_, w)| w),
    );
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
    let tol = 0.2 / canvas.pixel_scale().max_element().max(1.);
    let opts = |w| StrokeOptions::default().with_line_width(w);
    match transition.kind {
        Write if progress < 0.5 => {
            let extent = progress * 2.;
            let range = if transition.side == TransitionSide::Outro {
                (1. - extent)..1.
            } else {
                0. ..extent
            };
            canvas.stroke(
                &draw::trim(path, range, tol)?,
                Color::WHITE,
                opts(trace_width),
            );
        }
        Write => {
            canvas.stroke(path, Color::WHITE, opts(trace_width));
            svg_silhouette(canvas, geometry, path, (progress * 2. - 1.).clamp(0., 1.));
        }
        Create => {
            let partial = draw::trim(path, 0. ..progress, tol)?;
            if geometry.fill.is_some() {
                canvas.fill(&partial, Color::WHITE, geometry.fill_rule);
            }
            let width = geometry
                .stroke
                .map_or(trace_width, |(_, w)| w.max(trace_width));
            canvas.stroke(&partial, Color::WHITE, opts(width));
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
                canvas.stroke_brush(path, brush(), opts(width));
            }
        }
        _ => {
            effect.draw(canvas, |p, a| svg_silhouette(canvas, geometry, p, a), work)?;
        }
    }
    Ok(())
}
