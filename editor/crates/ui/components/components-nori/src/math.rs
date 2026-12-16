use crate::color::Hsva;
use nori::input::Key;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum ColorSelection {
    Plane,
    Hue,
    Alpha,
}

/// Match the picker axes on every renderer: value increases rightward and saturation upward.
pub fn color_selection(mut color: Hsva, control: ColorSelection, position: [f32; 2]) -> Hsva {
    let [x, y] = position.map(|value| value.clamp(0.0, 1.0));
    match control {
        ColorSelection::Plane => {
            color.value = x;
            color.saturation = 1.0 - y;
        }
        ColorSelection::Hue => color.hue = x * 360.0,
        ColorSelection::Alpha => color.alpha = x,
    }
    color
}

pub fn color_selection_key(color: Hsva, control: ColorSelection, key: Key) -> Option<Hsva> {
    let step = 1.0 / u8::MAX as f32;
    let [dx, dy] = match key {
        Key::ArrowLeft => [-1.0, 0.0],
        Key::ArrowRight => [1.0, 0.0],
        Key::ArrowUp => [0.0, -1.0],
        Key::ArrowDown => [0.0, 1.0],
        _ => return None,
    };
    let position = match control {
        ColorSelection::Plane => [color.value + dx * step, 1.0 - color.saturation + dy * step],
        ColorSelection::Hue => [(color.hue + dx + dy) / 360.0, 0.0],
        ColorSelection::Alpha => [color.alpha + (dx - dy) * step, 0.0],
    };
    Some(color_selection(color, control, position))
}
