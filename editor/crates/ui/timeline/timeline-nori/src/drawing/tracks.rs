use super::decoration::*;
use super::items::*;
use super::previews::draw_status_box;
use super::*;
use crate::items::TimelineItem;
use crate::project::{AudioSource, ItemAddress, TrackAddress};
use crate::rows::TrackLayout;

#[derive(Clone, Copy)]
pub struct TrackDrawInput<'a> {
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
    pub visible_times: (Time, Time),
}

impl<'a> TrackDrawInput<'a> {
    fn item_hidden(&self, key: ItemKey) -> bool {
        is_item_dragged(
            self.dragged_group,
            key.kind,
            key.track_index,
            key.item_index,
        ) || self
            .resize_drag
            .is_some_and(|resize| resize.items.iter().any(|item| item.key == key))
    }
}

pub(super) fn folder_icon(expanded: bool) -> Icon {
    Icon(if expanded {
        "folder-open-symbolic"
    } else {
        "folder-symbolic"
    })
}

struct VisibleTrack<'a, T> {
    track_index: usize,
    track: &'a T,
    y: f64,
    tiny: TinyItems<'a>,
}

fn for_visible_tracks<'a, Track, Item: TimelineItem>(
    draw: &TimelineDraw<'a>,
    input: TrackDrawInput<'a>,
    kind: TrackKind,
    tracks: &'a [Track],
    (first_row, last_row): (usize, usize),
    track_address: impl Fn(&Track) -> TrackAddress,
    track_items: impl Fn(&Track) -> &[Item],
    mut before_cull: impl FnMut(usize, usize),
    mut on_track: impl FnMut(
        &mut VisibleTrack<'a, Track>,
        &mut dyn FnMut(&mut dyn FnMut(&Item, (f64, f64, f64), bool)),
    ),
) {
    let right = draw.timeline_x + draw.timeline_width;
    let divider_color = crate::theme::current().sidebar_shade;
    for (track_index, track) in tracks.iter().enumerate() {
        let Some(row) = input.layout.row_for_track(kind, track_index) else {
            continue;
        };
        before_cull(track_index, row);
        if row < first_row || row >= last_row {
            continue;
        }
        let y = row_screen_y(row, draw.view);
        draw_selected_track_fill(
            draw.painter,
            input.selected_tracks,
            &track_address(track),
            draw.timeline_x,
            y,
            draw.timeline_width,
        );
        let mut ctx = VisibleTrack {
            track_index,
            track,
            y,
            tiny: TinyItems::new(draw.scratch, draw.timeline_x, draw.timeline_width),
        };
        let items = track_items(track);
        let mut visit_items = |visit: &mut dyn FnMut(&Item, (f64, f64, f64), bool)| {
            for (item_index, item) in timeline_search::overlapping_disjoint(
                items,
                input.visible_times.0,
                input.visible_times.1,
            ) {
                let (start, end) = (item.start(), item.end());
                let (item_x, item_width) = item_rect(start, end, draw.timeline_x, draw.view);
                if item_x + item_width <= draw.timeline_x || item_x >= right {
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
                let pixel_width =
                    (end.as_secs_f64() - start.as_secs_f64()) / draw.view.seconds_per_pixel;
                let selected =
                    is_item_selected(input.selected_items, kind, track_index, item_index);
                visit(item, (item_x, item_width, pixel_width), selected);
            }
        };
        on_track(&mut ctx, &mut visit_items);
        draw_track_divider(
            draw.painter,
            draw.timeline_x,
            y,
            draw.timeline_width,
            divider_color,
        );
    }
}

pub fn draw_tracks<'a>(draw: &TimelineDraw<'a>, input: TrackDrawInput<'a>, rows: (usize, usize)) {
    let mut clip_transitions: Vec<(ItemAddress, Time, Time)> = Vec::new();

    for_visible_tracks(
        draw,
        input,
        TrackKind::Comment,
        &input.project.comment_tracks,
        rows,
        |t| TrackAddress::Comment { track_id: t.id },
        |t| &t.items,
        |_, _| {},
        |ctx, visit| {
            let y = ctx.y;
            visit(&mut |item, _, selected| {
                let (fill, border) = comment_colors(item.color);
                draw_labeled_clip(
                    draw, item.start, item.end, fill, border, &item.text, y, selected,
                );
            });
        },
    );

    for_visible_tracks(
        draw,
        input,
        TrackKind::Caption,
        &input.project.caption_tracks,
        rows,
        |t| TrackAddress::Caption { track_id: t.id },
        |t| &t.items,
        |_, _| {},
        |ctx, visit| {
            let y = ctx.y;
            let tiny = &mut ctx.tiny;
            visit(&mut |item, (x, width, pixel_width), selected| {
                if width >= MIN_DETAILED_ITEM_WIDTH {
                    draw_labeled_clip(
                        draw,
                        item.start,
                        item.end,
                        Color::YELLOW5,
                        Color::YELLOW1,
                        &item.text,
                        y,
                        selected,
                    );
                } else {
                    tiny.add(x, width, pixel_width, selected);
                }
            });
            tiny.draw_fill(draw.painter, y, Color::YELLOW5);
            tiny.draw_borders(draw.painter, y, Color::YELLOW1);
        },
    );

    for_visible_tracks(
        draw,
        input,
        TrackKind::Video,
        &input.project.video_tracks,
        rows,
        |t| TrackAddress::Video {
            sequence_path: Vec::new(),
            track_id: t.id,
        },
        |t| &t.items,
        |track_index, row| folded::draw_expanded_video_tracks(draw, input, track_index, row, rows),
        |ctx, visit| {
            let y = ctx.y;
            let track_id = ctx.track.id;
            let tiny = &mut ctx.tiny;
            visit(&mut |item, (x, width, pixel_width), selected| {
                if width < MIN_DETAILED_ITEM_WIDTH {
                    tiny.add(x, width, pixel_width, selected);
                    return;
                }
                let address = ItemAddress::Video {
                    sequence_path: Vec::new(),
                    track_id,
                    item_id: item.id,
                };
                let icon = if matches!(item.content, VideoItemContent::FoldedSequence(_)) {
                    folder_icon(folded_sequence::expanded(input.project, &[item.id]))
                } else {
                    video_item_icon(&item.content)
                };
                draw_video_clip_full(
                    draw,
                    input.project,
                    item,
                    Some(item),
                    &address,
                    icon,
                    (x, width),
                    y,
                    selected,
                    (
                        item.transitions.intro.as_ref().map(|v| v.duration),
                        item.transitions.outro.as_ref().map(|v| v.duration),
                    ),
                    input.focused_transition,
                    input.transition_drag,
                );
                if let Some(transition) = item.transitions.to_next.as_ref() {
                    clip_transitions.push((address, item.end, transition.duration));
                }
            });
            tiny.draw_fill(draw.painter, y, Color::BLUE5);
            tiny.draw_borders(draw.painter, y, Color::BLUE1);
            flush_clip_transitions(draw, input, &mut clip_transitions, y, Color::BLUE1);
            let target = TrackAddress::Video {
                sequence_path: Vec::new(),
                track_id,
            };
            draw_cross_track_folded_previews(draw, input, &target, y);
            if let Some(recording) = input
                .live_video_recording
                .filter(|r| r.key.kind == TrackKind::Video && r.key.track_index == ctx.track_index)
            {
                draw_video_item(
                    draw,
                    NaturalEndMarker::plain(recording.start, recording.end),
                    Icon("video-camera-symbolic"),
                    y,
                    false,
                );
            }
        },
    );

    for_visible_tracks(
        draw,
        input,
        TrackKind::Audio,
        &input.project.audio_tracks,
        rows,
        |t| TrackAddress::Audio {
            sequence_path: Vec::new(),
            track_id: t.id,
        },
        |t| &t.items,
        |track_index, row| folded::draw_expanded_audio_tracks(draw, input, track_index, row, rows),
        |ctx, visit| {
            let y = ctx.y;
            let track_id = ctx.track.id;
            let tiny = &mut ctx.tiny;
            visit(&mut |item, (x, width, pixel_width), selected| {
                let detailed = width >= MIN_DETAILED_ITEM_WIDTH;
                if detailed || !tiny.add(x, width, pixel_width, selected) {
                    let icon = matches!(&item.source, AudioSource::FoldedSequence(_))
                        .then(|| folder_icon(folded_sequence::expanded(input.project, &[item.id])));
                    draw_audio_clip(
                        draw,
                        item,
                        (item.start, item.end),
                        item.time_offset,
                        item.start,
                        y,
                        selected,
                        detailed,
                        icon,
                    );
                }
                if detailed {
                    let address = ItemAddress::Audio {
                        sequence_path: Vec::new(),
                        track_id,
                        item_id: item.id,
                    };
                    draw_item_transitions(
                        draw,
                        &address,
                        (item.start, item.end),
                        (
                            item.transitions.intro.as_ref().map(|v| v.duration),
                            item.transitions.outro.as_ref().map(|v| v.duration),
                        ),
                        input.focused_transition,
                        input.transition_drag,
                        y,
                        Color::GREEN1,
                    );
                    if let Some(transition) = item.transitions.to_next.as_ref() {
                        clip_transitions.push((address, item.end, transition.duration));
                    }
                }
            });
            tiny.draw_fill(draw.painter, y, Color::GREEN5.alpha_multiply(0.55));
            draw_waveform_columns(draw, y, Color::GREEN1);
            tiny.draw_borders(draw.painter, y, Color::GREEN1);
            flush_clip_transitions(draw, input, &mut clip_transitions, y, Color::GREEN1);
            let target = TrackAddress::Audio {
                sequence_path: Vec::new(),
                track_id,
            };
            draw_cross_track_folded_previews(draw, input, &target, y);
            if let Some(recording) = input
                .live_recording
                .filter(|r| r.key.kind == TrackKind::Audio && r.key.track_index == ctx.track_index)
            {
                draw_live_recording_item(draw, recording, y);
            }
        },
    );
}

fn flush_clip_transitions(
    draw: &TimelineDraw<'_>,
    input: TrackDrawInput<'_>,
    clips: &mut Vec<(ItemAddress, Time, Time)>,
    y: f64,
    color: Color,
) {
    for (address, cut, duration) in clips.drain(..) {
        let drag_duration = input
            .clip_transition_drag
            .filter(|drag| drag.outgoing == address)
            .map(|drag| drag.target_duration);
        draw_clip_transition(
            draw,
            &address,
            cut,
            duration,
            input.focused_transition,
            drag_duration,
            y,
            color,
        );
    }
}

fn draw_cross_track_folded_previews(
    draw: &TimelineDraw<'_>,
    input: TrackDrawInput<'_>,
    target: &TrackAddress,
    y: f64,
) {
    let Some(drag) = input.folded_drag else {
        return;
    };
    for preview in drag
        .items
        .iter()
        .filter(|item| &item.target_track == target && &item.key.track() != target)
    {
        let range = (preview.target_start, preview.target_end);
        match input.project.item(&preview.key) {
            Some(project::ItemRef::Video(source)) => draw_video_item(
                draw,
                preview_video_marker(
                    source,
                    input.project.canvas_size,
                    range.0,
                    range.1,
                    PreviewTimeMode::Move,
                ),
                video_item_icon(&source.content),
                y,
                true,
            ),
            Some(project::ItemRef::Audio(source)) => {
                draw_audio_preview(draw, source, range, PreviewTimeMode::Move, y, true, None);
            }
            _ => continue,
        }
        draw_status_box(draw, range, y, drag.valid_drop, drag.preview_status, false);
    }
}
