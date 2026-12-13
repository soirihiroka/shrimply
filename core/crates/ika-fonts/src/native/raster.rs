/// Tightly packed premultiplied RGBA, positioned relative to a paragraph's top left.
pub struct RasterizedText {
    pub origin: [i32; 2],
    pub size: [u32; 2],
    pub pixels: Vec<u8>,
}

/// Rasterize a shaped paragraph into a trimmed target with caller-defined placement and clipping.
pub fn rasterize_region(
    paragraph: &pango::Layout,
    region: [i32; 4],
    color: [f32; 4],
    place: impl FnOnce(&cairo::Context),
) -> Result<Option<RasterizedText>, String> {
    draw_region(region, color, |cairo| {
        place(cairo);
        cairo.move_to(0., 0.);
        pangocairo::functions::show_layout(cairo, paragraph);
        cairo.status().map_err(|e| e.to_string())
    })
}

fn draw_region(
    [x, y, width, height]: [i32; 4],
    color: [f32; 4],
    draw: impl FnOnce(&cairo::Context) -> Result<(), String>,
) -> Result<Option<RasterizedText>, String> {
    if width <= 0 || height <= 0 {
        return Ok(None);
    }
    let size = [width as u32, height as u32];
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height)
        .map_err(|e| e.to_string())?;
    let cairo = cairo::Context::new(&surface).map_err(|e| e.to_string())?;
    cairo.translate(-f64::from(x), -f64::from(y));
    let [r, g, b, a] = color.map(f64::from);
    cairo.set_source_rgba(r, g, b, a);
    draw(&cairo)?;
    drop(cairo);
    surface.flush();
    let stride = surface.stride() as usize;
    let mut pixels = Vec::with_capacity(size[0] as usize * size[1] as usize * 4);
    surface
        .with_data(|data| {
            for row in data.chunks_exact(stride) {
                for pixel in row.as_chunks::<4>().0.iter().take(size[0] as usize) {
                    let [a, r, g, b] = u32::from_ne_bytes(*pixel).to_be_bytes();
                    pixels.extend_from_slice(&[r, g, b, a]);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Some(RasterizedText {
        origin: [x, y],
        size,
        pixels,
    }))
}

#[cfg(feature = "catalog")]
impl crate::portable::RasterGlyph<'_> {
    pub fn rasterize(&self, scale: f32, color: [f32; 4]) -> Result<Option<RasterizedText>, String> {
        use cairo::{FontFace, freetype::Library};
        use shrimply_resource_pipeline::cache::Cache;
        use std::{cell::RefCell, rc::Rc};

        thread_local! {
            static FACES: RefCell<Cache<(u64, u32), FontFace, Rc<FontFace>>> =
                RefCell::new(Cache::new(32 * 1024 * 1024, 12));
        }

        let face = FACES.with_borrow_mut(|cache| {
            let key = (self.font.data.id(), self.font.index);
            if let Some(face) = cache.get(&key) {
                return Ok::<_, String>(face);
            }
            let library = Library::init().map_err(|e| e.to_string())?;
            let data = self.font.data.as_ref();
            let ft = library
                .new_memory_face(data.to_vec(), self.font.index as isize)
                .map_err(|e| e.to_string())?;
            let face = Rc::new(FontFace::create_from_ft(&ft).map_err(|e| e.to_string())?);
            cache.insert(key, face.clone(), data.len());
            Ok(face)
        })?;
        let glyph = cairo::Glyph::new(self.id as _, 0., 0.);
        let size = f64::from(self.size * scale);
        let measure =
            cairo::ImageSurface::create(cairo::Format::ARgb32, 1, 1).map_err(|e| e.to_string())?;
        let ctx = cairo::Context::new(&measure).map_err(|e| e.to_string())?;
        ctx.set_font_face(&face);
        ctx.set_font_size(size);
        let ink = ctx.glyph_extents(&[glyph]).map_err(|e| e.to_string())?;
        let x = ink.x_bearing().floor() as i32;
        let y = ink.y_bearing().floor() as i32;
        let w = (ink.x_bearing() + ink.width()).ceil() as i32 - x;
        let h = (ink.y_bearing() + ink.height()).ceil() as i32 - y;
        draw_region([x, y, w, h], color, |ctx| {
            ctx.set_font_face(&face);
            ctx.set_font_size(size);
            ctx.show_glyphs(&[glyph]).map_err(|e| e.to_string())
        })
    }
}
