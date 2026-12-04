use crate::generated::GeneratedTransition;
use shrimply_project_document::project::CanvasSize;
use skia_safe::{Canvas, svg::Dom};

pub struct PreparedSvg {
    shared: std::sync::Arc<shrimply_drawing::media::Prepared>,
}

impl PreparedSvg {
    pub fn new(source: String) -> Result<Self, String> {
        let shared = shrimply_drawing::media::prepare(source.as_bytes())?;
        if shared.kind() != shrimply_drawing::media::Kind::Svg {
            return Err("SVG source decoded as a bitmap".into());
        }
        Ok(Self { shared })
    }
    fn with_dom<T>(&self, operation: impl FnOnce(&Dom) -> T) -> T {
        // Private callers return only independent morph data or scalar values;
        // no DOM/node handles escape the cached native operation.
        unsafe { self.shared.with_svg_dom(operation) }.expect("prepared SVG native DOM")
    }
}

impl PreparedSvg {
    pub fn draw(
        &self,
        canvas: &Canvas,
        root_size: CanvasSize,
        transition: Option<GeneratedTransition>,
        path_effect: Option<&skia_safe::PathEffect>,
    ) {
        self.with_dom(|dom| {
            let mut root = dom.root();
            root.set_width(skia_safe::svg::Length::new(
                root_size.width as f32,
                skia_safe::svg::LengthUnit::PX,
            ));
            root.set_height(skia_safe::svg::Length::new(
                root_size.height as f32,
                skia_safe::svg::LengthUnit::PX,
            ));

            let Some(transition) = transition else {
                if let Some(path_effect) = path_effect
                    && crate::svg_transition::draw_shaky(
                        dom,
                        &root,
                        canvas,
                        path_effect,
                        root_size.width as f32,
                        root_size.height as f32,
                    )
                {
                    return;
                }
                dom.render(canvas);
                return;
            };
            if path_effect.is_none()
                && ((transition.side == shrimply_project_document::project::TransitionSide::Intro
                    && transition.progress >= 1.0)
                    || (transition.side
                        == shrimply_project_document::project::TransitionSide::Outro
                        && transition.progress <= 0.0))
            {
                dom.render(canvas);
                return;
            }
            if !crate::svg_transition::draw(
                dom,
                &root,
                canvas,
                transition,
                root_size.width as f32,
                root_size.height as f32,
                path_effect,
            ) {
                dom.render(canvas);
            }
        });
    }
}

impl PreparedSvg {
    pub fn morph_scene(
        &self,
        root_size: CanvasSize,
        canvas_size: CanvasSize,
        evaluation: &shrimply_project_evaluation::VisualEvaluation,
    ) -> Option<crate::vector_morph::MorphScene> {
        self.with_dom(|dom| {
            let mut root = dom.root();
            root.set_width(skia_safe::svg::Length::new(
                root_size.width as f32,
                skia_safe::svg::LengthUnit::PX,
            ));
            root.set_height(skia_safe::svg::Length::new(
                root_size.height as f32,
                skia_safe::svg::LengthUnit::PX,
            ));
            let objects = crate::svg_transition::svg_paths(
                &root,
                root_size.width as f32,
                root_size.height as f32,
            )
            .into_iter()
            .map(|path| {
                use crate::vector_morph::MorphPaintLayer;
                let color = |color: skia_safe::Color, opacity| {
                    panko::Color::<f32>::from_rgba8(color.r(), color.g(), color.b(), color.a())
                        .alpha_multiply(opacity)
                };
                let mut appearance = Vec::new();
                if path.fill {
                    appearance.push(MorphPaintLayer::fill(color(
                        path.fill_color,
                        path.fill_opacity,
                    )));
                }
                if path.stroke_width > 0.0 {
                    appearance.push(MorphPaintLayer::stroke(
                        color(path.stroke_color, path.stroke_opacity),
                        path.stroke_width,
                    ));
                }
                crate::vector_morph::MorphObject {
                    path: crate::vector_morph::skia_path_to_morph(&path.path),
                    appearance,
                }
            })
            .collect();
            Some(crate::vector_morph::MorphScene {
                objects,
                evaluation: evaluation.clone(),
                canvas_size,
            })
        })
    }
}
