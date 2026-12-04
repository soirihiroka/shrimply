//! Environment maps retain linear light, including HDR samples greater than one.
use super::Render3dError;
use panko::Color;
use shrimply_asset::Asset;
use shrimply_drawing::media;
use std::path::Path;

const MAX_ENVIRONMENT_EDGE: u32 = 2048;

pub struct DecodedEnvironment {
    pub pixels: Vec<Color>,
    pub width: u32,
    pub height: u32,
}

pub fn load_environment(path: impl AsRef<Path>) -> Result<DecodedEnvironment, Render3dError> {
    let bytes = Asset::new(path.as_ref())
        .snapshot()
        .and_then(|source| source.read_bounded(media::MAX_SOURCE_BYTES))
        .map_err(Render3dError::message)?;
    let image = media::prepare(&bytes).map_err(Render3dError::message)?;
    let raster = image
        .thumbnail(MAX_ENVIRONMENT_EDGE)
        .map_err(Render3dError::message)?;
    let [width, height] = raster.size();
    let rgba = raster.linear_rgba().map_err(Render3dError::message)?;
    let pixels = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&[r, g, b, _]| Color::from_rgb(r, g, b))
        .collect();
    Ok(DecodedEnvironment {
        width,
        height,
        pixels,
    })
}
