use std::rc::Rc;
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};

use panko::Color;
use panko::Vec2;
use panko_geometry::ResolvedTransform2D;
use shrimply_asset::{Asset, AssetSnapshot};
pub use shrimply_paint_geometry::ResolvedPathOffset;
use shrimply_paint_geometry::{GeometryKey, OutlineKey, PreparedGeometry, PreparedOutlines};
use shrimply_paint_model::{
    PaintDrawing, ResolvedPaintFillOptions, ResolvedPaintStrokeOptions, ResolvedPaintTextureOptions,
};
use lyon_path::{Path, math::point};
use image::ImageDecoder as _;

mod gpu;
mod morph;
mod shaky;
pub use gpu::draw;
pub use morph::morph_path;
pub use shaky::ResolvedShakyPath;

const MAX_CACHED_TEXTURES: usize = 2;

pub type TextureFingerprint = AssetSnapshot;

const MAX_TEXTURE_BYTES: usize = 64 * 1024 * 1024;
const MAX_TEXTURE_EDGE: u32 = 8192;

#[derive(Debug)]
struct Mask {
    size: [u32; 2],
    pixels: Arc<[u8]>,
    revision: u64,
}

#[derive(Clone, Debug)]
pub struct PreparedTexture {
    pub fingerprint: TextureFingerprint,
    mask: Arc<Mask>,
    repeat_scale: f32,
    rotation_degrees: f32,
}

#[derive(Clone, Debug)]
pub struct PreparedPaintFrame {
    pub geometry: Arc<PreparedGeometry>,
    pub outlines: Arc<PreparedOutlines>,
    stroke_options: ResolvedPaintStrokeOptions,
}

#[derive(Clone, Debug)]
pub struct ResolvedPaintTexture {
    pub image_path: Asset,
    pub options: ResolvedPaintTextureOptions,
}

#[derive(Clone, Copy, Debug)]
pub struct ResolvedPaintAppearance<'a> {
    pub palette: &'a [ResolvedPaintPaletteEntry],
    pub reveal: Option<PaintReveal<'a>>,
}

#[derive(Clone, Copy, Debug)]
pub struct PaintReveal<'a> {
    pub stroke_progress: &'a [f32],
    pub fill_opacity: &'a [f32],
}

#[derive(Clone, Debug)]
pub struct ResolvedPaintPaletteEntry {
    pub color: Color<u8>,
    pub texture: Option<ResolvedPaintTexture>,
}

/// Staged rendering data for one logical paint item.
///
/// Paint revisions are item-local, so different items should not share this cache.
#[derive(Default)]
pub struct PaintCache {
    geometry: Option<(GeometryKey, Arc<PreparedGeometry>)>,
    outlines: Option<(OutlineKey, Arc<PreparedOutlines>)>,
    fill_paths: Option<(GeometryKey, Rc<Vec<Path>>)>,
    stroke_paths: Option<(OutlineKey, Rc<Vec<Path>>)>,
    textures: Vec<(TextureFingerprint, Arc<Mask>)>,
}

impl PaintCache {
    pub fn clear(&mut self) {
        self.geometry = None;
        self.outlines = None;
        self.fill_paths = None;
        self.stroke_paths = None;
        self.textures.clear();
    }
}

pub fn prepare_frame(
    cache: &mut PaintCache,
    content: (&PaintDrawing, u64),
    stroke: &ResolvedPaintStrokeOptions,
    fill: ResolvedPaintFillOptions,
    path_offsets: &[ResolvedPathOffset],
    transform: ResolvedTransform2D,
    canvas_size: Vec2,
) -> PreparedPaintFrame {
    let geometry = prepare_geometry(
        cache,
        content,
        stroke,
        fill,
        path_offsets,
        transform,
        canvas_size,
    );
    let outlines = prepare_outlines(cache, stroke, &geometry);
    PreparedPaintFrame {
        geometry,
        outlines,
        stroke_options: *stroke,
    }
}

pub fn prepare_geometry(
    cache: &mut PaintCache,
    content: (&PaintDrawing, u64),
    stroke: &ResolvedPaintStrokeOptions,
    fill: ResolvedPaintFillOptions,
    path_offsets: &[ResolvedPathOffset],
    transform: ResolvedTransform2D,
    canvas_size: Vec2,
) -> Arc<PreparedGeometry> {
    let (drawing, revision) = content;
    let key = shrimply_paint_geometry::render_geometry_key_with_path_offsets(
        drawing,
        revision,
        stroke,
        fill,
        transform,
        canvas_size,
        path_offsets,
    );
    if let Some((_, geometry)) = cache.geometry.as_ref().filter(|(cached, _)| cached == &key) {
        return Arc::clone(geometry);
    }
    let geometry = Arc::new(
        shrimply_paint_geometry::prepare_render_geometry_with_path_offsets(
            drawing,
            revision,
            stroke,
            fill,
            transform,
            canvas_size,
            path_offsets,
        ),
    );
    cache.geometry = Some((key, Arc::clone(&geometry)));
    cache.outlines = None;
    cache.fill_paths = None;
    cache.stroke_paths = None;
    geometry
}

pub fn prepare_outlines(
    cache: &mut PaintCache,
    stroke: &ResolvedPaintStrokeOptions,
    geometry: &PreparedGeometry,
) -> Arc<PreparedOutlines> {
    let key = shrimply_paint_geometry::OutlineKey {
        centerlines: geometry.key.centerlines.clone(),
        shape: shrimply_paint_geometry::StrokeShapeKey::from(stroke),
    };
    if let Some((_, outlines)) = cache.outlines.as_ref().filter(|(cached, _)| cached == &key) {
        return Arc::clone(outlines);
    }
    let outlines = Arc::new(shrimply_paint_geometry::prepare_outlines(
        &geometry.centerlines,
        geometry.key.centerlines.clone(),
        stroke,
    ));
    cache.outlines = Some((key, Arc::clone(&outlines)));
    cache.stroke_paths = None;
    outlines
}

pub fn prepare_texture(
    cache: &mut PaintCache,
    texture: &ResolvedPaintTexture,
) -> Result<PreparedTexture, String> {
    if !texture.options.repeat_scale.is_finite() || texture.options.repeat_scale <= 0.0 {
        return Err(format!("paint texture repeat scale must be positive: {}", texture.options.repeat_scale));
    }
    if !texture.options.rotation_degrees.is_finite() {
        return Err(format!("paint texture rotation must be finite: {}", texture.options.rotation_degrees));
    }

    let fingerprint = texture_fingerprint(&texture.image_path)?;
    let mask = match cache
        .textures
        .iter()
        .position(|(cached, _)| cached == &fingerprint)
    {
        Some(index) => {
            let entry = cache.textures.remove(index);
            let mask = Arc::clone(&entry.1);
            cache.textures.push(entry);
            mask
        }
        None => {
            let mask = Arc::new(decode_texture_mask(&fingerprint)?);
            cache
                .textures
                .retain(|(key, _)| key.asset() != fingerprint.asset());
            cache
                .textures
                .push((fingerprint.clone(), Arc::clone(&mask)));
            if cache.textures.len() > MAX_CACHED_TEXTURES {
                cache.textures.remove(0);
            }
            mask
        }
    };
    Ok(PreparedTexture {
        fingerprint,
        mask,
        repeat_scale: texture.options.repeat_scale,
        rotation_degrees: texture.options.rotation_degrees,
    })
}

pub fn texture_fingerprint(asset: &Asset) -> Result<TextureFingerprint, String> {
    asset.snapshot()
}

impl PreparedTexture {
    pub fn coverage(&self) -> (&[u8], [u32; 2]) {
        (&self.mask.pixels, self.mask.size)
    }

    /// The brush texture shares the drawing's origin before viewport transforms.
    pub fn local_transform(&self) -> panko::Affine2 {
        panko::Affine2::from_scale_angle_translation(
            Vec2::splat(self.repeat_scale),
            self.rotation_degrees.to_radians(),
            Vec2::ZERO,
        )
    }

    pub fn pattern(&self) -> ika::gpu::canvas::AlphaPattern {
        let size = self.mask.size;
        let dimensions = Vec2::new(size[0] as f32, size[1] as f32);
        ika::gpu::canvas::AlphaPattern {
            revision: self.mask.revision,
            size,
            pixels: self.mask.pixels.clone(),
            uv: panko::Affine2::from_scale(dimensions.recip()) * self.local_transform().inverse(),
        }
    }
}

pub fn prepare_fill_paths(cache: &mut PaintCache, geometry: &PreparedGeometry) -> Rc<Vec<Path>> {
    if let Some((_, paths)) = cache
        .fill_paths
        .as_ref()
        .filter(|(cached, _)| cached == &geometry.key)
    {
        return paths.clone();
    }
    let paths = Rc::new(
        geometry
            .fills
            .iter()
            .map(|fill| {
                let mut path = Path::builder();
                for boundary in &fill.loops {
                    if let Some((first, rest)) = boundary.split_first() {
                        path.begin(point(first.x, first.y));
                        for vertex in rest {
                            path.line_to(point(vertex.x, vertex.y));
                        }
                        path.close();
                    }
                }
                path.build()
            })
            .collect(),
    );
    cache.fill_paths = Some((geometry.key.clone(), paths.clone()));
    paths
}

pub fn prepare_stroke_paths(cache: &mut PaintCache, outlines: &PreparedOutlines) -> Rc<Vec<Path>> {
    if let Some((_, paths)) = cache
        .stroke_paths
        .as_ref()
        .filter(|(cached, _)| cached == &outlines.key)
    {
        return paths.clone();
    }
    let paths = Rc::new(
        outlines
            .outlines
            .iter()
            .map(|outline| outline_path(&outline.points))
            .collect(),
    );
    cache.stroke_paths = Some((outlines.key.clone(), paths.clone()));
    paths
}

/// Converts a perfect-freehand outline into a midpoint quadratic path.
pub fn outline_path(points: &[Vec2]) -> Path {
    let mut path = Path::builder();
    if let Some((first, rest)) = points.split_first() {
        path.begin(point(first.x, first.y));
        for pair in rest.windows(2) {
            let control = pair[0];
            let end = (pair[0] + pair[1]) * 0.5;
            path.quadratic_bezier_to(point(control.x, control.y), point(end.x, end.y));
        }
        path.close();
    }
    path.build()
}

fn decode_texture_mask(snapshot: &AssetSnapshot) -> Result<Mask, String> {
    let encoded = snapshot.read_bounded(MAX_TEXTURE_BYTES)?;
    let decode = |error| format!("cannot decode paint texture {}: {error}", snapshot.path().display());
    let mut source = image::ImageReader::new(std::io::Cursor::new(encoded))
        .with_guessed_format()
        .map_err(|error| decode(error.to_string()))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_TEXTURE_EDGE);
    limits.max_image_height = Some(MAX_TEXTURE_EDGE);
    limits.max_alloc = Some(u64::from(MAX_TEXTURE_EDGE).pow(2) * 4);
    source.limits(limits);
    let mut decoder = source.into_decoder().map_err(|error| decode(error.to_string()))?;
    let orientation = decoder.orientation().map_err(|error| decode(error.to_string()))?;
    let mut decoded = image::DynamicImage::from_decoder(decoder)
        .map_err(|error| decode(error.to_string()))?;
    decoded.apply_orientation(orientation);
    let rgba = decoded.into_rgba8();
    let size = [rgba.width(), rgba.height()];
    if size.contains(&0) || size.into_iter().any(|side| side > MAX_TEXTURE_EDGE) {
        return Err(format!("invalid paint texture dimensions for {}", snapshot.path().display()));
    }
    let pixels = rgba
        .pixels()
        .map(|image::Rgba([r, g, b, alpha])| {
            (Color::<f32>::from_rgba8(*r, *g, *b, *alpha).rec709_luma() * f32::from(*alpha))
                .round() as u8
        })
        .collect::<Vec<_>>()
        .into();
    static REVISION: AtomicU64 = AtomicU64::new(1);
    let revision = REVISION.fetch_add(1, Ordering::Relaxed);
    Ok(Mask { size, pixels, revision })
}
