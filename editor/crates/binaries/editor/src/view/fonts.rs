use super::{Action, Button, Icon, Rect, Ui, vec2};
use crate::app::{Dialog, fonts::KeyFace};
use nori_ui::{Label, Pointer, Role, TextField, Theme as _, button::Radius};
use shrimply_inspector::font_cache::FontSource;
use shrimply_nori_components::font_grid;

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
            let [source, label, link] = row(
                area,
                if width >= 64. { 4. } else { 1. },
                [
                    Item::square(if cloud { 14. } else { 0. }),
                    Item::stretch(vec2(0., area.height())),
                    Item::square(if external { 16. } else { 0. }),
                ],
            );
            painter.text_ellipsized(label, name, FontId::body().family(name), color);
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
    super::dialog::modal(dialog, vec2(1180., 760.))
        .opaque()
        .show(ui, body, pointer, |ui, bounds| {
            let elapsed = dialog.opening_elapsed();
            let fonts = dialog.fonts.as_mut().expect("font browser");
            dialog.modal_bounds = Some(ui.surface_bounds(bounds));
            let sheet = nori_ui::Sheet::show(ui, bounds, bounds, false, Action::Dismiss);
            let search = Rect::from_center_size(
                sheet.header.center(),
                vec2(sheet.header.width().min(400.), 34.),
            );
            TextField::new(dialog.input.as_mut().expect("font search"))
                .placeholder(&shrimply_i18n::text(
                    "Search fonts or paste a Google Fonts specimen URL",
                ))
                .autofocus()
                .show_search(
                    ui,
                    search,
                    Action::Entry,
                    Action::ClearSearch,
                    &shrimply_i18n::text("Search fonts"),
                );
            let mut area = sheet.content;
            let status = fonts.browser.status();
            if !status.is_empty() || fonts.browser.busy() {
                let label =
                    Rect::from_min_size(area.min + vec2(36., 0.), vec2(area.width() - 48., 28.));
                if fonts.browser.busy() {
                    ui.draw(
                        nori_ui::Spinner::default(),
                        Rect::from_min_size(area.min + vec2(12., 6.), vec2(16., 16.)),
                    );
                }
                ui.draw(Label::new(status), label);
                area.min.y += 28.;
            }
            let families = fonts.browser.visible();
            let columns = font_grid::columns(area.width());
            fonts.columns = columns;
            let row_count = families.len().div_ceil(columns);
            let view = nori_ui::ScrollView::new(area).padding(vec2(0., font_grid::OUTER_PADDING));
            let total = (row_count as f32 * font_grid::CELL_HEIGHT - font_grid::CELL_GAP).max(0.0);
            dialog.scroll.set_extent(total, view.content.height());
            let scroll = super::scroll_offset(ui, &mut dialog.scroll);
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
            let specimens = visible
                .clone()
                .map(|i| fonts.loader.specimen(&key(i)))
                .collect::<Vec<_>>();
            let specimen = |i: usize| {
                i.checked_sub(visible.start)
                    .and_then(|offset| specimens.get(offset))
                    .and_then(Option::as_deref)
            };
            let loading = fonts.loader.is_loading();
            let spinner_tick = if loading {
                (elapsed.as_millis() / 16) as u64
            } else {
                0
            };
            let spinner_style = ui.theme.spinner_style();
            let selected_ref = &fonts.selected;
            let loader = &fonts.loader;
            let grid_width = area.width();
            fonts.rows.show_uniform(
                ui,
                view,
                &mut dialog.scroll,
                row_count,
                font_grid::CELL_HEIGHT,
                font_grid::CELL_GAP,
                0.0,
                |row| {
                    let first = row * columns;
                    let end = (first + columns).min(families.len());
                    let (mut sel_mask, mut loaded_mask, mut failed_mask) = (0u64, 0u64, 0u64);
                    let mut row_loading = false;
                    for (bit, i) in (first..end).enumerate() {
                        let font = &families[i];
                        let k = key(i);
                        let google = font.source == FontSource::Google;
                        if google == selected_ref.1
                            && font.name.eq_ignore_ascii_case(&selected_ref.0)
                        {
                            sel_mask |= 1u64 << bit;
                        }
                        if loader.failed(&k) {
                            failed_mask |= 1u64 << bit;
                        } else if specimen(i).is_some() {
                            loaded_mask |= 1u64 << bit;
                        } else {
                            row_loading = true;
                        }
                    }
                    (
                        row,
                        columns,
                        sel_mask,
                        loaded_mask,
                        failed_mask,
                        if row_loading { spinner_tick } else { 0 },
                    )
                },
                |ui, row, local_row| {
                    let first = row * columns;
                    let end = (first + columns).min(families.len());
                    for (i, font) in families.iter().enumerate().take(end).skip(first) {
                        let cell = font_grid::cell_bounds(grid_width, 0.0, i % columns);
                        let slot = Rect::from_min_size(
                            vec2(cell.left(), local_row.top()),
                            vec2(cell.width(), local_row.height()),
                        );
                        let google = font.source == FontSource::Google;
                        let k = key(i);
                        let glyphs = specimen(i);
                        let selected = google == selected_ref.1
                            && font.name.eq_ignore_ascii_case(&selected_ref.0);
                        Button::new(&font.name, Action::Font(i))
                            .role(Role::ListBoxOption)
                            .selected(selected)
                            .radius(Radius::Fixed(12.))
                            .draw_with(ui, slot, |painter, _, color| {
                                if loader.failed(&k) {
                                    painter.text_ellipsized(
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
                                        glyphs,
                                        google,
                                        color,
                                        (elapsed, spinner_style),
                                    );
                                }
                            });
                    }
                },
            );
            ui.controls.animating |= loading;
            view.paint_overlay(ui, &mut dialog.scroll);
        });
}
