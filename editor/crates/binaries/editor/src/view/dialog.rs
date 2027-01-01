mod about;
mod export;
#[cfg(not(target_arch = "wasm32"))]
mod location;
mod shortcut;
use super::*;
use crate::app::{Appearance, Dialog};
use nori_ui::Pointer;
use nori_ui::{Modal, TextField};

pub(super) fn modal(dialog: &Dialog, size: Vec2) -> Modal {
    modal_timing(dialog, Modal::new(size))
}

fn modal_timing(dialog: &Dialog, modal: Modal) -> Modal {
    modal
        .opening_elapsed(dialog.opening_elapsed())
        .exit_elapsed(dialog.closed_at.map(|closed| closed.elapsed()))
        .back_preview(dialog.back_preview)
}

pub(super) fn draw(
    dialog: &mut Dialog,
    screen: &mut Screen,
    ui: &mut Ui<'_>,
    body: Rect,
    pointer: Pointer,
    mut nodes: Option<&mut Nodes>,
    appearance: Appearance,
) {
    #[cfg(any(target_arch = "wasm32", target_os = "android"))]
    if dialog.picker.is_some() {
        modal(dialog, vec2(960., 480.)).show(ui, body, pointer, |ui, panel| {
            dialog.modal_bounds = Some(ui.surface_bounds(panel));
            draw_picker(dialog, ui, panel)
        });
        return;
    }
    if dialog.expression.is_some() {
        if let Screen::Editor(editor) = screen {
            modal(dialog, vec2(720., 460.))
                .opaque()
                .show(ui, body, pointer, |ui, panel| {
                    dialog.modal_bounds = Some(ui.surface_bounds(panel));
                    let Some(view) = &mut dialog.expression else {
                        return;
                    };
                    let index = view.index;
                    let sheet = nori_ui::Sheet::show(ui, panel, panel, false, Action::Dismiss);
                    nori_ui::Sheet::title(
                        ui,
                        sheet.header,
                        &shrimply_i18n::text("Expression"),
                        ui.colors().dialog,
                    );
                    let rect = sheet.content;
                    let id = crate::editor::code::CodeId::Expression(index);
                    if dialog.closed_at.is_some() {
                        view.layer.paint_last(ui, rect.min);
                    } else if let Some(expr) = editor
                        .inspector_state
                        .graphs
                        .expressions
                        .active
                        .get_mut(&index)
                    {
                        view.layer.draw(ui, rect, &(), |ui, rect| {
                            ui.draw(expr.field.component(id), rect)
                        });
                    }
                });
        }
        return;
    }
    if let Some(page) = dialog.about {
        about::draw(dialog, page, ui, body, pointer);
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    if dialog.location.is_some() {
        location::draw(dialog, ui, body, pointer);
        return;
    }
    if dialog.panel.is_some() {
        super::settings::draw(dialog, ui, body, pointer, appearance);
        return;
    }
    if dialog.fonts.is_some() {
        super::fonts::draw(dialog, ui, body, pointer);
        return;
    }
    if let Some(recording) = dialog.shortcut_recording() {
        let chord = recording
            .as_deref()
            .map(|value| value.parse().expect("captured chord"));
        shortcut::draw(dialog, chord, ui, body, pointer, nodes);
        return;
    }
    let pending = dialog.form.as_ref().is_some_and(|f| f.pending);
    let default_dismiss = shrimply_i18n::text(dialog.dismiss_label());
    let dismiss = dialog
        .form
        .as_ref()
        .map_or(default_dismiss.as_ref(), |f| f.spec.cancel_label.as_str());
    let submit = dialog.form.as_ref().map(|f| f.spec.confirm_label.as_str());
    let responses = std::iter::once((dismiss, false))
        .chain(
            dialog
                .choices
                .iter()
                .map(|c| (c.label.as_str(), c.selected)),
        )
        .chain(submit.map(|label| (label, false)));
    let exporting = dialog.is_export_progress();
    let alert = nori_ui::AlertDialog::with_response_icons(
        &ui.theme,
        body,
        &dialog.title,
        if exporting { "" } else { &dialog.message },
        if exporting {
            export::preferred_width()
        } else {
            0.
        },
        responses,
    );
    let width = alert.size.x - alert.style.inset * 2.;
    let progress = exporting.then(|| export::Layout::new(ui, width, alert.style));
    let form_layout = dialog
        .form
        .as_deref()
        .map(|f| super::form::Layout::new(f, ui, width));
    let activity = if dialog.busy {
        ui.theme.spinner_style().default_diameter()
    } else {
        0.
    };
    let alert = if let Some(layout) = &progress {
        alert.extra(layout.height(dialog.export_rows.len()))
    } else if form_layout.is_none() && dialog.input.is_some() {
        alert.with_input()
    } else {
        alert.extra(activity + form_layout.as_ref().map_or(0., |layout| layout.height))
    };
    let style = alert.style;
    let dismiss = dismiss.to_owned();
    modal_timing(dialog, alert.modal()).show(ui, body, pointer, |ui, viewport| {
        dialog.modal_bounds = Some(ui.surface_bounds(viewport));
        dialog.focus_order.clear();
        nori_ui::ScrollView::new(viewport).show(
            ui,
            &mut dialog.scroll,
            alert.size.y,
            |ui, _, scroll_offset| {
                let panel = Rect::from_min_size(viewport.min - vec2(0., scroll_offset), alert.size);
                let (message, extra) = alert.draw(ui, panel, |ui, rect| {
                    ui.draw(Icon::new(dialog.status_icon).size(rect.height()), rect)
                });
                if dialog.busy {
                    ui.draw(
                        nori_ui::Spinner::default(),
                        Rect::from_center_size(extra.center(), vec2(activity, activity)),
                    );
                }
                if let Some(layout) = &progress {
                    layout.draw(
                        ui,
                        extra,
                        &dialog.export_rows,
                        &mut dialog.export_bars,
                        nodes.as_deref_mut(),
                    );
                }
                if message.height() > 0.
                    && let Some(nodes) = nodes
                {
                    nodes.push((
                        "dialog.message",
                        "document",
                        ui.surface_bounds(ui.hit_bounds(message)),
                    ));
                }
                let mut focus = |action, bounds: Rect| {
                    crate::app::push_focus(
                        &mut dialog.focus_order,
                        action,
                        Some(bounds.top() - panel.top()..bounds.bottom() - panel.top()),
                    );
                };
                if let (Some(form), Some(layout)) =
                    (dialog.form.as_deref_mut(), form_layout.as_ref())
                {
                    layout.draw(form, ui, extra, &dialog.title, &mut focus);
                    let bounds = alert.response(panel, 1);
                    if form.can_submit() {
                        focus(Action::SubmitForm, bounds);
                    }
                    ui.draw(
                        Button::new(&form.spec.confirm_label, Action::SubmitForm)
                            .style(style.suggested)
                            .radius(style.response_radius)
                            .disabled(!form.can_submit()),
                        bounds,
                    );
                } else if let Some(input) = &mut dialog.input {
                    focus(Action::Entry, extra);
                    TextField::new(input).show_alert(ui, extra, Action::Entry, &dialog.title);
                }
                for (row, choice) in dialog.choices.iter().enumerate() {
                    let action = Action::Choice(row);
                    let bounds = alert.response(panel, row + 1);
                    if choice.enabled {
                        focus(action, bounds);
                    }
                    let control = Button::new(&choice.label, action)
                        .style(if choice.destructive() {
                            style.destructive
                        } else if choice.primary {
                            style.suggested
                        } else {
                            style.normal
                        })
                        .radius(style.response_radius)
                        .disabled(!choice.enabled);
                    if choice.selected {
                        ui.draw(
                            control
                                .selected(true)
                                .leading(Icon::new("object-select-symbolic")),
                            bounds,
                        );
                    } else {
                        ui.draw(control, bounds);
                    }
                }
                let close = alert.response(panel, 0);
                if !pending {
                    focus(Action::Dismiss, close);
                }
                ui.draw(
                    Button::new(&dismiss, Action::Dismiss)
                        .disabled(pending)
                        .style(style.normal)
                        .radius(style.response_radius),
                    close,
                );
            },
        );
    });
}

pub(super) fn draw_picker(dialog: &mut Dialog, ui: &mut Ui<'_>, panel: Rect) {
    use ika::fonts::typography::HeadingLevel;
    use nori_ui::{Label, button::Radius};
    let header_style = ui.theme.header_style();
    let header = Rect::from_min_size(panel.min, vec2(panel.width(), header_style.height));
    ui.window_handle(header);
    let session = dialog.picker.as_mut().unwrap();
    let field = dialog.input.as_mut().unwrap();
    let side = if panel.width() <= 430. { 12. } else { 24. };
    let left = panel.left() + side;
    let right = panel.right() - side;
    let traffic = matches!(
        header_style.caption,
        nori_ui::theme::CaptionStyle::TrafficLights
    );
    let leading_close = cfg!(target_os = "macos") || traffic;
    #[cfg(any(target_os = "linux", target_arch = "wasm32"))]
    {
        // Avoid overlapping the leading close traffic light when TrafficLights is active.
        let sample_x = if leading_close {
            panel.right() - 26.
        } else {
            panel.left() + 26.
        };
        let start = Rect::from_center_size(vec2(sample_x, header.center().y), Vec2::splat(34.));
        if session.sampling() {
            ui.draw(nori_ui::Spinner::default(), start);
        } else {
            ui.draw(
                Button::new(
                    &shrimply_i18n::text("Pick a color from the screen"),
                    Action::SampleScreen,
                )
                .radius(Radius::Full)
                .child(Icon::new("color-select-symbolic")),
                start,
            );
        }
    }
    let font = FontId::heading(HeadingLevel::H6);
    ui.draw(
        Label::new(&dialog.title).font(font),
        Rect::from_center_size(
            header.center(),
            vec2(
                font.width(&dialog.title).ceil().min(header.width() - 96.),
                34.,
            ),
        ),
    );
    #[cfg(not(target_os = "macos"))]
    if leading_close {
        nori_ui::leading_close_button(ui, header, &shrimply_i18n::text("Cancel"), Action::Dismiss);
    } else {
        ui.draw(
            Button::new(&shrimply_i18n::text("Cancel"), Action::Dismiss)
                .radius(Radius::Full)
                .style(ButtonStyle::SURFACE)
                .child(Icon::new("window-close-symbolic")),
            Rect::from_center_size(
                vec2(panel.right() - 24., header.center().y),
                Vec2::splat(24.),
            ),
        );
    }
    let _ = leading_close;
    let layout = session.picker.layout(right - left);
    let height = layout.height;
    // In the side-by-side layout, actions fit below the palette. In a
    // short window they need a separate, fixed footer outside the scroller.
    let inline =
        layout.palette_offset.x > 0. && header.bottom() + 6. + height + 18. <= panel.bottom();
    let viewport = Rect::from_min_max(
        vec2(left, header.bottom() + 6.),
        vec2(right, panel.bottom() - if inline { 18. } else { 56. }),
    );
    let action_left = if inline {
        left + layout.palette_offset.x
    } else {
        left
    };
    dialog.scroll.set_extent(height, viewport.height());
    let scroll_offset = super::scroll_offset(ui, &mut dialog.scroll);
    let area = Rect::from_min_size(
        viewport.min - vec2(0., scroll_offset),
        vec2(viewport.width(), height),
    );
    let view = nori_ui::ScrollView::new(viewport).scrolled(&dialog.scroll);
    view.clip(ui, |ui, _| {
        session.picker.show(ui, area, Action::Picker, |ui, rect| {
            let entry = TextField::new(field);
            #[cfg(not(target_os = "android"))]
            let entry = entry.autofocus();
            entry.show(
                ui,
                rect,
                Action::Entry,
                &shrimply_i18n::text("Hexadecimal color"),
                nori_ui::Role::TextInput,
            );
        });
    });
    nori_ui::ScrollView::new(Rect::from_min_max(
        vec2(panel.left(), viewport.top()),
        vec2(panel.right(), viewport.bottom()),
    ))
    .paint_overlay(ui, &mut dialog.scroll);
    let bottom = panel.bottom() - if inline { 35. } else { 28. };
    if session.reset {
        ui.draw(
            Button::new(&shrimply_i18n::text("Reset"), Action::ResetColor)
                .style(ButtonStyle::SURFACE),
            Rect::from_xywh(action_left, bottom - 17., 74., 34.),
        );
    }
    if !dialog.message.is_empty() {
        ui.draw(
            Label::new(&dialog.message).color(ui.colors().error),
            Rect::from_min_max(
                vec2(
                    action_left + if session.reset { 82. } else { 0. },
                    bottom - 17.,
                ),
                vec2(right - 42., bottom + 17.),
            ),
        );
    }
    ui.draw(
        Button::new(&shrimply_i18n::text("Confirm color"), Action::Choice(0))
            .style(ButtonStyle::PRIMARY)
            .radius(Radius::Full)
            .disabled(!session.valid || session.sampling())
            .child(Icon::new("object-select-symbolic")),
        Rect::from_center_size(vec2(right - 17., bottom), Vec2::splat(34.)),
    );
}
