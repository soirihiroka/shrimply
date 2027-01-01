use super::*;
use nori::{
    input::scroll::{ScrollEvent, ScrollInput},
    scrollbar::{Axis, Scrollbar},
    slider,
};

impl ScrollState {
    pub(super) fn elastic(&self) -> bool {
        self.behavior.is_elastic()
    }

    pub(super) fn uses_edge_overshoot(&self) -> bool {
        self.behavior.overscroll_mode() == nori_theme::OverscrollMode::Edge
    }

    pub(super) fn cancel_edges(&mut self) {
        self.overscroll = None;
        self.displacement = Vec2::ZERO;
        self.stretch = Vec2::ZERO;
        for list in &mut self.axes {
            list.reset();
        }
    }

    pub(super) fn advance(&mut self, behavior: nori_theme::ScrollBehavior) -> bool {
        if self.behavior.overscroll_mode() != behavior.overscroll_mode() {
            self.cancel_edges();
        }
        self.behavior = behavior;
        let mut running = false;
        for (i, list) in self.axes.iter_mut().enumerate() {
            running |= list.advance_overscroll();
            self.displacement[i] = if behavior.displace_content {
                list.overscroll()
            } else {
                0.
            };
            self.stretch[i] = list.stretch();
        }
        running
    }

    pub(super) fn pan(
        &mut self,
        view: &mut TimelineViewState,
        viewport: TrackViewport,
        delta: Vec2,
        input: ScrollInput,
    ) {
        let spp = view.seconds_per_pixel;
        let width = viewport.timeline_width;
        let height = visible_track_height(viewport.height);
        let max_x =
            crate::math::max_horizontal_scroll_seconds(viewport.duration_seconds, width, spp);
        let max_y = max_scroll_y(viewport.track_content_height, viewport.height);
        let [x, y] = &mut self.axes;
        for (list, offset, maximum, extent, scale, amount) in [
            (x, &mut view.scroll_seconds, max_x, width, spp, delta.x),
            (y, &mut view.scroll_y, max_y, height, 1., delta.y),
        ] {
            if !amount.is_finite() || amount == 0. || extent <= 0. {
                continue;
            }
            // Use a local pixel range. At frame zoom, the far end of a long
            // sequence may be millions of pixels away and lose subpixel input.
            let reach = extent + f64::from(amount.abs());
            let before = (*offset / scale).min(reach);
            let after = ((maximum - *offset) / scale).min(reach);
            list.bounce_when_short = true;
            list.set_extent((before + extent + after) as f32, extent as f32);
            list.offset = (before as f32).min(list.limit());
            // Use the exact timeline delta for free movement. Only a reversal
            // out of a pull or absorbed momentum can consume any of it.
            let consumed =
                list.overscroll() != 0. || (input == ScrollInput::Momentum && !list.can_fling());
            let start = list.offset;
            list.scroll_view(amount, self.behavior, input, false);
            let movement = if consumed {
                list.offset - start
            } else {
                amount
            };
            *offset = (*offset + f64::from(movement) * scale).clamp(0., maximum);
        }
    }
}

impl Scene {
    /// Paint and hit-test the same sample. Playback, saved state and scrollbar
    /// geometry always use the undistorted, bounded timeline view.
    pub(super) fn presented_view(&self) -> TimelineViewState {
        let shift = self.scroll.displacement.as_dvec2();
        TimelineViewState {
            scroll_seconds: self.view.scroll_seconds - shift.x * self.view.seconds_per_pixel,
            scroll_y: self.view.scroll_y - shift.y,
            ..self.view
        }
    }

    pub fn scroll_phase(&mut self, phase: &ScrollEvent) {
        for list in &mut self.scroll.axes {
            match *phase {
                ScrollEvent::Begin => list.catch_scroll(),
                ScrollEvent::End { cancelled } => {
                    list.end_gesture(cancelled);
                }
                ScrollEvent::EndMomentum => list.end_momentum(),
                ScrollEvent::Delta(_) => return,
            }
            if list.overscroll() != 0. {
                self.media_refresh.redraw.set(true);
            }
        }
    }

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
        self.scroll.cancel_edges();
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
            &import.virtual_tracks
        } else {
            &[]
        }
    }

    pub(super) fn track_viewport(&self) -> TrackViewport {
        let player = playback_state::snapshot(&self.player);
        if let Some((item, _, _)) = self.roll_item(&self.project.borrow()) {
            return TrackViewport {
                timeline_width: timeline_width(self.viewport.width().into(), self.view),
                height: self.viewport.height().into(),
                track_content_height: f64::from(128. * roll::ROW),
                duration_seconds: item
                    .end
                    .saturating_sub(item.start)
                    .as_secs_f64()
                    .max(self.view.scroll_seconds),
            };
        }
        // A drag can change the provisional rows between two painted frames.
        let rows = if let Some(layout) = &self.track_layout
            && self.revision == player.revision
        {
            layout.entries.len() - layout.virtual_tracks.len()
        } else {
            let project = self.project.borrow();
            rows::root_count(&project)
        };
        self.viewport_for(player, rows + self.virtual_tracks().len())
    }

    pub(super) fn viewport_for(
        &self,
        player: playback_state::Snapshot,
        rows: usize,
    ) -> TrackViewport {
        TrackViewport {
            timeline_width: timeline_width(f64::from(self.viewport.width()), self.view),
            height: f64::from(self.viewport.height()),
            track_content_height: (rows + 1) as f64 * self.view.track_height,
            duration_seconds: self
                .timeline_end
                .max(player.duration)
                .max(player.position)
                .max(Time::from_seconds(1))
                .as_secs_f64(),
        }
    }

    pub(super) fn over_track_labels(&self, point: Vec2) -> bool {
        f64::from(point.x) < self.view.timeline_x() && !self.in_roll()
    }

    pub(super) fn set_track_height(&mut self, height: f64, anchor_y: f64, pan_y: f64) {
        self.scroll.vertical.cancel_scroll();
        self.scroll.cancel_edges();
        crate::math::set_track_height(&mut self.view, height, anchor_y, pan_y);
        let viewport = self.track_viewport();
        self.view
            .clamp_y(viewport.track_content_height, viewport.height);
        self.media_refresh.redraw.set(true);
    }

    pub(super) fn save_zoom(&self) {
        if self.in_roll() {
            return;
        }
        let zoom = Time::from_seconds_f64(self.view.seconds_per_pixel);
        let mut project = self.project.borrow_mut();
        if project.timeline_zoom != Some(zoom) {
            project.timeline_zoom = Some(zoom);
            #[cfg(not(target_arch = "wasm32"))]
            project::save_view_state(&project);
        }
    }
}
