use super::*;
use crate::app::About;
use nori_ui::{ButtonColor, RowGroup, button::Radius, canvas::sp};
use shrimply_components_nori::about;

const TOP: f32 = 12.;
const GROUP_SPACING: f32 = 18.;
const ICON_AREA: f32 = 134.;
const NAME_HEIGHT: f32 = 32.;
const DEVELOPER_HEIGHT: f32 = 20.;
const LABEL_GAP: f32 = 6.;
const VERSION_MARGIN: f32 = 3.;

fn version_height() -> f32 {
    30_f32.max(FontId::body().semibold().line_height() + 8.)
}

fn section(choice: &crate::app::Choice) -> u8 {
    match choice.about_target() {
        About::Details => 0,
        About::Link(_) => 1,
        _ => 2,
    }
}

pub(super) fn draw(
    dialog: &mut Dialog,
    page: About,
    ui: &mut Ui<'_>,
    body: Rect,
    pointer: Pointer,
) {
    let style = ui.theme.about_style();
    let chrome = match style.dismiss {
        nori_ui::theme::DismissPlacement::Footer => style.footer.height,
        _ => style.header_height,
    };
    // Keep the same shell through navigation. Count the actual separators
    // with the same row metrics that position the actions.
    let overview = if page == About::Overview {
        &*dialog
    } else {
        dialog.previous_page.as_deref().expect("About overview")
    };
    let group = RowGroup::new(&ui.theme);
    let actions = overview.choices[1..]
        .chunk_by(|a, b| section(a) == section(b))
        .map(|rows| group.extent(rows.len(), style.row_height) + GROUP_SPACING)
        .sum::<f32>();
    let height = chrome
        + TOP
        + ICON_AREA
        + sp(NAME_HEIGHT + DEVELOPER_HEIGHT)
        + 2. * LABEL_GAP
        + VERSION_MARGIN
        + version_height()
        + 24.
        + actions;
    let detail = page != About::Overview;
    let detail_back = detail.then_some(dialog.back_preview).flatten();
    let modal_back = detail_back
        .is_none()
        .then_some(dialog.back_preview)
        .flatten();
    modal(dialog, vec2(360., height))
        .back_preview(modal_back)
        .background(ui.colors().background)
        .show(ui, body, pointer, |ui, panel| {
            dialog.modal_bounds = Some(ui.surface_bounds(panel));
            let mut slide = std::mem::take(&mut dialog.slide);
            let mut previous = dialog.previous_page.take();
            let running = slide.show_with_back(ui, panel, detail, detail_back, |ui, front| {
                let current = if front == detail {
                    &mut *dialog
                } else if let Some(other) = previous.as_deref_mut() {
                    other
                } else {
                    return;
                };
                draw_page(current, current.about.expect("About page"), ui, panel);
            });
            dialog.slide = slide;
            if detail || running {
                dialog.previous_page = previous;
            }
        });
}

fn draw_page(dialog: &mut Dialog, page: About, ui: &mut Ui<'_>, panel: Rect) {
    let mut sheet = nori_ui::Sheet::with_response(
        ui,
        panel,
        panel,
        page == About::Overview,
        nori_ui::SheetResponse::About(Action::Dismiss),
    );
    let fg = ui.theme.colors.window_fg;
    let main = page == About::Overview;
    dialog.focus_order.clear();
    if !main {
        sheet.back_button(ui, Action::Choice(0));
        nori_ui::Sheet::title(ui, sheet.header, &dialog.title, ui.colors().background);
    }
    for action in [Action::Choice(0), Action::Dismiss] {
        crate::app::push_focus(&mut dialog.focus_order, action, None);
    }
    let viewport = sheet.content;
    let width = panel.width() - 24.;
    let left = panel.left() + 12.;
    let behavior = ui.theme.scroll_behavior();
    dialog.scroll.set_scroll_behavior(behavior);
    ui.controls.animating |= dialog.scroll.advance_overscroll();
    let origin = viewport.top() - dialog.scroll.displaced_offset(behavior);
    let mut y = origin + if main { TOP } else { GROUP_SPACING };
    let group = RowGroup::new(&ui.theme);
    let row_height = ui.theme.about_style().row_height;
    ui.with_clip(viewport, |ui| {
        if main {
            let center = panel.center().x;
            launcher::logo(
                ui,
                Rect::from_center_size(vec2(center, y + 64.), Vec2::splat(128.)),
            );
            y += ICON_AREA;
            for (label, font, h) in [
                (
                    about::NAME,
                    FontId::proportional(sp(26.)).semibold(),
                    NAME_HEIGHT,
                ),
                (about::DEVELOPER, FontId::body(), DEVELOPER_HEIGHT),
            ] {
                let h = sp(h);
                ui.painter.text(
                    vec2(center, y + h * 0.5),
                    Align2::CENTER_CENTER,
                    label,
                    font,
                    fg,
                );
                y += h + LABEL_GAP;
            }
            let version = &dialog.choices[0].label;
            let version_h = version_height();
            let version_top = y + VERSION_MARGIN - origin;
            dialog.focus_order[0].range = Some(version_top..version_top + version_h);
            ui.draw(
                Button::new(version, Action::Choice(0))
                    .radius(Radius::Full)
                    .style(ButtonStyle::SURFACE)
                    .color(ButtonColor::Primary),
                Rect::from_center_size(
                    vec2(center, y + VERSION_MARGIN + version_h * 0.5),
                    vec2(
                        (FontId::body().semibold().width(version) + 36.).min(width),
                        version_h,
                    ),
                ),
            );
            y += VERSION_MARGIN + version_h + 24.;
        } else if page != About::Credits {
            let text =
                nori_ui::Paragraph::new(&dialog.message, FontId::body(), width, sp(20.), false);
            text.draw(&ui.painter, vec2(left, y), fg);
            y += text.extent();
            if !dialog.message.is_empty() {
                y += GROUP_SPACING;
            }
        }
        if page == About::Credits {
            for &(section, entries) in about::CREDIT_SECTIONS {
                for (label, font) in std::iter::once((section, FontId::body().semibold()))
                    .chain(entries.iter().map(|&name| (name, FontId::body())))
                {
                    let line = nori_ui::Paragraph::new(label, font, width, sp(22.), false);
                    line.draw(&ui.painter, vec2(left, y), fg);
                    y += line.extent();
                }
                y += GROUP_SPACING;
            }
        }
        let mut indices = ui.scratch.vec();
        indices.extend(1..dialog.choices.len());
        for rows in
            indices.chunk_by(|&a, &b| section(&dialog.choices[a]) == section(&dialog.choices[b]))
        {
            let mut height = 0.;
            for (&i, range) in group.layout(rows, |_| row_height) {
                height = range.end;
                let offset = y - origin;
                crate::app::push_focus(
                    &mut dialog.focus_order,
                    Action::Choice(i),
                    Some(offset + range.start..offset + range.end),
                );
            }
            group.show(
                ui,
                Rect::from_xywh(left, y, width, height),
                rows,
                |_| row_height,
                |ui, &i, row| {
                    let label = &dialog.choices[i].label;
                    Button::new(label, Action::Choice(i))
                        .style(ButtonStyle::TEXT)
                        .radius(Radius::Fixed(0.))
                        .draw_with(ui, row, |p, _, color| {
                            let icon =
                                if !matches!(dialog.choices[i].about_target(), About::Link(_)) {
                                    "go-next-symbolic"
                                } else {
                                    "external-link-symbolic"
                                };
                            let slot = Rect::from_center_size(
                                vec2(row.right() - 21., row.center().y),
                                Vec2::splat(16.),
                            );
                            Icon::new(icon).paint(p, slot, color);
                            p.system_text_ellipsized(
                                Rect::from_xywh(
                                    row.left() + 14.,
                                    row.top(),
                                    row.width() - 52.,
                                    row.height(),
                                ),
                                label,
                                FontId::body(),
                                color,
                            );
                        });
                },
            );
            y += height + GROUP_SPACING;
        }
    });
    let height = y - origin;
    let previous = dialog.scroll.offset();
    dialog.scroll.set_extent(height, viewport.height());
    ui.controls.animating |= dialog.scroll.offset() != previous;
    nori_ui::ScrollView::new(viewport).overlay(ui, &mut dialog.scroll);
}
