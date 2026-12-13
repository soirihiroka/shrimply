use panko::Vec2;
use shrimply_preview_provider_nori::{
    Cursor, CursorUpdate, Key, KeyboardEvent, PointerButton, PointerEvent, PreviewResponse,
    PreviewViewport, Rect, math,
};

#[derive(Clone, Copy)]
pub(crate) struct Navigation {
    zoom: f32,
    center: Vec2,
    drag: Option<Drag>,
}

#[derive(Clone, Copy)]
struct Drag {
    origin: Vec2,
    previous: Vec2,
    moved: bool,
}

impl Default for Navigation {
    fn default() -> Self {
        Self {
            zoom: math::MIN_PREVIEW_ZOOM,
            center: Vec2::splat(0.5),
            drag: None,
        }
    }
}

impl Navigation {
    pub fn keyboard(&mut self, event: KeyboardEvent) -> Option<PreviewResponse> {
        if !self.active() {
            return None;
        }
        let mut response = PreviewResponse::handled();
        if event.key == Key::Escape {
            self.cancel();
            response.redraw = true;
            response.cursor = CursorUpdate::Clear;
        }
        Some(response)
    }

    pub fn pointer(
        &mut self,
        fit: Rect,
        bounds: Rect,
        event: PointerEvent<'_>,
        enabled: bool,
        busy: bool,
    ) -> Option<PreviewResponse> {
        if !enabled {
            self.reset();
            return None;
        }
        match event {
            PointerEvent::Scroll { input, delta } if delta.y != 0.0 => {
                if busy || self.active() {
                    return Some(PreviewResponse::handled());
                }
                self.scroll(fit, bounds, input.sample.position, delta.y);
            }
            PointerEvent::Begin(input) if input.button == PointerButton::Middle => {
                if busy {
                    return Some(PreviewResponse::IGNORED);
                }
                self.drag.get_or_insert(Drag {
                    origin: input.sample.position,
                    previous: input.sample.position,
                    moved: false,
                });
            }
            PointerEvent::Hover(input) if self.active() => {
                self.pan(fit, bounds, input.sample.position);
            }
            PointerEvent::Samples { input, samples }
                if self.active() && input.button == PointerButton::Middle =>
            {
                if let Some(drag) = &mut self.drag {
                    drag.moved |= samples
                        .iter()
                        .any(|sample| math::preview_dragged(drag.origin, sample.position));
                }
                self.pan(fit, bounds, input.sample.position);
            }
            PointerEvent::End(input) if self.active() && input.button == PointerButton::Middle => {
                self.pan(fit, bounds, input.sample.position);
                if self.drag.take().is_some_and(|drag| !drag.moved) {
                    self.reset();
                }
            }
            PointerEvent::Cancel if self.active() => self.cancel(),
            _ if self.active() => {}
            _ => return None,
        }
        Some(PreviewResponse {
            handled: true,
            redraw: true,
            cursor: if self.active() {
                CursorUpdate::Set(Cursor::Grabbing)
            } else {
                CursorUpdate::Clear
            },
            ..PreviewResponse::IGNORED
        })
    }

    pub fn viewport(&self, fit: PreviewViewport, bounds: Rect) -> PreviewViewport {
        PreviewViewport::new(fit.canvas_size, self.content_rect(fit.content_rect, bounds))
            .with_surface_rect(self.clip_rect(bounds, fit.surface_rect.size()))
    }

    pub fn clip_rect(&self, bounds: Rect, surface: Vec2) -> Rect {
        if self.zoom > math::MIN_PREVIEW_ZOOM {
            bounds
        } else {
            Rect::from_min_size(Vec2::ZERO, surface)
        }
    }

    pub fn transform(
        &mut self,
        fit: Rect,
        bounds: Rect,
        previous: Vec2,
        center: Vec2,
        scale: f32,
    ) -> bool {
        if !scale.is_finite() || scale <= 0.0 || !previous.is_finite() || !center.is_finite() {
            return false;
        }
        let before = self.content_rect(fit, bounds);
        let zoom = math::preview_pinch_zoom(self.zoom, scale);
        let rect =
            math::cursor_zoom_rect(before, self.zoom, zoom, previous).translated(center - previous);
        self.zoom = zoom;
        self.set_center(fit, bounds, rect);
        self.content_rect(fit, bounds) != before
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub const fn active(&self) -> bool {
        self.drag.is_some()
    }

    pub fn cancel(&mut self) {
        self.drag = None;
    }

    fn content_rect(&self, fit: Rect, bounds: Rect) -> Rect {
        math::zoomed_preview_rect(fit, bounds, self.zoom, self.center)
    }

    fn set_center(&mut self, fit: Rect, bounds: Rect, rect: Rect) {
        let clamped =
            math::zoomed_preview_rect(fit, bounds, self.zoom, math::preview_center(rect, bounds));
        self.center = math::preview_center(clamped, bounds);
    }

    fn scroll(&mut self, fit: Rect, bounds: Rect, position: Vec2, steps: f32) {
        if self.active() || !steps.is_finite() || steps == 0.0 {
            return;
        }
        let zoom = math::preview_zoom(self.zoom, steps);
        if zoom == self.zoom {
            return;
        }
        let rect =
            math::cursor_zoom_rect(self.content_rect(fit, bounds), self.zoom, zoom, position);
        self.zoom = zoom;
        if zoom == math::MIN_PREVIEW_ZOOM {
            self.reset();
        } else {
            self.set_center(fit, bounds, rect);
        }
    }

    fn pan(&mut self, fit: Rect, bounds: Rect, position: Vec2) {
        let Some(mut drag) = self.drag else {
            return;
        };
        drag.moved |= math::preview_dragged(drag.origin, position);
        if drag.moved {
            if self.zoom > math::MIN_PREVIEW_ZOOM {
                let rect = self.content_rect(fit, bounds);
                self.set_center(fit, bounds, rect.translated(position - drag.previous));
            }
            drag.previous = position;
        }
        self.drag = Some(drag);
    }
}
