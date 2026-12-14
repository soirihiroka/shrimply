use super::decoration::*;
use super::items::*;
use super::previews::{draw_preview_item, draw_status_box};
use super::*;
use crate::items::TimelineTrack;
use crate::project::{
    AudioSource, AudioTrack, CaptionTrack, CommentTrack, ItemAddress, TrackAddress, VisualTrack,
};
use shrimply_project_document::timeline_search::TimeSlice;

#[derive(Clone, Copy)]
pub struct TrackDrawInput<'a> {
    pub selected_items: &'a [ItemKey],
    pub selected_nested_items: &'a [ItemAddress],
    pub move_preview: &'a MovePreview,
    pub folded_drag: Option<&'a folded_sequence::FoldedDrag>,
    pub selected_tracks: &'a [TrackAddress],
    pub dragged_group: Option<&'a DraggedGroup>,
    pub resize_drag: Option<&'a ResizeDrag>,
    pub transition: &'a crate::transitions::Gesture,
    pub focused_transition: Option<&'a (ItemAddress, TransitionSide)>,
    pub live_recording: Option<&'a LiveRecordingDraw>,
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

    pub(super) fn push_clip_transition(
        &self,
        clips: &mut Vec<ClipTransitionDraw>,
        address: ItemAddress,
        cut: Time,
        duration: Time,
    ) {
        let drag_duration = self
            .transition
            .clip
            .as_ref()
            .filter(|drag| drag.outgoing == address)
            .map(|drag| drag.target_duration);
        clips.push((address, cut, duration, drag_duration));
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
    address: TrackAddress,
    y: f64,
    tiny: TinyItems<'a>,
}

type ItemVisitor<'a, T> = dyn FnMut(&T, (f64, f64, f64), bool) + 'a;

fn for_visible_tracks<'a, T: TimelineTrack>(
    draw: &TimelineDraw<'_>,
    input: TrackDrawInput<'a>,
    (first_row, last_row): (usize, usize),
    mut before_cull: impl FnMut(usize, usize),
    mut on_track: impl FnMut(&mut VisibleTrack<'_, T>, &mut dyn FnMut(&mut ItemVisitor<'_, T::Item>)),
) {
    let right = draw.timeline_x + draw.timeline_width;
    for (track_index, track) in T::tracks(draw.project).iter().enumerate() {
        let Some(row) = draw.layout.row_for_track(T::KIND, track_index) else {
            continue;
        };
        before_cull(track_index, row);
        if row < first_row || row >= last_row {
            continue;
        }
        let y = row_screen_y(row, draw.view);
        let address = T::root_track_address(track.id());
        draw_selected_track_fill(draw, input.selected_tracks, &address, y);
        let mut ctx = VisibleTrack {
            track_index,
            track,
            address,
            y,
            tiny: TinyItems::new(draw.scratch, draw.timeline_x, draw.timeline_width),
        };
        let items = track.items();
        let mut visit_items = |visit: &mut ItemVisitor<'_, T::Item>| {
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
                    kind: T::KIND,
                    track_index,
                    item_index,
                };
                if input.item_hidden(key) {
                    continue;
                }
                let pixel_width =
                    (end.as_secs_f64() - start.as_secs_f64()) / draw.view.seconds_per_pixel;
                let selected =
                    is_item_selected(input.selected_items, T::KIND, track_index, item_index);
                visit(item, (item_x, item_width, pixel_width), selected);
            }
        };
        on_track(&mut ctx, &mut visit_items);
        draw_track_divider(
            draw.painter,
            draw.timeline_x,
            y,
            draw.timeline_width,
            draw.theme.sidebar_shade,
        );
    }
}

pub fn draw_tracks<'a>(draw: &TimelineDraw<'_>, input: TrackDrawInput<'a>, rows: (usize, usize)) {
    let mut clip_transitions: Vec<ClipTransitionDraw> = Vec::new();
    let item_transition = input.transition.item.as_ref();
    let border = draw.theme.sidebar_border;

    for_visible_tracks::<CommentTrack>(
        draw,
        input,
        rows,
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

    for_visible_tracks::<CaptionTrack>(
        draw,
        input,
        rows,
        |_, _| {},
        |ctx, visit| {
            let (y, tiny) = (ctx.y, &mut ctx.tiny);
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
            tiny.draw_borders(draw.painter, y, border, Color::YELLOW1);
        },
    );

    for_visible_tracks::<VisualTrack>(
        draw,
        input,
        rows,
        |track_index, row| folded::draw_expanded_video_tracks(draw, input, track_index, row, rows),
        |ctx, visit| {
            let (y, track_id, tiny) = (ctx.y, ctx.track.id, &mut ctx.tiny);
            visit(&mut |item, (x, width, pixel_width), selected| {
                if width < MIN_DETAILED_ITEM_WIDTH {
                    tiny.add(x, width, pixel_width, selected);
                    return;
                }
                let address = VisualTrack::root_item_address(track_id, item.id);
                let icon = if matches!(item.content, VideoItemContent::FoldedSequence(_)) {
                    folder_icon(folded_sequence::expanded(draw.project, &[item.id]))
                } else {
                    video_item_icon(&item.content)
                };
                draw_video_clip_full(
                    draw,
                    item,
                    Some(item),
                    &address,
                    icon,
                    y,
                    selected,
                    (
                        item.transitions.intro.as_ref().map(|v| v.duration),
                        item.transitions.outro.as_ref().map(|v| v.duration),
                    ),
                    input.focused_transition,
                    item_transition,
                );
                if let Some(transition) = item.transitions.to_next.as_ref() {
                    input.push_clip_transition(
                        &mut clip_transitions,
                        address,
                        item.end,
                        transition.duration,
                    );
                }
            });
            tiny.draw_fill(draw.painter, y, Color::BLUE5);
            tiny.draw_borders(draw.painter, y, border, Color::BLUE1);
            flush_clip_transitions(
                draw,
                &mut clip_transitions,
                input.focused_transition,
                y,
                Color::BLUE1,
            );
            draw_cross_track_folded_previews(draw, input, &ctx.address, y);
        },
    );

    for_visible_tracks::<AudioTrack>(
        draw,
        input,
        rows,
        |track_index, row| folded::draw_expanded_audio_tracks(draw, input, track_index, row, rows),
        |ctx, visit| {
            let (y, track_id, tiny) = (ctx.y, ctx.track.id, &mut ctx.tiny);
            visit(&mut |item, (x, width, pixel_width), selected| {
                let detailed = width >= MIN_DETAILED_ITEM_WIDTH;
                if detailed || !tiny.add(x, width, pixel_width, selected) {
                    let icon = matches!(&item.source, AudioSource::FoldedSequence(_))
                        .then(|| folder_icon(folded_sequence::expanded(draw.project, &[item.id])));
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
                    let address = AudioTrack::root_item_address(track_id, item.id);
                    draw_item_transitions(
                        draw,
                        &address,
                        (item.start, item.end),
                        (
                            item.transitions.intro.as_ref().map(|v| v.duration),
                            item.transitions.outro.as_ref().map(|v| v.duration),
                        ),
                        input.focused_transition,
                        item_transition,
                        y,
                        Color::GREEN1,
                    );
                    if let Some(transition) = item.transitions.to_next.as_ref() {
                        input.push_clip_transition(
                            &mut clip_transitions,
                            address,
                            item.end,
                            transition.duration,
                        );
                    }
                }
            });
            tiny.draw_fill(draw.painter, y, Color::GREEN5.alpha_multiply(0.55));
            draw_waveform_columns(draw, y, Color::GREEN1);
            tiny.draw_borders(draw.painter, y, border, Color::GREEN1);
            flush_clip_transitions(
                draw,
                &mut clip_transitions,
                input.focused_transition,
                y,
                Color::GREEN1,
            );
            draw_cross_track_folded_previews(draw, input, &ctx.address, y);
            if let Some(recording) = input
                .live_recording
                .filter(|r| r.key.kind == TrackKind::Audio && r.key.track_index == ctx.track_index)
            {
                draw_live_recording_item(draw, recording, y);
            }
        },
    );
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
        draw_preview_item(
            draw,
            &preview.key,
            range,
            PreviewTimeMode::Move,
            y,
            true,
            false,
            None,
        );
        draw_status_box(draw, range, y, drag.valid_drop, drag.preview_status, false);
    }
}
