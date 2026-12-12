use super::*;
use crate::app::FocusTarget;
use nori_ui::{Label, Role, Sheet, SheetResponse};

pub(super) fn draw(dialog: &mut Dialog, ui: &mut Ui<'_>, body: Rect, pointer: Pointer) {
    Modal::new(vec2(620., 500.))
        .opening_elapsed(dialog.opened_at.elapsed())
        .exit_elapsed(dialog.closed_at.map(|t| t.elapsed()))
        .show(ui, body, pointer, |ui, panel| {
            dialog.modal_bounds = Some(ui.surface_bounds(panel));
            let browser = dialog.location.as_mut().expect("directory");
            let input = dialog.input.as_mut().expect("location");
            let label = crate::app::settings::model::text(&browser.request, "accept_label");
            let enabled = !input.text().is_empty();
            let sheet = Sheet::with_response(
                ui,
                panel,
                panel,
                false,
                SheetResponse::confirm(
                    Button::new(label, Action::Choice(1)).disabled(!enabled),
                    Action::Dismiss,
                ),
            );
            Sheet::title(ui, sheet.header, &dialog.title, ui.colors().dialog);
            let mut viewport = sheet.content;
            let top = viewport.top() + 6.;
            let left = viewport.left() + 12.;
            let right = viewport.right() - 12.;
            let parent = browser.directory.parent().is_some();
            ui.draw(
                Button::new("Parent folder", Action::Choice(2))
                    .disabled(!parent)
                    .child(Icon::new("go-up-symbolic")),
                Rect::from_xywh(left, top, 34., 34.),
            );
            TextField::new(input)
                .placeholder(&browser.directory.to_string_lossy())
                .show(
                    ui,
                    Rect::from_xywh(left + 40., top, (right - left - 80.).max(0.), 34.),
                    Action::Entry,
                    "Location",
                    Role::TextInput,
                );
            ui.draw(
                Button::new("Go", Action::Choice(0)).child(Icon::new("go-next-symbolic")),
                Rect::from_xywh(right - 34., top, 34., 34.),
            );
            viewport.min.y = (top + 44.).min(viewport.bottom());
            let height = ui.theme.sheet_style().row_height.min(40.);
            let total = height * browser.entries.len() as f32;
            dialog.settings_scroll_limit = (total - viewport.height()).max(0.);
            let visible = dialog
                .scroll
                .visible(browser.entries.len(), height, viewport.height());
            let key = (browser.entries.len(), height, parent, enabled);
            if browser.focus_key != Some(key) {
                browser.focus_key = Some(key);
                dialog.focus_order.clear();
                let mut focus = |action, range| {
                    dialog.focus_order.push(FocusTarget {
                        action,
                        range,
                        tab_stop: true,
                    })
                };
                focus(Action::Entry, None);
                focus(Action::Choice(0), None);
                if parent {
                    focus(Action::Choice(2), None);
                }
                for i in 0..browser.entries.len() {
                    let y = i as f32 * height;
                    focus(Action::Choice(3 + i), Some(y..y + height));
                }
                if enabled {
                    focus(Action::Choice(1), None);
                }
                focus(Action::Dismiss, None);
            }
            ui.with_vertical_scroll(viewport, |ui| {
                if browser.pending.is_some() {
                    ui.draw(
                        nori_ui::Spinner(dialog.opened_at.elapsed()),
                        Rect::from_center_size(viewport.center(), Vec2::splat(24.)),
                    );
                } else if browser.entries.is_empty() {
                    let msg = if dialog.message.is_empty() {
                        "Empty folder"
                    } else {
                        &dialog.message
                    };
                    ui.draw(Label::new(msg), viewport.outset(Vec2::splat(-12.)));
                }
                for i in visible {
                    let entry = &browser.entries[i];
                    let name = entry.path.file_name().expect("file name").to_string_lossy();
                    let row = Rect::from_xywh(
                        left,
                        viewport.top() + height * i as f32 - dialog.scroll.offset,
                        right - left,
                        height,
                    );
                    let icon = if entry.folder {
                        "folder-symbolic"
                    } else {
                        "text-x-generic-symbolic"
                    };
                    Button::new(&name, Action::Choice(3 + i))
                        .role(Role::ListBoxOption)
                        .selected(input.text() == entry.path.to_string_lossy())
                        .draw_with(ui, row, |p, r, fg| {
                            Icon::new(icon).paint(
                                p,
                                Rect::from_center_size(
                                    vec2(row.left() + 18., r.center().y),
                                    Vec2::splat(16.),
                                ),
                                fg,
                            );
                            p.system_text_ellipsized(
                                Rect::from_xywh(
                                    row.left() + 36.,
                                    row.top(),
                                    (row.width() - 48.).max(0.),
                                    height,
                                ),
                                &name,
                                FontId::body(),
                                fg,
                            );
                        });
                }
            });
            dialog
                .scrollbar
                .show(ui, viewport, total, &mut dialog.scroll);
        });
}
