//! GPU textures for Rust-decoded embedded font glyphs.
use crate::{
    fonts::portable::{BitmapData, BitmapGlyph},
    gpu::canvas::Bitmap,
};
use panko::Color;

pub fn glyph_bitmap(glyph: BitmapGlyph<'_>, color: Color) -> Result<Bitmap, String> {
    let size = [glyph.width, glyph.height];
    match glyph.data {
        BitmapData::Png(bytes) => {
            let raster = crate::image::decode_png(bytes, 1024 * 1024)?;
            Bitmap::new(raster.size(), raster.rgba8()?)
        }
        BitmapData::Bgra(bytes) => {
            let mut rgba = bytes.to_vec();
            for pixel in rgba.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
            Bitmap::from_premultiplied(size, rgba)
        }
        BitmapData::Mask(mask) => {
            let [r, g, b] = color
                .to_rgb_array()
                .map(|value| (value * 255.0).round() as u8);
            let alpha = mask
                .decode(size[0], size[1])
                .map_err(|error| format!("font bitmap: {error:?}"))?;
            let rgba = alpha
                .into_iter()
                .flat_map(|alpha| [r, g, b, alpha])
                .collect::<Vec<_>>();
            Bitmap::new(size, rgba)
        }
    }
}
