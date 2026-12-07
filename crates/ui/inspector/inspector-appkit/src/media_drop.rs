use objc2::{
    AnyThread, ClassType, DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSClickGestureRecognizer, NSDragOperation, NSDraggingContext,
    NSDraggingDestination, NSDraggingInfo, NSDraggingItem, NSDraggingSession, NSDraggingSource,
    NSGestureRecognizer, NSGestureRecognizerState, NSPanGestureRecognizer, NSPasteboardItem,
    NSPasteboardTypeFileURL, NSPopover, NSPopoverBehavior, NSResponder, NSStackView,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSRect, NSString, NSURL};
use std::{cell::RefCell, collections::HashMap};

use super::control::Context;

pub(super) struct MediaDropIvars {
    context: Context,
    gestures: RefCell<HashMap<usize, String>>,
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
            let sources = self.ivars().gestures.borrow();
            let Some(payload) = sources.get(&(std::ptr::from_ref(gesture.as_super()) as usize)) else { return };
            let pasteboard = NSPasteboardItem::new();
            if !pasteboard.setString_forType(&NSString::from_str(payload), &NSString::from_str(shrimply_inspector_ffi::PROJECT_FILE_DRAG_MIME)) {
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

        #[unsafe(method(showMediaFileProperties:))]
        fn show_properties(&self, gesture: &NSClickGestureRecognizer) {
            let Some(view) = gesture.view() else { return };
            let gestures = self.ivars().gestures.borrow();
            let Some(path) = gestures.get(&(std::ptr::from_ref(gesture.as_super()) as usize)) else { return };
            if let Some(previous) = self.ivars().properties.take() {
                previous.close();
            }
            let position = gesture.locationInView(Some(&view));
            let context = &self.ivars().context;
            match super::file_properties::show(&view, position, path, context, self.mtm()) {
                Ok(popover) => {
                    self.ivars().properties.replace(Some(popover));
                }
                Err(error) => context.finish(Err(error)),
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
            .is_some_and(|panel| {
                panel.isShown() || panel.behavior() == NSPopoverBehavior::ApplicationDefined
            })
    }

    pub(super) fn new(context: Context, mtm: MainThreadMarker) -> Retained<Self> {
        let view = Self::alloc(mtm).set_ivars(MediaDropIvars {
            context,
            gestures: RefCell::new(HashMap::new()),
            properties: RefCell::new(None),
        });
        let view: Retained<Self> = unsafe { msg_send![super(view), initWithFrame: NSRect::ZERO] };
        view.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        view.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
        view
    }

    pub(super) fn attach_source(&self, view: &NSView, payload: String, mtm: MainThreadMarker) {
        let gesture = unsafe {
            NSPanGestureRecognizer::initWithTarget_action(
                NSPanGestureRecognizer::alloc(mtm),
                Some(self),
                Some(sel!(startProjectFileDrag:)),
            )
        };
        gesture.setDelaysPrimaryMouseButtonEvents(true);
        self.attach_gesture(view, &gesture, payload);
    }

    pub(super) fn attach_properties(&self, view: &NSView, path: String, mtm: MainThreadMarker) {
        let gesture = unsafe {
            NSClickGestureRecognizer::initWithTarget_action(
                NSClickGestureRecognizer::alloc(mtm),
                Some(self),
                Some(sel!(showMediaFileProperties:)),
            )
        };
        const SECONDARY_BUTTON: usize = 1 << 1;
        gesture.setButtonMask(SECONDARY_BUTTON);
        gesture.setDelaysSecondaryMouseButtonEvents(true);
        self.attach_gesture(view, &gesture, path);
    }

    fn attach_gesture(&self, view: &NSView, gesture: &NSGestureRecognizer, value: String) {
        self.ivars()
            .gestures
            .borrow_mut()
            .insert(std::ptr::from_ref(gesture) as usize, value);
        view.addGestureRecognizer(gesture);
    }
}
