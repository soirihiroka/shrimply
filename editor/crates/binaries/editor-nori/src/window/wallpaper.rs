//! Decode once on a worker, blur once into an Ika tile, then move the crop.
use ika::{
    draw::Corners,
    gpu::{
        canvas::{Bitmap, Canvas, TileSampling, VectorTile},
        scene::materials::Glass,
    },
};
use nori_signals::{Resource, Runtime};
use nori_winit::{BackgroundBlur, WindowHost};
use panko::{Color, Vec2, vec2};
use shrimply_components_nori::{Rect, canvas::ika_rect};
use std::path::PathBuf;

#[derive(Clone, PartialEq)]
pub struct Source {
    path: PathBuf,
    fit: String,
}

impl Source {
    #[cfg(target_os = "linux")]
    pub fn gnome(get: impl Fn(&str) -> Option<String>, dark: bool) -> Option<Self> {
        let fit = get("picture-options")?;
        if fit == "none" {
            return None;
        }
        let uri = |key| url::Url::parse(&get(key)?).ok()?.to_file_path().ok();
        let path = dark
            .then(|| uri("picture-uri-dark"))
            .flatten()
            .or_else(|| uri("picture-uri"))?;
        Some(Self { path, fit })
    }

    fn render(&self, screen: Vec2) -> Result<VectorTile, String> {
        let bytes = std::fs::read(&self.path).map_err(|e| e.to_string())?;
        let image = ika::image::codecs::decode(&bytes, 64 * 1024 * 1024)?
            .ok_or("unknown wallpaper format")?;
        let bitmap = Bitmap::new(image.size(), image.rgba8()?)?;
        let natural = Vec2::from_array(image.size().map(|n| n as f32));
        let ratio = screen / natural;
        let extent = match self.fit.as_str() {
            "stretched" => screen,
            "scaled" => natural * ratio.min_element(),
            "centered" | "wallpaper" => natural,
            _ => natural * ratio.max_element(),
        };
        // At sigma 24 a quarter-resolution separable filter still has six
        // samples per sigma. Retain only that result for subsequent frames.
        let tile = Canvas::new((screen * 0.25).ceil().to_array().map(|v| v.max(1.) as u32));
        let size = Vec2::from_array(tile.size().map(|n| n as f32));
        let bounds = Rect::from_center_size(size * 0.5, extent * size / screen);
        if self.fit == "wallpaper" {
            let pattern = Canvas::new(image.size());
            pattern.image(
                ika_rect(Rect::from_min_size(Vec2::ZERO, natural)),
                &bitmap,
                1.,
            );
            let uv = panko::Affine2::from_scale(Vec2::ONE / bounds.size())
                * panko::Affine2::from_translation(-bounds.min);
            let path = ika::draw::rounded_rect(ika_rect(Rect::from_min_size(Vec2::ZERO, size)), 0.);
            tile.fill_tile(
                &path,
                ika::draw::FillRule::NonZero,
                &pattern.into_tile(),
                uv,
                1.,
            );
        } else {
            tile.image_sampled(
                ika_rect(bounds),
                &bitmap,
                1.,
                ika::gpu::canvas::ImageSampling::Linear,
            );
        }
        let corners = Corners::Round(0.);
        let glass = Glass {
            blur: 6.,
            refraction: 0.,
            corners,
            tint: Color::TRANSPARENT,
        };
        tile.material(
            ika_rect(Rect::from_min_size(Vec2::ZERO, size).outset(Vec2::splat(8.))),
            corners,
            glass.material(),
        );
        Ok(tile.into_tile())
    }
}

#[derive(Clone, Copy)]
struct MonitorGeometry {
    screen: Vec2,
    origin: Vec2,
}

fn monitor_geometry(host: &WindowHost) -> Option<MonitorGeometry> {
    let window = host.native();
    let monitor = window.current_monitor()?;
    let scale = window.scale_factor() as f32;
    let output = monitor.size();
    let screen = vec2(output.width as f32, output.height as f32) / scale;
    let origin = if let Ok(pos) = window.inner_position() {
        let display = monitor.position();
        vec2((pos.x - display.x) as f32, (pos.y - display.y) as f32) / scale + host.content_origin()
    } else {
        // Wayland withholds the global toplevel position. Preserve the
        // output's crop, using the center of the monitor as the anchor.
        let size = window.inner_size();
        (screen - host.content_size(vec2(size.width as f32, size.height as f32) / scale)) * 0.5
    };
    Some(MonitorGeometry { screen, origin })
}

#[derive(Default)]
pub struct Backdrop {
    native: BackgroundBlur,
    blurred: bool,
    enabled: bool,
    geometry_dirty: bool,
    monitor: Option<MonitorGeometry>,
    image: Option<(Source, Vec2, Resource<Option<VectorTile>>)>,
}

impl Backdrop {
    pub fn invalidate_geometry(&mut self) {
        self.geometry_dirty = true;
    }

    pub fn update(
        &mut self,
        host: &WindowHost,
        runtime: &Runtime,
        pane: Option<Rect>,
        transparent: bool,
        source: Option<&Source>,
    ) {
        self.enabled = pane.is_some();
        self.blurred = self.native.update(host, pane.filter(|_| transparent));
        if self.blurred || !self.enabled {
            return;
        }
        let Some(source) = source else {
            self.image = None;
            self.monitor = None;
            return;
        };
        if self.monitor.is_none() || self.geometry_dirty {
            self.geometry_dirty = false;
            self.monitor = monitor_geometry(host);
        }
        let Some(geometry) = self.monitor else {
            self.image = None;
            return;
        };
        let screen = geometry.screen;
        if self
            .image
            .as_ref()
            .is_none_or(|(old, size, _)| old != source || *size != screen)
        {
            let input = source.clone();
            let wake = host.surface_handle();
            self.image = Some((
                source.clone(),
                screen,
                runtime.resource(
                    move || wake.request_redraw(),
                    move || {
                        input
                            .render(screen)
                            .map_err(|error| tracing::warn!(%error,"Wallpaper decode failed"))
                            .ok()
                    },
                ),
            ));
        }
    }

    pub fn draw(&self, canvas: &Canvas, pane: Rect) -> bool {
        if self.blurred || !self.enabled {
            return self.blurred;
        }
        let Some((_, _, resource)) = &self.image else {
            return false;
        };
        let Some(geometry) = self.monitor else {
            return false;
        };
        let Some(tile) = resource.read().get().flatten() else {
            return false;
        };
        canvas.save();
        canvas.clip_rect(ika_rect(pane), Corners::Round(0.));
        canvas.image_tile(
            ika_rect(Rect::from_min_size(-geometry.origin, geometry.screen)),
            &tile,
            TileSampling::RetainedLinear,
            1.,
        );
        canvas.restore();
        true
    }
}
