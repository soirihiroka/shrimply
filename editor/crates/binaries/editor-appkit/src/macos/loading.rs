use super::*;
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSColor, NSEvent, NSEventModifierFlags, NSEventType, NSFont,
    NSGraphicsContext, NSImage, NSImageInterpolation, NSImageScaling, NSImageView,
    NSLayoutConstraint, NSStackView, NSTextField, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSData, NSSize};
use objc2_quartz_core::kCAFilterNearest;
use shrimply_cross_ui_core::editor::{LoadEvent, VersionChoice};
use shrimply_project_document::project::{
    CanvasSize, DEFAULT_CANVAS_SIZE, DEFAULT_PROJECT_FPS, MAX_CANVAS_DIMENSION,
    MIN_CANVAS_DIMENSION, frame_rate_choices,
};

const SHRIMP_SIZE: NSSize = NSSize::new(160.0, 180.0);
const CONTENT_SPACING: f64 = 16.0;
const SUBTITLE_WIDTH: f64 = 480.0;

// AppKit handles GIF playback; disable interpolation to preserve the pixel art.
define_class!(
    #[unsafe(super(NSImageView))]
    #[thread_kind = MainThreadOnly]
    struct LoadingImage;

    unsafe impl NSObjectProtocol for LoadingImage {}

    impl LoadingImage {
        #[unsafe(method(drawRect:))]
        fn draw_rect(&self, rect: NSRect) {
            let context = NSGraphicsContext::currentContext().expect("loading drawing context");
            context.saveGraphicsState();
            context.setImageInterpolation(NSImageInterpolation::None);
            unsafe { let _: () = msg_send![super(self), drawRect: rect]; }
            context.restoreGraphicsState();
        }

    }
);

pub(super) struct View {
    pub root: Retained<NSView>,
    image: Retained<LoadingImage>,
    heading: Retained<NSTextField>,
}

impl View {
    pub fn new(path: &Path, mtm: MainThreadMarker) -> Self {
        let root = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(NSPoint::ZERO, layout::WINDOW_SIZE),
        );
        root.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        root.setWantsLayer(true);
        root.layer()
            .expect("loading background layer")
            .setBackgroundColor(Some(&NSColor::windowBackgroundColor().CGColor()));
        let image: Retained<LoadingImage> = unsafe {
            msg_send![LoadingImage::alloc(mtm), initWithFrame: NSRect::new(NSPoint::ZERO, SHRIMP_SIZE)]
        };
        image.setWantsLayer(true);
        let layer = image.layer().expect("loading image layer");
        unsafe {
            layer.setMinificationFilter(kCAFilterNearest);
            layer.setMagnificationFilter(kCAFilterNearest);
        }
        let gif = NSImage::initWithData(
            NSImage::alloc(),
            &NSData::with_bytes(include_bytes!(
                "../../../../../../assets/loading-shrimp.gif"
            )),
        )
        .expect("bundled loading animation must decode");
        image.setImage(Some(&gif));
        image.setImageScaling(NSImageScaling::ScaleAxesIndependently);
        image.setAnimates(true);
        image.setTranslatesAutoresizingMaskIntoConstraints(false);
        image
            .widthAnchor()
            .constraintEqualToConstant(SHRIMP_SIZE.width)
            .setActive(true);
        image
            .heightAnchor()
            .constraintEqualToConstant(SHRIMP_SIZE.height)
            .setActive(true);
        let heading = NSTextField::labelWithString(ns_string!("Loading project…"), mtm);
        heading.setFont(Some(
            &NSFont::boldSystemFontOfSize(NSFont::systemFontSize()),
        ));
        let filename = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        let subtitle = NSTextField::labelWithString(&NSString::from_str(&filename), mtm);
        subtitle.setTextColor(Some(&NSColor::secondaryLabelColor()));
        subtitle.setLineBreakMode(objc2_app_kit::NSLineBreakMode::ByTruncatingMiddle);
        subtitle
            .widthAnchor()
            .constraintLessThanOrEqualToConstant(SUBTITLE_WIDTH)
            .setActive(true);
        let stack = NSStackView::new(mtm);
        stack.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        stack.setSpacing(CONTENT_SPACING);
        stack.setAlignment(objc2_app_kit::NSLayoutAttribute::CenterX);
        stack.setTranslatesAutoresizingMaskIntoConstraints(false);
        stack.addArrangedSubview(&image);
        stack.addArrangedSubview(&heading);
        stack.addArrangedSubview(&subtitle);
        root.addSubview(&stack);
        NSLayoutConstraint::activateConstraints(&NSArray::from_retained_slice(&[
            stack
                .centerXAnchor()
                .constraintEqualToAnchor(&root.centerXAnchor()),
            stack
                .centerYAnchor()
                .constraintEqualToAnchor(&root.centerYAnchor()),
        ]));
        Self {
            root,
            image,
            heading,
        }
    }

    pub fn set_status(&self, status: &str) {
        self.heading.setStringValue(&NSString::from_str(status));
    }
}

impl Editor {
    pub(super) fn begin_project_load(&self) {
        let event = self.ivars().project_loader.borrow_mut().begin();
        self.handle_load_event(event);
    }

    pub(super) fn poll_project_load(&self) {
        let event = self.ivars().project_loader.borrow_mut().poll();
        if let Some(event) = event {
            self.handle_load_event(event);
        }
    }

    fn handle_load_event(&self, mut event: LoadEvent) {
        let mtm = self.mtm();
        let window = self.ivars().window.get().expect("loading window installed");
        loop {
            event = match event {
                LoadEvent::ConfirmTrust(review) => {
                    let decision = trust::confirm(&review, mtm);
                    self.ivars()
                        .project_loader
                        .borrow_mut()
                        .confirm_trust(decision)
                }
                LoadEvent::ConfirmVersion(prompt) => {
                    let alert = NSAlert::new(mtm);
                    alert.setMessageText(ns_string!("Service Version Mismatch"));
                    alert.setInformativeText(&NSString::from_str(&prompt.to_string()));
                    alert.addButtonWithTitle(ns_string!("Close"));
                    let can_open_anyway = prompt.can_open_anyway();
                    if can_open_anyway {
                        alert.addButtonWithTitle(ns_string!("Open Anyway"));
                    }
                    if let Some(action) = &prompt.action {
                        alert.addButtonWithTitle(&NSString::from_str(action.label()));
                    }
                    let match_response = if can_open_anyway {
                        NSAlertThirdButtonReturn
                    } else {
                        NSAlertSecondButtonReturn
                    };
                    let response = alert.runModal();
                    let choice = if can_open_anyway && response == NSAlertSecondButtonReturn {
                        VersionChoice::Force
                    } else if response == match_response && prompt.action.is_some() {
                        VersionChoice::Match
                    } else {
                        VersionChoice::Close
                    };
                    self.ivars()
                        .project_loader
                        .borrow_mut()
                        .confirm_version(choice)
                }
                LoadEvent::ConfirmKdenlive => {
                    let convert = confirm(
                        mtm,
                        "Convert Kdenlive Project?",
                        "Unsupported content may be changed or omitted.",
                        "Convert",
                    );
                    self.ivars()
                        .project_loader
                        .borrow_mut()
                        .confirm_kdenlive(convert)
                }
                LoadEvent::ChooseOtioSettings => {
                    let settings = otio_settings(mtm);
                    self.ivars()
                        .project_loader
                        .borrow_mut()
                        .choose_otio_settings(settings)
                }
                LoadEvent::ConfirmFrameGridRepair => {
                    let repair = confirm(
                        mtm,
                        "Project Timing Needs Repair",
                        "Some clips are outside the project frame grid. Shrimply can align their boundaries and save a new project.",
                        "Repair",
                    );
                    self.ivars()
                        .project_loader
                        .borrow_mut()
                        .confirm_frame_grid_repair(repair)
                }
                LoadEvent::ChooseDestination {
                    title,
                    suggested_name,
                } => {
                    let suggested = self.ivars().project_path.with_file_name(suggested_name);
                    let destination = match save::choose(window, title, &suggested) {
                        Ok(value) => value.map(|(path, scope)| {
                            self.ivars().import_destination.replace(Some(scope));
                            path
                        }),
                        Err(error) => return self.fail_startup(&error),
                    };
                    self.ivars()
                        .project_loader
                        .borrow_mut()
                        .choose_destination(destination)
                }
                LoadEvent::ImportWarnings(warnings) => {
                    self.show_error(&format!("Import warnings\n\n{}", warnings.join("\n")));
                    self.ivars()
                        .project_loader
                        .borrow_mut()
                        .acknowledge_warnings()
                }
                LoadEvent::Progress(status) => {
                    self.ivars()
                        .loading
                        .borrow()
                        .as_ref()
                        .expect("loading view installed")
                        .set_status(status);
                    return;
                }
                LoadEvent::Ready {
                    project, forced, ..
                } => {
                    let session = match EditorSession::new(*project, &forced) {
                        Ok(session) => Rc::new(session),
                        Err(error) => return self.fail_startup(&error),
                    };
                    window.setTitle(&NSString::from_str(&session.title().text));
                    self.ivars()
                        .session
                        .set(session)
                        .unwrap_or_else(|_| panic!("session already installed"));
                    let layout = layout::build(self);
                    // Keep editor controls out of the window until its first frame is ready.
                    self.ivars()
                        .layout
                        .set(layout)
                        .unwrap_or_else(|_| panic!("layout already installed"));
                    return;
                }
                LoadEvent::Error { heading, body } => {
                    return self.fail_startup(&format!("{heading}: {body}"));
                }
                LoadEvent::Canceled => return self.stop_loading(Ok(false)),
                LoadEvent::HandedOff => return self.stop_loading(Ok(true)),
            };
        }
    }

    pub(super) fn poll_preview_startup(&self) {
        use shrimply_preview_render_metal::StartupStatus;
        let mut status = StartupStatus::Ready;
        for canvas in &self
            .ivars()
            .layout
            .get()
            .expect("layout installed")
            .canvases
        {
            match canvas.poll_startup() {
                Err(error) => {
                    self.fail_startup(&error);
                    return;
                }
                Ok(StartupStatus::CompilingShaders) => {
                    status = StartupStatus::CompilingShaders;
                    break;
                }
                Ok(StartupStatus::PreparingPreview) => status = StartupStatus::PreparingPreview,
                Ok(StartupStatus::Ready) => {}
            }
        }
        if status != StartupStatus::Ready {
            self.ivars()
                .loading
                .borrow()
                .as_ref()
                .expect("loading view installed")
                .set_status(match status {
                    StartupStatus::CompilingShaders => "Compiling Metal shaders…",
                    StartupStatus::PreparingPreview => "Preparing preview…",
                    StartupStatus::Ready => unreachable!(),
                });
            return;
        }
        let loading = self
            .ivars()
            .loading
            .borrow_mut()
            .take()
            .expect("loading view installed");
        loading.image.setAnimates(false);
        let window = self.ivars().window.get().expect("window installed");
        let layout = self.ivars().layout.get().expect("layout installed");
        layout.root.view().setFrame(loading.root.bounds());
        window.setContentViewController(Some(&layout.root));
        window.makeFirstResponder(None);
        let toolbar = window.toolbar().expect("toolbar installed");
        for (index, identifier) in menus::toolbar_identifiers().iter().enumerate() {
            toolbar.insertItemWithItemIdentifier_atIndex(&identifier, index as isize);
        }
        menus::install(self);
        self.sync_panels();
        self.install_fullscreen_events();
        if std::env::var_os("SHRIMPLY_VERIFY_SCOPE_DIVIDER").is_some() {
            unsafe {
                NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                    0.8,
                    self,
                    sel!(verifyScopeDivider:),
                    None,
                    false,
                );
            }
        }
        self.ivars().outcome.set(Ok(true));
    }

    pub(super) fn fail_startup(&self, error: &str) {
        if let Some(display_link) = self.ivars().display_link.get() {
            display_link.invalidate();
        }
        if let Some(timer) = self.ivars().session_timer.get() {
            timer.invalidate();
        }
        self.show_error(error);
        self.stop_loading(Err(()));
    }

    pub(super) fn stop_loading(&self, outcome: Result<bool, ()>) {
        self.ivars().outcome.set(outcome);
        if let Some(display_link) = self.ivars().display_link.get() {
            display_link.invalidate();
        }
        if let Some(timer) = self.ivars().session_timer.get() {
            timer.invalidate();
        }
        let app = NSApplication::sharedApplication(self.mtm());
        app.stop(None);
        // A callback can stop the run loop while it is waiting for its next event.
        let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
            NSEventType::ApplicationDefined, NSPoint::ZERO, NSEventModifierFlags::empty(),
            0.0, 0, None, 0, 0, 0,
        ).expect("application wake event");
        app.postEvent_atStart(&event, true);
    }
}

fn confirm(mtm: MainThreadMarker, title: &str, body: &str, action: &str) -> bool {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(body));
    alert.addButtonWithTitle(ns_string!("Cancel"));
    alert.addButtonWithTitle(&NSString::from_str(action));
    alert.runModal() == NSAlertSecondButtonReturn
}

fn otio_settings(mtm: MainThreadMarker) -> Option<(CanvasSize, panko_core::Fraction)> {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(ns_string!("OTIO Project Settings"));
    alert.setInformativeText(ns_string!(
        "Set the canvas size and frame rate for the imported timeline."
    ));
    alert.addButtonWithTitle(ns_string!("Import"));
    alert.addButtonWithTitle(ns_string!("Cancel"));

    let options = NSStackView::new(mtm);
    options.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    options.setFrame(NSRect::new(NSPoint::ZERO, NSSize::new(240.0, 152.0)));
    let [width, height] = [
        (ns_string!("Width"), DEFAULT_CANVAS_SIZE.width),
        (ns_string!("Height"), DEFAULT_CANVAS_SIZE.height),
    ]
    .map(|(label, value)| {
        let field = NSTextField::textFieldWithString(&NSString::from_str(&value.to_string()), mtm);
        options.addArrangedSubview(&NSTextField::labelWithString(label, mtm));
        options.addArrangedSubview(&field);
        field
    });
    options.addArrangedSubview(&NSTextField::labelWithString(ns_string!("Frame rate"), mtm));
    let rates = frame_rate_choices(DEFAULT_PROJECT_FPS);
    let fps = shrimply_components_appkit::menu::popup(NSRect::ZERO, false, mtm);
    for (index, (value, label)) in rates.iter().enumerate() {
        fps.addItemWithTitle(&NSString::from_str(label));
        if *value == DEFAULT_PROJECT_FPS {
            fps.selectItemAtIndex(index as isize);
        }
    }
    options.addArrangedSubview(&fps);
    alert.setAccessoryView(Some(&options));
    while alert.runModal() == objc2_app_kit::NSAlertFirstButtonReturn {
        let dimension = |field: &NSTextField| {
            field
                .stringValue()
                .to_string()
                .trim()
                .parse::<u32>()
                .ok()
                .filter(|value| (MIN_CANVAS_DIMENSION..=MAX_CANVAS_DIMENSION).contains(value))
        };
        if let (Some(width), Some(height), Some((rate, _))) = (
            dimension(&width),
            dimension(&height),
            rates.get(fps.indexOfSelectedItem() as usize),
        ) {
            return Some((CanvasSize { width, height }, *rate));
        }
        alert.setInformativeText(&NSString::from_str(&format!(
            "Width and height must be between {MIN_CANVAS_DIMENSION} and {MAX_CANVAS_DIMENSION} pixels."
        )));
    }
    None
}
