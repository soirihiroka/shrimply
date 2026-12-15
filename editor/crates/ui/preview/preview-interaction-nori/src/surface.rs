//! Toolkit-independent preview lifecycle, controls, guides, navigation, and GPU overlays.
use std::{
    any::Any,
    cell::RefCell,
    rc::{Rc, Weak},
};

use ika::draw::Corners;
use panko::Vec2;
use shrimply_components_nori::input::{TouchAction, TouchChange, TouchInput, TrackpadGesture};
pub use crate::provider::PreviewTextLayout;
pub use shrimply_paint_edit_nori::toolbar as paint_toolbar;
pub use shrimply_preview_provider_nori::canvas::{
    Appearance as BackgroundAppearance, draw_background,
};
pub use shrimply_preview_provider_nori::{
    Color, Cursor, CursorUpdate, Key, KeyState, KeyboardEvent, Modifiers, PointerButton,
    PointerEvent, PointerInput, PointerSample, PointerTool, PreviewCanvas, PreviewExtensionKey,
    PreviewRefresh, PreviewResponse, PreviewTarget, PreviewViewport, Rect,
};
use shrimply_project_document::project::{
    DEFAULT_PAINT_ERASER_SCALE, ItemAddress, PAINT_PREVIEW_STATE, PaintItem, PaintPreviewState,
    Project, Time, VideoItem, VideoItemContent, generated_item_time,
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
    pub snap_enabled: bool,
    pub snap_radius: f32,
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

/// Host events share the same preparation, provider and history routing.
pub enum Event<'a> {
    Pointer(PointerEvent<'a>),
    Keyboard(KeyboardEvent),
    Touch(&'a [TouchChange]),
    Trackpad(TrackpadGesture),
}

impl<'a> From<PointerEvent<'a>> for Event<'a> {
    fn from(event: PointerEvent<'a>) -> Self {
        Self::Pointer(event)
    }
}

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

struct PaintState(PaintPreviewState);

impl Default for PaintState {
    fn default() -> Self {
        Self(PaintPreviewState {
            eraser_scale: DEFAULT_PAINT_ERASER_SCALE,
            ..Default::default()
        })
    }
}

#[derive(Default)]
pub struct Surface {
    provider: Option<PreparedProvider>,
    retiring_provider: Option<PreparedProvider>,
    paint_state: PaintState,
    paint_tools: RefCell<paint_toolbar::Cache>,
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
    committed: bool,
    cursor: Cursor,
}

pub fn selected_paint(
    project: &Project,
    address: Option<ItemAddress>,
    position: Time,
) -> Option<(&VideoItem, &PaintItem, Time)> {
    let address = address?;
    let item = project.video_item(&address)?;
    let VideoItemContent::Paint(paint) = &item.content else {
        return None;
    };
    let time = project.timeline_time_to_sequence(&address.track(), position)?;
    Some((
        item,
        paint,
        generated_item_time(item, time).unwrap_or(Time::ZERO),
    ))
}

impl Surface {
    pub fn new(selection_state: &SharedSelectionState) -> Self {
        Self {
            selection_state: Rc::downgrade(selection_state),
            ..Self::default()
        }
    }

    pub fn extension<T: 'static>(&self, key: PreviewExtensionKey) -> Option<&T> {
        (key == PAINT_PREVIEW_STATE)
            .then(|| (&self.paint_state.0 as &dyn Any).downcast_ref())
            .flatten()
    }

    pub fn paint_toolbar(&self, paint: &PaintItem, time: Time) -> Rc<paint_toolbar::Presentation> {
        self.paint_tools
            .borrow_mut()
            .resolve(&self.paint_state.0, paint, time)
    }

    pub fn paint_toolbar_action(
        &mut self,
        paint: &PaintItem,
        action: paint_toolbar::Action,
        value: Option<f32>,
    ) -> Result<(), String> {
        self.synchronize_history();
        let result = paint_toolbar::apply(&mut self.paint_state.0, paint, action, value);
        self.invalidate();
        result
    }

    fn reset_pointer(&mut self) {
        self.sequence = PointerSequence::Idle;
        self.pointer_input = None;
        self.pointer_moved = false;
    }

    fn synchronize_history(&mut self) -> bool {
        let rev = shrimply_project_document::project::history_revision();
        let changed = self.history_revision.replace(rev).is_some_and(|b| b != rev);
        if changed {
            self.provider = None;
            self.retiring_provider = None;
            self.paint_state.0.focused = None;
            self.paint_state.0.selected.clear();
            self.paint_state.0.adjusting = false;
            self.reset_pointer();
            self.invalidate();
            self.live_base_pending = false;
            self.live_base_in_flight = None;
            self.guides = Guides::default();
            self.touch.cancel();
            self.navigation.cancel();
            self.committed = false;
            self.cursor = Cursor::Default;
        }
        changed
    }

    pub fn text_item_layout(
        &self,
        project: &Project,
        address: &ItemAddress,
        clock: Clock,
        cfg: Configuration,
        override_text: Option<&str>,
    ) -> Option<PreviewTextLayout> {
        let layout = self.layout(project, cfg);
        provider::text_item_layout(
            project,
            address,
            self.displayed_position(clock),
            layout.viewport,
            &self.audio,
            &self.expressions,
            override_text,
        )
    }

    pub fn layout(&self, project: &Project, cfg: Configuration) -> Layout {
        let (fit, bounds) = (
            guides::viewport(cfg, project.canvas_size),
            guides::bounds(cfg),
        );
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

    pub fn take_frame_pending(&mut self) -> bool {
        std::mem::take(&mut self.frame_pending)
    }
    pub fn frame_pending(&self) -> bool {
        self.frame_pending
    }
    pub fn take_committed(&mut self) -> bool {
        std::mem::take(&mut self.committed)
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
        self.synchronize_history();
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
        let Some((address, item)) = selected.and_then(|a| Some((a, project.video_item(a)?))) else {
            return Ok(None);
        };
        let target = self
            .focused
            .as_ref()
            .filter(|(owner, t)| owner == address && item.owns_preview_target(*t))
            .map_or_else(|| item.default_preview_target(), |(_, t)| *t);
        Ok(Some((address, target)))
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
                &self.paint_state.0,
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
        self.committed = true;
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
                self.pointer_moved |= self.pointer_input.zip(input).is_some_and(|(a, b)| {
                    a.sample != b.sample || samples.iter().any(|&s| a.sample != strip_time(s))
                });
                self.pointer_input = input;
            }
            _ => {}
        }
        let terminal = matches!(event, PointerEvent::End(_) | PointerEvent::Cancel);
        response.merge(prepared.pointer(
            project,
            &mut self.paint_state.0,
            &self.expressions,
            snap,
            event,
        ));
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
        selected: Option<&ItemAddress>,
        clock: Clock,
        cfg: Configuration,
        event: PointerEvent<'_>,
    ) -> Result<PreviewResponse, String> {
        let (layout, mut response) = self.ensure(project, selected, clock, cfg)?;
        if let Some(nav) = self.navigation.pointer(
            layout.fit.content_rect,
            layout.bounds,
            event,
            cfg.navigation_enabled,
            self.sequence != PointerSequence::Idle || self.guides.active(),
        ) {
            self.context_invalidated |= nav.redraw;
            self.finish_response(&mut response, nav);
            return Ok(response);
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
            return Ok(response);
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
            return Ok(response);
        }
        if let PointerEvent::Begin(input) = event
            && input.button == PointerButton::Secondary
            && self.sequence == PointerSequence::Idle
            && self.text_at(clock, layout, input.sample.position)
        {
            return Ok(response);
        }
        if let Some(text) = self.text_pointer(clock, layout, event) {
            self.finish_response(&mut response, text);
            return Ok(response);
        }
        if let PointerEvent::Begin(input) = event
            && !layout.clip_rect.contains(input.sample.position)
        {
            return Ok(response);
        }
        let snap = cfg
            .snap_enabled
            .then_some((cfg.snap_radius, cfg.guides_visible));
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
        Ok(response)
    }

    pub fn dispatch(
        &mut self,
        project: &mut Project,
        selected: Option<&ItemAddress>,
        clock: Clock,
        cfg: Configuration,
        event: Event<'_>,
    ) -> Result<InteractionResponse, String> {
        let response = match event {
            Event::Pointer(e) => self.pointer(project, selected, clock, cfg, e)?,
            Event::Keyboard(e) => self.keyboard(project, selected, clock, cfg, e)?,
            Event::Touch(changes) => return self.touch(project, selected, clock, cfg, changes),
            Event::Trackpad(g) => {
                self.navigate(project, cfg, g.pointer, g.pointer + g.pan, g.scale as f32)
            }
        };
        Ok(InteractionResponse {
            response,
            history: None,
        })
    }

    fn keyboard(
        &mut self,
        project: &mut Project,
        selected: Option<&ItemAddress>,
        clock: Clock,
        cfg: Configuration,
        event: KeyboardEvent,
    ) -> Result<PreviewResponse, String> {
        let (_, mut response) = self.ensure(project, selected, clock, cfg)?;
        let escape = event.key == Key::Escape && event.state == KeyState::Pressed;
        if escape && self.selecting_text() && self.clear_text_selection() {
            response.merge(PreviewResponse::handled().redraw());
            return Ok(response);
        }
        if escape && self.guides.active() {
            response.merge(self.cancel_pointer(project));
            response.handled = true;
            return Ok(response);
        }
        if let Some(nav) = self.navigation.keyboard(event) {
            self.finish_response(&mut response, nav);
            return Ok(response);
        }
        let kb = self
            .provider
            .as_mut()
            .map_or(PreviewResponse::IGNORED, |p| {
                p.invoke(
                    project,
                    &mut self.paint_state.0,
                    &self.expressions,
                    true,
                    |p, ctx, e| p.on_keyboard(event, ctx, e),
                )
            });
        if kb.edit.commits() {
            self.commit(project, clock.revision, "preview-keyboard");
        }
        self.finish_response(&mut response, kb);
        if escape && !kb.handled {
            if self.sequence == PointerSequence::Active {
                response.merge(self.cancel_pointer(project));
                response.handled = true;
            } else if self.clear_text_selection() {
                response.merge(PreviewResponse::handled().redraw());
            }
        }
        Ok(response)
    }

    fn navigate(
        &mut self,
        project: &Project,
        cfg: Configuration,
        previous_center: Vec2,
        center: Vec2,
        scale: f32,
    ) -> PreviewResponse {
        if cfg.navigation_enabled
            && self.navigation.transform(
                guides::viewport(cfg, project.canvas_size).content_rect,
                guides::bounds(cfg),
                previous_center,
                center,
                scale,
            )
        {
            self.invalidate();
            PreviewResponse::handled().redraw()
        } else {
            PreviewResponse::IGNORED
        }
    }

    fn touch(
        &mut self,
        project: &mut Project,
        selected: Option<&ItemAddress>,
        clock: Clock,
        cfg: Configuration,
        changes: &[TouchChange],
    ) -> Result<InteractionResponse, String> {
        self.synchronize_history();
        let mut output = InteractionResponse::default();
        let (layout, prep) = self.ensure(project, selected, clock, cfg)?;
        output.response.merge(prep);
        let touch_input = |position| PointerInput {
            sample: PointerSample {
                position,
                ..Default::default()
            },
            tool: PointerTool::Touch,
            ..Default::default()
        };
        for action in self.touch.update(changes) {
            let event = match action {
                TouchAction::Press(p) => Some(PointerEvent::Begin(touch_input(p))),
                TouchAction::Move(p) => Some(PointerEvent::Samples {
                    input: touch_input(p),
                    samples: &[],
                }),
                TouchAction::Release(p) => Some(PointerEvent::End(touch_input(p))),
                TouchAction::Cancel(_) => {
                    output.response.merge(self.cancel_pointer(project));
                    None
                }
                TouchAction::History { redo } => {
                    output.response.merge(self.cancel_pointer(project));
                    output.history = Some(redo);
                    None
                }
                TouchAction::Transform {
                    previous_center,
                    center,
                    scale,
                } => {
                    output.response.merge(self.navigate(
                        project,
                        cfg,
                        previous_center,
                        center,
                        scale,
                    ));
                    None
                }
            };
            if let Some(event) = event {
                output
                    .response
                    .merge(self.pointer(project, selected, clock, cfg, event)?);
            }
        }
        Ok(output)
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
            let mut r = p.invoke(
                project,
                &mut self.paint_state.0,
                &self.expressions,
                false,
                |p, ctx, e| p.on_cancel(ctx, e),
            );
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

    #[allow(clippy::too_many_arguments)]
    pub fn draw_overlay(
        &mut self,
        canvas: &PreviewCanvas,
        project: &Project,
        selected: Option<&ItemAddress>,
        clock: Clock,
        cfg: Configuration,
        captions: CaptionAppearance,
        caption_split_hover: Option<(&ItemAddress, Vec2)>,
        after_controls: impl FnOnce(&PreviewCanvas),
    ) -> Result<(), String> {
        let selection = self.resolve_selection(project, selected, cfg)?;
        let layout = self.ensure_prepared(project, selection, clock, cfg)?;
        let accent = shrimply_preview_provider_nori::selection_color();
        captions::draw_captions(
            canvas,
            project,
            self.displayed_position(clock),
            captions,
            caption_split_hover.map(|(a, p)| (a, p, accent)),
        );
        if cfg.guides_visible {
            guides::draw(
                canvas,
                &project.preview_guides,
                layout.viewport,
                layout.surface_rect,
            );
        }
        canvas.save();
        canvas.clip_rect(
            shrimply_preview_provider_nori::drawing::path_rect(layout.clip_rect),
            Corners::Round(0.0),
        );
        if let Some(retiring) = self.retiring_provider.as_mut() {
            retiring.data.viewport = layout.viewport;
        }
        if let Some(p) = self
            .provider
            .iter_mut()
            .chain(self.retiring_provider.iter_mut())
            .find(|p| p.provider.base_frame_exclusion() == self.presented_base_exclusion)
        {
            p.draw(canvas, &self.expressions, &self.paint_state.0);
        }
        if let Some(selection) = self.recognized_text_mut(clock) {
            selection.sync_geometry(layout.clip_rect, layout.viewport);
            selection.draw(canvas, layout.viewport, cfg.text_selection_color);
        }
        after_controls(canvas);
        canvas.restore();
        Ok(())
    }
}
