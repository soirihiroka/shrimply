use crate::modifier_input::rgba_byte_len;
use shrimply_project_document::project::{VideoItem, VideoItemContent};
use shrimply_visual_modifiers::{
    ModifierEffect,
    vectorize::{
        MAX_ANGLE_DEGREES, MAX_BINARY_THRESHOLD, MAX_COLOR_PRECISION, MAX_GRADIENT_STEP,
        MAX_ITERATIONS, MAX_PATH_PRECISION, MAX_SEGMENT_LENGTH, MAX_SPECKLE_SIZE,
        MIN_COLOR_PRECISION, MIN_SEGMENT_LENGTH, VectorizeColorMode, VectorizeHierarchy,
        VectorizeModifier, VectorizePathMode,
    },
};

#[derive(Clone, Debug)]
pub struct Plan {
    modifier: VectorizeModifier,
}

impl Plan {
    pub fn modifier_for_item(item: &VideoItem) -> Option<&VectorizeModifier> {
        if !matches!(item.content, VideoItemContent::Image) {
            return None;
        }
        item.modifiers
            .iter()
            .find(|m| m.enabled)
            .and_then(|m| match &m.effect {
                ModifierEffect::Vectorize(v) => Some(v),
                _ => None,
            })
    }

    pub fn new(modifier: VectorizeModifier, _source_cache_key: &str) -> Result<Self, String> {
        Ok(Self { modifier })
    }

    pub fn vectorize_rgba(
        &self,
        mut pixels: Vec<u8>,
        width: u32,
        height: u32,
    ) -> Result<Output, String> {
        if width == 0 || height == 0 {
            return Err("Vectorize source dimensions must be non-zero".into());
        }
        let expected = rgba_byte_len(width, height)?;
        if pixels.len() != expected {
            return Err(format!(
                "Vectorize requires tightly packed RGBA pixels: expected {expected} bytes, received {}",
                pixels.len()
            ));
        }
        let m = &self.modifier;
        if m.color_mode == VectorizeColorMode::BlackAndWhite {
            let threshold = m.binary_threshold.min(MAX_BINARY_THRESHOLD) as u8;
            for pixel in pixels.as_chunks_mut::<4>().0 {
                let value = if pixel[3] == 0
                    || panko::Color::<u8>::from([pixel[0], pixel[1], pixel[2]]).rec709_luma()
                        >= threshold
                {
                    u8::MAX
                } else {
                    u8::MIN
                };
                pixel[..3].fill(value);
            }
        }
        let config = vtracer::Config {
            clustering: match m.color_mode {
                VectorizeColorMode::Color => vtracer::Clustering::ColorCluster,
                VectorizeColorMode::BlackAndWhite => vtracer::Clustering::Binary,
            },
            hierarchical: match m.hierarchy {
                VectorizeHierarchy::Stacked => vtracer::Hierarchical::Stacked,
                VectorizeHierarchy::Cutout => vtracer::Hierarchical::Cutout,
            },
            filter_speckle: m.speckle_size.min(MAX_SPECKLE_SIZE) as usize,
            color_precision: m
                .color_precision
                .clamp(MIN_COLOR_PRECISION, MAX_COLOR_PRECISION)
                as i32,
            layer_difference: m.gradient_step.min(MAX_GRADIENT_STEP) as i32,
            mode: match m.path_mode {
                VectorizePathMode::Pixel => vtracer::FitMode::Pixel,
                VectorizePathMode::Polygon => vtracer::FitMode::Polygon,
                VectorizePathMode::Spline => vtracer::FitMode::Spline,
            },
            corner_threshold: m.corner_threshold_degrees.min(MAX_ANGLE_DEGREES) as i32,
            length_threshold: m
                .segment_length
                .clamp(MIN_SEGMENT_LENGTH, MAX_SEGMENT_LENGTH) as f64,
            max_iterations: m.max_iterations.min(MAX_ITERATIONS) as usize,
            splice_threshold: m.splice_threshold_degrees.min(MAX_ANGLE_DEGREES) as i32,
            path_precision: Some(m.path_precision.min(MAX_PATH_PRECISION)),
            ..vtracer::Config::default()
        };
        let image = vtracer::ColorImage {
            pixels,
            width: width as usize,
            height: height as usize,
        };
        let svg = config
            .build()
            .and_then(|pipeline| pipeline.to_svg(&image))
            .map_err(|e| format!("could not vectorize image: {e}"))?;
        Ok(Output { svg, width, height })
    }
}

pub struct Output {
    pub svg: String,
    pub width: u32,
    pub height: u32,
}
