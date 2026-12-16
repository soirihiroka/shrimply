//! Mounted timeline toolbar. Each section observes only its own selected tool.
use super::{SharedPreferences, TimelineTool, ToolState};
use nori_signals::Memo;
use nori_ui::{Frame, Icon, Mount, ToolRail, View};
use shrimply_components_nori::{Rect, theme::Theme};
use std::hash::Hash;

pub const MIN_HEIGHT: f32 = {
    let mut dividers = 0;
    let mut i = 1;
    while i < TimelineTool::ALL.len() {
        if TimelineTool::ALL[i].description().section
            != TimelineTool::ALL[i - 1].description().section
        {
            dividers += 1;
        }
        i += 1;
    }
    ToolRail::height_for(TimelineTool::ALL.len(), dividers)
};

pub fn toolbar<A: Copy + Hash + Eq + 'static>(
    mount: &Mount,
    store: SharedPreferences,
    state: Memo<ToolState>,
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
        let store = store.clone();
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
                    let store = store.clone();
                    let selected = selected == Some(index);
                    let button = ToolRail::button(&labels[index], action(section_start + index))
                        .selected(selected)
                        .on_click(move || tool.activate(&store, selected));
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
