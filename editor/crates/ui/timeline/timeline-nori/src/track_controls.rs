use super::*;
use crate::drawing::decoration::{
    Icon, draw_icon_with_stylesheet, draw_track_divider, draw_track_toggle_icon,
};
use crate::rows::{LayoutRow, TrackLayout, color, projected_track_index, track_at_y, track_kind_label_color};
use nori::button;
use renderer::Align2;
use std::io::Write;

pub fn visible_row_range(view: TimelineViewState, bounds: std::ops::Range<f64>) -> (usize, usize) {
    let top = (bounds.start - RULER_HEIGHT + view.scroll_y).max(0.0);
    let bottom = (bounds.end - RULER_HEIGHT + view.scroll_y).max(top);
    (
        (top / TRACK_HEIGHT).floor().max(0.0) as usize,
        (bottom / TRACK_HEIGHT).ceil().max(0.0) as usize,
    )
}

pub(crate) fn track_index_prefix(kind: TrackKind) -> char {
    match kind {
        TrackKind::Comment => 'C',
        TrackKind::Caption => 'S',
        TrackKind::Video => 'V',
        TrackKind::Audio => 'A',
    }
}

pub(crate) fn draw_track_label_pane(
    painter: &TimelinePainter,
    project: &Project,
    layout: &TrackLayout,
    virtual_tracks: &[(TrackKind, usize)],
    selected_tracks: &[crate::project::TrackAddress],
    controls: &mut TrackControlDraw<'_>,
    view: TimelineViewState,
    vertical_bounds: std::ops::Range<f64>,
) {
    let label_width = view.label_width();
    let (row_top, height) = (vertical_bounds.start, vertical_bounds.end);
    if height <= 0.0 || label_width <= 0.0 {
        return;
    }

    let theme = crate::theme::current();
    painter.rect_filled(rect(0.0, 0.0, label_width, height), 0, theme.view_bg);
    let row_painter = painter.with_clip_rect(rect(0.0, row_top, label_width, height - row_top));
    let mut text_buf = [0u8; 24];

    for (row, entry) in layout.entries.iter().enumerate() {
        let y = row_screen_y(row, view);
        if y + TRACK_HEIGHT <= row_top || y >= height {
            continue;
        }
        let track_row = match entry {
            LayoutRow::Virtual(key) => {
                let label = format_track_label(&mut text_buf, key.kind, key.track_index);
                draw_track_label(
                    &row_painter,
                    y,
                    label_width,
                    view.track_index_width,
                    label,
                    color(key.kind).alpha_multiply(0.65),
                    false,
                    &theme,
                );
                continue;
            }
            LayoutRow::Real(row) => row,
        };
        let Some(key) = track_row.root_key else {
            let kind = track_row.address.kind();
            draw_folded_track_label(&row_painter, y, kind, track_row.depth, label_width, &theme);
            continue;
        };

        let index = projected_track_index(key, virtual_tracks);
        let label = format_track_label(&mut text_buf, key.kind, index);
        draw_track_label(
            &row_painter,
            y,
            label_width,
            view.track_index_width,
            label,
            color(key.kind),
            selected_tracks.contains(&track_row.address),
            &theme,
        );

        for action in track_buttons(key.kind) {
            let Some(bounds) = crate::math::track_button_bounds_for_row(view, row, action) else {
                continue;
            };
            let (icon, checked, recording_style) = match action {
                TrackLabelAction::Toggle => (None, track_enabled(project, key), None),
                TrackLabelAction::Add => (Some("plus-symbolic"), false, None),
                TrackLabelAction::AudioRecord => (
                    Some("mic-symbolic"),
                    controls.active_audio_recording_key == Some(key),
                    Some("#outline, #bg { visibility: hidden } #fill { visibility: visible }"),
                ),
                TrackLabelAction::VideoRecord => (
                    Some("video-camera-symbolic"),
                    controls.active_video_recording_key == Some(key),
                    Some("path { fill: black }"),
                ),
                TrackLabelAction::Select => unreachable!("selection is not a track button"),
            };
            let stylesheet = recording_style.filter(|_| checked);
            let btn_color = if stylesheet.is_some() {
                Color::RED1
            } else {
                theme.view_fg
            };
            let icon_bounds =
                draw_track_icon_button(&row_painter, bounds, btn_color, (key, action), checked, controls);
            if let Some(icon) = icon {
                draw_icon_with_stylesheet(&row_painter, icon_bounds, Icon(icon), btn_color, stylesheet);
            } else {
                draw_track_toggle_icon(&row_painter, icon_bounds, key.kind, checked, btn_color);
            }
        }
    }
}

fn format_track_label<'a>(buf: &'a mut [u8; 24], kind: TrackKind, index: usize) -> &'a str {
    let mut cursor = &mut buf[..];
    let _ = write!(cursor, "{}{}", track_index_prefix(kind), index);
    let len = 24 - cursor.len();
    std::str::from_utf8(&buf[..len]).unwrap_or("")
}

#[allow(clippy::too_many_arguments)]
fn draw_track_label(
    painter: &TimelinePainter,
    y: f64,
    width: f64,
    index_width: f64,
    text: &str,
    fill: Color,
    selected: bool,
    theme: &crate::theme::Theme,
) {
    if selected {
        painter.rect_filled(
            rect(0.0, y, width, TRACK_HEIGHT - 1.0),
            0,
            theme.view_fg.alpha_multiply(TRACK_SELECTION_LABEL_ALPHA),
        );
    }
    let badge = rect(0.0, y, index_width, TRACK_HEIGHT - 1.0);
    let clipped = painter.with_clip_rect(badge);
    let radius = TRACK_INDEX_PADDING;
    clipped.rect_filled(
        rect(-radius, y, index_width + radius, TRACK_HEIGHT - 1.0),
        radius as f32,
        fill,
    );
    draw_track_divider(painter, 0.0, y, width, theme.sidebar_shade);
    clipped.text(
        vec2(TRACK_INDEX_PADDING as f32, (y + TRACK_HEIGHT / 2.0) as f32),
        Align2::LeftCenter,
        text,
        FontId::proportional(LABEL_FONT_SIZE),
        Color::ACCENT_FG,
    );
}

fn draw_folded_track_label(
    painter: &TimelinePainter,
    y: f64,
    kind: TrackKind,
    depth: usize,
    label_width: f64,
    theme: &crate::theme::Theme,
) {
    const INDENT: f32 = 8.0;
    const BRANCH_LENGTH: f32 = 12.0;
    let branch_x = TRACK_INDEX_PADDING as f32 + depth as f32 * INDENT;
    let center_y = (y + TRACK_HEIGHT * 0.5) as f32;
    let stroke = Stroke::new(1.0, track_kind_label_color(kind));
    painter.rect_filled(
        rect(0.0, y, label_width, TRACK_HEIGHT - 1.0),
        0,
        theme.sidebar_shade.alpha_multiply(0.22),
    );
    painter.stroke_segments(
        [
            [vec2(branch_x, y as f32), vec2(branch_x, center_y)],
            [vec2(branch_x, center_y), vec2(branch_x + BRANCH_LENGTH, center_y)],
        ],
        stroke,
    );
    draw_track_divider(painter, 0.0, y, label_width, theme.sidebar_shade);
}

fn draw_track_icon_button(
    painter: &TimelinePainter,
    bounds: Rect,
    color: Color,
    id: TrackButtonId,
    checked: bool,
    controls: &mut TrackControlDraw<'_>,
) -> Rect {
    let config = button::Config::new(bounds, color)
        .style(button::Style::Flat)
        .padding(button::Padding::ImageButton)
        .checked(checked);
    let config = if controls.touch {
        config.interaction(false, controls.touch_pressed == Some(id))
    } else {
        config
    };
    let frame = controls.buttons.entry(id).or_default().draw(config);
    frame.paint(painter.canvas());
    *controls.animation_active |= frame.animating;
    frame.content_bounds
}

pub fn track_enabled(project: &Project, key: TrackKey) -> bool {
    match key.kind {
        TrackKind::Comment => project.comment_tracks.get(key.track_index).is_some_and(|t| t.enabled),
        TrackKind::Caption => project.caption_tracks.get(key.track_index).is_some_and(|t| t.enabled),
        TrackKind::Video => project.video_tracks.get(key.track_index).is_some_and(|t| t.enabled),
        TrackKind::Audio => project.audio_tracks.get(key.track_index).is_some_and(|t| t.enabled),
    }
}

pub fn track_label_action_at(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
) -> Option<(TrackKey, TrackLabelAction)> {
    if !(0.0..view.label_width()).contains(&x) || y < RULER_HEIGHT {
        return None;
    }
    let (kind, track_index, row) = track_at_y(project, y + view.scroll_y)?;
    let key = TrackKey { kind, track_index };
    let point = vec2(x as f32, y as f32);
    let action = track_buttons(kind)
        .find(|&action| {
            crate::math::track_button_bounds_for_row(view, row, action)
                .is_some_and(|bounds| bounds.contains(point))
        })
        .unwrap_or(TrackLabelAction::Select);
    Some((key, action))
}

pub fn track_button_at(
    project: &Project,
    view: TimelineViewState,
    x: f64,
    y: f64,
) -> Option<TrackButtonId> {
    let (key, action) = track_label_action_at(project, view, x, y)?;
    (action != TrackLabelAction::Select).then_some((key, action))
}

pub(crate) fn track_button_bounds(
    project: &Project,
    view: TimelineViewState,
    (key, action): TrackButtonId,
) -> Option<Rect> {
    let row = row_for_track(project, key.kind, key.track_index)?;
    crate::math::track_button_bounds_for_row(view, row, action)
}

fn track_buttons(kind: TrackKind) -> impl Iterator<Item = TrackLabelAction> {
    use TrackLabelAction::*;
    [
        Some(Toggle),
        Some(Add),
        match kind {
            TrackKind::Video => Some(VideoRecord),
            TrackKind::Audio => Some(AudioRecord),
            TrackKind::Comment | TrackKind::Caption => None,
        },
    ]
    .into_iter()
    .flatten()
}

pub fn toggle_track_enabled(project: &mut Project, key: TrackKey) -> bool {
    let Some(track) =
        selection_state::track_address(project, key).and_then(|address| project.track_mut(&address))
    else {
        return false;
    };
    let enabled = track.enabled_mut();
    *enabled = !*enabled;
    true
}

pub fn select_track(
    selection: &selection_state::SharedSelectionState,
    key: TrackKey,
    toggle: bool,
    extend: bool,
) {
    let mut selected = if toggle || extend {
        selection_state::selected_tracks(selection)
            .into_iter()
            .filter(|track| track.kind == key.kind)
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    if extend {
        let anchor = selection_state::focused_track(selection)
            .filter(|track| track.kind == key.kind)
            .unwrap_or(key);
        for track_index in
            anchor.track_index.min(key.track_index)..=anchor.track_index.max(key.track_index)
        {
            selected.push(TrackKey {
                kind: key.kind,
                track_index,
            });
        }
    } else if toggle {
        if let Some(index) = selected.iter().position(|track| *track == key) {
            selected.remove(index);
        } else {
            selected.push(key);
        }
    } else {
        selected.push(key);
    }
    selected.sort_by_key(|track| track.track_index);
    selected.dedup();
    let focused = selected
        .contains(&key)
        .then_some(key)
        .or(selected.last().copied());
    selection_state::set_selected_tracks(selection, selected, focused);
}
