use crate::scene::{
    Brush, Clip, Command, DrawCommand, Geometry, GpuRenderer, Image, LayerEffect, Material, Region,
};
use ika_2d::{self as draw, Corners, FillRule, Mesh, Path, Rect, StrokeOptions};
use panko::{Affine2, Color, Mat3, Vec2};
use std::{
    cell::RefCell,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

const PATH_TOLERANCE_PX: f32 = 0.2;
const MAX_PATH_WORK: usize = 1_048_576;
static NEXT_BITMAP: AtomicU64 = AtomicU64::new(1);

/// Immutable straight-alpha RGBA pixels. Clones share the GPU upload identity.
#[derive(Clone)]
pub struct Bitmap {
    revision: u64,
    size: [u32; 2],
    pixels: Arc<[u8]>,
}

impl Bitmap {
    pub fn new(size: [u32; 2], pixels: impl Into<Arc<[u8]>>) -> Result<Self, String> {
        let pixels = pixels.into();
        let bytes = (size[0] as usize)
            .checked_mul(size[1] as usize)
            .and_then(|area| area.checked_mul(4));
        if size.contains(&0) || bytes != Some(pixels.len()) {
            return Err("Ika bitmap dimensions do not match its RGBA pixels".into());
        }
        Ok(Self {
            revision: NEXT_BITMAP.fetch_add(1, Ordering::Relaxed),
            size,
            pixels,
        })
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

/// A repeating single-channel coverage map for a tinted path.
#[derive(Clone)]
pub struct AlphaPattern {
    pub revision: u64,
    pub size: [u32; 2],
    pub pixels: Arc<[u8]>,
    pub uv: Affine2,
}

enum Item {
    Geometry(Geometry),
    Image(Geometry, Bitmap),
    AlphaPattern(Geometry, AlphaPattern),
    Material(Geometry, Material<'static>),
    Layer(Vec<Self>, f32, Region, LayerEffect),
}

impl DrawCommand for Item {
    fn draw_command(&self) -> Command<'_, Self> {
        match self {
            Self::Geometry(geometry) => Command::Draw {
                geometry,
                projection: None,
                image: None,
            },
            Self::Image(geometry, bitmap) => Command::Draw {
                geometry,
                projection: None,
                image: Some(Image::Bitmap {
                    revision: bitmap.revision,
                    size: bitmap.size,
                    pixels: &bitmap.pixels,
                }),
            },
            Self::AlphaPattern(geometry, pattern) => Command::Draw {
                geometry,
                projection: None,
                image: Some(Image::AlphaPattern {
                    revision: pattern.revision,
                    size: pattern.size,
                    pixels: &pattern.pixels,
                    uv: pattern.uv,
                }),
            },
            Self::Material(geometry, material) => Command::Material {
                geometry,
                material: *material,
            },
            Self::Layer(commands, opacity, region, effect) => Command::Layer {
                depth: false,
                commands,
                opacity: *opacity,
                region: *region,
                effect: *effect,
            },
        }
    }
}

#[derive(Clone, Default)]
struct DrawingState {
    transform: Affine2,
    clips: Arc<Vec<Clip>>,
}

struct Scope {
    state: DrawingState,
    layer: Option<(usize, f32, LayerEffect)>,
}

#[derive(Default)]
struct Recording {
    state: DrawingState,
    scopes: Vec<Scope>,
    items: Vec<Item>,
    error: Option<String>,
}

/// Records native drawing in device-independent coordinates for Ika's WebGPU scene pass.
pub struct Canvas {
    size: [u32; 2],
    recording: RefCell<Recording>,
}

impl Canvas {
    pub fn new(size: [u32; 2]) -> Self {
        Self {
            size,
            recording: RefCell::default(),
        }
    }

    pub fn size(&self) -> [u32; 2] {
        self.size
    }

    pub fn save(&self) {
        self.push_scope(None);
    }

    pub fn save_layer(&self, opacity: f32) {
        self.save_layer_with(opacity, LayerEffect::Normal);
    }

    pub fn save_layer_with(&self, opacity: f32, effect: LayerEffect) {
        self.push_scope(Some((opacity.clamp(0., 1.), effect)));
    }

    fn push_scope(&self, layer: Option<(f32, LayerEffect)>) {
        let mut recording = self.recording.borrow_mut();
        let scope = Scope {
            state: recording.state.clone(),
            layer: layer.map(|(opacity, effect)| (recording.items.len(), opacity, effect)),
        };
        recording.scopes.push(scope);
    }

    pub fn restore(&self) {
        let mut recording = self.recording.borrow_mut();
        let scope = recording.scopes.pop().expect("matching Ika canvas save");
        recording.state = scope.state;
        if let Some((start, opacity, effect)) = scope.layer
            && start < recording.items.len()
        {
            let children = recording.items.split_off(start);
            recording.items.push(Item::Layer(
                children,
                opacity,
                Region {
                    origin: [0; 2],
                    size: self.size,
                },
                effect,
            ));
        }
    }

    pub fn transform(&self, transform: Affine2) {
        self.recording.borrow_mut().state.transform *= transform;
    }

    pub fn concat(&self, matrix: Mat3) {
        let [a, b, x, c, d, y, tx, ty, w] = matrix.to_cols_array();
        if [x, y, w] != [0., 0., 1.] {
            self.recording
                .borrow_mut()
                .error
                .get_or_insert_with(|| "Ika canvas transform must be affine".into());
            return;
        }
        self.transform(Affine2::from_cols_array(&[a, b, c, d, tx, ty]));
    }

    pub fn translate(&self, shift: Vec2) {
        self.transform(Affine2::from_translation(shift));
    }

    pub fn clip_rect(&self, bounds: Rect, corners: Corners) {
        let mut recording = self.recording.borrow_mut();
        let state = &mut recording.state;
        Arc::make_mut(&mut state.clips).push(Clip {
            inverse: state.transform.inverse(),
            bounds,
            corners,
        });
    }

    pub fn fill(&self, path: &Path, color: Color, rule: FillRule) {
        self.path(path, color, rule, None);
    }

    pub fn fill_brush(
        &self,
        path: &Path,
        brush: Brush,
        rule: FillRule,
        pattern: Option<AlphaPattern>,
    ) {
        self.draw(path, rule, None, brush, |geometry| match pattern {
            Some(pattern) => Item::AlphaPattern(geometry, pattern),
            None => Item::Geometry(geometry),
        });
    }

    /// Fill the device clip outside a local path's ordinary fill coverage.
    pub fn fill_inverse(
        &self,
        path: &Path,
        brush: Brush,
        rule: FillRule,
        pattern: Option<AlphaPattern>,
    ) {
        let transform = self.recording.borrow().state.transform;
        if transform.matrix2.determinant() == 0. {
            return;
        }
        let inverse = transform.inverse();
        if !inverse.is_finite() {
            return;
        }
        let [width, height] = self.size.map(|value| value as f32);
        let mut viewport = Path::builder();
        let mut corners = [
            Vec2::ZERO,
            Vec2::new(width, 0.),
            Vec2::new(width, height),
            Vec2::new(0., height),
        ]
        .map(|point| inverse.transform_point2(point).to_array().into())
        .into_iter();
        viewport.begin(corners.next().expect("viewport has four corners"));
        for corner in corners {
            viewport.line_to(corner);
        }
        viewport.close();

        self.save_layer(1.);
        self.fill_brush(&viewport.build(), brush, FillRule::NonZero, pattern);
        self.save_layer_with(1., LayerEffect::DestinationOut);
        // The viewport color already carries the clip's coverage.
        self.recording.borrow_mut().state.clips = Arc::default();
        self.fill(path, Color::WHITE, rule);
        self.restore();
        self.restore();
    }

    pub fn stroke(&self, path: &Path, color: Color, options: StrokeOptions) {
        if options.line_width > 0. {
            self.path(path, color, FillRule::NonZero, Some(options));
        }
    }

    fn path(&self, path: &Path, color: Color, rule: FillRule, stroke: Option<StrokeOptions>) {
        if color.is_transparent() {
            return;
        }
        self.draw(path, rule, stroke, Brush::solid(color), Item::Geometry);
    }

    pub fn rect(&self, bounds: Rect, corners: Corners, color: Color) {
        if !bounds.is_empty() {
            self.fill(&draw::box_path(bounds, corners), color, FillRule::NonZero);
        }
    }

    pub fn circle(&self, center: Vec2, radius: f32, color: Color) {
        if radius > 0. {
            self.rect(
                Rect::new(
                    (center - Vec2::splat(radius)).to_array().into(),
                    (center + Vec2::splat(radius)).to_array().into(),
                ),
                Corners::Round(radius),
                color,
            );
        }
    }

    pub fn image(&self, bounds: Rect, bitmap: &Bitmap, opacity: f32) {
        if !bounds.is_empty() && opacity > 0. {
            self.draw(
                &draw::rounded_rect(bounds, 0.),
                FillRule::NonZero,
                None,
                Brush::solid(Color::WHITE),
                |mut geometry| {
                    geometry.opacity = opacity.clamp(0., 1.);
                    Item::Image(geometry, bitmap.clone())
                },
            );
        }
    }

    pub fn material(&self, bounds: Rect, corners: Corners, material: Material<'static>) {
        if !bounds.is_empty() {
            self.draw(
                &draw::box_path(bounds, corners),
                FillRule::NonZero,
                None,
                Brush::solid(Color::WHITE),
                |geometry| Item::Material(geometry, material),
            );
        }
    }

    pub fn mesh(&self, mesh: Mesh, brush: Brush, pattern: Option<AlphaPattern>) {
        let mut recording = self.recording.borrow_mut();
        let state = &recording.state;
        let geometry = flat_geometry(mesh, brush, state.transform, Arc::clone(&state.clips));
        recording.items.push(match pattern {
            Some(pattern) => Item::AlphaPattern(geometry, pattern),
            None => Item::Geometry(geometry),
        });
    }

    fn draw(
        &self,
        path: &Path,
        rule: FillRule,
        stroke: Option<StrokeOptions>,
        brush: Brush,
        item: impl FnOnce(Geometry) -> Item,
    ) {
        let mut recording = self.recording.borrow_mut();
        let DrawingState { transform, clips } = &recording.state;
        let scale = transform
            .matrix2
            .x_axis
            .length()
            .max(transform.matrix2.y_axis.length());
        if scale <= 0. || !scale.is_finite() {
            return;
        }
        let mut work = MAX_PATH_WORK;
        match draw::tessellate_path(path, stroke, rule, PATH_TOLERANCE_PX / scale, &mut work) {
            Ok(mesh) if mesh.indices.is_empty() => {}
            Ok(mesh) => {
                let geometry = flat_geometry(mesh, brush, *transform, Arc::clone(clips));
                recording.items.push(item(geometry));
            }
            Err(error) => {
                recording.error.get_or_insert(error);
            }
        }
    }

    pub fn render(
        &self,
        renderer: &mut GpuRenderer,
        target: &wgpu::TextureView,
        clear: Color,
    ) -> Result<wgpu::SubmissionIndex, String> {
        renderer.render(self.size, &self.recorded()?.items, target, gpu_color(clear))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_rgba(&self, clear: Color) -> Result<Vec<u8>, String> {
        self.read_rgba_inner(clear, None)
    }

    /// Whether the recording will change its result when drawn over a native frame.
    pub fn reads_backdrop(&self) -> bool {
        self.recording.borrow().items.iter().any(|item| {
            matches!(item, Item::Layer(_, _, _, effect @ LayerEffect::Blend(_)) if !effect.is_normal())
                || item.reads_backdrop()
        })
    }

    /// Composite over tightly packed premultiplied RGBA pixels in Ika color order.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_rgba_with_backdrop(&self, pixels: &[u8]) -> Result<Vec<u8>, String> {
        self.read_rgba_inner(Color::TRANSPARENT, Some(pixels))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn read_rgba_inner(&self, clear: Color, background: Option<&[u8]>) -> Result<Vec<u8>, String> {
        crate::scene::headless::copy_with_background(
            self.size,
            &self.recorded()?.items,
            gpu_color(clear),
            background,
        )?
        .into_pixels()
    }

    fn recorded(&self) -> Result<std::cell::Ref<'_, Recording>, String> {
        let recording = self.recording.borrow();
        assert!(recording.scopes.is_empty(), "unbalanced Ika canvas save");
        match &recording.error {
            Some(error) => Err(error.clone()),
            None => Ok(recording),
        }
    }
}

impl Brush {
    pub fn solid(color: Color) -> Self {
        let [r, g, b, a] = color.to_array();
        Self {
            stops: vec![[r, g, b, a, 0.]],
            axis: [0.; 3],
        }
    }
}

pub fn flat_geometry(
    mesh: Mesh,
    brush: Brush,
    transform: Affine2,
    clips: Arc<Vec<Clip>>,
) -> Geometry {
    Geometry {
        bounds: Rect::from_points(mesh.vertices.iter().copied().map(ika_2d::Point::from)),
        mesh,
        depth: None,
        normal: None,
        transform,
        clips,
        brush,
        opacity: 1.,
    }
}

fn gpu_color(color: Color) -> wgpu::Color {
    let [r, g, b, a] = color.premultiply().to_array().map(f64::from);
    wgpu::Color { r, g, b, a }
}
