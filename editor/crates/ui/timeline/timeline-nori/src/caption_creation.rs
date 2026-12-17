use crate::{
    items::{ItemKey, TrackKind, free_range_on_track, hit_item_at, insert_sorted, track_at_y},
    project::{CaptionItem, CommentItem, CommentTrack, Project, Time},
    view::TimelineViewState,
};
use shrimply_timeline_snap::SnapRepo;

fn insert_on_track(
    project: &mut Project,
    kind: TrackKind,
    track_index: usize,
    start: Time,
    default_duration: Time,
) -> Option<ItemKey> {
    let step = project.frame_step();
    let target_duration = start
        .saturating_add(default_duration)
        .snapped(step)
        .saturating_sub(start)
        .max(step);
    let (start, end) = free_range_on_track(project, kind, track_index, start, target_duration)?;
    let item_index = match kind {
        TrackKind::Comment => insert_sorted(
            &mut project.comment_tracks.get_mut(track_index)?.items,
            CommentItem::new(start, end, String::new()),
        ),
        TrackKind::Caption => insert_sorted(
            &mut project.caption_tracks.get_mut(track_index)?.items,
            CaptionItem::new(start, end, String::new()),
        ),
        _ => unreachable!(),
    };
    Some(ItemKey {
        kind,
        track_index,
        item_index,
    })
}

/// Create a text item on double-click. The host commits the candidate project.
pub fn insert(
    project: &mut Project,
    point: panko::DVec2,
    view: TimelineViewState,
    snap_repository: &SnapRepo,
    default_duration: Time,
) -> Option<ItemKey> {
    let (x, y) = (point.x, point.y);
    if x < view.timeline_x() || hit_item_at(project, view, x, y).is_some() {
        return None;
    }
    let (kind, track_index, _) = track_at_y(project, y + view.scroll_y)?;
    if !matches!(kind, TrackKind::Caption | TrackKind::Comment) {
        return None;
    }
    let step = project.frame_step();
    let snapped_time =
        crate::snapping::snap_to_frame(snap_repository, crate::math::time_at_x(view, x), step);
    insert_on_track(project, kind, track_index, snapped_time, default_duration)
}

/// Insert a comment at the playhead, adding a comment track when none is free.
pub fn insert_comment_at(project: &mut Project, position: Time, default_duration: Time) -> ItemKey {
    let start = position.snapped(project.frame_step());
    for track_index in 0..project.comment_tracks.len() {
        if let Some(key) = insert_on_track(
            project,
            TrackKind::Comment,
            track_index,
            start,
            default_duration,
        ) {
            return key;
        }
    }
    let track_index = project.comment_tracks.len();
    project.comment_tracks.push(CommentTrack::default());
    insert_on_track(
        project,
        TrackKind::Comment,
        track_index,
        start,
        default_duration,
    )
    .expect("new comment track accepts a snapped comment")
}
