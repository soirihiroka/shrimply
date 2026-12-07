use objc2::{
    AnyThread, ClassType, DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::{Retained, Weak},
    runtime::{NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityRowRole, NSApplication, NSClickGestureRecognizer, NSColor,
    NSDragOperation, NSDraggingContext, NSDraggingDestination, NSDraggingInfo, NSDraggingItem,
    NSDraggingSession, NSDraggingSource, NSEventModifierFlags, NSGestureRecognizerState,
    NSPanGestureRecognizer, NSPasteboardItem, NSPasteboardTypeFileURL, NSPopover, NSResponder,
    NSStackView, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSRect, NSString, NSURL};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashSet},
    rc::Rc,
};

use super::control::Context;

const PRIMARY_BUTTON: usize = 1;
const SECONDARY_BUTTON: usize = 1 << 1;

#[derive(Default)]
pub(super) struct Selection {
    paths: BTreeSet<String>,
    anchor: Option<String>,
}

impl Selection {
    pub(super) fn retain<'a>(&mut self, paths: impl IntoIterator<Item = &'a str>) {
        let paths: HashSet<_> = paths.into_iter().collect();
        self.paths.retain(|path| paths.contains(path.as_str()));
        if self
            .anchor
            .as_ref()
            .is_some_and(|path| !paths.contains(path.as_str()))
        {
            self.anchor = None;
        }
    }
}

struct FileRow {
    view: Weak<NSView>,
    path: String,
    payload: String,
}

impl FileRow {
    fn visible(&self) -> Option<Retained<NSView>> {
        self.view.load().filter(|view| !view.isHidden())
    }
}

pub(super) struct MediaDropIvars {
    context: Context,
    rows: RefCell<Vec<FileRow>>,
    selection: Rc<RefCell<Selection>>,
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
            if sender.draggingSourceOperationMask().contains(NSDragOperation::Copy) && sender.draggingPasteboard().availableTypeFromArray(&NSArray::from_slice(&[
                unsafe { NSPasteboardTypeFileURL },
            ])).is_some() {
                NSDragOperation::Copy
            } else {
                NSDragOperation::None
            }
        }

        #[unsafe(method(performDragOperation:))]
        fn perform_drop(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let pasteboard = sender.draggingPasteboard();
            let Some(objects) = (unsafe {
                pasteboard.readObjectsForClasses_options(&NSArray::from_slice(&[NSURL::class()]), None)
            }) else {
                return false.into();
            };
            let files = objects.iter().filter_map(|object| object.downcast::<NSURL>().ok())
                .filter(|url| url.isFileURL()).map(shrimply_components_appkit::ScopedUrl::new)
                .collect::<Result<Vec<_>, _>>();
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
        #[unsafe(method(startProjectFileDrag:))]
        fn start_drag(&self, gesture: &NSPanGestureRecognizer) {
            let state: NSGestureRecognizerState = unsafe { msg_send![gesture, state] };
            if state != NSGestureRecognizerState::Began {
                return;
            }
            let Some(view) = gesture.view() else { return };
            let Some(event) = NSApplication::sharedApplication(self.mtm()).currentEvent() else { return };
            let Some(payload) = self.drag_payload(&view) else { return };
            let pasteboard = NSPasteboardItem::new();
            if !pasteboard.setString_forType(&NSString::from_str(&payload), &NSString::from_str(shrimply_inspector_ffi::PROJECT_FILE_DRAG_MIME)) {
                return;
            }
            let item = NSDraggingItem::initWithPasteboardWriter(
                NSDraggingItem::alloc(), ProtocolObject::from_ref(&*pasteboard),
            );
            let icon = shrimply_components_appkit::symbol("text-x-generic-symbolic", "Media file");
            unsafe { item.setDraggingFrame_contents(view.bounds(), Some(&icon)); }
            view.beginDraggingSessionWithItems_event_source(
                &NSArray::from_retained_slice(&[item]), &event, ProtocolObject::from_ref(self),
            );
        }

        #[unsafe(method(clickMediaFile:))]
        fn click_file(&self, gesture: &NSClickGestureRecognizer) {
            let Some(view) = gesture.view() else { return };
            if gesture.buttonMask() == PRIMARY_BUTTON {
                let modifiers = NSApplication::sharedApplication(self.mtm()).currentEvent()
                    .map_or_else(NSEventModifierFlags::empty, |event| event.modifierFlags());
                self.select_row(&view, modifiers);
            } else {
                self.show_file_menu(&view, gesture.locationInView(Some(&view)));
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
        selection: Rc<RefCell<Selection>>,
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

    pub(super) fn attach_row(
        &self,
        view: &NSView,
        path: String,
        payload: String,
        mtm: MainThreadMarker,
    ) {
        view.setWantsLayer(true);
        view.layer()
            .expect("layer-backed Media Bin row")
            .setCornerRadius(6.0);
        view.setAccessibilityElement(true);
        view.setAccessibilityRole(Some(unsafe { NSAccessibilityRowRole }));
        view.setAccessibilityLabel(Some(&NSString::from_str(&path)));
        paint_selection(view, self.ivars().selection.borrow().paths.contains(&path));

        if !payload.is_empty() {
            let gesture = unsafe {
                NSPanGestureRecognizer::initWithTarget_action(
                    NSPanGestureRecognizer::alloc(mtm),
                    Some(self),
                    Some(sel!(startProjectFileDrag:)),
                )
            };
            gesture.setDelaysPrimaryMouseButtonEvents(true);
            view.addGestureRecognizer(&gesture);
        }
        for button in [PRIMARY_BUTTON, SECONDARY_BUTTON] {
            let gesture = unsafe {
                NSClickGestureRecognizer::initWithTarget_action(
                    NSClickGestureRecognizer::alloc(mtm),
                    Some(self),
                    Some(sel!(clickMediaFile:)),
                )
            };
            gesture.setButtonMask(button);
            gesture.setDelaysSecondaryMouseButtonEvents(button == SECONDARY_BUTTON);
            view.addGestureRecognizer(&gesture);
        }
        self.ivars().rows.borrow_mut().push(FileRow {
            view: Weak::new(view),
            path,
            payload,
        });
    }

    fn select_row(&self, clicked: &NSView, modifiers: NSEventModifierFlags) {
        let rows = self.ivars().rows.borrow();
        let visible: Vec<_> = rows
            .iter()
            .filter_map(|row| Some((row, row.visible()?)))
            .collect();
        let Some(index) = visible
            .iter()
            .position(|(_, view)| std::ptr::eq(&**view, clicked))
        else {
            return;
        };
        let path = &visible[index].0.path;
        let toggle =
            modifiers.intersects(NSEventModifierFlags::Command | NSEventModifierFlags::Control);
        let mut selection = self.ivars().selection.borrow_mut();
        if modifiers.contains(NSEventModifierFlags::Shift) {
            let anchor = visible
                .iter()
                .position(|(row, _)| selection.anchor.as_ref() == Some(&row.path))
                .unwrap_or(index);
            if !toggle {
                selection.paths.clear();
            }
            selection.anchor = Some(visible[anchor].0.path.clone());
            selection.paths.extend(
                visible[index.min(anchor)..=index.max(anchor)]
                    .iter()
                    .map(|(row, _)| row.path.clone()),
            );
        } else {
            if !toggle {
                selection.paths.clear();
            }
            selection.anchor = Some(path.clone());
            if !selection.paths.remove(path) {
                selection.paths.insert(path.clone());
            }
        }
        for row in rows.iter() {
            if let Some(view) = row.view.load() {
                paint_selection(&view, selection.paths.contains(&row.path));
            }
        }
    }

    fn drag_payload(&self, origin: &NSView) -> Option<String> {
        let rows = self.ivars().rows.borrow();
        let row = rows.iter().find(|row| {
            row.visible()
                .is_some_and(|view| std::ptr::eq(&*view, origin))
        })?;
        let selection = self.ivars().selection.borrow();
        if !selection.paths.contains(&row.path) {
            return Some(row.payload.clone());
        }
        shrimply_inspector_ffi::media_bin_drag_payload(rows.iter().filter_map(|row| {
            (selection.paths.contains(&row.path) && row.visible().is_some())
                .then_some(row.payload.as_str())
        }))
    }

    fn show_file_menu(&self, view: &NSView, position: objc2_foundation::NSPoint) {
        let path = self
            .ivars()
            .rows
            .borrow()
            .iter()
            .find(|row| row.visible().is_some_and(|row| std::ptr::eq(&*row, view)))
            .map(|row| row.path.clone());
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

fn paint_selection(view: &NSView, selected: bool) {
    let fill = selected.then(|| NSColor::unemphasizedSelectedContentBackgroundColor().CGColor());
    view.layer()
        .expect("layer-backed Media Bin row")
        .setBackgroundColor(fill.as_deref());
    view.setAccessibilitySelected(selected);
}
