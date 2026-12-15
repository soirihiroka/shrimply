use super::decoration::*;
use super::items::*;
use super::tracks::folder_icon;
use super::*;
use crate::project::{ItemKind, ItemRef, ProjectItem};
use crate::rows::{LayoutRow, indices_increase_downward, kind_order, track_kind_label_color};
use nori::animation::{Instant as AnimationInstant, Timing, Transition, ease_out_cubic};
use shrimply_i18n::{text, text_args};
use std::{cell::RefCell, time::Duration};

pub(super) fn draw_import_preview(
    draw: &TimelineDraw<'_>,
    import_preview: &TimelineImportPreview,
    virtual_tracks: &[(TrackKind, usize)],
) {
    let preview = &import_preview.preview;
    let visual_icon = import_preview.visual_kind.map(visual_media_kind_icon);
    let range = (preview.start, preview.end);
    for stream_index in 0..preview.video_streams {
        let Some(row) = draw.layout.preview_row_for_track(
            virtual_tracks,
            TrackKind::Video,
            preview.video_base + stream_index,
        ) else {
            continue;
        };
        let y = row_screen_y(row, draw.view);
        draw_video_item(
            draw,
            NaturalEndMarker::plain(range.0, range.1),
            visual_icon.expect("video import preview has no visual kind"),
            y,
            false,
        );
        draw_status_box(draw, range, y, true, DragPreviewStatus::Clear, false);
    }
    for stream_index in 0..preview.audio_streams {
        let Some(row) = draw.layout.preview_row_for_track(
            virtual_tracks,
            TrackKind::Audio,
            preview.audio_base + stream_index,
        ) else {
            continue;
        };
        let y = row_screen_y(row, draw.view);
        let item = crate::project::AudioItem::builder(range.0, range.1)
            .id(uuid::Uuid::nil())
            .source_duration(import_preview.duration)
            .track_id(stream_index as u32)
            .file(import_preview.source.clone())
            .build();
        draw_audio_preview(draw, &item, range, PreviewTimeMode::Move, y, false, None);
        draw_status_box(draw, range, y, true, DragPreviewStatus::Clear, false);
    }
}

#[derive(Default)]
pub(crate) struct MovePreview {
    ghosts: HashMap<usize, [Transition; 3]>,
    pointer: Option<Vec2>,
    projected_items: RefCell<HashMap<usize, ProjectedClip>>,
    placements: Vec<MovePlacement>,
}

pub(super) struct ProjectedClip {
    pub item: ProjectItem,
    pub sequence_path: Option<Vec<uuid::Uuid>>,
    pub played_range: Option<(Time, Time)>,
}

impl ProjectedClip {
    fn source(&self) -> ItemRef<'_> {
        match &self.item {
            ProjectItem::Video(item) => ItemRef::Video(item),
            ProjectItem::Audio(item) => ItemRef::Audio(item),
            ProjectItem::Comment(item) => ItemRef::Comment(item),
            ProjectItem::Caption(item) => ItemRef::Caption(item),
        }
    }
}

struct MovePlacement {
    index: usize,
    address: project::ItemAddress,
    source: ((Time, Time), usize),
    destination: ((Time, Time), usize),
    status: DragPreviewStatus,
    valid: bool,
    snap_time: bool,
}

impl MovePreview {
    pub fn animating(&self) -> bool {
        self.ghosts
            .values()
            .flatten()
            .any(|transition| transition.pending())
    }

    pub(super) fn capture_projected(
        &self,
        drag: &folded_sequence::FoldedDrag,
        kind: ItemKind,
        mut find: impl FnMut(&project::ItemAddress) -> Option<ProjectedClip>,
    ) {
        let mut projected = self.projected_items.borrow_mut();
        if projected.len() == drag.items.len() {
            return;
        }
        for (index, item) in drag
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.key.kind() == kind)
        {
            if let hashbrown::hash_map::Entry::Vacant(entry) = projected.entry(index)
                && let Some(clip) = find(&item.key)
            {
                entry.insert(clip);
            }
        }
    }

    pub(super) fn update_pointer(&mut self, pointer: Option<Vec2>) {
        self.pointer = pointer.or(self.pointer);
    }

    fn draw(
        &mut self,
        draw: &TimelineDraw<'_>,
        grabbed_kind: TrackKind,
        placements: impl IntoIterator<Item = MovePlacement>,
    ) {
        const SNAP_TIMING: Timing = Timing {
            duration: Duration::from_millis(80),
            easing: ease_out_cubic,
        };
        const IMMEDIATE: Timing = Timing {
            duration: Duration::ZERO,
            ..SNAP_TIMING
        };

        self.placements.clear();
        self.placements.extend(placements);
        let now = AnimationInstant::now();
        for placement in &self.placements {
            if !placement.valid {
                self.ghosts.remove(&placement.index);
                continue;
            }
            let ((start, end), row) = placement.destination;
            let scale = draw.view.drag_start_seconds_per_pixel;
            let target = [
                start.as_secs_f64() / scale,
                end.as_secs_f64() / scale,
                row_y(row),
            ];
            let [left, right, top] = self
                .ghosts
                .entry(placement.index)
                .or_insert_with(|| target.map(Transition::new));
            let h_timing = if placement.snap_time {
                SNAP_TIMING
            } else {
                IMMEDIATE
            };
            left.advance(now, target[0], h_timing);
            right.advance(now, target[1], h_timing);
            top.advance(now, target[2], SNAP_TIMING);
            let x = time_to_x(left.value() * scale, draw.timeline_x, draw.view);
            let width = ((right.value() - left.value()) * scale / draw.view.seconds_per_pixel)
                .max(MIN_ITEM_PIXEL_WIDTH);
            let color = drag_status_color(true, placement.status);
            draw_framed_rect(
                draw.painter,
                rect(
                    x - 1.0,
                    top.value() - draw.view.scroll_y,
                    width + 2.0,
                    TRACK_HEIGHT - 1.0,
                ),
                1.,
                color.alpha_multiply(0.19),
                Stroke::new(1.0, color.alpha_multiply(0.72)),
            );
        }

        let view = draw.view;
        let pointer = self
            .pointer
            .unwrap_or_else(|| vec2(view.drag_start_x as f32, view.drag_start_y as f32));
        let start_view = TimelineViewState {
            scroll_seconds: view.drag_start_scroll_seconds,
            seconds_per_pixel: view.drag_start_seconds_per_pixel,
            ..view
        };
        let time_delta =
            x_to_time(f64::from(pointer.x), view) - x_to_time(view.drag_start_x, start_view);
        let row_delta =
            (f64::from(pointer.y) + view.scroll_y) - (view.drag_start_y + view.drag_start_scroll_y);
        let grabbed_downward = indices_increase_downward(grabbed_kind);
        let mut shifted = *draw;
        shifted.view.scroll_seconds -= time_delta;

        let projected = self.projected_items.get_mut();
        for placement in self.placements.drain(..) {
            let (range, row) = placement.source;
            let delta = if indices_increase_downward(placement.address.kind()) == grabbed_downward {
                row_delta
            } else {
                -row_delta
            };
            let y = row_screen_y(row, view) + delta;
            draw_preview_item(
                &shifted,
                &placement.address,
                range,
                PreviewTimeMode::Move,
                y,
                false,
                true,
                projected.get(&placement.index),
            );
            if !placement.valid {
                draw_status_box(&shifted, range, y, false, placement.status, false);
            }
        }
    }
}

pub(super) fn draw_dragged_group(
    draw: &TimelineDraw<'_>,
    group: &DraggedGroup,
    virtual_tracks: &[(TrackKind, usize)],
    motion: &mut MovePreview,
    snap_time: bool,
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
        let destination_row = group
            .cross_scope_preview_row
            .or_else(|| {
                draw.layout.preview_row_for_track(
                    virtual_tracks,
                    item.key.kind,
                    target_track_index(group, item)?,
                )
            })
            .unwrap_or(source_row);
        Some(MovePlacement {
            index,
            address,
            source: ((item.start, item.end), source_row),
            destination: (range, destination_row),
            status,
            valid: group.valid_drop,
            snap_time,
        })
    });
    draw_collision_indicators(
        draw,
        virtual_tracks,
        &group.overwrite_indicators,
        &group.blocked_indicators,
    );
    motion.draw(draw, group.grabbed.kind, placements);
}

pub(super) fn draw_dragged_folded_items(
    draw: &TimelineDraw<'_>,
    drag: &folded_sequence::FoldedDrag,
    motion: &mut MovePreview,
    snap_time: bool,
) {
    let placements = drag.items.iter().enumerate().filter_map(|(index, item)| {
        let source_row = draw.layout.row_for_address(&item.key.track())?;
        let destination_row = drag
            .cross_scope_preview_row
            .or_else(|| draw.layout.row_for_address(&item.target_track))
            .unwrap_or(source_row);
        Some(MovePlacement {
            index,
            address: item.key.clone(),
            source: ((item.start, item.end), source_row),
            destination: ((item.target_start, item.target_end), destination_row),
            status: drag.preview_status,
            valid: drag.valid_drop,
            snap_time,
        })
    });
    motion.draw(draw, drag.key.kind(), placements);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_preview_item(
    draw: &TimelineDraw<'_>,
    address: &project::ItemAddress,
    (start, end): (Time, Time),
    mode: PreviewTimeMode,
    y: f64,
    selected: bool,
    with_transitions: bool,
    projected: Option<&ProjectedClip>,
) {
    let project = draw.project;
    let Some(source) = projected
        .map(ProjectedClip::source)
        .or_else(|| project.item(address))
    else {
        return;
    };
    let icon = projected
        .and_then(|clip| clip.sequence_path.as_deref())
        .map(|path| folder_icon(folded_sequence::expanded(project, path)));
    let color = match source {
        ItemRef::Comment(source) => {
            let (fill, border) = comment_colors(source.color);
            draw_labeled_clip(draw, start, end, fill, border, &source.text, y, selected);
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
                selected,
            );
            return;
        }
        ItemRef::Video(source) => {
            let span = draw_video_item(
                draw,
                preview_video_marker(source, project.canvas_size, start, end, mode),
                icon.unwrap_or_else(|| video_item_icon(&source.content)),
                y,
                selected,
            );
            if projected.is_some() {
                let events = matches!(source.content, VideoItemContent::Ebi(_))
                    .then(|| project.video_item(address))
                    .flatten()
                    .and_then(|src| {
                        shrimply_project_document::source_events::for_item(src, project.canvas_size)
                    });
                draw_video_overlays(
                    draw,
                    source,
                    (start, end),
                    span,
                    events.as_deref(),
                    y,
                    false,
                );
            }
            Color::BLUE1
        }
        ItemRef::Audio(source) => {
            draw_audio_preview(draw, source, (start, end), mode, y, selected, icon);
            Color::GREEN1
        }
    };
    if let Some(clip) = projected {
        super::folded::draw_unplayed_item_ranges(draw, start, end, clip.played_range, y);
    }
    if !with_transitions {
        return;
    }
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
    virtual_tracks: &[(TrackKind, usize)],
    overwrite: &[DragIndicator],
    blocked: &[DragIndicator],
) {
    for (indicators, status) in [
        (overwrite, DragPreviewStatus::Overwrite),
        (blocked, DragPreviewStatus::Blocked),
    ] {
        for &indicator in indicators {
            let Some(row) = draw.layout.preview_row_for_track(
                virtual_tracks,
                indicator.kind,
                indicator.track_index,
            ) else {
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
    let stroke = Stroke::new(2.0, Color::new(0.94, 0.84, 0.30, 1.0));
    let segments = cut.keys.iter().flat_map(|key| {
        draw.layout
            .row_for_address(&key.track())
            .into_iter()
            .flat_map(move |row| {
                let start_y = row_screen_y(row, draw.view);
                dashed_vertical_segments(cut_x, start_y, start_y + TRACK_HEIGHT, 6.0, 4.0)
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
                TRACK_HEIGHT.min(height - y),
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
            y,
            draw.timeline_width,
            draw.theme.sidebar_shade,
        );
    }
}

pub(super) fn draw_resize_drag(
    draw: &TimelineDraw<'_>,
    virtual_tracks: &[(TrackKind, usize)],
    resize: &ResizeDrag,
) {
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
            draw_preview_item(
                draw,
                &address,
                (start, end),
                PreviewTimeMode::Resize,
                y,
                false,
                true,
                None,
            );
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
        virtual_tracks,
        &resize.overwrite_indicators,
        &resize.blocked_indicators,
    );
}

pub fn active_virtual_tracks(
    dragged_group: Option<&DraggedGroup>,
    import_preview: Option<&TimelineImportPreview>,
) -> Vec<(TrackKind, usize)> {
    let mut tracks = Vec::new();
    if let Some(group) = dragged_group {
        tracks.extend(group.new_tracks.iter().copied());
    } else if let Some(preview) = import_preview {
        tracks.extend(preview.preview.virtual_tracks.iter().copied());
    }
    tracks.sort_by_key(|track| (kind_order(track.0), track.1));
    tracks.dedup();
    tracks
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
    if item_width <= 0.0 || TRACK_HEIGHT <= 0.0 {
        return;
    }
    let bounds = rect(
        item_x + 0.5,
        y + 0.5,
        (item_width - 1.0).max(1.0),
        TRACK_HEIGHT - 2.0,
    );
    let fill = if fill_background {
        match status {
            DragPreviewStatus::Overwrite => Color::TRANSPARENT,
            DragPreviewStatus::Blocked => Color::new(1.0, 0.16, 0.12, 0.18),
            DragPreviewStatus::NewTrack | DragPreviewStatus::Clear => {
                Color::new(0.78, 0.88, 1.0, 0.12)
            }
        }
    } else {
        Color::TRANSPARENT
    };
    draw_framed_rect(
        draw.painter,
        bounds,
        0.,
        fill,
        Stroke::new(2.0, drag_status_color(valid_drop, status)),
    );
}

fn drag_status_color(valid_drop: bool, status: DragPreviewStatus) -> Color {
    match (valid_drop, status) {
        (false, _) | (_, DragPreviewStatus::Blocked) => Color::new(1.0, 0.32, 0.28, 1.0),
        (_, DragPreviewStatus::Overwrite) => Color::new(1.0, 0.68, 0.20, 1.0),
        (_, DragPreviewStatus::NewTrack | DragPreviewStatus::Clear) => {
            Color::new(0.78, 0.88, 1.0, 1.0)
        }
    }
}
