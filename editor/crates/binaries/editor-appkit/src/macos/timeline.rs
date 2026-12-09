use super::layout::{TOOL_RAIL, append_rail_slot, rail_toggle, tool_rail};
use objc2::rc::Retained;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSBox, NSBoxType, NSLayoutConstraint, NSLayoutConstraintOrientation,
    NSLayoutPriorityDefaultLow, NSStackView, NSView,
};
use objc2_foundation::{MainThreadMarker, NSRect};
use shrimply_components_appkit::row_stack;
use shrimply_timeline_nori::{TimelineTool, scene};

// Match the GTK timeline's tool rail, track labels, ruler, and audio-meter widths.
const AUDIO_METER_WIDTH: f64 = shrimply_components_nori::audio_meter::DEFAULT_WIDTH as f64;
const DIVIDER_WIDTH: f64 = 1.0;
const TOOLBAR_WIDTH: f64 = TOOL_RAIL.width as f64;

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
    let scene = scene::Scene::new(
        session.project.clone(),
        session.player_state.clone(),
        session.selection_state.clone(),
        session.preferences.clone(),
        session.property_clipboard.clone(),
        session.playback_performance.clone(),
    )
    .with_options(scene::Options {
        ruler_backdrop: scene::RulerBackdrop::GaussianBlur,
    });
    let tracks = super::canvas::new(
        super::canvas::Content::Timeline(Box::new(scene)),
        session.clone(),
        imports.clone(),
        mtm,
    );
    let tools = tool_rail(mtm);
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
                .constraintEqualToConstant(f64::from(TOOL_RAIL.slot_size))
                .setActive(true);
            divider
                .heightAnchor()
                .constraintEqualToConstant(DIVIDER_WIDTH)
                .setActive(true);
            tools.addArrangedSubview(&divider);
        }
        for &tool in group {
            let description = tool.description();
            let button = rail_toggle(Some(description.icon), description.label, mtm);
            button.setTag(tool as isize);
            unsafe {
                button.setTarget(Some(&*tracks));
                button.setAction(Some(sel!(changeTimelineTool:)));
            }
            tracks.register_tool(tool, button.clone());
            append_rail_slot(&tools, &button);
        }
    }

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
    let timeline = row_stack(0.0, mtm);
    timeline.setDetachesHiddenViews(false);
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
