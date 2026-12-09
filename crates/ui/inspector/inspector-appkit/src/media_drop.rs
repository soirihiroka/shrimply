use objc2::{
    AnyThread, DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::{NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSButton, NSClickGestureRecognizer, NSColor, NSDragOperation,
    NSDraggingContext, NSDraggingDestination, NSDraggingInfo, NSDraggingItem, NSDraggingSession,
    NSDraggingSource, NSEvent, NSEventModifierFlags, NSPasteboardItem, NSPasteboardTypeFileURL,
    NSPopover, NSResponder, NSStackView, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSMouseInRect, NSObject, NSPoint, NSRect, NSSize, NSString,
};
use shrimply_components_appkit::{PROJECT_FILE_PASTEBOARD_TYPE, ScopedUrl, pasteboard_file_urls};
use shrimply_inspector_ffi::MediaBinSelection;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use super::control::Context;

const SECONDARY_BUTTON: usize = 1 << 1;
const DRAG_THRESHOLD: f64 = 4.0;

struct FileRow {
    view: Retained<NSView>,
    button: Retained<NSButton>,
    path: String,
    payload: String,
}

fn visible_rows(rows: &[FileRow]) -> impl Iterator<Item = &FileRow> {
    rows.iter().filter(|row| !row.view.isHidden())
}

fn file_row<'a>(rows: &'a [FileRow], view: &NSView) -> Option<&'a FileRow> {
    visible_rows(rows).find(|row| {
        let button: &NSView = &row.button;
        std::ptr::eq(&*row.view, view) || std::ptr::eq(button, view)
    })
}

pub(super) struct MediaDropIvars {
    context: Context,
    rows: RefCell<Vec<FileRow>>,
    selection: Rc<RefCell<MediaBinSelection>>,
    properties: RefCell<Option<Retained<NSPopover>>>,
}

define_class!(
    #[unsafe(super(NSStackView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = MediaDropIvars]
    pub(super) struct MediaDrop;

    unsafe impl NSObjectProtocol for MediaDrop {}

    unsafe impl NSDraggingDestination for MediaDrop {
        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.drop_operation(sender)
        }

        #[unsafe(method(draggingUpdated:))]
        fn dragging_updated(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.drop_operation(sender)
        }

        #[unsafe(method(prepareForDragOperation:))]
        fn prepare_drop(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            self.drop_operation(sender) == NSDragOperation::Copy
        }

        #[unsafe(method(performDragOperation:))]
        fn perform_drop(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let urls = pasteboard_file_urls(&sender.draggingPasteboard());
            if urls.is_empty() {
                return false.into();
            }
            let files = urls.into_iter().map(ScopedUrl::new).collect::<Result<Vec<_>, _>>();
            let result = files.and_then(|files| self.ivars().context.controller.add_bin_files(files));
            let accepted = result.is_ok();
            self.ivars().context.refresh(result);
            accepted
        }
    }

    unsafe impl NSDraggingSource for MediaDrop {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn source_operation(&self, _session: &NSDraggingSession, context: NSDraggingContext) -> NSDragOperation {
            if context == NSDraggingContext::WithinApplication { NSDragOperation::Copy } else { NSDragOperation::None }
        }
    }

    impl MediaDrop {
        #[unsafe(method(selectMediaFile:))]
        fn select_file(&self, button: &NSButton) {
            self.select_row(button);
        }

        #[unsafe(method(showMediaFileMenu:))]
        fn file_menu(&self, gesture: &NSClickGestureRecognizer) {
            let Some(view) = gesture.view() else { return };
            self.show_file_menu(&view, gesture.locationInView(Some(&view)));
        }
    }
);

define_class!(
    #[unsafe(super(NSButton))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Cell<Option<Retained<NSEvent>>>]
    struct MediaFileButton;

    unsafe impl NSObjectProtocol for MediaFileButton {}

    impl MediaFileButton {
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.ivars().set(Some(Retained::from(event)));
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let Some(mouse_down) = self.ivars().take() else { return };
            let origin = mouse_down.locationInWindow();
            let point = event.locationInWindow();
            if (point.x - origin.x).hypot(point.y - origin.y) < DRAG_THRESHOLD
                || !self.target().and_then(|target| target.downcast::<MediaDrop>().ok())
                    .is_some_and(|owner| owner.start_drag(self, &mouse_down))
            {
                self.ivars().set(Some(mouse_down));
            }
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let point = self.convertPoint_fromView(event.locationInWindow(), None);
            if self.ivars().take().is_some() && NSMouseInRect(point, self.bounds(), self.isFlipped()) {
                unsafe { self.sendAction_to(self.action(), self.target().as_deref()); }
            }
        }
    }
);

impl MediaDrop {
    pub(super) fn properties_open(&self) -> bool {
        self.ivars()
            .properties
            .borrow()
            .as_ref()
            .is_some_and(|panel| panel.isShown())
    }

    pub(super) fn new(
        context: Context,
        selection: Rc<RefCell<MediaBinSelection>>,
        mtm: MainThreadMarker,
    ) -> Retained<Self> {
        let view = Self::alloc(mtm).set_ivars(MediaDropIvars {
            context,
            rows: RefCell::new(Vec::new()),
            selection,
            properties: RefCell::new(None),
        });
        let view: Retained<Self> = unsafe { msg_send![super(view), initWithFrame: NSRect::ZERO] };
        view.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        view.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
        view
    }

    fn drop_operation(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
        if sender
            .draggingSourceOperationMask()
            .contains(NSDragOperation::Copy)
            && sender
                .draggingPasteboard()
                .availableTypeFromArray(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]))
                .is_some()
        {
            NSDragOperation::Copy
        } else {
            NSDragOperation::None
        }
    }

    pub(super) fn file_button(&self, title: &str) -> Retained<NSButton> {
        let button = MediaFileButton::alloc(self.mtm()).set_ivars(Cell::new(None));
        let button: Retained<MediaFileButton> =
            unsafe { msg_send![super(button), initWithFrame: NSRect::ZERO] };
        button.setTitle(&NSString::from_str(title));
        button.setBordered(false);
        unsafe {
            button.setTarget(Some(self));
            button.setAction(Some(sel!(selectMediaFile:)));
        }
        button.into_super()
    }

    pub(super) fn attach_row(
        &self,
        view: &NSView,
        button: &NSButton,
        path: String,
        payload: String,
        mtm: MainThreadMarker,
    ) {
        view.setWantsLayer(true);
        view.layer()
            .expect("layer-backed Media Bin row")
            .setCornerRadius(6.0);
        button.setAccessibilityLabel(Some(&NSString::from_str(&path)));
        paint_selection(
            view,
            button,
            self.ivars().selection.borrow().contains(&path),
        );

        let gesture = unsafe {
            NSClickGestureRecognizer::initWithTarget_action(
                NSClickGestureRecognizer::alloc(mtm),
                Some(self),
                Some(sel!(showMediaFileMenu:)),
            )
        };
        gesture.setButtonMask(SECONDARY_BUTTON);
        gesture.setDelaysSecondaryMouseButtonEvents(true);
        view.addGestureRecognizer(&gesture);
        self.ivars().rows.borrow_mut().push(FileRow {
            view: Retained::from(view),
            button: Retained::from(button),
            path,
            payload,
        });
    }

    pub(super) fn filter(&self, query: &str) {
        for row in self.ivars().rows.borrow().iter() {
            row.view
                .setHidden(!shrimply_inspector_ffi::media_bin_matches(&row.path, query));
        }
    }

    fn select_row(&self, clicked: &NSView) {
        let rows = self.ivars().rows.borrow();
        let Some(row) = file_row(&rows, clicked) else {
            return;
        };
        let visible: Vec<_> = visible_rows(&rows).map(|row| row.path.as_str()).collect();
        let modifiers = NSApplication::sharedApplication(self.mtm())
            .currentEvent()
            .map_or_else(NSEventModifierFlags::empty, |event| event.modifierFlags());
        let mut selection = self.ivars().selection.borrow_mut();
        selection.select(
            &row.path,
            &visible,
            modifiers.contains(NSEventModifierFlags::Shift),
            modifiers.intersects(NSEventModifierFlags::Command | NSEventModifierFlags::Control),
        );
        for row in rows.iter() {
            paint_selection(&row.view, &row.button, selection.contains(&row.path));
        }
    }

    fn start_drag(&self, view: &NSView, mouse_down: &NSEvent) -> bool {
        let payload = {
            let rows = self.ivars().rows.borrow();
            file_row(&rows, view).and_then(|row| {
                self.ivars().selection.borrow().drag_payload(
                    &row.path,
                    visible_rows(&rows).map(|row| (row.path.as_str(), row.payload.as_str())),
                )
            })
        };
        let Some(payload) = payload else { return false };
        let pasteboard = NSPasteboardItem::new();
        if !pasteboard.setString_forType(
            &NSString::from_str(&payload),
            &NSString::from_str(PROJECT_FILE_PASTEBOARD_TYPE),
        ) {
            return false;
        }
        let item = NSDraggingItem::initWithPasteboardWriter(
            NSDraggingItem::alloc(),
            ProtocolObject::from_ref(&*pasteboard),
        );
        let icon = shrimply_components_appkit::symbol("text-x-generic-symbolic", "Media file");
        let point = view.convertPoint_fromView(mouse_down.locationInWindow(), None);
        let size = NSSize::new(24.0, 24.0);
        let frame = NSRect::new(
            NSPoint::new(point.x - size.width / 2.0, point.y - size.height / 2.0),
            size,
        );
        unsafe { item.setDraggingFrame_contents(frame, Some(&icon)) };
        view.beginDraggingSessionWithItems_event_source(
            &NSArray::from_retained_slice(&[item]),
            mouse_down,
            ProtocolObject::from_ref(self),
        );
        true
    }

    fn show_file_menu(&self, view: &NSView, position: objc2_foundation::NSPoint) {
        let path = file_row(&self.ivars().rows.borrow(), view).map(|row| row.path.clone());
        let Some(path) = path else { return };
        if let Some(previous) = self.ivars().properties.take() {
            previous.close();
        }
        let owner = Weak::new(self);
        super::file_properties::show_menu(
            view,
            position,
            path,
            &self.ivars().context,
            move |popover| {
                if let Some(owner) = owner.load() {
                    owner.ivars().properties.replace(Some(popover));
                }
            },
            self.mtm(),
        );
    }
}

fn paint_selection(view: &NSView, button: &NSButton, selected: bool) {
    let fill = selected.then(|| NSColor::unemphasizedSelectedContentBackgroundColor().CGColor());
    view.layer()
        .expect("layer-backed Media Bin row")
        .setBackgroundColor(fill.as_deref());
    button.setAccessibilitySelected(selected);
}
