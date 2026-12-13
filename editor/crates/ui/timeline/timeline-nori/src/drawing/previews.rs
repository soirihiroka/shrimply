use super::decoration::*;
use super::items::*;
use super::*;
use crate::project::{ItemKind, ItemRef, ProjectItem};
use crate::rows::{LayoutRow, TrackLayout, kind_order, track_kind_label_color};
use nori::animation::{Instant as AnimationInstant, Timing, Transition, ease_out_cubic};
use shrimply_i18n::{text, text_args};
use std::{cell::RefCell, time::Duration};

pub(super) fn draw_import_preview(
    draw: &TimelineDraw<'_>,
    layout: &TrackLayout,
    import_preview: &TimelineImportPreview,
    virtual_tracks: &[(TrackKind, usize)],
) {
    let preview = &import_preview.preview;
    let visual_icon = import_preview.visual_kind.map(visual_media_kind_icon);
    for stream_index in 0..preview.video_streams {
        let Some(row) = layout.preview_row_for_track(
            virtual_tracks,
            TrackKind::Video,
            preview.video_base + stream_index,
        ) else {
            continue;
        };
        let y = row_screen_y(row, draw.view);
        draw_video_item(
            draw.painter,
            NaturalEndMarker::plain(preview.start, preview.end),
            visual_icon.expect("video import preview has no visual kind"),
            draw.timeline_x,
            y,
            draw.view,
            false,
        );
        draw_status_box(draw.painter, (preview.start, preview.end), draw.timeline_x, y, draw.view, true, DragPreviewStatus::Clear, false);
    }
    for stream_index in 0..preview.audio_streams {
        let Some(row) = layout.preview_row_for_track(
            virtual_tracks,
            TrackKind::Audio,
            preview.audio_base + stream_index,
        ) else {
            continue;
        };
        let y = row_screen_y(row, draw.view);
        let item = crate::project::AudioItem::builder(preview.start, preview.end)
            .id(uuid::Uuid::nil())
            .source_duration(import_preview.duration)
            .track_id(stream_index as u32)
            .file(import_preview.source.clone())
            .build();
        draw_audio_preview(draw, &item, (item.start, item.end), PreviewTimeMode::Move, y, false, None);
        draw_status_box(draw.painter, (preview.start, preview.end), draw.timeline_x, y, draw.view, true, DragPreviewStatus::Clear, false);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn draw_text_drop_preview(
    draw: &TimelineDraw<'_>,
    layout: &TrackLayout,
    preview: &external_content::TextPreview,
) {
    let Some(row) = layout.row_for_track(preview.kind, preview.track_index) else {
        return;
    };
    let y = row_screen_y(row, draw.view);
    match preview.kind {
        TrackKind::Comment => {
            let (fill, border) = comment_colors(crate::project::CommentColor::default());
            draw_labeled_clip(
                draw.painter,
                preview.start,
                preview.end,
                fill,
                border,
                &preview.text,
                draw.timeline_x,
                y,
                draw.view,
                false,
            );
        }
        TrackKind::Caption => draw_labeled_clip(
            draw.painter,
            preview.start,
            preview.end,
            Color::YELLOW5,
            Color::YELLOW1,
            &preview.text,
            draw.timeline_x,
            y,
            draw.view,
            false,
        ),
        TrackKind::Video => draw_video_item(
            draw.painter,
            NaturalEndMarker::plain(preview.start, preview.end),
            Icon("text-large-symbolic"),
            draw.timeline_x,
            y,
            draw.view,
            false,
        ),
        TrackKind::Audio => return,
    }
    draw_status_box(draw.painter, (preview.start, preview.end), draw.timeline_x, y, draw.view, true, DragPreviewStatus::Clear, false);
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
        self.ghosts.values().flatten().any(Transition::pending)
    }

    pub fn clear(&mut self) {
        self.ghosts.clear();
        self.projected_items.get_mut().clear();
        self.placements.clear();
        self.pointer = None;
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
        project: &Project,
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
            let h_timing = if placement.snap_time { SNAP_TIMING } else { IMMEDIATE };
            left.advance(now, target[0], h_timing);
            right.advance(now, target[1], h_timing);
            top.advance(now, target[2], SNAP_TIMING);
            let x = time_to_x(left.value() * scale, draw.timeline_x, draw.view);
            let width = ((right.value() - left.value()) * scale / draw.view.seconds_per_pixel)
                .max(MIN_ITEM_PIXEL_WIDTH);
            let bounds = rect(x - 1.0, top.value() - draw.view.scroll_y, width + 2.0, TRACK_HEIGHT - 1.0);
            let color = drag_status_color(true, placement.status);
            draw.painter.rect_filled(bounds, 1, color.alpha_multiply(0.19));
            draw.painter.rect_stroke(bounds, 1, Stroke::new(1.0, color.alpha_multiply(0.72)), StrokeKind::Inside);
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
        let row_delta = f64::from(pointer.y) - view.drag_start_y - view.drag_start_scroll_y;
        let mut shifted = *draw;
        shifted.view.scroll_seconds -= time_delta;

        let projected = self.projected_items.get_mut();
        for placement in self.placements.drain(..) {
            let (range, row) = placement.source;
            let y = row_y(row) + row_delta;
            draw_preview_item(
                &shifted,
                project,
                &placement.address,
                range,
                PreviewTimeMode::Move,
                y,
                projected.get(&placement.index),
            );
            if !placement.valid {
                draw_status_box(
                    shifted.painter,
                    range,
                    shifted.timeline_x,
                    y,
                    shifted.view,
                    false,
                    placement.status,
                    false,
                );
            }
        }
    }
}

pub(super) fn draw_dragged_group(
    draw: &TimelineDraw<'_>,
    project: &Project,
    layout: &TrackLayout,
    group: &DraggedGroup,
    virtual_tracks: &[(TrackKind, usize)],
    motion: &mut MovePreview,
    snap_time: bool,
) {
    let status = match group.preview_status {
        DragPreviewStatus::Blocked if !group.blocked_indicators.is_empty() => DragPreviewStatus::Clear,
        DragPreviewStatus::Overwrite if !group.overwrite_indicators.is_empty() => DragPreviewStatus::Clear,
        status => status,
    };
    let placements = group.items.iter().enumerate().filter_map(|(index, item)| {
        let address = crate::selection_state::item_address(project, item.key)?;
        let source_row = layout.row_for_track(item.key.kind, item.key.track_index)?;
        let range = target_item_times(group, item)?;
        let destination_row = group
            .cross_scope_preview_row
            .or_else(|| {
                layout.preview_row_for_track(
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
        layout,
        virtual_tracks,
        &group.overwrite_indicators,
        &group.blocked_indicators,
    );
    motion.draw(draw, project, placements);
}

pub(super) fn draw_dragged_folded_items(
    draw: &TimelineDraw<'_>,
    project: &Project,
    layout: &TrackLayout,
    drag: &folded_sequence::FoldedDrag,
    motion: &mut MovePreview,
    snap_time: bool,
) {
    let placements = drag.items.iter().enumerate().filter_map(|(index, item)| {
        let source_row = layout.row_for_address(&item.key.track())?;
        let destination_row = drag
            .cross_scope_preview_row
            .or_else(|| layout.row_for_address(&item.target_track))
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
    motion.draw(draw, project, placements);
}

fn draw_preview_item(
    draw: &TimelineDraw<'_>,
    project: &Project,
    address: &project::ItemAddress,
    (start, end): (Time, Time),
    mode: PreviewTimeMode,
    y: f64,
    projected: Option<&ProjectedClip>,
) {
    let Some(source) = projected
        .map(ProjectedClip::source)
        .or_else(|| project.item(address))
    else {
        return;
    };
    let folder_icon = projected
        .and_then(|clip| clip.sequence_path.as_deref())
        .map(|path| {
            if folded_sequence::expanded(project, path) {
                Icon("folder-open-symbolic")
            } else {
                Icon("folder-symbolic")
            }
        });
    let color = match source {
        ItemRef::Comment(source) => {
            let (fill, border) = comment_colors(source.color);
            draw_labeled_clip(draw.painter, start, end, fill, border, &source.text, draw.timeline_x, y, draw.view, false);
            return;
        }
        ItemRef::Caption(source) => {
            draw_labeled_clip(draw.painter, start, end, Color::YELLOW5, Color::YELLOW1, &source.text, draw.timeline_x, y, draw.view, false);
            return;
        }
        ItemRef::Video(source) => {
            draw_video_item(
                draw.painter,
                preview_video_marker(source, project.canvas_size, start, end, mode),
                folder_icon.unwrap_or_else(|| video_item_icon(&source.content)),
                draw.timeline_x,
                y,
                draw.view,
                false,
            );
            if projected.is_some() {
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let (x, width) = item_rect(start, end, draw.timeline_x, draw.view);
                    draw_live_playback_lock(draw.painter, source, rect(x, y, width, TRACK_HEIGHT));
                }
                if matches!(source.content, VideoItemContent::Ebi(_))
                    && let Some(source_item) = project.video_item(address)
                {
                    let events = shrimply_project_document::source_events::for_item(
                        source_item,
                        project.canvas_size,
                    );
                    draw_source_events(draw, source, (start, end), events.as_deref(), y);
                }
            }
            Color::BLUE1
        }
        ItemRef::Audio(source) => {
            draw_audio_preview(draw, source, (start, end), mode, y, false, folder_icon);
            Color::GREEN1
        }
    };
    if let Some(clip) = projected {
        super::folded::draw_unplayed_item_ranges(
            draw.painter,
            start,
            end,
            clip.played_range,
            y,
            draw.timeline_x,
            draw.view,
        );
    }
    let Some((mut intro, mut outro)) = transition_durations(project, address) else {
        return;
    };
    if matches!(mode, PreviewTimeMode::Resize) {
        (intro, outro) = fitted_transition_durations(end.saturating_sub(start), intro, outro);
    }
    draw_item_transitions(
        draw.painter,
        address,
        start,
        end,
        intro,
        outro,
        None,
        None,
        draw.timeline_x,
        y,
        draw.view,
        color,
    );
}

fn draw_collision_indicators(
    draw: &TimelineDraw<'_>,
    layout: &TrackLayout,
    virtual_tracks: &[(TrackKind, usize)],
    overwrite: &[DragIndicator],
    blocked: &[DragIndicator],
) {
    for (indicators, status) in [
        (overwrite, DragPreviewStatus::Overwrite),
        (blocked, DragPreviewStatus::Blocked),
    ] {
        for &indicator in indicators {
            let Some(row) = layout.preview_row_for_track(
                virtual_tracks,
                indicator.kind,
                indicator.track_index,
            ) else {
                continue;
            };
            draw_status_box(
                draw.painter,
                (indicator.start, indicator.end),
                draw.timeline_x,
                row_screen_y(row, draw.view),
                draw.view,
                true,
                status,
                true,
            );
        }
    }
}

pub(super) fn draw_cut_preview(
    painter: &TimelinePainter,
    layout: &TrackLayout,
    view: TimelineViewState,
    cut: &TimelineCut,
    timeline_x: f64,
    timeline_width: f64,
) {
    let cut_x = time_to_x(cut.time.as_secs_f64(), timeline_x, view);
    if cut_x < timeline_x || cut_x > timeline_x + timeline_width {
        return;
    }
    let stroke = Stroke::new(2.0, Color::new(0.94, 0.84, 0.30, 1.0));
    for key in &cut.keys {
        if let Some(row) = layout.row_for_address(&key.track()) {
            let start_y = row_screen_y(row, view);
            draw_dashed_vertical_line(painter, cut_x, start_y, start_y + TRACK_HEIGHT, 6.0, 4.0, stroke);
        }
    }
}

pub(super) fn draw_virtual_track_ghosts(
    painter: &TimelinePainter,
    layout: &TrackLayout,
    timeline_x: f64,
    timeline_width: f64,
    height: f64,
    view: TimelineViewState,
) {
    for (row, entry) in layout.entries.iter().enumerate() {
        let LayoutRow::Virtual(key) = entry else {
            continue;
        };
        let kind = key.kind;
        let y = row_screen_y(row, view);
        if y >= height {
            continue;
        }
        let color = track_kind_label_color(kind);
        let ghost = rect(timeline_x, y, timeline_width, TRACK_HEIGHT.min(height - y));
        painter.rect_filled(ghost, 0, color.alpha_multiply(0.10));
        painter.rect_stroke(ghost, 0, Stroke::new(1.0, color.alpha_multiply(0.72)), StrokeKind::Inside);
        painter.system_text(
            vec2((timeline_x + 8.0) as f32, (y + 11.0) as f32),
            text_args("New %{kind}", &[("kind", text(kind.label()).into_owned())]),
            FontId::proportional(LABEL_FONT_SIZE),
            color.alpha_multiply(0.92),
        );
        draw_theme_track_divider(painter, timeline_x, y, timeline_width);
    }
}

pub(super) fn draw_resize_drag(
    draw: &TimelineDraw<'_>,
    project: &Project,
    layout: &TrackLayout,
    virtual_tracks: &[(TrackKind, usize)],
    resize: &ResizeDrag,
) {
    for item in &resize.items {
        let Some((start, end)) = resize_item_times(resize, item) else {
            continue;
        };
        let Some(row) = layout.row_for_track(item.key.kind, item.key.track_index) else {
            continue;
        };
        let y = row_screen_y(row, draw.view);
        if let Some(address) = crate::selection_state::item_address(project, item.key) {
            draw_preview_item(draw, project, &address, (start, end), PreviewTimeMode::Resize, y, None);
        }
        draw_status_box(
            draw.painter,
            (start, end),
            draw.timeline_x,
            y,
            draw.view,
            resize.valid,
            resize.preview_status,
            false,
        );
    }
    draw_collision_indicators(
        draw,
        layout,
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

pub fn draw_item_drag_status_outline(
    painter: &TimelinePainter,
    range: (Time, Time),
    x: f64,
    y: f64,
    view: TimelineViewState,
    valid_drop: bool,
    status: DragPreviewStatus,
) {
    draw_status_box(painter, range, x, y, view, valid_drop, status, false);
}

#[allow(clippy::too_many_arguments)]
fn draw_status_box(
    painter: &TimelinePainter,
    (start, end): (Time, Time),
    x: f64,
    y: f64,
    view: TimelineViewState,
    valid_drop: bool,
    status: DragPreviewStatus,
    fill_background: bool,
) {
    let (item_x, item_width) = item_rect(start, end, x, view);
    if item_width <= 0.0 || TRACK_HEIGHT <= 0.0 {
        return;
    }
    let bounds = rect(item_x + 0.5, y + 0.5, (item_width - 1.0).max(1.0), TRACK_HEIGHT - 2.0);
    if fill_background {
        let fill = match status {
            DragPreviewStatus::Overwrite => Color::new(1.0, 0.68, 0.20, 0.0),
            DragPreviewStatus::Blocked => Color::new(1.0, 0.16, 0.12, 0.18),
            DragPreviewStatus::NewTrack | DragPreviewStatus::Clear => {
                Color::new(0.78, 0.88, 1.0, 0.12)
            }
        };
        painter.rect_filled(bounds, 0, fill);
    }
    painter.rect_stroke(
        bounds,
        0,
        Stroke::new(2.0, drag_status_color(valid_drop, status)),
        StrokeKind::Inside,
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
