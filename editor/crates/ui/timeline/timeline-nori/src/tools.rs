//! Mounted timeline toolbar. Each section observes only its own selected tool.
use super::{TimelineTool, TimelineTools, ToolState};
use nori_ui::{Button, ButtonStyle, Frame, Icon, Mount, View, signals::ReadSignal};
use shrimply_components_nori::{Rect, theme::Theme};
use std::hash::Hash;

pub const BUTTON: f32 = 34.;
const GAP: f32 = 4.;
pub const WIDTH: f32 = BUTTON + 2. * GAP;

pub fn toolbar<A: Copy + Hash + Eq + 'static, P: Clone + PartialEq + 'static>(
    mount: &Mount,
    tools: TimelineTools,
    state: ReadSignal<ToolState>,
    action: fn(usize) -> A,
) -> View<A, Theme, P> {
    let mut sections = Vec::new();
    let mut heights = Vec::new();
    let mut start = 0;
    for section in
        TimelineTool::ALL.chunk_by(|a, b| a.description().section == b.description().section)
    {
        let divider = start != 0;
        let section_start = start;
        start += section.len();
        heights.push((BUTTON + GAP) * section.len() as f32 + if divider { 1. + GAP } else { GAP });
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
            move |ui: &mut Frame<'_, A, Theme>, bounds: Rect, _: &P| {
                let selected = active.get();
                let x = bounds.right() - WIDTH + GAP;
                let mut y = bounds.top();
                if divider {
                    ui.painter.rect_filled(
                        Rect::from_xywh(x, y, BUTTON, 1.),
                        0.,
                        ui.colors().border,
                    );
                    y += 1.;
                }
                y += GAP;
                for (index, &tool) in section.iter().enumerate() {
                    let tools = tools.clone();
                    let button = Button::new(&labels[index], action(section_start + index))
                        .style(ButtonStyle::TOOL)
                        .selected(selected == Some(index))
                        .on_click(move || tool.activate(&tools));
                    ui.draw(
                        button.child(Icon::new(tool.description().icon)),
                        Rect::from_xywh(x, y, BUTTON, BUTTON),
                    );
                    y += BUTTON + GAP;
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
