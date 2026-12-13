//! Color selection is a draft. The host chooses how to confirm and persist it.
use crate::{
    Color, Rect, Vec2,
    canvas::{Stroke, TimelinePainter, ika_rect, vec2},
};
use ColorSelection::{Alpha, Hue, Plane};
use ika::draw::{Corners, Path, Point};
use nori_ui::{Frame, Icon, Label, Role, Theme};
pub use shrimply_components_core::math::ColorSelection;
use shrimply_components_core::{
    color::{Hsva, PALETTE, color_hex, color_label, picker::*},
    math::{color_selection, color_selection_key},
};
use std::hash::Hash;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PickerAction {
    Adjust(ColorSelection),
    Palette(usize),
    Recent(usize),
}

pub struct ColorPicker {
    draft: Hsva,
    alpha: bool,
    recent: Vec<Color<u8>>,
    // Store unclipped tracks in the pointer coordinate space. A partially
    // visible plane still represents the same range during a scroll.
    tracks: [Option<Rect>; 3],
}

const THUMB: f32 = THUMB_RADIUS as f32;
const BAR: f32 = BAR_SIZE as f32;
const TRACK: f32 = TRACK_SIZE as f32;
const GAP: f32 = 10.;
const MARGIN: f32 = 24.;
const COLUMNS: usize = PALETTE.len() / 5;

impl ColorPicker {
    pub fn new(mut color: Color<u8>, with_alpha: bool) -> Self {
        if !with_alpha {
            color.a = 255;
        }
        Self {
            draft: Hsva::from_color(color),
            alpha: with_alpha,
            recent: Vec::new(),
            tracks: [None; 3],
        }
    }
    pub fn recent(mut self, colors: Vec<Color<u8>>) -> Self {
        self.recent.clear();
        for mut color in colors
            .into_iter()
            .take(shrimply_components_core::color::RECENT_LIMIT)
        {
            if !self.alpha {
                color.a = u8::MAX;
            }
            if !self.recent.contains(&color) {
                self.recent.push(color);
            }
        }
        self
    }
    pub fn color(&self) -> Color<u8> {
        self.draft.color()
    }
    pub fn hex(&self) -> String {
        color_hex(self.color(), self.alpha)
    }
    pub fn parse(&self, text: &str) -> Option<Color<u8>> {
        let trimmed = text.trim();
        let parsed = if trimmed.starts_with('#') || !trimmed.bytes().all(|b| b.is_ascii_hexdigit())
        {
            panko::parse_css_color(trimmed)
        } else {
            shrimply_components_core::color::parse_hex(trimmed, true)
        };
        parsed.filter(|c| self.alpha || c.a == 255)
    }
    pub fn select(&mut self, mut color: Color<u8>) {
        if !self.alpha {
            color.a = 255;
        }
        self.draft = self.draft.update_color(color);
    }
    pub fn activate(&mut self, action: PickerAction) {
        match action {
            PickerAction::Palette(i) => self.select(PALETTE[i].1),
            PickerAction::Recent(i) => self.select(self.recent[i]),
            PickerAction::Adjust(_) => {}
        }
    }
    pub fn arrow(&mut self, axis: ColorSelection, key: &str) {
        if let Some(value) = color_selection_key(self.draft, axis, key) {
            self.draft = value;
        }
    }
    pub fn drag(&mut self, axis: ColorSelection, point: Vec2) {
        let Some(track) = self.tracks[axis as usize] else {
            return;
        };
        let v = (point - track.min) / track.size().max(Vec2::ONE);
        self.draft = color_selection(
            self.draft,
            axis,
            if axis == Hue { [v.y, 0.] } else { [v.x, v.y] },
        );
    }
    pub fn saturation(&self) -> f32 {
        self.draft.saturation * 255.
    }
    pub fn set_saturation(&mut self, value: f32) {
        self.draft = color_selection(self.draft, Plane, [self.draft.value, 1. - value / 255.]);
    }
    pub fn range(&self, axis: ColorSelection) -> (f32, f32) {
        match axis {
            Hue => (self.draft.hue, 360.),
            Plane => (self.draft.value * 255., 255.),
            Alpha => (self.draft.alpha * 255., 255.),
        }
    }
    pub fn set_value(&mut self, axis: ColorSelection, value: f32) {
        self.draft = color_selection(
            self.draft,
            axis,
            [value / self.range(axis).1, 1. - self.draft.saturation],
        );
    }
    pub fn layout(&self, width: f32) -> Layout {
        let stacked = width + 2. * MARGIN <= 760.;
        let side = if width + 2. * MARGIN <= 430. {
            200.
        } else {
            SELECTION_SIZE as f32
        }
        .min(width - BAR - GAP)
        .max(1.);
        let selector = vec2(
            side + BAR + GAP,
            36. + GAP + side + if self.alpha { GAP + BAR } else { 0. },
        );
        let palette_width = if stacked {
            width
        } else {
            width - selector.x - 2. * MARGIN
        };
        let cell = ((palette_width - 4. * (COLUMNS - 1) as f32) / COLUMNS as f32).clamp(1., 32.);
        let palette_height = 5. * cell
            + 8.
            + if self.recent.is_empty() {
                0.
            } else {
                32. + cell
            };
        Layout {
            selector,
            cell,
            stacked,
            height: if stacked {
                selector.y + 2. * MARGIN + palette_height
            } else {
                selector.y.max(palette_height)
            },
            palette_offset: if stacked {
                vec2(0., selector.y + 2. * MARGIN)
            } else {
                vec2(selector.x + 2. * MARGIN, 0.)
            },
        }
    }

    fn draw_slider<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        axis: ColorSelection,
        label: &str,
        id: A,
        area: Rect,
    ) {
        let track = track(area, axis);
        self.tracks[axis as usize] = Some(ui.surface_bounds(track));
        let draft = self.draft;
        let current = self.color();
        ui.interactive_control(
            id,
            label,
            area,
            Role::Slider,
            false,
            false,
            4.0,
            |ui, state| {
                let painter = &ui.painter;
                let radius = TRACK * 0.5;
                if axis == Plane {
                    let [vertical, horizontal] = plane_stops(draft.hue);
                    gradient(painter, track, true, 0., stops(vertical));
                    gradient(painter, track, false, 0., stops(horizontal));
                    let point = track.min + track.size() * vec2(draft.value, 1. - draft.saturation);
                    let clip = painter.with_clip_rect(track);
                    let lines = [
                        [vec2(track.left(), point.y), vec2(track.right(), point.y)],
                        [vec2(point.x, track.top()), vec2(point.x, track.bottom())],
                    ];
                    clip.stroke_segments(
                        lines,
                        Stroke::new(2., Color::<f32>::BLACK.alpha_multiply(0.32)),
                    );
                    clip.stroke_segments(lines, Stroke::new(1., Color::WHITE));
                    if state.focused {
                        painter.focus_ring(track, 0., ui.colors().primary);
                    }
                    return;
                }
                let center = if axis == Hue {
                    gradient(painter, track, true, radius, hue_stops());
                    vec2(
                        track.center().x,
                        track.top() + draft.hue / 360. * track.height(),
                    )
                } else {
                    checker(painter, track, radius);
                    gradient(painter, track, false, radius, stops(alpha_stops(current)));
                    vec2(track.left() + draft.alpha * track.width(), track.center().y)
                };
                let shadow = Color::<f32>::BLACK.alpha_multiply(0.35);
                painter.circle_filled(center + Vec2::Y, THUMB, shadow);
                painter.circle_filled(center, THUMB, Color::from_rgb8(235, 235, 235));
                painter.circle_stroke(
                    center,
                    THUMB,
                    if state.focused {
                        Stroke::new(2., ui.colors().primary)
                    } else {
                        Stroke::new(1., shadow)
                    },
                );
            },
        );
    }

    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        &mut self,
        ui: &mut Frame<'_, A, T>,
        bounds: Rect,
        action: impl Fn(PickerAction) -> A,
        entry: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        let Layout {
            selector,
            cell,
            stacked,
            palette_offset,
            ..
        } = self.layout(bounds.width());
        let x = if stacked {
            bounds.center().x - selector.x * 0.5
        } else {
            bounds.left()
        };
        let y = bounds.top();
        let side = selector.x - BAR - GAP;
        sample(
            &ui.painter,
            Rect::from_xywh(x, y, 36., 36.),
            self.color(),
            8.,
        );
        entry(ui, Rect::from_xywh(x + 44., y, selector.x - 44., 36.));
        let plane = Rect::from_xywh(x + BAR + GAP, y + 36. + GAP, side, side);
        for (axis, label, area) in [
            (Hue, "Hue", Rect::from_xywh(x, plane.top(), BAR, side)),
            (Plane, "Saturation and value", plane),
            (
                Alpha,
                "Opacity",
                Rect::from_xywh(plane.left(), plane.bottom() + GAP, side, BAR),
            ),
        ] {
            if axis != Alpha || self.alpha {
                self.draw_slider(ui, axis, label, action(PickerAction::Adjust(axis)), area);
            }
        }
        let origin = bounds.min + palette_offset;
        let width = bounds.width() - palette_offset.x;
        ui.divider(
            if stacked {
                Rect::from_xywh(bounds.left(), origin.y - MARGIN, width, 1.)
            } else {
                Rect::from_xywh(origin.x - MARGIN, y, 1., bounds.height())
            },
            false,
        );
        let current = self.color();
        let step = (width + 4.) / COLUMNS as f32;
        for (column, colors) in PALETTE.as_chunks::<5>().0.iter().enumerate() {
            let pos = origin + vec2(column as f32 * step, 0.);
            let column_rect = Rect::from_min_size(pos, vec2(step - 4., cell * 5. + 8.));
            ui.with_rounded_clip(column_rect, 9.5, |ui| {
                for (i, &(name, color)) in colors.iter().enumerate() {
                    let rect = Rect::from_min_size(
                        pos + vec2(0., i as f32 * (cell + 2.)),
                        vec2(step - 4., cell),
                    );
                    draw_swatch(
                        ui,
                        action(PickerAction::Palette(column * 5 + i)),
                        name,
                        color,
                        color == current,
                        rect,
                        0.,
                    );
                }
            });
        }
        if !self.recent.is_empty() {
            let origin = origin + vec2(0., 5. * cell + 14.);
            ui.draw(
                Label::new("Recent"),
                Rect::from_min_size(origin, vec2(width, 20.)),
            );
            for (i, &color) in self.recent.iter().enumerate() {
                let rect = Rect::from_min_size(
                    origin + vec2(i as f32 * (cell + 6.), 26.),
                    Vec2::splat(cell),
                );
                draw_swatch(
                    ui,
                    action(PickerAction::Recent(i)),
                    &color_label(color, true),
                    color,
                    color == current,
                    rect,
                    9.5,
                );
            }
        }
    }
}

fn draw_swatch<A: Copy + Eq + Hash, T: Theme>(
    ui: &mut Frame<'_, A, T>,
    id: A,
    label: &str,
    color: Color<u8>,
    selected: bool,
    rect: Rect,
    radius: f32,
) {
    ui.interactive_control(
        id,
        label,
        rect,
        Role::ListBoxOption,
        selected,
        false,
        0.,
        |ui, state| {
            let p = &ui.painter;
            sample(p, rect, color, radius);
            let light =
                30 * u32::from(color.r) + 59 * u32::from(color.g) + 11 * u32::from(color.b) > 12750;
            let ink = if light {
                Color::<f32>::from(Color::from_rgb_u32(0x000006)).alpha_multiply(0.75)
            } else {
                Color::WHITE
            };
            if selected {
                nori_ui::icon(
                    p,
                    "object-select-symbolic",
                    Rect::from_center_size(rect.center(), Vec2::splat(Icon::SIZE)),
                    ink,
                );
            }
            if state.focused {
                p.focus_ring(rect.outset(Vec2::splat(-2.)), radius.max(4.), ink);
            }
        },
    );
}

pub struct Layout {
    selector: Vec2,
    cell: f32,
    stacked: bool,
    pub height: f32,
    pub palette_offset: Vec2,
}
fn track(bounds: Rect, axis: ColorSelection) -> Rect {
    let inset = (BAR - TRACK) * 0.5;
    match axis {
        Hue => bounds.outset(vec2(-inset, -THUMB)),
        Alpha => bounds.outset(vec2(-THUMB, -inset)),
        Plane => bounds,
    }
}
fn stops([start, end]: [Color<u8>; 2]) -> [(f64, Color<u8>); 2] {
    [(0., start), (1., end)]
}
fn gradient<const N: usize>(
    p: &TimelinePainter<'_>,
    r: Rect,
    vertical: bool,
    radius: f32,
    colors: [(f64, Color<u8>); N],
) {
    p.linear_gradient(
        r,
        vertical,
        Corners::Round(radius),
        colors.map(|(t, c)| (t as f32, Color::from(c))),
    );
}
fn checker(p: &TimelinePainter<'_>, r: Rect, radius: f32) {
    thread_local! {
        static CACHE: std::cell::RefCell<Vec<((usize, usize), Path)>> = Default::default();
    }
    let side = CHECKER_SIZE as f32;
    let light = CHECKER_LIGHT as f32;
    let dark = CHECKER_DARK as f32;
    let cols = (r.width() / side).ceil() as usize;
    let rows = (r.height() / side).ceil() as usize;
    let canvas = p.canvas();
    canvas.save();
    canvas.clip_rect(ika_rect(r), p.corners(r, radius));
    p.rect_filled(r, 0., Color::from_rgb(light, light, light));
    canvas.translate(r.min);
    CACHE.with_borrow_mut(|cache| {
        if let Some(pos) = cache.iter().position(|(key, _)| *key == (cols, rows)) {
            p.path_filled(&cache[pos].1, Color::from_rgb(dark, dark, dark));
            return;
        }
        let mut path = Path::builder();
        for y in 0..rows {
            let top = y as f32 * side;
            for x in (y % 2..cols).step_by(2) {
                let left = x as f32 * side;
                path.begin(Point::new(left, top));
                path.line_to(Point::new(left + side, top));
                path.line_to(Point::new(left + side, top + side));
                path.line_to(Point::new(left, top + side));
                path.end(true);
            }
        }
        let built = path.build();
        p.path_filled(&built, Color::from_rgb(dark, dark, dark));
        if cache.len() >= 8 {
            cache.remove(0);
        }
        cache.push(((cols, rows), built));
    });
    canvas.restore();
}
fn sample(p: &TimelinePainter<'_>, rect: Rect, color: Color<u8>, radius: f32) {
    if color.a < 255 {
        checker(p, rect, radius);
    }
    p.rect_filled(rect, radius, Color::from(color));
}

/// A circular sample that preserves the picker's alpha checkerboard.
pub struct Swatch(pub Color<u8>);

impl<A, T: Theme> nori_ui::Component<A, T> for Swatch {
    fn draw(self, ui: &mut Frame<'_, A, T>, bounds: Rect) {
        sample(&ui.painter, bounds, self.0, bounds.width() * 0.5);
    }
}

pub fn color_row<'a, A>(
    title: &'a str,
    value: &'a str,
    action: A,
    color: Color<u8>,
) -> nori_ui::ValueRow<'a, A, Swatch> {
    nori_ui::ValueRow::new(title, value, action, Swatch(color))
}
