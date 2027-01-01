//! Frame selection and mask parameters shared by every rendering backend.
use shrimply_project_document::project::{ItemAddress, Project, Time, VideoItem};
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};
use std::sync::Arc;
use uuid::Uuid;

pub struct Sam2Mask {
    #[cfg(not(target_arch = "wasm32"))]
    pub target: crate::sam2::analysis::AnalysisTarget,
    pub modifier_id: Uuid,
    pub cache_key: String,
    pub frame: i64,
    pub threshold: f32,
    pub softness: f32,
    pub invert: bool,
    pub mask: Option<Arc<[i8]>>,
}

pub fn sam2(
    project: &Project,
    address: &ItemAddress,
    item: &VideoItem,
    position: Time,
    modifier_id: Uuid,
    modifier_index: usize,
    require_mask: bool,
) -> Result<Option<Sam2Mask>, String> {
    let modifier = item
        .modifiers
        .get(modifier_index)
        .ok_or("SAM2 modifier no longer exists")?;
    let ModifierEffect::Raster(effect) = &modifier.effect else {
        return Ok(None);
    };
    let RasterModifierEffect::Sam2(modifier) = &**effect else {
        return Ok(None);
    };
    if modifier.points.is_empty() && modifier.box_prompt.is_none() {
        return Ok(None);
    }
    let frame = panko_core::frame_index(position, project.fps)
        .ok_or("project frame rate must be positive for SAM2 video tracking")?;
    let frame_position = panko_core::time_from_frame(frame as u64, project.fps)
        .ok_or("project frame rate must be positive for SAM2 video tracking")?;
    let timing_item = project.video_item(address).unwrap_or(item);
    let prompt_time =
        shrimply_project_document::project::generated_item_time(timing_item, frame_position)
            .unwrap_or(Time::ZERO);
    #[cfg(not(target_arch = "wasm32"))]
    let (cache_key, mask) = {
        let key = crate::sam2::cache_key(project, address, modifier_id, modifier_index, modifier)?;
        let mask = crate::sam2::Sam2MaskCache::shared().get(&key, frame);
        (key, mask)
    };
    #[cfg(target_arch = "wasm32")]
    let (cache_key, mask) =
        crate::imported_masks::lookup(project, address, modifier_id, frame, |a| &a.sam2)?;

    if mask.is_none() && require_mask {
        return Err("Segment Anything 2 mask is unavailable; analyze it again".into());
    }
    Ok(Some(Sam2Mask {
        #[cfg(not(target_arch = "wasm32"))]
        target: crate::sam2::analysis::AnalysisTarget {
            address: address.clone(),
            modifier_id,
        },
        modifier_id,
        cache_key,
        frame,
        threshold: modifier.threshold.value_at(prompt_time),
        softness: modifier.softness.value_at(prompt_time).max(0.0),
        invert: modifier.invert,
        mask,
    }))
}

pub const MASK_SIZE: u32 = 256;
pub const MASK_LOGIT_QUANTIZATION_SCALE: f32 = 16.0;
pub(crate) const MASK_CACHE_VERSION: i64 = 6;
pub(crate) const FILL_CACHE_VERSION: i64 = 3;
pub struct FillMask {
    pub cache_key: String,
    pub frame: i64,
    pub mask: Option<Arc<[u8]>>,
}

pub fn transparent_fill(
    project: &Project,
    address: &ItemAddress,
    item: &VideoItem,
    modifier_id: Uuid,
    modifier_index: usize,
    position: Time,
    require_mask: bool,
) -> Result<Option<FillMask>, String> {
    let modifier = item
        .modifiers
        .get(modifier_index)
        .ok_or("transparent fill modifier no longer exists")?;
    let ModifierEffect::Raster(effect) = &modifier.effect else {
        return Ok(None);
    };
    let RasterModifierEffect::TransparentFill(fill) = &**effect else {
        return Ok(None);
    };
    if fill.points.is_empty() {
        return Ok(None);
    }
    let frame = panko_core::frame_index(position, project.fps)
        .ok_or("project frame rate must be positive for transparent fill")?;
    let (width, height) = (project.canvas_size.width, project.canvas_size.height);
    #[cfg(not(target_arch = "wasm32"))]
    let (cache_key, mask) = {
        let source_index = project
            .video_item(address)
            .and_then(|source| source.modifiers.iter().position(|m| m.id == modifier_id))
            .ok_or("transparent fill modifier source no longer exists")?;
        let render_project =
            crate::modifier_input::render_input_project(project, address, source_index)?;
        let cache_key = crate::transparent_fill::analysis_cache_key(
            &render_project,
            address,
            modifier_id,
            fill.prompt_signature(),
        );
        let mask = crate::transparent_fill::TransparentFillMaskCache::shared()
            .get(&cache_key, frame, width, height)?;
        (cache_key, mask)
    };
    #[cfg(target_arch = "wasm32")]
    let (cache_key, mask) =
        crate::imported_masks::lookup(project, address, modifier_id, frame, |a| &a.fill)?;
    if mask.is_none() && require_mask {
        return Err(format!(
            "transparent fill mask for project frame {frame} at {width}x{height} is unavailable; analyze it again"
        ));
    }
    Ok(Some(FillMask {
        cache_key,
        frame,
        mask,
    }))
}

pub(crate) fn packed_mask_len(width: u32, height: u32) -> usize {
    (width as usize).div_ceil(8).saturating_mul(height as usize)
}

pub(crate) fn decode_mask(encoded: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(encoded))
        .read_info()
        .map_err(|e| format!("decode transparent fill mask PNG header: {e}"))?;
    if reader.info().width != width
        || reader.info().height != height
        || reader.info().bit_depth != png::BitDepth::One
        || reader.info().color_type != png::ColorType::Grayscale
    {
        return Err("transparent fill mask PNG does not match the frame".into());
    }
    let mut mask = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or("transparent fill mask PNG is too large")?
    ];
    let info = reader
        .next_frame(&mut mask)
        .map_err(|e| format!("decode transparent fill mask PNG: {e}"))?;
    if info.width != width
        || info.height != height
        || info.color_type != png::ColorType::Grayscale
        || info.bit_depth != png::BitDepth::One
    {
        return Err("transparent fill mask PNG format does not match the frame".into());
    }
    mask.truncate(info.buffer_size());
    if mask.len() != packed_mask_len(width, height) {
        return Err("transparent fill mask PNG has invalid packed row data".into());
    }
    Ok(mask)
}
