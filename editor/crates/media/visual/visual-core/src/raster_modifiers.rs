//! Ordered raster state changes surrounding the shared pixel kernels.
use std::sync::Arc;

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
    ColorGrading(shrimply_render_core::ColorGradingSpec),
    Lut(shrimply_render_core::LutSpec),
    Sam2Mask(crate::masks::Sam2Mask),
    TransparentFillMask(crate::masks::FillMask),
    Mask(ExternalMask),
    Transform(panko_geometry::ComposedTransform2D),
    Opacity(f32),
    Sampling(VideoSampleMethod),
    TextureBounds {
        edges: [f32; 4],
        address_mode: shrimply_render_core::TextureAddressMode,
    },
    CropPercentage([f32; 4]),
    CropPixels([f32; 4]),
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
    /// Convert this operation into a fused [`PointOp`] if it only reads pixel `(x, y)`.
    pub fn point_op(&self, pixel_scale: Option<panko::Vec2>) -> Option<PointOp> {
        match self {
            Self::ColorSpaceTransform(e) => Some(PointOp::Cst(*e)),
            Self::ColorGrading(e) => Some(PointOp::ColorGrading(*e)),
            Self::Lut(e) => Some(PointOp::Lut(e.clone())),
            Self::Pixel(effect) => {
                let effect = pixel_scale.map_or(*effect, |scale| scaled(*effect, scale));
                PointOp::from_pixel(effect)
            }
            _ => None,
        }
    }

    pub fn apply_spatial(&self, state: &mut shrimply_render_core::effects::SpatialState) -> bool {
        match self {
            Self::Transform(transform) => state.transform = transform.matrix * state.transform,
            Self::Opacity(opacity) => state.parameters.opacity *= opacity,
            Self::Sampling(method) => state.parameters.sample_method = *method,
            Self::TextureBounds {
                edges,
                address_mode,
            } => {
                for (current, added) in state.texture_edges.iter_mut().zip(edges) {
                    *current += added;
                }
                state.parameters.address_mode = *address_mode;
            }
            Self::CropPercentage(crop) => {
                (state.modifier_crop, state.modifier_crop_pixels) =
                    shrimply_render_core::math::compose_fractional_crop(
                        state.modifier_crop,
                        state.modifier_crop_pixels,
                        *crop,
                    );
            }
            Self::CropPixels(crop) => {
                for (current, added) in state.modifier_crop_pixels.iter_mut().zip(crop) {
                    *current += added.max(0.0);
                }
            }
            Self::RasterBoundary => {}
            _ => return false,
        }
        true
    }
}

pub struct ExternalMask {
    pub source: Option<ExternalDependency>,
    pub luminance: bool,
    pub invert: bool,
}

#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub struct ExternalDependency {
    pub address: ItemAddress,
    pub scope_positions: Vec<Time>,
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

pub struct ModifierRequest<'a> {
    pub project: &'a Project,
    pub address: &'a ItemAddress,
    pub item: &'a VideoItem,
    pub position: Time,
    pub scope_positions: &'a [Time],
    pub modifier_index: usize,
    pub require_complete_assets: bool,
}

pub struct ChainRequest<'a> {
    pub project: &'a Project,
    pub address: &'a ItemAddress,
    pub item: &'a VideoItem,
    pub position: Time,
    pub scope_positions: &'a [Time],
    pub require_complete_assets: bool,
}

/// Rasterization can override the sampling method for the entire source.
pub fn source_sampling(
    item: &VideoItem,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> VideoSampleMethod {
    let method = item.modifiers.iter().find_map(|modifier| {
        if modifier.enabled
            && let ModifierEffect::Rasterize(effect) = &modifier.effect
        {
            Some(&effect.sample_method)
        } else {
            None
        }
    });
    shrimply_project_evaluation::resolve(
        method.unwrap_or(&item.sample_method),
        evaluation,
        expressions,
    )
}

pub struct ModifierPlan {
    pub source: Vec<usize>,
    pub raster: Vec<usize>,
}

pub fn plan(item: &VideoItem) -> Result<ModifierPlan, String> {
    item.modifier_output_state()?;
    let (mut source, mut raster) = (Vec::new(), Vec::new());
    for (index, modifier) in item.modifiers.iter().enumerate() {
        if modifier.enabled {
            match &modifier.effect {
                ModifierEffect::Raster(_) => raster.push(index),
                _ => source.push(index),
            }
        }
    }
    Ok(ModifierPlan { source, raster })
}

pub fn after_source(
    r: ChainRequest<'_>,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
    content_accurate: bool,
) -> Result<Vec<Modifier>, String> {
    let mut resolved = Vec::new();
    for modifier_index in plan(r.item)?.raster {
        let req = ModifierRequest {
            project: r.project,
            address: r.address,
            item: r.item,
            position: r.position,
            scope_positions: r.scope_positions,
            modifier_index,
            require_complete_assets: r.require_complete_assets,
        };
        if let Some(m) = modifier(req, evaluation, expressions, content_accurate)? {
            resolved.push(m);
        }
    }
    Ok(resolved)
}

pub fn external_dependencies(request: ChainRequest<'_>) -> Result<Vec<ExternalDependency>, String> {
    let mut dependencies = Vec::new();
    for index in plan(request.item)?.raster {
        if let ModifierEffect::Raster(effect) = &request.item.modifiers[index].effect
            && let RasterModifierEffect::Mask(mask) = &**effect
            && let Some(source) = external_mask_source(
                request.project,
                request.address,
                request.scope_positions,
                mask.item_id,
            )
            && !dependencies.contains(&source)
        {
            dependencies.push(source);
        }
    }
    Ok(dependencies)
}

fn external_mask_source(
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
        address: ItemAddress::Video {
            sequence_path: address.sequence_path().to_vec(),
            track_id: active.track_id,
            item_id,
        },
        scope_positions: scope_positions.to_vec(),
    })
}

pub fn modifier(
    request: ModifierRequest<'_>,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
    content_accurate: bool,
) -> Result<Option<Modifier>, String> {
    let modifier = request
        .item
        .modifiers
        .get(request.modifier_index)
        .ok_or("visual modifier no longer exists")?;
    let effect = match &modifier.effect {
        ModifierEffect::Raster(effect) => effect,
        ModifierEffect::Rasterize(_) => {
            return Ok(Some(Modifier {
                operation: Operation::RasterBoundary,
                alpha_mask: None,
            }));
        }
        _ => return Ok(None),
    };
    let alpha_mask = modifier
        .alpha_mask
        .as_ref()
        .filter(|mask| mask.enabled)
        .map(|mask| crate::alpha_mask::resolve(mask, evaluation, expressions));
    let mut e = Eval::new(evaluation, expressions);
    macro_rules! map_enum {
        ($v:expr, $s:path => $d:path { $($k:ident),+ }) => {
            match $v { $(<$s>::$k => <$d>::$k,)+ }
        };
    }
    let operation = match &**effect {
        RasterModifierEffect::Sam2(_) => crate::masks::sam2(
            request.project,
            request.address,
            request.item,
            request.position,
            modifier.id,
            request.modifier_index,
            request.require_complete_assets,
        )?
        .map(Operation::Sam2Mask),
        RasterModifierEffect::TransparentFill(_) => crate::masks::transparent_fill(
            request.project,
            request.address,
            request.item,
            modifier.id,
            request.modifier_index,
            request.position,
            request.require_complete_assets,
        )?
        .map(Operation::TransparentFillMask),
        RasterModifierEffect::Mask(mask) => Some(Operation::Mask(ExternalMask {
            source: external_mask_source(
                request.project,
                request.address,
                request.scope_positions,
                mask.item_id,
            ),
            luminance: e.resolve(&mask.mode)
                == shrimply_visual_modifiers::mask::MaskMode::Luminance,
            invert: mask.invert,
        })),
        RasterModifierEffect::Cache(_) => Some(Operation::RasterBoundary),
        RasterModifierEffect::CornerPin(m) => Some(Operation::Pixel(crate::modifiers::corner_pin(
            m,
            e.evaluation,
            e.expressions,
        )?)),
        RasterModifierEffect::Transform(m) => Some(Operation::Transform(
            shrimply_project_evaluation::resolve_transform(
                &m.transform,
                e.evaluation,
                e.expressions,
            )
            .composed(),
        )),
        RasterModifierEffect::Opacity(m) => Some(Operation::Opacity(e.s01(&m.opacity))),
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
        _ => crate::modifiers::pixel_effect(effect, e.evaluation, e.expressions)
            .map(Operation::Pixel),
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
        DisplacementMap { amount, scale, .. } => {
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
        FilmGrain { size, .. } => *size *= factor,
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
