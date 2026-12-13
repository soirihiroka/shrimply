//! A retained component owns its subscriptions, input bindings and GPU allocation.
//! The parent can supply borrowed data to the render function. Anything outside
//! the signal graph that affects its pixels must be represented in its props.
use super::view::Subscription;
use super::*;
use crate::canvas::TextEnvironment;
use ika::gpu::{
    canvas::{Canvas, TileSampling, VectorTile},
    scene::{Brush, GpuRenderer, ImageSampling},
    texture_2d, wgpu,
};

#[derive(PartialEq)]
struct Layout<A> {
    revision: u64,
    scope: FrameScope<A>,
    bounds: Rect,
    scale: Vec2,
    phase: Vec2,
    depth: usize,
}

#[derive(PartialEq)]
struct Interaction<A> {
    active_modal: bool,
    hover: Option<(usize, bool)>,
    press: Option<(A, bool, Option<f32>)>,
    focus: Option<A>,
    keyboard_focus: bool,
    cursor: Option<(bool, crate::text_entry::CursorBlink)>,
}

/// Compare inputs once per subtree, independent of the number of leaves.
/// A clipped child can skip many revisions before it next paints.
pub(super) struct Inputs<T, P> {
    theme: T,
    text: TextEnvironment,
    props: P,
    revision: u64,
}

impl<T, P> Inputs<T, P> {
    pub(super) fn text(&self) -> &TextEnvironment {
        &self.text
    }
}

impl<T: Theme + Copy + PartialEq, P: Clone + PartialEq> Inputs<T, P> {
    pub(super) fn revision(state: &mut Option<Box<Self>>, theme: &T, props: &P) -> u64 {
        let typography = theme.typography();
        if let Some(previous) = state {
            if &previous.props == props
                && &previous.theme == theme
                && previous.text.matches_typography(&typography)
            {
                return previous.revision;
            }
            if &previous.props != props {
                previous.props.clone_from(props);
            }
            previous.theme = *theme;
            previous.text = TextEnvironment::new(typography);
            previous.revision = crate::next_revision();
            previous.revision
        } else {
            let revision = crate::next_revision();
            *state = Some(Box::new(Self {
                theme: *theme,
                props: props.clone(),
                text: TextEnvironment::new(typography),
                revision,
            }));
            revision
        }
    }
}

pub struct Layer<A, K, T = nori_theme::ResolvedTheme> {
    inputs: Option<Box<Inputs<T, K>>>,
    content: Content<A>,
}

impl<A: Copy + Eq + Hash, K, T> Layer<A, K, T> {
    pub(super) fn new(subscription: Subscription) -> Self {
        Self {
            inputs: None,
            content: Content::new(subscription),
        }
    }

    pub fn invalidate(&self) {
        self.content.subscription.invalidate();
    }

    /// The theme is part of the retained state. Only other external values
    /// read during recording need to be included in props.
    pub fn draw(
        &mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        props: &K,
        render: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) where
        T: Theme + Copy + PartialEq,
        K: Clone + PartialEq,
    {
        self.draw_with(frame, bounds, props, None, render);
    }

    /// Retain shape coverage independently of the brush. Changing just the
    /// brush (for example playback progress) never re-records the child.
    pub fn draw_with(
        &mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        props: &K,
        mask: Option<Brush>,
        render: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) where
        T: Theme + Copy + PartialEq,
        K: Clone + PartialEq,
    {
        let revision = Inputs::revision(&mut self.inputs, &frame.theme, props);
        self.content.draw(frame, bounds, revision, mask, render);
    }

    /// Retain a row in row-local coordinates `(0, 0)..size` so scrolling translates
    /// the cached GPU tile and hit targets without re-recording the display list.
    pub fn draw_local(
        &mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        props: &K,
        render: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) where
        T: Theme + Copy + PartialEq,
        K: Clone + PartialEq,
    {
        let revision = Inputs::revision(&mut self.inputs, &frame.theme, props);
        self.content.draw_local(frame, bounds, revision, render);
    }

    /// Replay only the recorded pixels, without input, timers or a new layout.
    pub fn paint_last(&self, frame: &Frame<'_, A, T>, origin: Vec2) {
        self.content.paint_last(frame, origin, None);
    }
}

#[derive(PartialEq)]
struct TranslatedKey {
    origin: Vec2,
    clip: Option<Rect>,
    viewport: Option<Rect>,
    modal: Affine2,
    targets_ptr: usize,
}

pub(super) struct Content<A> {
    subscription: Subscription,
    layout: Option<Layout<A>>,
    window_handle: Option<Rect>,
    interaction: Option<Interaction<A>>,
    tile: Option<(VectorTile, Rect)>,
    targets: Rc<[Target<A>]>,
    translated: Option<(TranslatedKey, Rc<[Target<A>]>)>,
    modal_depth: usize,
    animating: bool,
    deadline: Option<Instant>,
}

impl<A: Copy + Eq + Hash> Content<A> {
    pub(super) fn new(subscription: Subscription) -> Self {
        Self {
            subscription,
            layout: None,
            window_handle: None,
            interaction: None,
            tile: None,
            targets: Rc::default(),
            translated: None,
            modal_depth: 0,
            animating: false,
            deadline: None,
        }
    }

    fn interaction_at<T>(
        &self,
        frame: &Frame<'_, A, T>,
        pointer: Option<Vec2>,
        transform: Affine2,
    ) -> Interaction<A> {
        let controls = &frame.controls;
        let active = self
            .layout
            .as_ref()
            .is_some_and(|layout| layout.depth + self.modal_depth == controls.previous_depth);
        let active_modal = self.modal_depth != 0 && active;
        if !active || self.targets.is_empty() {
            return Interaction {
                active_modal,
                hover: None,
                press: None,
                focus: None,
                cursor: None,
                keyboard_focus: false,
            };
        }
        let contains = |action: &A| self.targets.iter().any(|t| t.action == *action);
        let focus = controls.focused().filter(contains);
        Interaction {
            // Only a modal recording can discard covered targets that used to
            // contribute hover or focus. Ordinary layers retain those targets.
            active_modal,
            hover: pointer.and_then(|point| {
                let point = transform.transform_point2(point);
                self.targets
                    .iter()
                    .enumerate()
                    .rev()
                    .find(|(_, t)| t.contains(point))
                    .filter(|(_, t)| !t.disabled)
                    .map(|(i, t)| (i, t.hover_bounds.contains(point)))
            }),
            press: controls
                .captured()
                .filter(|action| frame.pointer.pressed && contains(action))
                .map(|action| {
                    (
                        action,
                        controls.slider.is_some_and(|s| s.fine()),
                        controls
                            .slider
                            .and_then(|s| s.live_fraction)
                            .or_else(|| controls.switch.as_ref().and(pointer).map(|p| p.x)),
                    )
                }),
            focus,
            cursor: focus.map(|_| (controls.window_active, controls.cursor_blink)),
            keyboard_focus: controls.keyboard_focus && focus.is_some(),
        }
    }

    fn needs_record<T>(
        &self,
        frame: &Frame<'_, A, T>,
        layout: &Layout<A>,
        pointer: Option<Vec2>,
        transform: Affine2,
    ) -> bool {
        self.subscription.dirty()
            || self.deadline.is_some_and(|at| Instant::now() >= at)
            || self.animating
            || self.layout.as_ref() != Some(layout)
            || self.interaction.as_ref() != Some(&self.interaction_at(frame, pointer, transform))
    }

    #[allow(clippy::too_many_arguments)]
    fn record<T: Theme + Copy>(
        &mut self,
        frame: &mut Frame<'_, A, T>,
        layout: Layout<A>,
        size: [u32; 2],
        origin: Vec2,
        record_scope: FrameScope<A>,
        pointer: Option<Vec2>,
        transform: Affine2,
        render: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        let canvas = Canvas::new(size);
        canvas.transform(Affine2::from_scale_angle_translation(
            layout.scale,
            0.0,
            -origin * layout.scale,
        ));
        canvas.clip_rect(ika_rect(layout.bounds), ika::draw::Corners::Round(0.));
        frame.controls.layers.recorded += 1;
        let start = frame.controls.recording_targets.len();
        let recording = frame.controls.recording.replace(Recording {
            owner: self.subscription.dirty.clone(),
            start,
        });
        let handle = frame.controls.window_handle.take();
        let deadline = frame.controls.deadline.take();
        let animating = std::mem::take(&mut frame.controls.animating);
        let prev_scope = std::mem::replace(&mut frame.controls.scope, record_scope);
        let prev_pointer = std::mem::replace(&mut frame.pointer.position, pointer);
        self.subscription.track(|| {
            let theme = frame.theme;
            frame
                .subframe(Painter::themed(&canvas, &theme), theme)
                .compose(|child| render(child, layout.bounds));
        });
        frame.pointer.position = prev_pointer;
        let controls = &mut frame.controls;
        controls.scope = prev_scope;
        self.modal_depth = controls.depth - layout.depth;
        self.deadline = controls.deadline.take();
        controls.deadline = deadline;
        self.animating = controls.animating;
        controls.animating |= animating;
        self.window_handle = controls.window_handle.take();
        controls.window_handle = handle;
        let finished = std::mem::replace(&mut controls.recording, recording).unwrap();
        self.targets = if controls.recording_targets.len() == finished.start {
            Rc::default()
        } else {
            controls.recording_targets.drain(finished.start..).collect()
        };
        if self.modal_depth != 0 {
            controls.clear_targets();
        }
        self.translated = None;
        let destination = Rect::from_min_size(
            origin - layout.bounds.min,
            Vec2::from_array(size.map(|s| s as f32)) / layout.scale,
        );
        self.layout = Some(layout);
        self.interaction = Some(self.interaction_at(frame, pointer, transform));
        let previous = self.tile.as_ref().map(|(tile, _)| tile);
        self.tile = Some((canvas.into_tile_replacing(previous), destination));
    }

    pub(super) fn draw_local<T: Theme + Copy>(
        &mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        revision: u64,
        render: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        if bounds.size().min_element() <= 0.0 {
            return;
        }
        self.subscription.attach(frame.controls);
        let scale = frame.painter.canvas().pixel_scale();
        let snapped = (bounds.min * scale).round() / scale;
        let placed = Rect::from_min_size(snapped, bounds.size());
        let visible = frame.hit_bounds(placed);
        let local_bounds = Rect::from_min_size(Vec2::ZERO, bounds.size());
        let local_pointer = frame
            .pointer
            .position
            .filter(|&p| visible.contains(p))
            .map(|p| p - snapped);
        let local_scope = FrameScope {
            clip: None,
            scroll_viewport: None,
            modal_transform: Affine2::IDENTITY,
            ..frame.controls.scope
        };
        let layout = Layout {
            revision,
            scope: local_scope,
            bounds: local_bounds,
            scale,
            phase: Vec2::ZERO,
            depth: frame.controls.depth,
        };
        let size = (bounds.size() * scale)
            .ceil()
            .max(Vec2::ONE)
            .as_uvec2()
            .to_array();
        if self.needs_record(frame, &layout, local_pointer, Affine2::IDENTITY) {
            self.record(
                frame,
                layout,
                size,
                Vec2::ZERO,
                local_scope,
                local_pointer,
                Affine2::IDENTITY,
                render,
            );
        } else {
            frame.controls.layers.reused += 1;
        }
        if let Some(at) = self.deadline {
            frame.controls.redraw_at(at);
        }
        if !self.targets.is_empty()
            && (visible.size().min_element() > 0.0
                || frame.controls.scope.scroll_viewport.is_some())
        {
            let key = TranslatedKey {
                origin: snapped,
                clip: frame.controls.scope.clip,
                viewport: frame.controls.scope.scroll_viewport,
                modal: frame.controls.scope.modal_transform,
                targets_ptr: Rc::as_ptr(&self.targets) as *const () as usize,
            };
            let translated = match &self.translated {
                Some((cached, targets)) if *cached == key => targets,
                _ => {
                    let clip = key.clip;
                    let viewport = key.viewport;
                    let modal = key.modal;
                    let surface = |r: Rect| {
                        Rect::from_min_max(
                            modal.transform_point2(r.min),
                            modal.transform_point2(r.max),
                        )
                    };
                    let intersect = |a: Rect, b: Rect| {
                        let min = a.min.max(b.min);
                        let max = a.max.min(b.max).max(min);
                        Rect::from_min_max(min, max)
                    };
                    let mut out = Vec::with_capacity(self.targets.len());
                    for target in self.targets.iter() {
                        let raw_bounds = target.bounds.translated(snapped);
                        let raw_hover = target.hover_bounds.translated(snapped);
                        let mut hit = clip.map_or(raw_bounds, |c| intersect(raw_bounds, c));
                        let hover = clip.map_or(raw_hover, |c| intersect(raw_hover, c));
                        let mut reveal_y = 0.0;
                        if let Some(vp) = viewport
                            && vp.height() > 0.0
                        {
                            reveal_y = (raw_bounds.top() - vp.top()).min(0.0)
                                + (raw_bounds.bottom() - vp.bottom()).max(0.0);
                            if hit.height() <= 0.0 {
                                let edge = raw_bounds.top().clamp(vp.top(), vp.bottom());
                                hit.min.y = edge;
                                hit.max.y = edge;
                            }
                        }
                        if hit.width() > 0.0 && (hit.height() > 0.0 || reveal_y != 0.0) {
                            let mut moved = target.clone();
                            moved.bounds = surface(hit);
                            moved.hover_bounds = surface(hover);
                            moved.reveal_y = reveal_y;
                            if let Some((trigger, arrow)) = moved.dropdown {
                                moved.dropdown = Some((
                                    surface(trigger.translated(snapped)),
                                    surface(arrow.translated(snapped)),
                                ));
                            }
                            out.push(moved);
                        }
                    }
                    let rc: Rc<[Target<A>]> = out.into();
                    self.translated = Some((key, rc));
                    &self.translated.as_ref().unwrap().1
                }
            };
            if frame.controls.recording.is_some() {
                frame
                    .controls
                    .recording_targets
                    .extend_from_slice(translated);
            } else {
                frame.controls.hit_targets.attach(translated);
            }
        }
        if visible.size().min_element() > 0.0 {
            self.paint_last(frame, snapped, None);
        }
    }

    pub(super) fn draw<T: Theme + Copy>(
        &mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        revision: u64,
        mask: Option<Brush>,
        render: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        self.subscription.attach(frame.controls);
        let parent = frame.painter.canvas();
        let scale = parent.pixel_scale();
        // Crop the backing allocation, but keep the full logical bounds in
        // the key. A scrolling child can fill the same viewport at many offsets.
        let visible = frame.hit_bounds(bounds);
        if visible.size().min_element() <= 0.0 {
            return;
        }
        // Keep the same subpixel phase as direct drawing, including fractional
        // window insets. Composite at an integer pixel origin, exactly 1:1.
        let device = parent.local_to_device().transform_point2(visible.min);
        let phase = device - device.floor();
        let origin = visible.min - phase / scale;
        let layout = Layout {
            revision,
            scope: frame.controls.scope,
            bounds,
            scale,
            phase,
            depth: frame.controls.depth,
        };
        let size = (visible.size() * scale + phase)
            .ceil()
            .max(Vec2::ONE)
            .as_uvec2()
            .to_array();
        let pointer = frame.pointer.position;
        let transform = frame.controls.scope.modal_transform;
        if self.needs_record(frame, &layout, pointer, transform) {
            let mut record_scope = frame.controls.scope;
            if record_scope.scroll_viewport != Some(visible) {
                record_scope.clip = Some(frame.content_bounds(bounds));
            }
            self.record(
                frame,
                layout,
                size,
                origin,
                record_scope,
                pointer,
                transform,
                render,
            );
        } else {
            frame.controls.layers.reused += 1;
            for _ in 0..self.modal_depth {
                frame.controls.modal();
            }
        }
        if self.window_handle.is_some() {
            frame.controls.window_handle = self.window_handle;
        }
        if let Some(at) = self.deadline {
            frame.controls.redraw_at(at);
        }
        if frame.controls.recording.is_some() {
            frame
                .controls
                .recording_targets
                .extend_from_slice(&self.targets);
        } else {
            frame.controls.hit_targets.attach(&self.targets);
        }
        self.paint_last(frame, bounds.min, mask);
    }

    /// Replay only the recorded pixels, without input, timers, or a new layout.
    /// Useful while an active control moves between two animated surfaces.
    fn paint_last<T>(&self, frame: &Frame<'_, A, T>, origin: Vec2, mask: Option<Brush>) {
        if let Some((tile, destination)) = &self.tile {
            let canvas = frame.painter.canvas();
            let bounds = ika_rect(destination.translated(origin));
            match mask {
                Some(brush) => canvas.mask_tile(bounds, tile, brush),
                None => canvas.image_tile(bounds, tile, TileSampling::Retained, 1.),
            }
        }
    }
}

/// Reusable, device-resident backing for an embedded Ika canvas.
#[derive(Default)]
pub struct Surface(Option<wgpu::TextureView>);

impl Surface {
    pub fn view(&self) -> Option<&wgpu::TextureView> {
        self.0.as_ref()
    }

    pub fn render(
        &mut self,
        renderer: &mut GpuRenderer,
        canvas: &Canvas,
        clear: Color,
    ) -> Result<(), String> {
        let size = canvas.size();
        if self.0.as_ref().is_none_or(|view| {
            let texture = view.texture();
            [texture.width(), texture.height()] != size || texture.format() != renderer.format()
        }) {
            self.0 = Some(
                texture_2d(
                    renderer.device(),
                    "Nori component",
                    size,
                    renderer.format(),
                    1,
                    wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                )
                .create_view(&Default::default()),
            );
        }
        canvas.render(renderer, self.0.as_ref().unwrap(), clear)?;
        Ok(())
    }

    pub fn paint(&self, parent: &Canvas, origin: Vec2, scale: Vec2) {
        let view = self
            .0
            .as_ref()
            .expect("paint before rendering Nori surface");
        let size = vec2(
            view.texture().width() as f32,
            view.texture().height() as f32,
        );
        parent.image_view_premultiplied(
            ika_rect(Rect::from_min_size(origin, size / scale)),
            view,
            1.0,
            ImageSampling::Linear,
        );
    }
}
