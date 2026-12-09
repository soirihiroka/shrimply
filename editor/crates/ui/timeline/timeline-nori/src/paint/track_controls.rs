use super::canvas::Stroke;
use super::math::track_button_bounds;
use super::*;
use crate::drawing::row_screen_y;
use nori::button;

pub fn draw_track_label_pane(
    painter: &TimelinePainter,
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    selected_tracks: &[super::project::TrackAddress],
    track_control_draw: &mut TrackControlDraw<'_>,
    view: TimelineViewState,
    vertical_bounds: std::ops::Range<f64>,
) {
    let label_width = view.label_width();
    let row_top = vertical_bounds.start;
    let height = vertical_bounds.end;
    if height <= 0.0 || label_width <= 0.0 {
        return;
    }

    let theme = super::theme::current();
    painter.rect_filled(rect(0.0, 0.0, label_width, height), 0, theme.view_bg);
    let icon_color = theme.view_fg;
    let row_painter = painter.with_clip_rect(rect(0.0, row_top, label_width, height - row_top));
    let mut row_offset = 0;
    for (row, track_row) in rows::rows(project).iter().enumerate() {
        if let Some(key) = track_row.root_key
            && !virtual_tracks.is_empty()
        {
            row_offset =
                rows::projected_row_for_track(project, key.kind, key.track_index, virtual_tracks)
                    .expect("projected root track has a row")
                    - row;
        }
        let row = row + row_offset;
        let y = row_screen_y(row, view);
        if y + TRACK_HEIGHT <= row_top || y >= height {
            continue;
        }
        let Some(key) = track_row.root_key else {
            let kind = match &track_row.address {
                super::project::TrackAddress::Comment { .. } => TrackKind::Comment,
                super::project::TrackAddress::Caption { .. } => TrackKind::Caption,
                super::project::TrackAddress::Video { .. } => TrackKind::Video,
                super::project::TrackAddress::Audio { .. } => TrackKind::Audio,
            };
            draw_folded_track_label(&row_painter, y, kind, track_row.depth, label_width);
            continue;
        };

        let prefix = track_index_prefix(key.kind);
        let index = rows::projected_track_index(key, virtual_tracks);
        super::draw_track_label(
            &row_painter,
            super::TrackLabel {
                y,
                width: label_width,
                index_width: view.track_index_width,
                text: &format!("{prefix}{index}"),
                fill: rows::color(key.kind),
                selected: selected_tracks.contains(&track_row.address),
                theme: &theme,
            },
        );

        for action in track_buttons(key.kind) {
            let Some(bounds) = track_button_bounds(view, row, action) else {
                continue;
            };
            let (icon, checked, recording_style) = match action {
                TrackLabelAction::Toggle => (None, track_enabled(project, key), None),
                TrackLabelAction::Add => (Some("plus-symbolic"), false, None),
                TrackLabelAction::AudioRecord => (
                    Some("mic-symbolic"),
                    track_control_draw.active_audio_recording_key == Some(key),
                    // Reveal the fill layer from the icon's alternate GPA state.
                    Some("#outline, #bg { visibility: hidden } #fill { visibility: visible }"),
                ),
                TrackLabelAction::VideoRecord => (
                    Some("video-camera-symbolic"),
                    track_control_draw.active_video_recording_key == Some(key),
                    Some("path { fill: black }"),
                ),
                TrackLabelAction::Select => unreachable!("selection is not a track button"),
            };
            let stylesheet = recording_style.filter(|_| checked);
            let color = if stylesheet.is_some() {
                Color::RED1
            } else {
                icon_color
            };
            let icon_bounds = draw_track_icon_button(
                &row_painter,
                bounds,
                color,
                (key, action),
                checked,
                track_control_draw,
            );
            if let Some(icon) = icon {
                draw_icon_with_stylesheet(&row_painter, icon_bounds, Icon(icon), color, stylesheet);
            } else {
                draw_track_toggle_icon(&row_painter, icon_bounds, key.kind, checked, color);
            }
        }
    }
    for &(kind, index) in virtual_tracks {
        let Some(row) =
            rows::projected_row_for_virtual_track(project, virtual_tracks, (kind, index))
        else {
            continue;
        };
        let y = row_screen_y(row, view);
        if y + TRACK_HEIGHT <= row_top || y >= height {
            continue;
        }
        let prefix = track_index_prefix(kind);
        draw_track_label(
            &row_painter,
            TrackLabel {
                y,
                width: label_width,
                index_width: view.track_index_width,
                text: &format!("{prefix}{index}"),
                fill: rows::color(kind).alpha_multiply(0.65),
                selected: false,
                theme: &theme,
            },
        );
    }
}

pub(crate) fn track_index_prefix(kind: TrackKind) -> char {
    match kind {
        TrackKind::Comment => 'C',
        TrackKind::Caption => 'S',
        TrackKind::Video => 'V',
        TrackKind::Audio => 'A',
    }
}

fn draw_folded_track_label(
    painter: &TimelinePainter,
    y: f64,
    kind: TrackKind,
    depth: usize,
    label_width: f64,
) {
    const INDENT: f32 = 8.0;
    const BRANCH_LENGTH: f32 = 12.0;
    let branch_x = TRACK_INDEX_PADDING as f32 + depth as f32 * INDENT;
    let center_y = (y + TRACK_HEIGHT * 0.5) as f32;
    painter.rect_filled(
        rect(0.0, y, label_width, TRACK_HEIGHT - 1.0),
        0,
        super::theme::current().sidebar_shade.alpha_multiply(0.22),
    );
    painter.line_segment(
        [vec2(branch_x, y as f32), vec2(branch_x, center_y)],
        Stroke::new(1.0, track_kind_label_color(kind)),
    );
    painter.line_segment(
        [
            vec2(branch_x, center_y),
            vec2(branch_x + BRANCH_LENGTH, center_y),
        ],
        Stroke::new(1.0, track_kind_label_color(kind)),
    );
    painter.rect_filled(
        rect(0.0, y + TRACK_HEIGHT - 1.0, label_width, 1.0),
        0,
        super::theme::current().sidebar_shade,
    );
}

pub fn track_kind_label_color(kind: TrackKind) -> Color {
    if kind == TrackKind::Caption {
        Color::YELLOW5
    } else {
        rows::color(kind)
    }
}

fn draw_track_icon_button(
    painter: &TimelinePainter,
    rect: Rect,
    color: Color,
    id: TrackButtonId,
    checked: bool,
    controls: &mut TrackControlDraw<'_>,
) -> Rect {
    let config = button::Config::new(rect, color)
        .style(button::Style::Flat)
        .padding(button::Padding::ImageButton)
        .checked(checked);
    let config = if controls.touch {
        config.interaction(
            false,
            !controls.external_indication && controls.touch_pressed == Some(id),
        )
    } else {
        config
    };
    let frame = controls.buttons.entry(id).or_default().draw(config);
    painter.canvas().rounded_rect(frame.background);
    *controls.animation_active |= frame.animating;
    frame.content_bounds
}

pub fn track_enabled(project: &Project, key: TrackKey) -> bool {
    match key.kind {
        TrackKind::Comment => project
            .comment_tracks
            .get(key.track_index)
            .is_some_and(|track| track.enabled),
        TrackKind::Caption => project
            .caption_tracks
            .get(key.track_index)
            .is_some_and(|track| track.enabled),
        TrackKind::Video => project
            .video_tracks
            .get(key.track_index)
            .is_some_and(|track| track.enabled),
        TrackKind::Audio => project
            .audio_tracks
            .get(key.track_index)
            .is_some_and(|track| track.enabled),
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
    let content_y = y + view.scroll_y;
    let (kind, track_index, row) = rows::track_at_y(project, content_y)?;
    let key = TrackKey { kind, track_index };
    let point = vec2(x as f32, y as f32);
    let action = track_buttons(kind)
        .find(|&action| {
            track_button_bounds(view, row, action).is_some_and(|bounds| bounds.contains(point))
        })
        .unwrap_or(TrackLabelAction::Select);
    Some((key, action))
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
