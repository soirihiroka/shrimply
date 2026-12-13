//! Toolkit-independent preview lifecycle, controls, guides, navigation, and GPU overlays.
use std::{
    any::Any,
    cell::RefCell,
    rc::{Rc, Weak},
};

use ika::draw::Corners;
use panko::Vec2;
use shrimply_components_nori::input::{TouchAction, TouchChange, TouchInput};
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
    DEFAULT_PAINT_ERASER_SCALE, ItemAddress, PAINT_PREVIEW_STATE, PaintPreviewState, Project, Time,
};
use shrimply_project_evaluation::{FrameAudioAnalysis, TransformExpressionCache};
use shrimply_timeline_edit::selection_state::{self, SelectionState, SharedSelectionState};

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

impl Configuration {
    fn fit(self, project: &Project) -> PreviewViewport {
        guides::viewport(
            self.size.round().as_ivec2(),
            project.canvas_size,
            self.padding,
            self.guides_visible,
            self.fullscreen,
        )
    }

    fn bounds(self) -> Rect {
        guides::bounds(
            self.size,
            self.padding,
            self.guides_visible,
            self.fullscreen,
        )
    }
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
    use ika::gpu::canvas::ImageSampling;
    use shrimply_preferences_core::{PreviewDownsampleMethod, PreviewUpsampleMethod};
    let smaller = content_size.x * pixel_scale < source_size[0] as f32
        || content_size.y * pixel_scale < source_size[1] as f32;
    if smaller {
        match downsample {
            PreviewDownsampleMethod::Nearest => ImageSampling::Nearest,
            PreviewDownsampleMethod::Bilinear => ImageSampling::Linear,
            PreviewDownsampleMethod::Trilinear => ImageSampling::Trilinear,
        }
    } else {
        match upsample {
            PreviewUpsampleMethod::Nearest => ImageSampling::Nearest,
            PreviewUpsampleMethod::Bilinear => ImageSampling::Linear,
        }
    }
}

/// Host events share the same preparation, provider and history routing.
pub enum Event<'a> {
    Pointer(PointerEvent<'a>),
    Keyboard(KeyboardEvent),
    Touch(&'a [TouchChange]),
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

pub struct Surface {
    provider: Option<PreparedProvider>,
    retiring_provider: Option<PreparedProvider>,
    paint_state: PaintPreviewState,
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
    base_exclusion: Option<uuid::Uuid>,
    presented_base_exclusion: Option<uuid::Uuid>,
    history_revision: Option<u64>,
    pointer_input: Option<PointerInput>,
    pointer_moved: bool,
    committed: bool,
    cursor: Cursor,
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            provider: None,
            retiring_provider: None,
            paint_state: PaintPreviewState {
                eraser_scale: DEFAULT_PAINT_ERASER_SCALE,
                ..Default::default()
            },
            paint_tools: RefCell::default(),
            text: crate::ocr::State::default(),
            selection_state: Weak::new(),
            expressions: RefCell::default(),
            audio: FrameAudioAnalysis::default(),
            presented: None,
            focused: None,
            guides: Guides::default(),
            touch: TouchInput::default(),
            navigation: Navigation::default(),
            last_selection: None,
            last_configuration: None,
            sequence: PointerSequence::Idle,
            context_invalidated: false,
            frame_pending: false,
            live_base_pending: false,
            live_base_in_flight: None,
            base_exclusion: None,
            presented_base_exclusion: None,
            history_revision: None,
            pointer_input: None,
            pointer_moved: false,
            committed: false,
            cursor: Cursor::Default,
        }
    }
}

pub fn selected_paint(
    project: &Project,
    address: Option<ItemAddress>,
    position: Time,
) -> Option<(
    &shrimply_project_document::project::VideoItem,
    &shrimply_project_document::project::PaintItem,
    Time,
)> {
    use shrimply_project_document::project::{VideoItemContent, generated_item_time};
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

fn same_selection(
    cached: Option<&(ItemAddress, PreviewTarget)>,
    current: Option<(&ItemAddress, PreviewTarget)>,
) -> bool {
    match (cached, current) {
        (Some((a, t1)), Some((b, t2))) => a == b && *t1 == t2,
        (None, None) => true,
        _ => false,
    }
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
            .then(|| (&self.paint_state as &dyn Any).downcast_ref())
            .flatten()
    }

    pub fn paint_toolbar(
        &self,
        paint: &shrimply_project_document::project::PaintItem,
        time: Time,
    ) -> Rc<paint_toolbar::Presentation> {
        self.paint_tools
            .borrow_mut()
            .resolve(&self.paint_state, paint, time)
    }

    pub fn paint_toolbar_action(
        &mut self,
        paint: &shrimply_project_document::project::PaintItem,
        action: paint_toolbar::Action,
        value: Option<f32>,
    ) -> Result<(), String> {
        self.synchronize_history();
        let result = paint_toolbar::apply(&mut self.paint_state, paint, action, value);
        self.frame_pending = true;
        self.context_invalidated = true;
        result
    }

    fn reset_pointer(&mut self) {
        self.sequence = PointerSequence::Idle;
        self.pointer_input = None;
        self.pointer_moved = false;
    }

    fn synchronize_history(&mut self) -> bool {
        let revision = shrimply_project_document::project::history_revision();
        let changed = self
            .history_revision
            .replace(revision)
            .is_some_and(|before| before != revision);
        if changed {
            self.provider = None;
            self.retiring_provider = None;
            self.paint_state.focused = None;
            self.paint_state.selected.clear();
            self.paint_state.adjusting = false;
            self.reset_pointer();
            self.context_invalidated = true;
            self.frame_pending = true;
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

    pub fn layout(&self, project: &Project, configuration: Configuration) -> Layout {
        let fit = configuration.fit(project);
        let bounds = configuration.bounds();
        Layout {
            fit,
            bounds,
            viewport: self.navigation.viewport(fit, bounds),
            clip_rect: self.navigation.clip_rect(bounds, configuration.size),
            surface_rect: Rect::from_min_size(Vec2::ZERO, configuration.size),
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

    pub fn is_idle(&self) -> bool {
        self.sequence == PointerSequence::Idle && !self.guides.active() && !self.navigation.active()
    }

    pub fn cursor(&self) -> Cursor {
        if self.navigation.active() {
            return Cursor::Grabbing;
        }
        self.guides.cursor().unwrap_or(self.cursor)
    }

    pub fn presented(
        &mut self,
        revision: u64,
        position: Time,
        exclusion: Option<uuid::Uuid>,
        audio: &FrameAudioAnalysis,
    ) -> bool {
        self.synchronize_history();
        let overlay_changed = self.provider.is_some() || self.retiring_provider.is_some();
        if exclusion != self.base_exclusion {
            return false;
        }
        self.presented_base_exclusion = exclusion;
        self.retiring_provider = None;
        if self
            .live_base_in_flight
            .is_some_and(|requested| revision >= requested)
        {
            self.live_base_in_flight = None;
        }
        if let Some(provider) = self.provider.as_mut() {
            provider.provider.on_base_frame_presented(revision);
            self.context_invalidated |=
                self.sequence == PointerSequence::Idle && revision >= provider.project_revision;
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
                .filter(|(presented, _)| *presented == clock.revision)
                .map_or(clock.position, |(_, position)| position)
        } else {
            clock.position
        }
    }

    fn resolve_selection<'a>(
        &mut self,
        project: &Project,
        selected: Option<&'a ItemAddress>,
        configuration: Configuration,
    ) -> Result<Option<(&'a ItemAddress, PreviewTarget)>, String> {
        self.synchronize_history();
        if !configuration.size.is_finite() || configuration.size.min_element() <= 0.0 {
            return Err("Preview surface is empty".into());
        }
        if self
            .focused
            .as_ref()
            .is_some_and(|(address, _)| Some(address) != selected)
        {
            self.focused = None;
        }
        let Some(address) = selected else {
            return Ok(None);
        };
        let Some(item) = project.video_item(address) else {
            return Ok(None);
        };
        let target = self
            .focused
            .as_ref()
            .filter(|(owner, target)| owner == address && item.owns_preview_target(*target))
            .map_or_else(|| item.default_preview_target(), |(_, target)| *target);
        Ok(Some((address, target)))
    }

    fn ensure_prepared(
        &mut self,
        project: &Project,
        selection: Option<(&ItemAddress, PreviewTarget)>,
        clock: Clock,
        configuration: Configuration,
    ) -> Result<Layout, String> {
        self.sync_text_selection();
        if !configuration.navigation_enabled {
            self.navigation.reset();
        }
        if !same_selection(self.last_selection.as_ref(), selection) {
            self.last_selection = selection.map(|(a, t)| (a.clone(), t));
        }
        self.last_configuration = Some(configuration);
        let layout = self.layout(project, configuration);
        if self.sequence != PointerSequence::Idle {
            return Ok(layout);
        }
        let position = self.displayed_position(clock);
        let stale = self.context_invalidated
            || self.provider.as_ref().is_some_and(|prepared| {
                !prepared.audio_analysis.same_frame(&self.audio)
                    || selection != Some((&prepared.item, prepared.target))
                    || prepared.project_revision != clock.revision
                    || prepared.timeline_position != position
                    || prepared.viewport != layout.viewport
                    || project.video_item(&prepared.item).is_some_and(|item| {
                        item.is_live()
                            && prepared.source_bounds.get(&item.id)
                                != Some(&provider::item_source_bounds(project, item))
                    })
            });
        if stale {
            if let Some(provider) = self.provider.take()
                && provider.provider.base_frame_exclusion().is_some()
                && provider.provider.base_frame_exclusion() == self.presented_base_exclusion
            {
                self.retiring_provider = Some(provider);
            }
            self.context_invalidated = false;
        }
        if self.provider.is_none()
            && let Some((address, target)) = selection
            && let Some(provider) = provider::prepare_target(
                project,
                address,
                target,
                position,
                clock.revision,
                layout.viewport,
                self.audio.for_preparation(),
                &self.expressions,
                &self.paint_state,
            )?
        {
            self.frame_pending = true;
            self.provider = Some(provider);
        }
        Ok(layout)
    }

    fn ensure(
        &mut self,
        project: &mut Project,
        selected: Option<&ItemAddress>,
        clock: Clock,
        configuration: Configuration,
    ) -> Result<(Layout, PreviewResponse), String> {
        let selection = self.resolve_selection(project, selected, configuration)?;
        let changed = self.last_configuration.is_some_and(|last| {
            last != configuration || !same_selection(self.last_selection.as_ref(), selection)
        });
        let response = if changed && self.sequence != PointerSequence::Idle {
            self.cancel_pointer(project)
        } else {
            PreviewResponse::IGNORED
        };
        let layout = self.ensure_prepared(project, selection, clock, configuration)?;
        Ok((layout, response))
    }

    fn apply_cursor(&mut self, update: CursorUpdate) {
        match update {
            CursorUpdate::Keep => {}
            CursorUpdate::Set(cursor) => self.cursor = cursor,
            CursorUpdate::Clear => self.cursor = Cursor::Default,
        }
    }

    fn finish_response(&mut self, total: &mut PreviewResponse, part: PreviewResponse) {
        self.frame_pending |= part.redraw;
        self.apply_cursor(part.cursor);
        total.merge(part);
    }

    fn commit(&mut self, project: &Project, revision: u64, name: &'static str) {
        shrimply_project_document::project::commit_edit(project, name);
        self.project_committed(revision);
        self.committed = true;
    }

    fn accepts_pointer(&mut self, event: PointerEvent<'_>) -> bool {
        match event {
            PointerEvent::Begin(_) if self.sequence != PointerSequence::Idle => false,
            PointerEvent::Samples { .. } if self.sequence != PointerSequence::Active => false,
            PointerEvent::End(_) | PointerEvent::Cancel
                if self.sequence == PointerSequence::Suppressed =>
            {
                self.sequence = PointerSequence::Idle;
                if self.context_invalidated {
                    self.provider = None;
                    self.context_invalidated = false;
                }
                false
            }
            PointerEvent::End(_) | PointerEvent::Cancel => self.sequence == PointerSequence::Active,
            _ => true,
        }
    }

    fn provider_pointer(
        &mut self,
        project: &mut Project,
        snap: Option<(f32, bool)>,
        event: PointerEvent<'_>,
    ) -> PreviewResponse {
        if !self.accepts_pointer(event) {
            return PreviewResponse::IGNORED;
        }
        let input = match event {
            PointerEvent::Begin(mut input)
            | PointerEvent::Samples { mut input, .. }
            | PointerEvent::End(mut input) => {
                input.sample.time_millis = 0;
                Some(input)
            }
            _ => None,
        };
        let mut response = PreviewResponse::IGNORED;
        if let PointerEvent::End(final_input) = event
            && (self.pointer_moved
                || final_input.tool != PointerTool::Touch
                    && self
                        .pointer_input
                        .zip(input)
                        .is_some_and(|(before, after)| before.sample != after.sample))
            && self.pointer_input != input
        {
            response = self.provider_pointer(
                project,
                snap,
                PointerEvent::Samples {
                    input: final_input,
                    samples: std::slice::from_ref(&final_input.sample),
                },
            );
        }
        let Some(prepared) = self.provider.as_mut() else {
            return PreviewResponse::IGNORED;
        };
        if matches!(event, PointerEvent::Begin(_)) {
            self.sequence = PointerSequence::Active;
            self.pointer_input = input;
            self.pointer_moved = false;
            self.live_base_pending = false;
            self.live_base_in_flight = None;
        } else if let PointerEvent::Samples { samples, .. } = event {
            self.pointer_moved |= self
                .pointer_input
                .zip(input)
                .is_some_and(|(before, after)| {
                    before.sample != after.sample
                        || samples.iter().any(|sample| {
                            let mut sample = *sample;
                            sample.time_millis = 0;
                            before.sample != sample
                        })
                });
            self.pointer_input = input;
        }
        let terminal = matches!(event, PointerEvent::End(_) | PointerEvent::Cancel);
        response.merge(prepared.pointer(
            project,
            &mut self.paint_state,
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
        if terminal || matches!(event, PointerEvent::Begin(_)) && !response.handled {
            self.reset_pointer();
        }
        response
    }

    fn pointer(
        &mut self,
        project: &mut Project,
        selected: Option<&ItemAddress>,
        clock: Clock,
        configuration: Configuration,
        event: PointerEvent<'_>,
    ) -> Result<PreviewResponse, String> {
        let (layout, mut response) = self.ensure(project, selected, clock, configuration)?;
        if let Some(navigation) = self.navigation.pointer(
            layout.fit.content_rect,
            layout.bounds,
            event,
            configuration.navigation_enabled,
            self.sequence != PointerSequence::Idle || self.guides.active(),
        ) {
            self.context_invalidated |= navigation.redraw;
            self.finish_response(&mut response, navigation);
            return Ok(response);
        }
        if matches!(event, PointerEvent::Leave) {
            self.guides.leave();
            self.cursor = Cursor::Default;
            let mut leave = if self.sequence == PointerSequence::Idle {
                self.provider_pointer(project, None, PointerEvent::Leave)
            } else {
                PreviewResponse::IGNORED
            };
            leave.cursor = CursorUpdate::Clear;
            response.merge(leave);
            return Ok(response);
        }
        let was_guide_cursor = self.guides.cursor().is_some();
        if let Some((guide, committed)) = self.guides.pointer(
            &mut project.preview_guides,
            layout.viewport,
            configuration.guides_visible,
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
            self.finish_response(&mut response, guide);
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
        let snap = configuration
            .snap_enabled
            .then_some((configuration.snap_radius, configuration.guides_visible));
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
        configuration: Configuration,
        event: Event<'_>,
    ) -> Result<InteractionResponse, String> {
        let response = match event {
            Event::Pointer(pointer) => {
                self.pointer(project, selected, clock, configuration, pointer)?
            }
            Event::Keyboard(key) => self.keyboard(project, selected, clock, configuration, key)?,
            Event::Touch(changes) => {
                return self.touch(project, selected, clock, configuration, changes);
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
        configuration: Configuration,
        event: KeyboardEvent,
    ) -> Result<PreviewResponse, String> {
        let (_, mut response) = self.ensure(project, selected, clock, configuration)?;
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
        if let Some(navigation) = self.navigation.keyboard(event) {
            self.finish_response(&mut response, navigation);
            return Ok(response);
        }
        let keyboard = if let Some(prepared) = self.provider.as_mut() {
            prepared.keyboard(project, &mut self.paint_state, &self.expressions, event)
        } else {
            PreviewResponse::IGNORED
        };
        if keyboard.edit.commits() {
            self.commit(project, clock.revision, "preview-keyboard");
        }
        self.finish_response(&mut response, keyboard);
        if escape && !keyboard.handled {
            if self.sequence == PointerSequence::Active {
                response.merge(self.cancel_pointer(project));
                response.handled = true;
            } else if self.clear_text_selection() {
                response.merge(PreviewResponse::handled().redraw());
            }
        }
        Ok(response)
    }

    fn touch(
        &mut self,
        project: &mut Project,
        selected: Option<&ItemAddress>,
        clock: Clock,
        configuration: Configuration,
        changes: &[TouchChange],
    ) -> Result<InteractionResponse, String> {
        self.synchronize_history();
        let mut output = InteractionResponse::default();
        for action in self.touch.update(changes) {
            let pointer = |position| PointerInput {
                sample: PointerSample {
                    position,
                    ..Default::default()
                },
                tool: PointerTool::Touch,
                ..Default::default()
            };
            let event = match action {
                TouchAction::Press(point) => Some(PointerEvent::Begin(pointer(point))),
                TouchAction::Move(point) => Some(PointerEvent::Samples {
                    input: pointer(point),
                    samples: &[],
                }),
                TouchAction::Release(point) => Some(PointerEvent::End(pointer(point))),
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
                    if configuration.navigation_enabled
                        && self.navigation.transform(
                            configuration.fit(project).content_rect,
                            configuration.bounds(),
                            previous_center,
                            center,
                            scale,
                        )
                    {
                        self.invalidate();
                        output.response.redraw = true;
                    }
                    None
                }
            };
            if let Some(event) = event {
                output.response.merge(self.pointer(
                    project,
                    selected,
                    clock,
                    configuration,
                    event,
                )?);
            }
        }
        Ok(output)
    }

    fn cancel_pointer(&mut self, project: &mut Project) -> PreviewResponse {
        let text = self.selecting_text();
        self.reset_pointer();
        self.context_invalidated = false;
        self.live_base_pending = false;
        let mut response = if let Some(mut prepared) = self.provider.take() {
            let r = prepared.cancel(project, &mut self.paint_state, &self.expressions);
            self.retiring_provider = prepared
                .provider
                .base_frame_exclusion()
                .is_some()
                .then_some(prepared);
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
        self.synchronize_history();
        self.touch.cancel();
        self.cancel_pointer(project)
    }

    pub fn exclusion_update(&mut self) -> Option<Option<uuid::Uuid>> {
        let exclusion = self
            .provider
            .as_ref()
            .and_then(|provider| provider.provider.base_frame_exclusion());
        if exclusion == self.base_exclusion {
            return None;
        }
        self.base_exclusion = exclusion;
        Some(exclusion)
    }

    pub fn take_committed(&mut self) -> bool {
        std::mem::take(&mut self.committed)
    }

    pub fn editing(&self) -> bool {
        self.sequence == PointerSequence::Active
            || self.live_base_pending
            || self.live_base_in_flight.is_some()
    }

    pub fn take_live_base_request(&mut self) -> bool {
        if self.live_base_pending && self.live_base_in_flight.is_none() {
            self.live_base_pending = false;
            true
        } else {
            false
        }
    }

    pub fn live_base_requested(&mut self, revision: u64) {
        self.live_base_in_flight = Some(revision);
        if let Some(provider) = self.provider.as_mut() {
            provider.project_revision = revision;
        }
    }

    pub fn project_committed(&mut self, revision: u64) {
        self.history_revision = Some(shrimply_project_document::project::history_revision());
        if let Some(provider) = self.provider.as_mut() {
            provider.project_revision = revision;
            provider.provider.on_project_committed(revision);
            self.context_invalidated = !provider.provider.keeps_frame_until_base();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_overlay(
        &mut self,
        canvas: &PreviewCanvas,
        project: &Project,
        selected: Option<&ItemAddress>,
        clock: Clock,
        configuration: Configuration,
        captions: CaptionAppearance,
        caption_split_hover: Option<(&ItemAddress, Vec2)>,
        after_controls: impl FnOnce(&PreviewCanvas),
    ) -> Result<(), String> {
        let selection = self.resolve_selection(project, selected, configuration)?;
        let layout = self.ensure_prepared(project, selection, clock, configuration)?;
        let accent = shrimply_preview_provider_nori::selection_color();
        captions::draw_captions(
            canvas,
            project,
            self.displayed_position(clock),
            captions,
            caption_split_hover.map(|(address, point)| (address, point, accent)),
        );
        if configuration.guides_visible {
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
            retiring.viewport = layout.viewport;
        }
        if let Some(prepared) = self
            .provider
            .iter_mut()
            .chain(self.retiring_provider.iter_mut())
            .find(|prepared| {
                prepared.provider.base_frame_exclusion() == self.presented_base_exclusion
            })
        {
            prepared.draw(canvas, &self.expressions, &self.paint_state);
        }
        if let Some(selection) = self.recognized_text(clock) {
            selection.draw(canvas, layout.viewport, configuration.text_selection_color);
        }
        after_controls(canvas);
        canvas.restore();
        Ok(())
    }
}
