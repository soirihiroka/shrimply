//! Nori preview lifecycle, controls, guides, navigation, and GPU overlays.
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

pub use crate::provider::PreviewTextLayout;
use ika::gpu::{scene::ImageSampling, wgpu};
use nori_ui::{Component, Frame, ResolvedTheme, canvas::ika_rect};
use panko::Vec2;
use shrimply_components_nori::input::{TouchAction, TouchChange, TouchInput, TransformGesture};
pub use shrimply_paint_edit_nori::toolbar as paint_toolbar;
pub use shrimply_paint_edit_nori::{PaintPreviewMode, PaintTools};
use shrimply_preview_provider_nori::canvas::{Appearance as BackgroundAppearance, draw_background};
pub use shrimply_preview_provider_nori::{
    Color, Cursor, CursorUpdate, Key, KeyState, KeyboardEvent, Modifiers, PointerButton,
    PointerEvent, PointerInput, PointerSample, PointerTool, PreviewCanvas, PreviewRefresh,
    PreviewResponse, PreviewTarget, PreviewViewport, Rect,
};
use shrimply_project_document::project::{
    ItemAddress, PaintItem, Project, Time, VideoItemContent, generated_item_time,
};
use shrimply_project_evaluation::{FrameAudioAnalysis, TransformExpressionCache};
use shrimply_timeline_edit::selection_state::{self, SelectionState, SharedSelectionState};
use uuid::Uuid;

use crate::{
    captions::{self, CaptionAppearance},
    guides::{self, Guides},
    navigation::Navigation,
    provider::{self, PreparedProvider},
};

mod text;

pub fn background_color(window_color: Color, fullscreen: bool) -> Color {
    if fullscreen {
        Color::BLACK
    } else {
        window_color
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Configuration {
    pub size: Vec2,
    pub padding: u32,
    pub guides_visible: bool,
    pub fullscreen: bool,
    pub snap_radius: Option<f32>,
    pub navigation_enabled: bool,
    pub text_selection_color: Color<u8>,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Layout {
    pub fit: PreviewViewport,
    pub bounds: Rect,
    pub viewport: PreviewViewport,
    pub clip_rect: Rect,
    pub surface_rect: Rect,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Clock {
    pub revision: u64,
    pub position: Time,
    pub moving: bool,
}

pub fn video_sampling(
    content_size: Vec2,
    pixel_scale: f32,
    source_size: [u32; 2],
    upsample: shrimply_preferences_core::PreviewUpsampleMethod,
    downsample: shrimply_preferences_core::PreviewDownsampleMethod,
) -> ika::gpu::canvas::ImageSampling {
    use ika::gpu::canvas::ImageSampling::*;
    use shrimply_preferences_core::{PreviewDownsampleMethod as Down, PreviewUpsampleMethod as Up};
    let smaller = (content_size * pixel_scale)
        .cmplt(Vec2::new(source_size[0] as f32, source_size[1] as f32))
        .any();
    match (smaller, downsample, upsample) {
        (true, Down::Nearest, _) | (false, _, Up::Nearest) => Nearest,
        (true, Down::Bilinear, _) | (false, _, Up::Bilinear) => Linear,
        (true, Down::Trilinear, _) => Trilinear,
    }
}

pub use shrimply_components_nori::input::Event;

#[derive(Default)]
pub struct InteractionResponse {
    pub response: PreviewResponse,
    pub history: Option<bool>,
}

#[derive(Clone, Copy, Default, Eq, PartialEq)]
enum PointerSequence {
    #[default]
    Idle,
    Active,
    Guide,
    Text,
    Suppressed,
}

#[derive(Default)]
pub struct Surface {
    provider: Option<PreparedProvider>,
    retiring_provider: Option<PreparedProvider>,
    paint: Option<PaintTools>,
    text: crate::ocr::State,
    selection_state: Weak<RefCell<SelectionState>>,
    expressions: RefCell<TransformExpressionCache>,
    audio: FrameAudioAnalysis,
    presented: Option<(u64, Time)>,
    focused: Option<(ItemAddress, PreviewTarget)>,
    guides: Guides,
    touch: TouchInput,
    navigation: Navigation,
    last_selection: Option<(ItemAddress, PreviewTarget)>,
    last_configuration: Option<Configuration>,
    sequence: PointerSequence,
    context_invalidated: bool,
    frame_pending: bool,
    live_base_pending: bool,
    live_base_in_flight: Option<u64>,
    base_exclusion: Option<Uuid>,
    presented_base_exclusion: Option<Uuid>,
    history_revision: Option<u64>,
    pointer_input: Option<PointerInput>,
    pointer_moved: bool,
    cursor: Cursor,
}

pub fn selected_paint(
    project: &Project,
    address: Option<ItemAddress>,
    position: Time,
) -> Option<(&PaintItem, Time)> {
    let address = address?;
    let item = project.video_item(&address)?;
    let VideoItemContent::Paint(paint) = &item.content else {
        return None;
    };
    let time = project.timeline_time_to_sequence(&address.track(), position)?;
    Some((paint, generated_item_time(item, time).unwrap_or(Time::ZERO)))
}

impl Surface {
    /// Inspection and revision previews only display media. The main editor
    /// also mounts the paint controls on its local reactive runtime.
    pub fn new(selection_state: &SharedSelectionState) -> Self {
        Self {
            selection_state: Rc::downgrade(selection_state),
            ..Self::default()
        }
    }

    pub fn with_paint(mut self, runtime: &nori_ui::signals::Runtime) -> Self {
        self.paint = Some(PaintTools::new(runtime));
        self
    }

    pub fn paint_tools(&self) -> &PaintTools {
        self.paint.as_ref().expect("paint controls mounted")
    }

    pub fn paint_active(&self, project: &Project) -> bool {
        self.is_idle()
            && self.selection_state.upgrade().is_some_and(|state| {
                let selected = selection_state::focused_video_address(&state, project);
                self.selected_target(project, selected.as_ref())
                    .is_some_and(|(_, target)| {
                        target.facet() == shrimply_project_document::project::PAINT_PREVIEW_FACET
                    })
            })
    }

    pub fn paint_toolbar_action(
        &mut self,
        paint: &PaintItem,
        action: paint_toolbar::Action,
        value: Option<f32>,
    ) -> Result<(), String> {
        self.synchronize_history();
        self.paint
            .as_ref()
            .ok_or("Paint controls are unavailable")?
            .edit(|state| paint_toolbar::apply(state, paint, action, value))
    }

    fn reset_pointer(&mut self) {
        self.sequence = PointerSequence::Idle;
        self.pointer_input = None;
        self.pointer_moved = false;
    }

    pub fn synchronize_history(&mut self) -> bool {
        let rev = shrimply_project_document::project::history_revision();
        let changed = self.history_revision.replace(rev).is_some_and(|b| b != rev);
        if changed {
            self.provider = None;
            self.retiring_provider = None;
            if let Some(paint) = &self.paint {
                paint.edit(|state| {
                    state.clear_selection();
                    state.adjusting = false;
                });
            }
            self.reset_pointer();
            self.invalidate();
            self.live_base_pending = false;
            self.live_base_in_flight = None;
            self.guides.reset_pointer();
            self.touch.cancel();
            self.navigation.cancel();
            self.cursor = Cursor::Default;
        }
        changed
    }

    pub fn text_item_layout(
        &self,
        project: &Project,
        address: &ItemAddress,
        clock: Clock,
        viewport: PreviewViewport,
        override_text: Option<&str>,
    ) -> Option<PreviewTextLayout> {
        provider::text_item_layout(
            project,
            address,
            self.displayed_position(clock),
            viewport,
            &self.audio,
            &self.expressions,
            override_text,
        )
    }

    pub fn layout(&self, project: &Project, cfg: Configuration) -> Layout {
        let (fit, bounds) = guides::layout(cfg, project.canvas_size, self.guides.progress);
        Layout {
            fit,
            bounds,
            viewport: self.navigation.viewport(fit, bounds),
            clip_rect: self.navigation.clip_rect(bounds, cfg.size),
            surface_rect: Rect::from_min_size(Vec2::ZERO, cfg.size),
        }
    }

    pub fn focus(&mut self, focus: Option<(ItemAddress, PreviewTarget)>) {
        if self.focused != focus {
            self.focused = focus;
            self.invalidate();
        }
    }

    pub fn invalidate(&mut self) {
        self.context_invalidated = true;
        self.frame_pending = true;
    }

    pub fn frame_pending(&self) -> bool {
        self.frame_pending
    }

    pub fn is_idle(&self) -> bool {
        self.sequence == PointerSequence::Idle && !self.guides.active() && !self.navigation.active()
    }

    pub fn cursor(&self) -> Cursor {
        if self.navigation.active() {
            Cursor::Grabbing
        } else {
            self.guides.cursor().unwrap_or(self.cursor)
        }
    }

    pub fn presented(
        &mut self,
        revision: u64,
        position: Time,
        exclusion: Option<Uuid>,
        audio: &FrameAudioAnalysis,
    ) -> bool {
        self.synchronize_history();
        if exclusion != self.base_exclusion {
            return false;
        }
        let overlay_changed = self.provider.is_some() || self.retiring_provider.is_some();
        self.presented_base_exclusion = exclusion;
        self.retiring_provider = None;
        if self.live_base_in_flight.is_some_and(|r| revision >= r) {
            self.live_base_in_flight = None;
        }
        if let Some(p) = self.provider.as_mut() {
            p.provider.on_base_frame_presented(revision);
            self.context_invalidated |=
                self.sequence == PointerSequence::Idle && revision >= p.data.project_revision;
        }
        self.frame_pending |= overlay_changed;
        self.presented = Some((revision, position));
        if !self.audio.same_frame(audio) {
            self.audio = audio.clone();
        }
        true
    }

    pub fn displayed_position(&self, clock: Clock) -> Time {
        if clock.moving {
            self.presented
                .filter(|(rev, _)| *rev == clock.revision)
                .map_or(clock.position, |(_, pos)| pos)
        } else {
            clock.position
        }
    }

    fn resolve_selection<'a>(
        &mut self,
        project: &Project,
        selected: Option<&'a ItemAddress>,
        cfg: Configuration,
    ) -> Result<Option<(&'a ItemAddress, PreviewTarget)>, String> {
        if !cfg.size.is_finite() || cfg.size.min_element() <= 0.0 {
            return Err("Preview surface is empty".into());
        }
        if self
            .focused
            .as_ref()
            .is_some_and(|(a, _)| Some(a) != selected)
        {
            self.focused = None;
        }
        Ok(self.selected_target(project, selected))
    }

    fn selected_target<'a>(
        &self,
        project: &Project,
        selected: Option<&'a ItemAddress>,
    ) -> Option<(&'a ItemAddress, PreviewTarget)> {
        let address = selected?;
        let item = project.video_item(address)?;
        let target = self
            .focused
            .as_ref()
            .filter(|(owner, t)| owner == address && item.owns_preview_target(*t))
            .map_or_else(|| item.default_preview_target(), |(_, t)| *t);
        Some((address, target))
    }

    fn ensure_prepared(
        &mut self,
        project: &Project,
        selection: Option<(&ItemAddress, PreviewTarget)>,
        clock: Clock,
        cfg: Configuration,
    ) -> Result<Layout, String> {
        self.sync_text_selection();
        if !cfg.navigation_enabled {
            self.navigation.reset();
        }
        if self.last_selection.as_ref().map(|(a, t)| (a, *t)) != selection {
            self.last_selection = selection.map(|(a, t)| (a.clone(), t));
        }
        self.last_configuration = Some(cfg);
        let layout = self.layout(project, cfg);
        if self.sequence != PointerSequence::Idle {
            return Ok(layout);
        }
        let position = self.displayed_position(clock);
        let stale = self.context_invalidated
            || self.provider.as_ref().is_some_and(|p| {
                !p.data.audio_analysis.same_frame(&self.audio)
                    || selection != Some((&p.data.item, p.data.target))
                    || p.data.project_revision != clock.revision
                    || p.data.timeline_position != position
                    || p.data.viewport != layout.viewport
                    || project.video_item(&p.data.item).is_some_and(|item| {
                        item.is_live()
                            && p.data.source_bounds.get(&item.id)
                                != Some(&provider::item_source_bounds(project, item))
                    })
            });
        if stale {
            if let Some(p) = self.provider.take()
                && p.provider.base_frame_exclusion().is_some()
                && p.provider.base_frame_exclusion() == self.presented_base_exclusion
            {
                self.retiring_provider = Some(p);
            }
            self.context_invalidated = false;
        }
        if self.provider.is_none()
            && let Some((address, target)) = selection
            && let Some(p) = provider::prepare_target(
                project,
                address,
                target,
                position,
                clock.revision,
                layout.viewport,
                self.audio.for_preparation(),
                &self.expressions,
                self.paint.as_ref(),
            )?
        {
            self.frame_pending = true;
            self.provider = Some(p);
        }
        Ok(layout)
    }

    fn ensure(
        &mut self,
        project: &mut Project,
        selected: Option<&ItemAddress>,
        clock: Clock,
        cfg: Configuration,
    ) -> Result<(Layout, PreviewResponse), String> {
        self.synchronize_history();
        let selection = self.resolve_selection(project, selected, cfg)?;
        let changed = self.last_configuration.is_some_and(|last| {
            last != cfg || self.last_selection.as_ref().map(|(a, t)| (a, *t)) != selection
        });
        let response = if changed && self.sequence != PointerSequence::Idle {
            self.cancel_pointer(project)
        } else {
            PreviewResponse::IGNORED
        };
        Ok((
            self.ensure_prepared(project, selection, clock, cfg)?,
            response,
        ))
    }

    fn finish_response(&mut self, total: &mut PreviewResponse, part: PreviewResponse) {
        self.frame_pending |= part.redraw;
        match part.cursor {
            CursorUpdate::Keep => {}
            CursorUpdate::Set(c) => self.cursor = c,
            CursorUpdate::Clear => self.cursor = Cursor::Default,
        }
        total.merge(part);
    }

    fn commit(&mut self, project: &Project, revision: u64, name: &'static str) {
        shrimply_project_document::project::commit_edit(project, name);
        self.project_committed(revision);
    }

    fn provider_pointer(
        &mut self,
        project: &mut Project,
        snap: Option<(f32, bool)>,
        event: PointerEvent<'_>,
    ) -> PreviewResponse {
        match (event, self.sequence) {
            (PointerEvent::Begin(_), s) if s != PointerSequence::Idle => {
                return PreviewResponse::IGNORED;
            }
            (PointerEvent::End(end), _)
                if self.pointer_input.is_some_and(|i| i.button != end.button) =>
            {
                return PreviewResponse::IGNORED;
            }
            (PointerEvent::Samples { .. }, s) if s != PointerSequence::Active => {
                return PreviewResponse::IGNORED;
            }
            (PointerEvent::End(_) | PointerEvent::Cancel, PointerSequence::Suppressed) => {
                self.sequence = PointerSequence::Idle;
                if std::mem::take(&mut self.context_invalidated) {
                    self.provider = None;
                }
                return PreviewResponse::IGNORED;
            }
            (PointerEvent::End(_) | PointerEvent::Cancel, s) if s != PointerSequence::Active => {
                return PreviewResponse::IGNORED;
            }
            _ => {}
        }
        let strip_time = |s: PointerSample| PointerSample {
            time_millis: 0,
            ..s
        };
        let input = match event {
            PointerEvent::Begin(i)
            | PointerEvent::Samples { input: i, .. }
            | PointerEvent::End(i) => Some(PointerInput {
                sample: strip_time(i.sample),
                ..i
            }),
            _ => None,
        };
        let mut response = PreviewResponse::IGNORED;
        if let PointerEvent::End(end) = event
            && self.pointer_input != input
            && (self.pointer_moved
                || (end.tool != PointerTool::Touch
                    && self
                        .pointer_input
                        .zip(input)
                        .is_some_and(|(a, b)| a.sample != b.sample)))
        {
            response = self.provider_pointer(
                project,
                snap,
                PointerEvent::Samples {
                    input: end,
                    samples: std::slice::from_ref(&end.sample),
                },
            );
        }
        let Some(prepared) = self.provider.as_mut() else {
            return PreviewResponse::IGNORED;
        };
        match event {
            PointerEvent::Begin(_) => {
                self.sequence = PointerSequence::Active;
                self.pointer_input = input;
                self.pointer_moved = false;
                self.live_base_pending = false;
                self.live_base_in_flight = None;
            }
            PointerEvent::Samples { samples, .. } => {
                if let Some((previous, latest)) = self.pointer_input.as_mut().zip(input) {
                    self.pointer_moved |= previous.sample != latest.sample
                        || samples.iter().any(|&s| previous.sample != strip_time(s));
                    // Motion samples need not report the button that owns capture.
                    *previous = PointerInput {
                        button: previous.button,
                        ..latest
                    };
                }
            }
            _ => {}
        }
        let terminal = matches!(event, PointerEvent::End(_) | PointerEvent::Cancel);
        response.merge(prepared.pointer(project, &self.expressions, snap, event));
        // Rebuild resolved handles from the restored model after a canceled edit.
        self.context_invalidated |=
            matches!(event, PointerEvent::Cancel) && response.edit.changed();
        if response.edit.changed() && !response.edit.commits() && !terminal {
            self.live_base_pending |= response.edit.refresh.contains(PreviewRefresh::PREVIEW);
            response.edit.refresh = PreviewRefresh::NONE;
        } else if response.edit.commits() || terminal {
            self.live_base_pending = false;
        }
        self.frame_pending |= response.redraw;
        if terminal || (matches!(event, PointerEvent::Begin(_)) && !response.handled) {
            self.reset_pointer();
        }
        response
    }

    fn pointer(
        &mut self,
        project: &mut Project,
        layout: Layout,
        clock: Clock,
        cfg: Configuration,
        event: PointerEvent<'_>,
    ) -> PreviewResponse {
        let mut response = PreviewResponse::IGNORED;
        if let Some(nav) = self.navigation.pointer(
            layout.fit.content_rect,
            layout.bounds,
            event,
            cfg.navigation_enabled,
            self.sequence != PointerSequence::Idle || self.guides.active(),
        ) {
            self.context_invalidated |= nav.redraw;
            self.finish_response(&mut response, nav);
            return response;
        }
        if matches!(event, PointerEvent::Leave) {
            self.guides.leave();
            let mut leave = if self.sequence == PointerSequence::Idle {
                self.provider_pointer(project, None, PointerEvent::Leave)
            } else {
                PreviewResponse::IGNORED
            };
            leave.cursor = CursorUpdate::Clear;
            self.finish_response(&mut response, leave);
            return response;
        }
        let was_guide_cursor = self.guides.cursor().is_some();
        if let Some((guide, committed)) = self.guides.pointer(
            &mut project.preview_guides,
            layout.viewport,
            cfg.guides_visible,
            self.sequence == PointerSequence::Idle,
            event,
        ) {
            if committed {
                self.commit(project, clock.revision, "preview-guide");
                self.context_invalidated = true;
            }
            if guide.redraw {
                self.sequence = if self.guides.active() {
                    PointerSequence::Guide
                } else {
                    PointerSequence::Idle
                };
            }
            self.frame_pending |= guide.redraw;
            response.merge(guide);
            return response;
        }
        if let PointerEvent::Begin(input) = event
            && input.button == PointerButton::Secondary
            && self.sequence == PointerSequence::Idle
            && self.text_at(clock, layout, input.sample.position)
        {
            return response;
        }
        if let Some(text) = self.text_pointer(clock, layout, event) {
            self.finish_response(&mut response, text);
            return response;
        }
        if let PointerEvent::Begin(input) = event
            && !layout.clip_rect.contains(input.sample.position)
        {
            return response;
        }
        let snap = cfg.snap_radius.map(|radius| (radius, cfg.guides_visible));
        let mut provider = self.provider_pointer(project, snap, event);
        if (was_guide_cursor || self.cursor == Cursor::Text)
            && provider.cursor == CursorUpdate::Keep
        {
            provider.cursor = CursorUpdate::Clear;
        }
        if provider.edit.commits() {
            self.commit(project, clock.revision, "preview-provider");
        }
        self.finish_response(&mut response, provider);
        response
    }

    pub fn dispatch(
        &mut self,
        project: &mut Project,
        selected: Option<&ItemAddress>,
        clock: Clock,
        cfg: Configuration,
        event: Event<'_>,
    ) -> Result<InteractionResponse, String> {
        let (layout, response) = self.ensure(project, selected, clock, cfg)?;
        let mut output = InteractionResponse {
            response,
            history: None,
        };
        match event {
            Event::Pointer(event) => output
                .response
                .merge(self.pointer(project, layout, clock, cfg, event)),
            Event::Keyboard(event) => output.response.merge(self.keyboard(project, event)),
            Event::Touch(changes) => self.touch(project, layout, clock, cfg, changes, &mut output),
            Event::Transform(gesture) => output.response.merge(self.navigate(layout, cfg, gesture)),
        }
        Ok(output)
    }

    pub fn delete_selection(
        &mut self,
        project: &mut Project,
        clock: Clock,
    ) -> Result<PreviewResponse, String> {
        let Some(cfg) = self.last_configuration.filter(|_| self.is_idle()) else {
            return Ok(PreviewResponse::IGNORED);
        };
        let selected = self
            .selection_state
            .upgrade()
            .and_then(|state| selection_state::focused_video_address(&state, project));
        let (_, mut response) = self.ensure(project, selected.as_ref(), clock, cfg)?;
        let Some(p) = &mut self.provider else {
            return Ok(response);
        };
        let result = p.invoke(project, &self.expressions, true, |p, ctx, edits| {
            p.delete_selection(ctx, edits)
        });
        if result.edit.commits() {
            self.commit(project, clock.revision, "preview-keyboard");
        }
        self.finish_response(&mut response, result);
        Ok(response)
    }

    fn keyboard(&mut self, project: &mut Project, event: KeyboardEvent) -> PreviewResponse {
        let mut response = PreviewResponse::IGNORED;
        let escape = event.key == Key::Escape && event.state == KeyState::Pressed;
        if escape && self.selecting_text() && self.clear_text_selection() {
            response.merge(PreviewResponse::handled().redraw());
            return response;
        }
        if escape && self.guides.active() {
            response.merge(self.cancel_pointer(project));
            response.handled = true;
            return response;
        }
        if let Some(nav) = self.navigation.keyboard(event) {
            self.finish_response(&mut response, nav);
            return response;
        }
        if event.key == Key::Control
            && let Some(p) = &mut self.provider
        {
            let adjusted = p.provider.adjust(event.state == KeyState::Pressed);
            self.finish_response(&mut response, adjusted);
        }
        if escape {
            if self.sequence == PointerSequence::Active {
                response.merge(self.cancel_pointer(project));
                response.handled = true;
            } else if self.clear_text_selection() {
                response.merge(PreviewResponse::handled().redraw());
            }
        }
        response
    }

    fn navigate(
        &mut self,
        layout: Layout,
        cfg: Configuration,
        gesture: TransformGesture,
    ) -> PreviewResponse {
        if cfg.navigation_enabled
            && self
                .navigation
                .transform(layout.fit.content_rect, layout.bounds, gesture)
        {
            self.invalidate();
            PreviewResponse::handled().redraw()
        } else {
            PreviewResponse::IGNORED
        }
    }

    pub fn double_tap(&mut self, point: Vec2) -> bool {
        self.touch.double_tap(point)
    }

    pub fn touch_active(&self) -> bool {
        self.touch.active()
    }

    fn touch(
        &mut self,
        project: &mut Project,
        layout: Layout,
        clock: Clock,
        cfg: Configuration,
        changes: &[TouchChange],
        output: &mut InteractionResponse,
    ) {
        for action in self.touch.update(changes) {
            let event = match action {
                TouchAction::Press(p) => Some(PointerEvent::Begin(PointerInput::touch(p))),
                TouchAction::Move(p) => Some(
                    PointerInput::touch(p).event(shrimply_components_nori::input::TouchPhase::Move),
                ),
                TouchAction::Release(p) => Some(PointerEvent::End(PointerInput::touch(p))),
                TouchAction::Cancel(_) => {
                    output.response.merge(self.cancel_pointer(project));
                    None
                }
                TouchAction::History { redo } => {
                    output.response.merge(self.cancel_pointer(project));
                    output.history = Some(redo);
                    None
                }
                TouchAction::Transform(gesture) => {
                    output.response.merge(self.navigate(layout, cfg, gesture));
                    None
                }
            };
            if let Some(event) = event {
                output
                    .response
                    .merge(self.pointer(project, layout, clock, cfg, event));
            }
        }
    }

    fn cancel_pointer(&mut self, project: &mut Project) -> PreviewResponse {
        if self.synchronize_history() {
            return PreviewResponse::IGNORED.redraw();
        }
        let text = self.selecting_text();
        self.reset_pointer();
        self.context_invalidated = false;
        self.live_base_pending = false;
        let mut response = if let Some(mut p) = self.provider.take() {
            let mut r = p.invoke(project, &self.expressions, false, |p, ctx, e| {
                p.on_pointer(PointerEvent::Cancel, ctx, e)
            });
            r.edit.refresh |= std::mem::replace(&mut p.data.deferred_refresh, PreviewRefresh::NONE);
            r.edit = r.edit.canceled();
            self.retiring_provider = p.provider.base_frame_exclusion().is_some().then_some(p);
            r
        } else {
            PreviewResponse::IGNORED
        };
        if text {
            self.text.clear_selection();
            response.redraw = true;
        }
        response.redraw |= self.guides.cancel(&mut project.preview_guides);
        self.navigation.cancel();
        if self.cursor == Cursor::Text && response.cursor == CursorUpdate::Keep {
            response.cursor = CursorUpdate::Clear;
        }
        self.cursor = Cursor::Default;
        self.frame_pending |= response.redraw;
        response
    }

    pub fn cancel(&mut self, project: &mut Project) -> PreviewResponse {
        self.touch.cancel();
        self.cancel_pointer(project)
    }

    pub fn exclusion_update(&mut self) -> Option<Option<Uuid>> {
        let exclusion = self
            .provider
            .as_ref()
            .and_then(|p| p.provider.base_frame_exclusion());
        (exclusion != self.base_exclusion).then(|| {
            self.base_exclusion = exclusion;
            exclusion
        })
    }

    pub fn editing(&self) -> bool {
        self.sequence == PointerSequence::Active
            || self.live_base_pending
            || self.live_base_in_flight.is_some()
    }

    pub fn take_live_base_request(&mut self) -> bool {
        let ready = self.live_base_pending && self.live_base_in_flight.is_none();
        self.live_base_pending &= !ready;
        ready
    }

    pub fn live_base_requested(&mut self, revision: u64) {
        self.live_base_in_flight = Some(revision);
        if let Some(p) = self.provider.as_mut() {
            p.data.project_revision = revision;
        }
    }

    pub fn project_committed(&mut self, revision: u64) {
        self.history_revision = Some(shrimply_project_document::project::history_revision());
        if let Some(p) = self.provider.as_mut() {
            p.data.project_revision = revision;
            p.provider.on_project_committed(revision);
            self.context_invalidated = !p.provider.keeps_frame_until_base();
        }
    }

    /// Resolve the provider and viewport once, before requesting a video frame.
    pub fn prepare_frame<'a>(
        &'a mut self,
        project: &'a Project,
        selected: Option<&ItemAddress>,
        clock: Clock,
        cfg: Configuration,
        animating: &mut bool,
    ) -> Result<PreparedFrame<'a>, String> {
        self.guides.advance(cfg.guides_visible, animating);
        let prepared = self
            .resolve_selection(project, selected, cfg)
            .and_then(|selection| self.ensure_prepared(project, selection, clock, cfg));
        self.frame_pending = false;
        let layout = prepared?;
        Ok(PreparedFrame {
            surface: self,
            project,
            clock,
            cfg,
            layout,
        })
    }
}

pub struct PreparedFrame<'a> {
    surface: &'a mut Surface,
    project: &'a Project,
    clock: Clock,
    cfg: Configuration,
    pub layout: Layout,
}

impl PreparedFrame<'_> {
    pub fn text_layout(&self, item: &ItemAddress, text: &str) -> Option<PreviewTextLayout> {
        self.surface.text_item_layout(
            self.project,
            item,
            self.clock,
            self.layout.viewport,
            Some(text),
        )
    }
}

/// Video and interactive decorations share the same local coordinate space.
pub struct Preview<'a> {
    pub frame: PreparedFrame<'a>,
    pub video: Option<(&'a wgpu::TextureView, ImageSampling)>,
    pub captions: CaptionAppearance,
    pub shadow_size: u32,
    pub pixel_scale: f32,
}

impl<A> Component<A, ResolvedTheme> for Preview<'_> {
    fn draw(self, ui: &mut Frame<'_, A, ResolvedTheme>, bounds: Rect) {
        let PreparedFrame {
            surface,
            project,
            clock,
            cfg,
            layout,
        } = self.frame;
        let root = ui.painter;
        let painter = root.with_clip_rect(bounds);
        let canvas = painter.canvas();
        canvas.translate(bounds.min);
        let content_rect = layout.viewport.content_rect;
        draw_background(
            canvas,
            BackgroundAppearance {
                content_rect,
                clip_rect: layout.clip_rect,
                background: background_color(ui.theme.colors.window_bg, cfg.fullscreen),
                shadow_size: self.shadow_size,
                pixel_scale: self.pixel_scale,
            },
        );
        if let Some((view, sampling)) = self.video {
            painter
                .with_clip_rect(layout.clip_rect)
                .canvas()
                .image_view_premultiplied(ika_rect(content_rect), view, 1., sampling);
        }
        captions::draw_captions(
            canvas,
            project,
            surface.displayed_position(clock),
            self.captions,
        );
        if surface.guides.progress > 0.0 {
            guides::draw(
                canvas,
                &ui.theme.colors,
                &project.preview_guides,
                layout,
                &mut surface.guides,
                &mut ui.controls.animating,
            );
        }
        let controls = painter.with_clip_rect(layout.clip_rect);
        if let Some(retiring) = surface.retiring_provider.as_mut() {
            retiring.data.viewport = layout.viewport;
        }
        if let Some(provider) = surface
            .provider
            .iter_mut()
            .chain(surface.retiring_provider.iter_mut())
            .find(|p| p.provider.base_frame_exclusion() == surface.presented_base_exclusion)
        {
            shrimply_preview_provider_nori::controls::with_colors(&ui.theme.colors, || {
                provider.draw(controls.canvas(), &surface.expressions);
            });
        }
        if let Some(selection) = surface.recognized_text_mut(clock) {
            selection.set_window_origin(bounds.min);
            selection.sync_geometry(layout.clip_rect, layout.viewport);
            selection.draw(controls.canvas(), layout.viewport, cfg.text_selection_color);
        }
    }
}
