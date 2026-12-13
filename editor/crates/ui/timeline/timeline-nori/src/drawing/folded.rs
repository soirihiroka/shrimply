use super::decoration::*;
use super::items::*;
use super::previews::{ProjectedClip, draw_status_box};
use super::tracks::{TrackDrawInput, folder_icon};
use super::*;
use crate::folded_sequence::{FoldedTiming, visit_expanded_projected};
use crate::items::TimelineItem;
use crate::project::{AudioTrack, ItemAddress, VisualTrack};
use crate::timeline_operation::SequenceTimeline;

const UNPLAYED_OVERLAY_ALPHA: f32 = 0.48;

type ClipTransitionDraw = (ItemAddress, Time, Time, Option<Option<Time>>);

struct ExpandedItem<'a, T> {
    y: f64,
    span: (f64, f64),
    item: &'a T,
    address: &'a ItemAddress,
    selected: bool,
    sequence_expanded: bool,
    played_range: Option<(Time, Time)>,
    has_sequence_path: bool,
}

pub fn draw_expanded_video_tracks(
    draw: &TimelineDraw<'_>,
    input: TrackDrawInput<'_>,
    track_index: usize,
    parent_row: usize,
    rows: (usize, usize),
) {
    let project = input.project;
    draw_expanded_tracks::<VisualTrack, _>(
        draw,
        input,
        track_index,
        parent_row,
        rows,
        Color::BLUE1,
        (),
        |_, ctx| {
            let source_for_events = matches!(ctx.item.content, VideoItemContent::Ebi(_))
                .then(|| project.video_item(ctx.address))
                .flatten();
            let icon = if ctx.sequence_expanded {
                folder_icon(true)
            } else {
                video_item_icon(&ctx.item.content)
            };
            draw_video_clip_full(
                draw,
                project,
                ctx.item,
                source_for_events,
                ctx.address,
                icon,
                ctx.span,
                ctx.y,
                ctx.selected,
                transition_durations(project, ctx.address).unwrap_or_default(),
                input.focused_transition,
                input.transition_drag,
            );
            draw_unplayed_item_ranges(draw, ctx.item.start, ctx.item.end, ctx.played_range, ctx.y);
        },
        |_, _, _, _| {},
    );
}

pub fn draw_expanded_audio_tracks(
    draw: &TimelineDraw<'_>,
    input: TrackDrawInput<'_>,
    track_index: usize,
    parent_row: usize,
    rows: (usize, usize),
) {
    let project = input.project;
    draw_expanded_tracks::<AudioTrack, _>(
        draw,
        input,
        track_index,
        parent_row,
        rows,
        Color::GREEN1,
        (Vec::new(), Vec::new()),
        |(transitions, unplayed), ctx| {
            let detailed = ctx.span.1 >= MIN_DETAILED_ITEM_WIDTH || ctx.selected;
            let icon = ctx
                .has_sequence_path
                .then(|| folder_icon(ctx.sequence_expanded));
            draw_audio_clip(
                draw,
                ctx.item,
                (ctx.item.start, ctx.item.end),
                ctx.item.time_offset,
                ctx.item.start,
                ctx.y,
                ctx.selected,
                detailed,
                icon,
            );
            let durations = transition_durations(project, ctx.address).unwrap_or_default();
            transitions.push((
                ctx.address.clone(),
                (ctx.item.start, ctx.item.end),
                durations,
            ));
            unplayed.push((ctx.item.start, ctx.item.end, ctx.played_range));
        },
        |(transitions, unplayed), y, clip_transitions, draw_clips| {
            draw_waveform_columns(draw, y, Color::GREEN1);
            for (address, range, durations) in transitions.drain(..) {
                draw_item_transitions(
                    draw,
                    &address,
                    range,
                    durations,
                    input.focused_transition,
                    input.transition_drag,
                    y,
                    Color::GREEN1,
                );
            }
            draw_clips(clip_transitions);
            for (start, end, played_range) in unplayed.drain(..) {
                draw_unplayed_item_ranges(draw, start, end, played_range, y);
            }
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_expanded_tracks<T: FoldedTiming, S>(
    draw: &TimelineDraw<'_>,
    input: TrackDrawInput<'_>,
    track_index: usize,
    parent_row: usize,
    (first_visible_row, last_visible_row): (usize, usize),
    accent: Color,
    mut state: S,
    mut draw_item: impl FnMut(&mut S, ExpandedItem<'_, T::Item>),
    mut finish_track: impl FnMut(
        &mut S,
        f64,
        &mut Vec<ClipTransitionDraw>,
        &dyn Fn(&mut Vec<ClipTransitionDraw>),
    ),
) {
    let project = input.project;
    if project.expanded_sequence_paths.is_empty() {
        return;
    }
    let folded_drag = input.folded_drag;
    let capturing_drag = folded_drag.filter(|d| d.kind == folded_sequence::FoldedDragKind::Move);
    let mut clip_transitions = Vec::new();
    let theme = crate::theme::current();
    let row_bg = theme.sidebar_shade.alpha_multiply(0.22);

    visit_expanded_projected::<T>(
        project,
        track_index,
        parent_row,
        |row| capturing_drag.is_some() || (row >= first_visible_row && row < last_visible_row),
        |track| {
            if let Some(drag) = capturing_drag {
                input
                    .move_preview
                    .capture_projected(drag, T::KIND, |address| {
                        if track.sequence_path != address.sequence_path()
                            || track.track_id != address.track_id()
                        {
                            return None;
                        }
                        let clip = track
                            .items
                            .iter()
                            .find(|c| c.item.id() == address.item_id())?;
                        Some(ProjectedClip {
                            item: T::wrap_item(clip.item.clone()),
                            sequence_path: clip.sequence_path.clone(),
                            played_range: clip.played_range,
                        })
                    });
            }
            if track.row < first_visible_row || track.row >= last_visible_row {
                return;
            }
            let y = row_screen_y(track.row, draw.view);
            let track_address = T::make_track_address(track.sequence_path.clone(), track.track_id);
            draw.painter.rect_filled(
                rect(draw.timeline_x, y, draw.timeline_width, TRACK_HEIGHT),
                0,
                row_bg,
            );
            draw_selected_track_fill(
                draw.painter,
                input.selected_tracks,
                &track_address,
                draw.timeline_x,
                y,
                draw.timeline_width,
            );
            for projected in track.items {
                let played_range = projected.played_range;
                let mut item = projected.item;
                let address =
                    T::make_item_address(track.sequence_path.clone(), track.track_id, item.id());
                if folded_drag.is_some_and(|drag| {
                    drag.kind == folded_sequence::FoldedDragKind::Move
                        && drag.preview(&address).is_some()
                }) {
                    continue;
                }
                if let Some(preview) = folded_drag.and_then(|drag| drag.preview_at(&address)) {
                    item.set_times(preview.target_start, preview.target_end);
                }
                let (start, end) = (item.start(), item.end());
                let (item_x, item_width) = item_rect(start, end, draw.timeline_x, draw.view);
                if item_x + item_width <= draw.timeline_x
                    || item_x >= draw.timeline_x + draw.timeline_width
                {
                    continue;
                }
                let sequence_expanded = projected
                    .sequence_path
                    .as_ref()
                    .is_some_and(|path| folded_sequence::expanded(project, path));
                draw_item(
                    &mut state,
                    ExpandedItem {
                        y,
                        span: (item_x, item_width),
                        item: &item,
                        address: &address,
                        selected: input.selected_nested_items.contains(&address),
                        sequence_expanded,
                        played_range,
                        has_sequence_path: projected.sequence_path.is_some(),
                    },
                );
                if let Some(duration) = T::to_next_duration(&item)
                    && let Some(context) = SequenceTimeline::for_item(project, &address)
                    && let Some(duration) =
                        context.timeline_clip_transition_duration(project, &address, duration)
                {
                    let drag_duration = input
                        .clip_transition_drag
                        .filter(|drag| drag.outgoing == address)
                        .map(|drag| {
                            drag.target_duration.and_then(|d| {
                                context.timeline_clip_transition_duration(project, &address, d)
                            })
                        });
                    clip_transitions.push((address.clone(), end, duration, drag_duration));
                }
                if let Some(drag) = folded_drag.filter(|drag| drag.preview_at(&address).is_some()) {
                    draw_status_box(
                        draw,
                        (start, end),
                        y,
                        drag.valid_drop,
                        drag.preview_status,
                        false,
                    );
                }
            }
            let draw_clips = |clips: &mut Vec<ClipTransitionDraw>| {
                for (address, cut, duration, drag_duration) in clips.drain(..) {
                    draw_clip_transition(
                        draw,
                        &address,
                        cut,
                        duration,
                        input.focused_transition,
                        drag_duration,
                        y,
                        accent,
                    );
                }
            };
            finish_track(&mut state, y, &mut clip_transitions, &draw_clips);
            draw_clips(&mut clip_transitions);
            draw_track_divider(
                draw.painter,
                draw.timeline_x,
                y,
                draw.timeline_width,
                theme.sidebar_shade,
            );
        },
    );
}

pub(super) fn draw_unplayed_item_ranges(
    draw: &TimelineDraw<'_>,
    item_start: Time,
    item_end: Time,
    played_range: Option<(Time, Time)>,
    y: f64,
) {
    let ranges = match played_range {
        Some((played_start, played_end)) => [
            (item_start, item_end.min(played_start)),
            (item_start.max(played_end), item_end),
        ],
        None => [(item_start, item_end), (Time::ZERO, Time::ZERO)],
    };
    let overlay = Color::BLACK.with_alpha(UNPLAYED_OVERLAY_ALPHA);
    for (start, end) in ranges {
        if end > start {
            let (x, width) = item_rect(start, end, draw.timeline_x, draw.view);
            draw.painter
                .rect_filled(rect(x, y, width, TRACK_HEIGHT - 1.0), 0, overlay);
        }
    }
}
