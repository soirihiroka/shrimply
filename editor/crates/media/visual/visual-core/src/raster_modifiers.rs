//! Ordered raster state changes surrounding the shared pixel kernels.
use std::sync::Arc;

use crate::modifiers::Eval;
use shrimply_asset::AssetSnapshot;
use shrimply_project_document::project::{ItemAddress, Project, Time, VideoItem};
use shrimply_project_evaluation::{TransformExpressionCache, VisualEvaluation};
pub use shrimply_render_core::load_lut_cached;
use shrimply_render_core::{CubeLut, VideoSampleMethod, effects::PixelEffect};
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};

pub enum Operation {
    Pixel(PixelEffect),
    Dithering(Dithering),
    ColorGrading(shrimply_render_core::ColorGradingSpec),
    Sam2Mask(crate::sam2::ResolvedMask),
    TransparentFillMask(crate::transparent_fill::ResolvedMask),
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

#[derive(Clone, Debug, Eq, PartialEq)]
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
    request: ChainRequest<'_>,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
    content_accurate: bool,
) -> Result<Vec<Modifier>, String> {
    let mut resolved = Vec::new();
    for modifier_index in plan(request.item)?.raster {
        let req = ModifierRequest {
            project: request.project,
            address: request.address,
            item: request.item,
            position: request.position,
            scope_positions: request.scope_positions,
            modifier_index,
            require_complete_assets: request.require_complete_assets,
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
    let operation = match &**effect {
        RasterModifierEffect::Sam2(_) => crate::sam2::resolve(
            request.project,
            request.address,
            request.item,
            request.position,
            modifier.id,
            request.modifier_index,
            request.require_complete_assets,
        )?
        .map(Operation::Sam2Mask),
        RasterModifierEffect::TransparentFill(_) => crate::transparent_fill::resolve(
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
            luminance: mask.mode.value_at(evaluation.local_time())
                == shrimply_visual_modifiers::mask::MaskMode::Luminance,
            invert: mask.invert,
        })),
        _ => operation(
            effect,
            &request.item.file,
            evaluation,
            expressions,
            content_accurate,
        )?,
    };
    Ok(operation.map(|operation| Modifier {
        operation,
        alpha_mask,
    }))
}

pub fn sampling(
    effect: &shrimply_visual_modifiers::sampling::SamplingModifier,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
    content_accurate: bool,
) -> VideoSampleMethod {
    crate::generated::sampling(
        shrimply_project_evaluation::resolve(&effect.method, evaluation, expressions),
        content_accurate,
    )
}

#[cached::proc_macro::cached(
    max_size = 16,
    key = "(AssetSnapshot, Option<usize>)",
    convert = { (source.clone(), source.bound_reader_identity()) },
    sync_writes = "by_key",
    companions = false
)]
pub fn embedded_braw_lut(source: AssetSnapshot) -> Result<Option<Arc<CubeLut>>, String> {
    if !source
        .path()
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("braw"))
    {
        return Err("An embedded BRAW LUT requires a Blackmagic RAW clip".into());
    }
    source.verify_current()?;
    let mut reader = source.open_reader().map_err(|error| error.to_string())?;
    let lut = shrimply_render_core::read_braw_grading_lut(&mut reader)?;
    source.verify_current()?;
    Ok(lut.map(Arc::new))
}

pub fn embedded_braw_lut_for_grade(
    source: &shrimply_asset::Asset,
) -> Result<Option<Arc<CubeLut>>, String> {
    let source = source.snapshot()?;
    if ika::video::braw_uses_sdk_sidecar(&source) {
        return Ok(None);
    }
    embedded_braw_lut(source)
}

fn operation(
    effect: &RasterModifierEffect,
    source: &shrimply_asset::Asset,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
    content_accurate: bool,
) -> Result<Option<Operation>, String> {
    let mut e = Eval {
        evaluation,
        expressions,
    };
    Ok(Some(match effect {
        RasterModifierEffect::Cache(_) => Operation::RasterBoundary,
        RasterModifierEffect::CornerPin(effect) => Operation::Pixel(crate::modifiers::corner_pin(
            effect,
            e.evaluation,
            e.expressions,
        )?),
        RasterModifierEffect::Transform(effect) => Operation::Transform(
            crate::vector_modifiers::transform(effect, e.evaluation, e.expressions).composed(),
        ),
        RasterModifierEffect::Opacity(effect) => Operation::Opacity(
            crate::vector_modifiers::opacity(effect, e.evaluation, e.expressions),
        ),
        RasterModifierEffect::Sampling(effect) => Operation::Sampling(sampling(
            effect,
            e.evaluation,
            e.expressions,
            content_accurate,
        )),
        RasterModifierEffect::TextureBounds(effect) => {
            use shrimply_property_model::TextureAddressMode as Src;
            use shrimply_render_core::TextureAddressMode as Dst;
            Operation::TextureBounds {
                edges: [
                    &effect.edges.top,
                    &effect.edges.right,
                    &effect.edges.bottom,
                    &effect.edges.left,
                ]
                .map(|v| e.s(v)),
                address_mode: match effect.address_mode.value_at(e.t()) {
                    Src::Transparent => Dst::Transparent,
                    Src::ClampToEdge => Dst::ClampToEdge,
                    Src::Repeat => Dst::Repeat,
                    Src::MirrorRepeat => Dst::MirrorRepeat,
                    Src::BlurredMirror => Dst::BlurredMirror,
                    Src::Stochastic => Dst::Stochastic,
                },
            }
        }
        RasterModifierEffect::Crop(effect) => {
            let (pixels, edges) = match effect {
                shrimply_visual_modifiers::crop::CropModifier::Percentage(edges) => (false, edges),
                shrimply_visual_modifiers::crop::CropModifier::Pixels(edges) => (true, edges),
            };
            let edges = [&edges.top, &edges.right, &edges.bottom, &edges.left].map(|v| e.s(v));
            if pixels {
                Operation::CropPixels(edges)
            } else {
                Operation::CropPercentage(edges.map(|value| (value / 100.0).clamp(0.0, 0.999_99)))
            }
        }
        RasterModifierEffect::Dithering(effect) => {
            use shrimply_render_core::{DitheringColorMode as DstC, DitheringPattern as DstP};
            use shrimply_visual_modifiers::dithering::{
                DitheringColorMode as SrcC, DitheringPattern as SrcP,
            };
            Operation::Dithering(Dithering {
                pattern: match effect.pattern.value_at(e.t()) {
                    SrcP::Bayer2x2 => DstP::Bayer2x2,
                    SrcP::Bayer4x4 => DstP::Bayer4x4,
                    SrcP::Bayer8x8 => DstP::Bayer8x8,
                },
                color_mode: match effect.color_mode.value_at(e.t()) {
                    SrcC::Color => DstC::Color,
                    SrcC::Grayscale => DstC::Grayscale,
                    SrcC::Palette => DstC::Palette,
                },
                levels: e.sc(&effect.levels, 2.0, 256.0),
                amount: e.sc(&effect.amount, 0.0, 1.0),
                palette: effect
                    .palette
                    .iter()
                    .map(|color| e.c(color).to_rgba_u32())
                    .collect(),
            })
        }
        RasterModifierEffect::ColorGrading(effect) => {
            let (input_transfer, output_transfer, input_gamut, output_gamut, lut) =
                if effect.use_embedded_braw_lut {
                    (
                        Default::default(),
                        Default::default(),
                        Default::default(),
                        Default::default(),
                        embedded_braw_lut_for_grade(source).ok().flatten(),
                    )
                } else {
                    (
                        effect.input_transfer,
                        effect.output_transfer,
                        effect.input_gamut,
                        effect.output_gamut,
                        load_lut_cached(&effect.lut_path).ok().flatten(),
                    )
                };
            let rgb = |e: &mut Eval<'_, '_>, values: &[_; 3], min: f32, max: f32| {
                values.each_ref().map(|v| e.sc(v, min, max))
            };
            let lift = rgb(&mut e, &effect.lift, -1.0, 1.0);
            let gamma = rgb(&mut e, &effect.gamma, 0.1, 4.0);
            let gain = rgb(&mut e, &effect.gain, 0.0, 4.0);
            let offset = rgb(&mut e, &effect.offset, -1.0, 1.0);
            Operation::ColorGrading(shrimply_render_core::ColorGradingSpec {
                input_transfer,
                output_transfer,
                input_gamut,
                output_gamut,
                kelvin: e.sc(&effect.kelvin, 2000.0, 15000.0),
                tint: e.sc(&effect.tint, -100.0, 100.0),
                exposure: e.sc(&effect.exposure, -10.0, 10.0),
                highlight_recovery: e.sc(&effect.highlight_recovery, 0.0, 1.0),
                contrast: e.sc(&effect.contrast, 0.0, 2.0),
                midpoint: e.sc(&effect.midpoint, 0.05, 0.95),
                highlights: e.sc(&effect.highlights, -1.0, 1.0),
                shadows: e.sc(&effect.shadows, -1.0, 1.0),
                saturation: e.sc(&effect.saturation, 0.0, 2.0),
                lift,
                gamma,
                gain,
                offset,
                hue_shift: e.s(&effect.hue_shift) / 360.0,
                vibrance: e.sc(&effect.vibrance, -1.0, 1.0),
                mix: e.sc(&effect.mix, 0.0, 1.0),
                hue_center: e.s(&effect.hue_center) / 360.0,
                hue_range: (e.s(&effect.hue_range) / 360.0).clamp(0.0, 1.0),
                luma_min: e.sc(&effect.luma_min, 0.0, 1.0),
                luma_max: e.sc(&effect.luma_max, 0.0, 1.0),
                lut,
                lut_intensity: e.sc(&effect.lut_intensity, 0.0, 1.0),
                lut_before_grade: effect.use_embedded_braw_lut || effect.lut_before_grade,
            })
        }
        _ => {
            return Ok(
                crate::modifiers::pixel_effect(effect, e.evaluation, e.expressions)
                    .map(Operation::Pixel),
            );
        }
    }))
}
