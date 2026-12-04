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
    rasterize_region(
        paragraph,
        [ink.x(), ink.y(), ink.width(), ink.height()],
        color,
        |_| {},
    )
}

/// Rasterize a shaped paragraph into a trimmed target with caller-defined placement and clipping.
pub fn rasterize_region(
    paragraph: &pango::Layout,
    region: [i32; 4],
    color: [f32; 4],
    place: impl FnOnce(&cairo::Context),
) -> Result<Option<RasterizedText>, String> {
    draw_region(region, |cairo| {
        place(cairo);
        let [r, g, b, a] = color.map(f64::from);
        cairo.set_source_rgba(r, g, b, a);
        cairo.move_to(0., 0.);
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

#[cfg(feature = "catalog")]
pub(crate) enum GlyphInput<'a> {
    Text(&'a str),
    Glyph(cairo::Glyph),
}

#[cfg(feature = "catalog")]
mod faces {
    use cairo::{FontFace, freetype::Library};
    use parley::fontique::Blob;
    use shrimply_resource_pipeline::cache::Cache;
    use std::{cell::RefCell, rc::Rc};

    type FaceCache = Cache<(u64, u32), FontFace, Rc<FontFace>>;
    thread_local! {
        static FACES: RefCell<FaceCache> = RefCell::new(Cache::new(32 * 1024 * 1024, 12));
    }

    pub(super) fn get(font: &Blob<u8>, index: u32) -> Result<Rc<FontFace>, String> {
        FACES.with_borrow_mut(|cache| {
            let key = (font.id(), index);
            if let Some(face) = cache.get(&key) {
                return Ok(face);
            }
            let library = Library::init().map_err(|error| error.to_string())?;
            let data = font.as_ref();
            let face = library
                .new_memory_face(data.to_vec(), index as isize)
                .map_err(|error| error.to_string())?;
            let face = Rc::new(FontFace::create_from_ft(&face).map_err(|error| error.to_string())?);
            cache.insert(key, face.clone(), data.len());
            Ok(face)
        })
    }
}

#[cfg(feature = "catalog")]
pub(crate) fn exact(
    font: &parley::fontique::Blob<u8>,
    index: u32,
    size: f32,
    color: [f32; 4],
    input: GlyphInput<'_>,
) -> Result<Option<RasterizedText>, String> {
    let face = faces::get(font, index)?;
    let configure = |context: &cairo::Context| {
        context.set_font_face(&face);
        context.set_font_size(f64::from(size));
    };
    let measure = cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1)
        .map_err(|error| error.to_string())?;
    let context = cairo::Context::new(&measure).map_err(|error| error.to_string())?;
    configure(&context);
    let ink = match input {
        GlyphInput::Text(text) => context.text_extents(text),
        GlyphInput::Glyph(glyph) => context.glyph_extents(&[glyph]),
    }
    .map_err(|error| error.to_string())?;
    let x = ink.x_bearing().floor() as i32;
    let y = ink.y_bearing().floor() as i32;
    let width = (ink.x_bearing() + ink.width()).ceil() as i32 - x;
    let height = (ink.y_bearing() + ink.height()).ceil() as i32 - y;
    draw_region([x, y, width, height], |context| {
        configure(context);
        let [r, g, b, a] = color.map(f64::from);
        context.set_source_rgba(r, g, b, a);
        match input {
            GlyphInput::Text(text) => {
                context.move_to(0., 0.);
                context.show_text(text)
            }
            GlyphInput::Glyph(glyph) => context.show_glyphs(&[glyph]),
        }
        .map_err(|error| error.to_string())
    })
}

#[cfg(feature = "catalog")]
impl crate::portable::RasterGlyph<'_> {
    pub fn rasterize(&self, scale: f32, color: [f32; 4]) -> Result<Option<RasterizedText>, String> {
        exact(
            &self.font.data,
            self.font.index,
            self.size * scale,
            color,
            GlyphInput::Glyph(cairo::Glyph::new(self.id as _, 0., 0.)),
        )
    }
}
