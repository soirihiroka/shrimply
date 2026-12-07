use objc2::rc::Retained;
use objc2::{MainThreadOnly, define_class, msg_send, runtime::NSObjectProtocol};
use objc2_app_kit::{
    NSColor, NSControlSize, NSImageView, NSProgressIndicator, NSProgressIndicatorStyle, NSView,
};
use objc2_foundation::{MainThreadMarker, NSNumber, NSPoint, NSRect, ns_string};
use objc2_quartz_core::{
    CABasicAnimation, CAMediaTiming, CAMediaTimingFunction, kCAMediaTimingFunctionLinear,
};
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

#[derive(Clone, Copy)]
pub enum ActivityStyle {
    Spinner,
    RotateIcon,
}

/// A fixed-size activity slot for a symbolic indicator.
pub struct ActivityIndicator {
    view: Retained<ActivityIndicatorView>,
    icon: Retained<NSImageView>,
    spinner: Option<Spinner>,
    busy: Cell<bool>,
}

impl ActivityIndicator {
    pub fn new(
        name: &str,
        label: &str,
        size: f64,
        style: ActivityStyle,
        mtm: MainThreadMarker,
    ) -> Self {
        let view: Retained<ActivityIndicatorView> = unsafe {
            msg_send![super(ActivityIndicatorView::alloc(mtm)), initWithFrame: NSRect::ZERO]
        };
        view.setClipsToBounds(true);
        let icon = NSImageView::imageViewWithImage(&crate::symbol(name, label), mtm);
        icon.setWantsLayer(true);
        view.widthAnchor()
            .constraintEqualToConstant(size)
            .setActive(true);
        view.heightAnchor()
            .constraintEqualToConstant(size)
            .setActive(true);
        for constraint in [
            icon.widthAnchor().constraintEqualToConstant(size),
            icon.heightAnchor().constraintEqualToConstant(size),
        ] {
            constraint.setActive(true);
        }
        center_in(&view, &icon);
        let spinner = match style {
            ActivityStyle::Spinner => {
                let spinner = Spinner::with_size(Some(size), mtm);
                spinner.view().setHidden(true);
                center_in(&view, spinner.view());
                Some(spinner)
            }
            ActivityStyle::RotateIcon => None,
        };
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

    pub fn set_busy(&self, busy: bool) {
        if self.busy.replace(busy) == busy {
            return;
        }
        if let Some(spinner) = &self.spinner {
            self.icon.setHidden(busy);
            spinner.view().setHidden(!busy);
            spinner.set_active(busy);
            return;
        }

        let layer = self.icon.layer().expect("activity icon is layer backed");
        let key = ns_string!("activityIconRotation");
        if busy {
            let animation =
                CABasicAnimation::animationWithKeyPath(Some(ns_string!("transform.rotation.z")));
            animation.setDuration(1.0);
            animation.setRepeatCount(f32::INFINITY);
            animation.setTimingFunction(Some(&CAMediaTimingFunction::functionWithName(unsafe {
                kCAMediaTimingFunctionLinear
            })));
            unsafe {
                animation.setFromValue(Some(&NSNumber::new_f64(0.0)));
                animation.setToValue(Some(&NSNumber::new_f64(std::f64::consts::TAU)));
            }
            layer.addAnimation_forKey(&animation, Some(key));
        } else {
            layer.removeAnimationForKey(key);
        }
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
