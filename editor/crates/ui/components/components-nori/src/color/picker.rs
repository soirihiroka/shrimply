//! Shared color picker constants and gradient stops.
use panko::Color;

pub const SELECTION_SIZE: i32 = 300;
pub const BAR_SIZE: i32 = 24;
pub const TRACK_SIZE: f64 = 16.0;
pub const THUMB_RADIUS: f64 = 10.0;
pub const CHECKER_SIZE: f64 = 8.0;
pub const CHECKER_DARK: f64 = 0.72;
pub const CHECKER_LIGHT: f64 = 0.9;

pub fn hue_stops() -> [(f64, Color<u8>); 7] {
    std::array::from_fn(|index| {
        let position = index as f64 / 6.0;
        (position, Color::from_hsv(position as f32 * 360.0, 1.0, 1.0))
    })
}

pub fn plane_stops(hue: f32) -> [[Color<u8>; 2]; 2] {
    [
        [Color::from_hsv(hue, 1.0, 1.0), Color::WHITE],
        [Color::BLACK, Color::TRANSPARENT],
    ]
}

pub fn alpha_stops(color: Color<u8>) -> [Color<u8>; 2] {
    [
        Color::new(color.r, color.g, color.b, 0),
        Color::from_rgb(color.r, color.g, color.b),
    ]
}
