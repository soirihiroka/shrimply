//! Ordered raster state changes surrounding the shared pixel kernels.
use std::{borrow::Cow, sync::Arc};

mod samples;
pub use samples::{FrameSample, SamplePass};

use crate::vector_modifiers::Eval;
use shrimply_project_document::project::{Asset, AssetSnapshot};
use shrimply_project_document::project::{ItemAddress, Project, Time, VideoItem};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation};
use shrimply_render_core::CubeLut;
pub use shrimply_render_core::effects::{PointOp, SpatialState};
pub use shrimply_render_core::filters;
pub fn project_lut(project: &Project, path: &str) -> Result<Option<Arc<CubeLut>>, String> {
    let path = path.trim();
    if path.is_empty() {
        return Ok(None);
    }
    #[cfg(target_arch = "wasm32")]
    {
        let name = path.rsplit(['/', '\\']).next().unwrap();
        let asset = if let Some(asset) = project.asset_files.get(path) {
            asset
        } else {
            let mut matches = project
                .asset_files
                .values()
                .filter(|asset| asset.path().file_name().is_some_and(|f| f == name));
            let asset = matches
                .next()
                .ok_or_else(|| format!("Import {name} in the media bin"))?;
            if matches.next().is_some() {
                return Err(format!("Ambiguous LUT name {name}"));
            }
            asset
        };
        asset
            .browser_media::<Arc<CubeLut>>()
            .cloned()
            .map(Some)
            .ok_or_else(|| format!("Relink {name} in the media bin"))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = project;
        shrimply_render_core::load_lut_cached(path)
    }
}
use shrimply_render_core::{
    LayerBlendMode, LayerKind, Nv12LayerParams, TextureAddressMode, VideoSampleMethod,
    effects::PixelEffect, math::Mat3,
};
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};

pub fn rgba_params(
    source_width: u32,
    source_height: u32,
    canvas_width: u32,
    inverse: Mat3,
    opacity: f32,
    blend_mode: LayerBlendMode,
    sample_method: VideoSampleMethod,
) -> Nv12LayerParams {
    Nv12LayerParams {
        crop: [0.0; 4],
        padding: [0.0; 4],
        y_pitch: 0,
        uv_pitch: 0,
        rgba_pitch: source_width * size_of::<u32>() as u32,
        source_width,
        source_height,
        canvas_width,
        inverse,
        motion_transform_offset: 0,
        motion_transform_count: 0,
        motion_sample_count: 0,
        clipping_base: 0,
        noise_seed: 0,
        opacity,
        blend_mode,
        sample_method,
        address_mode: TextureAddressMode::Transparent,
        kind: LayerKind::Rgba,
    }
}

pub enum Operation {
    Pixel(PixelEffect),
    Dithering(Dithering),
    ColorSpaceTransform(shrimply_render_core::ColorSpaceTransformSpec),
    ColorCurves(shrimply_render_core::effects::ColorCurves),
    ColorGrading(shrimply_render_core::ColorGradingSpec),
    Lut(shrimply_render_core::LutSpec),
    Sam2Mask(crate::masks::Sam2Mask),
    TransparentFillMask(crate::masks::FillMask),
    Mask(ExternalMask),
    Sampled(Box<[FrameSample]>),
    Transform(panko_geometry::ComposedTransform2D),
    Opacity(f32),
    Sampling(VideoSampleMethod),
    TextureBounds {
        edges: [f32; 4],
        address_mode: shrimply_render_core::TextureAddressMode,
    },
    CropPercentage([f32; 4]),
    CropPixels([f32; 4]),
    Resample([u32; 2], VideoSampleMethod),
    RasterBoundary,
}

pub struct Dithering {
    pub pattern: shrimply_render_core::DitheringPattern,
    pub color_mode: shrimply_render_core::DitheringColorMode,
    pub levels: f32,
    pub amount: f32,
    pub palette: Vec<u32>,
}

impl Operation {
    pub fn dependencies(&self) -> impl Iterator<Item = &ExternalDependency> {
        let (mask, samples): (_, &[FrameSample]) = match self {
            Self::Mask(m) => (m.source.as_ref(), &[]),
            Self::Sampled(samples) => (None, samples),
            _ => (None, &[]),
        };
        mask.into_iter()
            .chain(samples.iter().filter_map(|s| s.source.as_ref()))
    }

    /// Convert this operation into a fused [`PointOp`] if it only reads pixel `(x, y)`.
    pub fn point_op(&self, pixel_scale: Option<panko::Vec2>) -> Option<PointOp> {
        match self {
            Self::ColorSpaceTransform(e) => Some(PointOp::Cst(*e)),
            Self::ColorCurves(e) => Some(PointOp::ColorCurves(e.clone())),
            Self::ColorGrading(e) => Some(PointOp::ColorGrading(*e)),
            Self::Lut(e) => Some(PointOp::Lut(e.clone())),
            Self::Pixel(effect) => {
                let effect = pixel_scale.map_or(*effect, |scale| scaled(*effect, scale));
                PointOp::from_pixel(effect)
            }
            _ => None,
        }
    }
}

impl Modifier {
    pub fn apply_spatial(&self, state: &mut SpatialState) -> bool {
        match &self.operation {
            Operation::Transform(transform) => state.transform = transform.matrix * state.transform,
            // Masked opacity uses the two spatial branches. Ordinary opacity
            // must be resolved here, before any following alpha-dependent filter.
            Operation::Opacity(opacity) if self.alpha_mask.is_some() => {
                state.parameters.opacity *= opacity
            }
            Operation::Sampling(method) => state.parameters.sample_method = *method,
            Operation::TextureBounds {
                edges,
                address_mode,
            } => {
                for (current, added) in state.texture_edges.iter_mut().zip(edges) {
                    *current += added;
                }
                state.parameters.address_mode = *address_mode;
            }
            Operation::CropPercentage(crop) => {
                (state.modifier_crop, state.modifier_crop_pixels) =
                    shrimply_render_core::math::compose_fractional_crop(
                        state.modifier_crop,
                        state.modifier_crop_pixels,
                        *crop,
                    );
            }
            Operation::CropPixels(crop) => {
                for (current, added) in state.modifier_crop_pixels.iter_mut().zip(crop) {
                    *current += added.max(0.0);
                }
            }
            Operation::RasterBoundary => {}
            _ => return false,
        }
        true
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum CaptureBranch {
    #[default]
    Normal,
    Item,
    Host,
}

pub fn capture_branch(target: &ItemAddress, address: &ItemAddress) -> CaptureBranch {
    if target == address {
        CaptureBranch::Item
    } else if target.sequence_path().starts_with(address.sequence_path())
        && target.sequence_path().get(address.sequence_path().len()) == Some(&address.item_id())
    {
        CaptureBranch::Host
    } else {
        CaptureBranch::Normal
    }
}

/// Modifier inputs include the source transform and preceding modifiers, but
/// exclude clip compositing and transitions. Ancestor hosts only carry timing.
pub fn capture_item(mut item: Cow<'_, VideoItem>, branch: CaptureBranch) -> Cow<'_, VideoItem> {
    if branch == CaptureBranch::Normal {
        return item;
    }
    use shrimply_property_model::timeline_value::TimelineBase;
    let value = item.to_mut();
    value.compositing.opacity.base = TimelineBase::Const(1.0);
    value.compositing.opacity.expression = None;
    value.compositing.blend_mode.base = TimelineBase::Const(Default::default());
    value.compositing.blend_mode.expression = None;
    value.compositing.alpha_mask = None;
    value.motion_blur.enabled = false;
    value.transitions = Default::default();
    if branch == CaptureBranch::Host {
        value.modifiers.clear();
        value.alpha_mask_video = None;
    }
    item
}

pub fn capture_before(
    item: Cow<'_, VideoItem>,
    before: uuid::Uuid,
) -> Result<Cow<'_, VideoItem>, String> {
    let mut item = capture_item(item, CaptureBranch::Item);
    let index = item
        .modifiers
        .iter()
        .position(|m| m.id == before)
        .ok_or("Temporal modifier no longer exists")?;
    item.to_mut().modifiers.truncate(index);
    Ok(item)
}

pub struct ExternalMask {
    pub source: Option<ExternalDependency>,
    pub luminance: bool,
    pub invert: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct ExternalDependency {
    /// For a temporal input, stop immediately before this modifier.
    pub before: Option<uuid::Uuid>,
    pub address: ItemAddress,
    pub scope_positions: Vec<Time>,
}

/// Bound the number of retained RGBA frames before dispatching any more
/// decoders or recursively recording a nested modifier stack.
pub fn check_input_budget([width, height]: [u32; 2], count: usize) -> Result<(), String> {
    let budget = ika::gpu::wgpu_util::gpu_cache_budget();
    let bytes = (u64::from(width) * u64::from(height)).saturating_mul(4);
    if count > budget.buffer_pool_count
        || bytes.saturating_mul(count as u64) > budget.buffer_pool_bytes
    {
        return Err("Modifier inputs exceed the GPU buffer budget. Reduce Frames or Copies, or cache an earlier modifier.".into());
    }
    Ok(())
}

impl ExternalDependency {
    pub fn position(&self) -> Time {
        *self
            .scope_positions
            .last()
            .expect("external dependency has a sequence scope position")
    }
}

pub struct Modifier {
    pub operation: Operation,
    pub alpha_mask: Option<crate::alpha_mask::ResolvedShapeAlphaMask>,
}

#[derive(Clone, Copy)]
pub struct ChainRequest<'a> {
    pub project: &'a Project,
    pub address: &'a ItemAddress,
    pub item: &'a VideoItem,
    pub position: Time,
    pub scope_positions: &'a [Time],
    pub require_complete_assets: bool,
}

pub fn after_source(
    r: ChainRequest<'_>,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
    content_accurate: bool,
) -> Result<Vec<Modifier>, String> {
    resolve_stack(
        r,
        &crate::modifiers::plan(r.item)?.pixels,
        evaluation,
        expressions,
        content_accurate,
    )
}

pub fn resolve_stack(
    request: ChainRequest<'_>,
    indices: &[usize],
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
    content_accurate: bool,
) -> Result<Vec<Modifier>, String> {
    let mut resolved = Vec::with_capacity(indices.len());
    for &index in indices {
        if let Some(m) = modifier(request, index, evaluation, expressions, content_accurate)? {
            resolved.push(m);
        }
    }
    Ok(resolved)
}

pub fn external_dependencies(
    request: ChainRequest<'_>,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Result<Vec<ExternalDependency>, String> {
    let mut dependencies = Vec::new();
    let mut e = Eval::new(evaluation, expressions);
    for index in crate::modifiers::plan(request.item)?.pixels {
        let modifier = &request.item.modifiers[index];
        if let ModifierEffect::Raster(effect) = &modifier.effect
            && let Some(op) = request.inputs(modifier.id, effect, &mut e)?
        {
            for source in op.dependencies() {
                if !dependencies.contains(source) {
                    dependencies.push(source.clone());
                }
            }
        }
    }
    Ok(dependencies)
}

fn external_clip_source(
    project: &Project,
    address: &ItemAddress,
    scope_positions: &[Time],
    item_id: Option<uuid::Uuid>,
) -> Option<ExternalDependency> {
    let item_id = item_id?;
    let position = *scope_positions.last()?;
    let tracks = project.video_tracks_for_path(address.sequence_path())?;
    let active =
        crate::sequence::active_tracks(tracks, position, Some(std::slice::from_ref(&item_id)))
            .into_iter()
            .find(|active| active.item.id == item_id)?;
    Some(ExternalDependency {
        before: None,
        address: ItemAddress::Video {
            sequence_path: address.sequence_path().to_vec(),
            track_id: active.track_id,
            item_id,
        },
        scope_positions: scope_positions.to_vec(),
    })
}

fn modifier(
    request: ChainRequest<'_>,
    modifier_index: usize,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
    content_accurate: bool,
) -> Result<Option<Modifier>, String> {
    let modifier = request
        .item
        .modifiers
        .get(modifier_index)
        .ok_or("visual modifier no longer exists")?;
    let alpha_mask = modifier
        .alpha_mask
        .as_ref()
        .filter(|mask| mask.enabled)
        .map(|mask| crate::alpha_mask::resolve(mask, evaluation, expressions));
    let mut e = Eval::new(evaluation, expressions);
    if let Some(effect) = modifier.effect.shared() {
        use crate::modifiers::Resolved;
        let operation = match e.shared(effect) {
            Resolved::Transform(t) => Operation::Transform(t),
            Resolved::Opacity(a) => Operation::Opacity(a),
        };
        return Ok(Some(Modifier {
            operation,
            alpha_mask,
        }));
    }
    let effect = match &modifier.effect {
        ModifierEffect::Raster(effect) => effect,
        ModifierEffect::Rasterize(effect) => {
            let size = crate::modifiers::sample_grid(
                effect,
                request.project.canvas_size,
                evaluation,
                e.expressions,
            );
            let method =
                crate::generated::sampling(e.resolve(&effect.sample_method), content_accurate);
            return Ok(Some(Modifier {
                operation: Operation::Resample([size.width, size.height], method),
                alpha_mask,
            }));
        }
        _ => return Err("Expected a pixel operation".into()),
    };
    macro_rules! map_enum {
        ($v:expr, $s:path => $d:path { $($k:ident),+ }) => {
            match $v { $(<$s>::$k => <$d>::$k,)+ }
        };
    }
    if let Some(operation) = request.inputs(modifier.id, effect, &mut e)? {
        if matches!(&operation, Operation::Sampled(samples) if samples.is_empty()) {
            return Ok(Some(Modifier {
                operation: Operation::RasterBoundary,
                alpha_mask: None,
            }));
        }
        return Ok(Some(Modifier {
            operation,
            alpha_mask,
        }));
    }
    let operation = match &**effect {
        RasterModifierEffect::Sam2(_) => crate::masks::sam2(
            request.project,
            request.address,
            request.item,
            request.position,
            modifier.id,
            modifier_index,
            request.require_complete_assets,
        )?
        .map(Operation::Sam2Mask),
        RasterModifierEffect::TransparentFill(_) => crate::masks::transparent_fill(
            request.project,
            request.address,
            request.item,
            modifier.id,
            modifier_index,
            request.position,
            request.require_complete_assets,
        )?
        .map(Operation::TransparentFillMask),
        RasterModifierEffect::Cache(_) => Some(Operation::RasterBoundary),
        RasterModifierEffect::CornerPin(m) => Some(Operation::Pixel(crate::modifiers::corner_pin(
            m,
            e.evaluation,
            e.expressions,
        )?)),
        RasterModifierEffect::CameraShake(m) => {
            let size = request.project.canvas_size;
            let phase = f64::from(e.phase(&m.speed));
            let seed = e.u(&m.seed, 0.0, u32::MAX as f32);
            let noise = |stream| panko_core::motion_noise::shake_sample(seed, phase, stream) as f32;
            let strength = e.s01(&m.strength);
            let amplitude = e.resolve(&m.amplitude).abs() * strength;
            let rotation = e.sc(&m.rotation, 0.0, 45.0).to_radians() * strength;
            Some(Operation::Transform(panko_media::camera_shake(
                panko::Vec2::new(size.width as f32, size.height as f32),
                amplitude,
                rotation,
                [noise(0), noise(1), noise(2)],
                m.auto_zoom,
            )))
        }
        RasterModifierEffect::Transform(_) | RasterModifierEffect::Opacity(_) => {
            unreachable!("shared operation")
        }
        RasterModifierEffect::Sampling(m) => Some(Operation::Sampling(crate::generated::sampling(
            e.resolve(&m.method),
            content_accurate,
        ))),
        RasterModifierEffect::TextureBounds(m) => Some(Operation::TextureBounds {
            edges: [&m.edges.top, &m.edges.right, &m.edges.bottom, &m.edges.left]
                .map(|v| e.resolve(v)),
            address_mode: map_enum!(
                e.resolve(&m.address_mode),
                shrimply_property_model::TextureAddressMode => shrimply_render_core::TextureAddressMode {
                    Transparent, ClampToEdge, Repeat, MirrorRepeat, BlurredMirror, Stochastic
                }
            ),
        }),
        RasterModifierEffect::Crop(m) => {
            use shrimply_visual_modifiers::crop::CropModifier;
            let (pixels, edges) = match m {
                CropModifier::Percentage(edges) => (false, edges),
                CropModifier::Pixels(edges) => (true, edges),
            };
            let edges =
                [&edges.top, &edges.right, &edges.bottom, &edges.left].map(|v| e.resolve(v));
            Some(if pixels {
                Operation::CropPixels(edges)
            } else {
                Operation::CropPercentage(edges.map(|v| (v / 100.0).clamp(0.0, 0.999_99)))
            })
        }
        RasterModifierEffect::Dithering(m) => Some(Operation::Dithering(Dithering {
            pattern: map_enum!(
                e.resolve(&m.pattern),
                shrimply_visual_modifiers::dithering::DitheringPattern => shrimply_render_core::DitheringPattern {
                    Bayer2x2, Bayer4x4, Bayer8x8
                }
            ),
            color_mode: map_enum!(
                e.resolve(&m.color_mode),
                shrimply_visual_modifiers::dithering::DitheringColorMode => shrimply_render_core::DitheringColorMode {
                    Color, Grayscale, Palette
                }
            ),
            levels: e.sc(&m.levels, 2.0, 256.0),
            amount: e.s01(&m.amount),
            palette: m
                .palette
                .iter()
                .map(|c| e.resolve(c).to_rgba_u32())
                .collect(),
        })),
        RasterModifierEffect::ColorSpaceTransform(m) => Some(Operation::ColorSpaceTransform(
            shrimply_render_core::ColorSpaceTransformSpec {
                input_transfer: m.input_transfer,
                input_gamut: m.input_gamut,
                output_transfer: m.output_transfer,
                output_gamut: m.output_gamut,
            },
        )),
        RasterModifierEffect::Lut(m) => {
            let lookup = |result: Result<Option<Arc<CubeLut>>, String>| {
                if request.require_complete_assets {
                    result
                } else {
                    Ok(result.ok().flatten())
                }
            };
            let lut = if m.use_embedded_braw_lut {
                lookup(embedded_braw_lut_for_grade(&request.item.file))?
            } else {
                lookup(project_lut(request.project, &m.lut_path))?
            };
            Some(Operation::Lut(shrimply_render_core::LutSpec {
                lut,
                intensity: e.s01(&m.intensity),
            }))
        }
        RasterModifierEffect::ColorCurves(m) => {
            use shrimply_visual_modifiers::color_curves::{CurveChannel, IDENTITY};
            let mix = e.s01(&m.mix);
            let mut channels = 0;
            let mut samples = Vec::new();
            for &(channel, _) in CurveChannel::CHOICES {
                let cyclic = channel.cyclic();
                let mut values = [0.0; 6];
                let points = m.points(channel);
                let values = &mut values[..points.len()];
                for (value, point) in values.iter_mut().zip(points) {
                    *value = e.sc(point, if cyclic { -1.0 } else { 0.0 }, 1.0);
                }
                let identity: &[f32] = if cyclic { &[0.0; 6] } else { &IDENTITY };
                if values != identity {
                    channels |= 1 << (channel as u32);
                    samples.extend(panko_media::color_curve(values, cyclic)?);
                }
            }
            Some(Operation::ColorCurves(
                shrimply_render_core::effects::ColorCurves {
                    mix,
                    channels,
                    samples: samples.into(),
                },
            ))
        }
        RasterModifierEffect::ColorGrading(m) => {
            let lift = m.lift.each_ref().map(|v| e.sc(v, -1.0, 1.0));
            let gamma = m.gamma.each_ref().map(|v| e.sc(v, 0.1, 4.0));
            let gain = m.gain.each_ref().map(|v| e.sc(v, 0.0, 4.0));
            let offset = m.offset.each_ref().map(|v| e.sc(v, -1.0, 1.0));
            Some(Operation::ColorGrading(
                shrimply_render_core::ColorGradingSpec {
                    kelvin: e.sc(&m.kelvin, 2000.0, 15000.0),
                    tint: e.sc(&m.tint, -100.0, 100.0),
                    exposure: e.sc(&m.exposure, -10.0, 10.0),
                    highlight_recovery: e.s01(&m.highlight_recovery),
                    contrast: e.sc(&m.contrast, 0.0, 2.0),
                    midpoint: e.sc(&m.midpoint, 0.05, 0.95),
                    highlights: e.sc(&m.highlights, -1.0, 1.0),
                    shadows: e.sc(&m.shadows, -1.0, 1.0),
                    saturation: e.sc(&m.saturation, 0.0, 2.0),
                    lift,
                    gamma,
                    gain,
                    offset,
                    lift_saturation: e.sc(&m.lift_saturation, 0.0, 2.0),
                    gamma_saturation: e.sc(&m.gamma_saturation, 0.0, 2.0),
                    gain_saturation: e.sc(&m.gain_saturation, 0.0, 2.0),
                    hue_shift: e.resolve(&m.hue_shift) / 360.0,
                    vibrance: e.sc(&m.vibrance, -1.0, 1.0),
                    mix: e.s01(&m.mix),
                    hue_center: e.resolve(&m.hue_center) / 360.0,
                    hue_range: (e.resolve(&m.hue_range) / 360.0).clamp(0.0, 1.0),
                    luma_min: e.s01(&m.luma_min),
                    luma_max: e.s01(&m.luma_max),
                },
            ))
        }
        _ => Some(Operation::Pixel(
            crate::modifiers::pixel_effect(effect, e.evaluation, e.expressions)
                .ok_or("Unsupported raster modifier")?,
        )),
    };
    Ok(operation.map(|operation| Modifier {
        operation,
        alpha_mask,
    }))
}

#[cfg_attr(not(target_arch="wasm32"),cached::proc_macro::cached(
    max_size = 16,
    key = "(AssetSnapshot, Option<usize>)",
    convert = { (source.clone(), source.bound_reader_identity()) },
    sync_writes = "by_key",
    companions = false
))]
pub fn embedded_braw_lut(source: AssetSnapshot) -> Result<Option<Arc<CubeLut>>, String> {
    if !source
        .path()
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("braw"))
    {
        return Err("An embedded BRAW LUT requires a Blackmagic RAW clip".into());
    }
    #[cfg(target_arch = "wasm32")]
    if let Some(source) = source.asset().browser_media::<ika::video::Source>() {
        return source.embedded_lut();
    }
    source.verify_current()?;
    let mut reader = source.open_reader().map_err(|error| error.to_string())?;
    let lut = shrimply_render_core::read_braw_grading_lut(&mut reader)?;
    source.verify_current()?;
    Ok(lut.map(Arc::new))
}

pub fn embedded_braw_lut_for_grade(source: &Asset) -> Result<Option<Arc<CubeLut>>, String> {
    let source = source.snapshot()?;
    #[cfg(not(target_arch = "wasm32"))]
    if ika::video::braw_uses_sdk_sidecar(&source) {
        return Ok(None);
    }
    embedded_braw_lut(source)
}

/// Project-pixel parameters follow the preview render scale. Normalized
/// coordinates and export at native resolution remain unchanged.
pub fn scaled(mut effect: PixelEffect, scale: panko::Vec2) -> PixelEffect {
    use PixelEffect::*;
    let factor = scale.max_element();
    let radius = |r: &mut u32| {
        if *r > 0 {
            *r = (*r as f32 * factor).round().max(1.) as u32;
        }
    };
    match &mut effect {
        TransitionMask(mask) => {
            use crate::transition::VisualTransitionMaskKind as Kind;
            if !mask.normalized_center {
                mask.center *= scale;
            }
            if matches!(
                mask.kind,
                Kind::Dissolve | Kind::TriangularFold | Kind::StreakWipe | Kind::Grid
            ) {
                radius(&mut mask.grain_size);
            }
        }
        TransitionPixelate(block) => radius(block),
        PixelateMosaic {
            block_width,
            block_height,
        } => {
            for (side, scale) in [block_width, block_height]
                .into_iter()
                .zip(scale.to_array())
            {
                *side = (*side as f32 * scale).round().clamp(1., 512.) as u32;
            }
        }
        GaussianBlur {
            radius_x, radius_y, ..
        } => {
            *radius_x = (*radius_x as f32 * scale.x).round() as u32;
            *radius_y = (*radius_y as f32 * scale.y).round() as u32;
        }
        TransitionBlur(r)
        | Erode(r)
        | Dilate(r)
        | AlphaOutline { radius: r, .. }
        | Kuwahara { radius: r, .. }
        | GlowBloom { radius: r, .. }
        | DirectionalBlur { radius: r, .. }
        | Sharpen { radius: r, .. } => radius(r),
        DropShadow(p) => {
            p.offset *= scale;
            radius(&mut p.radius);
        }
        WaveRipple(p) => {
            p.amplitude *= factor;
            p.wavelength *= factor;
        }
        TurbulentDisplacement { amount, scale, .. } | DisplacementMap { amount, scale, .. } => {
            *amount *= factor;
            *scale *= factor;
        }
        ChromaticAberration(offsets) => {
            for (i, n) in offsets.iter_mut().enumerate() {
                *n *= scale[i % 2];
            }
        }
        ScanlinesCrt(p) => p.spacing *= scale.y,
        Halftone(p) => {
            p.size *= factor;
            p.channel_offset *= factor;
        }
        Diffraction { radius, .. } | ApertureBlur { radius, .. } => *radius *= factor,
        LightSweep { width, .. } => *width *= factor,
        Dots { size, .. } | FilmGrain { size, .. } => *size *= factor,
        _ => {}
    }
    effect
}

pub fn affine_matrix(transform: panko::Affine2) -> panko::Mat3 {
    panko::Mat3::from_cols(
        transform.matrix2.x_axis.extend(0.),
        transform.matrix2.y_axis.extend(0.),
        transform.translation.extend(1.),
    )
}

pub fn resample_passes(
    size: [u32; 2],
    grid: [u32; 2],
    method: VideoSampleMethod,
) -> [Nv12LayerParams; 2] {
    let pass = |input: [u32; 2], output: [u32; 2], sampling| {
        let mut params = rgba_params(
            input[0],
            input[1],
            output[0],
            crate::modifiers::math::sample_transform(input, output),
            1.,
            LayerBlendMode::Normal,
            sampling,
        );
        params.address_mode = TextureAddressMode::ClampToEdge;
        params
    };
    let downsample = if method == VideoSampleMethod::Nearest {
        VideoSampleMethod::Nearest
    } else {
        VideoSampleMethod::Bilinear
    };
    [pass(size, grid, downsample), pass(grid, size, method)]
}

pub fn resample_filter(
    size: [u32; 2],
    grid: [u32; 2],
    method: VideoSampleMethod,
) -> ika::compositing::compute::Filter {
    use ika::compositing::compute::Input;
    let [down, up] = resample_passes(size, grid, method);
    let mut filter = filters::spatial(grid, size, down);
    filter.size = size;
    filter.scratch_words =
        (grid[0] as usize * grid[1] as usize).div_ceil(size[0] as usize * size[1] as usize);
    let mut restore = filters::spatial(size, grid, up);
    for (steps, slot) in [
        (&mut filter.passes, Input::Target),
        (&mut restore.passes, Input::Source),
    ] {
        for input in steps.iter_mut().flat_map(|p| &mut p.inputs) {
            if *input == slot {
                *input = Input::Scratch;
            }
        }
    }
    filter.passes.extend(restore.passes);
    filter
}

fn pixel(effect: PixelEffect) -> Option<ika::compositing::PixelEffect> {
    use ika::compositing::PixelEffect;
    use shrimply_render_core::effects::PixelEffect as Effect;
    Some(match effect {
        Effect::TransitionPixelate(block) => PixelEffect::Mosaic([block; 2]),
        Effect::TransitionMask(mask) => PixelEffect::Transition(mask),
        Effect::PixelateMosaic {
            block_width,
            block_height,
        } => PixelEffect::Mosaic([block_width, block_height]),
        Effect::Mirror {
            horizontal,
            vertical,
        } => PixelEffect::Mirror {
            horizontal: horizontal != 0,
            vertical: vertical != 0,
        },
        Effect::LumaKey {
            threshold,
            softness,
            invert,
        } => PixelEffect::LumaKey {
            threshold,
            softness,
            invert,
        },
        Effect::ChromaKey(key) => PixelEffect::ChromaKey {
            key: key.key,
            similarity: key.similarity,
            softness: key.softness,
            spill: key.spill,
        },
        Effect::Vignette {
            amount,
            midpoint,
            softness,
        } => PixelEffect::Vignette {
            amount,
            midpoint,
            softness,
        },
        Effect::ColorCorrection(params) => PixelEffect::ColorCorrection(params),
        Effect::Invert(amount) => PixelEffect::Invert { amount },
        Effect::Posterize(levels) => PixelEffect::Posterize {
            levels: levels.round() as u32,
        },
        Effect::ChannelMixer(matrix) => {
            let matrix = matrix.transpose();
            PixelEffect::ChannelMixer {
                red: matrix.x_axis.to_array(),
                green: matrix.y_axis.to_array(),
                blue: matrix.z_axis.to_array(),
            }
        }
        Effect::ColorizeDuotone(colors) => PixelEffect::Duotone {
            shadow: colors.shadow,
            highlight: colors.highlight,
        },
        Effect::Threshold(params) => PixelEffect::Threshold {
            low: params.low,
            high: params.high,
            amount: params.threshold,
        },
        _ => return None,
    })
}

/// Enter a filter around a drawing. Restoring applies it to the resolved group,
/// so overlapping glyphs and paths share one filter input.
pub fn save_pixel_filter(
    canvas: &ika::gpu::canvas::Canvas,
    effect: PixelEffect,
    bounds: ika::draw::Rect,
) -> bool {
    use ika::{compositing::PixelEffect, gpu::scene::LayerEffect};
    if effect.is_identity() {
        return false;
    }
    let effect = scaled(effect, canvas.pixel_scale());
    match pixel(effect) {
        Some(
            p @ (PixelEffect::Transition(_)
            | PixelEffect::Mosaic(_)
            | PixelEffect::Mirror { .. }
            | PixelEffect::Vignette { .. }),
        ) => canvas.save_layer_in(bounds, LayerEffect::Pixel(p)),
        Some(p) => canvas.save_layer_with(1., LayerEffect::Pixel(p)),
        None => canvas.save_layer_with(
            1.,
            LayerEffect::Compute(filters::pixels(effect, canvas.size()).into()),
        ),
    }
    true
}
