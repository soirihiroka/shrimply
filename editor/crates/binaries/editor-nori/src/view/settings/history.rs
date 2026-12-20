//! Project history uses the same virtualized tree controls as the inspector.
//! The graph connects revisions by branch ancestry, independently of tag expansion.
use super::*;
use crate::app::{
    push_focus,
    settings::model::{HistoryGraph, HistoryLane, HistoryRow},
};
use nori_ui::{
    TreeRow, TreeView,
    canvas::{Color, Stroke},
};

const ROW_HEIGHT: f32 = 50.;
const LANE_WIDTH: f32 = 15.;

pub(super) fn draw(
    ui: &mut Ui<'_>,
    content: Rect,
    mut insets: [f32; 2],
    graph: &mut HistoryGraph,
    choices: &[Choice],
    order: &mut Vec<FocusTarget>,
) -> (Rect, [f32; 2]) {
    let mut list = nori_ui::ScrollView::new(content)
        .edge_insets(insets[0], insets[1])
        .safe_viewport();
    let mut details = content;
    let divider = if content.width() >= 700. {
        list.max.x = list.min.x + (list.width() * 0.49).floor();
        details.min.x = list.right() + 1.;
        Rect::from_xywh(list.right(), list.top(), 1., list.height())
    } else {
        list.max.y = list.min.y + (list.height() * 0.46).floor();
        details.min.y = list.bottom() + 1.;
        insets[0] = 0.;
        Rect::from_xywh(list.left(), list.bottom(), list.width(), 1.)
    };
    let colors = ui.colors();
    ui.painter.rect_filled(list, 0., colors.list_surface);
    ui.painter.rect_filled(divider, 0., colors.border);
    let HistoryGraph {
        rows,
        lanes,
        scroll,
        columns,
    } = graph;
    if ui.is_interactive() {
        for (i, row) in rows.iter().enumerate() {
            let top = i as f32 * ROW_HEIGHT;
            for choice in row.toggle.into_iter().chain([row.choice]) {
                push_focus(order, Action::Choice(choice), Some(top..top + ROW_HEIGHT));
            }
        }
    }
    TreeView::new()
        .row_height(ROW_HEIGHT)
        .radius(Radius::Fixed(0.))
        .show(ui, list, scroll, rows.len(), |ui, index, slot| {
            let entry = &rows[index];
            let choice = &choices[entry.choice];
            let mut row = TreeRow::new(&choice.label, 0)
                .selected(choice.selected)
                .select(Action::Choice(entry.choice));
            if let Some(toggle) = entry.toggle {
                row = row
                    .expanded(Some(choices[toggle].selected))
                    .toggle(Action::Choice(toggle));
            }
            slot.draw_with(ui, row, |ui, mut area, state| {
                let spacing = LANE_WIDTH.min(area.width() * 0.36 / *columns as f32);
                let ink = draw_lanes(
                    ui,
                    area,
                    spacing,
                    lanes,
                    entry,
                    state.selected,
                    index + 1 == rows.len(),
                );
                area.min.x += spacing * *columns as f32 + 8.;
                area.max.x = (area.right() - 6.).max(area.left());
                let title = FontId::proportional(13.).semibold();
                let small = FontId::proportional(11.);
                let fg = state.foreground;
                if entry.more {
                    ui.painter.text_ellipsized(area, &choice.label, title, fg);
                    return;
                }
                let center = area.center().y;
                let mut label = Rect::from_xywh(area.left(), center - 19., area.width(), 20.);
                if let Some(branch) = &entry.branch {
                    let width = (small.semibold().width(branch) + 12.).min(label.width() * 0.55);
                    let badge =
                        Rect::from_xywh(label.right() - width, label.top() + 1., width, 18.);
                    ui.painter.rect_filled(badge, 5., ink.alpha_multiply(0.16));
                    ui.painter.text_ellipsized(
                        badge.outset(vec2(-6., 0.)),
                        branch,
                        small.semibold(),
                        fg,
                    );
                    label.max.x = (badge.left() - 6.).max(label.left());
                }
                if entry.tagged && label.width() > 18. {
                    nori_ui::icon(
                        &ui.painter,
                        "tag-symbolic",
                        Rect::from_xywh(label.left(), center - 16., 14., 14.),
                        fg,
                    );
                    label.min.x += 18.;
                }
                ui.painter.text_ellipsized(label, &choice.label, title, fg);
                ui.painter.text_ellipsized(
                    Rect::from_xywh(area.left(), center + 2., area.width(), 16.),
                    &entry.subtitle,
                    small,
                    fg.alpha_multiply(0.72),
                );
                ui.painter.rect_filled(
                    Rect::from_xywh(area.left(), area.bottom() - 1., area.width(), 1.),
                    0.,
                    colors.border.alpha_multiply(0.5),
                );
            });
        });
    (details, insets)
}

fn draw_lanes(
    ui: &Ui<'_>,
    area: Rect,
    spacing: f32,
    lanes: &[HistoryLane],
    row: &HistoryRow,
    selected: bool,
    last: bool,
) -> Color {
    let c = ui.theme.colors;
    let palette = [
        c.accent_blue_standalone,
        c.accent_green_standalone,
        c.accent_orange_standalone,
        c.accent_purple_standalone,
        c.accent_pink_standalone,
        c.accent_teal_standalone,
    ];
    let color = |lane: &HistoryLane| palette[lane.column % palette.len()];
    let x = |lane: &HistoryLane| area.left() + (lane.column as f32 + 0.5) * spacing;
    let current = &lanes[row.lane];
    let center = vec2(x(current), area.center().y);
    let id = row.revision;
    for lane in lanes {
        if id > lane.head
            || lane
                .fork
                .is_some_and(|fork| id < fork || row.more && id == fork)
        {
            continue;
        }
        let stroke = Stroke::new(1.7, color(lane));
        let left = x(lane);
        if lane.fork == Some(id) {
            let mut path = ika::draw::Path::builder();
            path.begin([left, area.top()].into());
            path.cubic_bezier_to(
                [left, center.y].into(),
                [left, center.y].into(),
                [center.x, center.y].into(),
            );
            path.end(false);
            ui.painter.path_stroke(&path.build(), stroke);
        } else {
            let top = if id == lane.head && !row.more {
                center.y
            } else {
                area.top()
            };
            let bottom = if last && !row.more {
                center.y
            } else {
                area.bottom()
            };
            ui.painter
                .line_segment([vec2(left, top), vec2(left, bottom)], stroke);
        }
    }
    let ink = color(current);
    if !row.more {
        let radius = if selected || row.branch.is_some() {
            5.
        } else {
            3.5
        };
        ui.painter
            .circle_filled(center, radius + 1.5, ui.colors().list_surface);
        ui.painter.circle_filled(center, radius, ink);
        if row.tagged {
            ui.painter
                .circle_filled(center, radius * 0.48, ui.colors().list_surface);
        }
    }
    ink
}
