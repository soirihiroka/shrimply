//! Mounted timeline toolbar. Each section observes only its own selected tool.
use super::{TimelineTool, TimelineTools, ToolState};
use nori_ui::{Frame, Icon, Mount, ToolRail, View, signals::ReadSignal};
use shrimply_components_nori::{Rect, theme::Theme};
use std::hash::Hash;

pub const MIN_HEIGHT: f32 = {
    let mut height = ToolRail::GAP;
    let mut i = 0;
    while i < TimelineTool::ALL.len() {
        if i > 0
            && TimelineTool::ALL[i].description().section
                != TimelineTool::ALL[i - 1].description().section
        {
            height += ToolRail::DIVIDER + ToolRail::GAP;
        }
        height += ToolRail::BUTTON + ToolRail::GAP;
        i += 1;
    }
    height
};

pub fn toolbar<A: Copy + Hash + Eq + 'static>(
    mount: &Mount,
    tools: TimelineTools,
    state: ReadSignal<ToolState>,
    action: fn(usize) -> A,
) -> View<A, Theme> {
    let mut sections = Vec::new();
    let mut heights = Vec::new();
    let mut start = 0;
    for section in
        TimelineTool::ALL.chunk_by(|a, b| a.description().section == b.description().section)
    {
        let divider = start != 0;
        let section_start = start;
        start += section.len();
        heights.push(ToolRail::section_height(section.len(), divider));
        let state = state.clone();
        let tools = tools.clone();
        sections.push(mount.component(move |scope| {
            let active = scope.runtime().create_memo(move || {
                let current = state.get();
                section.iter().position(|tool| tool.active(current))
            });
            let labels: Vec<_> = section
                .iter()
                .map(|tool| shrimply_i18n::text(tool.description().label))
                .collect();
            move |ui: &mut Frame<'_, A, Theme>, bounds: Rect, _: &()| {
                let selected = active.get();
                let mut rail = ToolRail::section(bounds, divider);
                if divider {
                    rail.divider(ui);
                }
                for (index, &tool) in section.iter().enumerate() {
                    let tools = tools.clone();
                    let button = ToolRail::button(&labels[index], action(section_start + index))
                        .selected(selected == Some(index))
                        .on_click(move || tool.activate(&tools));
                    ui.draw(
                        button.child(Icon::new(tool.description().icon)),
                        rail.slot(),
                    );
                }
            }
        }));
    }
    mount.group(sections, move |bounds, placements| {
        let mut y = bounds.top();
        for (slot, &height) in placements.iter_mut().zip(&heights) {
            *slot = Rect::from_xywh(
                bounds.left(),
                y,
                bounds.width(),
                height.min((bounds.bottom() - y).max(0.)),
            );
            y += height;
        }
    })
}
