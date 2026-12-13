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
    row_radii: [f32; 2],
    foreground: Option<Color>,
    activation_area: Option<(A, Rect)>,
    bounds: Rect,
    scale: Vec2,
    phase: Vec2,
    clip: Option<Rect>,
    scroll_viewport: Option<Rect>,
    transform: Affine2,
    depth: usize,
    passive: bool,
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

impl<T: Theme + Copy + PartialEq, P: Clone + PartialEq> Inputs<T, P> {
    pub(super) fn revision(
        state: &mut Option<Box<Self>>,
        theme: &T,
        props: &P,
        text: &TextEnvironment,
    ) -> u64 {
        if let Some(previous) = state {
            if &previous.props != props {
                previous.props.clone_from(props);
            } else if &previous.theme == theme && previous.text == *text {
                return previous.revision;
            }
            previous.theme = *theme;
            previous.text.clone_from(text);
            previous.revision = crate::next_revision();
            previous.revision
        } else {
            let revision = crate::next_revision();
            *state = Some(Box::new(Self {
                theme: *theme,
                props: props.clone(),
                text: text.clone(),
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
        let typography = frame.theme.typography();
        let revision = if let Some(previous) = &self.inputs
            && previous.theme == frame.theme
            && previous.props == *props
            && previous.text.matches_typography(&typography)
        {
            previous.revision
        } else {
            let text = TextEnvironment::new(typography);
            Inputs::revision(&mut self.inputs, &frame.theme, props, &text)
        };
        self.content.draw(frame, bounds, revision, mask, render);
    }

    /// Replay only the recorded pixels, without input, timers or a new layout.
    pub fn paint_last(&self, frame: &Frame<'_, A, T>, origin: Vec2) {
        self.content.paint_last(frame, origin, None);
    }
}

pub(super) struct Content<A> {
    subscription: Subscription,
    layout: Option<Layout<A>>,
    window_handle: Option<Rect>,
    interaction: Option<Interaction<A>>,
    tile: Option<(VectorTile, Rect)>,
    targets: Rc<[Target<A>]>,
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
            modal_depth: 0,
            animating: false,
            deadline: None,
        }
    }

    fn interaction<T>(&self, frame: &Frame<'_, A, T>) -> Interaction<A> {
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
            hover: frame.pointer.position.and_then(|point| {
                let point = controls.modal_transform.transform_point2(point);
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
                                .and(frame.pointer.position)
                                .map(|p| p.x)
                        }),
                    )
                }),
            focus,
            cursor: focus.map(|_| (controls.window_active, controls.cursor_blink)),
            keyboard_focus: controls.keyboard_focus && focus.is_some(),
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
            row_radii: frame.controls.row_radii,
            foreground: frame.controls.foreground,
            activation_area: frame.controls.activation_area,
            bounds,
            scale,
            phase,
            clip: frame.controls.clip,
            scroll_viewport: frame.controls.scroll_viewport,
            transform: frame.controls.modal_transform,
            depth: frame.controls.depth,
            passive: frame.controls.passive,
        };
        let size = (visible.size() * scale + phase)
            .ceil()
            .max(Vec2::ONE)
            .as_uvec2()
            .to_array();
        if self.subscription.dirty()
            || self.deadline.is_some_and(|at| Instant::now() >= at)
            || self.animating
            || self.layout.as_ref() != Some(&layout)
            || self.interaction.as_ref() != Some(&self.interaction(frame))
        {
            let canvas = Canvas::new(size);
            canvas.transform(Affine2::from_scale_angle_translation(
                scale,
                0.0,
                -origin * scale,
            ));
            canvas.clip_rect(ika_rect(bounds), ika::draw::Corners::Round(0.));
            frame.controls.layers.recorded += 1;
            let recording = frame.controls.recording.replace(Recording {
                owner: self.subscription.dirty.clone(),
                targets: Vec::new(),
            });
            let handle = frame.controls.window_handle.take();
            let deadline = frame.controls.deadline.take();
            let animating = std::mem::take(&mut frame.controls.animating);
            let previous = frame.controls.clip;
            if frame.controls.scroll_viewport != Some(visible) {
                frame.controls.clip = Some(frame.content_bounds(bounds));
            }
            self.subscription.track(|| {
                let mut child = Frame {
                    painter: Painter::themed(&canvas, &frame.theme),
                    scratch: frame.scratch,
                    theme: frame.theme,
                    pointer: frame.pointer,
                    controls: frame.controls,
                };
                child.compose(|child| render(child, bounds));
            });
            let controls = &mut frame.controls;
            self.modal_depth = controls.depth - layout.depth;
            controls.clip = previous;
            self.deadline = controls.deadline.take();
            controls.deadline = deadline;
            self.animating = controls.animating;
            controls.animating |= animating;
            self.window_handle = controls.window_handle.take();
            controls.window_handle = handle;
            self.targets = std::mem::replace(&mut controls.recording, recording)
                .unwrap()
                .targets
                .into();
            if self.modal_depth != 0 {
                // The child discarded its own covered targets during recording.
                // Discard covered siblings in the parent recording as well.
                controls.clear_targets();
            }
            self.layout = Some(layout);
            self.interaction = Some(self.interaction(frame));
            let destination = Rect::from_min_size(
                origin - bounds.min,
                Vec2::from_array(size.map(|s| s as f32)) / scale,
            );
            let previous = self.tile.as_ref().map(|(tile, _)| tile);
            self.tile = Some((canvas.into_tile_replacing(previous), destination));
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
        if let Some(recording) = &mut frame.controls.recording {
            recording.targets.extend_from_slice(&self.targets);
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
