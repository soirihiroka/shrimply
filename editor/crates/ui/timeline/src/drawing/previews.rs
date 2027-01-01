use super::decoration::*;
use super::items::*;
use super::*;
use crate::project::ItemRef;
use crate::rows::{LayoutRow, indices_increase_downward, track_kind_label_color};
use nori::animation::{Instant as AnimationInstant, Timing, Transition, ease_out_cubic};
use shrimply_i18n::{text, text_args};
use std::time::Duration;

fn draw_ghost(draw: &TimelineDraw<'_>, placement: &MovePlacement, y: f64) {
    let ((start, end), _) = placement.destination;
    let (x, width) = item_rect(start, end, draw.timeline_x, draw.view);
    let color = drag_status_color(&draw.theme, true, placement.status);
    draw_framed_rect(
        draw.painter,
        rect(x - 1., y, width + 2., draw.view.track_height - 1.),
        1.,
        color.alpha_multiply(0.19),
        Stroke::new(1., color.alpha_multiply(0.72)),
    );
}

pub(super) fn draw_import_preview(
    draw: &TimelineDraw<'_>,
    drag: &scene::ImportDrag,
    motion: &mut MovePreview,
) {
    let placements = drag
        .clips
        .iter()
        .flat_map(|(clip, icon)| {
            [
                (TrackKind::Video, clip.video_base, clip.video_streams),
                (TrackKind::Audio, clip.audio_base, clip.audio_streams),
            ]
            .into_iter()
            .flat_map(move |(kind, base, count)| {
                (base..base + count).filter_map(move |track| {
                    let row = draw.layout.preview_row_for_track(kind, track)?;
                    Some((kind, row, clip, *icon))
                })
            })
        })
        .enumerate()
        .map(|(index, (kind, row, clip, icon))| {
            let position = ((clip.start, clip.end), row);
            MovePlacement {
                index,
                item: if kind == TrackKind::Video {
                    MoveItem::Video(icon)
                } else {
                    MoveItem::Audio
                },
                source: position,
                destination: position,
                status: DragPreviewStatus::Clear,
                valid: true,
            }
        });
    if let Some(point) = drag.point {
        motion.update_pointer(Some(point));
        motion.draw(draw, None, placements);
    } else {
        for placement in placements {
            draw_ghost(
                draw,
                &placement,
                row_screen_y(placement.destination.1, draw.view),
            );
        }
    }
}

enum MoveItem {
    Existing(project::ItemAddress),
    Video(Icon),
    Audio,
}

impl MoveItem {
    fn kind(&self) -> TrackKind {
        match self {
            Self::Existing(address) => address.kind(),
            Self::Video(_) => TrackKind::Video,
            Self::Audio => TrackKind::Audio,
        }
    }
}

#[derive(Default)]
pub(crate) struct MovePreview {
    pub(crate) ghosts: HashMap<usize, Transition>,
    pointer: Option<Vec2>,
    placements: Vec<MovePlacement>,
    import_audio: Option<Box<AudioItem>>,
}

struct MovePlacement {
    index: usize,
    item: MoveItem,
    source: ((Time, Time), usize),
    destination: ((Time, Time), usize),
    status: DragPreviewStatus,
    valid: bool,
}

impl MovePreview {
    pub fn animating(&self) -> bool {
        self.ghosts.values().any(|transition| transition.pending())
    }

    pub(super) fn update_pointer(&mut self, pointer: Option<Vec2>) {
        self.pointer = pointer.or(self.pointer);
    }

    fn draw(
        &mut self,
        draw: &TimelineDraw<'_>,
        grabbed_kind: Option<TrackKind>,
        placements: impl IntoIterator<Item = MovePlacement>,
    ) {
        const SNAP_TIMING: Timing = Timing {
            duration: Duration::from_millis(80),
            easing: ease_out_cubic,
        };
        self.placements.clear();
        self.placements.extend(placements);
        let view = draw.view;
        if grabbed_kind.is_none() {
            self.ghosts
                .retain(|index, _| *index < self.placements.len());
        }
        let Some(first) = self.placements.first() else {
            return;
        };
        let (grabbed_kind, anchor_time, anchor_y) = if let Some(kind) = grabbed_kind {
            let start_view = TimelineViewState {
                scroll_seconds: view.drag_start_scroll_seconds,
                seconds_per_pixel: view.drag_start_seconds_per_pixel,
                ..view
            };
            (
                kind,
                x_to_time(view.drag_start_x, start_view),
                view.drag_start_y + view.drag_start_scroll_y,
            )
        } else {
            // Grab the leading edge of the nearest stream of the first file.
            let pointer_y = f64::from(self.pointer.expect("import pointer").y) + view.scroll_y;
            let center = |row| row_y(row, view.track_height) + view.track_height / 2.;
            let distance = |p: &MovePlacement| (center(p.source.1) - pointer_y).abs();
            let anchor = self
                .placements
                .iter()
                .take_while(|p| p.source.0.0 == first.source.0.0)
                .min_by(|a, b| distance(a).total_cmp(&distance(b)))
                .unwrap_or(first);
            let ((start, _), row) = anchor.source;
            (anchor.item.kind(), start.as_secs_f64(), center(row))
        };
        let now = AnimationInstant::now();
        for placement in &self.placements {
            if !placement.valid {
                self.ghosts.remove(&placement.index);
                continue;
            }
            let target = row_y(placement.destination.1, view.track_height);
            let top = self
                .ghosts
                .entry(placement.index)
                .or_insert_with(|| Transition::new(target));
            top.advance(now, target, SNAP_TIMING);
            draw_ghost(draw, placement, top.value() - view.scroll_y);
        }

        let pointer = self
            .pointer
            .unwrap_or_else(|| vec2(view.drag_start_x as f32, view.drag_start_y as f32));
        let time_delta = x_to_time(f64::from(pointer.x), view) - anchor_time;
        let row_delta = f64::from(pointer.y) + view.scroll_y - anchor_y;
        let grabbed_downward = indices_increase_downward(grabbed_kind);
        let mut shifted = *draw;
        shifted.view.scroll_seconds -= time_delta;

        for placement in self.placements.drain(..) {
            let (range, row) = placement.source;
            let delta = if indices_increase_downward(placement.item.kind()) == grabbed_downward {
                row_delta
            } else {
                -row_delta
            };
            let y = row_screen_y(row, view) + delta;
            match placement.item {
                MoveItem::Existing(address) => {
                    draw_preview_item(&shifted, &address, range, PreviewTimeMode::Move, y)
                }
                MoveItem::Video(icon) => {
                    draw_video_item(
                        &shifted,
                        NaturalEndMarker::plain(range.0, range.1),
                        icon,
                        y,
                        false,
                        true,
                    );
                }
                MoveItem::Audio => {
                    let audio = self.import_audio.get_or_insert_with(Box::default);
                    (audio.start, audio.end) = range;
                    audio.source_duration = range.1.signed_sub(range.0);
                    draw_audio_preview(&shifted, audio, range, PreviewTimeMode::Move, y);
                }
            }
            if !placement.valid {
                draw_status_box(&shifted, range, y, false, placement.status, false);
            }
        }
    }
}

pub(super) fn draw_dragged_group(
    draw: &TimelineDraw<'_>,
    group: &DraggedGroup,
    motion: &mut MovePreview,
) {
    let status = match group.preview_status {
        DragPreviewStatus::Blocked if !group.blocked_indicators.is_empty() => {
            DragPreviewStatus::Clear
        }
        DragPreviewStatus::Overwrite if !group.overwrite_indicators.is_empty() => {
            DragPreviewStatus::Clear
        }
        status => status,
    };
    let placements = group.items.iter().enumerate().filter_map(|(index, item)| {
        let address = crate::selection_state::item_address(draw.project, item.key)?;
        let source_row = draw
            .layout
            .row_for_track(item.key.kind, item.key.track_index)?;
        let range = target_item_times(group, item)?;
        let destination_row = draw
            .layout
            .preview_row_for_track(item.key.kind, target_track_index(group, item)?)
            .unwrap_or(source_row);
        Some(MovePlacement {
            index,
            item: MoveItem::Existing(address),
            source: ((item.start, item.end), source_row),
            destination: (range, destination_row),
            status,
            valid: group.valid_drop,
        })
    });
    draw_collision_indicators(draw, &group.overwrite_indicators, &group.blocked_indicators);
    motion.draw(draw, Some(group.grabbed.kind), placements);
}

fn draw_preview_item(
    draw: &TimelineDraw<'_>,
    address: &project::ItemAddress,
    (start, end): (Time, Time),
    mode: PreviewTimeMode,
    y: f64,
) {
    let project = draw.project;
    let Some(source) = project.item(address) else {
        return;
    };
    let color = match source {
        ItemRef::Comment(source) => {
            let (fill, border) = comment_colors(source.color);
            draw_labeled_clip(draw, start, end, fill, border, &source.text, y, false);
            return;
        }
        ItemRef::Caption(source) => {
            draw_labeled_clip(
                draw,
                start,
                end,
                Color::YELLOW5,
                Color::YELLOW1,
                &source.text,
                y,
                false,
            );
            return;
        }
        ItemRef::Video(source) => {
            draw_video_item(
                draw,
                preview_video_marker(source, project.canvas_size, start, end, mode),
                video_item_icon(&source.content),
                y,
                false,
                crate::items::video_item_enabled(source),
            );
            Color::BLUE1
        }
        ItemRef::Audio(source) => {
            draw_audio_preview(draw, source, (start, end), mode, y);
            Color::GREEN1
        }
    };
    let Some((mut intro, mut outro)) = transition_durations(project, address) else {
        return;
    };
    if matches!(mode, PreviewTimeMode::Resize) {
        (intro, outro) = fitted_transition_durations(end.saturating_sub(start), intro, outro);
    }
    draw_item_transitions(
        draw,
        address,
        (start, end),
        (intro, outro),
        None,
        None,
        y,
        color,
    );
}

fn draw_collision_indicators(
    draw: &TimelineDraw<'_>,
    overwrite: &[DragIndicator],
    blocked: &[DragIndicator],
) {
    for (indicators, status) in [
        (overwrite, DragPreviewStatus::Overwrite),
        (blocked, DragPreviewStatus::Blocked),
    ] {
        for &indicator in indicators {
            let Some(row) = draw
                .layout
                .preview_row_for_track(indicator.kind, indicator.track_index)
            else {
                continue;
            };
            draw_status_box(
                draw,
                (indicator.start, indicator.end),
                row_screen_y(row, draw.view),
                true,
                status,
                true,
            );
        }
    }
}

pub(super) fn draw_cut_preview(draw: &TimelineDraw<'_>, cut: &TimelineCut) {
    let cut_x = time_to_x(cut.time.as_secs_f64(), draw.timeline_x, draw.view);
    if cut_x < draw.timeline_x || cut_x > draw.timeline_x + draw.timeline_width {
        return;
    }
    let stroke = Stroke::new(2.0, Color::YELLOW3);
    let segments = cut.keys.iter().flat_map(|key| {
        draw.layout
            .row_for_address(&key.track())
            .into_iter()
            .flat_map(move |row| {
                let start_y = row_screen_y(row, draw.view);
                dashed_vertical_segments(cut_x, start_y, start_y + draw.view.track_height, 6.0, 4.0)
            })
    });
    draw.painter.stroke_segments(segments, stroke);
}

pub(super) fn draw_virtual_track_ghosts(draw: &TimelineDraw<'_>, height: f64) {
    for (row, entry) in draw.layout.entries.iter().enumerate() {
        let LayoutRow::Virtual(key) = entry else {
            continue;
        };
        let y = row_screen_y(row, draw.view);
        if y >= height {
            continue;
        }
        let color = track_kind_label_color(key.kind);
        draw_framed_rect(
            draw.painter,
            rect(
                draw.timeline_x,
                y,
                draw.timeline_width,
                draw.view.track_height.min(height - y),
            ),
            0.,
            color.alpha_multiply(0.10),
            Stroke::new(1.0, color.alpha_multiply(0.72)),
        );
        draw.painter.text_at(
            vec2((draw.timeline_x + 8.0) as f32, (y + 11.0) as f32),
            text_args(
                "New %{kind}",
                &[("kind", text(key.kind.label()).into_owned())],
            ),
            FontId::proportional(LABEL_FONT_SIZE),
            color.alpha_multiply(0.92),
        );
        draw_track_divider(
            draw.painter,
            draw.timeline_x,
            y + draw.view.track_height,
            draw.timeline_width,
            draw.theme.sidebar_shade,
        );
    }
}

pub(super) fn draw_resize_drag(draw: &TimelineDraw<'_>, resize: &ResizeDrag) {
    if resize.ripple && resize.valid {
        return;
    }
    for item in &resize.items {
        let Some((start, end)) = resize_item_times(resize, item) else {
            continue;
        };
        let Some(row) = draw
            .layout
            .row_for_track(item.key.kind, item.key.track_index)
        else {
            continue;
        };
        let y = row_screen_y(row, draw.view);
        if let Some(address) = crate::selection_state::item_address(draw.project, item.key) {
            draw_preview_item(draw, &address, (start, end), PreviewTimeMode::Resize, y);
        }
        draw_status_box(
            draw,
            (start, end),
            y,
            resize.valid,
            resize.preview_status,
            false,
        );
    }
    draw_collision_indicators(
        draw,
        &resize.overwrite_indicators,
        &resize.blocked_indicators,
    );
}

pub(super) fn draw_status_box(
    draw: &TimelineDraw<'_>,
    (start, end): (Time, Time),
    y: f64,
    valid_drop: bool,
    status: DragPreviewStatus,
    fill_background: bool,
) {
    let (item_x, item_width) = item_rect(start, end, draw.timeline_x, draw.view);
    if item_width <= 0.0 {
        return;
    }
    let bounds = rect(
        item_x + 0.5,
        y + 0.5,
        (item_width - 1.0).max(1.0),
        draw.view.track_height - 2.0,
    );
    draw_status_frame(
        draw.painter,
        bounds,
        &draw.theme,
        valid_drop,
        status,
        fill_background,
    );
}

pub(crate) fn draw_status_frame(
    painter: &Painter,
    bounds: Rect,
    theme: &nori_theme::Colors,
    valid_drop: bool,
    status: DragPreviewStatus,
    fill_background: bool,
) {
    let color = drag_status_color(theme, valid_drop, status);
    let fill = if fill_background && status == DragPreviewStatus::Blocked {
        color.alpha_multiply(0.18)
    } else {
        Color::TRANSPARENT
    };
    draw_framed_rect(painter, bounds, 0., fill, Stroke::new(2.0, color));
}

fn drag_status_color(
    theme: &nori_theme::Colors,
    valid_drop: bool,
    status: DragPreviewStatus,
) -> Color {
    match (valid_drop, status) {
        (false, _) | (_, DragPreviewStatus::Blocked) => theme.error,
        (_, DragPreviewStatus::Overwrite) => theme.warning,
        (_, DragPreviewStatus::NewTrack | DragPreviewStatus::Clear) => theme.accent_blue_standalone,
    }
}
