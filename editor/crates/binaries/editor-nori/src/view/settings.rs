use super::{Action, FontId, ICON_SIZE, InputGeometry, Rect, Ui, vec2};
use crate::app::{Appearance, Choice, Dialog, settings::RowControl};
use ika::fonts::typography::HeadingLevel;
use ika::layout::flow::Justify;
use nori_ui::{
    Button, ButtonColor, ButtonStyle, ButtonVariant, IconButton, Label, Modal, Pointer, Theme,
    button::Radius,
    layout::{Item, Sidebar, column, row, stack},
};
use panko::{Color, Vec2};
use shrimply_components_nori::theme::Style;
use shrimply_editor_state::preferences::PreferencePage;

const SIDE_WIDTH: f32 = 210.0;
const COMPACT_WIDTH: f32 = 52.0;
const NAV_ROW: f32 = 36.0;
const NAV_GAP: f32 = 2.0;
const ROW: f32 = 52.0;
const PAGE_SIDE_PADDING: f32 = 17.0;
const PAGE_VERTICAL_PADDING: f32 = 24.0;
const GROUP_SPACING: f32 = 24.0;
const GROUP_TITLE_GAP: f32 = 6.0;
const ICON_TARGET: f32 = 30.0;

pub(super) fn draw(
    dialog: &mut Dialog,
    ui: &mut Ui<'_>,
    parent: Rect,
    pointer: Pointer,
    appearance: Appearance,
) {
    let panel = dialog.panel.as_ref().expect("settings modal");
    let choices = &dialog.choices;
    let title_for_page = dialog.title.as_str();
    let scroll = &mut dialog.settings_scroll;
    let scroll_limit = &mut dialog.settings_scroll_limit;
    let reveal = dialog.settings_section.take();
    let modal_header = &mut dialog.modal_header;
    let modal_bounds = &mut dialog.modal_bounds;
    let bar = &mut dialog.settings_bar;
    let bar_transform = &mut dialog.settings_bar_transform;
    let slider = &mut dialog.settings_slider;
    let input = &mut dialog.input;
    let input_geometry = &mut dialog.input_geometry;
    let results = &dialog.search_results;
    let search_query = &dialog.search_query;
    let search_scroll = &mut dialog.search_scroll;
    let search_region = &mut dialog.search_region;
    let macos = ui.theme.style == Style::MacOs;
    Modal::new(vec2(880.0, 620.0))
        .margin(18.0)
        .background(ui.theme.colors.window_bg)
        .opening_elapsed(dialog.opened_at.elapsed())
        .exit_elapsed(dialog.closed_at.map(|closed| closed.elapsed()))
        .show(ui, parent, pointer, |ui, bounds| {
            *modal_bounds = Some(ui.surface_bounds(bounds));
            let theme = ui.theme;
            let split = Sidebar {
                width: (bounds.width() * 0.25).clamp(SIDE_WIDTH, 244.0),
                compact_width: COMPACT_WIDTH,
                min_content: 302.0,
            }
            .resolve(bounds);
            let page_bg = if macos {
                ui.painter
                    .rect_filled(split.content, 0.0, theme.colors.view_bg);
                theme.colors.view_bg
            } else {
                theme.colors.window_bg
            };
            ui.painter
                .rect_filled(split.sidebar, 0.0, theme.colors.sidebar_bg);
            ui.painter.line_segment(
                [
                    split.sidebar.max,
                    vec2(split.sidebar.right(), split.sidebar.top()),
                ],
                super::Stroke::new(1.0, theme.colors.sidebar_border),
            );
            let header = |section: Rect| {
                column(
                    section,
                    0.0,
                    [
                        Item::fixed(vec2(section.width(), 46.0)),
                        Item::stretch(vec2(section.width(), 0.0)),
                    ],
                )
            };
            let [nav_title, navigation] = header(split.sidebar);
            let [page_title, content] = header(split.content);
            *modal_header =
                Some(ui.surface_bounds(Rect::from_min_max(nav_title.min, page_title.max)));
            let clearance =
                COMPACT_WIDTH.min(nav_title.width() * if split.compact { 1.0 } else { 0.5 });
            let [search, settings_title, _] = row(
                nav_title,
                0.0,
                [
                    Item::fixed(vec2(clearance, nav_title.height())),
                    Item::stretch(vec2(0.0, nav_title.height())),
                    Item::fixed(vec2(
                        if split.compact { 0.0 } else { clearance },
                        nav_title.height(),
                    )),
                ],
            );
            let search_in_sidebar = macos && !split.compact;
            let search_action = Action::Choice(PreferencePage::ALL.len());
            if !search_in_sidebar {
                ui.draw(
                    IconButton::new(
                        "system-search-symbolic",
                        Button::new("Search Settings", search_action),
                    ),
                    search,
                );
            }
            if !split.compact {
                centered(ui, settings_title, "Settings", theme.colors.sidebar_bg);
            }
            let [_, title, close] = row(
                page_title,
                0.0,
                [
                    Item::fixed(vec2(46.0, page_title.height())),
                    Item::stretch(vec2(0.0, page_title.height())),
                    Item::fixed(vec2(46.0, page_title.height())),
                ],
            );
            centered(ui, title, title_for_page, page_bg);
            let close = Rect::from_center_size(close.center(), Vec2::splat(24.0));
            ui.draw(
                IconButton::new(
                    "window-close-symbolic",
                    Button::new("Close Settings", Action::Dismiss)
                        .style(ButtonStyle::SURFACE)
                        .radius(Radius::Full),
                ),
                close,
            );

            let mut nav = navigation.outset(vec2(-5.0, -4.0));
            *input_geometry = None;
            *search_region = None;
            let mut show_categories = true;
            if input.is_some() || search_in_sidebar {
                let focused = input.is_some();
                let mut empty = None;
                let entry = input
                    .as_mut()
                    .unwrap_or_else(|| empty.insert(crate::app::TextField::new(String::new())));
                let area = if split.compact {
                    content.outset(vec2(-PAGE_SIDE_PADDING, -4.0))
                } else {
                    nav
                };
                let [field, rest] = column(
                    area,
                    NAV_GAP,
                    [
                        Item::fixed(vec2(area.width(), NAV_ROW)),
                        Item::stretch(vec2(area.width(), 0.0)),
                    ],
                );
                let mut component = nori_ui::TextField::new(entry)
                    .placeholder("Search Settings")
                    .focused(focused);
                if search_in_sidebar {
                    component = component
                        .start_icon("system-search-symbolic")
                        .background(theme.colors.view_bg.alpha_multiply(0.78));
                }
                let text = component.text_bounds(field);
                ui.draw(component, field);
                if focused {
                    *input_geometry = Some(InputGeometry {
                        bounds: field,
                        content: text,
                        transform: ui.surface_transform(),
                    });
                } else {
                    Button::new("Search Settings", search_action)
                        .radius(Radius::Full)
                        .draw_with(ui, field, |_, _, _| {});
                }
                if !search_query.is_empty() || (split.compact && focused) {
                    show_categories = false;
                    let count = (rest.height() / ROW).ceil() as usize;
                    let max = results.len().saturating_sub(count);
                    *search_scroll = (*search_scroll).min(max);
                    *search_region = Some((ui.surface_bounds(rest), max));
                    if !search_query.is_empty() && results.is_empty() {
                        ui.draw(Label::new("No results found"), rest);
                    }
                    ui.with_clip(rest, |ui| {
                        let shown = results.iter().enumerate().skip(*search_scroll).take(count);
                        let mut rows = ui.scratch.vec();
                        rows.resize(shown.len(), Item::fixed(vec2(rest.width(), ROW)));
                        for ((index, item), slot) in shown.zip(stack(rest, NAV_GAP, &rows)) {
                            Button::new(&item.label, Action::SettingsSearchResult(index))
                                .draw_with(ui, slot, |painter, bounds, color| {
                                    let [icon, label] = row(
                                        bounds,
                                        8.0,
                                        [Item::square(ICON_SIZE), Item::stretch(bounds.size())],
                                    );
                                    if !item.icon.is_empty() {
                                        nori_ui::desktop::icon(painter, &item.icon, icon, color);
                                    }
                                    Label::new(&item.label)
                                        .subtitle(&item.context)
                                        .paint(painter, label, color);
                                });
                        }
                    });
                    if split.compact {
                        *bar = None;
                        return;
                    }
                } else {
                    nav = rest;
                }
            }
            let mut nav_items = ui.scratch.vec();
            nav_items.resize(
                if show_categories {
                    PreferencePage::ALL.len()
                } else {
                    0
                },
                Item::fixed(vec2(nav.width(), NAV_ROW)),
            );
            for ((index, page), slot) in PreferencePage::ALL
                .into_iter()
                .enumerate()
                .zip(stack(nav, NAV_GAP, &nav_items))
            {
                let selected = page == panel.category;
                let mut button = Button::new(page.title(), Action::Choice(index))
                    .radius(Radius::Fixed(theme.radius.min(8.0)))
                    .selected(selected);
                if macos && selected {
                    button = button
                        .variant(ButtonVariant::Contained)
                        .color(ButtonColor::Primary);
                }
                button.draw_with(ui, slot, |painter, bounds, color| {
                    let icon_size = if macos { 22.0 } else { ICON_SIZE };
                    let (symbol, label) = if split.compact {
                        (
                            Rect::from_center_size(bounds.center(), Vec2::splat(icon_size)),
                            None,
                        )
                    } else {
                        let [symbol, label] = row(
                            bounds,
                            8.0,
                            [
                                Item::square(icon_size),
                                Item::stretch(vec2(0.0, bounds.height())),
                            ],
                        );
                        (symbol, Some(label))
                    };
                    if macos {
                        let tile = panko::parse_css_color(page.color())
                            .expect("valid settings category color");
                        painter.rect_filled(symbol, 5.0, Color::from(tile));
                        nori_ui::desktop::icon(
                            painter,
                            page.icon(),
                            symbol.outset(Vec2::splat(-3.0)),
                            Color::WHITE,
                        );
                    } else {
                        nori_ui::desktop::icon(painter, page.icon(), symbol, color);
                    }
                    if let Some(label) = label {
                        painter.system_text_ellipsized(label, page.title(), FontId::body(), color);
                    }
                });
            }

            let viewport = content.outset(vec2(-PAGE_SIDE_PADDING, 0.0));
            let heading = FontId::body().semibold();
            let heading_height = heading.line_height() + GROUP_TITLE_GAP;
            let mut groups = ui.scratch.vec();
            let mut height = 2.0 * PAGE_VERTICAL_PADDING;
            for (index, group) in panel.groups.iter().enumerate() {
                if index > 0 {
                    height += GROUP_SPACING;
                }
                if reveal == Some(index) {
                    *scroll = height - PAGE_VERTICAL_PADDING;
                }
                let group_height = heading_height + group.rows.len() as f32 * ROW;
                groups.push(Item::fixed(vec2(viewport.width(), group_height)));
                height += group_height;
            }
            *scroll_limit = (height - viewport.height()).max(0.0);
            *scroll = scroll.clamp(0.0, *scroll_limit);
            let list = Rect::from_min_size(
                viewport.min + vec2(0.0, PAGE_VERTICAL_PADDING - *scroll),
                vec2(viewport.width(), height - PAGE_VERTICAL_PADDING * 2.0),
            );
            ui.with_clip(viewport, |ui| {
                let palette = ui.theme.palette();
                for (group, bounds) in panel.groups.iter().zip(stack(list, GROUP_SPACING, &groups))
                {
                    let [title, card] = column(
                        bounds,
                        GROUP_TITLE_GAP,
                        [
                            Item::fixed(vec2(bounds.width(), heading.line_height())),
                            Item::stretch(vec2(bounds.width(), 0.0)),
                        ],
                    );
                    ui.draw(Label::new(&group.title).font(heading), title);
                    let card_fill = if macos {
                        theme.colors.window_bg
                    } else {
                        palette.list_surface
                    };
                    ui.painter.rect_filled(
                        card,
                        if macos {
                            palette.list_radius
                        } else {
                            palette.corner_radius
                        },
                        card_fill,
                    );
                    let mut rows = ui.scratch.vec();
                    rows.resize(group.rows.len(), Item::fixed(vec2(card.width(), ROW)));
                    for (index, (entry, slot)) in
                        group.rows.iter().zip(stack(card, 0.0, &rows)).enumerate()
                    {
                        if slot.top() >= viewport.bottom() || slot.bottom() <= viewport.top() {
                            continue;
                        }
                        if index > 0 {
                            ui.painter.line_segment(
                                [slot.min, vec2(slot.right(), slot.top())],
                                super::Stroke::new(1.0, palette.foreground.alpha_multiply(0.08)),
                            );
                        }
                        draw_row(ui, choices, entry, slot, appearance);
                    }
                }
            });
            *bar = (*scroll_limit > 0.0).then(|| nori::scrollbar::Scrollbar {
                axis: nori::scrollbar::Axis::Vertical,
                layout: theme.scrollbar_layout(),
                bounds: content,
                content_length: f64::from(height),
                viewport_length: f64::from(content.height()),
                value: f64::from(*scroll),
                color: theme.colors.view_fg,
                outline_color: theme.colors.scrollbar_outline,
                state: nori::slider::idle_state(),
            });
            *bar_transform = ui.surface_transform();
            let bar_frame = slider.frame(*bar, ui.pointer.position);
            ui.controls.animating |= bar_frame.animating;
            if let Some(bar) = bar_frame.scrollbar {
                ui.draw(
                    nori_ui::ScrollViewBar::new(bar).opacity(bar_frame.opacity),
                    content,
                );
            }
        });
}

fn centered(ui: &Ui<'_>, bounds: Rect, title: &str, background: Color) {
    let painter = if ui.theme.glass_style().is_some() {
        ui.painter.clone()
    } else {
        ui.painter.on_text_background(background)
    };
    painter.with_clip_rect(bounds).text(
        bounds.center(),
        super::Align2::CENTER_CENTER,
        title,
        FontId::heading(HeadingLevel::H6),
        ui.theme.colors.window_fg,
    );
}

fn draw_row(
    ui: &mut Ui<'_>,
    choices: &[Choice],
    entry: &crate::app::settings::SettingRow,
    slot: Rect,
    appearance: Appearance,
) {
    if let [RowControl::Button { choice, .. }] = entry.controls.as_slice()
        && choices[*choice].combo()
    {
        let option = &choices[*choice];
        let value = option.setting_value(appearance).0;
        let font = FontId::body();
        let action = Action::Choice(*choice);
        let button = Button::new(&entry.title, action).disabled(!option.enabled);
        let style = ui.theme.dropdown_style();
        let adwaita = ui.theme.style == Style::Adwaita;
        let mut anchor = None;
        button.draw_with(ui, slot, |painter, bounds, color| {
            let pad = if adwaita { 0.0 } else { 8.0 };
            let width = (font.width(&value).ceil() + ICON_SIZE + 8.0 + 2.0 * pad)
                .max(style.minimum_width)
                .min(bounds.width() * 0.58);
            let [label, trigger] = row(
                bounds,
                8.0,
                [
                    Item::stretch(bounds.size()),
                    Item::fixed(vec2(width, ICON_TARGET)),
                ],
            );
            if !adwaita {
                painter.rect_filled(trigger, style.row_radius, style.surface);
                painter.rect_stroke(
                    trigger,
                    style.row_radius,
                    super::Stroke::new(1.0, style.border),
                    super::StrokeKind::Inside,
                );
            }
            let [value_bounds, arrow] = row(
                trigger.outset(vec2(-pad, 0.0)),
                8.0,
                [Item::stretch(trigger.size()), Item::square(ICON_SIZE)],
            );
            anchor = Some((trigger, arrow));
            Label::new(&entry.title)
                .subtitle(&entry.subtitle)
                .font(font)
                .paint(painter, label, color);
            painter.system_text_ellipsized(value_bounds, value.as_ref(), font, color);
            nori_ui::desktop::icon(painter, "pan-down-symbolic", arrow, color);
        });
        if let Some((trigger, arrow)) = anchor {
            ui.set_dropdown_anchor(action, trigger, arrow);
        }
        return;
    }
    let content = slot.outset(vec2(-13.0, 0.0));
    let font = FontId::body();
    let mut items = ui.scratch.vec();
    items.push(Item::stretch(vec2(0.0, content.height())));
    let available = (content.width() * 0.58).max(ICON_TARGET);
    let columns = entry.controls.len().max(1) as f32;
    for control in &entry.controls {
        let width = match control {
            RowControl::Value(value) => font.width(value).ceil().max(24.0),
            RowControl::Toggle { .. } => nori_ui::Switch::<Action>::preferred_size(&ui.theme).x,
            RowControl::Button {
                choice,
                icon,
                swatch,
            } => {
                let (label, dynamic_swatch) = choices[*choice].setting_value(appearance);
                if swatch.or(dynamic_swatch).is_some() {
                    Button::new(&label, Action::Choice(*choice))
                        .font(font)
                        .start_icon(icon)
                        .preferred_width()
                } else if matches!(
                    icon.as_str(),
                    "list-add-symbolic" | "list-remove-symbolic" | "go-next-symbolic"
                ) && label == entry.title
                    || matches!(icon.as_str(), "list-add-symbolic" | "list-remove-symbolic")
                {
                    ICON_TARGET
                } else {
                    let button = Button::new(&label, Action::Choice(*choice)).font(font);
                    if icon.is_empty() {
                        button.preferred_width()
                    } else {
                        button.end_icon(icon).preferred_width()
                    }
                }
            }
        };
        items.push(Item::fixed(vec2(
            width.min(available / columns),
            ICON_TARGET,
        )));
    }
    let slots = nori_ui::layout::aligned_row(content, 6.0, Justify::Start, &items);
    ui.draw(
        Label::new(&entry.title)
            .subtitle(&entry.subtitle)
            .font(font),
        slots[0],
    );
    for (control, bounds) in entry.controls.iter().zip(slots[1..].iter().copied()) {
        let target = bounds;
        match control {
            RowControl::Value(value) => ui.draw(Label::new(value), bounds),
            RowControl::Toggle { choice, checked } => {
                let option = &choices[*choice];
                ui.draw(
                    nori_ui::Switch::new(&option.label, Action::Choice(*choice))
                        .checked(*checked)
                        .disabled(!option.enabled),
                    target,
                );
            }
            RowControl::Button {
                choice,
                icon,
                swatch,
            } => {
                let option = &choices[*choice];
                let action = Action::Choice(*choice);
                let (label, dynamic_swatch) = option.setting_value(appearance);
                let button = Button::new(&label, action)
                    .style(ButtonStyle::SURFACE)
                    .disabled(!option.enabled);
                if let Some(color) = swatch.or(dynamic_swatch) {
                    button.draw_with(ui, target, |painter, inner, text_color| {
                        let [swatch, text_bounds] = row(
                            inner,
                            6.0,
                            [Item::square(16.0), Item::stretch(vec2(0.0, inner.height()))],
                        );
                        painter.rect_filled(swatch, 8.0, Color::from(color));
                        painter.system_text_ellipsized(text_bounds, &label, font, text_color);
                    });
                } else if bounds.width() <= ICON_TARGET && !icon.is_empty() {
                    ui.draw(IconButton::new(icon, button.radius(Radius::Full)), target);
                } else if icon.is_empty() {
                    ui.draw(button, target);
                } else {
                    ui.draw(button.end_icon(icon), target);
                }
            }
        }
    }
}
