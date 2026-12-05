use crate::{
    draw::{FillRule, Path},
    gpu::canvas::{Canvas, VectorTile},
};
use panko::{Affine2, Vec2};
use std::sync::Mutex;

const MAX_TILE_EDGE: f32 = 4_096.;

pub(super) struct Tile {
    extent: Vec2,
    transform: Affine2,
    uv: Affine2,
    recorded: Mutex<Option<([u32; 2], VectorTile)>>,
}

impl Tile {
    pub(super) fn new(pattern: &usvg::Pattern) -> Result<Self, String> {
        let transform = crate::draw::svg::transform(pattern.transform());
        let rect = pattern.rect();
        let extent = Vec2::new(rect.width(), rect.height());
        let origin = Vec2::new(rect.x(), rect.y());
        let uv = Affine2::from_scale(Vec2::ONE / extent)
            * Affine2::from_translation(-origin)
            * transform.inverse();
        if !uv.is_finite() {
            return Err("SVG pattern has invalid dimensions or transform".into());
        }
        Ok(Self {
            extent,
            transform,
            uv,
            recorded: Mutex::default(),
        })
    }

    pub(super) fn draw(
        &self,
        canvas: &Canvas,
        path: &Path,
        rule: FillRule,
        opacity: f32,
        draw: impl FnOnce(&Canvas),
    ) {
        let device = (canvas.local_to_device() * self.transform).matrix2;
        let scale = Vec2::new(device.x_axis.length(), device.y_axis.length());
        let pixels = (self.extent * scale)
            .ceil()
            .clamp(Vec2::ONE, Vec2::splat(MAX_TILE_EDGE));
        let size = pixels.to_array().map(|value| value as u32);
        let tile = {
            let mut recorded = self.recorded.lock().expect("SVG pattern recording cache");
            if let Some((previous, tile)) = recorded.as_ref()
                && *previous == size
            {
                tile.clone()
            } else {
                let tile = Canvas::for_scene(
                    size,
                    Affine2::from_scale(pixels / self.extent),
                    Default::default(),
                    canvas.remaining_work().unwrap_or(usize::MAX),
                );
                draw(&tile);
                let tile = tile.into_tile();
                if tile.is_valid() {
                    *recorded = Some((size, tile.clone()));
                }
                tile
            }
        };
        canvas.fill_tile(path, rule, &tile, self.uv, opacity);
    }
}
