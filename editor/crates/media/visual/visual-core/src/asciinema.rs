use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::Arc,
};

use ika::{
    asciinema::{CursorStyle, Recording, Style, ThemePreset},
    draw::Rect,
    fonts::Font,
    gpu::canvas::Canvas,
};
use shrimply_project_document::project::{
    AsciinemaItem, CanvasSize, FontFamily, Time, VideoItem, VideoItemContent,
};
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve, resolve_bool,
};

use crate::generated::{self, CanvasContentKey, GeneratedVisual, VectorOperation};

fn font_from_families(families: &[FontFamily]) -> Option<Font> {
    let mut names: Vec<String> = families
        .iter()
        .map(|f| f.name().trim())
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .collect();
    if names.is_empty() {
        return None;
    }
    if !names.iter().any(|n| n.eq_ignore_ascii_case("monospace")) {
        names.push("monospace".to_owned());
    }
    Some(Font::Family(names.into()))
}

pub fn resolve_style(
    asciinema: &AsciinemaItem,
    evaluation: &VisualEvaluation,
    expressions: &mut TransformExpressionCache,
) -> Style {
    Style {
        theme: ThemePreset::from_name(asciinema.theme.as_str()).unwrap_or(ThemePreset::Auto),
        font: font_from_families(&asciinema.font_families),
        font_size: resolve(&asciinema.font_size, evaluation, expressions),
        line_height: resolve(&asciinema.line_height, evaluation, expressions),
        padding: resolve(&asciinema.padding, evaluation, expressions),
        show_cursor: resolve_bool(&asciinema.show_cursor, evaluation, expressions),
        cursor_style: CursorStyle::from_name(asciinema.cursor_style.as_str())
            .unwrap_or(CursorStyle::Block),
        cursor_blink: resolve_bool(&asciinema.cursor_blink, evaluation, expressions),
    }
}

#[derive(Clone, Eq, Hash, PartialEq)]
pub struct RasterKey {
    fingerprint: u64,
    event_index: usize,
    cursor_visible: bool,
    theme: ThemePreset,
    cursor_style: CursorStyle,
    font_hash: u64,
    font_epoch: ika::fonts::FontEpoch,
    metrics: [u32; 5],
}

pub struct PreparedAsciinema {
    recording: Arc<Recording>,
    style: Style,
    time_seconds: f64,
    bounds: Rect,
    key: RasterKey,
}

impl PreparedAsciinema {
    pub fn prepare(
        recording: Arc<Recording>,
        item: &VideoItem,
        source_time: Time,
        evaluation: &VisualEvaluation,
        expressions: &mut TransformExpressionCache,
    ) -> Result<Self, String> {
        let VideoItemContent::Asciinema(settings) = &item.content else {
            return Err("Asciinema visual received non-asciinema item".into());
        };
        let style = resolve_style(settings, evaluation, expressions);
        let time_seconds = panko_core::fraction_as_f64(source_time.seconds).max(0.0);
        let [nat_w, nat_h] = ika::asciinema::natural_size(&recording, &style);
        let src_w = if item.source_width > 0 {
            item.source_width as f32
        } else {
            nat_w
        };
        let src_h = if item.source_height > 0 {
            item.source_height as f32
        } else {
            nat_h
        };
        let ox = (src_w - nat_w) * 0.5;
        let oy = (src_h - nat_h) * 0.5;
        let bounds = Rect::new([ox, oy].into(), [ox + nat_w, oy + nat_h].into());

        let mut font_hasher = DefaultHasher::new();
        settings.font_families.hash(&mut font_hasher);
        let key = RasterKey {
            fingerprint: recording.fingerprint(),
            event_index: recording.event_index_at(time_seconds),
            cursor_visible: style.cursor_visible_at(time_seconds),
            theme: style.theme,
            cursor_style: style.cursor_style,
            font_hash: font_hasher.finish(),
            font_epoch: ika::fonts::system_font_epoch(),
            metrics: [
                style.clamped_font_size().to_bits(),
                style.clamped_line_height().to_bits(),
                style.clamped_padding().to_bits(),
                item.source_width,
                item.source_height,
            ],
        };
        Ok(Self {
            recording,
            style,
            time_seconds,
            bounds,
            key,
        })
    }

    pub fn draw_on(&self, canvas: &Canvas, operations: &[VectorOperation]) -> Result<(), String> {
        generated::draw_ika_operations(canvas, operations, &mut || {
            ika::asciinema::draw(
                canvas,
                &self.recording,
                self.time_seconds,
                &self.style,
                self.bounds,
                1.0,
            )
        })
    }
}

impl GeneratedVisual for PreparedAsciinema {
    fn supports_local_raster(&self) -> bool {
        true
    }

    fn cache_key(&self) -> Option<CanvasContentKey> {
        Some(CanvasContentKey::Asciinema(self.key.clone()))
    }

    fn record(
        &self,
        render_size: CanvasSize,
        canvas_size: CanvasSize,
        operations: &[VectorOperation],
    ) -> Result<Canvas, String> {
        let canvas = generated::ika_canvas(render_size, canvas_size);
        self.draw_on(&canvas, operations)?;
        Ok(canvas)
    }
}
