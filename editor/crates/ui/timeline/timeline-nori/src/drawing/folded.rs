use super::*;
use crate::items::TimelineItem;
use crate::project::{ItemAddress, ProjectItem, TrackAddress};
use crate::timeline_operation::{SequenceTimeline, TimelineOperationContext};

const UNPLAYED_OVERLAY_ALPHA: f64 = 0.48;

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
    input: super::tracks::TrackDrawInput<'_>,
    track_index: usize,
    parent_row: usize,
    rows: (usize, usize),
) {
    if input.project.expanded_sequence_paths.is_empty() {
        return;
    }
    let project = input.project;
    let tracks = folded_sequence::projected_video_tracks(project, track_index, parent_row);
    draw_expanded_tracks(
        draw,
        input,
        TrackKind::Video,
        tracks,
        rows,
        Color::BLUE1,
        (),
        |item| ProjectItem::Video(Box::new(item)),
        |sequence_path, track_id| TrackAddress::Video {
            sequence_path,
            track_id,
        },
        |sequence_path, track_id, item_id| ItemAddress::Video {
            sequence_path,
            track_id,
            item_id,
        },
        |item| item.transitions.to_next.as_ref().map(|t| t.duration),
        |_, ctx| {
            let events = if matches!(ctx.item.content, VideoItemContent::Ebi(_)) {
                project.video_item(ctx.address).and_then(|source| {
                    shrimply_project_document::source_events::for_item(source, project.canvas_size)
                })
            } else {
                None
            };
            draw_video_item(
                draw.painter,
                super::source_events::marker(ctx.item, events.as_deref()),
                if ctx.sequence_expanded {
                    Icon("folder-open-symbolic")
                } else {
                    video_item_icon(&ctx.item.content)
                },
                draw.timeline_x,
                ctx.y,
                draw.view,
                ctx.selected,
            );
            #[cfg(not(target_arch = "wasm32"))]
            draw_live_playback_lock(
                draw.painter,
                ctx.item,
                rect(ctx.span.0, ctx.y, ctx.span.1, TRACK_HEIGHT),
            );
            super::source_events::draw(draw, ctx.item, events.as_deref(), ctx.y);
            if !matches!(
                ctx.item.content,
                VideoItemContent::Obj(_) | VideoItemContent::Gaussian(_)
            ) {
                let (intro, outro) =
                    transition_durations(project, ctx.address).unwrap_or_default();
                draw_item_transitions(
                    draw.painter,
                    ctx.address,
                    ctx.item.start,
                    ctx.item.end,
                    intro,
                    outro,
                    input.focused_transition,
                    input.transition_drag,
                    draw.timeline_x,
                    ctx.y,
                    draw.view,
                    Color::BLUE1,
                );
            }
            draw_unplayed_item_ranges(
                draw.painter,
                ctx.item.start,
                ctx.item.end,
                ctx.played_range,
                ctx.y,
                draw.timeline_x,
                draw.view,
            );
        },
        |_, _, _, _| {},
    );
}

pub fn draw_expanded_audio_tracks(
    draw: &TimelineDraw<'_>,
    input: super::tracks::TrackDrawInput<'_>,
    track_index: usize,
    parent_row: usize,
    rows: (usize, usize),
) {
    if input.project.expanded_sequence_paths.is_empty() {
        return;
    }
    let project = input.project;
    let tracks = folded_sequence::projected_audio_tracks(project, track_index, parent_row);
    draw_expanded_tracks(
        draw,
        input,
        TrackKind::Audio,
        tracks,
        rows,
        Color::GREEN1,
        (Vec::new(), Vec::new()),
        |item| ProjectItem::Audio(Box::new(item)),
        |sequence_path, track_id| TrackAddress::Audio {
            sequence_path,
            track_id,
        },
        |sequence_path, track_id, item_id| ItemAddress::Audio {
            sequence_path,
            track_id,
            item_id,
        },
        |item| item.transitions.to_next.as_ref().map(|t| t.duration),
        |(transitions, unplayed), ctx| {
            let (item_x, item_width) = ctx.span;
            let detailed = item_width >= MIN_DETAILED_ITEM_WIDTH;
            if ctx.has_sequence_path {
                draw_audio_item_with_waveform(
                    draw,
                    ctx.item,
                    ctx.item.start,
                    ctx.y,
                    WaveformState::Loaded(None),
                    Color::GREEN5.alpha_multiply(0.55),
                    Color::GREEN1,
                    ctx.selected,
                    Color::GREEN1,
                    detailed || ctx.selected,
                );
                draw_item_icon(
                    draw.painter,
                    rect(item_x, ctx.y, item_width, TRACK_HEIGHT),
                    if ctx.sequence_expanded {
                        Icon("folder-open-symbolic")
                    } else {
                        Icon("folder-symbolic")
                    },
                    Color::GREEN1,
                );
            } else {
                draw_audio_item_into(
                    draw,
                    ctx.item,
                    ctx.item.start,
                    ctx.y,
                    ctx.selected,
                    detailed || ctx.selected,
                );
            }
            let (intro, outro) = transition_durations(project, ctx.address).unwrap_or_default();
            transitions.push((ctx.address.clone(), ctx.item.start, ctx.item.end, intro, outro));
            unplayed.push((ctx.item.start, ctx.item.end, ctx.played_range));
        },
        |(transitions, unplayed), y, clip_transitions, draw_clips| {
            draw_waveform_columns(draw, y, Color::GREEN1);
            for (address, start, end, intro, outro) in transitions.drain(..) {
                draw_item_transitions(
                    draw.painter,
                    &address,
                    start,
                    end,
                    intro,
                    outro,
                    input.focused_transition,
                    input.transition_drag,
                    draw.timeline_x,
                    y,
                    draw.view,
                    Color::GREEN1,
                );
            }
            draw_clips(clip_transitions);
            for (start, end, played_range) in unplayed.drain(..) {
                draw_unplayed_item_ranges(
                    draw.painter,
                    start,
                    end,
                    played_range,
                    y,
                    draw.timeline_x,
                    draw.view,
                );
            }
        },
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_expanded_tracks<T: TimelineItem, S>(
    draw: &TimelineDraw<'_>,
    input: super::tracks::TrackDrawInput<'_>,
    kind: TrackKind,
    tracks: Vec<folded_sequence::ProjectedTrack<T>>,
    (first_visible_row, last_visible_row): (usize, usize),
    accent: Color,
    mut state: S,
    wrap_item: impl Fn(T) -> ProjectItem,
    make_track_address: impl Fn(Vec<uuid::Uuid>, uuid::Uuid) -> TrackAddress,
    make_item_address: impl Fn(Vec<uuid::Uuid>, uuid::Uuid, uuid::Uuid) -> ItemAddress,
    to_next_duration: impl Fn(&T) -> Option<Time>,
    mut draw_item: impl FnMut(&mut S, ExpandedItem<'_, T>),
    mut finish_track: impl FnMut(
        &mut S,
        f64,
        &mut Vec<ClipTransitionDraw>,
        &dyn Fn(&mut Vec<ClipTransitionDraw>),
    ),
) {
    let project = input.project;
    let folded_drag = input.folded_drag;
    if let Some(drag) =
        folded_drag.filter(|drag| drag.kind == folded_sequence::FoldedDragKind::Move)
    {
        input.move_preview.capture_projected(drag, kind, |address| {
            let clip = tracks
                .iter()
                .find(|track| {
                    track.sequence_path == address.sequence_path()
                        && track.track_id == address.track_id()
                })?
                .items
                .iter()
                .find(|clip| clip.item.id() == address.item_id())?;
            Some(ProjectedClip {
                item: wrap_item(clip.item.clone()),
                sequence_path: clip.sequence_path.clone(),
                played_range: clip.played_range,
            })
        });
    }
    for track in tracks {
        if track.row < first_visible_row || track.row >= last_visible_row {
            continue;
        }
        let y = row_screen_y(track.row, draw.view);
        let track_address = make_track_address(track.sequence_path.clone(), track.track_id);
        draw_expanded_row_background(draw.painter, y, draw.timeline_x, draw.timeline_width);
        draw_selected_track_fill(
            draw.painter,
            input.selected_tracks,
            &track_address,
            draw.timeline_x,
            y,
            draw.timeline_width,
        );
        let mut clip_transitions = Vec::new();
        for projected in track.items {
            let played_range = projected.played_range;
            let mut item = projected.item;
            let address = make_item_address(track.sequence_path.clone(), track.track_id, item.id());
            let selected = input.selected_nested_items.contains(&address);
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
                    selected,
                    sequence_expanded,
                    played_range,
                    has_sequence_path: projected.sequence_path.is_some(),
                },
            );
            if let Some(duration) = to_next_duration(&item)
                && let Some(context) = SequenceTimeline::for_item(project, &address)
                && let Some(duration) =
                    context.timeline_clip_transition_duration(project, &address, duration)
            {
                let drag_duration = input
                    .clip_transition_drag
                    .filter(|drag| drag.outgoing == address)
                    .map(|drag| {
                        drag.target_duration.and_then(|duration| {
                            context.timeline_clip_transition_duration(project, &address, duration)
                        })
                    });
                clip_transitions.push((address.clone(), end, duration, drag_duration));
            }
            if let Some(drag) = folded_drag.filter(|drag| drag.preview_at(&address).is_some()) {
                draw_item_drag_status_outline(
                    draw.painter,
                    (start, end),
                    draw.timeline_x,
                    y,
                    draw.view,
                    drag.valid_drop,
                    drag.preview_status,
                );
            }
        }
        let draw_clips = |clips: &mut Vec<ClipTransitionDraw>| {
            for (address, cut, duration, drag_duration) in clips.drain(..) {
                draw_clip_transition(
                    draw.painter,
                    &address,
                    cut,
                    duration,
                    input.focused_transition,
                    drag_duration,
                    draw.timeline_x,
                    y,
                    draw.view,
                    accent,
                );
            }
        };
        finish_track(&mut state, y, &mut clip_transitions, &draw_clips);
        draw_clips(&mut clip_transitions);
        draw_track_divider(draw.painter, 0.0, y, draw.timeline_x + draw.timeline_width);
    }
}

pub(super) fn draw_unplayed_item_ranges(
    painter: &TimelinePainter,
    item_start: Time,
    item_end: Time,
    played_range: Option<(Time, Time)>,
    y: f64,
    timeline_x: f64,
    view: TimelineViewState,
) {
    let ranges = match played_range {
        Some((played_start, played_end)) => [
            (item_start, item_end.min(played_start)),
            (item_start.max(played_end), item_end),
        ],
        None => [(item_start, item_end), (Time::ZERO, Time::ZERO)],
    };
    let overlay = Color::BLACK.with_alpha(UNPLAYED_OVERLAY_ALPHA as f32);
    for (start, end) in ranges {
        if end <= start {
            continue;
        }
        let (x, width) = item_rect(start, end, timeline_x, view);
        painter.rect_filled(rect(x, y, width, TRACK_HEIGHT - 1.0), 0, overlay);
    }
}

fn draw_expanded_row_background(
    painter: &TimelinePainter,
    y: f64,
    timeline_x: f64,
    timeline_width: f64,
) {
    let theme = crate::theme::current();
    let border = Stroke::new(1.0, theme.sidebar_border);
    painter.rect_filled(
        rect(0.0, y, timeline_x + timeline_width, TRACK_HEIGHT),
        0,
        theme.sidebar_shade.alpha_multiply(0.22),
    );
    let branch_x = timeline_x - 18.0;
    painter.line_segment(
        [
            vec2(branch_x as f32, y as f32),
            vec2(branch_x as f32, (y + TRACK_HEIGHT * 0.5) as f32),
        ],
        border,
    );
    painter.line_segment(
        [
            vec2(branch_x as f32, (y + TRACK_HEIGHT * 0.5) as f32),
            vec2((timeline_x - 6.0) as f32, (y + TRACK_HEIGHT * 0.5) as f32),
        ],
        border,
    );
}
