use super::decoration::*;
use super::items::*;
use super::previews::draw_item_drag_status_outline;
use super::*;
use crate::items::TimelineItem;
use crate::project::{AudioSource, ItemAddress, TrackAddress};
use crate::rows::TrackLayout;

#[derive(Clone, Copy)]
pub struct TrackDrawInput<'a> {
    pub scratch: nori_ui::frame::FrameScratch<'a>,
    pub painter: &'a TimelinePainter<'a>,
    pub project: &'a Project,
    pub layout: &'a TrackLayout,
    pub selected_items: &'a [ItemKey],
    pub selected_nested_items: &'a [ItemAddress],
    pub move_preview: &'a MovePreview,
    pub folded_drag: Option<&'a folded_sequence::FoldedDrag>,
    pub selected_tracks: &'a [TrackAddress],
    pub dragged_group: Option<&'a DraggedGroup>,
    pub resize_drag: Option<&'a ResizeDrag>,
    pub transition_drag: Option<&'a TransitionDrag>,
    pub clip_transition_drag: Option<&'a ClipTransitionDrag>,
    pub focused_transition: Option<&'a (ItemAddress, TransitionSide)>,
    pub live_recording: Option<&'a LiveRecordingDraw>,
    pub live_video_recording: Option<LiveVideoRecordingDraw>,
    pub view: TimelineViewState,
    pub timeline_x: f64,
    pub timeline_width: f64,
    pub visible_times: (Time, Time),
}

impl<'a> TrackDrawInput<'a> {
    fn item_hidden(&self, key: ItemKey) -> bool {
        is_item_dragged(self.dragged_group, key.kind, key.track_index, key.item_index)
            || self
                .resize_drag
                .is_some_and(|resize| resize.items.iter().any(|item| item.key == key))
    }
}

pub fn draw_tracks(draw: &TimelineDraw<'_>, input: TrackDrawInput<'_>, rows: (usize, usize)) {
    let mut clip_transitions: Vec<(ItemAddress, Time, Time)> = Vec::new();

    // Comment tracks
    draw_track_kind(
        input,
        TrackKind::Comment,
        &input.project.comment_tracks,
        rows,
        |track| TrackAddress::Comment { track_id: track.id },
        |track| &track.items,
        |_, _, _, _| {},
        |_, _, y, item, _, _, selected, _| {
            let (fill, border) = comment_colors(item.color);
            draw_labeled_clip(
                input.painter,
                item.start,
                item.end,
                fill,
                border,
                &item.text,
                input.timeline_x,
                y,
                input.view,
                selected,
            );
        },
        |_, _, _, _| {},
    );

    // Caption tracks
    draw_track_kind(
        input,
        TrackKind::Caption,
        &input.project.caption_tracks,
        rows,
        |track| TrackAddress::Caption { track_id: track.id },
        |track| &track.items,
        |_, _, _, _| {},
        |_, _, y, item, (x, width, pixel_width), _, selected, tiny| {
            if width >= MIN_DETAILED_ITEM_WIDTH {
                draw_labeled_clip(
                    input.painter,
                    item.start,
                    item.end,
                    Color::YELLOW5,
                    Color::YELLOW1,
                    &item.text,
                    input.timeline_x,
                    y,
                    input.view,
                    selected,
                );
            } else {
                tiny.add(x, width, pixel_width, selected);
            }
        },
        |_, _, y, tiny| {
            tiny.draw_fill(input.painter, y, Color::YELLOW5);
            tiny.draw_borders(input.painter, y, Color::YELLOW1);
        },
    );

    // Video tracks
    draw_track_kind(
        input,
        TrackKind::Video,
        &input.project.video_tracks,
        rows,
        |track| TrackAddress::Video {
            sequence_path: Vec::new(),
            track_id: track.id,
        },
        |track| &track.items,
        |track_index, row, _, _| {
            folded::draw_expanded_video_tracks(draw, input, track_index, row, rows);
        },
        |_, track, y, item, (x, width, pixel_width), _, selected, tiny| {
            if width < MIN_DETAILED_ITEM_WIDTH {
                tiny.add(x, width, pixel_width, selected);
                return;
            }
            let address = ItemAddress::Video {
                sequence_path: Vec::new(),
                track_id: track.id,
                item_id: item.id,
            };
            let events =
                shrimply_project_document::source_events::for_item(item, input.project.canvas_size);
            let source_dur = events
                .as_deref()
                .map_or(item.source_duration, |e| e.source_duration());
            let icon = if matches!(item.content, VideoItemContent::FoldedSequence(_))
                && folded_sequence::expanded(input.project, &[item.id])
            {
                Icon("folder-open-symbolic")
            } else {
                video_item_icon(&item.content)
            };
            draw_video_item(
                input.painter,
                video_marker(item, source_dur),
                icon,
                input.timeline_x,
                y,
                input.view,
                selected,
            );
            #[cfg(not(target_arch = "wasm32"))]
            {
                draw_live_playback_lock(input.painter, item, rect(x, y, width, TRACK_HEIGHT));
                if item.is_live() {
                    draw_recording_progress(input.painter, item.id, x, y, width);
                }
            }
            draw_source_events(draw, item, (item.start, item.end), events.as_deref(), y);
            if !matches!(item.content, VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_)) {
                draw_item_transitions(
                    input.painter,
                    &address,
                    item.start,
                    item.end,
                    item.transitions.intro.as_ref().map(|v| v.duration),
                    item.transitions.outro.as_ref().map(|v| v.duration),
                    input.focused_transition,
                    input.transition_drag,
                    input.timeline_x,
                    y,
                    input.view,
                    Color::BLUE1,
                );
            }
            if let Some(transition) = item.transitions.to_next.as_ref() {
                clip_transitions.push((address, item.end, transition.duration));
            }
        },
        |track_index, track, y, tiny| {
            tiny.draw_fill(input.painter, y, Color::BLUE5);
            tiny.draw_borders(input.painter, y, Color::BLUE1);
            flush_clip_transitions(input, &mut clip_transitions, y, Color::BLUE1);
            let target = TrackAddress::Video {
                sequence_path: Vec::new(),
                track_id: track.id,
            };
            draw_cross_track_folded_previews(draw, input, &target, y, |preview, source| {
                if let project::ItemRef::Video(source) = source {
                    draw_video_item(
                        input.painter,
                        preview_video_marker(
                            source,
                            input.project.canvas_size,
                            preview.target_start,
                            preview.target_end,
                            PreviewTimeMode::Move,
                        ),
                        video_item_icon(&source.content),
                        input.timeline_x,
                        y,
                        input.view,
                        true,
                    );
                }
            });
            if let Some(recording) = input.live_video_recording.filter(|r| {
                r.key.kind == TrackKind::Video && r.key.track_index == track_index
            }) {
                draw_video_item(
                    input.painter,
                    NaturalEndMarker::plain(recording.start, recording.end),
                    Icon("video-camera-symbolic"),
                    input.timeline_x,
                    y,
                    input.view,
                    false,
                );
            }
        },
    );

    // Audio tracks
    draw_track_kind(
        input,
        TrackKind::Audio,
        &input.project.audio_tracks,
        rows,
        |track| TrackAddress::Audio {
            sequence_path: Vec::new(),
            track_id: track.id,
        },
        |track| &track.items,
        |track_index, row, _, _| {
            folded::draw_expanded_audio_tracks(draw, input, track_index, row, rows);
        },
        |_, track, y, item, (x, width, pixel_width), _, selected, tiny| {
            let detailed = width >= MIN_DETAILED_ITEM_WIDTH;
            let selected_subpixel = !detailed && tiny.add(x, width, pixel_width, selected);
            if !selected_subpixel {
                let folder_icon = matches!(&item.source, AudioSource::FoldedSequence(_)).then(|| {
                    if folded_sequence::expanded(input.project, &[item.id]) {
                        Icon("folder-open-symbolic")
                    } else {
                        Icon("folder-symbolic")
                    }
                });
                draw_audio_clip(
                    draw,
                    item,
                    (item.start, item.end),
                    item.time_offset,
                    item.start,
                    y,
                    selected,
                    detailed,
                    folder_icon,
                );
            }
            if detailed {
                let address = ItemAddress::Audio {
                    sequence_path: Vec::new(),
                    track_id: track.id,
                    item_id: item.id,
                };
                draw_item_transitions(
                    input.painter,
                    &address,
                    item.start,
                    item.end,
                    item.transitions.intro.as_ref().map(|v| v.duration),
                    item.transitions.outro.as_ref().map(|v| v.duration),
                    input.focused_transition,
                    input.transition_drag,
                    input.timeline_x,
                    y,
                    input.view,
                    Color::GREEN1,
                );
                if let Some(transition) = item.transitions.to_next.as_ref() {
                    clip_transitions.push((address, item.end, transition.duration));
                }
            }
        },
        |track_index, track, y, tiny| {
            tiny.draw_fill(input.painter, y, Color::GREEN5.alpha_multiply(0.55));
            draw_waveform_columns(draw, y, Color::GREEN1);
            tiny.draw_borders(input.painter, y, Color::GREEN1);
            flush_clip_transitions(input, &mut clip_transitions, y, Color::GREEN1);
            let target = TrackAddress::Audio {
                sequence_path: Vec::new(),
                track_id: track.id,
            };
            draw_cross_track_folded_previews(draw, input, &target, y, |preview, source| {
                if let project::ItemRef::Audio(source) = source {
                    draw_audio_preview(
                        draw,
                        source,
                        (preview.target_start, preview.target_end),
                        PreviewTimeMode::Move,
                        y,
                        true,
                        None,
                    );
                }
            });
            if let Some(recording) = input
                .live_recording
                .filter(|r| r.key.kind == TrackKind::Audio && r.key.track_index == track_index)
            {
                draw_live_recording_item(draw, recording, y);
            }
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_track_kind<'a, Track, Item: TimelineItem>(
    input: TrackDrawInput<'a>,
    kind: TrackKind,
    tracks: &'a [Track],
    (first_visible_row, last_visible_row): (usize, usize),
    track_address: impl Fn(&Track) -> TrackAddress,
    track_items: impl Fn(&Track) -> &[Item],
    mut before_cull: impl FnMut(usize, usize, &Track, TrackDrawInput<'a>),
    mut draw_item: impl FnMut(
        usize,
        &Track,
        f64,
        &Item,
        (f64, f64, f64),
        usize,
        bool,
        &mut TinyItems<'a>,
    ),
    mut finish_track: impl FnMut(usize, &Track, f64, &TinyItems<'a>),
) {
    let right = input.timeline_x + input.timeline_width;
    for (track_index, track) in tracks.iter().enumerate() {
        let Some(row) = input.layout.row_for_track(kind, track_index) else {
            continue;
        };
        before_cull(track_index, row, track, input);
        if row < first_visible_row || row >= last_visible_row {
            continue;
        }
        let y = row_screen_y(row, input.view);
        draw_selected_track_fill(
            input.painter,
            input.selected_tracks,
            &track_address(track),
            input.timeline_x,
            y,
            input.timeline_width,
        );
        let mut tiny = TinyItems::new(input.scratch, input.timeline_x, input.timeline_width);
        for (item_index, item) in timeline_search::overlapping_disjoint(
            track_items(track),
            input.visible_times.0,
            input.visible_times.1,
        ) {
            let (start, end) = (item.start(), item.end());
            let (item_x, item_width) = item_rect(start, end, input.timeline_x, input.view);
            if item_x + item_width <= input.timeline_x || item_x >= right {
                continue;
            }
            let key = ItemKey {
                kind,
                track_index,
                item_index,
            };
            if input.item_hidden(key) {
                continue;
            }
            let pixel_width = (end.as_secs_f64() - start.as_secs_f64()) / input.view.seconds_per_pixel;
            let selected = is_item_selected(input.selected_items, kind, track_index, item_index);
            draw_item(
                track_index,
                track,
                y,
                item,
                (item_x, item_width, pixel_width),
                item_index,
                selected,
                &mut tiny,
            );
        }
        finish_track(track_index, track, y, &tiny);
        draw_theme_track_divider(input.painter, input.timeline_x, y, input.timeline_width);
    }
}

fn flush_clip_transitions(
    input: TrackDrawInput<'_>,
    clips: &mut Vec<(ItemAddress, Time, Time)>,
    y: f64,
    color: Color,
) {
    for (address, cut, duration) in clips.drain(..) {
        draw_clip_transition(
            input.painter,
            &address,
            cut,
            duration,
            input.focused_transition,
            input
                .clip_transition_drag
                .filter(|drag| drag.outgoing == address)
                .map(|drag| drag.target_duration),
            input.timeline_x,
            y,
            input.view,
            color,
        );
    }
}

fn draw_cross_track_folded_previews(
    _draw: &TimelineDraw<'_>,
    input: TrackDrawInput<'_>,
    target: &TrackAddress,
    y: f64,
    mut draw_source: impl FnMut(&folded_sequence::FoldedDragItem, project::ItemRef<'_>),
) {
    let Some(drag) = input.folded_drag else {
        return;
    };
    for preview in drag
        .items
        .iter()
        .filter(|item| &item.target_track == target && &item.key.track() != target)
    {
        let Some(source) = input.project.item(&preview.key) else {
            continue;
        };
        draw_source(preview, source);
        draw_item_drag_status_outline(
            input.painter,
            (preview.target_start, preview.target_end),
            input.timeline_x,
            y,
            input.view,
            drag.valid_drop,
            drag.preview_status,
        );
    }
}
