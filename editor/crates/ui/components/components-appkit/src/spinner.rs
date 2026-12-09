use objc2::rc::Retained;
use objc2::{MainThreadOnly, define_class, msg_send, runtime::NSObjectProtocol};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSColor, NSControlSize,
    NSImageScaling, NSImageView, NSProgressIndicator, NSProgressIndicatorStyle, NSView,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect};
use std::cell::Cell;

pub struct Spinner {
    view: Retained<NSProgressIndicator>,
}

impl Spinner {
    pub fn new(mtm: MainThreadMarker) -> Self {
        Self::with_size(None, mtm)
    }

    fn with_size(size: Option<f64>, mtm: MainThreadMarker) -> Self {
        let view = NSProgressIndicator::new(mtm);
        view.setStyle(NSProgressIndicatorStyle::Spinning);
        view.setControlSize(NSControlSize::Small);
        view.setIndeterminate(true);
        view.setDisplayedWhenStopped(false);
        view.sizeToFit();
        let intrinsic = view.frame().size;
        view.widthAnchor()
            .constraintEqualToConstant(size.unwrap_or(intrinsic.width))
            .setActive(true);
        view.heightAnchor()
            .constraintEqualToConstant(size.unwrap_or(intrinsic.height))
            .setActive(true);
        Self { view }
    }

    pub fn view(&self) -> &NSProgressIndicator {
        &self.view
    }

    pub fn set_active(&self, active: bool) {
        unsafe {
            if active {
                self.view.startAnimation(None);
            } else {
                self.view.stopAnimation(None);
            }
        }
    }
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    struct ActivityIndicatorView;

    unsafe impl NSObjectProtocol for ActivityIndicatorView {}
    impl ActivityIndicatorView {
        #[unsafe(method(hitTest:))]
        fn hit_test(&self, _point: NSPoint) -> Option<&NSView> {
            None
        }
    }
);

/// A fixed-size activity slot for a symbolic indicator.
pub struct ActivityIndicator {
    view: Retained<ActivityIndicatorView>,
    icon: Retained<NSImageView>,
    spinner: Spinner,
    busy: Cell<bool>,
}

impl ActivityIndicator {
    pub fn new(
        name: &str,
        label: &str,
        icon_size: f64,
        spinner_size: f64,
        mtm: MainThreadMarker,
    ) -> Self {
        let view: Retained<ActivityIndicatorView> =
            unsafe { msg_send![ActivityIndicatorView::alloc(mtm), initWithFrame: NSRect::ZERO] };
        let icon =
            NSImageView::imageViewWithImage(&crate::sized_symbol(name, label, icon_size), mtm);
        icon.setImageScaling(NSImageScaling::ScaleNone);
        let size = icon_size.max(spinner_size);
        view.widthAnchor()
            .constraintEqualToConstant(size)
            .setActive(true);
        view.heightAnchor()
            .constraintEqualToConstant(size)
            .setActive(true);
        for constraint in [
            icon.widthAnchor().constraintEqualToConstant(icon_size),
            icon.heightAnchor().constraintEqualToConstant(icon_size),
        ] {
            constraint.setActive(true);
        }
        center_in(&view, &icon);
        let spinner = Spinner::with_size(Some(spinner_size), mtm);
        spinner.view().setHidden(true);
        center_in(&view, spinner.view());
        Self {
            view,
            icon,
            spinner,
            busy: Cell::new(false),
        }
    }

    pub fn mount(&self, container: &NSView) {
        center_in(container, &self.view);
    }

    pub fn set_tint(&self, color: Option<&NSColor>) {
        self.icon.setContentTintColor(color);
    }

    pub fn set_on_accent(&self, on_accent: bool) {
        let spinner = self.spinner.view();
        if spinner.appearance().is_some() == on_accent {
            return;
        }
        // Dark Aqua gives the native spinner a light foreground over the selected fill.
        let appearance = on_accent.then(|| {
            NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua })
                .expect("standard dark appearance")
        });
        spinner.setAppearance(appearance.as_deref());
    }

    pub fn set_busy(&self, busy: bool) {
        if self.busy.replace(busy) == busy {
            return;
        }
        self.icon.setHidden(busy);
        self.spinner.view().setHidden(!busy);
        self.spinner.set_active(busy);
    }
}

fn center_in(container: &NSView, child: &NSView) {
    child.setTranslatesAutoresizingMaskIntoConstraints(false);
    container.addSubview(child);
    child
        .centerXAnchor()
        .constraintEqualToAnchor(&container.centerXAnchor())
        .setActive(true);
    child
        .centerYAnchor()
        .constraintEqualToAnchor(&container.centerYAnchor())
        .setActive(true);
}
