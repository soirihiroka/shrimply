use super::*;
use nori::{
    scrollbar::{Axis, Scrollbar},
    slider,
};

impl Scene {
    pub(super) fn scrollbars_for(&self, viewport: TrackViewport) -> (Scrollbar, Option<Scrollbar>) {
        viewport.scrollbars(self.view, self.scrollbar_layout)
    }

    pub fn scrollbars(&self) -> impl Iterator<Item = Scrollbar> + use<> {
        let (horizontal, vertical) = self.scrollbars_for(self.track_viewport());
        std::iter::once(horizontal).chain(vertical)
    }

    pub fn adjust_scrollbar(&mut self, axis: Axis, request: &nori_ui::accesskit::ActionRequest) {
        let Some(value) = self
            .scrollbars()
            .find(|bar| bar.axis == axis)
            .and_then(|bar| nori_ui::scrollbar::destination(bar, request))
        else {
            return;
        };
        let (slider, offset) = match axis {
            Axis::Horizontal => (&mut self.scroll.horizontal, &mut self.view.scroll_seconds),
            Axis::Vertical => (&mut self.scroll.vertical, &mut self.view.scroll_y),
        };
        slider.cancel_scroll();
        slider.end_drag();
        *offset = value;
        self.scroll.overscroll = None;
        self.media_refresh.redraw.set(true);
    }

    pub(super) fn scrollbar_at(&self, point: Vec2) -> Option<Axis> {
        if !self.pointer_in_viewport(point) {
            return None;
        }
        let (horizontal, vertical) = self.scrollbars_for(self.track_viewport());
        if vertical.is_some_and(|bar| slider::hit_test(bar, point)) {
            Some(Axis::Vertical)
        } else if slider::hit_test(horizontal, point) {
            Some(Axis::Horizontal)
        } else {
            None
        }
    }

    pub(super) fn virtual_tracks(&self) -> &[(TrackKind, usize)] {
        if let Some(group) = &self.drags.dragged_group {
            &group.new_tracks
        } else if let Some(import) = &self.import_preview {
            &import.preview.virtual_tracks
        } else {
            &[]
        }
    }

    pub(super) fn track_viewport(&self) -> TrackViewport {
        let player = player_state::snapshot(&self.player);
        // A drag can change the provisional rows between two painted frames.
        let rows = if let Some(layout) = &self.track_layout
            && self.revision == player.revision
        {
            layout.entries.len() - layout.virtual_tracks.len()
        } else {
            let project = self.project.borrow();
            if project.expanded_sequence_paths.is_empty() {
                rows::root_count(&project)
            } else {
                rows::TrackLayout::build(&project, &[]).entries.len()
            }
        };
        self.viewport_for(player, rows + self.virtual_tracks().len())
    }

    pub(super) fn viewport_for(
        &self,
        player: player_state::Snapshot,
        rows: usize,
    ) -> TrackViewport {
        TrackViewport {
            timeline_width: timeline_width(f64::from(self.viewport.width()), self.view),
            height: f64::from(self.viewport.height()),
            track_content_height: (rows + 1) as f64 * TRACK_HEIGHT,
            duration_seconds: self
                .timeline_end
                .max(player.duration)
                .max(player.position)
                .max(Time::from_seconds(1))
                .as_secs_f64(),
        }
    }

    pub(super) fn save_zoom(&self) {
        let zoom = Time::from_seconds_f64(self.view.seconds_per_pixel);
        let mut project = self.project.borrow_mut();
        if project.timeline_zoom != Some(zoom) {
            project.timeline_zoom = Some(zoom);
            #[cfg(not(target_arch = "wasm32"))]
            project::save_view_state(&project);
        }
    }
}
