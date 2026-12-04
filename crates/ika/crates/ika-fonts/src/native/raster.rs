/// Tightly packed premultiplied RGBA, positioned relative to a paragraph's top left.
pub struct RasterizedText {
    pub origin: [i32; 2],
    pub size: [u32; 2],
    pub pixels: Vec<u8>,
}

/// Rasterize a shaped paragraph when the font includes non-outline glyphs.
pub fn rasterize(
    paragraph: &pango::Layout,
    color: [f32; 4],
) -> Result<Option<RasterizedText>, String> {
    let (ink, _) = paragraph.pixel_extents();
    draw_region([ink.x(), ink.y(), ink.width(), ink.height()], |cairo| {
        let [r, g, b, a] = color.map(f64::from);
        cairo.set_source_rgba(r, g, b, a);
        pangocairo::functions::show_layout(cairo, paragraph);
        cairo.status().map_err(|error| error.to_string())
    })
}

pub(crate) fn draw_region(
    [x, y, width, height]: [i32; 4],
    draw: impl FnOnce(&cairo::Context) -> Result<(), String>,
) -> Result<Option<RasterizedText>, String> {
    if width <= 0 || height <= 0 {
        return Ok(None);
    }
    let size = [width as u32, height as u32];
    let mut pixels = Vec::new();
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)
        .map_err(|error| error.to_string())?;
    let cairo = cairo::Context::new(&surface).map_err(|error| error.to_string())?;
    cairo.translate(-f64::from(x), -f64::from(y));
    draw(&cairo)?;
    drop(cairo);
    surface.flush();
    let stride = surface.stride() as usize;
    surface
        .with_data(|data| {
            pixels.reserve(size[0] as usize * size[1] as usize * 4);
            for row in data.chunks_exact(stride) {
                for pixel in row.as_chunks::<4>().0.iter().take(size[0] as usize) {
                    let [a, r, g, b] = u32::from_ne_bytes(*pixel).to_be_bytes();
                    pixels.extend_from_slice(&[r, g, b, a]);
                }
            }
        })
        .map_err(|error| error.to_string())?;
    Ok(Some(RasterizedText {
        origin: [x, y],
        size,
        pixels,
    }))
}
