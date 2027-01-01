use super::*;

pub fn target_mut<T: 'static>(edits: &mut dyn PreviewEditSink, target: PreviewTarget) -> &mut T {
    edits
        .target_mut(target)
        .downcast_mut::<T>()
        .expect("preview target has the wrong type")
}

pub fn edit_response(changed: bool, commit: bool) -> PreviewResponse {
    if !changed {
        return PreviewResponse::handled();
    }
    let refresh = PreviewRefresh::PREVIEW | PreviewRefresh::INSPECTOR;
    PreviewResponse::edited(if commit {
        PreviewEditOutcome::committed(refresh)
    } else {
        PreviewEditOutcome::live(refresh)
    })
}

/// The geometry and edits specific to a preview control. Capture, undo and
/// commit belong to the provider, including changes across multiple samples.
pub trait DragPreview {
    type Target: Clone + 'static;
    type Drag;

    fn draw(
        &mut self,
        painter: &PreviewCanvas,
        context: &dyn PreviewContext,
        drag: Option<&Self::Drag>,
    );

    fn hit(
        &self,
        _input: PointerInput,
        _context: &dyn PreviewContext,
    ) -> Option<(Self::Drag, Cursor)> {
        None
    }

    fn hover(
        &mut self,
        input: PointerInput,
        context: &dyn PreviewContext,
    ) -> (Option<Cursor>, bool) {
        (self.hit(input, context).map(|(_, cursor)| cursor), false)
    }

    fn leave(&mut self) -> bool {
        false
    }

    fn begin(
        &mut self,
        input: PointerInput,
        context: &dyn PreviewContext,
    ) -> Option<(Self::Drag, Cursor, bool)> {
        let (state, cursor) = self.hit(input, context)?;
        let cursor = if cursor == Cursor::Grab {
            Cursor::Grabbing
        } else {
            cursor
        };
        Some((state, cursor, false))
    }

    /// When a click and a drag share a region, defer the click until release.
    fn click(_state: &Self::Drag) -> Option<&Click<Self::Target>> {
        None
    }

    fn drag(
        &mut self,
        drag: &PointerDrag<Self::Drag>,
        modifiers: Modifiers,
        context: &dyn PreviewContext,
        target: PreviewTarget,
        edits: &mut dyn PreviewEditSink,
    ) -> bool;

    /// A missing release position means the edit was canceled.
    fn finish(
        &mut self,
        _drag: Self::Drag,
        _end: Option<Vec2>,
        _context: &dyn PreviewContext,
    ) -> CursorUpdate {
        CursorUpdate::Clear
    }
}

pub struct DragProvider<P: DragPreview> {
    target: PreviewTarget,
    handler: P,
    pointer: PointerState<P::Drag>,
    rollback: Option<P::Target>,
    changed: bool,
}

impl<P: DragPreview> DragProvider<P> {
    pub fn new(target: PreviewTarget, handler: P) -> Self {
        Self {
            target,
            handler,
            pointer: PointerState::default(),
            rollback: None,
            changed: false,
        }
    }
}

impl<P: DragPreview> PreviewProvider for DragProvider<P> {
    fn on_draw(&mut self, painter: &PreviewCanvas, context: &dyn PreviewContext) {
        self.handler.draw(
            painter,
            context,
            self.pointer.drag().map(|drag| &drag.state),
        );
    }

    fn on_pointer(
        &mut self,
        event: PointerEvent<'_>,
        context: &dyn PreviewContext,
        edits: &mut dyn PreviewEditSink,
    ) -> PreviewResponse {
        match event {
            PointerEvent::Hover(input) => {
                let (cursor, redraw) = self.handler.hover(input, context);
                PreviewResponse {
                    handled: cursor.is_some(),
                    redraw,
                    cursor: cursor.map_or(CursorUpdate::Clear, CursorUpdate::Set),
                    ..PreviewResponse::IGNORED
                }
            }
            PointerEvent::Leave => PreviewResponse {
                redraw: self.handler.leave(),
                cursor: CursorUpdate::Clear,
                ..PreviewResponse::IGNORED
            },
            PointerEvent::Begin(input) if !self.pointer.any_down() => {
                let Some((state, cursor, redraw)) = self.handler.begin(input, context) else {
                    return PreviewResponse::IGNORED;
                };
                let threshold = if let Some(click) = P::click(&state) {
                    if click.immediate {
                        return edit_response(
                            (click.run)(
                                target_mut(edits, self.target),
                                context.timeline_position(),
                            ),
                            true,
                        );
                    }
                    math::PREVIEW_DRAG_THRESHOLD
                } else {
                    0.
                };
                self.pointer.begin_drag(input, threshold, state);
                PreviewResponse {
                    redraw,
                    cursor: CursorUpdate::Set(cursor),
                    ..PreviewResponse::handled()
                }
            }
            PointerEvent::Samples { input, samples } => {
                self.pointer.move_to(input, samples);
                let Some(drag) = self.pointer.drag() else {
                    return PreviewResponse::IGNORED;
                };
                if !drag.moved && drag.threshold > 0. {
                    return PreviewResponse::handled();
                }
                self.rollback
                    .get_or_insert_with(|| target_mut::<P::Target>(edits, self.target).clone());
                let changed = self
                    .handler
                    .drag(drag, input.modifiers, context, self.target, edits);
                self.changed |= changed;
                edit_response(changed, false).redraw()
            }
            PointerEvent::End(_) | PointerEvent::Cancel => {
                let previous = (self.pointer.position, self.pointer.modifiers);
                let (drag, end) = if let PointerEvent::End(input) = event {
                    (self.pointer.end_drag(input), Some(input.sample.position))
                } else {
                    (self.pointer.cancel(), None)
                };
                let Some(drag) = drag else {
                    return PreviewResponse::IGNORED;
                };
                let mut changed = std::mem::take(&mut self.changed);
                if let PointerEvent::End(input) = event {
                    // A release can carry a final position with no preceding motion event.
                    if drag.moved {
                        if previous != (end, input.modifiers) {
                            changed |= self.handler.drag(
                                &drag,
                                input.modifiers,
                                context,
                                self.target,
                                edits,
                            );
                        }
                    } else if let Some(click) = P::click(&drag.state) {
                        changed = (click.run)(
                            target_mut(edits, self.target),
                            context.timeline_position(),
                        );
                    }
                }
                let rollback = self.rollback.take();
                if changed && end.is_none() {
                    *target_mut::<P::Target>(edits, self.target) =
                        rollback.expect("changed drag has a snapshot");
                }
                PreviewResponse {
                    cursor: self.handler.finish(drag.state, end, context),
                    ..edit_response(changed, end.is_some()).redraw()
                }
            }
            _ => PreviewResponse::IGNORED,
        }
    }
}

type ClickHandler<M> = dyn Fn(&mut M, Time) -> bool;
type DragHandler<M> = dyn Fn(&mut M, Time, &dyn PreviewContext, Vec2) -> bool;

pub struct Click<M> {
    immediate: bool,
    run: Box<ClickHandler<M>>,
}

/// A binding is created once at capture. The closure owns whatever the
/// control needs from the hit, without a shared list of possible actions.
pub struct Gesture<M> {
    click: Option<Click<M>>,
    update: Option<Box<DragHandler<M>>>,
}

impl<M> Gesture<M> {
    pub fn press(run: impl Fn(&mut M, Time) -> bool + 'static) -> Self {
        Self {
            click: Some(Click {
                immediate: true,
                run: Box::new(run),
            }),
            update: None,
        }
    }

    pub fn drag(
        update: impl Fn(&mut M, Time, &dyn PreviewContext, Vec2) -> bool + 'static,
    ) -> Self {
        Self {
            click: None,
            update: Some(Box::new(update)),
        }
    }

    pub fn on_click(mut self, run: impl Fn(&mut M, Time) -> bool + 'static) -> Self {
        self.click = Some(Click {
            immediate: false,
            run: Box::new(run),
        });
        self
    }
}

impl<M: Clone + 'static> DragPreview for Overlay<Gesture<M>> {
    type Target = M;
    type Drag = Gesture<M>;

    fn draw(&mut self, painter: &PreviewCanvas, _: &dyn PreviewContext, _: Option<&Self::Drag>) {
        Overlay::draw(self, painter);
    }

    fn hover(&mut self, input: PointerInput, _: &dyn PreviewContext) -> (Option<Cursor>, bool) {
        (self.cursor(input), false)
    }

    fn hit(&self, input: PointerInput, _: &dyn PreviewContext) -> Option<(Self::Drag, Cursor)> {
        self.press(input)
    }

    fn click(state: &Self::Drag) -> Option<&Click<M>> {
        state.click.as_ref()
    }

    fn drag(
        &mut self,
        drag: &PointerDrag<Self::Drag>,
        _: Modifiers,
        context: &dyn PreviewContext,
        target: PreviewTarget,
        edits: &mut dyn PreviewEditSink,
    ) -> bool {
        let Some(update) = &drag.state.update else {
            return false;
        };
        let time = edits.keyframe_time();
        update(target_mut(edits, target), time, context, drag.position)
    }
}
