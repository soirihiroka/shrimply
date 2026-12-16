use super::*;
use crate::drawing::decoration::{
    Icon, draw_icon_with_stylesheet, draw_track_divider, draw_track_toggle_icon,
};
use crate::rows::{
    LayoutRow, TrackLayout, color, projected_track_index, track_at_y, track_kind_label_color,
};
use nori_theme::{ButtonInput, ButtonStyle, Radius, Theme};
use renderer::TextAnchor;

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

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_track_label_pane(
    painter: &Painter,
    project: &Project,
    layout: &TrackLayout,
    selected_tracks: &[crate::project::TrackAddress],
    controls: &mut TrackControlDraw<'_>,
    view: TimelineViewState,
    vertical_bounds: std::ops::Range<f64>,
    resolved: &nori_ui::ResolvedTheme,
) {
    let theme = &resolved.colors;
    let label_width = view.label_width();
    let (row_top, height) = (vertical_bounds.start, vertical_bounds.end);
    if height <= 0.0 || label_width <= 0.0 {
        return;
    }

    let band = rect(0., 0., label_width, height);
    if resolved.header_style().glass_actions {
        nori_ui::ScrollView::paint_pinned_edge(
            painter,
            resolved,
            band,
            nori_ui::scroll_effect::Edge::Left,
            theme.view_bg,
            (view.scroll_seconds / view.seconds_per_pixel) as f32,
        );
    } else {
        painter.rect_filled(band, 0., theme.view_bg);
    }
    let row_painter = painter.with_clip_rect(rect(0.0, row_top, label_width, height - row_top));
    let mut text_buf = [0u8; 24];

    let (start, end) = visible_row_range(view, vertical_bounds);
    for (row, entry) in layout.entries.iter().enumerate().take(end).skip(start) {
        let y = row_screen_y(row, view);
        let track_row = match entry {
            LayoutRow::Virtual(key) => {
                let label = crate::math::fmt_stack(
                    &mut text_buf,
                    format_args!("{}{}", track_index_prefix(key.kind), key.track_index),
                );
                draw_track_label(
                    &row_painter,
                    y,
                    label_width,
                    view.track_index_width,
                    label,
                    color(key.kind).alpha_multiply(0.65),
                    false,
                    theme,
                );
                continue;
            }
            LayoutRow::Real(row) => row,
        };
        let Some(key) = track_row.root_key else {
            draw_folded_track_label(
                &row_painter,
                y,
                track_row.address.kind(),
                track_row.address.sequence_path().len(),
                label_width,
                theme,
            );
            continue;
        };

        let index = projected_track_index(key, &layout.virtual_tracks);
        let label = crate::math::fmt_stack(
            &mut text_buf,
            format_args!("{}{}", track_index_prefix(key.kind), index),
        );
        draw_track_label(
            &row_painter,
            y,
            label_width,
            view.track_index_width,
            label,
            color(key.kind),
            selected_tracks.contains(&track_row.address),
            theme,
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
            let id = (key, action);
            let button = controls.buttons.entry(id).or_default();
            let mut state = button.state();
            state.selected = checked;
            if controls.touch {
                state.hovered = false;
                state.pressed = controls.touch_pressed == Some(id);
            }
            let mut visual = resolved.button_visual(ButtonInput {
                style: ButtonStyle::TEXT,
                radius: Radius::Style,
                state,
            });
            visual.foreground = btn_color;
            let frame = button.draw(bounds, &visual, state);
            frame.paint_state(
                row_painter.canvas(),
                row_painter.corners(frame.bounds, frame.radius),
                1.,
            );
            let content = bounds.expand(-5.);
            *controls.animation_active |= frame.animating;
            if let Some(icon) = icon {
                draw_icon_with_stylesheet(&row_painter, content, Icon(icon), btn_color, stylesheet);
            } else {
                draw_track_toggle_icon(&row_painter, content, key.kind, checked, btn_color);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_track_label(
    painter: &Painter,
    y: f64,
    width: f64,
    index_width: f64,
    text: &str,
    fill: Color,
    selected: bool,
    theme: &nori_theme::Colors,
) {
    if selected {
        painter.rect_filled(
            rect(0.0, y, width, TRACK_HEIGHT - 1.0),
            0.,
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
        TextAnchor::LeftCenter,
        text,
        FontId::proportional(LABEL_FONT_SIZE),
        Color::ACCENT_FG,
    );
}

fn draw_folded_track_label(
    painter: &Painter,
    y: f64,
    kind: TrackKind,
    depth: usize,
    label_width: f64,
    theme: &nori_theme::Colors,
) {
    const INDENT: f32 = 8.0;
    const BRANCH_LENGTH: f32 = 12.0;
    let branch_x = TRACK_INDEX_PADDING as f32 + depth as f32 * INDENT;
    let center_y = (y + TRACK_HEIGHT * 0.5) as f32;
    painter.rect_filled(
        rect(0.0, y, label_width, TRACK_HEIGHT - 1.0),
        0.,
        theme.sidebar_shade.alpha_multiply(0.22),
    );
    painter.stroke_segments(
        [
            [vec2(branch_x, y as f32), vec2(branch_x, center_y)],
            [
                vec2(branch_x, center_y),
                vec2(branch_x + BRANCH_LENGTH, center_y),
            ],
        ],
        Stroke::new(1.0, track_kind_label_color(kind)),
    );
    draw_track_divider(painter, 0.0, y, label_width, theme.sidebar_shade);
}

pub fn track_enabled(project: &Project, key: TrackKey) -> bool {
    selection_state::track_address(project, key)
        .and_then(|address| project.track(&address))
        .is_some_and(|track| track.enabled())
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
    crate::math::track_button_bounds_for_row(
        view,
        row_for_track(project, key.kind, key.track_index)?,
        action,
    )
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
    let Some(track) = selection_state::track_address(project, key)
        .and_then(|address| project.track_mut(&address))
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
            .collect()
    } else {
        Vec::new()
    };
    if extend {
        let anchor = selection_state::focused_track(selection)
            .filter(|track| track.kind == key.kind)
            .unwrap_or(key);
        let (lo, hi) = (
            anchor.track_index.min(key.track_index),
            anchor.track_index.max(key.track_index),
        );
        selected.extend((lo..=hi).map(|track_index| TrackKey {
            kind: key.kind,
            track_index,
        }));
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
