use super::*;
use nori::{
    scrollbar::{Axis, Scrollbar},
    slider,
};
use nori_ui::Theme;

impl Scene {
    pub(super) fn scrollbars_for(&self, viewport: TrackViewport) -> (Scrollbar, Option<Scrollbar>) {
        viewport.scrollbars(
            self.view,
            self.theme
                .as_ref()
                .map(Theme::scrollbar_layout)
                .unwrap_or_default(),
        )
    }

    /// Local ranges from the current track layout. Horizontal values are
    /// measured in seconds, vertical values in logical pixels.
    pub fn scrollbars(&self) -> impl Iterator<Item = Scrollbar> + use<> {
        let viewport = self.viewport_for(
            player_state::snapshot(&self.player),
            self.track_content_height,
        );
        let (horizontal, vertical) = self.scrollbars_for(viewport);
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
            Axis::Horizontal => (
                &mut self.horizontal_scrollbar,
                &mut self.view.scroll_seconds,
            ),
            Axis::Vertical => (&mut self.vertical_scrollbar, &mut self.view.scroll_y),
        };
        slider.cancel_scroll();
        slider.end_drag();
        *offset = value;
        self.overscroll = None;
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

    pub fn begin_pan(&mut self, point: Vec2) -> bool {
        if !self.can_pan_at(point) {
            return false;
        }
        self.pointer_cancelled();
        self.event(Event::Press {
            point,
            button: PointerButton::Middle,
            double: false,
            modifiers: self.modifiers,
        });
        self.update_input();
        self.pointer_state().capture_requested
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
            #[cfg(not(target_arch = "wasm32"))]
            project::save_view_state(&project);
        }
    }
}
