use super::super::*;

#[allow(clippy::too_many_arguments)]
pub(in crate::drawing) fn draw_item_transitions(
    painter: &TimelinePainter,
    key: &crate::project::ItemAddress,
    start: Time,
    end: Time,
    mut intro: Option<Time>,
    mut outro: Option<Time>,
    focused: Option<&(crate::project::ItemAddress, TransitionSide)>,
    drag: Option<&TransitionDrag>,
    x: f64,
    y: f64,
    view: TimelineViewState,
    color: Color,
) {
    if let Some(drag) = drag.filter(|drag| &drag.key == key) {
        let value = (!drag.remove).then_some(drag.target_timeline_duration);
        match drag.side {
            TransitionSide::Intro => intro = value,
            TransitionSide::Outro => outro = value,
        }
    }
    let start_x = x + (start.as_secs_f64() - view.scroll_seconds) / view.seconds_per_pixel;
    let end_x = x + (end.as_secs_f64() - view.scroll_seconds) / view.seconds_per_pixel;
    for (side, duration) in [
        (TransitionSide::Intro, intro),
        (TransitionSide::Outro, outro),
    ] {
        let Some(duration) = duration.filter(|duration| *duration > Time::ZERO) else {
            continue;
        };
        let boundary_x = match side {
            TransitionSide::Intro => {
                x + (start.saturating_add(duration).as_secs_f64() - view.scroll_seconds)
                    / view.seconds_per_pixel
            }
            TransitionSide::Outro => {
                x + (end.saturating_sub(duration).as_secs_f64() - view.scroll_seconds)
                    / view.seconds_per_pixel
            }
        };
        let mut path = skia_safe::PathBuilder::new();
        match side {
            TransitionSide::Intro => {
                path.move_to((start_x as f32, y as f32));
                path.line_to((start_x as f32, (y + TRACK_HEIGHT) as f32));
                path.line_to((boundary_x as f32, y as f32));
            }
            TransitionSide::Outro => {
                path.move_to((boundary_x as f32, y as f32));
                path.line_to((end_x as f32, y as f32));
                path.line_to((end_x as f32, (y + TRACK_HEIGHT) as f32));
            }
        }
        path.close();
        let path = path.detach();
        painter.path_filled(&path, color.alpha_multiply(0.24));
        let selected =
            focused.is_some_and(|(focused, focused_side)| focused == key && *focused_side == side);
        painter.path_stroke(
            &path,
            Stroke::new(if selected { 2.0 } else { 1.0 }, color.alpha_multiply(0.9)),
        );
        if selected {
            painter.rect_filled(rect(boundary_x - 3.0, y, 6.0, 7.0), 1, color);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(in crate::drawing) fn draw_clip_transition(
    painter: &TimelinePainter,
    key: &crate::project::ItemAddress,
    cut: Time,
    duration: Time,
    focused: Option<&(crate::project::ItemAddress, TransitionSide)>,
    drag_duration: Option<Option<Time>>,
    x: f64,
    y: f64,
    view: TimelineViewState,
    color: Color,
) {
    let duration = match drag_duration {
        Some(drag_duration) => match drag_duration {
            Some(duration) => duration,
            None => return,
        },
        None => duration,
    };
    let half = crate::math::clip_transition_half_duration(duration);
    let start_x =
        x + (cut.saturating_sub(half).as_secs_f64() - view.scroll_seconds) / view.seconds_per_pixel;
    let end_x =
        x + (cut.saturating_add(half).as_secs_f64() - view.scroll_seconds) / view.seconds_per_pixel;
    let transition_rect = rect(start_x, y, (end_x - start_x).max(1.0), TRACK_HEIGHT);
    painter.rect_filled(transition_rect, 0, color.alpha_multiply(0.3));
    let selected =
        focused.is_some_and(|(focused, side)| focused == key && *side == TransitionSide::Outro);
    if selected {
        painter.rect_stroke(
            transition_rect,
            0,
            Stroke::new(2.0, color.alpha_multiply(0.9)),
            StrokeKind::Inside,
        );
        painter.rect_filled(rect(start_x - 3.0, y, 6.0, 7.0), 1, color);
        painter.rect_filled(rect(end_x - 3.0, y, 6.0, 7.0), 1, color);
    }
}

pub fn row_y(row: usize) -> f64 {
    RULER_HEIGHT + row as f64 * TRACK_HEIGHT
}

pub fn row_screen_y(row: usize, view: TimelineViewState) -> f64 {
    row_y(row) - view.scroll_y
}

pub(in crate::drawing) fn draw_selected_track_fill(
    painter: &TimelinePainter,
    selected_tracks: &[crate::project::TrackAddress],
    address: &crate::project::TrackAddress,
    x: f64,
    y: f64,
    width: f64,
) {
    if selected_tracks.contains(address) {
        let foreground = crate::theme::current().view_fg;
        let fill = foreground.alpha_multiply(TRACK_SELECTION_ROW_ALPHA);
        let edge = foreground.alpha_multiply(TRACK_SELECTION_EDGE_ALPHA);
        let height = (TRACK_HEIGHT - 1.0).max(1.0);
        painter.rect_filled(rect(x, y, width, height), 0, fill);
        painter.rect_filled(rect(x, y, width, 1.0), 0, edge);
        painter.rect_filled(rect(x, y + height - 1.0, width, 1.0), 0, edge);
    }
}

pub(in crate::drawing) fn draw_track_divider(
    painter: &TimelinePainter,
    x: f64,
    y: f64,
    width: f64,
) {
    shrimply_timeline_paint_skia::draw_track_divider(
        painter,
        x,
        y,
        width,
        crate::theme::current().sidebar_shade,
    );
}

pub(in crate::drawing) struct TinyItems {
    timeline_x: f64,
    normal: TinyItemColumns,
    selected: TinyItemColumns,
    selected_subpixel: Vec<bool>,
}

struct TinyItemColumns {
    fill: Vec<bool>,
    edges: Vec<bool>,
}

impl TinyItems {
    pub fn new(timeline_x: f64, timeline_width: f64) -> Self {
        let width = timeline_width.ceil() as usize;
        let columns = || TinyItemColumns {
            fill: vec![false; width],
            edges: vec![false; width + 1],
        };
        Self {
            timeline_x,
            normal: columns(),
            selected: columns(),
            selected_subpixel: vec![false; width],
        }
    }

    pub fn add(&mut self, x: f64, width: f64, pixel_width: f64, selected: bool) -> bool {
        if selected && pixel_width < SUBPIXEL_ITEM_WIDTH {
            add_tiny_item_fill(&mut self.selected_subpixel, self.timeline_x, x, width);
            return true;
        }

        let columns = if selected {
            &mut self.selected
        } else {
            &mut self.normal
        };
        add_tiny_item(
            &mut columns.fill,
            &mut columns.edges,
            self.timeline_x,
            x,
            width,
        );
        false
    }

    pub fn draw_fills(&self, painter: &TimelinePainter, y: f64, fill: Color, highlight: Color) {
        use shrimply_timeline_paint_skia::decoration::item_fill;

        draw_tiny_item_fill(painter, &self.normal.fill, self.timeline_x, y, fill);
        draw_tiny_item_fill(
            painter,
            &self.selected.fill,
            self.timeline_x,
            y,
            item_fill(fill, Some(highlight)),
        );
    }

    pub fn draw_borders(&self, painter: &TimelinePainter, y: f64, highlight: Color) {
        for (columns, color) in [
            (&self.normal, crate::theme::current().sidebar_border),
            (&self.selected, highlight),
        ] {
            draw_tiny_item_edges(painter, &columns.edges, self.timeline_x, y, color);
            draw_tiny_item_horizontal_edges(painter, &columns.fill, self.timeline_x, y, color);
        }
        draw_tiny_item_fill(
            painter,
            &self.selected_subpixel,
            self.timeline_x,
            y,
            highlight,
        );
    }
}

fn add_tiny_item(
    columns: &mut [bool],
    edges: &mut [bool],
    timeline_x: f64,
    item_x: f64,
    item_width: f64,
) {
    add_tiny_item_fill(columns, timeline_x, item_x, item_width);
    for edge_x in [item_x, item_x + item_width] {
        let edge = ((edge_x - timeline_x).round().max(0.0) as usize).min(edges.len() - 1);
        edges[edge] = true;
    }
}

fn add_tiny_item_fill(columns: &mut [bool], timeline_x: f64, item_x: f64, item_width: f64) {
    let first = ((item_x - timeline_x).floor().max(0.0) as usize).min(columns.len());
    let end = ((item_x + item_width - timeline_x).ceil().max(0.0) as usize).min(columns.len());
    columns[first..end].fill(true);
}

fn draw_tiny_item_fill(
    painter: &TimelinePainter,
    columns: &[bool],
    timeline_x: f64,
    y: f64,
    color: Color,
) {
    let mut segments = Vec::new();
    let mut column = 0;
    while column < columns.len() {
        if !columns[column] {
            column += 1;
            continue;
        }
        let start = column;
        while column < columns.len() && columns[column] {
            column += 1;
        }
        let center_y = (y + TRACK_HEIGHT * 0.5) as f32;
        segments.extend([
            vec2((timeline_x + start as f64) as f32, center_y),
            vec2((timeline_x + column as f64) as f32, center_y),
        ]);
    }
    painter.line_segments(&segments, Stroke::new(TRACK_HEIGHT as f32, color));
}

fn draw_tiny_item_edges(
    painter: &TimelinePainter,
    edges: &[bool],
    timeline_x: f64,
    y: f64,
    color: Color,
) {
    let mut segments = Vec::new();
    for (column, edge) in edges.iter().copied().enumerate() {
        if !edge {
            continue;
        }
        let x = (timeline_x + column as f64) as f32;
        segments.extend([vec2(x, y as f32), vec2(x, (y + TRACK_HEIGHT) as f32)]);
    }
    painter.line_segments(&segments, Stroke::new(ITEM_BORDER_STROKE_WIDTH, color));
}

fn draw_tiny_item_horizontal_edges(
    painter: &TimelinePainter,
    columns: &[bool],
    timeline_x: f64,
    y: f64,
    color: Color,
) {
    let mut segments = Vec::new();
    let mut column = 0;
    while column < columns.len() {
        if !columns[column] {
            column += 1;
            continue;
        }
        let start = column;
        while column < columns.len() && columns[column] {
            column += 1;
        }
        let left = (timeline_x + start as f64) as f32;
        let right = (timeline_x + column as f64) as f32;
        let inset = ITEM_BORDER_STROKE_WIDTH * 0.5;
        segments.extend([
            vec2(left, y as f32 + inset),
            vec2(right, y as f32 + inset),
            vec2(left, (y + TRACK_HEIGHT) as f32 - inset),
            vec2(right, (y + TRACK_HEIGHT) as f32 - inset),
        ]);
    }
    painter.line_segments(&segments, Stroke::new(ITEM_BORDER_STROKE_WIDTH, color));
}

pub use shrimply_timeline_paint_skia::{draw_natural_end_marker, draw_timed_item_box};
