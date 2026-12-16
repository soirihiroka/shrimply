use super::*;
use nori_signals::AsyncState;
use nori_ui::{Label, Role, Sheet, SheetResponse};

pub(super) fn draw(dialog: &mut Dialog, ui: &mut Ui<'_>, body: Rect, pointer: Pointer) {
    modal(dialog, vec2(620., 500.)).show(ui, body, pointer, |ui, panel| {
        dialog.modal_bounds = Some(ui.surface_bounds(panel));
        let browser = dialog.location.as_mut().expect("directory");
        let input = dialog.input.as_mut().expect("location");
        let label = browser.picker.accept_label.as_str();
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
        let (directory, _) = browser.directory.get();
        let parent = directory.parent().is_some();
        ui.draw(
            Button::new("Parent folder", Action::Choice(2))
                .disabled(!parent)
                .child(Icon::new("go-up-symbolic")),
            Rect::from_xywh(left, top, 34., 34.),
        );
        TextField::new(input)
            .placeholder(&directory.to_string_lossy())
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
        let listing = browser.listing.get();
        let entries = match &listing {
            AsyncState::Ready(entries) => entries.as_ref(),
            _ => &[],
        };
        dialog
            .scroll
            .set_extent(entries.len() as f32 * height, viewport.height());
        let scroll_offset = super::super::scroll_offset(ui, &mut dialog.scroll);
        let visible = dialog
            .scroll
            .visible(entries.len(), height, viewport.height());
        let key = (entries.len(), height, parent, enabled);
        if browser.focus_key != Some(key) {
            browser.focus_key = Some(key);
            dialog.focus_order.clear();
            crate::app::push_focus(&mut dialog.focus_order, Action::Entry, None);
            crate::app::push_focus(&mut dialog.focus_order, Action::Choice(0), None);
            if parent {
                crate::app::push_focus(&mut dialog.focus_order, Action::Choice(2), None);
            }
            for i in 0..entries.len() {
                let y = i as f32 * height;
                crate::app::push_focus(
                    &mut dialog.focus_order,
                    Action::Choice(3 + i),
                    Some(y..y + height),
                );
            }
            if enabled {
                crate::app::push_focus(&mut dialog.focus_order, Action::Choice(1), None);
            }
            crate::app::push_focus(&mut dialog.focus_order, Action::Dismiss, None);
        }
        let view = nori_ui::ScrollView::new(viewport).scrolled(&dialog.scroll);
        view.clip(ui, |ui, _| {
            match &listing {
                AsyncState::Pending(_) => {
                    ui.draw(
                        nori_ui::Spinner::default(),
                        Rect::from_center_size(viewport.center(), Vec2::splat(24.)),
                    );
                }
                AsyncState::Error { error, .. } => {
                    ui.draw(Label::new(error), viewport.outset(Vec2::splat(-12.)));
                }
                AsyncState::Ready(_) if entries.is_empty() => {
                    ui.draw(
                        Label::new("Empty folder"),
                        viewport.outset(Vec2::splat(-12.)),
                    );
                }
                AsyncState::Ready(_) => {}
            }
            for i in visible {
                let entry = &entries[i];
                let name = entry.path.file_name().expect("file name").to_string_lossy();
                let row = Rect::from_xywh(
                    left,
                    viewport.top() + height * i as f32 - scroll_offset,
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
                        p.text_ellipsized(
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
        nori_ui::ScrollView::new(viewport).paint_overlay(ui, &mut dialog.scroll);
    });
}
