use super::{Align2, FontId, Rect, Ui, vec2};
use ika::{gpu::canvas::Bitmap, image::codecs::animation::Animation};
use std::time::Duration;

pub struct LoadingImage {
    frames: Vec<(u64, Bitmap)>,
    start: Instant,
    truncated: Option<(u32, String)>,
}

impl Default for LoadingImage {
    fn default() -> Self {
        let mut animation = Animation::open(include_bytes!(
            "../../../../../../assets/loading-shrimp.gif"
        ))
        .expect("bundled loading animation");
        let frames = (0..animation.frame_starts().len())
            .map(|index| {
                let time = animation.frame_starts()[index];
                let end = animation
                    .frame_starts()
                    .get(index + 1)
                    .copied()
                    .unwrap_or(animation.duration);
                let (_, raster) = animation.frame_at(time).expect("loading frame");
                let bitmap = Bitmap::new(raster.size(), raster.rgba8().expect("loading pixels"))
                    .expect("loading image");
                (end.as_nonnegative_nanos(), bitmap)
            })
            .collect();
        Self {
            frames,
            start: Instant::now(),
            truncated: None,
        }
    }
}

impl LoadingImage {
    pub(super) fn draw(&mut self, ui: &mut Ui<'_>, body: Rect, status: &str, filename: &str) {
        let now = Instant::now();
        let duration = self.frames.last().expect("loading frames").0;
        let elapsed = (now - self.start).as_nanos() % u128::from(duration);
        let index = self
            .frames
            .partition_point(|(end, _)| u128::from(*end) <= elapsed);
        let (end, bitmap) = &self.frames[index];
        ui.controls
            .redraw_at(now + Duration::from_nanos(*end - elapsed as u64));

        let title = if status.is_empty() {
            "Loading project…"
        } else {
            status
        };
        let center = body.center();
        let height = (body.height() - 76.).clamp(0., 180.);
        let top = (center.y - (height + 76.) * 0.5).round();
        ui.draw(
            nori_ui::Image(bitmap),
            Rect::from_xywh(center.x - 80., top, 160., height),
        );
        let ink = ui.colors().foreground;
        let label = vec2(center.x, top + height + 28.);
        ui.painter.text(
            label,
            Align2::CENTER_CENTER,
            title,
            FontId::proportional(20.).semibold(),
            ink,
        );
        let font = FontId::body();
        let width = (body.width() - 32.).clamp(0., 48. * font.width("0"));
        let key = width.to_bits();
        let text = if font.width(filename) <= width {
            filename
        } else {
            if self.truncated.as_ref().is_none_or(|(w, _)| *w != key) {
                let half = (filename.chars().count() / 2).min(24);
                let mut fitted = "…".to_owned();
                for count in (1..=half).rev() {
                    let left = filename.char_indices().nth(count).unwrap().0;
                    let right = filename.char_indices().rev().nth(count - 1).unwrap().0;
                    let candidate = format!("{}…{}", &filename[..left], &filename[right..]);
                    if font.width(&candidate) <= width {
                        fitted = candidate;
                        break;
                    }
                }
                self.truncated = Some((key, fitted));
            }
            self.truncated.as_ref().unwrap().1.as_str()
        };
        ui.painter.text(
            label + vec2(0., 38.),
            Align2::CENTER_CENTER,
            text,
            font,
            ink.alpha_multiply(0.7),
        );
    }
}

use web_time::Instant;
