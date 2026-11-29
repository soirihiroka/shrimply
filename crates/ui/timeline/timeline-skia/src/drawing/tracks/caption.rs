use super::*;

pub fn draw(input: TrackDrawInput<'_>, first_visible_row: usize, last_visible_row: usize) {
    let TrackDrawInput {
        painter,
        project,
        selected_items,
        selected_tracks,
        dragged_group,
        resize_drag,
        virtual_tracks,
        view,
        timeline_x,
        timeline_width,
        ..
    } = input;
    for (track_index, track) in project.caption_tracks.iter().enumerate() {
        let Some(row) =
            visual_row_for_track(project, TrackKind::Caption, track_index, virtual_tracks)
        else {
            continue;
        };
        if row < first_visible_row || row >= last_visible_row {
            continue;
        }
        let y = row_screen_y(row, view);
        draw_selected_track_fill(
            painter,
            selected_tracks,
            &crate::project::TrackAddress::Caption { track_id: track.id },
            timeline_x,
            y,
            timeline_width,
        );
        let mut tiny_items = TinyItems::new(timeline_x, timeline_width);
        for (index, item) in timeline_search::overlapping_disjoint(
            &track.items,
            input.visible_times.0,
            input.visible_times.1,
        ) {
            let (item_x, item_width) = item_rect(item.start, item.end, timeline_x, view);
            let item_pixel_width =
                (item.end.as_secs_f64() - item.start.as_secs_f64()) / view.seconds_per_pixel;
            if item_x + item_width <= timeline_x || item_x >= timeline_x + timeline_width {
                continue;
            }
            let key = ItemKey {
                kind: TrackKind::Caption,
                track_index,
                item_index: index,
            };
            let dragged = is_item_dragged(dragged_group, key.kind, track_index, index);
            let resizing =
                resize_drag.is_some_and(|resize| resize.items.iter().any(|item| item.key == key));
            let selected = is_item_selected(selected_items, key.kind, track_index, index);
            if !dragged && !resizing {
                if item_width >= MIN_DETAILED_ITEM_WIDTH {
                    draw_caption_item(painter, item, timeline_x, y, view, selected);
                } else {
                    tiny_items.add(item_x, item_width, item_pixel_width, selected);
                }
            }
        }
        tiny_items.draw_fills(painter, y, Color::YELLOW5, Color::YELLOW1);
        tiny_items.draw_borders(painter, y, Color::YELLOW1);
        draw_track_divider(painter, timeline_x, y, timeline_width);
    }
}
