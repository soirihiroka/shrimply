use crate::{
    Compositor,
    effects::{self, LayerResources, composite_into},
    gpu::{Buffer, Submission},
};
use shrimply_dependency_queue::{Dependency, Scheduler};
use shrimply_preview_render_core::{
    DecodedImage, ExternalLayers, Layer, LivePreviewPixels, ScopeSource, Source,
};
use shrimply_render_core::{CubeLut, LayerKind, Nv12LayerParams};
use shrimply_visual_core::{
    generated::CanvasExtent,
    raster_modifiers::{ExternalDependency, Operation},
};
use std::{cell::RefCell, collections::HashMap, num::NonZeroUsize, sync::Arc};

pub(super) type ExternalInputs = HashMap<ExternalDependency, Buffer>;
pub(super) type RasterLayer = (Nv12LayerParams, Buffer);

struct PrepRegistry {
    images: HashMap<u64, Dependency>,
    luts: HashMap<usize, Dependency>,
}

fn needs_background(layer: &Layer) -> bool {
    matches!(&layer.source, Source::Obj(plan) if !plan.is_rasterized())
}

fn visit_layer<'a>(compositor: &Compositor, layer: &'a Layer, visit: &mut impl FnMut(&'a Layer)) {
    visit(layer);
    match &layer.source {
        Source::Group(children) | Source::CanvasStack(children) => children
            .iter()
            .for_each(|c| visit_layer(compositor, c, visit)),
        Source::RasterMorph(m) if !compositor.morphs.map.contains_key(&m.key) => {
            visit_layer(compositor, &m.outgoing, visit);
            visit_layer(compositor, &m.incoming, visit);
        }
        _ => {}
    }
    if let Some(ScopeSource::VectorMorphEndpoint(endpoint)) = &layer.scope_source {
        visit_layer(compositor, endpoint, visit);
    }
}

fn has_uncached_cpu_prep(
    compositor: &Compositor,
    external_layers: &[ExternalLayers],
    source_layers: &[Layer],
) -> bool {
    let mut found = false;
    let mut check = |node: &Layer| {
        if found {
            return;
        }
        if let Source::Image(r) = &node.source
            && !compositor.sources.has_image(r.identity())
        {
            found = true;
            return;
        }
        if let Some(mask) = &node.video_mask
            && let DecodedImage::Raster(r) = &mask.image
            && !compositor.sources.has_image(r.identity())
        {
            found = true;
            return;
        }
        for m in &node.effects {
            if let Operation::Lut(spec) = &m.operation
                && let Some(lut) = &spec.lut
                && !compositor.sources.has_lut(lut)
            {
                found = true;
                return;
            }
        }
    };
    for ext in external_layers {
        for layer in &ext.layers {
            visit_layer(compositor, layer, &mut check);
        }
    }
    for layer in source_layers {
        visit_layer(compositor, layer, &mut check);
    }
    found
}

/// Schedule uncached CPU image conversions & LUT packs on workers and collect
/// exact external input dependencies for `layer` (zero false edges).
fn layer_dependencies<'a>(
    compositor: &Compositor,
    state: &'a RefCell<(&mut Compositor, &mut Vec<Submission>)>,
    scheduler: &mut Scheduler<'a, ()>,
    preps: &mut PrepRegistry,
    input_deps: &HashMap<&ExternalDependency, Dependency>,
    layer: &'a Layer,
    deps: &mut Vec<Dependency>,
) {
    visit_layer(compositor, layer, &mut |node| {
        let mut add_image = |raster: &shrimply_preview_render_core::Raster| {
            let id = raster.identity();
            if compositor.sources.has_image(id) {
                return;
            }
            let dep = *preps.images.entry(id).or_insert_with(|| {
                let raster = raster.clone();
                scheduler
                    .on_worker("prepare image", [], move |_| raster.rgba8().map(|_| ()))
                    .completion()
            });
            deps.push(dep);
        };
        if let Source::Image(raster) = &node.source {
            add_image(raster);
        }
        if let Some(mask) = &node.video_mask
            && let DecodedImage::Raster(raster) = &mask.image
        {
            add_image(raster);
        }
        for modifier in &node.effects {
            deps.extend(
                modifier
                    .operation
                    .dependencies()
                    .filter_map(|src| input_deps.get(src).copied()),
            );
            if let Operation::Lut(spec) = &modifier.operation
                && let Some(lut) = &spec.lut
                && !compositor.sources.has_lut(lut)
            {
                let key = Arc::as_ptr(lut) as usize;
                let dep = *preps.luts.entry(key).or_insert_with(|| {
                    let w_lut: Arc<CubeLut> = lut.clone();
                    let packed = scheduler
                        .on_worker("pack lut", [], move |_| Ok(w_lut.pack_rgba32f_bytes()));
                    let u_lut = lut.clone();
                    scheduler
                        .on_caller("upload lut", [packed.completion()], move |_| {
                            let bytes = packed.take();
                            let mut s = state.borrow_mut();
                            let (c, _) = &mut *s;
                            c.sources.insert_lut(&c.renderer, &u_lut, &bytes)
                        })
                        .completion()
                });
                deps.push(dep);
            }
        }
    });
}

fn render_external(
    compositor: &mut Compositor,
    external: &ExternalLayers,
    size: (u32, u32),
    inputs: &mut ExternalInputs,
    submissions: &mut Vec<Submission>,
) -> Result<(), String> {
    let layers = render_layers(
        compositor,
        &external.layers,
        size,
        inputs,
        submissions,
        None,
        None,
    )?;
    let buffer = composite_into(&mut compositor.renderer, &layers, size, 0, submissions)?;
    inputs.insert(external.dependency.clone(), buffer);
    Ok(())
}

/// Schedule external inputs and top-level layers through `Scheduler` so CPU
/// source preparation overlaps GPU encoding and independent layers carry zero
/// false dependencies.
pub(super) fn render_plan_dag(
    compositor: &mut Compositor,
    external_layers: &[ExternalLayers],
    source_layers: &[Layer],
    size: (u32, u32),
    submissions: &mut Vec<Submission>,
    viewport_canvases: Option<&[bool]>,
) -> Result<(Vec<RasterLayer>, Option<RasterLayer>), String> {
    // Zero-overhead fast path when all CPU sources (images/LUTs) are already cached.
    if !has_uncached_cpu_prep(compositor, external_layers, source_layers) {
        let mut inputs = ExternalInputs::with_capacity(external_layers.len());
        for external in external_layers {
            render_external(compositor, external, size, &mut inputs, submissions)?;
        }
        let mut scope = None;
        let layers = render_layers(
            compositor,
            source_layers,
            size,
            &inputs,
            submissions,
            Some(&mut scope),
            viewport_canvases,
        )?;
        return Ok((layers, scope));
    }

    let state_cell = RefCell::new((compositor, submissions));
    let inputs_cell: RefCell<ExternalInputs> =
        RefCell::new(ExternalInputs::with_capacity(external_layers.len()));
    let layer_slots_cell: RefCell<Vec<Option<Vec<RasterLayer>>>> =
        RefCell::new(vec![None; source_layers.len()]);
    let scope_cell: RefCell<Option<RasterLayer>> = RefCell::new(None);
    let (state, inputs, layer_slots, scope_slot) =
        (&state_cell, &inputs_cell, &layer_slots_cell, &scope_cell);
    let mut scheduler = Scheduler::<()>::default();
    let mut preps = PrepRegistry {
        images: HashMap::new(),
        luts: HashMap::new(),
    };
    let mut input_deps: HashMap<&ExternalDependency, Dependency> =
        HashMap::with_capacity(external_layers.len());

    for external in external_layers {
        let mut deps = Vec::new();
        {
            let guard = state.borrow();
            for layer in &external.layers {
                layer_dependencies(
                    guard.0,
                    state,
                    &mut scheduler,
                    &mut preps,
                    &input_deps,
                    layer,
                    &mut deps,
                );
            }
        }
        let out = scheduler.on_caller("external input", deps, move |_| {
            let mut s = state.borrow_mut();
            let (c, subs) = &mut *s;
            render_external(c, external, size, &mut inputs.borrow_mut(), subs)
        });
        input_deps.insert(&external.dependency, out.completion());
    }

    let mut layer_deps = Vec::with_capacity(source_layers.len());
    for (index, layer) in source_layers.iter().enumerate() {
        let mut deps = Vec::new();
        {
            let guard = state.borrow();
            layer_dependencies(
                guard.0,
                state,
                &mut scheduler,
                &mut preps,
                &input_deps,
                layer,
                &mut deps,
            );
        }
        let obj_background = (needs_background(layer) && index > 0).then(|| {
            let bg =
                scheduler.on_caller("obj background", layer_deps[..index].to_vec(), move |_| {
                    let preceding: Vec<RasterLayer> = layer_slots.borrow()[..index]
                        .iter()
                        .flatten()
                        .flat_map(|v| v.iter().cloned())
                        .collect();
                    if preceding.is_empty() {
                        return Ok(None);
                    }
                    let mut s = state.borrow_mut();
                    let (c, subs) = &mut *s;
                    composite_into(&mut c.renderer, &preceding, size, 0, subs).map(Some)
                });
            deps.push(bg.completion());
            bg
        });
        let viewport_canvas = viewport_canvases.map(|c| c[index]);
        let out = scheduler.on_caller("render layer", deps, move |_| {
            let background = obj_background.and_then(|o| o.take());
            let mut s = state.borrow_mut();
            let (c, subs) = &mut *s;
            let rendered = render_layer(
                c,
                layer,
                size,
                &inputs.borrow(),
                subs,
                Some(&mut *scope_slot.borrow_mut()),
                viewport_canvas,
                background.as_ref(),
            )?;
            layer_slots.borrow_mut()[index] = Some(rendered);
            Ok(())
        });
        layer_deps.push(out.completion());
    }

    let workers = std::thread::available_parallelism()
        .map_or(2, usize::from)
        .min(4);
    scheduler.run(NonZeroUsize::new(workers).expect("nonzero workers"), |_| {})?;
    let layers = layer_slots_cell
        .into_inner()
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    Ok((layers, scope_cell.into_inner()))
}

fn render_layers(
    compositor: &mut Compositor,
    source_layers: &[Layer],
    size: (u32, u32),
    external_inputs: &ExternalInputs,
    submissions: &mut Vec<Submission>,
    mut scope: Option<&mut Option<RasterLayer>>,
    viewport_canvases: Option<&[bool]>,
) -> Result<Vec<RasterLayer>, String> {
    let _measurement = shrimply_profiling::measure("Vulkan rendering / Prepare layers");
    let mut result = Vec::with_capacity(source_layers.len());
    for (index, layer) in source_layers.iter().enumerate() {
        let obj_bg = (needs_background(layer) && !result.is_empty())
            .then(|| composite_into(&mut compositor.renderer, &result, size, 0, submissions))
            .transpose()?;
        result.append(&mut render_layer(
            compositor,
            layer,
            size,
            external_inputs,
            submissions,
            scope.as_deref_mut(),
            viewport_canvases.map(|c| c[index]),
            obj_bg.as_ref(),
        )?);
    }
    Ok(result)
}

#[allow(clippy::too_many_arguments)]
fn render_layer(
    compositor: &mut Compositor,
    layer: &Layer,
    size: (u32, u32),
    external_inputs: &ExternalInputs,
    submissions: &mut Vec<Submission>,
    mut scope: Option<&mut Option<RasterLayer>>,
    viewport_canvas: Option<bool>,
    obj_background: Option<&Buffer>,
) -> Result<Vec<RasterLayer>, String> {
    if let Source::RasterMorph(morph) = &layer.source {
        let rendered = compositor.raster_morph(morph, size, external_inputs, submissions)?;
        if let Some(scope) = scope.as_deref_mut()
            && let Some(idx) = morph.scope_endpoint_index()
        {
            *scope = Some(rendered[idx].clone());
        }
        return Ok(rendered);
    }
    let mut generated_region = None;
    let mut generated_opaque = false;
    let buffer = match &layer.source {
        Source::Image(_) | Source::Video(_) | Source::Background(_) => {
            compositor
                .sources
                .raster(&mut compositor.renderer, &layer.source, submissions)?
        }
        Source::LivePreview(frame) => match &frame.pixels {
            LivePreviewPixels::Rgba(rgba) => {
                compositor
                    .sources
                    .live_rgba(&compositor.renderer, frame.serial, rgba)?
            }
            LivePreviewPixels::Native(_) => {
                return Err("Unsupported native live preview frame on this platform".into());
            }
        },
        Source::Generated(_) | Source::CanvasStack(_) => {
            use crate::ebi::Drawing;
            let drawing = match &layer.source {
                Source::Generated(frame) => Drawing::Frame(frame),
                Source::CanvasStack(children) => Drawing::Stack {
                    children,
                    size: layer.render_size,
                    sources: &mut compositor.sources,
                },
                _ => unreachable!(),
            };
            let extent = layer.canvas_extent(viewport_canvas.unwrap_or(true) && drawing.bounded());
            let (buffer, region, opaque) = crate::ebi::render_generated(
                &mut compositor.renderer,
                &mut compositor.ebi_gpu,
                drawing,
                extent,
                submissions,
            )?;
            generated_opaque = opaque;
            generated_region = (extent != CanvasExtent::Full).then_some(region);
            buffer
        }
        Source::Group(children) => {
            let children = render_layers(
                compositor,
                children,
                size,
                external_inputs,
                submissions,
                scope.as_deref_mut(),
                None,
            )?;
            composite_into(&mut compositor.renderer, &children, size, 0, submissions)?
        }
        Source::LayeredImage(plan) => crate::layered_image::composite(
            &mut compositor.renderer,
            plan,
            &mut compositor.layered_sources,
            submissions,
            |renderer, frame, subs| {
                let (buf, region, _) = crate::ebi::render_generated(
                    renderer,
                    &mut compositor.ebi_gpu,
                    crate::ebi::Drawing::Frame(frame),
                    CanvasExtent::Full,
                    subs,
                )?;
                Ok((buf, region.size[0] as usize * size_of::<u32>()))
            },
        )?,
        Source::Gaussian(plan) => {
            compositor
                .renderer
                .gaussian(&plan.session, (plan.width, plan.height), &plan.params)?
        }
        Source::Obj(plan) => {
            compositor
                .renderer
                .object(plan, obj_background.map(|b| (b, size)), submissions)?
        }
        Source::Manim(frame) => {
            #[cfg(not(target_os = "android"))]
            {
                compositor.manim_frame(frame)?
            }
            #[cfg(target_os = "android")]
            {
                let _ = frame;
                return Err("Manim rendering is not available on Android".into());
            }
        }
        Source::RasterMorph(_) => unreachable!("handled before source rendering"),
    };

    let mut parameters = layer.parameters;
    let rendered = if let Some(region) = generated_region {
        shrimply_render_core::place_canvas_region(&mut parameters, region);
        parameters.rgba_pitch = parameters.source_width * size_of::<u32>() as u32;
        (parameters, buffer)
    } else {
        let (mut parameters, buffer) = effects::apply_layer(
            &mut compositor.renderer,
            layer,
            (parameters, buffer),
            LayerResources {
                sources: &mut compositor.sources,
                external_inputs,
                canvas_size: size,
                sam2_target: compositor.sam2_target.as_ref(),
                sam2_proxy: &mut compositor.sam2_proxy,
            },
            submissions,
        )?;
        if (matches!(layer.source, Source::Video(_)) || generated_opaque) && !layer.has_effects() {
            parameters.kind = LayerKind::RgbaOpaque;
        }
        (parameters, buffer)
    };

    if let Some(scope) = scope {
        match &layer.scope_source {
            Some(ScopeSource::Current) => *scope = Some(rendered.clone()),
            Some(ScopeSource::VectorMorphEndpoint(endpoint)) => {
                render_layers(
                    compositor,
                    std::slice::from_ref(endpoint.as_ref()),
                    size,
                    external_inputs,
                    submissions,
                    Some(scope),
                    None,
                )?;
            }
            None => {}
        }
    }
    Ok(vec![rendered])
}

pub(super) fn materialize_morph_endpoint(
    compositor: &mut Compositor,
    layer: &Layer,
    size: (u32, u32),
    external_inputs: &ExternalInputs,
    submissions: &mut Vec<Submission>,
) -> Result<RasterLayer, String> {
    let mut rendered = render_layers(
        compositor,
        std::slice::from_ref(layer),
        size,
        external_inputs,
        submissions,
        None,
        None,
    )?;
    if rendered.len() != 1 {
        return Err("Morph endpoint did not produce one composited layer".into());
    }
    let (parameters, buffer) = rendered.pop().expect("one Morph endpoint layer");
    let (source, baked) =
        shrimply_render_core::effects::materialization(parameters, size.0, size.1);
    let buffer = composite_into(
        &mut compositor.renderer,
        &[(source, buffer)],
        size,
        0,
        submissions,
    )?;
    Ok((baked, buffer))
}
