use super::*;
use crate::project::{ItemKind, ItemRef, ProjectItem};
use nori::animation::{Instant as AnimationInstant, Timing, Transition, ease_out_cubic};
use shrimply_i18n::{text, text_args};
use std::time::Duration;

pub fn draw_import_preview(
    draw: &TimelineDraw<'_>,
    project: &Project,
    import_preview: &TimelineImportPreview,
    virtual_tracks: &[(TrackKind, usize)],
) {
    let preview = &import_preview.preview;
    for stream_index in 0..preview.video_streams {
        let track_index = preview.video_base + stream_index;
        let Some(row) =
            preview_row_for_track(project, virtual_tracks, TrackKind::Video, track_index)
        else {
            continue;
        };
        let y = row_screen_y(row, draw.view);
        draw_video_item(
            draw.painter,
            NaturalEndMarker {
                start: preview.start,
                end: preview.end,
                position: None,
                repeat_interval: None,
                real_start: None,
                real_end: None,
            },
            match import_preview
                .visual_kind
                .expect("video import preview has no visual kind")
            {
                import::VisualMediaKind::Video => Icon("video-camera-symbolic"),
                import::VisualMediaKind::Image => Icon("image-symbolic"),
                import::VisualMediaKind::Gif | import::VisualMediaKind::AnimatedImage => {
                    Icon("layers-symbolic")
                }
                import::VisualMediaKind::Svg => Icon("draw-symbolic"),
                import::VisualMediaKind::Pdf => Icon("rich-text-symbolic"),
                import::VisualMediaKind::Manim => Icon("manim-symbolic"),
                import::VisualMediaKind::Ebi => Icon("code-symbolic"),
                import::VisualMediaKind::Blender => Icon("blender-symbolic"),
                import::VisualMediaKind::LayeredImage => Icon("image-symbolic"),
                import::VisualMediaKind::Obj | import::VisualMediaKind::Gaussian => {
                    Icon("3d-box-symbolic")
                }
            },
            draw.timeline_x,
            y,
            draw.view,
            false,
        );
        draw_item_drag_outline(
            draw.painter,
            preview.start,
            preview.end,
            draw.timeline_x,
            y,
            draw.view,
            true,
        );
    }

    for stream_index in 0..preview.audio_streams {
        let track_index = preview.audio_base + stream_index;
        let Some(row) =
            preview_row_for_track(project, virtual_tracks, TrackKind::Audio, track_index)
        else {
            continue;
        };
        let y = row_screen_y(row, draw.view);
        let item = crate::project::AudioItem::builder(preview.start, preview.end)
            .id(uuid::Uuid::nil())
            .source_duration(import_preview.duration)
            .track_id(stream_index as u32)
            .file(import_preview.source.clone())
            .build();
        draw_audio_item(draw, &item, item.start, y, false);
        draw_item_drag_outline(
            draw.painter,
            preview.start,
            preview.end,
            draw.timeline_x,
            y,
            draw.view,
            true,
        );
    }
}

pub fn draw_text_drop_preview(
    draw: &TimelineDraw<'_>,
    project: &Project,
    preview: &external_content::TextPreview,
) {
    let Some(row) = row_for_track(project, preview.kind, preview.track_index) else {
        return;
    };
    let y = row_screen_y(row, draw.view);
    match preview.kind {
        TrackKind::Comment => draw_comment_item(
            draw.painter,
            &CommentItem::new(preview.start, preview.end, preview.text.clone()),
            draw.timeline_x,
            y,
            draw.view,
            false,
        ),
        TrackKind::Caption => draw_caption_item(
            draw.painter,
            &CaptionItem::new(preview.start, preview.end, preview.text.clone()),
            draw.timeline_x,
            y,
            draw.view,
            false,
        ),
        TrackKind::Video => draw_video_item(
            draw.painter,
            NaturalEndMarker {
                start: preview.start,
                end: preview.end,
                position: None,
                repeat_interval: None,
                real_start: None,
                real_end: None,
            },
            Icon("text-large-symbolic"),
            draw.timeline_x,
            y,
            draw.view,
            false,
        ),
        TrackKind::Audio => return,
    }
    draw_item_drag_outline(
        draw.painter,
        preview.start,
        preview.end,
        draw.timeline_x,
        y,
        draw.view,
        true,
    );
}

#[derive(Default)]
pub(crate) struct MovePreview {
    items: HashMap<usize, [Transition; 2]>,
    pointer: Option<panko::DVec2>,
    pointer_delta: panko::DVec2,
    projected_items: HashMap<usize, Option<ProjectedClip>>,
}

struct ProjectedClip {
    item: ProjectItem,
    sequence_path: Option<Vec<uuid::Uuid>>,
    played_range: Option<(Time, Time)>,
}

impl ProjectedClip {
    fn find(project: &Project, address: &project::ItemAddress) -> Option<Self> {
        let root = *address.sequence_path().first()?;
        let path = address.sequence_path();
        let track_id = address.track_id();
        let item_id = address.item_id();
        match address.kind() {
            ItemKind::Video => {
                let index = project
                    .video_tracks
                    .iter()
                    .position(|track| track.items.iter().any(|item| item.id == root))?;
                folded_sequence::projected_video_tracks(project, index, 0)
                    .into_iter()
                    .find(|track| track.sequence_path == path && track.track_id == track_id)?
                    .items
                    .into_iter()
                    .find(|item| item.item.id == item_id)
                    .map(|item| Self {
                        item: ProjectItem::Video(item.item),
                        sequence_path: item.sequence_path,
                        played_range: item.played_range,
                    })
            }
            ItemKind::Audio => {
                let index = project
                    .audio_tracks
                    .iter()
                    .position(|track| track.items.iter().any(|item| item.id == root))?;
                folded_sequence::projected_audio_tracks(project, index, 0)
                    .into_iter()
                    .find(|track| track.sequence_path == path && track.track_id == track_id)?
                    .items
                    .into_iter()
                    .find(|item| item.item.id == item_id)
                    .map(|item| Self {
                        item: ProjectItem::Audio(item.item),
                        sequence_path: item.sequence_path,
                        played_range: item.played_range,
                    })
            }
            ItemKind::Comment | ItemKind::Caption => None,
        }
    }

    fn appearance(&self) -> (ItemRef<'_>, Option<&[uuid::Uuid]>, Option<(Time, Time)>) {
        let item = match &self.item {
            ProjectItem::Video(item) => ItemRef::Video(item),
            ProjectItem::Audio(item) => ItemRef::Audio(item),
            ProjectItem::Comment(item) => ItemRef::Comment(item),
            ProjectItem::Caption(item) => ItemRef::Caption(item),
        };
        (item, self.sequence_path.as_deref(), self.played_range)
    }
}

struct MovePlacement<'a> {
    address: &'a project::ItemAddress,
    source: (Time, usize),
    destination: ((Time, Time), usize),
    status: DragPreviewStatus,
    valid: bool,
    snap_time: bool,
}

impl MovePreview {
    pub fn animating(&self) -> bool {
        self.items.values().flatten().any(|motion| motion.pending())
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.projected_items.clear();
        self.pointer = None;
        self.pointer_delta = panko::DVec2::ZERO;
    }

    pub fn update_pointer(&mut self, pointer: Option<Vec2>, view: TimelineViewState) {
        self.pointer_delta = pointer.map_or(panko::DVec2::ZERO, |pointer| {
            let scale = view.drag_start_seconds_per_pixel;
            let current = panko::DVec2::new(
                x_to_time(f64::from(pointer.x), view) / scale,
                f64::from(pointer.y) + view.scroll_y,
            );
            let previous = self.pointer.replace(current).unwrap_or_else(|| {
                panko::DVec2::new(
                    view.drag_start_scroll_seconds / scale + view.drag_start_x - timeline_x(view),
                    view.drag_start_y + view.drag_start_scroll_y,
                )
            });
            current - previous
        });
    }

    fn draw_item(
        &mut self,
        index: usize,
        draw: &TimelineDraw<'_>,
        project: &Project,
        placement: MovePlacement<'_>,
    ) {
        const SNAP_TIMING: Timing = Timing {
            duration: Duration::from_millis(72),
            easing: ease_out_cubic,
        };
        let (range, target_row) = placement.destination;
        let (source_start, source_row) = placement.source;
        let drag_scale = draw.view.drag_start_seconds_per_pixel;
        // Keep interpolation in content coordinates so scrolling moves the in-flight clip with its row.
        let [horizontal, vertical] = self.items.entry(index).or_insert_with(|| {
            [
                Transition::new(source_start.as_secs_f64() / drag_scale),
                Transition::new(row_y(source_row)),
            ]
        });
        let target_x = range.0.as_secs_f64() / drag_scale;
        let now = AnimationInstant::now();
        horizontal.translate(self.pointer_delta.x);
        vertical.translate(self.pointer_delta.y);
        horizontal.advance(
            now,
            target_x,
            if placement.snap_time {
                SNAP_TIMING
            } else {
                Timing {
                    duration: Duration::ZERO,
                    ..SNAP_TIMING
                }
            },
        );
        vertical.advance(now, row_y(target_row), SNAP_TIMING);
        let mut draw = *draw;
        draw.view.scroll_seconds += (target_x - horizontal.value()) * drag_scale;
        let y = vertical.value() - draw.view.scroll_y;
        let projected = if placement.address.is_root() {
            None
        } else {
            self.projected_items
                .entry(index)
                .or_insert_with(|| ProjectedClip::find(project, placement.address))
                .as_ref()
        };
        draw_preview_item(
            &draw,
            project,
            placement.address,
            range,
            PreviewTimeMode::Move,
            y,
            projected,
        );
        draw_item_drag_status_outline(
            draw.painter,
            range,
            draw.timeline_x,
            y,
            draw.view,
            placement.valid,
            placement.status,
        );
    }
}

pub(super) fn draw_dragged_group(
    draw: &TimelineDraw<'_>,
    project: &Project,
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
    for (index, item) in group.items.iter().enumerate() {
        let Some(address) = crate::selection_state::item_address(project, item.key) else {
            continue;
        };
        let Some(source_row) = row_for_track(project, item.key.kind, item.key.track_index) else {
            continue;
        };
        let Some(range) = group
            .preview_range
            .or_else(|| target_item_times(group, item))
        else {
            continue;
        };
        let destination_row = group
            .cross_scope_preview_row
            .or_else(|| {
                preview_row_for_track(
                    project,
                    virtual_tracks,
                    item.key.kind,
                    target_track_index(group, item)?,
                )
            })
            .unwrap_or(source_row);
        motion.draw_item(
            index,
            draw,
            project,
            MovePlacement {
                address: &address,
                source: (item.start, source_row),
                destination: (range, destination_row),
                status,
                valid: group.valid_drop,
                snap_time: snap_time || group.preview_range.is_some(),
            },
        );
    }
    draw_collision_indicators(
        draw,
        project,
        virtual_tracks,
        &group.overwrite_indicators,
        &group.blocked_indicators,
    );
}

pub(super) fn draw_dragged_folded_items(
    draw: &TimelineDraw<'_>,
    project: &Project,
    drag: &folded_sequence::FoldedDrag,
    motion: &mut MovePreview,
    snap_time: bool,
) {
    let rows = items::track_rows(project);
    let row_for =
        |address: &project::TrackAddress| rows.iter().position(|row| &row.address == address);
    for (index, item) in drag.items.iter().enumerate() {
        let Some(source_row) = row_for(&item.key.track()) else {
            continue;
        };
        let destination_row = drag
            .cross_scope_preview_row
            .or_else(|| row_for(&item.target_track))
            .unwrap_or(source_row);
        let range = (item.target_start, item.target_end);
        let track_times = (drag.cross_scope_preview_row.is_none() && drag.valid_drop)
            .then(|| crate::drop_area::track_preview_range(project, &item.target_track, range))
            .flatten();
        motion.draw_item(
            index,
            draw,
            project,
            MovePlacement {
                address: &item.key,
                source: (item.start, source_row),
                destination: (track_times.unwrap_or(range), destination_row),
                status: drag.preview_status,
                valid: drag.valid_drop,
                snap_time: snap_time || track_times.is_some(),
            },
        );
    }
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
    let Some((source, path, played_range)) = projected
        .map(ProjectedClip::appearance)
        .or_else(|| project.item(address).map(|item| (item, None, None)))
    else {
        return;
    };
    let folder_icon = path.map(|path| {
        if folded_sequence::expanded(project, path) {
            Icon("folder-open-symbolic")
        } else {
            Icon("folder-symbolic")
        }
    });
    let color = match source {
        ItemRef::Comment(source) => {
            let mut item = source.clone();
            item.start = start;
            item.end = end;
            draw_comment_item(draw.painter, &item, draw.timeline_x, y, draw.view, false);
            return;
        }
        ItemRef::Caption(source) => {
            let mut item = source.clone();
            item.start = start;
            item.end = end;
            draw_caption_item(draw.painter, &item, draw.timeline_x, y, draw.view, false);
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
                let (x, width) = item_rect(start, end, draw.timeline_x, draw.view);
                draw_live_playback_lock(draw.painter, source, rect(x, y, width, TRACK_HEIGHT));
                if matches!(source.content, VideoItemContent::Ebi(_))
                    && let Some(source_item) = project.video_item(address)
                {
                    let events = shrimply_project_document::source_events::for_item(
                        source_item,
                        project.canvas_size,
                    );
                    let mut item = source.clone();
                    item.start = start;
                    item.end = end;
                    super::source_events::draw(draw, &item, events.as_deref(), y);
                }
            }
            Color::BLUE1
        }
        ItemRef::Audio(source) => {
            let item = preview_audio_item(source, start, end, mode);
            let waveform_start = match mode {
                PreviewTimeMode::Move => item.start,
                PreviewTimeMode::Resize => source.start,
            };
            draw_audio_item(draw, &item, waveform_start, y, false);
            if let Some(icon) = folder_icon {
                let (x, width) = item_rect(start, end, draw.timeline_x, draw.view);
                draw_item_icon(
                    draw.painter,
                    rect(x, y, width, TRACK_HEIGHT),
                    icon,
                    Color::GREEN1,
                );
            }
            Color::GREEN1
        }
    };
    if projected.is_some() {
        super::folded::draw_unplayed_item_ranges(
            draw.painter,
            start,
            end,
            played_range,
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
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    overwrite: &[DragIndicator],
    blocked: &[DragIndicator],
) {
    for (indicators, status) in [
        (overwrite, DragPreviewStatus::Overwrite),
        (blocked, DragPreviewStatus::Blocked),
    ] {
        for &indicator in indicators {
            draw_drag_indicator(draw, project, virtual_tracks, indicator, status);
        }
    }
}

pub fn draw_drag_indicator(
    draw: &TimelineDraw<'_>,
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    indicator: DragIndicator,
    status: DragPreviewStatus,
) {
    let Some(row) = preview_row_for_track(
        project,
        virtual_tracks,
        indicator.kind,
        indicator.track_index,
    ) else {
        return;
    };
    let y = row_screen_y(row, draw.view);
    let (item_x, item_width) =
        item_rect(indicator.start, indicator.end, draw.timeline_x, draw.view);
    if item_width <= 0.0 || TRACK_HEIGHT <= 0.0 {
        return;
    }
    let (fill, stroke) = match status {
        DragPreviewStatus::Overwrite => (
            Color::new(1.0, 0.68, 0.20, 0.0),
            Color::new(1.0, 0.68, 0.20, 1.0),
        ),
        DragPreviewStatus::Blocked => (
            Color::new(1.0, 0.16, 0.12, 0.18),
            Color::new(1.0, 0.32, 0.28, 1.0),
        ),
        DragPreviewStatus::NewTrack | DragPreviewStatus::Clear => (
            Color::new(0.78, 0.88, 1.0, 0.12),
            Color::new(0.78, 0.88, 1.0, 1.0),
        ),
    };
    let indicator_rect = rect(
        item_x + 0.5,
        y + 0.5,
        (item_width - 1.0).max(1.0),
        TRACK_HEIGHT - 2.0,
    );
    draw.painter.rect_filled(indicator_rect, 0, fill);
    draw.painter.rect_stroke(
        indicator_rect,
        0,
        Stroke::new(2.0, stroke),
        StrokeKind::Inside,
    );
}

pub fn draw_cut_preview(
    painter: &TimelinePainter,
    project: &Project,
    view: TimelineViewState,
    cut: &TimelineCut,
    timeline_x: f64,
    timeline_width: f64,
) {
    let started = Instant::now();
    for key in &cut.keys {
        draw_cut_line(
            painter,
            project,
            view,
            key,
            cut.time.as_secs_f64(),
            timeline_x,
            timeline_width,
        );
    }
    let elapsed = started.elapsed();
    if elapsed.as_micros() > 500 {
        tracing::debug!(
            "timeline cut draw key={:?}:{} keys={} elapsed_us={}",
            cut.key.kind(),
            cut.key.item_id(),
            cut.keys.len(),
            elapsed.as_micros()
        );
    }
}

pub fn draw_cut_line(
    painter: &TimelinePainter,
    project: &Project,
    view: TimelineViewState,
    key: &crate::project::ItemAddress,
    time: f64,
    timeline_x: f64,
    timeline_width: f64,
) {
    let Some(row) = crate::items::row_for_address(project, &key.track()) else {
        return;
    };
    let start_y = row_screen_y(row, view);
    let cut_x = time_to_x(time, timeline_x, view);
    if cut_x < timeline_x || cut_x > timeline_x + timeline_width {
        return;
    }

    let dash = 6.0;
    let gap = 4.0;
    let mut y = start_y;
    let end_y = start_y + TRACK_HEIGHT;
    let stroke = Stroke::new(2.0, Color::new(0.94, 0.84, 0.30, 1.0));

    while y < end_y {
        let segment_end = (y + dash).min(end_y);
        painter.line_segment(
            [
                vec2(cut_x as f32, y as f32),
                vec2(cut_x as f32, segment_end as f32),
            ],
            stroke,
        );
        y += dash + gap;
    }
}

pub fn draw_virtual_track_ghosts(
    painter: &TimelinePainter,
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    timeline_x: f64,
    timeline_width: f64,
    height: f64,
    view: TimelineViewState,
) {
    for &virtual_track in virtual_tracks {
        let Some(row) = visual_row_for_virtual_track(project, virtual_tracks, virtual_track) else {
            continue;
        };
        let y = row_screen_y(row, view);
        if y >= height {
            continue;
        }

        let kind = virtual_track.0;
        let color = track_kind_label_color(kind);
        let ghost = rect(timeline_x, y, timeline_width, TRACK_HEIGHT.min(height - y));
        painter.rect_filled(ghost, 0, color.alpha_multiply(0.10));
        painter.rect_stroke(
            ghost,
            0,
            Stroke::new(1.0, color.alpha_multiply(0.72)),
            StrokeKind::Inside,
        );
        painter.system_text(
            vec2((timeline_x + 8.0) as f32, (y + 11.0) as f32),
            text_args("New %{kind}", &[("kind", text(kind.label()).into_owned())]),
            FontId::proportional(12.0),
            color.alpha_multiply(0.92),
        );
        draw_track_divider(painter, timeline_x, y, timeline_width);
    }
}

pub fn draw_resize_drag(
    draw: &TimelineDraw<'_>,
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    resize: &ResizeDrag,
) {
    for item in &resize.items {
        let Some((start, end)) = resize_item_times(resize, item) else {
            continue;
        };
        let Some(row) = row_for_track(project, item.key.kind, item.key.track_index) else {
            continue;
        };
        let y = row_screen_y(row, draw.view);
        if let Some(address) = crate::selection_state::item_address(project, item.key) {
            draw_preview_item(
                draw,
                project,
                &address,
                (start, end),
                PreviewTimeMode::Resize,
                y,
                None,
            );
        }
        draw_item_drag_status_outline(
            draw.painter,
            (start, end),
            draw.timeline_x,
            y,
            draw.view,
            resize.valid,
            resize.preview_status,
        );
    }
    draw_collision_indicators(
        draw,
        project,
        virtual_tracks,
        &resize.overwrite_indicators,
        &resize.blocked_indicators,
    );
}

pub fn preview_row_for_track(
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    kind: TrackKind,
    track_index: usize,
) -> Option<usize> {
    let virtual_track = (kind, track_index);
    if virtual_tracks.contains(&virtual_track) {
        return visual_row_for_virtual_track(project, virtual_tracks, virtual_track);
    }
    visual_row_for_track(project, kind, track_index, virtual_tracks)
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

pub fn visual_row_for_track(
    project: &Project,
    kind: TrackKind,
    track_index: usize,
    virtual_tracks: &[(TrackKind, usize)],
) -> Option<usize> {
    crate::items::projected_row_for_track(project, kind, track_index, virtual_tracks)
}

pub fn visual_row_for_virtual_track(
    project: &Project,
    virtual_tracks: &[(TrackKind, usize)],
    virtual_track: (TrackKind, usize),
) -> Option<usize> {
    crate::items::projected_row_for_virtual_track(project, virtual_tracks, virtual_track)
}

pub fn kind_order(kind: TrackKind) -> usize {
    match kind {
        TrackKind::Comment => 0,
        TrackKind::Caption => 1,
        TrackKind::Video => 2,
        TrackKind::Audio => 3,
    }
}

pub fn draw_item_drag_outline(
    painter: &TimelinePainter,
    start: Time,
    end: Time,
    x: f64,
    y: f64,
    view: TimelineViewState,
    valid_drop: bool,
) {
    draw_item_drag_status_outline(
        painter,
        (start, end),
        x,
        y,
        view,
        valid_drop,
        if valid_drop {
            DragPreviewStatus::Clear
        } else {
            DragPreviewStatus::Blocked
        },
    );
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
    let (start, end) = range;
    let (item_x, item_width) = item_rect(start, end, x, view);
    if item_width <= 0.0 || TRACK_HEIGHT <= 0.0 {
        return;
    }
    let color = match (valid_drop, status) {
        (false, _) | (_, DragPreviewStatus::Blocked) => Color::new(1.0, 0.32, 0.28, 1.0),
        (_, DragPreviewStatus::Overwrite) => Color::new(1.0, 0.68, 0.20, 1.0),
        (_, DragPreviewStatus::NewTrack | DragPreviewStatus::Clear) => {
            Color::new(0.78, 0.88, 1.0, 1.0)
        }
    };
    painter.rect_stroke(
        rect(
            item_x + 0.5,
            y + 0.5,
            (item_width - 1.0).max(1.0),
            TRACK_HEIGHT - 2.0,
        ),
        0,
        Stroke::new(2.0, color),
        StrokeKind::Inside,
    );
}
