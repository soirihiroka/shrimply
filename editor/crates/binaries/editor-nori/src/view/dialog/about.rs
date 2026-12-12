use super::*;
use crate::app::{About, FocusTarget};
use nori_ui::{ButtonColor, RowGroup, button::Radius};
use shrimply_components_core::about;

// AdwAboutDialog's main page uses a 128px application icon, a copyable
// version pill and three groups. Subpages share the same scroll viewport.
pub(super) fn draw(
    dialog: &mut Dialog,
    page: About,
    ui: &mut Ui<'_>,
    body: Rect,
    pointer: Pointer,
) {
    Modal::new(vec2(360., 580.))
        .background(ui.colors().background)
        .opening_elapsed(dialog.opened_at.elapsed())
        .exit_elapsed(dialog.closed_at.map(|t| t.elapsed()))
        .show(ui, body, pointer, |ui, panel| {
            dialog.modal_bounds = Some(ui.surface_bounds(panel));
            let header = Rect::from_min_size(panel.min, vec2(panel.width(), 46.));
            ui.window_handle(header);
            let fg = ui.theme.colors.window_fg;
            let main = page == About::Overview;
            dialog.focus_order.clear();
            if !main {
                ui.draw(
                    Button::new("Back", Action::Choice(0)).child(Icon::new("go-previous-symbolic")),
                    Rect::from_center_size(
                        vec2(header.left() + 23., header.center().y),
                        Vec2::splat(34.),
                    ),
                );
                ui.painter.text(
                    header.center(),
                    Align2::CENTER_CENTER,
                    &dialog.title,
                    FontId::body().semibold(),
                    fg,
                );
            }
            ui.draw(
                Button::new("Close", Action::Dismiss)
                    .style(ButtonStyle::SURFACE)
                    .radius(Radius::Full)
                    .child(Icon::new("window-close-symbolic").size(14.)),
                Rect::from_center_size(
                    vec2(header.right() - 23., header.center().y),
                    Vec2::splat(24.),
                ),
            );
            for action in [Action::Choice(0), Action::Dismiss] {
                dialog.focus_order.push(FocusTarget {
                    action,
                    range: None,
                    tab_stop: true,
                });
            }
            let viewport = Rect::from_min_max(vec2(panel.left(), header.bottom()), panel.max);
            let width = panel.width() - 24.;
            let left = panel.left() + 12.;
            let origin = viewport.top() - dialog.settings_scroll;
            let mut y = origin + if main { 12. } else { 18. };
            let group = RowGroup::new(&ui.theme);
            ui.with_clip(viewport, |ui| {
                if main {
                    let center = panel.center().x;
                    launcher::logo(
                        ui,
                        Rect::from_center_size(vec2(center, y + 64.), Vec2::splat(128.)),
                    );
                    y += 134.;
                    for (label, font, h) in [
                        (about::NAME, FontId::proportional(26.).semibold(), 32.),
                        (about::DEVELOPER, FontId::body(), 20.),
                    ] {
                        ui.painter.text(
                            vec2(center, y + h * 0.5),
                            Align2::CENTER_CENTER,
                            label,
                            font,
                            fg,
                        );
                        y += h + 6.;
                    }
                    let version = &dialog.choices[0].label;
                    let version_top = y + 3. - origin;
                    dialog.focus_order[0].range = Some(version_top..version_top + 30.);
                    ui.draw(
                        Button::new(version, Action::Choice(0))
                            .radius(Radius::Full)
                            .style(ButtonStyle::TEXT)
                            .color(ButtonColor::Primary),
                        Rect::from_center_size(
                            vec2(center, y + 18.),
                            vec2(
                                (FontId::body().semibold().width(version) + 36.).min(width),
                                30.,
                            ),
                        ),
                    );
                    y += 57.;
                } else if page != About::Credits {
                    let font = FontId::body();
                    for line in wrap(ui.scratch, &dialog.message, width, 14.) {
                        ui.painter
                            .text(vec2(left, y + 10.), Align2::LeftCenter, *line, font, fg);
                        y += 20.;
                    }
                    if !dialog.message.is_empty() {
                        y += 18.;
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
                        y += 18.;
                    }
                }
                let mut indices = ui.scratch.vec();
                for i in 1..dialog.choices.len() {
                    indices.push(i);
                }
                let section = |i: usize| match dialog.choices[i].about_target() {
                    About::Details => 0,
                    About::Link(_) => 1,
                    _ => 2,
                };
                for rows in indices.chunk_by(|&a, &b| section(a) == section(b)) {
                    let mut height = 0.;
                    for (&i, range) in group.layout(rows, |_| 52.) {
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
                        |_| 52.,
                        |ui, &i, row| {
                            let label = &dialog.choices[i].label;
                            Button::new(label, Action::Choice(i))
                                .style(ButtonStyle::TEXT)
                                .draw_with(ui, row, |p, _, color| {
                                    let icon = if !matches!(
                                        dialog.choices[i].about_target(),
                                        About::Link(_)
                                    ) {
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
                    y += height + 18.;
                }
            });
            let height = y - origin;
            dialog.settings_scroll_limit = (height - viewport.height()).max(0.);
            if dialog.settings_scroll > dialog.settings_scroll_limit {
                dialog.settings_scroll = dialog.settings_scroll_limit;
                ui.controls.animating = true;
            }
            dialog.settings_bar_transform = ui.surface_transform();
            dialog.settings_bar = settings::scroll_bar(
                ui,
                viewport,
                height,
                dialog.settings_scroll,
                &mut dialog.settings_slider,
            );
        });
}
