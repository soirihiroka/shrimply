//! Project history uses the same virtualized tree controls as the inspector.
//! The graph connects revisions by branch ancestry, independently of checkpoint expansion.
use super::*;
use crate::app::{
    push_focus,
    settings::model::{HistoryGraph, HistoryLane, HistoryRow},
};
use nori_ui::{
    TreeRow, TreeView,
    canvas::{Color, Stroke},
};
use shrimply_i18n::text;

const ROW_HEIGHT: f32 = 30.;
const LANE_WIDTH: f32 = 15.;

pub(super) fn draw(
    ui: &mut Ui<'_>,
    content: Rect,
    insets: [f32; 2],
    graph: &mut HistoryGraph,
    choices: &[Choice],
    order: &mut Vec<FocusTarget>,
    details: &mut nori_ui::VirtualList,
) {
    let mut list = nori_ui::ScrollView::new(content)
        .edge_insets(insets[0], insets[1])
        .safe_viewport();
    let mut lower = list;
    list.max.y = list.top() + (list.height() * 0.48).floor();
    lower.min.y = list.bottom() + 1.;
    let divider = Rect::from_xywh(list.left(), list.bottom(), list.width(), 1.);
    let colors = ui.colors();
    ui.painter.rect_filled(list, 0., colors.list_surface);
    ui.painter.rect_filled(divider, 0., colors.border);
    let HistoryGraph {
        rows,
        lanes,
        scroll,
        columns,
        ..
    } = graph;
    if ui.is_interactive()
        && std::mem::take(&mut graph.reveal)
        && let Some(index) = rows.iter().position(|r| choices[r.choice].selected)
    {
        let top = ROW_HEIGHT * index as f32;
        scroll.set_extent(ROW_HEIGHT * rows.len() as f32, list.height());
        scroll.reveal(top..top + ROW_HEIGHT);
    }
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
                let fg = state.foreground;
                let font = FontId::body();
                let small = FontId::supporting();
                if entry.more {
                    ui.painter.text_ellipsized(area, &choice.label, font, fg);
                    return;
                }
                let meta = if area.width() >= 490. {
                    entry.subtitle.as_str()
                } else {
                    entry.subtitle.split("   ·   ").next().unwrap_or_default()
                };
                let width = (small.width(meta) + 2.).min(area.width() * 0.42);
                let end = Rect::from_xywh(area.right() - width, area.top(), width, area.height());
                ui.painter
                    .text_ellipsized(end, meta, small, fg.alpha_multiply(0.74));
                area.max.x = (end.left() - 8.).max(area.left());
                for (label, color) in [
                    (entry.branch.as_deref(), ink),
                    (
                        entry.checkpoint.as_deref(),
                        ui.theme.colors.accent_orange_standalone,
                    ),
                ] {
                    let Some(label) = label else {
                        continue;
                    };
                    let width = (small.semibold().width(label) + 12.).min(area.width() * 0.52);
                    if width < 26. {
                        break;
                    }
                    let badge = Rect::from_xywh(area.left(), area.center().y - 10., width, 20.);
                    ui.painter
                        .rect_filled(badge, 5., color.alpha_multiply(0.22));
                    ui.painter.text_ellipsized(
                        badge.outset(vec2(-6., 0.)),
                        label,
                        small.semibold(),
                        fg,
                    );
                    area.min.x += width + 6.;
                }
                ui.painter.text_ellipsized(area, &entry.subject, font, fg);
            });
        });
    draw_details(ui, lower, graph, choices, order, details);
}

fn draw_details(
    ui: &mut Ui<'_>,
    mut area: Rect,
    graph: &HistoryGraph,
    choices: &[Choice],
    order: &mut Vec<FocusTarget>,
    scroll: &mut nori_ui::VirtualList,
) {
    let colors = ui.theme.colors;
    let button = ui.theme.sheet_style().control_height;
    let height = (button + 12.).max(60.).min(area.height());
    let header = Rect::from_xywh(area.left(), area.top(), area.width(), height);
    area.min.y += height;
    let mut title = header.outset(vec2(-12., 0.));
    title.max.x -= graph.buttons.len() as f32 * (button + 4.);
    if title.width() > 0. {
        Label::new(&graph.subject)
            .font(FontId::body().semibold())
            .subtitle(&graph.metadata)
            .paint(&ui.painter, title, colors.window_fg);
    }
    for &(index, icon) in &graph.buttons {
        let slot = Rect::from_xywh(
            title.right() + 4.,
            header.center().y - button * 0.5,
            button,
            button,
        );
        title.max.x += button + 4.;
        ui.draw(
            Button::new(&choices[index].label, Action::Choice(index))
                .style(ButtonStyle::TEXT)
                .child(Icon::new(icon)),
            slot,
        );
        if ui.is_interactive() {
            push_focus(order, Action::Choice(index), None);
        }
    }
    let width = (area.width() - 24.).max(1.);
    let description =
        (!graph.description.is_empty()).then(|| Label::new(&graph.description).wrapped(width));
    let status = (!graph.status.is_empty()).then(|| Label::new(&graph.status).wrapped(width));
    let intro = description
        .iter()
        .chain(status.iter())
        .map(|label| label.height().ceil() + 12.)
        .sum::<f32>();
    let font = FontId::body();
    let line = font.line_height().ceil();
    let stacked = width < 420.;
    let row_height = line + 14. + if stacked { line + 2. } else { 0. };
    let extent = intro + graph.changes.len() as f32 * row_height;
    nori_ui::ScrollView::new(area).show(ui, scroll, extent, |ui, _, offset| {
        let mut y = area.top() - offset;
        for label in description.iter().chain(status.iter()) {
            let height = label.height().ceil() + 12.;
            ui.draw(label, Rect::from_xywh(area.left() + 12., y, width, height));
            y += height;
        }
        let first = ((offset - intro) / row_height) as usize;
        y += first as f32 * row_height;
        let fg = colors.window_fg;
        let dim = fg.alpha_multiply(ui.colors().dim_opacity);
        for (field, before, after) in graph.changes.iter().skip(first) {
            if y >= area.bottom() {
                break;
            }
            let mut values = Rect::from_xywh(area.left() + 12., y + 7., width, line);
            ui.painter.rect_filled(
                Rect::from_xywh(values.left(), y, width, 1.),
                0.,
                colors.border,
            );
            y += row_height;
            let mut title = values;
            if stacked {
                values = Rect::from_xywh(values.left(), values.top() + line + 2., width, line);
            } else {
                title.max.x = title.left() + (width * 0.32).min(260.);
                values.min.x = title.right() + 12.;
            }
            ui.painter.text_ellipsized_start(title, field, font, fg);
            let (prefix, value, color) = match (before, after) {
                (Some(old), Some(new)) if old != new => {
                    let arrow = font.width("→").ceil() + 2.;
                    let gap = 8.;
                    let space = (values.width() - arrow - 2. * gap).max(0.);
                    let end = space - (font.semibold().width(new).ceil() + 2.).min(space * 0.5);
                    let old_width = (font.width(old).ceil() + 2.).min(end);
                    let [left, middle, right] = row(
                        values,
                        gap,
                        [
                            Item::fixed(vec2(old_width, line)),
                            Item::fixed(vec2(arrow, line)),
                            Item::stretch(vec2(0., line)),
                        ],
                    );
                    ui.painter.text_ellipsized(left, old, font, dim);
                    ui.painter.text_ellipsized(middle, "→", font, dim);
                    ui.painter.text_ellipsized(right, new, font.semibold(), fg);
                    continue;
                }
                (None, Some(value)) => (text("Added"), value, colors.accent_green_standalone),
                (Some(value), None) => (text("Removed"), value, colors.error),
                // Different arrays and long strings can have identical previews.
                _ => {
                    ui.painter
                        .text_ellipsized(values, text("Changed"), font, dim);
                    continue;
                }
            };
            let badge = font.semibold();
            ui.painter.text_ellipsized(values, &prefix, badge, color);
            values.min.x += badge.width(&prefix).ceil() + 10.;
            if values.width() > 0. {
                ui.painter.text_ellipsized(values, value, font, fg);
            }
        }
    });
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
        if row.checkpoint.is_some() {
            ui.painter
                .circle_filled(center, radius * 0.48, ui.colors().list_surface);
        }
    }
    ink
}
