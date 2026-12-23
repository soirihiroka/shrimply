mod track_add_actions;
pub use track_add_actions::{
    TrackAddAction, TrackAddMenuEntry, TrackAddSettings, insert_track_add, prepare_track_add,
    track_add_menu, track_span,
};
pub mod edit;
pub mod project_menu;
pub mod selection_state;

use shrimply_project_document::project::Project;
use shrimply_project_document::timeline_search::TimeSlice;

pub use shrimply_project_document::{ItemKey, TrackGap, TrackKey, TrackKind};

pub fn next_group_id(project: &Project) -> u64 {
    macro_rules! max_group {
        ($tracks:expr) => {
            $tracks
                .iter()
                .flat_map(|t| t.items.iter().filter_map(|i| i.group_id))
                .max()
        };
    }
    [
        max_group!(project.video_tracks),
        max_group!(project.audio_tracks),
        max_group!(project.comment_tracks),
        max_group!(project.caption_tracks),
        project
            .folded_sequences
            .iter()
            .flat_map(|s| {
                [
                    max_group!(s.comment_tracks),
                    max_group!(s.video_tracks),
                    max_group!(s.audio_tracks),
                ]
            })
            .flatten()
            .max(),
    ]
    .into_iter()
    .flatten()
    .max()
    .unwrap_or_default()
    .saturating_add(1)
}

pub fn insert_sorted<T: TimeSlice>(items: &mut Vec<T>, item: T) -> usize {
    let start = item.start();
    let end = item.end();
    assert!(
        start < end,
        "cannot insert a timeline item with a non-positive duration"
    );
    let index =
        items.partition_point(|existing| (existing.start(), existing.end()) <= (start, end));
    assert!(
        index == 0 || items[index - 1].end() <= start,
        "cannot insert overlapping timeline items"
    );
    assert!(
        index == items.len() || end <= items[index].start(),
        "cannot insert overlapping timeline items"
    );
    items.insert(index, item);
    index
}
