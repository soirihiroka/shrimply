use shrimply_project_document::project::{Project, Time};
use shrimply_timeline_edit::{ItemKey, TrackKey, TrackKind, selection_state};

#[derive(Clone)]
pub struct SelectedAudioProject {
    pub project: Project,
    pub start: Time,
    pub end: Time,
    pub chunks: Vec<(Time, Time)>,
    pub audio_cut_points: Vec<Time>,
    pub video_cut_points: Vec<Time>,
}

impl SelectedAudioProject {
    pub fn at_zero(mut self) -> Project {
        for track in &mut self.project.audio_tracks {
            for item in &mut track.items {
                item.start = item.start.saturating_sub(self.start);
                item.end = item.end.saturating_sub(self.start);
            }
        }
        self.project
    }
}

impl crate::scene::Scene {
    pub fn selected_audio_project(&self) -> Option<SelectedAudioProject> {
        selected_audio_project(
            &self.project.borrow(),
            &selection_state::selected_items(&self.selection),
            &selection_state::selected_tracks(&self.selection),
        )
    }
}

/// Returns whether `(track_index, item_index)` is covered by the current audio selection
/// (selected audio tracks take precedence over selected audio items).
pub(crate) fn is_audio_item_selected(
    selected_items: &[ItemKey],
    selected_tracks: &[TrackKey],
    track_index: usize,
    item_index: usize,
) -> bool {
    let any_audio_track = selected_tracks.iter().any(|k| k.kind == TrackKind::Audio);
    if any_audio_track {
        selected_tracks
            .iter()
            .any(|k| k.kind == TrackKind::Audio && k.track_index == track_index)
    } else {
        selected_items.contains(&ItemKey {
            kind: TrackKind::Audio,
            track_index,
            item_index,
        })
    }
}

pub fn selected_audio_project(
    project: &Project,
    selected_items: &[ItemKey],
    selected_tracks: &[TrackKey],
) -> Option<SelectedAudioProject> {
    let mut start = None::<Time>;
    let mut end = None::<Time>;
    let mut intervals = Vec::new();
    let mut audio_tracks = Vec::with_capacity(project.audio_tracks.len());
    let video_cut_points = cut_points(
        project
            .video_tracks
            .iter()
            .flat_map(|t| t.items.iter().map(|i| (i.start, i.end)))
            .collect(),
    );

    for (track_index, track) in project.audio_tracks.iter().enumerate() {
        let mut track = track.clone();
        track.items = track
            .items
            .into_iter()
            .enumerate()
            .filter_map(|(item_index, item)| {
                is_audio_item_selected(selected_items, selected_tracks, track_index, item_index)
                    .then(|| {
                        start = Some(start.map_or(item.start, |v| v.min(item.start)));
                        end = Some(end.map_or(item.end, |v| v.max(item.end)));
                        intervals.push((item.start, item.end));
                        item
                    })
            })
            .collect();
        audio_tracks.push(track);
    }

    let mut selection = SelectedAudioProject {
        project: Project {
            format_version: project.format_version,
            name: project.name.clone(),
            tags: project.tags.clone(),
            fps: project.fps,
            canvas_size: project.canvas_size,
            audio_tracks,
            folded_sequences: project.folded_sequences.clone(),
            ..Default::default()
        },
        start: start?,
        end: end?,
        chunks: crate::math::merge_intervals(intervals.clone(), Time::ZERO, false),
        audio_cut_points: cut_points(intervals),
        video_cut_points,
    };
    selection.project.prune_folded_sequences();
    Some(selection)
}

fn cut_points(intervals: Vec<(Time, Time)>) -> Vec<Time> {
    let mut cuts: Vec<_> = intervals.into_iter().flat_map(|(s, e)| [s, e]).collect();
    cuts.sort();
    cuts.dedup();
    cuts
}
