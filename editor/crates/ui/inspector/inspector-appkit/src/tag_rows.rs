use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::{NSButton, NSUserInterfaceLayoutDirection, NSView, NSViewNoIntrinsicMetric};
use objc2_foundation::{MainThreadMarker, NSObjectProtocol, NSPoint, NSRect, NSSize};
use std::cell::Cell;

const SPACING: f64 = 4.0;

pub(super) struct Ivars {
    buttons: Vec<(Retained<NSButton>, NSSize)>,
    height: Cell<f64>,
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Ivars]
    pub(super) struct TagRows;

    unsafe impl NSObjectProtocol for TagRows {}

    impl TagRows {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        #[unsafe(method(intrinsicContentSize))]
        fn intrinsic_size(&self) -> NSSize {
            NSSize::new(unsafe { NSViewNoIntrinsicMetric }, self.ivars().height.get())
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            let width_changed = size.width != self.frame().size.width;
            unsafe { let _: () = msg_send![super(self), setFrameSize: size]; }
            if width_changed {
                self.setNeedsLayout(true);
            }
        }

        #[unsafe(method(layout))]
        fn layout(&self) {
            unsafe { let _: () = msg_send![super(self), layout]; }
            let available = self.bounds().size.width;
            if available <= 0.0 {
                return;
            }
            let rtl = self.userInterfaceLayoutDirection() == NSUserInterfaceLayoutDirection::RightToLeft;
            let (mut x, mut y, mut row_height) = (0.0, 0.0, 0.0_f64);
            for (button, size) in &self.ivars().buttons {
                let width = size.width.min(available);
                if x > 0.0 && x + width > available {
                    x = 0.0;
                    y += row_height + SPACING;
                    row_height = 0.0;
                }
                let left = if rtl { available - x - width } else { x };
                button.setFrame(NSRect::new(NSPoint::new(left, y), NSSize::new(width, size.height)));
                x += width + SPACING;
                row_height = row_height.max(size.height);
            }
            let height = y + row_height;
            if self.ivars().height.replace(height) != height {
                self.invalidateIntrinsicContentSize();
            }
        }
    }
);

impl TagRows {
    pub(super) fn new(buttons: Vec<Retained<NSButton>>, mtm: MainThreadMarker) -> Retained<Self> {
        let buttons: Vec<_> = buttons
            .into_iter()
            .map(|button| {
                let size = button.intrinsicContentSize();
                (button, size)
            })
            .collect();
        let height = buttons
            .iter()
            .map(|(_, size)| size.height)
            .fold(0.0, f64::max);
        let rows = Self::alloc(mtm).set_ivars(Ivars {
            buttons,
            height: Cell::new(height),
        });
        let rows: Retained<Self> = unsafe { msg_send![super(rows), initWithFrame: NSRect::ZERO] };
        for (button, _) in &rows.ivars().buttons {
            button.setTranslatesAutoresizingMaskIntoConstraints(false);
            rows.addSubview(button);
        }
        rows
    }
}
