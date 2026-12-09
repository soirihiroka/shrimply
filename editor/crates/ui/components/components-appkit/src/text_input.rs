use objc2::ffi::{OBJC_ASSOCIATION_RETAIN_NONATOMIC, objc_setAssociatedObject};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSControlTextEditingDelegate, NSScrollView, NSTextDelegate, NSTextField, NSTextFieldDelegate,
    NSTextView, NSTextViewDelegate,
};
use objc2_foundation::{
    MainThreadMarker, NSNotification, NSObject, NSObjectProtocol, NSRect, NSSize, NSString,
};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

static SINGLE_TARGET_KEY: u8 = 0;
static MULTILINE_TARGET_KEY: u8 = 0;

enum SingleSubmit {
    Change(Box<dyn Fn(String)>),
    Add,
    Replace,
}

struct SingleTargetIvars {
    commit: RefCell<shrimply_components_core::text::TextCommit>,
    max_length: Option<usize>,
    submit: SingleSubmit,
    on_commit: Box<dyn Fn(String)>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = SingleTargetIvars]
    struct SingleTarget;

    unsafe impl NSObjectProtocol for SingleTarget {}
    unsafe impl NSTextFieldDelegate for SingleTarget {}
    unsafe impl NSControlTextEditingDelegate for SingleTarget {
        #[unsafe(method(controlTextDidChange:))]
        fn changed(&self, notification: &NSNotification) {
            let SingleSubmit::Change(on_change) = &self.ivars().submit else { return };
            let field = notification.object().expect("text notification sender")
                .downcast::<NSTextField>().expect("text notification must contain a text field");
            let entered = field.stringValue().to_string();
            let text = shrimply_components_core::text::limited_text(&entered, self.ivars().max_length);
            if text != entered { field.setStringValue(&NSString::from_str(&text)); }
            self.ivars().commit.borrow_mut().changed(text.clone());
            on_change(text);
        }

        #[unsafe(method(controlTextDidEndEditing:))]
        fn ended(&self, notification: &NSNotification) {
            if !matches!(&self.ivars().submit, SingleSubmit::Change(_)) { return; }
            let field = notification.object().expect("text notification sender")
                .downcast::<NSTextField>().expect("text notification must contain a text field");
            self.commit(&field);
        }
    }

    impl SingleTarget {
        #[unsafe(method(commit:))]
        fn commit_action(&self, sender: &NSTextField) {
            match &self.ivars().submit {
                SingleSubmit::Change(_) => self.commit(sender),
                SingleSubmit::Add => {
                    let text = sender.stringValue().to_string();
                    sender.setStringValue(&NSString::from_str(""));
                    if !text.trim().is_empty() { (self.ivars().on_commit)(text); }
                }
                SingleSubmit::Replace => (self.ivars().on_commit)(sender.stringValue().to_string()),
            }
        }
    }
);

impl SingleTarget {
    fn commit(&self, field: &NSTextField) {
        if self.ivars().commit.borrow_mut().take_commit() {
            (self.ivars().on_commit)(field.stringValue().to_string());
        }
    }
}

pub struct SingleLineTextInput {
    root: Retained<objc2_app_kit::NSView>,
    field: Retained<NSTextField>,
}

impl SingleLineTextInput {
    pub fn new(
        value: &str,
        placeholder: Option<&str>,
        max_length: Option<usize>,
        on_change: impl Fn(String) + 'static,
        on_commit: impl Fn(String) + 'static,
        mtm: MainThreadMarker,
    ) -> Self {
        Self::build(
            value,
            placeholder,
            max_length,
            SingleSubmit::Change(Box::new(on_change)),
            Box::new(on_commit),
            mtm,
        )
    }

    pub fn submit(
        placeholder: &str,
        on_submit: impl Fn(String) + 'static,
        mtm: MainThreadMarker,
    ) -> Self {
        Self::build(
            "",
            Some(placeholder),
            None,
            SingleSubmit::Add,
            Box::new(on_submit),
            mtm,
        )
    }

    pub fn submit_value(
        value: &str,
        placeholder: &str,
        on_submit: impl Fn(String) + 'static,
        mtm: MainThreadMarker,
    ) -> Self {
        Self::build(
            value,
            Some(placeholder),
            None,
            SingleSubmit::Replace,
            Box::new(on_submit),
            mtm,
        )
    }

    fn build(
        value: &str,
        placeholder: Option<&str>,
        max_length: Option<usize>,
        submit: SingleSubmit,
        on_commit: Box<dyn Fn(String)>,
        mtm: MainThreadMarker,
    ) -> Self {
        let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), NSRect::ZERO);
        field.setStringValue(&NSString::from_str(
            &shrimply_components_core::text::limited_text(value, max_length),
        ));
        field.setPlaceholderString(placeholder.map(NSString::from_str).as_deref());
        if !matches!(&submit, SingleSubmit::Change(_)) {
            field
                .cell()
                .expect("text field cell")
                .setSendsActionOnEndEditing(false);
        }
        let target = SingleTarget::alloc(mtm).set_ivars(SingleTargetIvars {
            commit: RefCell::new(shrimply_components_core::text::TextCommit::new(value)),
            max_length,
            submit,
            on_commit,
        });
        let target: Retained<SingleTarget> = unsafe { msg_send![super(target), init] };
        unsafe {
            field.setTarget(Some(&target));
            field.setAction(Some(sel!(commit:)));
            field.setDelegate(Some(ProtocolObject::from_ref(&*target)));
            retain_target(&*field, &target, &SINGLE_TARGET_KEY);
        }
        let root = objc2_app_kit::NSView::new(mtm);
        field.setTranslatesAutoresizingMaskIntoConstraints(false);
        root.addSubview(&field);
        for constraint in [
            field
                .leadingAnchor()
                .constraintEqualToAnchor(&root.leadingAnchor()),
            field
                .trailingAnchor()
                .constraintEqualToAnchor(&root.trailingAnchor()),
            field
                .centerYAnchor()
                .constraintEqualToAnchor(&root.centerYAnchor()),
            field
                .heightAnchor()
                .constraintEqualToConstant(field.intrinsicContentSize().height),
        ] {
            constraint.setActive(true);
        }
        Self { root, field }
    }

    pub fn view(&self) -> &objc2_app_kit::NSView {
        &self.root
    }

    pub fn field(&self) -> &NSTextField {
        &self.field
    }
}

struct MultilineTargetIvars {
    commit: RefCell<shrimply_components_core::text::TextCommit>,
    syncing: Cell<bool>,
    max_length: Option<usize>,
    on_change: Rc<dyn Fn(String) -> bool>,
    on_commit: Rc<dyn Fn()>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = MultilineTargetIvars]
    struct MultilineTarget;

    unsafe impl NSObjectProtocol for MultilineTarget {}
    unsafe impl NSTextDelegate for MultilineTarget {
        #[unsafe(method(textDidChange:))]
        fn changed(&self, notification: &NSNotification) {
            if self.ivars().syncing.get() {
                return;
            }
            let view = notification
                .object()
                .expect("text notification sender")
                .downcast::<NSTextView>()
                .expect("text notification must contain a text view");
            let entered = view.string().to_string();
            let text =
                shrimply_components_core::text::limited_text(&entered, self.ivars().max_length);
            if text != entered {
                self.ivars().syncing.set(true);
                view.setString(&NSString::from_str(&text));
                self.ivars().syncing.set(false);
            }
            let marks = shrimply_components_core::text::typo_marks(&text);
            view.setToolTip(
                (!marks.is_empty())
                    .then(|| {
                        NSString::from_str(
                            &marks
                                .into_iter()
                                .map(|mark| mark.message)
                                .collect::<Vec<_>>()
                                .join("\n"),
                        )
                    })
                    .as_deref(),
            );
            if (self.ivars().on_change)(text.clone()) {
                self.ivars().commit.borrow_mut().changed(text);
            }
        }

        #[unsafe(method(textDidEndEditing:))]
        fn ended(&self, _notification: &NSNotification) {
            self.commit();
        }
    }
    unsafe impl NSTextViewDelegate for MultilineTarget {}
);

impl MultilineTarget {
    fn commit(&self) {
        if self.ivars().commit.borrow_mut().take_commit() {
            (self.ivars().on_commit)();
        }
    }
}

pub struct MultilineTextInput {
    scroll: Retained<NSScrollView>,
    view: Retained<NSTextView>,
}

impl MultilineTextInput {
    pub fn new(
        value: &str,
        min_content_height: f64,
        max_length: Option<usize>,
        on_change: impl Fn(String) -> bool + 'static,
        on_commit: impl Fn() + 'static,
        mtm: MainThreadMarker,
    ) -> Self {
        Self::build(
            value,
            min_content_height,
            max_length,
            on_change,
            on_commit,
            mtm,
        )
    }

    fn build(
        value: &str,
        min_content_height: f64,
        max_length: Option<usize>,
        on_change: impl Fn(String) -> bool + 'static,
        on_commit: impl Fn() + 'static,
        mtm: MainThreadMarker,
    ) -> Self {
        let view = NSTextView::initWithFrame(
            NSTextView::alloc(mtm),
            NSRect::new(
                objc2_foundation::NSPoint::ZERO,
                NSSize::new(400.0, min_content_height),
            ),
        );
        view.setString(&NSString::from_str(
            &shrimply_components_core::text::limited_text(value, max_length),
        ));
        view.setRichText(false);
        view.setContinuousSpellCheckingEnabled(true);
        let target = MultilineTarget::alloc(mtm).set_ivars(MultilineTargetIvars {
            commit: RefCell::new(shrimply_components_core::text::TextCommit::new(value)),
            syncing: Cell::new(false),
            max_length,
            on_change: Rc::new(on_change),
            on_commit: Rc::new(on_commit),
        });
        let target: Retained<MultilineTarget> = unsafe { msg_send![super(target), init] };
        view.setDelegate(Some(ProtocolObject::from_ref(&*target)));
        retain_target(&*view, &target, &MULTILINE_TARGET_KEY);
        let scroll = NSScrollView::initWithFrame(
            NSScrollView::alloc(mtm),
            NSRect::new(
                objc2_foundation::NSPoint::ZERO,
                NSSize::new(400.0, min_content_height),
            ),
        );
        scroll.setHasVerticalScroller(true);
        scroll.setBorderType(objc2_app_kit::NSBorderType::BezelBorder);
        scroll.setDocumentView(Some(&view));
        scroll
            .heightAnchor()
            .constraintEqualToConstant(min_content_height)
            .setActive(true);
        Self { scroll, view }
    }

    pub fn view(&self) -> &NSScrollView {
        &self.scroll
    }

    pub fn set_text(&self, text: &str) {
        self.view.setString(&NSString::from_str(text));
    }
}

fn retain_target<T: objc2::Message, U: objc2::Message>(
    object: &T,
    target: &Retained<U>,
    key: &'static u8,
) {
    unsafe {
        objc_setAssociatedObject(
            std::ptr::from_ref(object).cast_mut().cast(),
            std::ptr::from_ref(key).cast::<c_void>(),
            Retained::as_ptr(target).cast_mut().cast(),
            OBJC_ASSOCIATION_RETAIN_NONATOMIC,
        );
    }
}
