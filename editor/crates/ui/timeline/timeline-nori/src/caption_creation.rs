use crate::{
    geometry::timeline_x,
    items::{ItemKey, TrackKind, free_range_on_track, hit_item_at, insert_sorted, track_at_y},
    project::{CaptionItem, CommentItem, Project, Time},
    view::TimelineViewState,
};
use shrimply_timeline_snap::SnapRepo;

/// Create a text item on double-click. The host commits the candidate project.
pub fn insert(
    project: &mut Project,
    point: panko::DVec2,
    view: TimelineViewState,
    snap_repository: &SnapRepo,
    default_duration: Time,
) -> Option<ItemKey> {
    let (x, y) = (point.x, point.y);
    if x < timeline_x(view) || hit_item_at(project, view, x, y).is_some() {
        return None;
    }
    let (kind, track_index, _) = track_at_y(project, y + view.scroll_y)?;
    if !matches!(kind, TrackKind::Caption | TrackKind::Comment) {
        return None;
    }
    let step = project.frame_step();
    let snapped_time =
        crate::snapping::snap_to_frame(snap_repository, crate::math::time_at_x(view, x), step);
    let target_duration = snapped_time
        .saturating_add(default_duration)
        .snapped(step)
        .saturating_sub(snapped_time);
    let (start, end) =
        free_range_on_track(project, kind, track_index, snapped_time, target_duration)?;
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
