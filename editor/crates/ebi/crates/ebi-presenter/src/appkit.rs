use crate::{Player, WINDOW_SIZE};
use block2::RcBlock;
use ebi_render::Frame;
use objc2::{
    AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained,
    runtime::ProtocolObject,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEvent,
    NSEventMask, NSEventModifierFlags, NSEventType, NSF11FunctionKey as F11, NSImage,
    NSImageScaling, NSImageView, NSLeftArrowFunctionKey as LEFT,
    NSPageDownFunctionKey as PAGE_DOWN, NSPageUpFunctionKey as PAGE_UP,
    NSRightArrowFunctionKey as RIGHT, NSWindow, NSWindowCollectionBehavior, NSWindowDelegate,
    NSWindowStyleMask,
};
use objc2_core_foundation::CFData;
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
    kCGColorSpaceSRGB,
};
use objc2_foundation::{
    NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSTimer,
};
use std::{
    cell::RefCell,
    ptr::{self, NonNull},
    rc::Rc,
    time::{Duration, Instant},
};

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct WindowDelegate;

    unsafe impl NSObjectProtocol for WindowDelegate {}
    unsafe impl NSWindowDelegate for WindowDelegate {
        #[unsafe(method(windowWillClose:))]
        fn window_closed(&self, _notification: &NSNotification) {
            let app = NSApplication::sharedApplication(self.mtm());
            app.stop(None);
            if let Some(event) = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
                NSEventType::ApplicationDefined, NSPoint::ZERO, NSEventModifierFlags::empty(), 0.0, 0, None, 0, 0, 0,
            ) {
                app.postEvent_atStart(&event, true);
            }
        }
    }
);

pub fn run(title: &str, player: Player) -> Result<(), String> {
    let mtm = MainThreadMarker::new().expect("Ebi Presenter requires the main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let bounds = NSRect::new(
        NSPoint::ZERO,
        NSSize::new(f64::from(WINDOW_SIZE.0), f64::from(WINDOW_SIZE.1)),
    );
    let window = unsafe {
        let w = NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            bounds,
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable,
            NSBackingStoreType::Buffered,
            false,
        );
        w.setReleasedWhenClosed(false);
        w
    };
    window.setTitle(&NSString::from_str(title));
    window.setBackgroundColor(Some(&NSColor::blackColor()));
    window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary);
    let image_view = NSImageView::initWithFrame(NSImageView::alloc(mtm), bounds);
    image_view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
    window.setContentView(Some(&image_view));
    let delegate: Retained<WindowDelegate> =
        unsafe { msg_send![super(WindowDelegate::alloc(mtm).set_ivars(())), init] };
    window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    let interval = player.frame_period()?;
    let stage = Rc::new(AppStage {
        player: RefCell::new(player),
        window,
        image_view,
        interval,
        timer: RefCell::new(None),
    });
    let keys = RcBlock::new({
        let stage = stage.clone();
        move |event: NonNull<NSEvent>| {
            if stage.key(unsafe { event.as_ref() }) {
                ptr::null_mut()
            } else {
                event.as_ptr()
            }
        }
    });
    let monitor = unsafe {
        NSEvent::addLocalMonitorForEventsMatchingMask_handler(
            NSEventMask::KeyDown | NSEventMask::KeyUp,
            &keys,
        )
    }
    .ok_or("could not install Ebi Presenter keyboard controls")?;
    stage.window.center();
    stage.window.makeKeyAndOrderFront(None);
    app.activate();
    let now = Instant::now();
    stage.player.borrow_mut().next(now);
    stage.refresh(now);
    if !stage.player.borrow().failed() {
        app.run();
    }
    unsafe { NSEvent::removeMonitor(&monitor) };
    if let Some(timer) = stage.timer.borrow_mut().take() {
        timer.invalidate();
    }
    stage.player.borrow_mut().finish()
}

struct AppStage {
    player: RefCell<Player>,
    window: Retained<NSWindow>,
    image_view: Retained<NSImageView>,
    interval: Duration,
    timer: RefCell<Option<Retained<NSTimer>>>,
}

impl AppStage {
    fn key(self: &Rc<Self>, event: &NSEvent) -> bool {
        if !self.window.isKeyWindow()
            || event.modifierFlags().intersects(
                NSEventModifierFlags::Command
                    | NSEventModifierFlags::Control
                    | NSEventModifierFlags::Option,
            )
        {
            return false;
        }
        let Some(key) = event
            .charactersIgnoringModifiers()
            .and_then(|k| k.to_string().chars().next())
            .map(u32::from)
        else {
            return false;
        };
        let released = event.r#type() == NSEventType::KeyUp;
        let now = Instant::now();
        match key {
            RIGHT | PAGE_DOWN | 0x20 if released => {
                self.player.borrow_mut().next(now);
                self.refresh(now);
            }
            LEFT | PAGE_UP if released => {
                self.player.borrow_mut().previous();
                self.refresh(now);
            }
            F11 | 0x1b
                if released
                    && (key == F11
                        || self
                            .window
                            .styleMask()
                            .contains(NSWindowStyleMask::FullScreen)) =>
            {
                self.window.toggleFullScreen(None);
            }
            RIGHT | PAGE_DOWN | 0x20 | LEFT | PAGE_UP | F11 | 0x1b => {}
            _ => return false,
        }
        true
    }

    fn draw(&self, now: Instant) -> bool {
        self.player.borrow_mut().step(
            now,
            |frame| {
                self.image_view.setImage(Some(&native_image(&frame)?));
                Ok(())
            },
            || self.window.close(),
        )
    }

    fn refresh(self: &Rc<Self>, now: Instant) {
        if self.draw(now) && self.timer.borrow().is_none() {
            let stage = Rc::downgrade(self);
            let tick = RcBlock::new(move |timer: NonNull<NSTimer>| {
                if let Some(stage) = stage.upgrade() {
                    if stage.draw(Instant::now()) {
                        return;
                    }
                    stage.timer.borrow_mut().take();
                }
                unsafe { timer.as_ref() }.invalidate();
            });
            let timer = unsafe {
                NSTimer::scheduledTimerWithTimeInterval_repeats_block(
                    self.interval.as_secs_f64(),
                    true,
                    &tick,
                )
            };
            self.timer.replace(Some(timer));
        }
    }
}

fn native_image(frame: &Frame) -> Result<Retained<NSImage>, String> {
    let (w, h) = (frame.width as usize, frame.height as usize);
    let data = CFData::from_bytes(&frame.rgba);
    let provider =
        CGDataProvider::with_cf_data(Some(&data)).ok_or("cannot read Ebi frame pixels")?;
    let color_space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))
        .ok_or("cannot create the sRGB color space")?;
    let image = unsafe {
        CGImage::new(
            w,
            h,
            u8::BITS as usize,
            u32::BITS as usize,
            w * 4,
            Some(&color_space),
            CGBitmapInfo(CGImageAlphaInfo::NoneSkipLast.0),
            Some(&provider),
            ptr::null(),
            true,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
    .ok_or("cannot create the Ebi frame image")?;
    Ok(NSImage::initWithCGImage_size(
        NSImage::alloc(),
        &image,
        NSSize::new(f64::from(frame.width), f64::from(frame.height)),
    ))
}
