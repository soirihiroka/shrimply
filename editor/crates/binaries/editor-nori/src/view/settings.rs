use super::{Action, FontId, ICON_SIZE, Rect, Ui, vec2};
use crate::app::{
    Appearance, Choice, Dialog, FocusTarget,
    settings::{RowControl, SettingRow},
};
use ika::fonts::typography::HeadingLevel;
use ika::layout::flow::Justify;
use nori_ui::{
    Button, ButtonColor, ButtonStyle, ButtonVariant, Icon, Label, Modal, Pointer, Theme,
    button::Radius,
    canvas::sp,
    layout::{Item, column, row, row_content, stack},
};
use panko::Vec2;
use shrimply_components_core::layout::category_dialog as category;
use shrimply_components_nori::theme::Style;

const NAV_GAP: f32 = 2.0;
const ROW: f32 = 52.;

const PAGE_SIDE_PADDING: f32 = 12.0;
const PAGE_VERTICAL_PADDING: f32 = 24.0;
const GROUP_SPACING: f32 = 24.0;
const GROUP_TITLE_GAP: f32 = 6.0;
const ICON_TARGET: f32 = 30.0;

// GTK project creation uses a vertical box of labelled controls, 12px apart.
fn panel_group(theme: shrimply_components_nori::theme::Theme, form: bool) -> nori_ui::RowGroup {
    if form {
        nori_ui::RowGroup::spaced(12.)
    } else {
        nori_ui::RowGroup::new(&theme)
    }
}

fn field_height(control: f32, form: bool) -> f32 {
    if form { control } else { control.max(ROW) }
}

fn row_height(theme: shrimply_components_nori::theme::Theme, row: &SettingRow, form: bool) -> f32 {
    let base = field_height(nori_ui::layout::FormRow::control_height(&theme), form);
    match row {
        SettingRow::Entry { height, .. } => height.max(base),
        SettingRow::Dimensions { split, .. } => base + split.extra_height,
        SettingRow::Detail { layout, .. } => layout.height,
        SettingRow::Artwork(_) => shrimply_inspector_core::info::ARTWORK_PREVIEW_HEIGHT as f32,
        SettingRow::Footer(_) if form => 44.,
        SettingRow::Footer(_) => theme.sheet_style().control_height,
        SettingRow::Add(_) => 40.,
        SettingRow::Action { .. } if theme.style == Style::Adwaita => 54.,
        SettingRow::Spin { subtitle, .. } | SettingRow::Setting { subtitle, .. }
            if subtitle.is_empty() =>
        {
            theme.sheet_style().row_height
        }
        _ => base,
    }
}

fn measure_row(
    ui: &Ui<'_>,
    choices: &[Choice],
    entry: &SettingRow,
    appearance: Appearance,
    width: f32,
    form: bool,
) -> f32 {
    let theme = ui.theme;
    let minimum = row_height(theme, entry, form);
    let slot = Rect::from_xywh(0., 0., width, minimum);
    let natural = match entry {
        SettingRow::Combo { title, choice } => {
            form_combo(title, &choices[*choice].label, *choice, form)
                .preferred_height(&theme, width)
        }
        SettingRow::Item {
            title, subtitle, ..
        } => {
            let slots = item_slots(entry, slot, theme.sheet_style().control_height);
            Label::new(title)
                .subtitle(subtitle)
                .row_height(slots.label.width())
        }
        SettingRow::Action {
            choice, subtitle, ..
        } => Label::new(&choices[*choice].label)
            .subtitle(subtitle)
            .row_height(action_slots(slot)[0].width()),
        SettingRow::Spin {
            title, subtitle, ..
        } => nori_ui::SpinRow::<Action>::preferred_height(&theme, title, subtitle, width),
        SettingRow::Setting {
            title,
            subtitle,
            controls,
        } => match preference(ui, choices, controls, appearance, title, subtitle) {
            Some(Preference::Combo(row)) => row.preferred_height(&theme, width),
            Some(Preference::Color(row)) => row.preferred_height(width),
            Some(Preference::Font(row)) => row.preferred_height(width),
            None => {
                let slots = control_slots(ui, choices, controls, slot);
                Label::new(title)
                    .subtitle(subtitle)
                    .row_height(slots[0].width())
            }
        },
        _ => minimum,
    };
    minimum.max(natural)
}

fn form_combo<'a>(
    title: &'a str,
    value: &'a str,
    choice: usize,
    form: bool,
) -> nori_ui::ComboRow<'a, Action> {
    let row = nori_ui::ComboRow::new(title, value, Action::Choice(choice));
    if form { row.expanded() } else { row }
}

fn action_slots(slot: Rect) -> [Rect; 2] {
    row(
        row_content(slot),
        8.,
        [Item::stretch(slot.size()), Item::square(Icon::SIZE)],
    )
}

#[derive(Default)]
struct ItemSlots {
    label: Rect,
    check: Rect,
    prefix: Rect,
    suffix: Rect,
    menu: Rect,
}

fn item_slots(entry: &SettingRow, slot: Rect, control_height: f32) -> ItemSlots {
    let SettingRow::Item {
        prefix,
        suffix,
        selection,
        menu,
        ..
    } = entry
    else {
        unreachable!()
    };
    let mut slots = ItemSlots {
        label: row_content(slot),
        ..Default::default()
    };
    let stretch = Item::stretch(vec2(0., slot.height()));
    if menu.is_some() {
        [slots.label, slots.menu] = row(slots.label, 6., [stretch, Item::square(control_height)]);
    }
    if !suffix.is_empty() {
        [slots.label, slots.suffix] = row(slots.label, 8., [stretch, Item::square(Icon::SIZE)]);
    }
    if selection.is_some() {
        [slots.check, slots.label] = row(slots.label, 12., [Item::square(26.), stretch]);
    }
    if !prefix.is_empty() {
        [slots.prefix, slots.label] = row(slots.label, 8., [Item::square(Icon::SIZE), stretch]);
    }
    slots
}

fn group_heading(
    control_height: f32,
    group: &crate::app::settings::model::Group,
    full_height: bool,
) -> (f32, f32) {
    if group.title.is_empty() && group.header.is_none() {
        return (0., 0.);
    }
    let height = if full_height || group.header.is_some() {
        control_height
    } else {
        FontId::body().semibold().line_height()
    };
    (height, GROUP_TITLE_GAP)
}

pub(crate) fn draw(
    dialog: &mut Dialog,
    ui: &mut Ui<'_>,
    parent: Rect,
    pointer: Pointer,
    appearance: Appearance,
) {
    dialog.focus_order.clear();
    let standalone = dialog
        .panel
        .as_ref()
        .is_some_and(|panel| panel.pages.is_empty());
    let config = dialog.panel.as_ref().is_some_and(|p| p.server_config);
    let style = ui.theme.sheet_style();
    let export = dialog
        .panel
        .as_ref()
        .filter(|p| p.category == crate::app::settings::Page::Export);
    let form = dialog.creation.is_some();
    // When the theme reserves a persistent action bar, move the primary
    // footer row there. It must not remain in the scroll or tab order.
    let footer_action = form && matches!(style.dismiss, nori_ui::theme::DismissPlacement::Footer);
    let size = if let Some(panel) = export.or_else(|| dialog.panel.as_ref().filter(|_| form)) {
        // AdwPreferencesPage propagates natural height. The modal constrains
        // that request to the space available inside the window margins.
        let group = panel_group(ui.theme, form);
        let groups = &panel.groups[..panel.groups.len() - usize::from(footer_action)];
        let rows = groups
            .iter()
            .enumerate()
            .map(|(index, g)| {
                let (title, gap) =
                    group_heading(style.control_height, g, ui.theme.style == Style::Adwaita);
                let extent = if let Some(ranges) = panel
                    .layout
                    .as_ref()
                    .filter(|layout| layout.appearance == appearance)
                    .and_then(|layout| layout.groups.get(index))
                {
                    ranges.last().map_or(0., |range| range.end)
                } else {
                    group
                        .layout(&g.rows, |row| row_height(ui.theme, row, form))
                        .last()
                        .map_or(0., |(_, range)| range.end)
                };
                title + gap + extent
            })
            .sum::<f32>();
        let footer = if style.actions_in_header || (form && !footer_action) {
            0.
        } else {
            style.footer.height
        };
        let height = style.header_height
            + footer
            + 2. * PAGE_VERTICAL_PADDING
            + rows
            + GROUP_SPACING * groups.len().saturating_sub(1) as f32;
        let height = height.min(style.form_max_height.unwrap_or(parent.height()));
        vec2(if form { sp(520.).max(520.) } else { 640. }, height)
    } else if config {
        vec2(540., 550.)
    } else if dialog
        .panel
        .as_ref()
        .is_some_and(|p| p.category == crate::app::settings::Page::CaptionSpeech)
    {
        // AdwPreferencesDialog size from timeline-gtk/caption_tts.rs.
        vec2(720., 640.)
    } else if standalone {
        vec2(640., 620.)
    } else {
        vec2(category::WIDTH as f32, category::HEIGHT as f32)
    };
    let export = export.is_some();
    Modal::new(size)
        .margin(style.margin)
        .background(ui.colors().background)
        .opening_elapsed(dialog.opened_at.elapsed())
        .exit_elapsed(dialog.closed_at.map(|closed| closed.elapsed()))
        .show(ui, parent, pointer, |ui, bounds| {
            dialog.modal_bounds = Some(ui.surface_bounds(bounds));
            if standalone {
                use nori_ui::SheetResponse;
                let response = if export || footer_action {
                    let index = dialog.choices.len() - 1;
                    let submit = &dialog.choices[index];
                    SheetResponse::confirm(
                        Button::new(&submit.label, Action::Choice(index)).disabled(!submit.enabled),
                        Action::Dismiss,
                    )
                } else if config {
                    SheetResponse::Done(Action::Dismiss)
                } else {
                    SheetResponse::Close(Action::Dismiss)
                };
                let sheet = nori_ui::Sheet::with_response(ui, bounds, bounds, false, response);
                nori_ui::Sheet::title(ui, sheet.header, &dialog.title, ui.colors().background);
                draw_page(dialog, ui, sheet.content, appearance, footer_action);
            } else {
                let mut slide = std::mem::take(&mut dialog.slide);
                let mut page = dialog.navigation;
                if page == nori_ui::NavigationPage::Both
                    && (ui.controls.focused() == Some(Action::Entry)
                        || !dialog.search_query.is_empty())
                {
                    page = nori_ui::NavigationPage::Sidebar;
                }
                let sidebar_width = (bounds.width() * category::SIDEBAR_FRACTION).floor();
                // AdwNavigationSplitView sizes the sidebar in sp and takes
                // the fraction of the unscaled allocation between those bounds.
                let minimum = sp(category::SIDEBAR_MIN).ceil();
                nori_ui::SplitView::new(minimum, sp(category::COLLAPSE_WIDTH) - minimum)
                    .width(sidebar_width.min(sp(category::SIDEBAR_MAX).ceil()))
                    .navigate(ui, bounds, &mut page, &mut slide, |ui, sidebar, detail| {
                        navigation(dialog, ui, bounds, sidebar, detail, appearance);
                    });
                dialog.slide = slide;
                dialog.navigation = page;
                match page {
                    nori_ui::NavigationPage::Sidebar => {
                        dialog.scrollbar = Default::default();
                    }
                    nori_ui::NavigationPage::Detail => {
                        dialog.search_bar = Default::default();
                        // Unmount persistent search when the sidebar leaves the tree.
                        dialog.input = None;
                        dialog.search_expanded = false;
                    }
                    nori_ui::NavigationPage::Both => {}
                }
            }
        });
}

fn navigation(
    dialog: &mut Dialog,
    ui: &mut Ui<'_>,
    bounds: Rect,
    sidebar: Option<Rect>,
    detail: Option<Rect>,
    appearance: Appearance,
) {
    let theme = ui.theme;
    let panel = dialog.panel.as_ref().expect("settings modal");
    if let Some(area) = sidebar {
        let color = ui.colors().sidebar;
        let background = if theme.style == Style::LiquidGlass {
            color.alpha_multiply(if theme.colors.dark { 0.82 } else { 0.68 })
        } else if theme.glass_style().is_some() {
            color.alpha_multiply(0.16)
        } else {
            color
        };
        ui.painter.rect_filled(area, 0., background);
    }
    let response = panel.header_action.filter(|_| detail.is_some()).map_or(
        nori_ui::SheetResponse::Close(Action::Dismiss),
        |index| {
            let choice = &dialog.choices[index];
            nori_ui::SheetResponse::Secondary {
                dismiss: Action::Dismiss,
                action: Button::new(&choice.label, Action::Choice(index)).disabled(!choice.enabled),
            }
        },
    );
    let hide_title = sidebar.is_some() && theme.sheet_style().sidebar_search.is_some();
    let mut sheet =
        nori_ui::Sheet::with_response(ui, bounds, detail.unwrap_or(bounds), hide_title, response);
    if let Some(mut nav) = sidebar {
        if detail.is_none() {
            nav.max.y = sheet.content.bottom();
        }
        draw_sidebar(dialog, ui, nav, sheet.header, detail.is_none());
    }
    if detail.is_some() {
        if sidebar.is_none() {
            sheet.back_button(ui, Action::SettingsBack);
        }
        let background = if theme.style == Style::LiquidGlass {
            theme.colors.view_bg
        } else {
            theme.colors.window_bg
        };
        nori_ui::Sheet::title(ui, sheet.header, &dialog.title, background);
        draw_page(dialog, ui, sheet.content, appearance, false);
    }
}

fn draw_sidebar(
    dialog: &mut Dialog,
    ui: &mut Ui<'_>,
    mut navigation: Rect,
    sheet_header: Rect,
    compact: bool,
) {
    let panel = dialog.panel.as_ref().expect("settings modal");
    let properties = matches!(panel.category, crate::app::settings::Page::Properties(_));
    let search_label = panel.search_label();
    let placeholder = if matches!(panel.category, crate::app::settings::Page::Shortcuts(_)) {
        search_label
    } else if properties {
        "Search properties"
    } else {
        "Search settings"
    };
    let input = &mut dialog.input;
    let results = &dialog.search_results;
    let search_query = &dialog.search_query;
    let search_scroll = &mut dialog.search_scroll;
    let search_reveal = &mut dialog.search_reveal;
    let liquid_glass = ui.theme.style == Style::LiquidGlass;
    let theme = ui.theme;
    let sheet_style = theme.sheet_style();
    let grouped = sheet_style.grouped_sidebar;
    let sidebar_search = sheet_style.sidebar_search;
    let search_in_sidebar = sidebar_search.is_some();
    if !search_in_sidebar && !dialog.search_expanded && search_query.is_empty() {
        *input = None;
    }
    let gutter = (sheet_style.header_height - sheet_style.control_height) * 0.5;
    let mut header = navigation;
    header.max.y = sheet_header.bottom();
    if !search_in_sidebar || compact {
        navigation.min.y = header.bottom();
    }
    let clearance = header.height().min(header.width() * 0.5);
    let settings_title = if compact {
        sheet_header
    } else {
        header.outset(vec2(-clearance, 0.))
    };
    let search = Rect::from_min_size(header.min, Vec2::splat(clearance));
    let search_action = Action::Choice(panel.pages.len());
    if !search_in_sidebar {
        ui.draw(
            Button::new(search_label, search_action)
                .selected(input.is_some())
                .radius(sheet_style.search_radius)
                .child(Icon::new("system-search-symbolic")),
            Rect::from_center_size(search.center(), Vec2::splat(sheet_style.control_height)),
        );
    }
    if compact || !search_in_sidebar {
        nori_ui::Sheet::title(ui, settings_title, panel.title(), theme.colors.sidebar_bg);
    }
    let area = if search_in_sidebar {
        navigation.outset(Vec2::splat(-PAGE_SIDE_PADDING))
    } else {
        navigation.outset(vec2(-gutter, 0.0))
    };
    let show_field = |ui: &mut Ui<'_>, entry: &mut crate::app::TextField, field: Rect| {
        let component = nori_ui::TextField::new(entry);
        let component = component.placeholder(if search_in_sidebar && !grouped {
            "Search"
        } else {
            placeholder
        });
        let component = if dialog.search_expanded {
            component.autofocus()
        } else {
            component
        };
        component.show_search(ui, field, Action::Entry, Action::ClearSearch, search_label);
    };
    let rest = if let Some(height) = sidebar_search {
        let mut passive;
        let entry = if ui.is_interactive() {
            input.get_or_insert_with(|| crate::app::TextField::new(String::new()))
        } else {
            passive = crate::app::TextField::new(search_query.clone());
            &mut passive
        };
        let [field, rest] = column(
            area,
            PAGE_SIDE_PADDING,
            [
                Item::fixed(vec2(area.width(), height)),
                Item::stretch(vec2(area.width(), 0.)),
            ],
        );
        show_field(ui, entry, field);
        rest
    } else {
        search_reveal.show(
            ui,
            area,
            sheet_style.control_height,
            input.is_some(),
            |ui, field| {
                if let Some(entry) = input {
                    show_field(ui, entry, field);
                } else {
                    let mut empty = crate::app::TextField::new(String::new());
                    ui.draw(
                        nori_ui::TextField::new(&mut empty)
                            .search()
                            .placeholder(placeholder),
                        field,
                    );
                }
            },
        )
    };
    let mut rest = rest;
    if !search_in_sidebar {
        rest.min.y += gutter * (1. + (rest.min.y - area.min.y) / sheet_style.control_height);
        rest.max.y = (rest.bottom() - gutter).max(rest.top());
    }
    let nav = rest;
    let searching = !search_query.is_empty();
    let count = if searching {
        results.len()
    } else {
        panel.pages.len()
    };
    let height = if searching {
        ROW.max(FontId::body().line_height() + FontId::supporting().line_height() + 12.)
    } else if grouped {
        sheet_style.row_height
    } else {
        // CategoryDialog adds 8px on each side of the label. Adwaita's
        // .navigation-sidebar > row also specifies a 36px minimum.
        (FontId::body().line_height().max(ICON_SIZE) + 16.).max(36.)
    };
    let grouped = grouped && !searching;
    let gap = if grouped {
        theme.row_group_style().gap
    } else {
        NAV_GAP
    };
    let stride = height + gap;
    let extent = (count as f32 * stride - gap).max(0.);
    let maximum = (extent - nav.height()).max(0.);
    search_scroll.offset = search_scroll.offset.min(maximum);
    if ui.is_interactive() {
        header_focus(&mut dialog.focus_order, ui);
        dialog.focus_order.extend((0..count).map(|index| {
            let top = index as f32 * stride;
            FocusTarget {
                action: if searching {
                    Action::SettingsSearchResult(index)
                } else {
                    Action::Choice(index)
                },
                range: Some(top..top + height),
                tab_stop: true,
            }
        }));
    }
    let list = Rect::from_xywh(
        nav.left(),
        nav.top() - search_scroll.offset,
        nav.width(),
        extent,
    );
    ui.with_clip(nav, |ui| {
        if searching {
            if results.is_empty() {
                ui.draw(Label::new("No results found"), rest);
            }
            for (index, slot) in search_scroll.cells(nav, count, stride, gap, 0.) {
                let item = &results[index];
                Button::new(&item.label, Action::SettingsSearchResult(index)).draw_with(
                    ui,
                    slot,
                    |painter, bounds, color| {
                        let [icon, label] = row(
                            bounds,
                            8.0,
                            [Item::square(ICON_SIZE), Item::stretch(bounds.size())],
                        );
                        if !item.icon.is_empty() {
                            nori_ui::icon(painter, &item.icon, icon, color);
                        }
                        Label::new(&item.label)
                            .subtitle(&item.context)
                            .paint(painter, label, color);
                    },
                );
            }
            return;
        }
        let draw = |ui: &mut Ui<'_>, index: usize, slot: Rect| {
            let page = &panel.pages[index];
            let mut button =
                Button::new(&page.label, Action::Choice(index)).radius(Radius::Fixed(if grouped {
                    0.
                } else if liquid_glass {
                    9.
                } else {
                    theme.radius.min(8.0)
                }));
            if !compact {
                button = button.selected(page.page == panel.category);
            }
            if !compact && liquid_glass && page.page == panel.category {
                button = button
                    .variant(ButtonVariant::Contained)
                    .color(ButtonColor::Primary);
            }
            button.draw_with(ui, slot, |painter, bounds, color| {
                let icon_size = if grouped {
                    30.
                } else if liquid_glass {
                    20.
                } else {
                    ICON_SIZE
                };
                let bounds = if liquid_glass {
                    slot.outset(vec2(-7., 0.))
                } else {
                    bounds
                };
                let [symbol, label] = row(
                    bounds,
                    if liquid_glass { 6. } else { PAGE_SIDE_PADDING },
                    [
                        Item::square(icon_size),
                        Item::stretch(vec2(0.0, bounds.height())),
                    ],
                );
                let icon = Icon::new(&page.icon);
                let icon = match (grouped, liquid_glass, panko::parse_css_color(&page.color)) {
                    (true, _, Some(base)) => {
                        let accent = panko::Color::<f32>::from(base);
                        let (surface, ink) = if theme.colors.dark {
                            (panko::Color::BLACK, panko::Color::WHITE)
                        } else {
                            (panko::Color::WHITE, panko::Color::BLACK)
                        };
                        icon.circle(
                            surface.lerp(accent, if theme.colors.dark { 0.46 } else { 0.21 }),
                        )
                        .color(accent.lerp(ink, if theme.colors.dark { 0.68 } else { 0.42 }))
                    }
                    (_, true, Some(base)) => icon.tile(base),
                    _ => icon,
                };
                icon.paint(painter, symbol, color);
                painter.system_text_ellipsized(label, &page.label, FontId::body(), color);
            });
        };
        if grouped {
            let mut indices = ui.scratch.vec();
            indices.extend(0..count);
            nori_ui::RowGroup::new(&theme).show(
                ui,
                list,
                &indices,
                |_| height,
                |ui, &index, slot| draw(ui, index, slot),
            );
        } else {
            for (i, slot) in search_scroll.cells(nav, count, stride, gap, 0.) {
                draw(ui, i, slot);
            }
        }
    });
    let viewport = Rect::from_xywh(
        navigation.left(),
        nav.top(),
        navigation.width(),
        nav.height(),
    );
    dialog.search_bar.show(ui, viewport, extent, search_scroll);
}

fn header_focus(focus_order: &mut Vec<FocusTarget>, ui: &Ui<'_>) {
    focus_order.extend(
        ui.controls
            .targets()
            .iter()
            .filter(|t| !t.disabled)
            .map(|t| FocusTarget {
                action: t.action,
                range: None,
                tab_stop: true,
            }),
    );
}

fn draw_page(
    dialog: &mut Dialog,
    ui: &mut Ui<'_>,
    content: Rect,
    appearance: Appearance,
    footer_action: bool,
) {
    let theme = ui.theme;
    let control_height = nori_ui::layout::FormRow::control_height(&theme);
    let folder_space = control_height + 8.;
    let panel = dialog.panel.as_mut().expect("settings modal");
    let properties = matches!(panel.category, crate::app::settings::Page::Properties(_));
    let history = panel.category == crate::app::settings::Page::Properties("history");
    let page_padding = if history {
        4.
    } else if properties {
        16.
    } else {
        PAGE_VERTICAL_PADDING
    };
    let group_gap = if history {
        12.
    } else if properties {
        8.
    } else {
        GROUP_SPACING
    };
    let choices = &dialog.choices;
    let elapsed = dialog.opened_at.elapsed();
    let number_edit = &mut dialog.number_edit;
    let scroll = &mut dialog.scroll.offset;
    let focus_order = &mut dialog.focus_order;
    let scroll_limit = &mut dialog.settings_scroll_limit;
    let reveal = dialog.settings_section.take();
    let liquid_glass = ui.theme.style == Style::LiquidGlass;
    let form = dialog.creation.is_some();
    let base = field_height(control_height, form);
    let area_for = |slot| if form { slot } else { row_content(slot) };
    let adwaita = theme.style == Style::Adwaita;
    let view = nori_ui::ScrollView::new(content).padding(vec2(
        if properties {
            16.
        } else if adwaita {
            let width = nori::adaptive::clamp_size(content.width(), sp(400.), sp(600.));
            (content.width() - width) * 0.5 + 12.
        } else if liquid_glass {
            16.
        } else {
            PAGE_SIDE_PADDING
        },
        0.0,
    ));
    let viewport = view.content;
    let heading = FontId::body().semibold();
    let row_group = panel_group(theme, form);
    let text = nori_ui::canvas::TextEnvironment::current();
    let count = panel.groups.len() - usize::from(footer_action);
    let remeasure = panel.layout.as_ref().is_none_or(|layout| {
        layout.width != viewport.width()
            || layout.text != text
            || layout.appearance != appearance
            || layout.groups.len() != count
    });
    let body = &mut panel.groups[..count];
    let fields = &mut panel.fields;
    if remeasure {
        // Natural sheet height depends on wrapping at the allocated content width.
        if form || panel.category == crate::app::settings::Page::Export {
            ui.controls.redraw_at(web_time::Instant::now());
        }
        let row_width = area_for(viewport).width();
        for entry in body.iter_mut().flat_map(|g| &mut g.rows) {
            if let SettingRow::Dimensions {
                title,
                edits,
                property,
                split,
                ..
            } = entry
            {
                *split = super::controls::number_row(
                    Rect::from_xywh(0., 0., row_width, control_height),
                    title,
                    edits.len(),
                    property.control.width_characters,
                    1,
                );
            }
            if let SettingRow::Entry {
                field,
                title,
                pills,
                height,
                ..
            } = entry
            {
                *height = if fields[*field].is_multiline() {
                    base + 2. * FontId::body().line_height()
                } else {
                    base
                };
                *height += nori_ui::layout::FormRow::entry(row_width, title).extra_height;
                let mut x = 0.;
                let mut y = *height;
                for (i, bounds) in pills {
                    let tag = choices[*i].tag();
                    let width = (FontId::body().width(tag) + 46.).ceil().min(row_width);
                    if x > 0. && x + width > row_width {
                        x = 0.;
                        y += 36.;
                    }
                    *bounds = Rect::from_xywh(x, y, width, 30.);
                    *height = y + 38.;
                    x += width + 6.;
                }
            }
            if let SettingRow::Detail {
                label,
                folder,
                field,
                layout,
            } = entry
            {
                let width = row_width - if folder.is_some() { folder_space } else { 0. };
                *layout = nori_ui::PropertyLayout::measure(
                    label,
                    fields[*field].text(),
                    width,
                    if folder.is_some() {
                        0
                    } else {
                        shrimply_components_core::presentation::INLINE_VALUE_MAX_CHARS
                    },
                );
            }
        }
        let width = viewport.width();
        let groups = body
            .iter()
            .map(|group| {
                row_group
                    .layout(&group.rows, |entry| {
                        measure_row(ui, choices, entry, appearance, width, form)
                    })
                    .map(|(_, range)| range)
                    .collect()
            })
            .collect();
        panel.layout = Some(crate::app::settings::model::PageLayout {
            width,
            text,
            appearance,
            groups,
        });
    }
    let ranges = &panel
        .layout
        .as_ref()
        .expect("measured settings page")
        .groups;
    let retained = focus_order.len();
    if focus_order.is_empty() && ui.is_interactive() {
        header_focus(focus_order, ui);
    }
    let mut groups = ui.scratch.vec();
    let bottom_padding = if history { 16. } else { page_padding };
    let mut height = bottom_padding + page_padding;
    for (index, group) in body.iter().enumerate() {
        if index > 0 {
            height += group_gap;
        }
        if reveal.is_some_and(|(section, _)| section == index) {
            *scroll = height - page_padding;
        }
        let (title, gap) = group_heading(control_height, group, properties || adwaita);
        let heading_height = title + gap;
        let top = height - page_padding;
        if let Some((i, _)) = group.header
            && choices[i].enabled
        {
            focus_order.push(FocusTarget {
                action: Action::Choice(i),
                range: Some(top..top + heading_height),
                tab_stop: true,
            });
        }
        // A radio group contributes a single Tab stop, even when the
        // selected row is scrolled out of the viewport.
        let mut radios = group.radios().filter(|&i| choices[i].enabled);
        let tab_stop = radios
            .clone()
            .find(|&i| choices[i].selected)
            .or_else(|| radios.next());
        let mut group_height = heading_height;
        for (row_index, (entry, range)) in group.rows.iter().zip(&ranges[index]).enumerate() {
            let start = height - page_padding + heading_height;
            if reveal == Some((index, Some(row_index))) {
                *scroll = start + range.start;
            }
            let mut add = |choice: usize| {
                if choices[choice].enabled {
                    let radio = matches!(entry, SettingRow::Item { selection: Some((i, true)), .. } if *i == choice);
                    focus_order.push(FocusTarget {
                        action: Action::Choice(choice),
                        range: Some(start + range.start..start + range.end),
                        tab_stop: !radio || Some(choice) == tab_stop,
                    });
                }
            };
            match entry {
                SettingRow::Dimensions { lock, edits, .. } => {
                    add(*lock);
                    for i in edits {
                        add(*i);
                    }
                }
                SettingRow::Fields { cells, remove } => {
                    for action in cells
                        .iter()
                        .map(|(field, _)| Action::Field(*field))
                        .chain([Action::Choice(*remove)])
                    {
                        focus_order.push(FocusTarget {
                            action,
                            range: Some(start + range.start..start + range.end),
                            tab_stop: true,
                        });
                    }
                }
                SettingRow::Entry { field, pills, .. } => {
                    focus_order.push(FocusTarget {
                        action: Action::Field(*field),
                        range: Some(
                            start + range.start
                                ..start
                                    + pills
                                        .first()
                                        .map_or(range.end, |(_, rect)| range.start + rect.top()),
                        ),
                        tab_stop: true,
                    });
                    for (i, rect) in pills {
                        focus_order.push(FocusTarget {
                            action: Action::Choice(*i),
                            range: Some(
                                start + range.start + rect.top()
                                    ..start + range.start + rect.bottom(),
                            ),
                            tab_stop: true,
                        });
                    }
                }
                SettingRow::Detail { field, folder, .. } => {
                    if let Some(i) = folder {
                        add(*i);
                    }
                    focus_order.push(FocusTarget {
                        action: Action::Field(*field),
                        range: Some(start + range.start..start + range.end),
                        tab_stop: true,
                    });
                }
                SettingRow::Combo { choice, .. }
                | SettingRow::Action { choice, .. }
                | SettingRow::Footer(choice) => add(*choice),
                SettingRow::Artwork(_) => {}
                SettingRow::Add(index) => add(*index),
                SettingRow::Item {
                    selection, menu, ..
                } => {
                    if let Some((choice, _)) = selection {
                        add(*choice);
                    }
                    if let Some(choice) = menu {
                        add(*choice);
                    }
                }
                SettingRow::Loading(_) => {}
                SettingRow::Spin { edit, steps, .. } => {
                    add(*edit);
                    for step in steps {
                        add(*step);
                    }
                }
                SettingRow::Setting { controls, .. } => {
                    for control in controls {
                        if let RowControl::Font { choice, .. }
                        | RowControl::Toggle { choice, .. }
                        | RowControl::Button { choice, .. } = control
                        {
                            add(*choice);
                        }
                    }
                }
            }
            group_height = heading_height + range.end;
        }
        groups.push(Item::fixed(vec2(viewport.width(), group_height)));
        height += group_height;
    }
    *scroll_limit = (height - viewport.height()).max(0.0);
    *scroll = scroll.clamp(0.0, *scroll_limit);
    let list = Rect::from_min_size(
        viewport.min + vec2(0.0, page_padding - *scroll),
        vec2(viewport.width(), height - page_padding - bottom_padding),
    );
    view.show(ui, |ui, _| {
        // Keep only visible tiles. During entrance/exit the surface is
        // transformed each frame, so record directly into the modal.
        let stable = ui.surface_transform() == panko::Affine2::IDENTITY;
        for ((group, ranges), bounds) in body.iter_mut().zip(ranges).zip(stack(list, group_gap, &groups)) {
            let ink = bounds.outset(Vec2::splat(group_gap / 2.));
            if ink.bottom() <= content.top() || ink.top() >= content.bottom() {
                group.layer = None;
                continue;
            }
            let (heading_height, heading_gap) = group_heading(control_height, group, properties || adwaita);
            let draft = number_edit.as_ref().and_then(|(index, entry)| {
                group
                    .rows
                    .iter()
                    .any(|row| matches!(row, SettingRow::Spin {edit, ..} if index == edit)||matches!(row,SettingRow::Dimensions{edits,..} if edits.contains(index)))
                    .then(|| entry.revision())
            });
            let draft = draft.or_else(|| {
                group
                    .rows
                    .iter()
                    .filter_map(|row| match row {
                        SettingRow::Entry{field,..}|SettingRow::Detail { field, .. } => Some(fields[*field].revision()),
                        _ => None,
                    })
                    .max()
            });
            let mut paint = |ui: &mut Ui<'_>| {
                let [title, card] = column(
                    bounds,
                    heading_gap,
                    [
                        Item::fixed(vec2(bounds.width(), heading_height)),
                        Item::stretch(vec2(bounds.width(), 0.0)),
                    ],
                );
                let title = if let Some((i, icon)) = &group.header {
                    let choice = &choices[*i];
                    let button = Button::new(&choice.label, Action::Choice(*i))
                        .disabled(!choice.enabled)
                        .style(ButtonStyle::TEXT);
                    let width = if icon.is_empty() {
                        button.preferred_width()
                    } else {
                        control_height
                    };
                    let [text, action] = row(
                        title,
                        6.,
                        [Item::stretch(vec2(0.,title.height())), Item::fixed(vec2(width, control_height))],
                    );
                    if icon.is_empty() {
                        ui.draw(button, action);
                    } else {
                        ui.draw(button.child(Icon::new(icon)), action);
                    }
                    text
                } else {
                    title
                };
                if heading_height > 0. {
                    ui.draw(Label::new(&group.title).font(heading), title);
                }
                match group.rows.as_slice() {
                    [SettingRow::Footer(index)] => {
                        let choice = &choices[*index];
                        let button = Button::new(&choice.label,Action::Choice(*index)).disabled(!choice.enabled);
                        if choice.primary {
                            ui.draw(button.style(ButtonStyle::PRIMARY), card);
                        } else {
                            let width = button.preferred_width().min(card.width());
                            ui.draw(button,Rect::from_center_size(card.center(),vec2(width,card.height())));
                        }
                        return;
                    }
                    [SettingRow::Artwork(bitmap)] => {
                        ui.draw(nori_ui::Image(bitmap), card);
                        return;
                    }
                    _ => {}
                }
                row_group.show_layout(ui, card, group.rows.iter().zip(ranges.iter().cloned()), |ui, entry, slot| {
                    if let SettingRow::Fields { cells, remove } = entry {
                        let mut items = ui.scratch.vec();
                        for _ in cells { items.push(Item::stretch(vec2(0.,control_height))); }
                        items.push(Item::square(ICON_TARGET));
                        let slots = nori_ui::layout::aligned_row(row_content(slot), 6., Justify::Start, &items);
                        for ((field, label), bounds) in cells.iter().zip(&slots) {
                            nori_ui::TextField::new(&mut fields[*field])
                                .placeholder(label)
                                .show(ui, *bounds, Action::Field(*field), label, nori_ui::Role::TextInput);
                        }
                        let label = &choices[*remove].label;
                        ui.draw(Button::new(label, Action::Choice(*remove))
                            .tooltip(label)
                            .radius(Radius::Full)
                            .child(Icon::new("list-remove-symbolic")), slots[cells.len()]);
                        return;
                    }
                    if let SettingRow::Combo { title, choice } = entry {
                        ui.draw(form_combo(title, &choices[*choice].label, *choice, form), slot);
                        return;
                    }
                    if matches!(entry,SettingRow::Dimensions{..}| SettingRow::Entry{..}){
                        draw_form_field(ui,choices,entry,area_for(slot),form,fields,number_edit.as_mut());
                        return;
                    }
                    if let SettingRow::Detail {
                        label,
                        field,
                        folder,
                        layout,
                    } = entry
                    {
                        let mut area = row_content(slot);
                        if let Some(i) = folder {
                            let action = Action::Choice(*i);
                            let button = Rect::from_center_size(
                                vec2(area.right() - control_height * 0.5, area.center().y),
                                Vec2::splat(control_height),
                            );
                            area.max.x -= folder_space;
                            ui.with_activation_area(action, slot, |ui| {
                                ui.draw(
                                    Button::new(&choices[*i].label, action)
                                        .disabled(!choices[*i].enabled)
                                        .child(Icon::new("folder-open-symbolic")),
                                    button,
                                )
                            });
                        }
                        ui.draw(
                            nori_ui::PropertyRow {
                                label,
                                value: &mut fields[*field],
                                select: Action::Field(*field),
                                layout: *layout,
                            },
                            area,
                        );
                        return;
                    }
                    draw_row(
                        ui,
                        choices,
                        entry,
                        slot,
                        appearance,
                        number_edit.as_mut(),
                        elapsed,
                    )
                });
            };
            if stable && let Some(mount) = ui.controls.mount() {
                group.layer.get_or_insert_with(|| mount.layer()).draw(
                    ui,
                    ink,
                    &(appearance, draft),
                    |ui, _| paint(ui),
                );
            } else {
                group.layer = None;
                paint(ui);
            }
        }
    });
    if theme.sheet_style().undershoot && *scroll > 0. {
        ui.draw(
            nori_ui::scroll_effect::Undershoot(theme.colors.shade),
            content,
        );
    }
    if !ui.is_interactive() {
        focus_order.truncate(retained);
    }
    dialog
        .scrollbar
        .show(ui, content, height, &mut dialog.scroll);
}

fn draw_form_field(
    ui: &mut Ui<'_>,
    choices: &[Choice],
    entry: &SettingRow,
    area: Rect,
    form: bool,
    fields: &mut [crate::app::TextField],
    number_edit: Option<&mut (usize, crate::app::TextField)>,
) {
    let control_height = nori_ui::layout::FormRow::control_height(&ui.theme);
    let base = field_height(control_height, form);
    match entry {
        SettingRow::Entry {
            field,
            title,
            add,
            pills,
            ..
        } => {
            let inset = (base - control_height) * 0.5;
            let split = nori_ui::layout::FormRow::entry(area.width(), title);
            let height = if fields[*field].is_multiline() {
                area.height() - 2. * inset
            } else {
                control_height + split.extra_height
            };
            let [label, input] = split.slots(Rect::from_xywh(
                area.left(),
                area.top() + inset,
                area.width(),
                height,
            ));
            ui.draw(form_label(ui, title, form), label);
            nori_ui::TextField::new(&mut fields[*field])
                .placeholder(add)
                .show(
                    ui,
                    input,
                    Action::Field(*field),
                    if add.is_empty() { title } else { add },
                    nori_ui::Role::TextInput,
                );
            for (i, rect) in pills {
                let option = &choices[*i];
                let tag = option.tag();
                let bounds = Rect::from_min_size(area.min + rect.min, rect.size());
                Button::new(&option.label, Action::Choice(*i))
                    .style(ButtonStyle::SURFACE)
                    .radius(Radius::Full)
                    .draw_with(ui, bounds, |painter, area, color| {
                        let [text, close] = row(
                            area,
                            4.,
                            [Item::stretch(vec2(0., area.height())), Item::square(14.)],
                        );
                        painter.system_text_ellipsized(text, tag, FontId::body(), color);
                        Icon::new("window-close-symbolic")
                            .size(14.)
                            .paint(painter, close, color);
                    });
            }
        }
        SettingRow::Dimensions {
            title,
            lock,
            edits,
            split,
            property,
        } => {
            let locked = choices[*lock].selected;
            let [label, field] = split.slots(Rect::from_center_size(
                area.center(),
                vec2(area.width(), control_height + split.extra_height),
            ));
            ui.draw(form_label(ui, title, form), label);
            let fields = super::controls::number_fields(
                ui,
                field,
                edits.len(),
                Some((Action::Choice(*lock), locked)),
                true,
            );
            let mut draft = number_edit;
            for ((axis, &i), target) in edits.iter().enumerate().zip(fields) {
                let action = Action::Choice(i);
                let name = ["Width", "Height"][axis];
                ui.draw(
                    nori_ui::EditableLabel::new(&choices[i].label, action)
                        .numeric(
                            &property.control.prefixes[axis],
                            property.control.number.unit,
                        )
                        .input_label(name)
                        .draft(
                            draft
                                .as_deref_mut()
                                .filter(|(n, _)| *n == i)
                                .map(|(_, f)| f),
                            action,
                            name,
                        ),
                    target,
                );
            }
        }
        _ => unreachable!("expected form field"),
    }
}

fn form_label<'a>(ui: &Ui<'_>, title: &'a str, form: bool) -> Label<'a> {
    let label = Label::new(title);
    if form {
        label.color(ui.foreground().alpha_multiply(0.65))
    } else {
        label
    }
}

fn draw_row(
    ui: &mut Ui<'_>,
    choices: &[Choice],
    entry: &SettingRow,
    slot: Rect,
    appearance: Appearance,
    number_edit: Option<&mut (usize, crate::app::TextField)>,
    elapsed: std::time::Duration,
) {
    let (title, subtitle, controls) = match entry {
        SettingRow::Fields { .. } => unreachable!("form row in preferences"),
        SettingRow::Combo { .. }
        | SettingRow::Dimensions { .. }
        | SettingRow::Entry { .. }
        | SettingRow::Detail { .. }
        | SettingRow::Footer(_)
        | SettingRow::Artwork(_) => {
            unreachable!("property row in preferences")
        }
        SettingRow::Action {
            choice,
            subtitle,
            icon,
            tooltip,
        } => {
            let title = &choices[*choice].label;
            let name = format!("{title}, {subtitle}");
            let tooltip = shrimply_i18n::text(tooltip);
            ui.draw(
                Button::new(&name, Action::Choice(*choice))
                    .style(ButtonStyle::TEXT)
                    .tooltip(&tooltip)
                    .radius(Radius::Fixed(0.))
                    .child(|ui: &mut Ui<'_>, bounds: Rect| {
                        let [body, suffix] = action_slots(bounds);
                        Label::new(title).subtitle(subtitle).paint_row(
                            &ui.painter,
                            body,
                            ui.foreground(),
                        );
                        ui.draw(Icon::new(icon), suffix);
                    }),
                slot,
            );
            return;
        }
        SettingRow::Loading(title) => {
            let [label, indicator] = row(
                row_content(slot),
                8.,
                [Item::stretch(slot.size()), Item::square(20.)],
            );
            ui.draw(Label::new(title), label);
            ui.draw(nori_ui::Spinner(elapsed), indicator);
            return;
        }
        SettingRow::Item {
            title,
            subtitle,
            prefix,
            suffix,
            selection,
            menu,
        } => {
            let slots = item_slots(entry, slot, ui.theme.sheet_style().control_height);
            if !suffix.is_empty() {
                ui.draw(Icon::new(suffix), slots.suffix);
            }
            if let Some((i, radio)) = selection {
                let action = Action::Choice(*i);
                let option = &choices[*i];
                ui.row_feedback(action, title, slot, !option.enabled);
                ui.with_activation_area(action, slot, |ui| {
                    ui.draw(
                        nori_ui::CheckButton::new(title, action)
                            .radio(*radio)
                            .checked(option.selected)
                            .disabled(!option.enabled),
                        slots.check,
                    )
                });
            }
            if !prefix.is_empty() {
                ui.draw(Icon::new(prefix), slots.prefix);
            }
            Label::new(title).subtitle(subtitle).paint_row(
                &ui.painter,
                slots.label,
                ui.foreground(),
            );
            // Register the nested action last so it wins hit testing inside the row.
            if let Some(&i) = menu.as_ref() {
                ui.draw(
                    Button::new(&choices[i].label, Action::Choice(i))
                        .tooltip(&choices[i].label)
                        .disabled(!choices[i].enabled)
                        .style(ButtonStyle::TEXT)
                        .child(Icon::new("view-more-symbolic")),
                    slots.menu,
                );
            }
            return;
        }
        SettingRow::Spin {
            title,
            subtitle,
            edit,
            steps,
        } => {
            let choice = &choices[*edit];
            let value = choice.number_text().expect("spin value");
            ui.draw(
                nori_ui::SpinRow {
                    title,
                    subtitle,
                    value,
                    edit: Action::Choice(*edit),
                    disabled: !choice.enabled,
                    draft: number_edit
                        .filter(|(i, _)| i == edit)
                        .map(|(_, entry)| entry),
                    steps: steps.map(|i| {
                        (
                            Action::Choice(i),
                            choices[i].label.as_str(),
                            choices[i].enabled,
                        )
                    }),
                },
                slot,
            );
            return;
        }
        SettingRow::Add(index) => {
            let choice = &choices[*index];
            ui.draw(
                Button::new(&choice.label, Action::Choice(*index))
                    .disabled(!choice.enabled)
                    .style(ButtonStyle::TEXT)
                    .font(FontId::heading(HeadingLevel::H6))
                    .leading(Icon::new("list-add-symbolic")),
                slot,
            );
            return;
        }
        SettingRow::Setting {
            title,
            subtitle,
            controls,
        } => (title, subtitle, controls),
    };
    if let Some(row) = preference(ui, choices, controls, appearance, title, subtitle) {
        match row {
            Preference::Font(row) => ui.draw(row, slot),
            Preference::Color(row) => ui.draw(row, slot),
            Preference::Combo(row) => ui.draw(row, slot),
        }
        return;
    }
    let draw = |ui: &mut Ui<'_>| {
        draw_controls(ui, choices, controls, slot, title, subtitle);
    };
    match controls.as_slice() {
        [RowControl::Button { choice, .. } | RowControl::Toggle { choice, .. }] => {
            let option = &choices[*choice];
            let action = Action::Choice(*choice);
            if matches!(controls[0], RowControl::Toggle { .. }) {
                ui.row_feedback(action, &option.label, slot, !option.enabled);
            }
            ui.with_activation_area(action, slot, draw);
        }
        _ => draw(ui),
    }
}

enum Preference<'a> {
    Font(nori_ui::ValueRow<'a, Action, Icon<'a>>),
    Color(nori_ui::ValueRow<'a, Action, shrimply_components_nori::color_picker::Swatch>),
    Combo(nori_ui::ComboRow<'a, Action>),
}

fn preference<'a>(
    ui: &Ui<'a>,
    choices: &'a [Choice],
    controls: &[RowControl],
    appearance: Appearance,
    title: &'a str,
    subtitle: &'a str,
) -> Option<Preference<'a>> {
    if let [RowControl::Font { choice, google }] = controls {
        let option = &choices[*choice];
        let row = nori_ui::ValueRow::new(
            title,
            &option.label,
            Action::Choice(*choice),
            Icon::new("external-link-symbolic"),
        )
        .value_font(FontId::body().family(&option.label))
        .subtitle(subtitle)
        .disabled(!option.enabled);
        return Some(Preference::Font(if *google {
            row.prefix(Icon::new("cloud-symbolic").size(14.))
        } else {
            row
        }));
    }
    if let [RowControl::Button { choice, swatch, .. }] = controls {
        let option = &choices[*choice];
        let action = Action::Choice(*choice);
        let (value, dynamic) = option.setting_value(appearance);
        let value = match value {
            std::borrow::Cow::Borrowed(s) => s,
            std::borrow::Cow::Owned(s) => ui.scratch.text(&s),
        };
        if let Some(color) = swatch.or(dynamic) {
            return Some(Preference::Color(
                shrimply_components_nori::color_picker::color_row(title, value, action, color)
                    .subtitle(subtitle)
                    .disabled(!option.enabled),
            ));
        }
        if option.combo() {
            return Some(Preference::Combo(
                nori_ui::ComboRow::new(title, value, action)
                    .subtitle(subtitle)
                    .disabled(!option.enabled),
            ));
        }
    }
    None
}

fn control_slots(
    ui: &Ui<'_>,
    choices: &[Choice],
    controls: &[RowControl],
    slot: Rect,
) -> Vec<Rect> {
    let content = row_content(slot);
    let font = FontId::body();
    let mut items = ui.scratch.vec();
    items.push(Item::stretch(vec2(0.0, content.height())));
    let available = (content.width() * 0.58).max(ICON_TARGET);
    let columns = controls.len().max(1) as f32;
    for control in controls {
        let width = match control {
            RowControl::Font { .. } => unreachable!("standalone font selector"),
            RowControl::Value(value) => font.width(value).ceil().max(24.0),
            RowControl::Toggle { .. } => {
                items.push(Item::fixed(nori_ui::Switch::<Action>::preferred_size(
                    &ui.theme,
                )));
                continue;
            }
            RowControl::Button { choice, icon, .. } => {
                let button = Button::new(&choices[*choice].label, Action::Choice(*choice));
                if matches!(
                    icon.as_str(),
                    "list-add-symbolic" | "list-remove-symbolic" | "view-more-symbolic"
                ) {
                    ICON_TARGET
                } else if icon.is_empty() {
                    button.preferred_width()
                } else {
                    button.trailing(Icon::new(icon)).preferred_width()
                }
            }
        };
        items.push(Item::fixed(vec2(
            width.min(available / columns),
            ICON_TARGET,
        )));
    }
    nori_ui::layout::aligned_row(content, 6.0, Justify::Start, &items)
}

fn draw_controls(
    ui: &mut Ui<'_>,
    choices: &[Choice],
    controls: &[RowControl],
    slot: Rect,
    title: &str,
    subtitle: &str,
) {
    let slots = control_slots(ui, choices, controls, slot);
    Label::new(title)
        .subtitle(subtitle)
        .paint_row(&ui.painter, slots[0], ui.foreground());
    for (control, bounds) in controls.iter().zip(slots[1..].iter().copied()) {
        let target = bounds;
        match control {
            RowControl::Font { .. } => unreachable!("standalone font selector"),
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
            RowControl::Button { choice, icon, .. } => {
                let option = &choices[*choice];
                let action = Action::Choice(*choice);
                let button = Button::new(&option.label, action)
                    .style(if option.primary {
                        ButtonStyle::PRIMARY
                    } else {
                        ButtonStyle::SURFACE
                    })
                    .disabled(!option.enabled);
                if bounds.width() <= ICON_TARGET && !icon.is_empty() {
                    ui.draw(button.radius(Radius::Full).child(Icon::new(icon)), target);
                } else if icon.is_empty() {
                    ui.draw(button, target);
                } else {
                    ui.draw(button.trailing(Icon::new(icon)), target);
                }
            }
        }
    }
}
