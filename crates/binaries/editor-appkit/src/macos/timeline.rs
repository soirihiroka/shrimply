use super::layout::{BUTTON_SIZE, TOOLBAR_WIDTH, button, stack};
use objc2::rc::Retained;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSLayoutConstraint, NSLayoutConstraintOrientation,
    NSLayoutPriorityDefaultLow, NSStackView, NSStackViewDistribution, NSView,
};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets, NSRect};
use shrimply_components_appkit::{EffectRole, EffectView};
use shrimply_timeline_nori::TimelineTool;

// Match the GTK timeline's tool rail, track labels, ruler, and audio-meter widths.
const AUDIO_METER_WIDTH: f64 = shrimply_components_nori::audio_meter::DEFAULT_WIDTH as f64;
const DIVIDER_WIDTH: f64 = 1.0;
const TOOL_GAP: f64 = 4.0;
const TOOL_GROUP_WIDTH: f64 = BUTTON_SIZE + TOOL_GAP * 2.0;

pub(super) struct Chrome {
    tools: Retained<NSView>,
    tools_width: Retained<NSLayoutConstraint>,
    meter: Retained<NSView>,
    meter_width: Retained<NSLayoutConstraint>,
}

impl Chrome {
    pub(super) fn update(&self, tools: f64, monitor: f64) {
        self.tools_width
            .setConstant((TOOLBAR_WIDTH + DIVIDER_WIDTH) * tools);
        self.meter_width
            .setConstant((AUDIO_METER_WIDTH + DIVIDER_WIDTH) * monitor);
        self.tools.setHidden(tools == 0.0);
        self.meter.setHidden(monitor == 0.0);
    }
}

fn clipped(
    view: &NSView,
    width: f64,
    trailing: bool,
    mtm: MainThreadMarker,
) -> (Retained<NSView>, Retained<NSLayoutConstraint>) {
    let container = NSView::initWithFrame(NSView::alloc(mtm), NSRect::ZERO);
    container.setTranslatesAutoresizingMaskIntoConstraints(false);
    container.setClipsToBounds(true);
    view.setTranslatesAutoresizingMaskIntoConstraints(false);
    container.addSubview(view);
    let horizontal = if trailing {
        view.trailingAnchor()
            .constraintEqualToAnchor(&container.trailingAnchor())
    } else {
        view.leadingAnchor()
            .constraintEqualToAnchor(&container.leadingAnchor())
    };
    horizontal.setActive(true);
    view.topAnchor()
        .constraintEqualToAnchor(&container.topAnchor())
        .setActive(true);
    if trailing {
        view.bottomAnchor()
            .constraintEqualToAnchor(&container.bottomAnchor())
            .setActive(true);
    }
    let constraint = container
        .widthAnchor()
        .constraintEqualToConstant(width + DIVIDER_WIDTH);
    constraint.setActive(true);
    (container, constraint)
}

pub fn build(
    session: std::rc::Rc<shrimply_cross_ui_core::editor::EditorSession>,
    imports: std::rc::Rc<std::cell::RefCell<super::media::Imports>>,
    mtm: MainThreadMarker,
) -> (
    Retained<NSStackView>,
    Retained<super::canvas::CanvasView>,
    Retained<super::canvas::CanvasView>,
) {
    let scene = shrimply_timeline_nori::scene::Scene::new(
        session.project.clone(),
        session.player_state.clone(),
        session.selection_state.clone(),
        session.preferences.clone(),
        session.property_clipboard.clone(),
        session.playback_performance.clone(),
    );
    let tracks = super::canvas::new(
        super::canvas::Content::Timeline(Box::new(scene)),
        session.clone(),
        imports.clone(),
        mtm,
    );
    let tools = stack(true, mtm);
    tools.setSpacing(TOOL_GAP);
    tools.setAlignment(objc2_app_kit::NSLayoutAttribute::CenterX);
    tools.setEdgeInsets(NSEdgeInsets {
        top: TOOL_GAP,
        left: TOOL_GAP,
        bottom: TOOL_GAP,
        right: TOOL_GAP,
    });
    tools
        .widthAnchor()
        .constraintEqualToConstant(TOOLBAR_WIDTH)
        .setActive(true);
    for group in TimelineTool::ALL
        .chunk_by(|left, right| left.description().section == right.description().section)
    {
        if tools.arrangedSubviews().count() != 0 {
            let divider = NSBox::initWithFrame(NSBox::alloc(mtm), NSRect::ZERO);
            divider.setBoxType(NSBoxType::Separator);
            divider
                .widthAnchor()
                .constraintEqualToConstant(BUTTON_SIZE)
                .setActive(true);
            divider
                .heightAnchor()
                .constraintEqualToConstant(DIVIDER_WIDTH)
                .setActive(true);
            tools.addArrangedSubview(&divider);
        }
        let buttons = stack(true, mtm);
        buttons.setSpacing(TOOL_GAP);
        buttons.setEdgeInsets(NSEdgeInsets {
            top: TOOL_GAP,
            left: TOOL_GAP,
            bottom: TOOL_GAP,
            right: TOOL_GAP,
        });
        for &tool in group {
            let description = tool.description();
            let button = button(description.icon, description.label, mtm);
            button.setEnabled(true);
            button.setButtonType(objc2_app_kit::NSButtonType::PushOnPushOff);
            button.setTag(tool as isize);
            unsafe {
                button.setTarget(Some(&*tracks));
                button.setAction(Some(sel!(changeTimelineTool:)));
            }
            tracks.register_tool(tool, button.clone());
            buttons.addArrangedSubview(&button);
        }
        let effect = EffectView::new(NSRect::ZERO, EffectRole::Controls, mtm);
        effect.set_corner_radius(TOOL_GROUP_WIDTH / 2.0);
        let glass = effect.view();
        buttons.setTranslatesAutoresizingMaskIntoConstraints(false);
        effect.set_content_view(Some(&buttons));
        for constraint in [
            buttons
                .leadingAnchor()
                .constraintEqualToAnchor(&glass.leadingAnchor()),
            buttons
                .trailingAnchor()
                .constraintEqualToAnchor(&glass.trailingAnchor()),
            buttons
                .topAnchor()
                .constraintEqualToAnchor(&glass.topAnchor()),
            buttons
                .bottomAnchor()
                .constraintEqualToAnchor(&glass.bottomAnchor()),
        ] {
            constraint.setActive(true);
        }
        glass
            .widthAnchor()
            .constraintEqualToConstant(TOOL_GROUP_WIDTH)
            .setActive(true);
        glass
            .heightAnchor()
            .constraintEqualToConstant(
                group.len() as f64 * BUTTON_SIZE + (group.len() + 1) as f64 * TOOL_GAP,
            )
            .setActive(true);
        tools.addArrangedSubview(glass);
    }
    let copilot = button(
        "magic-wand-symbolic",
        shrimply_i18n::text("GitHub Copilot Inline Suggestions").as_ref(),
        mtm,
    );
    copilot.setButtonType(objc2_app_kit::NSButtonType::PushOnPushOff);
    unsafe {
        copilot.setTarget(Some(&*tracks));
        copilot.setAction(Some(sel!(toggleCopilot:)));
    }
    tracks.register_copilot(copilot.clone());
    tools.addArrangedSubview(&copilot);

    let meter = super::canvas::new(
        super::canvas::Content::Meter(Default::default()),
        session,
        imports,
        mtm,
    );
    meter
        .widthAnchor()
        .constraintEqualToConstant(AUDIO_METER_WIDTH)
        .setActive(true);
    let (tool_container, tools_width) = clipped(&tools, TOOLBAR_WIDTH, false, mtm);
    let (meter_container, meter_width) = clipped(&meter, AUDIO_METER_WIDTH, true, mtm);
    tracks.register_timeline_chrome(Chrome {
        tools: tool_container.clone(),
        tools_width,
        meter: meter_container.clone(),
        meter_width,
    });
    let timeline = stack(false, mtm);
    timeline.setDetachesHiddenViews(false);
    timeline.setDistribution(NSStackViewDistribution::Fill);
    timeline.setSpacing(0.0);
    for axis in [
        NSLayoutConstraintOrientation::Horizontal,
        NSLayoutConstraintOrientation::Vertical,
    ] {
        tracks.setContentHuggingPriority_forOrientation(NSLayoutPriorityDefaultLow, axis);
        tracks.setContentCompressionResistancePriority_forOrientation(
            NSLayoutPriorityDefaultLow,
            axis,
        );
    }
    timeline.addArrangedSubview(&tool_container);
    timeline.addArrangedSubview(&tracks);
    timeline.addArrangedSubview(&meter_container);
    let tracks_view: &NSView = &tracks;
    for child in [&*tool_container, tracks_view, &*meter_container] {
        child
            .topAnchor()
            .constraintEqualToAnchor(&timeline.topAnchor())
            .setActive(true);
        child
            .bottomAnchor()
            .constraintEqualToAnchor(&timeline.bottomAnchor())
            .setActive(true);
    }
    (timeline, tracks, meter)
}
