use super::*;
use nori::{scrollbar::Axis, slider};

impl Scene {
    pub(super) fn scrollbar_at(&self, point: Vec2) -> Option<Axis> {
        if !self.pointer_in_viewport(point) {
            return None;
        }
        let (horizontal, vertical) = self.track_viewport().scrollbars(self.view);
        if vertical.is_some_and(|bar| slider::hit_test(bar, point)) {
            Some(Axis::Vertical)
        } else if slider::hit_test(horizontal, point) {
            Some(Axis::Horizontal)
        } else {
            None
        }
    }

    pub(super) fn track_viewport(&self) -> TrackViewport {
        let virtual_tracks = drawing::active_virtual_tracks(
            self.dragged_group.as_ref(),
            self.import_preview.as_ref(),
        );
        self.viewport_for(
            player_state::snapshot(&self.player),
            timeline_track_content_height(&self.project.borrow(), &virtual_tracks),
        )
    }

    pub(super) fn viewport_for(
        &self,
        player: player_state::Snapshot,
        track_content_height: f64,
    ) -> TrackViewport {
        TrackViewport {
            timeline_width: timeline_width(f64::from(self.viewport.width()), self.view),
            height: f64::from(self.viewport.height()),
            track_content_height,
            duration_seconds: self
                .timeline_end
                .max(player.duration)
                .max(player.position)
                .max(Time::from_seconds(1))
                .as_secs_f64(),
        }
    }

    pub fn begin_pan(&mut self, point: Vec2) {
        self.pointer_cancelled();
        if self.pointer_in_viewport(point) {
            self.event(Event::Press {
                point,
                button: PointerButton::Middle,
                double: false,
                modifiers: self.modifiers,
            });
            self.update_input();
        }
    }
    pub fn pan_to(&mut self, point: Vec2) {
        if self.view.drag_mode == DragMode::MiddlePan {
            self.event(Event::Motion {
                point,
                modifiers: self.modifiers,
            });
            self.update_input();
        }
    }
    pub fn end_pan(&mut self, point: Vec2) {
        self.event(Event::Release {
            point,
            button: PointerButton::Middle,
            modifiers: self.modifiers,
        });
        self.update_input();
    }

    pub(super) fn save_zoom(&self) {
        let zoom = Time::from_seconds_f64(self.view.seconds_per_pixel);
        let mut project = self.project.borrow_mut();
        if project.timeline_zoom != Some(zoom) {
            project.timeline_zoom = Some(zoom);
            project::save_view_state(&project);
        }
    }
}
