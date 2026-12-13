//! Ordered raster state changes surrounding the shared pixel kernels.
use std::sync::Arc;

use crate::vector_modifiers::Eval;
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

impl<'a> ChainRequest<'a> {
    fn for_modifier(&self, modifier_index: usize) -> ModifierRequest<'a> {
        ModifierRequest {
            project: self.project,
            address: self.address,
            item: self.item,
            position: self.position,
            scope_positions: self.scope_positions,
            modifier_index,
            require_complete_assets: self.require_complete_assets,
        }
    }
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
    for index in plan(request.item)?.raster {
        if let Some(m) = modifier(
            request.for_modifier(index),
            evaluation,
            expressions,
            content_accurate,
        )? {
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
    let mut e = Eval {
        evaluation,
        expressions,
    };
    let operation =
        match &**effect {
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
                luminance: mask.mode.value_at(e.t())
                    == shrimply_visual_modifiers::mask::MaskMode::Luminance,
                invert: mask.invert,
            })),
            RasterModifierEffect::Cache(_) => Some(Operation::RasterBoundary),
            RasterModifierEffect::CornerPin(m) => Some(Operation::Pixel(
                crate::modifiers::corner_pin(m, e.evaluation, e.expressions)?,
            )),
            RasterModifierEffect::Transform(m) => Some(Operation::Transform(
                crate::vector_modifiers::transform(m, e.evaluation, e.expressions).composed(),
            )),
            RasterModifierEffect::Opacity(m) => Some(Operation::Opacity(e.s01(&m.opacity))),
            RasterModifierEffect::Sampling(m) => Some(Operation::Sampling(
                crate::generated::sampling(e.r(&m.method), content_accurate),
            )),
            RasterModifierEffect::TextureBounds(m) => {
                use shrimply_property_model::TextureAddressMode as Src;
                use shrimply_render_core::TextureAddressMode as Dst;
                Some(Operation::TextureBounds {
                    edges: [&m.edges.top, &m.edges.right, &m.edges.bottom, &m.edges.left]
                        .map(|v| e.s(v)),
                    address_mode: match m.address_mode.value_at(e.t()) {
                        Src::Transparent => Dst::Transparent,
                        Src::ClampToEdge => Dst::ClampToEdge,
                        Src::Repeat => Dst::Repeat,
                        Src::MirrorRepeat => Dst::MirrorRepeat,
                        Src::BlurredMirror => Dst::BlurredMirror,
                        Src::Stochastic => Dst::Stochastic,
                    },
                })
            }
            RasterModifierEffect::Crop(m) => {
                use shrimply_visual_modifiers::crop::CropModifier;
                let (pixels, edges) = match m {
                    CropModifier::Percentage(edges) => (false, edges),
                    CropModifier::Pixels(edges) => (true, edges),
                };
                let edges = [&edges.top, &edges.right, &edges.bottom, &edges.left].map(|v| e.s(v));
                Some(if pixels {
                    Operation::CropPixels(edges)
                } else {
                    Operation::CropPercentage(edges.map(|v| (v / 100.0).clamp(0.0, 0.999_99)))
                })
            }
            RasterModifierEffect::Dithering(m) => {
                use shrimply_render_core::{DitheringColorMode as DstC, DitheringPattern as DstP};
                use shrimply_visual_modifiers::dithering::{
                    DitheringColorMode as SrcC, DitheringPattern as SrcP,
                };
                Some(Operation::Dithering(Dithering {
                    pattern: match m.pattern.value_at(e.t()) {
                        SrcP::Bayer2x2 => DstP::Bayer2x2,
                        SrcP::Bayer4x4 => DstP::Bayer4x4,
                        SrcP::Bayer8x8 => DstP::Bayer8x8,
                    },
                    color_mode: match m.color_mode.value_at(e.t()) {
                        SrcC::Color => DstC::Color,
                        SrcC::Grayscale => DstC::Grayscale,
                        SrcC::Palette => DstC::Palette,
                    },
                    levels: e.sc(&m.levels, 2.0, 256.0),
                    amount: e.s01(&m.amount),
                    palette: m.palette.iter().map(|c| e.c(c).to_rgba_u32()).collect(),
                }))
            }
            RasterModifierEffect::ColorGrading(m) => {
                let (input_transfer, output_transfer, input_gamut, output_gamut, lut) =
                    if m.use_embedded_braw_lut {
                        (
                            Default::default(),
                            Default::default(),
                            Default::default(),
                            Default::default(),
                            embedded_braw_lut_for_grade(&request.item.file)
                                .ok()
                                .flatten(),
                        )
                    } else {
                        (
                            m.input_transfer,
                            m.output_transfer,
                            m.input_gamut,
                            m.output_gamut,
                            load_lut_cached(&m.lut_path).ok().flatten(),
                        )
                    };
                let lift = m.lift.each_ref().map(|v| e.sc(v, -1.0, 1.0));
                let gamma = m.gamma.each_ref().map(|v| e.sc(v, 0.1, 4.0));
                let gain = m.gain.each_ref().map(|v| e.sc(v, 0.0, 4.0));
                let offset = m.offset.each_ref().map(|v| e.sc(v, -1.0, 1.0));
                Some(Operation::ColorGrading(
                    shrimply_render_core::ColorGradingSpec {
                        input_transfer,
                        output_transfer,
                        input_gamut,
                        output_gamut,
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
                        hue_shift: e.s(&m.hue_shift) / 360.0,
                        vibrance: e.sc(&m.vibrance, -1.0, 1.0),
                        mix: e.s01(&m.mix),
                        hue_center: e.s(&m.hue_center) / 360.0,
                        hue_range: (e.s(&m.hue_range) / 360.0).clamp(0.0, 1.0),
                        luma_min: e.s01(&m.luma_min),
                        luma_max: e.s01(&m.luma_max),
                        lut,
                        lut_intensity: e.s01(&m.lut_intensity),
                        lut_before_grade: m.use_embedded_braw_lut || m.lut_before_grade,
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
