use crate::draw_state::{NaturalEndMarker, TimelineDraw};
use crate::geometry::rect;
use crate::items::TrackKind;
use crate::math::{item_rect, time_to_x};
use crate::metrics::*;
use crate::project::{ItemAddress, Time, TrackAddress, TransitionSide};
use crate::renderer::{Color, FontId, Rect, Stroke, StrokeKind, TimelinePainter, vec2};
use crate::view::TransitionDrag;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Icon(pub &'static str);

const ITEM_ICON_SIZE: f32 = 16.0;
const ITEM_ICON_PADDING: f32 = 6.0;

pub fn draw_framed_rect(
    painter: &TimelinePainter,
    bounds: Rect,
    radius: u8,
    fill: Color,
    stroke: Stroke,
) {
    painter.rect_filled(bounds, radius, fill);
    painter.rect_stroke(bounds, radius, stroke, StrokeKind::Inside);
}

pub fn draw_track_toggle_icon(
    painter: &TimelinePainter,
    bounds: Rect,
    kind: TrackKind,
    enabled: bool,
    color: Color,
) {
    let icon = match (kind, enabled) {
        (TrackKind::Audio, false) => "audio-volume-muted-symbolic",
        (_, false) => "view-conceal-symbolic",
        (TrackKind::Video, true) => "view-reveal-symbolic",
        (TrackKind::Comment, true) => "rich-text-symbolic",
        (TrackKind::Caption, true) => "media-view-subtitles-symbolic",
        (TrackKind::Audio, true) => "audio-volume-high-symbolic",
    };
    draw_icon(painter, bounds, Icon(icon), color);
}

pub fn draw_icon(painter: &TimelinePainter, bounds: Rect, icon: Icon, color: Color) {
    draw_icon_with_stylesheet(painter, bounds, icon, color, None);
}

pub(crate) fn draw_icon_with_stylesheet(
    painter: &TimelinePainter,
    bounds: Rect,
    icon: Icon,
    color: Color,
    stylesheet: Option<&str>,
) {
    let size = bounds.width().min(bounds.height()).min(ITEM_ICON_SIZE);
    let icon_rect = Rect::from_center_size(bounds.center(), vec2(size, size));
    ika::icons::draw_with_stylesheet(
        painter.canvas(),
        icon.0,
        shrimply_components_nori::canvas::ika_rect(icon_rect),
        color,
        stylesheet,
    )
    .expect("draw bundled timeline icon");
}

pub fn draw_item_icon(painter: &TimelinePainter, item_bounds: Rect, icon: Icon, color: Color) {
    if item_bounds.width() < ITEM_ICON_SIZE + ITEM_ICON_PADDING * 2.0 {
        return;
    }
    draw_icon(
        painter,
        Rect::from_min_size(
            vec2(
                item_bounds.min.x + ITEM_ICON_PADDING,
                item_bounds.center().y - ITEM_ICON_SIZE * 0.5,
            ),
            vec2(ITEM_ICON_SIZE, ITEM_ICON_SIZE),
        ),
        icon,
        color,
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub fn draw_live_playback_lock(
    painter: &TimelinePainter,
    item: &crate::project::VideoItem,
    bounds: Rect,
) {
    const SIZE: f32 = 10.0;
    const GAP: f32 = 2.0;
    if !item.is_live() || !shrimply_project_service::live::playback_owned_remotely(item.id) {
        return;
    }
    let x = bounds.min.x + ITEM_ICON_PADDING + ITEM_ICON_SIZE + GAP;
    if x + SIZE + ITEM_ICON_PADDING <= bounds.max.x {
        draw_icon(
            painter,
            Rect::from_min_size(vec2(x, bounds.center().y - SIZE * 0.5), vec2(SIZE, SIZE)),
            Icon("changes-prevent-symbolic"),
            Color::BLUE1,
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub fn draw_recording_progress(
    painter: &TimelinePainter,
    item_id: uuid::Uuid,
    clip_x: f64,
    y: f64,
    clip_width: f64,
) {
    if let Some(progress) = shrimply_editor_state::live_state::recording_progress(item_id)
        && progress > 0.0
    {
        painter.rect_filled(
            rect(
                clip_x,
                y,
                (clip_width * progress.clamp(0.0, 1.0)).max(1.0),
                TRACK_HEIGHT,
            ),
            4,
            Color::RED4.alpha_multiply(0.45),
        );
    }
}

pub fn draw_label(painter: &TimelinePainter, bounds: Rect, text: &str, color: Color) {
    let inset = vec2(LABEL_INSET, 0.0);
    let inner = Rect::from_min_max(bounds.min + inset, bounds.max - inset);
    if text.is_empty() || inner.width() <= 0.0 || inner.height() <= 0.0 {
        return;
    }
    painter.with_clip_rect(bounds).system_text_ellipsized(
        inner,
        text,
        FontId::proportional(ITEM_LABEL_FONT_SIZE),
        color,
    );
}

pub fn draw_track_divider(painter: &TimelinePainter, x: f64, y: f64, width: f64, color: Color) {
    painter.rect_filled(rect(x, y + TRACK_HEIGHT - 1.0, width, 1.0), 0, color);
}

pub fn draw_playhead(
    painter: &TimelinePainter,
    x: f64,
    frame_width: f64,
    height: f64,
    color: Color,
) {
    crate::cursor::draw_playhead(
        painter,
        x,
        frame_width,
        height,
        color,
        crate::cursor::PlayheadStyle {
            ruler_height: RULER_HEIGHT,
            frame_y: Some(RULER_HEIGHT - 4.0),
            handle_width: PLAYHEAD_HANDLE_WIDTH,
            handle_height: PLAYHEAD_HANDLE_HEIGHT,
            handle_top: PLAYHEAD_HANDLE_TOP,
            triangle_height: PLAYHEAD_HANDLE_TRIANGLE_HEIGHT,
        },
    );
}

pub fn draw_item_border(painter: &TimelinePainter, item_bounds: Rect, border_color: Color) {
    let border = ITEM_BORDER_STROKE_WIDTH
        .min(item_bounds.width() * 0.5)
        .min(item_bounds.height() * 0.5);
    painter.rect_stroke(
        item_bounds,
        0,
        Stroke::new(border, border_color),
        StrokeKind::Inside,
    );
}

pub fn draw_labeled_item_box(
    painter: &TimelinePainter,
    item_bounds: Rect,
    fill: Color,
    border_color: Color,
    label: &str,
) {
    if item_bounds.width() <= 0.0 || item_bounds.height() <= 0.0 {
        return;
    }
    painter.rect_filled(item_bounds, 0, fill);
    draw_item_border(painter, item_bounds, border_color);
    let text_color = if fill.to_linear().rec709_luma() >= 0.179 {
        Color::BLACK
    } else {
        Color::WHITE
    };
    draw_label(painter, item_bounds, label, text_color);
}

pub fn draw_collaborator_selection(
    painter: &TimelinePainter,
    bounds: Rect,
    color: Color,
    fill_alpha: f32,
    locally_selected: bool,
) {
    let bounds = if locally_selected {
        let inset = ITEM_BORDER_STROKE_WIDTH;
        let horizontal = inset.min((bounds.width() - MIN_ITEM_PIXEL_WIDTH as f32).max(0.0) * 0.5);
        bounds.outset(-vec2(horizontal, inset))
    } else {
        bounds
    };
    painter.rect_filled(bounds, 0, color.alpha_multiply(fill_alpha));
    draw_item_border(painter, bounds, color);
}

pub fn marker_real_span(marker: NaturalEndMarker) -> Option<(Time, Time)> {
    let (real_start, real_end) = (marker.real_start?, marker.real_end?);
    let start = real_start.min(real_end).max(marker.start);
    let end = real_start.max(real_end).min(marker.end);
    (start < end).then_some((start, end))
}

pub fn draw_timed_item_box(
    draw: &TimelineDraw<'_>,
    marker: NaturalEndMarker,
    bounds: Rect,
    fill: Color,
    selected: bool,
    accent: Color,
) {
    if bounds.width() <= 0.0 || bounds.height() <= 0.0 {
        return;
    }
    let real_span = marker_real_span(marker);
    draw.painter.rect_filled(
        bounds,
        0,
        if real_span.is_some() {
            fill.alpha_multiply(0.45)
        } else {
            fill
        },
    );
    if let Some((real_start, real_end)) = real_span {
        let (real_x, real_width) = item_rect(real_start, real_end, draw.timeline_x, draw.view);
        draw.painter.rect_filled(
            rect(
                real_x,
                f64::from(bounds.min.y),
                real_width,
                f64::from(bounds.height()),
            ),
            0,
            fill,
        );
    }
    draw_item_border(
        draw.painter,
        bounds,
        if selected {
            accent
        } else {
            draw.theme.sidebar_border
        },
    );
    if marker.position.is_none() {
        return;
    }
    let visible_left = Time::from_seconds(
        (draw.view.scroll_seconds - 2.0 * draw.view.seconds_per_pixel).floor() as i64,
    );
    let marker_color = accent.alpha_multiply(0.9);
    let marker_height = (TRACK_HEIGHT - 6.0).max(1.0);
    let y = f64::from(bounds.min.y);
    crate::math::for_each_natural_end(
        marker.start,
        marker.end,
        visible_left,
        marker.position,
        marker.repeat_interval,
        |position| {
            let marker_x = time_to_x(position.as_secs_f64(), draw.timeline_x, draw.view);
            draw.painter.rect_filled(
                rect(marker_x - 1.0, y + 3.0, 2.0, marker_height),
                0,
                marker_color,
            );
        },
    );
}

pub fn dashed_vertical_segments(
    x: f64,
    start_y: f64,
    end_y: f64,
    dash: f64,
    gap: f64,
) -> impl Iterator<Item = [crate::Vec2; 2]> {
    let step = dash + gap;
    let xf = x as f32;
    let mut y = start_y;
    std::iter::from_fn(move || {
        if y >= end_y {
            return None;
        }
        let seg_end = (y + dash).min(end_y);
        let seg = [vec2(xf, y as f32), vec2(xf, seg_end as f32)];
        y += step;
        Some(seg)
    })
}

fn draw_transition_handle(painter: &TimelinePainter, x: f64, y: f64, color: Color) {
    painter.rect_filled(rect(x - 3.0, y, 6.0, 7.0), 1, color);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_item_transitions(
    draw: &TimelineDraw<'_>,
    key: &ItemAddress,
    (start, end): (Time, Time),
    (mut intro, mut outro): (Option<Time>, Option<Time>),
    focused: Option<&(ItemAddress, TransitionSide)>,
    drag: Option<&TransitionDrag>,
    y: f64,
    color: Color,
) {
    if let Some(drag) = drag.filter(|drag| &drag.key == key) {
        let value = (!drag.remove).then_some(drag.target_timeline_duration);
        match drag.side {
            TransitionSide::Intro => intro = value,
            TransitionSide::Outro => outro = value,
        }
    }
    if intro.is_none() && outro.is_none() {
        return;
    }
    let (painter, x, view) = (draw.painter, draw.timeline_x, draw.view);
    let start_x = time_to_x(start.as_secs_f64(), x, view);
    let end_x = time_to_x(end.as_secs_f64(), x, view);
    let top = y as f32;
    let bottom = (y + TRACK_HEIGHT) as f32;
    for (side, duration) in [
        (TransitionSide::Intro, intro),
        (TransitionSide::Outro, outro),
    ] {
        let Some(duration) = duration.filter(|d| *d > Time::ZERO) else {
            continue;
        };
        let boundary_time = match side {
            TransitionSide::Intro => start.saturating_add(duration),
            TransitionSide::Outro => end.saturating_sub(duration),
        };
        let boundary_x = time_to_x(boundary_time.as_secs_f64(), x, view);
        let boundary = vec2(boundary_x as f32, top);
        let points = match side {
            TransitionSide::Intro => [
                vec2(start_x as f32, top),
                vec2(start_x as f32, bottom),
                boundary,
            ],
            TransitionSide::Outro => [
                boundary,
                vec2(end_x as f32, top),
                vec2(end_x as f32, bottom),
            ],
        };
        let selected = focused.is_some_and(|(f, s)| f == key && *s == side);
        painter.convex_polygon(
            &points,
            color.alpha_multiply(0.24),
            Stroke::new(if selected { 2.0 } else { 1.0 }, color.alpha_multiply(0.9)),
        );
        if selected {
            draw_transition_handle(painter, boundary_x, y, color);
        }
    }
}

pub(in crate::drawing) type ClipTransitionDraw = (ItemAddress, Time, Time, Option<Option<Time>>);

pub(in crate::drawing) fn flush_clip_transitions(
    draw: &TimelineDraw<'_>,
    clips: &mut Vec<ClipTransitionDraw>,
    focused: Option<&(ItemAddress, TransitionSide)>,
    y: f64,
    color: Color,
) {
    let (painter, x, view) = (draw.painter, draw.timeline_x, draw.view);
    for (key, cut, duration, drag_duration) in clips.drain(..) {
        let duration = match drag_duration {
            Some(Some(d)) => d,
            Some(None) => continue,
            None => duration,
        };
        let half = crate::math::clip_transition_half_duration(duration);
        let start_x = time_to_x(cut.saturating_sub(half).as_secs_f64(), x, view);
        let end_x = time_to_x(cut.saturating_add(half).as_secs_f64(), x, view);
        let bounds = rect(start_x, y, (end_x - start_x).max(1.0), TRACK_HEIGHT);
        painter.rect_filled(bounds, 0, color.alpha_multiply(0.3));
        if focused.is_some_and(|(f, s)| f == &key && *s == TransitionSide::Outro) {
            painter.rect_stroke(
                bounds,
                0,
                Stroke::new(2.0, color.alpha_multiply(0.9)),
                StrokeKind::Inside,
            );
            draw_transition_handle(painter, start_x, y, color);
            draw_transition_handle(painter, end_x, y, color);
        }
    }
}

pub fn draw_selected_track_fill(
    draw: &TimelineDraw<'_>,
    selected_tracks: &[TrackAddress],
    address: &TrackAddress,
    y: f64,
) {
    if !selected_tracks.contains(address) {
        return;
    }
    let fg = draw.theme.view_fg;
    let fill = fg.alpha_multiply(TRACK_SELECTION_ROW_ALPHA);
    let edge = fg.alpha_multiply(TRACK_SELECTION_EDGE_ALPHA);
    let height = (TRACK_HEIGHT - 1.0).max(1.0);
    draw.painter.rect_filled(
        rect(draw.timeline_x, y, draw.timeline_width, height),
        0,
        fill,
    );
    draw.painter
        .rect_filled(rect(draw.timeline_x, y, draw.timeline_width, 1.0), 0, edge);
    draw.painter.rect_filled(
        rect(draw.timeline_x, y + height - 1.0, draw.timeline_width, 1.0),
        0,
        edge,
    );
}

pub(in crate::drawing) struct TinyItems<'a> {
    scratch: nori_ui::frame::FrameScratch<'a>,
    timeline_x: f64,
    width: usize,
    normal: TinyItemColumns<'a>,
    selected: TinyItemColumns<'a>,
    selected_subpixel: &'a mut [bool],
}

#[derive(Default)]
struct TinyItemColumns<'a> {
    fill: &'a mut [bool],
    edges: &'a mut [bool],
}

impl<'a> TinyItems<'a> {
    pub fn new(
        scratch: nori_ui::frame::FrameScratch<'a>,
        timeline_x: f64,
        timeline_width: f64,
    ) -> Self {
        Self {
            scratch,
            timeline_x,
            width: timeline_width.ceil() as usize,
            normal: Default::default(),
            selected: Default::default(),
            selected_subpixel: &mut [],
        }
    }

    pub fn add(&mut self, x: f64, width: f64, pixel_width: f64, selected: bool) -> bool {
        if self.normal.edges.is_empty() {
            let cols = || TinyItemColumns {
                fill: self.scratch.slice(self.width, false),
                edges: self.scratch.slice(self.width + 1, false),
            };
            self.normal = cols();
            self.selected = cols();
            self.selected_subpixel = self.scratch.slice(self.width, false);
        }
        if selected && pixel_width < SUBPIXEL_ITEM_WIDTH {
            mark_fill(self.selected_subpixel, self.timeline_x, x, width);
            return true;
        }
        let cols = if selected {
            &mut self.selected
        } else {
            &mut self.normal
        };
        mark_fill(cols.fill, self.timeline_x, x, width);
        for edge_x in [x, x + width] {
            let edge =
                ((edge_x - self.timeline_x).round().max(0.0) as usize).min(cols.edges.len() - 1);
            cols.edges[edge] = true;
        }
        false
    }

    pub fn draw_fill(&self, painter: &TimelinePainter, y: f64, fill: Color) {
        if self.normal.edges.is_empty() {
            return;
        }
        let occupied = self
            .normal
            .fill
            .iter()
            .zip(self.selected.fill.iter())
            .map(|(&n, &s)| n || s);
        draw_tiny_fill(painter, occupied, self.timeline_x, y, fill);
    }

    pub fn draw_borders(
        &self,
        painter: &TimelinePainter,
        y: f64,
        default_border: Color,
        highlight: Color,
    ) {
        if self.normal.edges.is_empty() {
            return;
        }
        let inset = ITEM_BORDER_STROKE_WIDTH * 0.5;
        for (cols, color) in [(&self.normal, default_border), (&self.selected, highlight)] {
            let stroke = Stroke::new(ITEM_BORDER_STROKE_WIDTH, color);
            let vertical = cols
                .edges
                .iter()
                .enumerate()
                .filter(|(_, edge)| **edge)
                .map(|(col, _)| {
                    let x = (self.timeline_x + col as f64) as f32;
                    [vec2(x, y as f32), vec2(x, (y + TRACK_HEIGHT) as f32)]
                });
            painter.stroke_segments(vertical, stroke);
            let horizontal = filled_spans(cols.fill.iter().copied()).flat_map(|span| {
                let left = (self.timeline_x + span.start as f64) as f32;
                let right = (self.timeline_x + span.end as f64) as f32;
                [y as f32 + inset, (y + TRACK_HEIGHT) as f32 - inset]
                    .map(|yy| [vec2(left, yy), vec2(right, yy)])
            });
            painter.stroke_segments(horizontal, stroke);
        }
        draw_tiny_fill(
            painter,
            self.selected_subpixel.iter().copied(),
            self.timeline_x,
            y,
            highlight,
        );
    }
}

fn mark_fill(columns: &mut [bool], timeline_x: f64, item_x: f64, item_width: f64) {
    let first = ((item_x - timeline_x).floor().max(0.0) as usize).min(columns.len());
    let end = ((item_x + item_width - timeline_x).ceil().max(0.0) as usize).min(columns.len());
    columns[first..end].fill(true);
}

fn draw_tiny_fill(
    painter: &TimelinePainter,
    columns: impl Iterator<Item = bool>,
    timeline_x: f64,
    y: f64,
    color: Color,
) {
    let center_y = (y + TRACK_HEIGHT * 0.5) as f32;
    let segments = filled_spans(columns).map(|span| {
        [
            vec2((timeline_x + span.start as f64) as f32, center_y),
            vec2((timeline_x + span.end as f64) as f32, center_y),
        ]
    });
    painter.stroke_segments(segments, Stroke::new(TRACK_HEIGHT as f32, color));
}

fn filled_spans(
    columns: impl Iterator<Item = bool>,
) -> impl Iterator<Item = std::ops::Range<usize>> {
    let mut start = None;
    columns
        .chain(std::iter::once(false))
        .enumerate()
        .filter_map(move |(column, filled)| {
            if filled {
                start.get_or_insert(column);
                None
            } else {
                start.take().map(|start| start..column)
            }
        })
}
