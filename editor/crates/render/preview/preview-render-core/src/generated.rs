use super::*;
use panko_geometry::ComposedTransform2D;
use shrimply_project_document::project::{CanvasSize, ItemAddress, Project, Time, VideoItem};
use shrimply_visual_core::generated::{
    CanvasContentKey, GeneratedFrame, GeneratedVisual, VectorOperation,
};

pub(super) struct Feedback(pub MediaScreen);

impl GeneratedVisual for Feedback {
    fn draw_on(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        operations: &[VectorOperation],
    ) -> Result<(), String> {
        assert!(
            operations.is_empty(),
            "feedback is placed by the raster layer"
        );
        self.0.paint(canvas, canvas.size());
        Ok(())
    }
}

pub(super) struct PreparedVector {
    pub frame: GeneratedFrame,
    pub sampling: Option<shrimply_render_core::VideoSampleMethod>,
    pub is_vector: bool,
    pub effects: Vec<shrimply_visual_core::raster_modifiers::Modifier>,
    morph_scene: Option<shrimply_visual_core::vector_morph::MorphScene>,
}

pub(super) struct VectorRequest<'a> {
    pub project: &'a Project,
    pub address: &'a ItemAddress,
    pub item: &'a VideoItem,
    pub position: Time,
    pub scope_positions: &'a [Time],
    pub require_complete_assets: bool,
    pub evaluation: VisualEvaluation,
    pub native: CanvasSize,
    pub transform: ComposedTransform2D,
    pub transition: Option<shrimply_visual_core::generated::GeneratedTransition>,
    pub puppet: Option<shrimply_visual_core::inochi::Frame>,
    pub svg: Option<media::SvgFrame>,
    pub asciinema: Option<std::sync::Arc<ika::asciinema::Recording>>,
    pub source_time: Time,
    pub morph_endpoint: bool,
}

impl PreparedVector {
    pub fn morph_scene(
        &self,
        native: CanvasSize,
    ) -> Option<shrimply_visual_core::vector_morph::MorphScene> {
        (self.is_vector && self.frame.render_size == native)
            .then(|| self.morph_scene.clone())
            .flatten()
            .and_then(|scene| {
                shrimply_visual_core::vector_morph::apply_vector_operations(
                    scene,
                    &self.frame.operations,
                )
            })
    }
}

struct SvgSource {
    svg: std::sync::Arc<shrimply_visual_core::svg::PreparedSvg>,
    root_size: CanvasSize,
    transition: Option<shrimply_visual_core::generated::GeneratedTransition>,
}

impl GeneratedVisual for SvgSource {
    fn cache_key(&self) -> Option<CanvasContentKey> {
        self.transition
            .is_none()
            .then(|| self.svg.cache_key(self.root_size))
    }

    fn draw_on(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        operations: &[VectorOperation],
    ) -> Result<(), String> {
        self.svg
            .draw_on(canvas, self.root_size, self.transition, operations)
    }
}

impl Scene {
    pub(super) fn vector(&mut self, request: VectorRequest<'_>) -> Result<PreparedVector, String> {
        let VectorRequest {
            project,
            address,
            item,
            position,
            scope_positions,
            require_complete_assets,
            evaluation,
            native,
            transform,
            transition,
            puppet,
            svg,
            asciinema,
            source_time,
            morph_endpoint,
        } = request;
        let plan = shrimply_visual_core::modifiers::plan(item)?;
        let render_size = if let Some(effect) = plan.rasterize {
            shrimply_visual_core::modifiers::sample_grid(
                effect,
                native,
                &evaluation,
                &mut self.expressions,
            )
        } else {
            item.rendered_canvas_size(native)
        };
        let sampling = plan.rasterize.map(|r| {
            shrimply_project_evaluation::resolve(
                &r.sample_method,
                &evaluation,
                &mut self.expressions,
            )
        });
        let is_vector = plan.rasterize.is_none() && plan.pixels.is_empty();
        let mut operations = plan.vector_operations(item, &evaluation, &mut self.expressions)?;
        let mut effects = shrimply_visual_core::raster_modifiers::resolve_stack(
            shrimply_visual_core::raster_modifiers::ChainRequest {
                project,
                address,
                item,
                position,
                scope_positions,
                require_complete_assets,
            },
            &plan.pixels,
            &evaluation,
            &mut self.expressions,
            self.requested_accuracy.content_accurate(),
        )?;
        let masks = shrimply_visual_core::text::take_masks(&mut operations);
        let identity = ComposedTransform2D {
            matrix: panko::Mat3::IDENTITY,
        };
        let (visual, source_offset, morph_scene): (Box<dyn GeneratedVisual>, _, _) = match item
            .content
        {
            VideoItemContent::Shape(_) | VideoItemContent::Text(_) | VideoItemContent::Paint(_) => {
                let prepared = shrimply_visual_core::generated::prepare_vector(
                    native,
                    item,
                    evaluation,
                    transition,
                    &mut self.expressions,
                    shrimply_visual_core::generated::VectorOptions {
                        masks,
                        morph_endpoint,
                        paint_cache: || self.paint_caches.entry(item.id).or_default().clone(),
                    },
                )?;
                (prepared.visual, prepared.offset, prepared.morph_scene)
            }
            VideoItemContent::Media => (
                Box::new(puppet.ok_or("Inochi2D source was not prepared")?),
                identity,
                None,
            ),
            VideoItemContent::Asciinema(_) => {
                if !masks.is_empty() {
                    return Err("TextMask requires a text source".into());
                }
                let recording = asciinema.ok_or("Asciinema source was not prepared")?;
                let prepared = shrimply_visual_core::asciinema::PreparedAsciinema::prepare(
                    recording,
                    item,
                    source_time,
                    &evaluation,
                    &mut self.expressions,
                )?;
                (Box::new(prepared), identity, None)
            }
            VideoItemContent::Svg | VideoItemContent::Image => {
                if !masks.is_empty() {
                    return Err("TextMask requires a text source".into());
                }
                let svg = svg.ok_or("Vector source was not prepared")?;
                let root_size = svg.size;
                let morph_scene = morph_endpoint
                    .then(|| svg.prepared.morph_scene(root_size, native, &evaluation))
                    .flatten();
                (
                    Box::new(SvgSource {
                        svg: svg.prepared,
                        root_size,
                        transition,
                    }),
                    identity,
                    morph_scene,
                )
            }
            _ => return Err("Unsupported generated vector source".into()),
        };
        // An explicit Rasterize controls its own target. Otherwise keep CSS-like
        // filters on the drawing until Ika resolves the enclosing layer.
        let visual = if plan.rasterize.is_none()
            && !effects.is_empty()
            && effects.iter().all(|m| {
                use shrimply_visual_core::raster_modifiers::Operation;
                m.alpha_mask.is_none()
                    && matches!(
                        m.operation,
                        Operation::Pixel(_)
                            | Operation::Opacity(_)
                            | Operation::ColorSpaceTransform(_)
                            | Operation::ColorCurves(_)
                            | Operation::ColorGrading(_)
                            | Operation::Lut(_)
                    )
            }) {
            Box::new(Filtered {
                visual,
                effects: std::mem::take(&mut effects).into_boxed_slice(),
                size: native,
            }) as Box<dyn GeneratedVisual>
        } else {
            visual
        };
        operations.insert(
            0,
            ika::gpu::canvas::Operation::Transform(transform.compose(source_offset).matrix).into(),
        );
        Ok(PreparedVector {
            sampling,
            frame: GeneratedFrame {
                visual: shrimply_visual_core::generated::Source::Canvas(visual),
                operations,
                render_size,
                canvas_size: native,
                viewport_raster: is_vector && item.render_canvas_size.is_none(),
            },
            is_vector,
            effects,
            morph_scene,
        })
    }
}

impl Layer {
    /// Adjacent source-over layers can share one Ika display list. Keep scoped,
    /// filtered and independently sampled inputs at their original boundaries.
    pub fn share_canvases(layers: &mut Vec<Layer>, size: (u32, u32), scaled: bool) {
        for layer in layers.iter_mut() {
            if let Source::Group(children) = &mut layer.source {
                Self::share_canvases(children, size, false);
            }
        }
        if layers.len() < 2 {
            return;
        }
        let compatible = |layer: &Layer| {
            let p = &layer.parameters;
            layer.scope_source.is_none()
                && layer.morph_scene.is_none()
                && layer.render_size == size
                && (p.source_width, p.source_height) == size
                && layer.accepts_bounded_canvas()
                && p.inverse == panko::Mat3::IDENTITY
                && match &layer.source {
                    Source::Generated(frame) => {
                        frame.canvas_bounds_supported()
                            && (!scaled || frame.viewport_raster)
                            && frame.render_size == frame.canvas_size
                            && (frame.render_size.width, frame.render_size.height) == size
                    }
                    Source::Image(_)
                    | Source::RasterFrame(_)
                    | Source::Video(_)
                    | Source::Background(_) => !scaled,
                    _ => false,
                }
        };
        let vector = |l: &Layer| matches!(l.source, Source::Generated(_));
        // Keep moving layers from invalidating adjacent retained drawings. A
        // stack containing only packed raster buffers is cheaper to blend as-is.
        let adjacent = |a: &Layer, b: &Layer| a.animated == b.animated;
        if !layers.windows(2).any(|pair| {
            adjacent(&pair[0], &pair[1]) && pair.iter().any(vector) && pair.iter().all(compatible)
        }) {
            return;
        }
        let mut input = std::mem::take(layers).into_iter();
        while let Some(first) = input.as_slice().first() {
            let count = input
                .as_slice()
                .iter()
                .take_while(|l| adjacent(first, l) && compatible(l))
                .count();
            if count < 2 || !input.as_slice()[..count].iter().any(vector) {
                layers.extend(input.by_ref().take(count.max(1)));
                continue;
            }
            let mut params = first.parameters;
            params.opacity = 1.;
            let children = input.by_ref().take(count).collect();
            layers.push(Self::plain(
                params,
                panko::Mat3::IDENTITY,
                Source::CanvasStack(children),
                size,
            ));
        }
    }
}

struct Filtered {
    visual: Box<dyn GeneratedVisual>,
    effects: Box<[shrimply_visual_core::raster_modifiers::Modifier]>,
    size: CanvasSize,
}

impl GeneratedVisual for Filtered {
    fn draw_on(
        &self,
        canvas: &ika::gpu::canvas::Canvas,
        operations: &[VectorOperation],
    ) -> Result<(), String> {
        use ika::gpu::scene::LayerEffect;
        use shrimply_visual_core::raster_modifiers::{self as raster, Operation};
        let bounds = ika::draw::rect([0., 0., self.size.width as f32, self.size.height as f32]);
        let mut count = 0;
        for modifier in self.effects.iter().rev() {
            match &modifier.operation {
                Operation::Opacity(alpha) => canvas.save_layer(*alpha),
                Operation::Pixel(effect) => {
                    if !raster::save_pixel_filter(canvas, *effect, bounds) {
                        continue;
                    }
                }
                op => {
                    let point = op.point_op(None).expect("color filter");
                    let Some(filter) = raster::filters::point_pipeline(canvas.size(), &[point])
                    else {
                        continue;
                    };
                    canvas.save_layer_with(1., LayerEffect::Compute(filter.into()));
                }
            }
            count += 1;
        }
        let result = self.visual.draw_on(canvas, operations);
        for _ in 0..count {
            canvas.restore();
        }
        result
    }
}
