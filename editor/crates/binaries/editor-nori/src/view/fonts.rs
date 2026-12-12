use super::{Action, Button, Icon, Rect, Ui, settings, vec2};
use crate::app::{Dialog, fonts::KeyFace};
use nori_ui::{Label, Modal, Pointer, Role, TextField, button::Radius};
use shrimply_components_nori::font_grid;
use shrimply_inspector_core::font_cache::FontSource;

pub(super) fn selector(
    ui: &mut Ui<'_>,
    bounds: Rect,
    action: Action,
    name: &str,
    google: bool,
    enabled: bool,
) {
    use super::FontId;
    use nori_ui::{
        ButtonStyle,
        layout::{Item, row},
    };
    Button::new(name, action)
        .style(ButtonStyle::SURFACE)
        .disabled(!enabled)
        .draw_with(ui, bounds, |painter, area, color| {
            let width = area.width();
            let cloud = google && width >= 40.;
            let external = width >= if google { 64. } else { 44. };
            let [label, source, link] = row(
                area,
                if width >= 64. { 4. } else { 1. },
                [
                    Item::stretch(area.size()),
                    Item::square(if cloud { 14. } else { 0. }),
                    Item::square(if external { 16. } else { 0. }),
                ],
            );
            painter.system_text_ellipsized(label, name, FontId::body().semibold(), color);
            if cloud {
                Icon::new("cloud-symbolic")
                    .size(14.)
                    .paint(painter, source, color);
            }
            if external {
                Icon::new("external-link-symbolic").paint(painter, link, color);
            }
        });
}

pub(super) fn draw(dialog: &mut Dialog, ui: &mut Ui<'_>, body: Rect, pointer: Pointer) {
    Modal::new(vec2(1180., 760.))
        .opening_elapsed(dialog.opened_at.elapsed())
        .exit_elapsed(dialog.closed_at.map(|closed| closed.elapsed()))
        .show(ui, body, pointer, |ui, bounds| {
            let fonts = dialog.fonts.as_mut().expect("font browser");
            dialog.modal_bounds = Some(ui.surface_bounds(bounds));
            let header = Rect::from_min_size(bounds.min, vec2(bounds.width(), 46.));
            ui.window_handle(header);
            let search = Rect::from_center_size(
                header.center(),
                vec2((header.width() - 92.).clamp(0., 400.), 34.),
            );
            let close = Rect::from_center_size(
                vec2(header.right() - 23., header.center().y),
                vec2(24., 24.),
            );
            TextField::new(dialog.input.as_mut().expect("font search"))
                .placeholder("Search fonts or paste a Google Fonts specimen URL")
                .autofocus()
                .show_search(
                    ui,
                    search,
                    Action::Entry,
                    Action::ClearSearch,
                    "Search fonts",
                );
            ui.draw(
                Button::new("Close Fonts", Action::Dismiss)
                    .style(nori_ui::ButtonStyle::SURFACE)
                    .radius(Radius::Full)
                    .child(Icon::new("window-close-symbolic")),
                close,
            );
            let mut area = bounds;
            area.min.y = header.bottom();
            let status = fonts.browser.status();
            if !status.is_empty() || fonts.browser.busy() {
                let label =
                    Rect::from_min_size(area.min + vec2(36., 0.), vec2(area.width() - 48., 28.));
                if fonts.browser.busy() {
                    ui.draw(
                        nori_ui::Spinner(dialog.opened_at.elapsed()),
                        Rect::from_min_size(area.min + vec2(12., 6.), vec2(16., 16.)),
                    );
                }
                ui.draw(Label::new(status), label);
                area.min.y += 28.;
            }
            let families = fonts.browser.visible();
            fonts.columns = font_grid::columns(area.width());
            let height = font_grid::content_height(area.width(), families.len());
            dialog.settings_scroll_limit = (height - area.height()).max(0.);
            let scroll = dialog
                .settings_scroll
                .clamp(0., dialog.settings_scroll_limit);
            dialog.settings_scroll = scroll;
            let dark = ui.theme.colors.dark;
            let key = |i: usize| {
                let font = &families[i];
                KeyFace(font.name.clone(), font.source, font.revision, dark)
            };
            let visible = fonts.loader.prepare_visible(
                area.width(),
                scroll,
                area.height(),
                families.len(),
                key,
            );
            ui.with_clip(area, |ui| {
                for i in visible {
                    let font = &families[i];
                    let cell = font_grid::cell_bounds(area.width(), scroll, i);
                    let slot = Rect::from_min_size(area.min + cell.min, cell.size());
                    let google = font.source == FontSource::Google;
                    let key = key(i);
                    let glyphs = fonts.loader.specimen(&key);
                    let selected = google == fonts.selected.1
                        && font.name.eq_ignore_ascii_case(&fonts.selected.0);
                    Button::new(&font.name, Action::Font(i))
                        .role(Role::ListBoxOption)
                        .selected(selected)
                        .radius(Radius::Fixed(12.))
                        .draw_with(ui, slot, |painter, _, color| {
                            if fonts.loader.failed(&key) {
                                painter.system_text_ellipsized(
                                    slot.outset(vec2(-12., 0.)),
                                    &font.name,
                                    super::FontId::body(),
                                    color,
                                );
                            } else {
                                font_grid::draw_content(
                                    painter,
                                    slot,
                                    &font.name,
                                    glyphs.as_deref(),
                                    google,
                                    color,
                                    dialog.opened_at.elapsed(),
                                );
                            }
                        });
                }
            });
            ui.controls.animating |= fonts.loader.is_loading();
            dialog.settings_bar_transform = ui.surface_transform();
            dialog.settings_bar =
                settings::scroll_bar(ui, area, height, scroll, &mut dialog.settings_slider);
        });
}
