use std::fs;
use std::path::Path;

use panko_core::{Fraction, time_from_frame};
use shrimply_project_document::{
    CaptionEdgeStyle, CaptionFont, CaptionItem, Color, HorizontalAlign, VerticalAlign,
};

use crate::math;

pub fn read(path: &Path, fps: Fraction) -> Result<Vec<CaptionItem>, String> {
    let frame_step = time_from_frame(1, fps).ok_or_else(|| "invalid project FPS".to_string())?;
    let source = fs::read_to_string(path)
        .map_err(|error| format!("could not read subtitles {}: {error}", path.display()))?;
    let mut events = false;
    let mut items = Vec::new();
    for line in source.lines() {
        if line == "[Events]" {
            events = true;
            continue;
        }
        if line.starts_with('[') {
            events = false;
            continue;
        }
        if !events {
            continue;
        }
        let Some(value) = line.strip_prefix("Dialogue: ") else {
            continue;
        };
        let mut fields = value.splitn(10, ',');
        let (Some(_), Some(start_str), Some(end_str), Some(text)) =
            (fields.next(), fields.next(), fields.next(), fields.nth(6))
        else {
            return Err(format!("invalid ASS dialogue in {}", path.display()));
        };
        let start =
            math::time(ass_centiseconds(start_str)?, Fraction::from(100u32)).snapped(frame_step);
        let end = math::time(ass_centiseconds(end_str)?, Fraction::from(100u32))
            .snapped(frame_step)
            .max(start.saturating_add(frame_step));
        let mut item = CaptionItem::new(
            start,
            end,
            text.replace("\\N", "\n")
                .replace("\\n", "\n")
                .replace("\\h", " "),
        );
        item.styling_enabled = true;
        item.layout_enabled = true;
        item.h_align = HorizontalAlign::Center;
        item.v_align = VerticalAlign::Bottom;
        item.position_x = 50;
        item.position_y = 96;
        item.text_color = Color::<u8>::WHITE;
        item.background_color = Color::<u8>::TRANSPARENT;
        item.edge_color = Color::<u8>::BLACK;
        item.edge_style = CaptionEdgeStyle::Glow;
        item.font = CaptionFont::Roboto;
        item.font_scale = 100;
        items.push(item);
    }
    Ok(items)
}

fn ass_centiseconds(value: &str) -> Result<i64, String> {
    let mut parts = value.split([':', '.']);
    let err = || format!("invalid ASS time {value:?}");
    let parse = |part: Option<&str>| part.ok_or_else(err)?.parse::<i64>().map_err(|_| err());
    let (h, m, s, cs) = (
        parse(parts.next())?,
        parse(parts.next())?,
        parse(parts.next())?,
        parse(parts.next())?,
    );
    if parts.next().is_some() {
        return Err(err());
    }
    Ok(((h * 60 + m) * 60 + s) * 100 + cs)
}
