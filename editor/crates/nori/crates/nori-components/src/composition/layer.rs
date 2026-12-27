//! A retained component owns its subscriptions, input bindings and GPU allocation.
//! The parent can supply borrowed data to the render function. Anything outside
//! the signal graph that affects its pixels must be represented in its props.
use super::view::Subscription;
use super::*;
use crate::{
    canvas::TextEnvironment,
    math::{canvas_size, is_empty, transform_rect, viewport_reveal},
};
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
    glass_contact: Option<(Instant, bool)>,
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
        if let Some(prev) = state {
            if &prev.props == props
                && &prev.theme == theme
                && prev.text.matches_typography(&typography)
            {
                return prev.revision;
            }
            if &prev.props != props {
                prev.props.clone_from(props);
            }
            prev.theme = *theme;
            prev.text = TextEnvironment::new(typography);
            prev.revision = crate::next_revision();
            return prev.revision;
        }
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

struct RecordPlan<A> {
    layout: Layout<A>,
    size: [u32; 2],
    origin: Vec2,
    scope: FrameScope<A>,
    pointer: Option<Vec2>,
    transform: Affine2,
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
    sheet_visible: bool,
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
            sheet_visible: false,
            animating: false,
            deadline: None,
        }
    }

    fn interaction_at<T: Theme>(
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
                glass_contact: None,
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
            // A glass group lifts even when its disabled item cannot capture
            // input. Key on the original contact so dragging off and releasing
            // still invalidates the pressed layer.
            glass_contact: controls
                .glass_presses
                .iter()
                .rev()
                .find(|p| {
                    frame.theme.header_style().glass_actions
                        && p.depth == controls.previous_depth
                        && self
                            .targets
                            .iter()
                            .any(|t| t.contains(controls.glass_to_local.transform_point2(p.point)))
                })
                .map(|p| (p.start, p.end.is_some())),
            hover: pointer.filter(|_| !controls.touch).and_then(|point| {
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
                        controls.slider.and_then(|s| s.live_fraction).or_else(|| {
                            controls
                                .switch
                                .as_ref()
                                .and_then(crate::math::SwitchDrag::fraction)
                        }),
                    )
                }),
            focus,
            cursor: focus.map(|_| (controls.window_active, controls.cursor_blink)),
            keyboard_focus: controls.keyboard_focus && focus.is_some(),
        }
    }

    fn needs_record<T: Theme>(&self, frame: &Frame<'_, A, T>, plan: &RecordPlan<A>) -> bool {
        self.subscription.dirty()
            || self.deadline.is_some_and(|at| Instant::now() >= at)
            || self.animating
            || self.layout.as_ref() != Some(&plan.layout)
            || self.interaction.as_ref()
                != Some(&self.interaction_at(frame, plan.pointer, plan.transform))
    }

    fn record<T: Theme + Copy>(
        &mut self,
        frame: &mut Frame<'_, A, T>,
        plan: RecordPlan<A>,
        render: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        let canvas = Canvas::new(plan.size);
        canvas.transform(Affine2::from_scale_angle_translation(
            plan.layout.scale,
            0.0,
            -plan.origin * plan.layout.scale,
        ));
        canvas.clip_rect(ika_rect(plan.layout.bounds), ika::draw::Corners::Round(0.));
        frame.controls.layers.recorded += 1;
        let start = frame.controls.recording_targets.len();
        let recording = frame.controls.recording.replace(Recording {
            owner: self.subscription.dirty.clone(),
            start,
        });
        let handle = frame.controls.window_handle.take();
        let deadline = frame.controls.deadline.take();
        let sheet_visible = std::mem::take(&mut frame.controls.sheet_visible);
        let animating = std::mem::take(&mut frame.controls.animating);
        let prev_scope = std::mem::replace(&mut frame.controls.scope, plan.scope);
        let prev_pointer = std::mem::replace(&mut frame.pointer.position, plan.pointer);
        let bounds = plan.layout.bounds;
        self.subscription.track(|| {
            frame.on_canvas(&canvas, |child| {
                child.compose(|child| render(child, bounds))
            });
        });
        frame.pointer.position = prev_pointer;
        let controls = &mut frame.controls;
        controls.scope = prev_scope;
        self.modal_depth = controls.depth - plan.layout.depth;
        self.deadline = controls.deadline.take();
        controls.deadline = deadline;
        self.sheet_visible = controls.sheet_visible;
        controls.sheet_visible |= sheet_visible;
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
            plan.origin - bounds.min,
            Vec2::from_array(plan.size.map(|s| s as f32)) / plan.layout.scale,
        );
        self.layout = Some(plan.layout);
        self.interaction = Some(self.interaction_at(frame, plan.pointer, plan.transform));
        let previous = self.tile.as_ref().map(|(tile, _)| tile);
        self.tile = Some((canvas.into_tile_replacing(previous), destination));
    }

    fn translate_targets(&mut self, scope: FrameScope<A>, origin: Vec2) -> &Rc<[Target<A>]> {
        let key = TranslatedKey {
            origin,
            clip: scope.clip,
            viewport: scope.scroll_viewport,
            modal: scope.modal_transform,
            targets_ptr: Rc::as_ptr(&self.targets) as *const () as usize,
        };
        if !self
            .translated
            .as_ref()
            .is_some_and(|(cached, _)| *cached == key)
        {
            let clip_rect = |r: Rect| {
                [key.clip, key.viewport]
                    .into_iter()
                    .flatten()
                    .fold(r, |r, c| {
                        let min = r.min.max(c.min);
                        Rect::from_min_max(min, r.max.min(c.max).max(min))
                    })
            };
            let mut out = Vec::with_capacity(self.targets.len());
            for target in self.targets.iter() {
                let raw_bounds = target.bounds.translated(origin);
                let mut hit = clip_rect(raw_bounds);
                let reveal_y = viewport_reveal(raw_bounds, &mut hit, key.viewport);
                if hit.width() > 0. && (hit.height() > 0. || reveal_y != 0.) {
                    let mut moved = target.clone();
                    moved.bounds = transform_rect(key.modal, hit);
                    moved.hover_bounds = transform_rect(
                        key.modal,
                        clip_rect(target.hover_bounds.translated(origin)),
                    );
                    moved.reveal_y = reveal_y;
                    moved.dropdown = moved.dropdown.map(|(trigger, arrow)| {
                        (
                            transform_rect(key.modal, trigger.translated(origin)),
                            transform_rect(key.modal, arrow.translated(origin)),
                        )
                    });
                    out.push(moved);
                }
            }
            self.translated = Some((key, out.into()));
        }
        &self.translated.as_ref().unwrap().1
    }

    fn sync_tile<T: Theme + Copy>(
        &mut self,
        frame: &mut Frame<'_, A, T>,
        plan: RecordPlan<A>,
        replay_modals: bool,
        render: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        if self.needs_record(frame, &plan) {
            self.record(frame, plan, render);
        } else {
            frame.controls.layers.reused += 1;
            if replay_modals {
                frame.controls.sheet_visible |= self.sheet_visible;
                for _ in 0..self.modal_depth {
                    frame.controls.modal();
                }
            }
        }
        if let Some(at) = self.deadline {
            frame.controls.redraw_at(at);
        }
    }

    pub(super) fn draw_local<T: Theme + Copy>(
        &mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        revision: u64,
        render: impl FnOnce(&mut Frame<'_, A, T>, Rect),
    ) {
        if is_empty(bounds) {
            return;
        }
        self.subscription.attach(frame.controls);
        let scale = frame.painter.canvas().pixel_scale();
        let snapped = (bounds.min * scale).round() / scale;
        let slot = Rect::from_min_size(snapped, bounds.size());
        let visible = frame.hit_bounds(slot);
        let paint_visible = frame.paint_bounds(slot);
        let scope = FrameScope {
            clip: None,
            paint_viewport: None,
            scroll_viewport: None,
            modal_transform: Affine2::IDENTITY,
            action_group: frame
                .controls
                .scope
                .action_group
                .map(|g| g.translated(-snapped)),
            ..frame.controls.scope
        };
        let plan = RecordPlan {
            layout: Layout {
                revision,
                scope,
                bounds: Rect::from_min_size(Vec2::ZERO, bounds.size()),
                scale,
                phase: Vec2::ZERO,
                depth: frame.controls.depth,
            },
            size: canvas_size(bounds.size() * scale),
            origin: Vec2::ZERO,
            scope,
            pointer: frame
                .pointer
                .position
                .filter(|&p| visible.contains(p))
                .map(|p| p - snapped),
            transform: Affine2::IDENTITY,
        };
        // The recorded targets and the child draw use local coordinates.
        let parent = frame.controls.glass_to_local;
        let captured = frame.controls.captured_bounds;
        if !frame.controls.glass_presses.is_empty() || captured.is_some() {
            let local = Affine2::from_translation(-snapped) * frame.surface_transform().inverse();
            frame.controls.glass_to_local = local * parent;
            frame.controls.captured_bounds = captured.map(|bounds| transform_rect(local, bounds));
        }
        self.sync_tile(frame, plan, false, render);
        frame.controls.glass_to_local = parent;
        frame.controls.captured_bounds = captured;
        let parent_scope = frame.controls.scope;
        if !self.targets.is_empty()
            && (!is_empty(visible) || parent_scope.scroll_viewport.is_some())
        {
            frame
                .controls
                .emit_targets(self.translate_targets(parent_scope, snapped));
        }
        if !is_empty(paint_visible) {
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
        let visible = frame.paint_bounds(bounds);
        if is_empty(visible) {
            return;
        }
        // Keep the same subpixel phase as direct drawing, including fractional
        // window insets. Composite at an integer pixel origin, exactly 1:1.
        let device = parent.local_to_device().transform_point2(visible.min);
        let phase = device - device.floor();
        let mut record_scope = frame.controls.scope;
        if record_scope.scroll_viewport != Some(visible) {
            record_scope.clip = Some(frame.content_bounds(bounds));
        }
        let plan = RecordPlan {
            layout: Layout {
                revision,
                scope: frame.controls.scope,
                bounds,
                scale,
                phase,
                depth: frame.controls.depth,
            },
            size: canvas_size(visible.size() * scale + phase),
            origin: visible.min - phase / scale,
            scope: record_scope,
            pointer: frame.pointer.position,
            transform: frame.controls.scope.modal_transform,
        };
        self.sync_tile(frame, plan, true, render);
        if self.window_handle.is_some() {
            frame.controls.window_handle = self.window_handle;
        }
        frame.controls.emit_targets(&self.targets);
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
