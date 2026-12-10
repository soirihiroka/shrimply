//! Overlay scrollbar geometry in logical points.

// libadwaita's idle overlay indicator: 3px thumb, 4px cross-axis margins,
// 9px along-axis margins and a 40px minimum thumb (CSS pixels at 96 DPI).
// https://github.com/GNOME/libadwaita/blob/main/src/stylesheet/widgets/_scrolling.scss
pub const CSS_PIXEL_PT: f64 = 3. / 4.;
pub const THICKNESS: f64 = nori_theme::ScrollbarLayout::OVERLAY.thickness[0] as f64 * CSS_PIXEL_PT;
const CROSS_MARGIN: f64 = nori_theme::ScrollbarLayout::OVERLAY.edge_inset[0] as f64 * CSS_PIXEL_PT;
const END_MARGIN: f64 = nori_theme::ScrollbarLayout::OVERLAY.end_inset as f64 * CSS_PIXEL_PT;
pub const OUTLINE: f64 = CSS_PIXEL_PT;
pub const THUMB_ALPHA: f32 = 0.20;
pub const OUTLINE_ALPHA: f32 = 0.35;
pub const GUTTER: f64 = 2. * CROSS_MARGIN + THICKNESS;
const MIN_THUMB: f64 = nori_theme::ScrollbarLayout::OVERLAY.min_thumb * CSS_PIXEL_PT;

#[derive(Clone, Debug, PartialEq)]
pub struct Scrollbar {
    pub axis: usize,
    pub track: [f64; 4],
    pub thumb: [f64; 4],
}

pub fn bars(
    viewport: [f64; 4],
    range: [f64; 2],
    offset: [f64; 2],
    shown: [bool; 2],
) -> Vec<Scrollbar> {
    if !shown.into_iter().any(|value| value) {
        return Vec::new();
    }
    let mut bars = Vec::with_capacity(2);
    for axis in 0..2 {
        if !shown[axis] {
            continue;
        }
        let cross = 1 - axis;
        let length = viewport[axis + 2] - viewport[axis];
        let start = viewport[axis] + END_MARGIN;
        let end = viewport[axis + 2] - END_MARGIN - if shown[cross] { GUTTER } else { 0. };
        let track_length = (end - start).max(0.);
        if track_length == 0. || viewport[cross + 2] - viewport[cross] < GUTTER {
            continue;
        }
        let (thumb_offset, thumb_length) = super::thumb(
            track_length,
            length,
            range[axis],
            offset[axis],
            MIN_THUMB,
            1.0,
        );
        let thumb_start = start + thumb_offset;
        let mut track = viewport;
        track[axis] = start;
        track[axis + 2] = end;
        track[cross] = viewport[cross + 2] - CROSS_MARGIN - THICKNESS;
        track[cross + 2] = viewport[cross + 2] - CROSS_MARGIN;
        let mut thumb = track;
        thumb[axis] = thumb_start;
        thumb[axis + 2] = thumb_start + thumb_length;
        bars.push(Scrollbar { axis, track, thumb });
    }
    bars
}
