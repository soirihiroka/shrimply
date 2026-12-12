use super::*;
use crate::app::{About, FocusTarget};
use nori_ui::{ButtonColor, RowGroup, button::Radius};
use shrimply_components_core::about;

const TOP: f32 = 12.;
const GROUP_SPACING: f32 = 18.;
const ICON_AREA: f32 = 134.;
const NAME_HEIGHT: f32 = 32.;
const DEVELOPER_HEIGHT: f32 = 20.;
const LABEL_GAP: f32 = 6.;
const VERSION_AREA: f32 = 57.;

fn section(choice: &crate::app::Choice) -> u8 {
    match choice.about_target() {
        About::Details => 0,
        About::Link(_) => 1,
        _ => 2,
    }
}

// AdwAboutDialog's main page uses a 128px application icon, a copyable
// version pill and three groups. Subpages share the same scroll viewport.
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
        + NAME_HEIGHT
        + DEVELOPER_HEIGHT
        + 2. * LABEL_GAP
        + VERSION_AREA
        + actions;
    Modal::new(vec2(360., height))
        .background(ui.colors().background)
        .opening_elapsed(dialog.opened_at.elapsed())
        .exit_elapsed(dialog.closed_at.map(|t| t.elapsed()))
        .show(ui, body, pointer, |ui, panel| {
            dialog.modal_bounds = Some(ui.surface_bounds(panel));
            let mut slide = std::mem::take(&mut dialog.slide);
            let mut previous = dialog.previous_page.take();
            let detail = page != About::Overview;
            let running = slide.show(ui, panel, detail, |ui, front| {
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
    let sheet = nori_ui::Sheet::with_response(
        ui,
        panel,
        panel,
        page == About::Overview,
        Action::Dismiss,
        nori_ui::SheetResponse::About,
    );
    let mut header = sheet.header;
    let fg = ui.theme.colors.window_fg;
    let main = page == About::Overview;
    dialog.focus_order.clear();
    if !main {
        ui.draw(
            Button::new("Back", Action::Choice(0)).child(Icon::new("go-previous-symbolic")),
            Rect::from_center_size(sheet.leading.center(), Vec2::splat(34.)),
        );
        let clearance = sheet.leading.right() - panel.left();
        header.min.x = header.left().max(sheet.leading.right());
        header.max.x = header.right().min(panel.right() - clearance);
        nori_ui::Sheet::title(ui, header, &dialog.title, ui.colors().background);
    }
    for action in [Action::Choice(0), Action::Dismiss] {
        dialog.focus_order.push(FocusTarget {
            action,
            range: None,
            tab_stop: true,
        });
    }
    let viewport = sheet.content;
    let width = panel.width() - 24.;
    let left = panel.left() + 12.;
    let origin = viewport.top() - dialog.scroll.offset;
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
                    FontId::proportional(26.).semibold(),
                    NAME_HEIGHT,
                ),
                (about::DEVELOPER, FontId::body(), DEVELOPER_HEIGHT),
            ] {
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
            let version_top = y + 3. - origin;
            dialog.focus_order[0].range = Some(version_top..version_top + 30.);
            ui.draw(
                Button::new(version, Action::Choice(0))
                    .radius(Radius::Full)
                    .style(ButtonStyle::SURFACE)
                    .color(ButtonColor::Primary),
                Rect::from_center_size(
                    vec2(center, y + 18.),
                    vec2(
                        (FontId::body().semibold().width(version) + 36.).min(width),
                        30.,
                    ),
                ),
            );
            y += VERSION_AREA;
        } else if page != About::Credits {
            let text = nori_ui::Paragraph::new(&dialog.message, FontId::body(), width, 20., false);
            text.draw(&ui.painter, vec2(left, y), fg);
            y += text.extent();
            if !dialog.message.is_empty() {
                y += GROUP_SPACING;
            }
        }
        if page == About::Credits {
            for &(section, entries) in about::CREDIT_SECTIONS {
                ui.painter.text(
                    vec2(left, y + 11.),
                    Align2::LeftCenter,
                    section,
                    FontId::body().semibold(),
                    fg,
                );
                y += 28.;
                for entry in entries {
                    ui.painter.text(
                        vec2(left, y + 11.),
                        Align2::LeftCenter,
                        *entry,
                        FontId::body(),
                        fg,
                    );
                    y += 22.;
                }
                y += GROUP_SPACING;
            }
        }
        let mut indices = ui.scratch.vec();
        for i in 1..dialog.choices.len() {
            indices.push(i);
        }
        for rows in
            indices.chunk_by(|&a, &b| section(&dialog.choices[a]) == section(&dialog.choices[b]))
        {
            let mut height = 0.;
            for (&i, range) in group.layout(rows, |_| row_height) {
                height = range.end;
                let offset = y - origin;
                dialog.focus_order.push(FocusTarget {
                    action: Action::Choice(i),
                    range: Some(offset + range.start..offset + range.end),
                    tab_stop: true,
                });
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
    dialog.settings_scroll_limit = (height - viewport.height()).max(0.);
    if dialog.scroll.offset > dialog.settings_scroll_limit {
        dialog.scroll.offset = dialog.settings_scroll_limit;
        ui.controls.animating = true;
    }
    dialog
        .scrollbar
        .show(ui, viewport, height, &mut dialog.scroll);
}
