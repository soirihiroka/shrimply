use super::{Editor, canvas, timeline};
use objc2::DefinedClass;
use objc2::rc::Retained;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSBezelStyle, NSButton, NSColor, NSFont, NSLayoutAttribute, NSLayoutConstraint,
    NSLayoutConstraintOrientation, NSLayoutPriorityDefaultLow, NSProgressIndicator,
    NSProgressIndicatorStyle, NSSlider, NSSplitViewController, NSSplitViewDividerStyle,
    NSSplitViewItem, NSStackView, NSStackViewDistribution, NSTextField,
    NSUserInterfaceLayoutOrientation, NSView, NSViewController,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};
pub use shrimply_components_appkit::symbol;
use shrimply_components_appkit::{EffectRole, EffectView};

const PREVIEW_LOADING_INDICATOR_SIZE: f64 = 16.0;
const SOLID_SELECTION_CORNER_RADIUS: f64 = 7.0;

pub const WINDOW_SIZE: NSSize = NSSize::new(1280.0, 800.0);
pub const MINIMUM_WINDOW_SIZE: NSSize = NSSize::new(
    shrimply_components_core::layout::MIN_PREVIEW_WIDTH as f64,
    640.0,
);
const TOP_MIN_HEIGHT: f64 = 260.0;
const TIMELINE_MIN_HEIGHT: f64 = 180.0;
pub const GAP: f64 = 6.0;
pub const TOOLBAR_WIDTH: f64 = 44.0;
pub const BUTTON_SIZE: f64 = 28.0;

pub struct Layout {
    pub root: Retained<NSSplitViewController>,
    pub root_split: Retained<super::layout_split::LayoutSplit>,
    pub inspector_controller: shrimply_inspector_appkit::Inspector,
    pub canvases: Vec<Retained<canvas::CanvasView>>,
    pub progress: Retained<NSSlider>,
    pub time: Retained<NSTextField>,
    pub speed: Retained<NSTextField>,
    pub play: Retained<NSButton>,
    pub inspector: super::inspector_split::InspectorSplit,
    pub timeline: Retained<NSSplitViewItem>,
    pub preview_layout: Retained<NSStackView>,
    pub viewer: Retained<NSStackView>,
    pub preview_host: Retained<NSView>,
    pub preview_tools: Retained<NSStackView>,
    pub playbar: Retained<NSView>,
    pub fullscreen_button: Retained<NSButton>,
    pub controls_overlay: EffectView,
    pub preview_layout_constraints: Vec<Retained<NSLayoutConstraint>>,
    pub preview_tools_constraints: Vec<Retained<NSLayoutConstraint>>,
    pub overlay_constraints: Vec<Retained<NSLayoutConstraint>>,
    pub fullscreen_constraints: Vec<Retained<NSLayoutConstraint>>,
}

impl Layout {
    pub fn set_preview_tools_hidden(&self, hidden: bool) {
        if hidden {
            for constraint in &self.preview_tools_constraints {
                constraint.setActive(false);
            }
            self.preview_tools.setHidden(true);
        } else {
            self.preview_tools.setHidden(false);
            for constraint in &self.preview_tools_constraints {
                constraint.setActive(true);
            }
        }
    }
}

pub fn button(icon: &str, label: &str, mtm: MainThreadMarker) -> Retained<NSButton> {
    let button =
        unsafe { NSButton::buttonWithImage_target_action(&symbol(icon, label), None, None, mtm) };
    button.setBezelStyle(NSBezelStyle::AccessoryBarAction);
    button.setToolTip(Some(&NSString::from_str(label)));
    button.setEnabled(false);
    button
        .widthAnchor()
        .constraintEqualToConstant(BUTTON_SIZE)
        .setActive(true);
    button
        .heightAnchor()
        .constraintEqualToConstant(BUTTON_SIZE)
        .setActive(true);
    button
}

pub enum ToggleStyle {
    Solid,
    Grouped,
}

pub fn set_toggle_selected(button: &NSButton, selected: bool, style: ToggleStyle) {
    let state = if selected {
        objc2_app_kit::NSControlStateValueOn
    } else {
        objc2_app_kit::NSControlStateValueOff
    };
    let accent = NSColor::controlAccentColor();
    let (background, foreground, radius) = match style {
        ToggleStyle::Solid => (
            accent.clone(),
            NSColor::whiteColor(),
            SOLID_SELECTION_CORNER_RADIUS,
        ),
        ToggleStyle::Grouped => (NSColor::clearColor(), accent, 0.0),
    };
    let foreground = if selected {
        foreground
    } else {
        NSColor::labelColor()
    };
    // Push-on/push-off buttons change their native state before the action runs;
    // compare the applied tint too so a click still updates the decoration.
    if button.state() == state && button.contentTintColor().as_deref() == Some(&*foreground) {
        return;
    }
    // Keep native content metrics identical in both states; only the decoration changes.
    button.setBordered(false);
    button.setWantsLayer(true);
    let layer = button.layer().expect("layer-backed toggle button");
    layer.setCornerRadius(radius);
    let background = if selected {
        background.CGColor()
    } else {
        NSColor::clearColor().CGColor()
    };
    layer.setBackgroundColor(Some(&background));
    button.setContentTintColor(Some(&foreground));
    button.setState(state);
}

fn circular_glass_button(button: &NSButton, mtm: MainThreadMarker) -> Retained<NSView> {
    button.setBordered(false);
    let effect = EffectView::new(
        NSRect::new(NSPoint::ZERO, NSSize::new(BUTTON_SIZE, BUTTON_SIZE)),
        EffectRole::Controls,
        mtm,
    );
    effect.set_corner_radius(BUTTON_SIZE / 2.0);
    let glass = effect.view();
    button.setTranslatesAutoresizingMaskIntoConstraints(false);
    effect.set_content_view(Some(button));
    for constraint in [
        button
            .leadingAnchor()
            .constraintEqualToAnchor(&glass.leadingAnchor()),
        button
            .trailingAnchor()
            .constraintEqualToAnchor(&glass.trailingAnchor()),
        button
            .topAnchor()
            .constraintEqualToAnchor(&glass.topAnchor()),
        button
            .bottomAnchor()
            .constraintEqualToAnchor(&glass.bottomAnchor()),
    ] {
        constraint.setActive(true);
    }
    glass.into()
}

pub fn stack(vertical: bool, mtm: MainThreadMarker) -> Retained<NSStackView> {
    let view = NSStackView::initWithFrame(NSStackView::alloc(mtm), NSRect::ZERO);
    view.setOrientation(if vertical {
        NSUserInterfaceLayoutOrientation::Vertical
    } else {
        NSUserInterfaceLayoutOrientation::Horizontal
    });
    view.setAlignment(if vertical {
        NSLayoutAttribute::Leading
    } else {
        NSLayoutAttribute::Top
    });
    view.setSpacing(0.0);
    view
}

pub fn split_item(view: &NSView, mtm: MainThreadMarker) -> Retained<NSSplitViewItem> {
    let controller = NSViewController::new(mtm);
    controller.setView(view);
    NSSplitViewItem::splitViewItemWithViewController(&controller)
}

pub fn build(editor: &Editor) -> Layout {
    let mtm = editor.mtm();
    let session = editor.ivars().session.get().expect("project loaded");
    let inspector_controller = shrimply_inspector_appkit::Inspector::new(
        session.project.clone(),
        session.player_state.clone(),
        session.selection_state.clone(),
        session.property_clipboard.clone(),
        session.preview_focus.clone(),
        session.preferences.clone(),
        mtm,
    );

    // GTK: preview tools on the left, playback strip directly below the viewer.
    let preview_tools = stack(true, mtm);
    let preview_tools_hidden = !shrimply_editor_state::preferences::snapshot(&session.preferences)
        .preview_controls_visible;
    preview_tools.setSpacing(GAP);
    preview_tools.setAlignment(NSLayoutAttribute::CenterX);
    preview_tools
        .widthAnchor()
        .constraintEqualToConstant(TOOLBAR_WIDTH)
        .setActive(true);
    preview_tools.setEdgeInsets(NSEdgeInsets {
        top: GAP,
        left: GAP,
        bottom: GAP,
        right: GAP,
    });
    let loading_status = NSView::initWithFrame(NSView::alloc(mtm), NSRect::ZERO);
    loading_status
        .widthAnchor()
        .constraintEqualToConstant(BUTTON_SIZE)
        .setActive(true);
    loading_status
        .heightAnchor()
        .constraintEqualToConstant(BUTTON_SIZE)
        .setActive(true);
    let loading_done = button(
        shrimply_preview_render_core::playback::toolbar::READY_ICON,
        "Preview ready",
        mtm,
    );
    loading_done.setBordered(false);
    loading_done.setTranslatesAutoresizingMaskIntoConstraints(false);
    loading_status.addSubview(&loading_done);
    let loading_spinner =
        NSProgressIndicator::initWithFrame(NSProgressIndicator::alloc(mtm), NSRect::ZERO);
    loading_spinner.setStyle(NSProgressIndicatorStyle::Spinning);
    loading_spinner.setIndeterminate(true);
    loading_spinner.setDisplayedWhenStopped(false);
    loading_spinner.setHidden(true);
    loading_spinner.setTranslatesAutoresizingMaskIntoConstraints(false);
    loading_status.addSubview(&loading_spinner);
    for constraint in [
        loading_done
            .centerXAnchor()
            .constraintEqualToAnchor(&loading_status.centerXAnchor()),
        loading_done
            .centerYAnchor()
            .constraintEqualToAnchor(&loading_status.centerYAnchor()),
        loading_spinner
            .centerXAnchor()
            .constraintEqualToAnchor(&loading_status.centerXAnchor()),
        loading_spinner
            .centerYAnchor()
            .constraintEqualToAnchor(&loading_status.centerYAnchor()),
        loading_spinner
            .widthAnchor()
            .constraintEqualToConstant(PREVIEW_LOADING_INDICATOR_SIZE),
        loading_spinner
            .heightAnchor()
            .constraintEqualToConstant(PREVIEW_LOADING_INDICATOR_SIZE),
    ] {
        constraint.setActive(true);
    }
    preview_tools.addArrangedSubview(&loading_status);
    let [frame_rate, speed] = ["--", "x1"].map(|text| {
        let label = NSTextField::labelWithString(&NSString::from_str(text), mtm);
        label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        label.setAlignment(objc2_app_kit::NSTextAlignment::Center);
        label
            .heightAnchor()
            .constraintEqualToConstant(BUTTON_SIZE)
            .setActive(true);
        preview_tools.addArrangedSubview(&label);
        label
    });
    frame_rate.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
        NSFont::systemFontSize(),
        unsafe { objc2_app_kit::NSFontWeightRegular },
    )));
    frame_rate.setToolTip(Some(&NSString::from_str("Frame rate")));
    speed.setToolTip(Some(&NSString::from_str("Playback speed")));
    let guides = button("ruler", "Guides", mtm);
    guides.setBordered(false);
    guides.setEnabled(true);
    guides.setButtonType(objc2_app_kit::NSButtonType::PushOnPushOff);
    preview_tools.addArrangedSubview(&guides);
    let text_selection = button(
        shrimply_preview_render_core::playback::toolbar::TEXT_SELECTION_ICON,
        shrimply_i18n::text(shrimply_preview_render_core::playback::toolbar::TEXT_SELECTION_LABEL)
            .as_ref(),
        mtm,
    );
    text_selection.setBordered(false);
    text_selection.setEnabled(true);
    text_selection.setButtonType(objc2_app_kit::NSButtonType::PushOnPushOff);
    text_selection.setHidden(true);
    preview_tools.addArrangedSubview(&text_selection);
    let text_spinner =
        NSProgressIndicator::initWithFrame(NSProgressIndicator::alloc(mtm), NSRect::ZERO);
    text_spinner.setStyle(objc2_app_kit::NSProgressIndicatorStyle::Spinning);
    text_spinner.setIndeterminate(true);
    text_spinner.setControlSize(objc2_app_kit::NSControlSize::Small);
    text_spinner.setHidden(true);
    for constraint in [
        text_spinner
            .widthAnchor()
            .constraintEqualToConstant(BUTTON_SIZE),
        text_spinner
            .heightAnchor()
            .constraintEqualToConstant(BUTTON_SIZE),
    ] {
        constraint.setActive(true);
    }
    preview_tools.addArrangedSubview(&text_spinner);
    preview_tools.addArrangedSubview(&NSView::initWithFrame(NSView::alloc(mtm), NSRect::ZERO));
    let viewer = stack(false, mtm);
    viewer.addArrangedSubview(&preview_tools);
    let preview_canvas = canvas::new(
        canvas::Content::Preview(Box::new(canvas::preview::State::new(
            guides.clone(),
            text_selection.clone(),
            text_spinner,
            loading_done,
            loading_spinner,
            frame_rate,
            session,
        ))),
        session.clone(),
        editor.ivars().imports.clone(),
        mtm,
    );
    viewer.addArrangedSubview(&preview_canvas);
    unsafe {
        guides.setTarget(Some(&*preview_canvas));
        guides.setAction(Some(sel!(togglePreviewGuides:)));
        text_selection.setTarget(Some(&*preview_canvas));
        text_selection.setAction(Some(sel!(togglePreviewTextSelection:)));
    }
    for (tool, icon, label) in [
        (canvas::PaintTool::Pen, "pencil.tip", "Pen (B)"),
        (canvas::PaintTool::Fill, "paintbrush", "Fill (F)"),
        (canvas::PaintTool::Eraser, "eraser", "Eraser (E)"),
        (
            canvas::PaintTool::Adjust,
            "slider.horizontal.3",
            "Adjust points",
        ),
        (
            canvas::PaintTool::Transform,
            "arrow.up.left.and.arrow.down.right",
            "Stroke Transform (T)",
        ),
        (canvas::PaintTool::Smaller, "minus", "Smaller paint tool"),
        (canvas::PaintTool::Larger, "plus", "Larger paint tool"),
        (
            canvas::PaintTool::Palette,
            "paintpalette",
            "Next paint color",
        ),
        (
            canvas::PaintTool::OnionPrevious,
            "chevron.left",
            "Previous drawing onion skin",
        ),
        (
            canvas::PaintTool::OnionNext,
            "chevron.right",
            "Next drawing onion skin",
        ),
    ] {
        let button = button(icon, label, mtm);
        button.setEnabled(true);
        button.setButtonType(objc2_app_kit::NSButtonType::PushOnPushOff);
        button.setTag(tool as isize);
        unsafe {
            button.setTarget(Some(&*preview_canvas));
            button.setAction(Some(sel!(changePaintTool:)));
        }
        preview_tools.addArrangedSubview(&button);
        preview_canvas.register_paint_tool(tool, button);
    }

    let mut play_button = None;
    let transport_buttons = [
        ("backward.fill", "Step backward", sel!(stepBackward:)),
        ("play.fill", "Play", sel!(togglePlayback:)),
        ("forward.fill", "Step forward", sel!(stepForward:)),
    ]
    .map(|(icon, label, action)| {
        let control = button(icon, label, mtm);
        control.setEnabled(true);
        unsafe {
            control.setTarget(Some(editor));
            control.setAction(Some(action));
        }
        if label == "Play" {
            play_button = Some(control.clone());
        } else {
            let interval = shrimply_preview_provider_nori::playback::STEP_REPEAT_TICK.as_secs_f32();
            control.setContinuous(true);
            control.setPeriodicDelay_interval(interval, interval);
            control.sendActionOn(
                objc2_app_kit::NSEventMask::LeftMouseDown | objc2_app_kit::NSEventMask::Periodic,
            );
        }
        circular_glass_button(&control, mtm)
    });
    let progress = unsafe { NSSlider::sliderWithTarget_action(None, None, mtm) };
    progress.setEnabled(true);
    progress.setContinuous(true);
    progress.sendActionOn(
        objc2_app_kit::NSEventMask::LeftMouseDown
            | objc2_app_kit::NSEventMask::LeftMouseDragged
            | objc2_app_kit::NSEventMask::LeftMouseUp,
    );
    progress.setMinValue(0.0);
    progress.setMaxValue(1.0);
    unsafe {
        progress.setTarget(Some(editor));
        progress.setAction(Some(sel!(seek:)));
    }
    let time = NSTextField::labelWithString(&NSString::from_str("—:—:— / —:—:—"), mtm);
    time.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
        NSFont::systemFontSize(),
        unsafe { objc2_app_kit::NSFontWeightRegular },
    )));
    time.setTextColor(Some(&NSColor::secondaryLabelColor()));
    let fullscreen = button(
        "arrow.up.left.and.arrow.down.right",
        "Fullscreen Preview",
        mtm,
    );
    fullscreen.setEnabled(true);
    unsafe {
        fullscreen.setTarget(Some(editor));
        fullscreen.setAction(Some(sel!(togglePreviewFullscreen:)));
    }
    let fullscreen_glass = circular_glass_button(&fullscreen, mtm);
    let playbar = super::transport::build(
        transport_buttons,
        progress.clone(),
        time.clone(),
        fullscreen_glass,
        mtm,
    );
    let preview_host = NSView::initWithFrame(NSView::alloc(mtm), NSRect::ZERO);
    preview_host.setTranslatesAutoresizingMaskIntoConstraints(false);
    preview_host.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    preview_host.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Vertical,
    );
    viewer.setDistribution(NSStackViewDistribution::Fill);
    preview_canvas.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    preview_canvas.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Vertical,
    );
    for constraint in [
        preview_canvas
            .topAnchor()
            .constraintEqualToAnchor(&viewer.topAnchor()),
        preview_canvas
            .bottomAnchor()
            .constraintEqualToAnchor(&viewer.bottomAnchor()),
    ] {
        constraint.setActive(true);
    }
    viewer.setTranslatesAutoresizingMaskIntoConstraints(false);
    preview_host.addSubview(&viewer);
    for constraint in [
        viewer
            .leadingAnchor()
            .constraintEqualToAnchor(&preview_host.leadingAnchor()),
        viewer
            .trailingAnchor()
            .constraintEqualToAnchor(&preview_host.trailingAnchor()),
        viewer
            .topAnchor()
            .constraintEqualToAnchor(&preview_host.topAnchor()),
        viewer
            .bottomAnchor()
            .constraintEqualToAnchor(&preview_host.bottomAnchor()),
    ] {
        constraint.setActive(true);
    }
    let controls_overlay = EffectView::new(NSRect::ZERO, EffectRole::Controls, mtm);
    controls_overlay.set_corner_radius(super::transport::ROW_HEIGHT / 2.0);
    let overlay_view = controls_overlay.view();
    overlay_view.setContentHuggingPriority_forOrientation(
        NSLayoutPriorityDefaultLow,
        NSLayoutConstraintOrientation::Horizontal,
    );
    overlay_view.setTranslatesAutoresizingMaskIntoConstraints(false);
    let overlay_constraints = vec![
        playbar
            .leadingAnchor()
            .constraintEqualToAnchor(&overlay_view.leadingAnchor()),
        playbar
            .trailingAnchor()
            .constraintEqualToAnchor(&overlay_view.trailingAnchor()),
        playbar
            .topAnchor()
            .constraintEqualToAnchor(&overlay_view.topAnchor()),
        playbar
            .bottomAnchor()
            .constraintEqualToAnchor(&overlay_view.bottomAnchor()),
        overlay_view
            .leadingAnchor()
            .constraintEqualToAnchor(&preview_host.leadingAnchor()),
        overlay_view
            .trailingAnchor()
            .constraintEqualToAnchor(&preview_host.trailingAnchor()),
        overlay_view
            .bottomAnchor()
            .constraintEqualToAnchor(&preview_host.bottomAnchor()),
    ];
    let preview_layout = stack(true, mtm);
    preview_layout.setDistribution(NSStackViewDistribution::Fill);
    preview_layout.addArrangedSubview(&preview_host);
    preview_layout.addArrangedSubview(&playbar);
    let preview_layout_constraints = vec![
        preview_host
            .leadingAnchor()
            .constraintEqualToAnchor(&preview_layout.leadingAnchor()),
        preview_host
            .trailingAnchor()
            .constraintEqualToAnchor(&preview_layout.trailingAnchor()),
        playbar
            .leadingAnchor()
            .constraintEqualToAnchor(&preview_layout.leadingAnchor()),
        playbar
            .trailingAnchor()
            .constraintEqualToAnchor(&preview_layout.trailingAnchor()),
    ];
    for constraint in &preview_layout_constraints {
        constraint.setActive(true);
    }
    let preview_tools_constraints = vec![
        preview_tools
            .topAnchor()
            .constraintEqualToAnchor(&viewer.topAnchor()),
        preview_tools
            .bottomAnchor()
            .constraintEqualToAnchor(&viewer.bottomAnchor()),
    ];
    let inspector = super::inspector_split::InspectorSplit::new(
        editor,
        inspector_controller.view(),
        &preview_layout,
        WINDOW_SIZE,
        mtm,
    );
    let top = split_item(inspector.view(), mtm);
    top.setMinimumThickness(TOP_MIN_HEIGHT);
    let (timeline_view, timeline_canvas, meter_canvas) =
        timeline::build(session.clone(), editor.ivars().imports.clone(), mtm);
    timeline_canvas.register_preview_text_clear(&preview_canvas);
    let timeline = split_item(&timeline_view, mtm);
    timeline.setMinimumThickness(TIMELINE_MIN_HEIGHT);
    timeline.setCanCollapse(true);
    let root = NSSplitViewController::new(mtm);
    let root_split = super::layout_split::LayoutSplit::new(
        editor,
        super::layout_split::Dimension::Timeline,
        WINDOW_SIZE,
    );
    root.setSplitView(&root_split);
    root.splitView().setVertical(false);
    root.splitView()
        .setDividerStyle(NSSplitViewDividerStyle::Thin);
    root.addSplitViewItem(&top);
    root.addSplitViewItem(&timeline);
    root.view()
        .setFrame(NSRect::new(NSPoint::ZERO, WINDOW_SIZE));
    root_split.sync_preferred_thickness(&timeline);
    root_split.restore();
    let fullscreen_constraints = vec![
        preview_host
            .leadingAnchor()
            .constraintEqualToAnchor(&root.view().leadingAnchor()),
        preview_host
            .trailingAnchor()
            .constraintEqualToAnchor(&root.view().trailingAnchor()),
        preview_host
            .topAnchor()
            .constraintEqualToAnchor(&root.view().topAnchor()),
        preview_host
            .bottomAnchor()
            .constraintEqualToAnchor(&root.view().bottomAnchor()),
    ];
    let layout = Layout {
        root,
        root_split,
        inspector_controller,
        canvases: vec![preview_canvas, timeline_canvas, meter_canvas],
        progress,
        time,
        speed,
        play: play_button.expect("play button created"),
        inspector,
        timeline,
        preview_layout,
        viewer,
        preview_host,
        preview_tools,
        playbar,
        fullscreen_button: fullscreen,
        controls_overlay,
        preview_layout_constraints,
        preview_tools_constraints,
        overlay_constraints,
        fullscreen_constraints,
    };
    layout.set_preview_tools_hidden(preview_tools_hidden);
    layout
}
