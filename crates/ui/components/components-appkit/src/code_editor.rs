use block2::RcBlock;
use ika::gpu::canvas::Canvas;
use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::{AnyObject, Sel},
    sel,
};
use objc2_app_kit::{
    NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSCursor, NSEvent,
    NSEventModifierFlags, NSPasteboard, NSPasteboardTypeString, NSTextInputClient, NSToolTipTag,
    NSTrackingArea, NSTrackingAreaOptions, NSView, NSViewToolTipOwner, NSWorkspace,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSObjectProtocol,
    NSPoint, NSRange, NSRangePointer, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString,
    NSTimer,
};
use panko::{Affine2, Vec2};
use shrimply_code_editor_ffi::{Command, Editor, KeyInput, Modifiers, Pointer, copilot::Inline};
use shrimply_project_evaluation::PropertyExpression;
use shrimply_surface_metal::CanvasRenderer;
use std::{cell::RefCell, ops::Range};

fn modifiers(flags: NSEventModifierFlags) -> Modifiers {
    Modifiers {
        control: flags.intersects(NSEventModifierFlags::Control | NSEventModifierFlags::Command),
        shift: flags.contains(NSEventModifierFlags::Shift),
        alt: flags.contains(NSEventModifierFlags::Option),
        meta: flags.contains(NSEventModifierFlags::Command),
    }
}

pub struct Ivars {
    editor: RefCell<Editor>,
    copilot: RefCell<Option<Inline>>,
    copilot_timer: RefCell<Option<Retained<NSTimer>>>,
    motion_timer: RefCell<Option<Retained<NSTimer>>>,
    renderer: RefCell<Option<CanvasRenderer>>,
    tracking_area: RefCell<Option<Retained<NSTrackingArea>>>,
    edited: Box<dyn Fn(String)>,
    committed: Box<dyn Fn()>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub struct CodeEditorView;

    unsafe impl NSObjectProtocol for CodeEditorView {}

    unsafe impl NSViewToolTipOwner for CodeEditorView {
        #[unsafe(method_id(view:stringForToolTip:point:userData:))]
        #[allow(non_snake_case)]
        unsafe fn view_stringForToolTip_point_userData(
            &self, _: &NSView, _: NSToolTipTag, point: NSPoint, _: *mut std::ffi::c_void,
        ) -> Retained<NSString> {
            let text = self.ivars().editor.borrow_mut().hover_text(point.x as f32, point.y as f32);
            NSString::from_str(text.as_deref().unwrap_or_default())
        }
    }

    impl CodeEditorView {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_focus(&self) -> bool { true }

        #[unsafe(method(resetCursorRects))]
        fn reset_cursor_rects(&self) {
            self.addCursorRect_cursor(self.visibleRect(), &NSCursor::IBeamCursor());
        }

        #[unsafe(method(becomeFirstResponder))]
        fn focus(&self) -> bool {
            self.ivars().editor.borrow_mut().focus(true);
            self.start_copilot_timer();
            self.render();
            true
        }

        #[unsafe(method(resignFirstResponder))]
        fn blur(&self) -> bool {
            if let Some(timer) = self.ivars().copilot_timer.borrow_mut().take() { timer.invalidate(); }
            if let Some(inline) = &mut *self.ivars().copilot.borrow_mut() { inline.close(); }
            self.update(|editor| editor.focus(false));
            (self.ivars().committed)();
            true
        }

        #[unsafe(method(layout))]
        fn layout(&self) {
            unsafe { let _: () = msg_send![super(self), layout]; }
            self.register_tooltip();
            self.render();
        }

        #[unsafe(method(viewDidMoveToWindow))]
        fn moved(&self) {
            unsafe { let _: () = msg_send![super(self), viewDidMoveToWindow]; }
            self.register_tooltip();
            self.render();
        }

        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance(&self) {
            unsafe { let _: () = msg_send![super(self), viewDidChangeEffectiveAppearance]; }
            self.render();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn scale(&self) {
            unsafe { let _: () = msg_send![super(self), viewDidChangeBackingProperties]; }
            self.render();
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() { window.makeFirstResponder(Some(self)); }
            self.update(|editor| editor.pointer_down(self.pointer(event)));
        }

        #[unsafe(method(mouseDragged:))]
        fn drag(&self, event: &NSEvent) {
            self.update(|editor| { editor.pointer_move(self.pointer(event)); });
        }

        #[unsafe(method(updateTrackingAreas))]
        fn track_pointer(&self) {
            unsafe { let _: () = msg_send![super(self), updateTrackingAreas]; }
            if let Some(previous) = self.ivars().tracking_area.borrow_mut().take() {
                self.removeTrackingArea(&previous);
            }
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(),
                    NSRect::ZERO,
                    NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::MouseMoved
                        | NSTrackingAreaOptions::ActiveInKeyWindow | NSTrackingAreaOptions::InVisibleRect,
                    Some(self),
                    None,
                )
            };
            self.addTrackingArea(&area);
            self.ivars().tracking_area.replace(Some(area));
        }

        #[unsafe(method(mouseMoved:))]
        fn hover(&self, event: &NSEvent) {
            if self.ivars().editor.borrow_mut().pointer_move(self.pointer(event)) {
                self.render();
            }
        }

        #[unsafe(method(mouseExited:))]
        fn leave(&self, _event: &NSEvent) {
            if self.ivars().editor.borrow_mut().pointer_leave() {
                self.render();
            }
        }

        #[unsafe(method(flagsChanged:))]
        fn modifier_change(&self, event: &NSEvent) {
            if self.ivars().editor.borrow_mut().set_definition_control(self.pointer(event).modifiers.control) {
                self.render();
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            self.update(|editor| { editor.pointer_up(self.pointer(event)); });
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll(&self, event: &NSEvent) {
            let mut scrolled = false;
            self.update(|editor| scrolled = editor.scroll(-event.scrollingDeltaX() as f32, -event.scrollingDeltaY() as f32));
            if !scrolled {
                unsafe { let _: () = msg_send![super(self), scrollWheel: event]; }
            }
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn key_equivalent(&self, event: &NSEvent) -> bool {
            self.handle_format_shortcut(event)
                || self.handle_editor_shortcut(event)
                || unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }

        #[unsafe(method(keyDown:))]
        fn key(&self, event: &NSEvent) {
            if self.handle_format_shortcut(event) || self.handle_editor_shortcut(event) {
                return;
            }
            let modifiers = event.modifierFlags();
            let character = event.charactersIgnoringModifiers().map(|text| text.to_string());
            if modifiers.contains(NSEventModifierFlags::Command) {
                let command = match character.as_deref() {
                    Some("a") => Some(Command::SelectAll),
                    Some("z") if modifiers.contains(NSEventModifierFlags::Shift) => Some(Command::Redo),
                    Some("z") => Some(Command::Undo),
                    Some("/") => Some(Command::ToggleComment),
                    Some("c") => { self.copy(false); return; }
                    Some("x") => { self.copy(true); return; }
                    Some("v") => { self.paste(); return; }
                    _ => None,
                };
                if let Some(command) = command {
                    self.update(|editor| { editor.command(command, false, false); });
                    return;
                }
            }
            if character.as_deref() == Some("z") && modifiers.contains(NSEventModifierFlags::Option) {
                self.update(|editor| { editor.command(Command::ToggleWordWrap, false, false); });
                return;
            }
            if character.as_deref() == Some(" ") && modifiers.contains(NSEventModifierFlags::Control) {
                self.update(|editor| { editor.command(Command::Complete, false, false); });
                return;
            }
            self.interpretKeyEvents(&NSArray::from_slice(&[event]));
        }

        #[unsafe(method(copy:))]
        fn copy_action(&self, _: Option<&AnyObject>) { self.copy(false); }

        #[unsafe(method(cut:))]
        fn cut_action(&self, _: Option<&AnyObject>) { self.copy(true); }

        #[unsafe(method(paste:))]
        fn paste_action(&self, _: Option<&AnyObject>) { self.paste(); }
    }

    unsafe impl NSTextInputClient for CodeEditorView {
        #[unsafe(method(insertText:replacementRange:))]
        #[allow(non_snake_case)]
        unsafe fn insertText_replacementRange(&self, text: &AnyObject, range: NSRange) {
            if let Some(text) = input_text(text) {
                self.update(|editor| {
                    if let Some(range) = replacement(range) {
                        editor.replace_utf16(Some(range), &text);
                    } else {
                        editor.type_text(&text);
                    }
                });
            }
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        #[allow(non_snake_case)]
        unsafe fn setMarkedText_selectedRange_replacementRange(
            &self, text: &AnyObject, selected: NSRange, range: NSRange,
        ) {
            if let Some(text) = input_text(text) {
                self.update(|editor| editor.compose_utf16(
                    replacement(range), &text, selected.location..selected.location.saturating_add(selected.length)
                ));
            }
        }

        #[unsafe(method(unmarkText))]
        #[allow(non_snake_case)]
        fn unmarkText(&self) { self.update(|editor| editor.commit_composition()); }

        #[unsafe(method(hasMarkedText))]
        #[allow(non_snake_case)]
        fn hasMarkedText(&self) -> bool {
            self.ivars().editor.borrow().composition_utf16().is_some()
        }

        #[unsafe(method(selectedRange))]
        #[allow(non_snake_case)]
        fn selectedRange(&self) -> NSRange { ns_range(self.ivars().editor.borrow().selection_utf16()) }

        #[unsafe(method(markedRange))]
        #[allow(non_snake_case)]
        fn markedRange(&self) -> NSRange {
            self.ivars().editor.borrow().composition_utf16().map_or(NSRange::new(isize::MAX as usize, 0), ns_range)
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        #[allow(non_snake_case)]
        unsafe fn attributedSubstringForProposedRange_actualRange(
            &self, range: NSRange, actual: NSRangePointer,
        ) -> Option<Retained<NSAttributedString>> {
            let editor = self.ivars().editor.borrow();
            let source = NSString::from_str(editor.input_text());
            let start = range.location.min(source.length());
            let end = range.location.saturating_add(range.length).min(source.length());
            if start < end {
                let actual_range = NSRange::new(start, end - start);
                if !actual.is_null() { unsafe { *actual = actual_range; } }
                let value = source.substringWithRange(actual_range);
                Some(NSAttributedString::initWithString(NSAttributedString::alloc(), &value))
            } else {
                None
            }
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        #[allow(non_snake_case)]
        fn validAttributesForMarkedText(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::new()
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        #[allow(non_snake_case)]
        unsafe fn firstRectForCharacterRange_actualRange(
            &self, range: NSRange, actual: NSRangePointer,
        ) -> NSRect {
            if !actual.is_null() { unsafe { *actual = range; } }
            let caret = self.ivars().editor.borrow_mut().caret_rect();
            let rect = NSRect::new(NSPoint::new(caret.left().into(), caret.top().into()),
                NSSize::new(caret.width().into(), caret.height().into()));
            let rect = self.convertRect_toView(rect, None);
            self.window().map_or(rect, |window| window.convertRectToScreen(rect))
        }

        #[unsafe(method(characterIndexForPoint:))]
        #[allow(non_snake_case)]
        fn characterIndexForPoint(&self, point: NSPoint) -> usize {
            let point = self.window().map_or(point, |window| window.convertPointFromScreen(point));
            let point = self.convertPoint_fromView(point, None);
            self.ivars().editor.borrow_mut().offset_at_utf16(point.x as f32, point.y as f32)
        }

        #[unsafe(method(doCommandBySelector:))]
        #[allow(non_snake_case)]
        unsafe fn doCommandBySelector(&self, command: Sel) {
            let (action, extend, word) = match command {
                c if c == sel!(moveLeft:) => (Command::Left, false, false),
                c if c == sel!(moveRight:) => (Command::Right, false, false),
                c if c == sel!(moveUp:) => (Command::Up, false, false),
                c if c == sel!(moveDown:) => (Command::Down, false, false),
                c if c == sel!(moveLeftAndModifySelection:) => (Command::Left, true, false),
                c if c == sel!(moveRightAndModifySelection:) => (Command::Right, true, false),
                c if c == sel!(moveUpAndModifySelection:) => (Command::Up, true, false),
                c if c == sel!(moveDownAndModifySelection:) => (Command::Down, true, false),
                c if c == sel!(moveWordLeft:) => (Command::Left, false, true),
                c if c == sel!(moveWordRight:) => (Command::Right, false, true),
                c if c == sel!(moveToBeginningOfLine:) => (Command::Home, false, false),
                c if c == sel!(moveToEndOfLine:) => (Command::End, false, false),
                c if c == sel!(insertNewline:) => (Command::Newline, false, false),
                c if c == sel!(insertTab:) => (Command::Tab, false, false),
                c if c == sel!(deleteBackward:) => (Command::Backspace, false, false),
                c if c == sel!(deleteForward:) => (Command::Delete, false, false),
                c if c == sel!(deleteWordBackward:) => (Command::Backspace, false, true),
                c if c == sel!(complete:) => (Command::Complete, false, false),
                c if c == sel!(cancelOperation:) => (Command::Dismiss, false, false),
                _ => return,
            };
            self.update(|editor| { editor.command(action, extend, word); });
        }
    }
);

fn replacement(range: NSRange) -> Option<Range<usize>> {
    (range.location < isize::MAX as usize)
        .then(|| range.location..range.location.saturating_add(range.length))
}

fn ns_range(range: Range<usize>) -> NSRange {
    NSRange::new(range.start, range.len())
}

fn input_text(text: &AnyObject) -> Option<String> {
    if let Some(text) = text.downcast_ref::<NSString>() {
        Some(text.to_string())
    } else {
        text.downcast_ref::<NSAttributedString>()
            .map(|text| text.string().to_string())
    }
}

impl CodeEditorView {
    fn handle_editor_shortcut(&self, event: &NSEvent) -> bool {
        if !self.ivars().editor.borrow().focused() {
            return false;
        }
        let Some(key) = event.charactersIgnoringModifiers() else {
            return false;
        };
        let input = KeyInput {
            key: key.to_string(),
            modifiers: modifiers(event.modifierFlags()),
        };
        let copilot_handled = self
            .ivars()
            .copilot
            .borrow_mut()
            .as_mut()
            .is_some_and(|inline| {
                let mut editor = self.ivars().editor.borrow_mut();
                match input.key.as_str() {
                    " " if input.modifiers.control
                        && input.modifiers.shift
                        && !input.modifiers.alt
                        && !input.modifiers.meta =>
                    {
                        inline.request(&editor)
                    }
                    "\t" if !input.modifiers.shift => inline.accept(&mut editor),
                    "\u{1b}" => inline.dismiss(),
                    _ => false,
                }
            });
        if copilot_handled {
            self.finish_update();
            return true;
        }
        let handled = self.ivars().editor.borrow_mut().shortcut(&input);
        if handled {
            self.finish_update();
        }
        handled
    }

    fn handle_format_shortcut(&self, event: &NSEvent) -> bool {
        let modifiers = event.modifierFlags().intersection(
            NSEventModifierFlags::Command
                | NSEventModifierFlags::Control
                | NSEventModifierFlags::Shift
                | NSEventModifierFlags::Option,
        );
        if (modifiers == NSEventModifierFlags::Command
            || modifiers == NSEventModifierFlags::Control)
            && self.ivars().editor.borrow().focused()
            && event
                .charactersIgnoringModifiers()
                .is_some_and(|text| text.to_string() == "s")
        {
            self.update(|editor| {
                editor.command(Command::Format, false, false);
            });
            return true;
        }
        false
    }

    fn register_tooltip(&self) {
        self.removeAllToolTips();
        unsafe {
            self.addToolTipRect_owner_userData(self.bounds(), self, std::ptr::null_mut());
        }
    }

    pub fn new(
        source: &str,
        names: Vec<String>,
        height: f64,
        edited: impl Fn(String) + 'static,
        committed: impl Fn() + 'static,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let view = Self::alloc(mtm).set_ivars(Ivars {
            editor: RefCell::new(Editor::new(source.into(), names)),
            copilot: RefCell::new(None),
            copilot_timer: RefCell::new(None),
            motion_timer: RefCell::new(None),
            renderer: RefCell::new(None),
            tracking_area: RefCell::new(None),
            edited: Box::new(edited),
            committed: Box::new(committed),
        });
        let view: Retained<Self> = unsafe {
            msg_send![super(view), initWithFrame: NSRect::new(NSPoint::ZERO, NSSize::new(240.0, height))]
        };
        view.heightAnchor()
            .constraintEqualToConstant(height)
            .setActive(true);
        view
    }

    pub fn set_copilot(&self, expression: Option<PropertyExpression>) {
        self.ivars().copilot.replace(expression.map(Inline::new));
        if self.ivars().editor.borrow().focused() {
            self.start_copilot_timer();
        }
    }

    fn start_copilot_timer(&self) {
        if self.ivars().copilot.borrow().is_none() || self.ivars().copilot_timer.borrow().is_some()
        {
            return;
        }
        let view = Weak::new(self);
        let callback = RcBlock::new(move |timer: std::ptr::NonNull<NSTimer>| {
            let Some(view) = view.load() else {
                unsafe { timer.as_ref() }.invalidate();
                return;
            };
            let redraw = view
                .ivars()
                .copilot
                .borrow_mut()
                .as_mut()
                .is_some_and(|inline| inline.tick(&view.ivars().editor.borrow()));
            if redraw {
                view.render();
            }
        });
        let timer =
            unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(0.06, true, &callback) };
        self.ivars().copilot_timer.replace(Some(timer));
    }

    fn copy(&self, cut: bool) {
        self.update(|editor| {
            let _ = editor.write_clipboard(cut, |text| {
                let pasteboard = NSPasteboard::generalPasteboard();
                pasteboard.clearContents();
                unsafe {
                    pasteboard.setString_forType(&NSString::from_str(text), NSPasteboardTypeString)
                }
                .then_some(())
                .ok_or(())
            });
        });
    }

    fn paste(&self) {
        if let Some(text) =
            unsafe { NSPasteboard::generalPasteboard().stringForType(NSPasteboardTypeString) }
        {
            self.update(|editor| editor.paste_clipboard(&text.to_string()));
        }
    }

    fn pointer(&self, event: &NSEvent) -> Pointer {
        let point = self.convertPoint_fromView(event.locationInWindow(), None);
        Pointer {
            x: point.x as f32,
            y: point.y as f32,
            time: event.timestamp() * 1000.0,
            modifiers: modifiers(event.modifierFlags()),
            ..Pointer::default()
        }
    }

    fn update(&self, action: impl FnOnce(&mut Editor)) {
        action(&mut self.ivars().editor.borrow_mut());
        self.finish_update();
    }

    fn finish_update(&self) {
        let mut editor = self.ivars().editor.borrow_mut();
        let source = editor.changed().then(|| editor.source().to_owned());
        drop(editor);
        if let Some(source) = source {
            (self.ivars().edited)(source);
        }
        self.render();
    }

    fn render(&self) {
        let Some(window) = self.window() else { return };
        let size = self.bounds().size;
        if size.width < 1.0 || size.height < 1.0 || self.isHiddenOrHasHiddenAncestor() {
            return;
        }
        let scale = window.backingScaleFactor();
        let dark = unsafe {
            self.effectiveAppearance()
                .bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[
                    NSAppearanceNameAqua,
                    NSAppearanceNameDarkAqua,
                ]))
                .is_some_and(|name| *name == *NSAppearanceNameDarkAqua)
        };
        let mut renderer = self.ivars().renderer.borrow_mut();
        if renderer.is_none() {
            let surface = match CanvasRenderer::new() {
                Ok(surface) => surface,
                Err(error) => {
                    tracing::error!(%error, "Could not initialize expression editor drawing");
                    return;
                }
            };
            self.setLayer(Some(surface.layer()));
            self.setWantsLayer(true);
            *renderer = Some(surface);
        }
        let renderer = renderer
            .as_mut()
            .expect("initialized expression editor renderer");
        renderer.layer().setContentsScale(scale);
        let pixels = [
            (size.width * scale).ceil() as u32,
            (size.height * scale).ceil() as u32,
        ];
        let canvas = Canvas::new(pixels);
        canvas.transform(Affine2::from_scale(Vec2::splat(scale as f32)));
        let mut editor = self.ivars().editor.borrow_mut();
        editor.viewport(size.width as f32, size.height as f32, dark);
        editor.set_scroll_animations(
            !NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion(),
        );
        if self.ivars().motion_timer.borrow().is_none() && editor.tick().1 {
            let weak = Weak::new(self);
            let callback = RcBlock::new(move |timer: std::ptr::NonNull<NSTimer>| {
                let Some(view) = weak.load() else {
                    unsafe { timer.as_ref() }.invalidate();
                    return;
                };
                let (redraw, pending) = view.ivars().editor.borrow_mut().tick();
                if !pending || view.window().is_none() || view.isHiddenOrHasHiddenAncestor() {
                    unsafe { timer.as_ref() }.invalidate();
                    view.ivars().motion_timer.borrow_mut().take();
                }
                if redraw {
                    view.render();
                }
            });
            let timer = unsafe {
                let timer = NSTimer::timerWithTimeInterval_repeats_block(1. / 60., true, &callback);
                NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
                timer
            };
            self.ivars().motion_timer.replace(Some(timer));
        }
        let mut copilot = self.ivars().copilot.borrow_mut();
        let ghost = copilot
            .as_mut()
            .and_then(|inline| inline.ghost(&mut editor));
        if let Err(error) = editor
            .draw_with_inline(&canvas, ghost)
            .and_then(|()| renderer.present(&canvas, Default::default()))
        {
            tracing::error!(%error, "Could not render expression editor");
        }
    }
}
