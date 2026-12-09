use super::{Editor, canvas, timeline};
use objc2::DefinedClass;
use objc2::rc::Retained;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSBezelStyle, NSBox, NSBoxType, NSButton, NSCellImagePosition, NSColor, NSFont, NSImageScaling,
    NSLayoutAttribute, NSLayoutConstraint, NSLayoutConstraintOrientation,
    NSLayoutPriorityDefaultLow, NSScrollView, NSScrollerStyle, NSSlider, NSSplitViewController,
    NSSplitViewDividerStyle, NSSplitViewItem, NSStackView, NSTextAlignment, NSTextField,
    NSTitlePosition, NSView, NSViewController,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSPoint, NSRect, NSSize, NSString};
pub use shrimply_components_appkit::symbol;
use shrimply_components_appkit::{
    ActivityIndicator, EffectRole, EffectView, ScrollingColumn, column_stack, row_stack,
    sized_symbol,
};
use shrimply_preview_interaction_nori::surface::paint_toolbar::Action;
use shrimply_preview_render_core::playback::toolbar::{self, RailSlot, SideRail};

const PREVIEW_RAIL: SideRail = SideRail::APPKIT;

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
    pub canvases: [Retained<canvas::CanvasView>; 3],
    pub progress: Retained<NSSlider>,
    pub time: Retained<NSTextField>,
    pub speed: Retained<NSTextField>,
    pub play: Retained<NSButton>,
    pub inspector: super::inspector_split::InspectorSplit,
    pub timeline: Retained<NSSplitViewItem>,
    pub preview_layout: Retained<NSStackView>,
    pub viewer: Retained<NSStackView>,
    pub scopes: super::scopes::Scopes,
    pub preview_host: Retained<NSView>,
    pub preview_tools: Retained<NSScrollView>,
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
    button.setImagePosition(NSCellImagePosition::ImageOnly);
    button.setImageScaling(NSImageScaling::ScaleNone);
    button.setAlignment(NSTextAlignment::Center);
    button.setToolTip(Some(&NSString::from_str(label)));
    button.setEnabled(false);
    square(&button, BUTTON_SIZE);
    button
}

fn square(view: &NSView, size: f64) {
    for constraint in [
        view.widthAnchor().constraintEqualToConstant(size),
        view.heightAnchor().constraintEqualToConstant(size),
    ] {
        constraint.setActive(true);
    }
}

fn append_preview_tool(rail: &NSStackView, view: &NSView) {
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    square(view, f64::from(PREVIEW_RAIL.slot_size));
    rail.addArrangedSubview(view);
}

fn preview_toggle(icon: Option<&str>, label: &str, mtm: MainThreadMarker) -> Retained<NSButton> {
    let button = NSButton::new(mtm);
    button.setImagePosition(NSCellImagePosition::ImageOnly);
    button.setImageScaling(NSImageScaling::ScaleNone);
    if let Some(icon) = icon {
        button.setImage(Some(&sized_symbol(
            icon,
            label,
            f64::from(PREVIEW_RAIL.icon_size),
        )));
    }
    button.setToolTip(Some(&NSString::from_str(label)));
    button.setButtonType(objc2_app_kit::NSButtonType::PushOnPushOff);
    set_toggle_selected(&button, false, ToggleStyle::Solid);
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
            f64::from(PREVIEW_RAIL.radius),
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

pub(super) fn pane(content: &NSView, mtm: MainThreadMarker) -> Retained<NSView> {
    let pane = NSView::new(mtm);
    content.setTranslatesAutoresizingMaskIntoConstraints(false);
    pane.addSubview(content);
    for constraint in [
        content
            .leadingAnchor()
            .constraintEqualToAnchor(&pane.leadingAnchor()),
        content
            .trailingAnchor()
            .constraintEqualToAnchor(&pane.trailingAnchor()),
        content
            .topAnchor()
            .constraintEqualToAnchor(&pane.topAnchor()),
        content
            .bottomAnchor()
            .constraintEqualToAnchor(&pane.bottomAnchor()),
    ] {
        constraint.setActive(true);
    }
    pane
}

pub(super) fn filled_pane(
    content: &NSView,
    color: &NSColor,
    mtm: MainThreadMarker,
) -> Retained<NSBox> {
    let pane = NSBox::initWithFrame(NSBox::alloc(mtm), NSRect::ZERO);
    pane.setBoxType(NSBoxType::Custom);
    pane.setTitlePosition(NSTitlePosition::NoTitle);
    pane.setBorderWidth(0.0);
    pane.setContentViewMargins(NSSize::ZERO);
    pane.setFillColor(color);
    pane.setContentView(Some(content));
    pane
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
        shrimply_inspector_appkit::InspectorScope::Editor {
            preview_focus: session.preview_focus.clone(),
            settings_window: |title, size, minimum, mtm| {
                super::chrome::window(
                    super::chrome::WindowRole::Settings,
                    title,
                    size,
                    minimum,
                    mtm,
                )
            },
        },
        session.preferences.clone(),
        mtm,
    );

    // GTK: preview tools on the left, playback strip directly below the viewer.
    let preview_controls = column_stack(f64::from(PREVIEW_RAIL.spacing), mtm);
    let preview_tools_hidden = !shrimply_editor_state::preferences::snapshot(&session.preferences)
        .preview_controls_visible;
    let padding = f64::from(PREVIEW_RAIL.padding);
    preview_controls.setAlignment(NSLayoutAttribute::CenterX);
    preview_controls.setEdgeInsets(NSEdgeInsets {
        top: padding,
        left: padding,
        bottom: padding,
        right: padding,
    });
    let loading_status = NSView::initWithFrame(NSView::alloc(mtm), NSRect::ZERO);
    let icon_size = f64::from(PREVIEW_RAIL.icon_size);
    let spinner_size = f64::from(PREVIEW_RAIL.spinner_size);
    let loading_indicator = ActivityIndicator::new(
        toolbar::READY_ICON,
        "Preview ready",
        icon_size,
        spinner_size,
        mtm,
    );
    loading_indicator.set_tint(Some(&NSColor::secondaryLabelColor()));
    loading_indicator.mount(&loading_status);
    let frame_rate = unsafe {
        NSButton::buttonWithTitle_target_action(
            &NSString::from_str("--"),
            Some(editor),
            Some(sel!(togglePerformanceInspector:)),
            mtm,
        )
    };
    frame_rate.setAlignment(NSTextAlignment::Center);
    frame_rate.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(
        f64::from(PREVIEW_RAIL.fps_font_size),
        unsafe { objc2_app_kit::NSFontWeightRegular },
    )));
    frame_rate.setToolTip(Some(&NSString::from_str("Performance")));
    set_toggle_selected(&frame_rate, false, ToggleStyle::Solid);
    let speed = NSTextField::labelWithString(&NSString::from_str("x1"), mtm);
    speed.setTextColor(Some(&NSColor::secondaryLabelColor()));
    speed.setAlignment(NSTextAlignment::Center);
    speed.setToolTip(Some(&NSString::from_str("Playback speed")));
    let speed_slot = shrimply_components_appkit::row_stack(0.0, mtm);
    speed_slot.addArrangedSubview(&speed);
    let divider = NSBox::new(mtm);
    divider.setBoxType(NSBoxType::Separator);
    divider.setTranslatesAutoresizingMaskIntoConstraints(false);
    for constraint in [
        divider
            .widthAnchor()
            .constraintEqualToConstant(f64::from(PREVIEW_RAIL.slot_size)),
        divider.heightAnchor().constraintEqualToConstant(1.0),
    ] {
        constraint.setActive(true);
    }
    let guides = preview_toggle(Some(toolbar::GUIDE_ICON), "Guides", mtm);
    let text_selection_label = shrimply_i18n::text(toolbar::TEXT_SELECTION_LABEL);
    let text_selection = preview_toggle(None, &text_selection_label, mtm);
    text_selection.setHidden(true);
    let text_indicator = ActivityIndicator::new(
        toolbar::TEXT_SELECTION_ICON,
        &text_selection_label,
        icon_size,
        spinner_size,
        mtm,
    );
    text_indicator.mount(&text_selection);
    for slot in PREVIEW_RAIL.slots {
        let view: &NSView = match slot {
            RailSlot::Status => &loading_status,
            RailSlot::FrameRate => &frame_rate,
            RailSlot::Speed => &speed_slot,
            RailSlot::Divider => {
                preview_controls.addArrangedSubview(&divider);
                continue;
            }
            RailSlot::Guides => &guides,
            RailSlot::TextSelection => &text_selection,
        };
        append_preview_tool(&preview_controls, view);
    }
    let preview_tools =
        Retained::<NSScrollView>::from(ScrollingColumn::new(&preview_controls, mtm).view());
    preview_tools.setScrollerStyle(NSScrollerStyle::Overlay);
    preview_tools.setDrawsBackground(false);
    preview_tools
        .widthAnchor()
        .constraintEqualToConstant(f64::from(PREVIEW_RAIL.width))
        .setActive(true);
    let viewer = row_stack(0.0, mtm);
    viewer.addArrangedSubview(&preview_tools);
    let preview_canvas = canvas::new(
        canvas::Content::Preview(Box::new(canvas::preview::State::new(
            guides.clone(),
            text_selection.clone(),
            text_indicator,
            loading_indicator,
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
    let paint_tools = [
        (canvas::PaintTool::Pen, Action::Pen, "Pen (B)"),
        (canvas::PaintTool::Fill, Action::Fill, "Fill (F)"),
        (canvas::PaintTool::Eraser, Action::Eraser, "Eraser (E)"),
        (canvas::PaintTool::Adjust, Action::Adjust, "Adjust points"),
        (
            canvas::PaintTool::Transform,
            Action::StrokeTransform,
            "Stroke Transform (T)",
        ),
    ]
    .into_iter()
    .map(|(tool, action, label)| (tool, action.icon().expect("paint tool icon"), label));
    for (tool, icon, label) in paint_tools.chain([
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
    ]) {
        let button = preview_toggle(Some(icon), label, mtm);
        append_preview_tool(&preview_controls, &button);
        button.setTag(tool as isize);
        unsafe {
            button.setTarget(Some(&*preview_canvas));
            button.setAction(Some(sel!(changePaintTool:)));
        }
        preview_canvas.register_paint_tool(tool, button);
    }

    let mut play_button = None;
    let transport_buttons = [
        (
            toolbar::STEP_BACK_ICON,
            "Step backward",
            sel!(stepBackward:),
        ),
        (toolbar::PLAY_ICON, "Play", sel!(togglePlayback:)),
        (
            toolbar::STEP_FORWARD_ICON,
            "Step forward",
            sel!(stepForward:),
        ),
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
    let fullscreen = button(toolbar::FULLSCREEN_ICON, "Fullscreen Preview", mtm);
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
    let scopes = super::scopes::Scopes::new(editor, &viewer);
    let viewer_split = &scopes.split;
    viewer_split.setTranslatesAutoresizingMaskIntoConstraints(false);
    preview_host.addSubview(viewer_split);
    for constraint in [
        viewer_split
            .leadingAnchor()
            .constraintEqualToAnchor(&preview_host.leadingAnchor()),
        viewer_split
            .trailingAnchor()
            .constraintEqualToAnchor(&preview_host.trailingAnchor()),
        viewer_split
            .topAnchor()
            .constraintEqualToAnchor(&preview_host.topAnchor()),
        viewer_split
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
    let preview_layout = column_stack(0.0, mtm);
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
        canvases: [preview_canvas, timeline_canvas, meter_canvas],
        progress,
        time,
        speed,
        play: play_button.expect("play button created"),
        inspector,
        timeline,
        preview_layout,
        viewer,
        scopes,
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
