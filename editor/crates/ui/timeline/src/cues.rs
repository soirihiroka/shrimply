//! The original source pass owns the handles. Repeated events remain snap targets.
use super::*;
use panko_core::events::Cue;
use project::{
    GeneratedEventTiming, playback_speed_const, playback_speed_is_negative, playback_speed_is_zero,
};
use shrimply_project_document::source_events::{self, Events};
use std::sync::Arc;

const LABEL_HEIGHT: f64 = ITEM_LABEL_FONT_SIZE as f64 + 4.0;
const MAX_WIDTH: f64 = 112.0;

pub(crate) struct Drag {
    key: ItemKey,
    item: uuid::Uuid,
    events: Arc<Events>,
    timing: GeneratedEventTiming,
    index: usize,
    offset: f64,
    target: Time,
}

// Enumerate only visible labels, in display order even on reverse clips.
// Clamp to the next cue and the clip edge so the hit area equals the painted tag.
fn labels<'a>(
    view: TimelineViewState,
    timing: &'a GeneratedEventTiming,
    cues: &'a [Cue],
    preview: Option<(usize, Time)>,
    left: f64,
    right: f64,
) -> impl Iterator<Item = (usize, f64, f64)> + 'a {
    let const_speed = playback_speed_const(&timing.playback_speed);
    let reverse = const_speed.is_some_and(playback_speed_is_negative);
    let index = move |i: usize| if reverse { cues.len() - 1 - i } else { i };
    let screen = move |time: Time| math::time_to_x(time.as_secs_f64(), view.timeline_x(), view);
    let cue_pos = move |seconds| timing.timeline_position(Time { seconds });
    let x = move |i: usize| {
        let seconds = preview
            .filter(|(j, _)| *j == i)
            .map_or_else(|| cues[i].at, |(_, target)| target.seconds);
        screen(cue_pos(seconds).unwrap_or(timing.end))
    };
    let start = screen(timing.start);
    let end = screen(timing.end);
    let from = start.max(left - MAX_WIDTH);
    let to = end.min(right);
    let disabled =
        const_speed.is_none_or(playback_speed_is_zero) || end - start < MIN_DETAILED_ITEM_WIDTH;
    let first = if disabled {
        cues.len()
    } else if reverse {
        cues.len() - cues.partition_point(|cue| cue_pos(cue.at).is_some_and(|t| screen(t) >= from))
    } else {
        cues.partition_point(|cue| cue_pos(cue.at).is_some_and(|t| screen(t) < from))
    };
    (first..cues.len())
        .map(move |i| (i, x(index(i))))
        .take_while(move |&(_, at)| at <= to)
        .filter_map(move |(i, at)| {
            let next = if i + 1 < cues.len() {
                x(index(i + 1)).min(end)
            } else {
                end
            };
            let idx = index(i);
            let width = (next - at).min(MAX_WIDTH).min(
                f64::from(ITEM_LABEL_FONT_SIZE) * cues[idx].label.chars().count() as f64
                    + 2. * f64::from(LABEL_INSET),
            );
            (at >= start && width >= MIN_DETAILED_ITEM_WIDTH && at + width >= left)
                .then_some((idx, at, width))
        })
}

pub(crate) fn draw(
    draw: &TimelineDraw<'_>,
    item: uuid::Uuid,
    timing: GeneratedEventTiming,
    cues: &[Cue],
    y: f64,
) {
    if cues.is_empty() {
        return;
    }
    let preview = draw
        .cue
        .filter(|(id, _, _)| *id == item)
        .map(|(_, i, t)| (i, t));
    for (i, x, width) in labels(
        draw.view,
        &timing,
        cues,
        preview,
        draw.timeline_x,
        draw.timeline_x + draw.timeline_width,
    ) {
        let bounds = rect(
            x,
            y + draw.view.track_height - LABEL_HEIGHT,
            width,
            LABEL_HEIGHT,
        );
        let fill = if preview.is_some_and(|(index, _)| index == i) {
            Color::YELLOW1
        } else {
            Color::BLUE1
        };
        draw.painter.rect_filled(bounds, 0., fill);
        drawing::draw_label(draw.painter, bounds, &cues[i].label, Color::BLUE5);
    }
}

pub(crate) fn hit(project: &Project, view: TimelineViewState, x: f64, y: f64) -> Option<Drag> {
    let row = math::track_row_at_y(view, y)?;
    if y < row_screen_y(row, view) + view.track_height - LABEL_HEIGHT {
        return None;
    }
    let key = items::hit_item_at(project, view, x, y)?;
    if key.kind != TrackKind::Video {
        return None;
    }
    let item = &project.video_tracks[key.track_index].items[key.item_index];
    if items::projected_resize_edge(view, item.start, item.end, x).is_some() {
        return None;
    }
    let events = source_events::for_item(item, project.canvas_size)?;
    let timing = GeneratedEventTiming::from(item);
    let (index, at, _) = labels(view, &timing, &events.index.cues, None, x, x).next()?;
    let target = Time {
        seconds: events.index.cues[index].at,
    };
    Some(Drag {
        key,
        item: item.id,
        events,
        timing,
        index,
        offset: x - at,
        target,
    })
}

impl Drag {
    pub(crate) fn preview(&self) -> (uuid::Uuid, usize, Time) {
        (self.item, self.index, self.target)
    }

    pub(crate) fn update(&mut self, view: TimelineViewState, x: f64, step: Time) {
        let cues = &self.events.index.cues;
        let cue = &cues[self.index];
        let position = math::time_at_x(view, x - self.offset)
            .snapped(step)
            .clamp(self.timing.start, self.timing.end);
        let mut time = self.timing.elapsed(position).max(Time {
            seconds: cue.earliest,
        });
        // Moving this cue later consumes only the next cue's idle time.
        if let Some(next) = cues.get(self.index + 1) {
            let slack = Time { seconds: next.at }.saturating_sub(Time {
                seconds: next.earliest,
            });
            time = time.min(Time { seconds: cue.at }.saturating_add(slack));
        }
        self.target = time;
    }

    pub(crate) fn finish(self, project: &Project) -> Option<Project> {
        let cue = &self.events.index.cues[self.index];
        let item = project
            .video_tracks
            .get(self.key.track_index)?
            .items
            .get(self.key.item_index)?;
        if self.target.seconds == cue.at
            || item.id != self.item
            || self.timing.start != item.start
            || self.timing.end != item.end
            || self.timing.animation_time_offset != item.animation_time_offset
            || self.timing.playback_speed != item.playback_speed
        {
            return None;
        }
        // A preview publication can replace the import snapshot mid-drag.
        let current = source_events::for_item(item, project.canvas_size)?;
        if !Arc::ptr_eq(&current, &self.events) && current.index.cues != self.events.index.cues {
            return None;
        }
        let mut edited = project.clone();
        let item = &mut edited.video_tracks[self.key.track_index].items[self.key.item_index];
        let VideoItemContent::Ebi(settings) = &mut item.content else {
            return None;
        };
        settings.parameters.insert(
            cue.key.clone(),
            serde_json::Value::String(self.target.as_label()),
        );
        Some(edited)
    }
}
