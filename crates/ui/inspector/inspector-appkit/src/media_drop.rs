use objc2::{
    AnyThread, ClassType, DefinedClass, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSApplication, NSDragOperation, NSDraggingContext, NSDraggingDestination, NSDraggingInfo,
    NSDraggingItem, NSDraggingSession, NSDraggingSource, NSGestureRecognizerState,
    NSPanGestureRecognizer, NSPasteboardItem, NSPasteboardTypeFileURL, NSResponder, NSStackView,
    NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSRect, NSString, NSURL};
use std::{cell::RefCell, collections::HashMap};

use super::control::Context;

pub(super) struct MediaDropIvars {
    context: Context,
    sources: RefCell<HashMap<usize, String>>,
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
            let urls: Vec<_> = objects.iter().filter_map(|object| object.downcast::<NSURL>().ok())
                .filter(|url| url.isFileURL()).collect();
            let Some(paths) = urls.iter().map(|url| url.to_file_path()).collect::<Option<Vec<_>>>() else {
                return false.into();
            };
            let scoped: Vec<_> = urls.iter().filter(|url| unsafe { url.startAccessingSecurityScopedResource() }).collect();
            let result = self.ivars().context.controller.add_bin_files(&paths);
            for url in scoped {
                unsafe { url.stopAccessingSecurityScopedResource() };
            }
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
            let sources = self.ivars().sources.borrow();
            let Some(payload) = sources.get(&(std::ptr::from_ref(gesture) as usize)) else { return };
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
    }
);

impl MediaDrop {
    pub(super) fn new(context: Context, mtm: MainThreadMarker) -> Retained<Self> {
        let view = Self::alloc(mtm).set_ivars(MediaDropIvars {
            context,
            sources: RefCell::new(HashMap::new()),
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
        self.ivars()
            .sources
            .borrow_mut()
            .insert(Retained::as_ptr(&gesture) as usize, payload);
        view.addGestureRecognizer(&gesture);
    }
}
