//! Bounded still-media preparation shared by native renderers and editors.

use ika_image::{PixelData, Raster, RgbProfile, codecs::validate_size};
use shrimply_resource_pipeline::{cache::Cache, fingerprint::digest};
use skia_safe::{
    AlphaType, ColorSpace, ColorType, ConditionallySend, FontMgr, ImageInfo, Sendable, svg::Dom,
};
use std::sync::{Arc, Mutex, OnceLock};

pub use ika_image::codecs::{MAX_PIXELS, MAX_SOURCE_BYTES, animation};

const MAX_CACHE_BYTES: usize = 128 * 1024 * 1024;
const MAX_ENTRIES: usize = 128;
const DEFAULT_SVG_SIZE: panko::Vec2 = panko::vec2(300., 150.);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bitmap,
    Svg,
}

enum Content {
    Bitmap(Raster),
    Svg {
        dom: Mutex<Option<Sendable<Dom>>>,
        font_epoch: Option<ika_fonts::native::FontEpoch>,
    },
}

pub struct Prepared {
    content: Content,
    size: [u32; 2],
}

impl Prepared {
    pub fn kind(&self) -> Kind {
        match self.content {
            Content::Bitmap(_) => Kind::Bitmap,
            Content::Svg { .. } => Kind::Svg,
        }
    }

    pub fn dimensions(&self) -> [u32; 2] {
        self.size
    }

    pub fn raster(&self) -> Option<&Raster> {
        match &self.content {
            Content::Bitmap(raster) => Some(raster),
            Content::Svg { .. } => None,
        }
    }

    /// Access thread-affine SVG internals while the cache holds exclusive ownership.
    ///
    /// # Safety
    /// The callback must not retain or return DOM/node clones. Such references
    /// would outlive this lock and invalidate conditional-send ownership.
    pub unsafe fn with_svg_dom<T>(&self, operation: impl FnOnce(&Dom) -> T) -> Result<T, String> {
        let Content::Svg { dom, .. } = &self.content else {
            return Err("media is not an SVG".into());
        };
        let mut stored = dom.lock().expect("shared SVG mutex poisoned");
        let dom = stored.take().expect("shared SVG disappeared").into_inner();
        let result = operation(&dom);
        *stored = Some(
            dom.wrap_send()
                .unwrap_or_else(|_| panic!("shared SVG escaped its native cache")),
        );
        Ok(result)
    }

    /// Draw a bounded snapshot, preserving linear dynamic range.
    pub fn thumbnail(&self, max_edge: u32) -> Result<Raster, String> {
        let size = panko_geometry::fit_pixel_dimensions(self.size, max_edge);
        if let Some(raster) = self.raster() {
            return raster.resize_linear(size);
        }
        let [width, height] = size;
        let info = ImageInfo::new(
            (width as i32, height as i32),
            ColorType::RGBAF32,
            AlphaType::Premul,
            ColorSpace::new_srgb_linear(),
        );
        let mut surface =
            skia_safe::surfaces::raster(&info, None, None).ok_or("Allocate SVG thumbnail")?;
        // These node handles drop before releasing the SVG cache lock.
        unsafe {
            self.with_svg_dom(|dom| {
                let mut root = dom.root();
                root.set_width(skia_safe::svg::Length::new(
                    width as f32,
                    skia_safe::svg::LengthUnit::PX,
                ));
                root.set_height(skia_safe::svg::Length::new(
                    height as f32,
                    skia_safe::svg::LengthUnit::PX,
                ));
                dom.render(surface.canvas());
            })?;
        }
        let mut rgba = vec![0f32; width as usize * height as usize * 4];
        let pixmap = surface.peek_pixels().ok_or("Access SVG thumbnail pixels")?;
        if !pixmap.read_pixels(
            &info.with_alpha_type(AlphaType::Unpremul),
            &mut rgba,
            info.min_row_bytes(),
            (0, 0),
        ) {
            return Err("Read linear SVG thumbnail pixels".into());
        }
        Raster::new(
            size,
            PixelData::Rgba32F(rgba.into()),
            RgbProfile::LinearSrgb,
        )
    }
}

pub fn prepare(bytes: &[u8]) -> Result<Arc<Prepared>, String> {
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err("image source exceeds its byte budget".into());
    }
    static CACHE: OnceLock<Mutex<Cache<String, Prepared>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(Cache::new(MAX_CACHE_BYTES, MAX_ENTRIES)));
    let key = digest(bytes);
    let cached = cache.lock().expect("shared media cache poisoned").get(&key);
    if let Some(prepared) = cached
        && match &prepared.content {
            Content::Bitmap(_) => true,
            Content::Svg {
                font_epoch: current,
                ..
            } => *current == ika_fonts::native::system_font_epoch(),
        }
    {
        return Ok(prepared);
    }

    let (content, size, retained) =
        if let Some(raster) = ika_image::codecs::decode(bytes, MAX_PIXELS)? {
            let (size, retained) = (raster.size(), raster.byte_size());
            (Content::Bitmap(raster), size, retained)
        } else {
            let font_epoch = ika_fonts::native::system_font_epoch();
            let dom = Dom::from_bytes(bytes, FontMgr::new())
                .map_err(|_| "source is neither a supported bitmap nor a valid SVG")?;
            let root = dom.root();
            let intrinsic = panko_geometry::intrinsic_size(
                [
                    panko_geometry::svg_length_px(*root.width()),
                    panko_geometry::svg_length_px(*root.height()),
                ],
                root.view_box()
                    .map(|rect| panko::vec2(rect.width(), rect.height())),
                DEFAULT_SVG_SIZE,
            );
            if !intrinsic.is_finite()
                || intrinsic.min_element() <= 0.
                || intrinsic.max_element() >= u32::MAX as f32
            {
                return Err("SVG has invalid intrinsic dimensions".into());
            }
            let size = [intrinsic.x.ceil() as u32, intrinsic.y.ceil() as u32];
            validate_size(size, MAX_PIXELS)?;
            drop(root);
            let dom = dom.wrap_send().map_err(|_| "SVG was not uniquely owned")?;
            (
                Content::Svg {
                    dom: Mutex::new(Some(dom)),
                    font_epoch,
                },
                size,
                bytes.len().saturating_mul(8),
            )
        };

    let prepared = Arc::new(Prepared { content, size });
    let retained = retained.saturating_add(std::mem::size_of::<Prepared>() + key.len());
    cache
        .lock()
        .expect("shared media cache poisoned")
        .insert(key, prepared.clone(), retained);
    Ok(prepared)
}
