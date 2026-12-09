use objc2::ffi::{OBJC_ASSOCIATION_RETAIN_NONATOMIC, objc_setAssociatedObject};
use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSControl, NSMenuItem};
use objc2_foundation::{MainThreadMarker, NSObject, NSObjectProtocol};
use std::cell::RefCell;
use std::ffi::c_void;

static ACTION_TARGET_KEY: u8 = 0;
type Callback = Box<dyn FnMut(&NSObject)>;

struct ActionIvars {
    callback: RefCell<Callback>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ActionIvars]
    struct ActionTarget;

    unsafe impl NSObjectProtocol for ActionTarget {}

    impl ActionTarget {
        #[unsafe(method(invoke:))]
        fn invoke(&self, sender: &NSObject) {
            (self.ivars().callback.borrow_mut())(sender);
        }
    }
);

pub fn attach(
    control: &NSControl,
    mut callback: impl FnMut(&NSControl) + 'static,
    mtm: MainThreadMarker,
) {
    let target = target(
        control,
        move |sender| {
            callback(
                sender
                    .downcast_ref::<NSControl>()
                    .expect("native action control"),
            );
        },
        mtm,
    );
    unsafe {
        control.setTarget(Some(&target));
        control.setAction(Some(sel!(invoke:)));
    }
}

pub fn attach_menu(item: &NSMenuItem, mut callback: impl FnMut() + 'static, mtm: MainThreadMarker) {
    let target = target(item, move |_| callback(), mtm);
    unsafe {
        item.setTarget(Some(&target));
        item.setAction(Some(sel!(invoke:)));
    }
}

fn target(
    sender: &NSObject,
    callback: impl FnMut(&NSObject) + 'static,
    mtm: MainThreadMarker,
) -> Retained<ActionTarget> {
    let target = ActionTarget::alloc(mtm).set_ivars(ActionIvars {
        callback: RefCell::new(Box::new(callback)),
    });
    let target: Retained<ActionTarget> = unsafe { msg_send![super(target), init] };
    unsafe {
        objc_setAssociatedObject(
            std::ptr::from_ref(sender).cast_mut().cast(),
            std::ptr::from_ref(&ACTION_TARGET_KEY).cast::<c_void>(),
            Retained::as_ptr(&target).cast_mut().cast(),
            OBJC_ASSOCIATION_RETAIN_NONATOMIC,
        );
    }
    target
}
