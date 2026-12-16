//! Input adapters for the standalone playground's JSON protocol.
use crate::{Command, PointerHit};
use nori_input::{Key, KeyboardEvent, Modifiers, PointerInput, PointerSample, PointerTool};
use serde::Deserialize;

pub(super) fn deserialize_key<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<KeyboardEvent, D::Error> {
    #[derive(Deserialize)]
    struct WebKey {
        key: String,
        #[serde(flatten)]
        modifiers: Modifiers,
    }

    let WebKey { key, modifiers } = WebKey::deserialize(deserializer)?;
    let key = match key.as_str() {
        "Escape" | "Esc" | "\u{1b}" => Key::Escape,
        "Enter" | "Return" | "\r" | "\n" => Key::Enter,
        "F3" | "\u{f706}" => Key::Function(3),
        _ => Key::character(&key),
    };
    Ok(KeyboardEvent {
        key,
        modifiers,
        ..Default::default()
    })
}

pub fn key(json: &str) -> Result<KeyboardEvent, serde_json::Error> {
    let mut deserializer = serde_json::Deserializer::from_str(json);
    let event = deserialize_key(&mut deserializer)?;
    deserializer.end()?;
    Ok(event)
}

pub fn command(action: &str) -> Option<Command> {
    Some(match action {
        "left" => Command::Left,
        "right" => Command::Right,
        "up" => Command::Up,
        "down" => Command::Down,
        "home" => Command::Home,
        "end" => Command::End,
        "backspace" => Command::Backspace,
        "delete" => Command::Delete,
        "newline" => Command::Newline,
        "tab" => Command::Tab,
        "all" => Command::SelectAll,
        "format" => Command::Format,
        "undo" => Command::Undo,
        "redo" => Command::Redo,
        "complete" => Command::Complete,
        "dismiss" => Command::Dismiss,
        "comment" => Command::ToggleComment,
        "toggle-wrap" => Command::ToggleWordWrap,
        _ => return None,
    })
}

pub fn pointer(json: &str) -> Result<PointerHit, serde_json::Error> {
    #[derive(Deserialize)]
    struct WebPointer {
        id: i32,
        x: f32,
        y: f32,
        #[serde(default)]
        touch: bool,
        #[serde(default)]
        time: f64,
        #[serde(flatten)]
        modifiers: Modifiers,
        #[serde(default)]
        offset: usize,
        glyph_offset: Option<usize>,
        #[serde(default)]
        autoscroll: bool,
    }
    let p: WebPointer = serde_json::from_str(json)?;
    Ok(PointerHit {
        id: p.id,
        input: PointerInput {
            sample: PointerSample {
                position: [p.x, p.y].into(),
                time_millis: p.time as u32,
                ..Default::default()
            },
            tool: if p.touch {
                PointerTool::Touch
            } else {
                PointerTool::Mouse
            },
            modifiers: p.modifiers,
            ..Default::default()
        },
        offset: p.offset,
        glyph_offset: p.glyph_offset,
        autoscroll: p.autoscroll,
    })
}
