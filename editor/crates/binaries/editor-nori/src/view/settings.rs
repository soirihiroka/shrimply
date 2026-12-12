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
    layout::{Item, column, row, stack},
};
use panko::{Color, Vec2};
use shrimply_components_nori::theme::Style;

const SIDE_WIDTH: f32 = 210.0;
const COMPACT_WIDTH: f32 = 52.0;
const NAV_ROW: f32 = 36.0;
const NAV_GAP: f32 = 2.0;
const ROW: f32 = 52.;

const PAGE_SIDE_PADDING: f32 = 12.0;
const PAGE_VERTICAL_PADDING: f32 = 24.0;
const GROUP_SPACING: f32 = 24.0;
const GROUP_TITLE_GAP: f32 = 6.0;
const ICON_TARGET: f32 = 30.0;

pub(crate) fn draw(
    dialog: &mut Dialog,
    ui: &mut Ui<'_>,
    parent: Rect,
    pointer: Pointer,
    appearance: Appearance,
) {
    let liquid_glass = ui.theme.style == Style::LiquidGlass;
    dialog.focus_order.clear();
    Modal::new(vec2(880.0, 620.0))
        .margin(if liquid_glass { 32. } else { 18. })
        .background(ui.colors().background)
        .opening_elapsed(dialog.opened_at.elapsed())
        .exit_elapsed(dialog.closed_at.map(|closed| closed.elapsed()))
        .show(ui, parent, pointer, |ui, bounds| {
            if let Some(content) = navigation(dialog, ui, bounds) {
                draw_page(dialog, ui, content, appearance);
            }
        });
}

// In the compact layout, search results temporarily occupy the content pane.
fn navigation(dialog: &mut Dialog, ui: &mut Ui<'_>, bounds: Rect) -> Option<Rect> {
    let panel = dialog.panel.as_mut().expect("settings modal");
    let properties = matches!(panel.category, crate::app::settings::Page::Properties(_));
    let search_label = panel.search_label();
    let placeholder = if matches!(panel.category, crate::app::settings::Page::Shortcuts(_)) {
        search_label
    } else if properties {
        "Search properties"
    } else {
        "Search settings"
    };
    let title_for_page = dialog.title.as_str();
    let input = &mut dialog.input;
    let results = &dialog.search_results;
    let search_query = &dialog.search_query;
    let search_scroll = &mut dialog.search_scroll;
    let search_region = &mut dialog.search_region;
    let search_reveal = &mut dialog.search_reveal;
    let liquid_glass = ui.theme.style == Style::LiquidGlass;
    dialog.modal_bounds = Some(ui.surface_bounds(bounds));
    let theme = ui.theme;
    let panes = nori_ui::SplitView::new(SIDE_WIDTH, 302.)
        .width(if liquid_glass {
            (bounds.width() * 0.30).min(270.)
        } else {
            (bounds.width() * 0.25).min(244.)
        })
        .rail(COMPACT_WIDTH)
        .resolve(bounds);
    let glass = theme.glass_style().is_some();
    let sidebar = ui.colors().sidebar;
    panes.paint(
        ui,
        if liquid_glass {
            sidebar.alpha_multiply(if theme.colors.dark { 0.82 } else { 0.68 })
        } else if glass {
            sidebar.alpha_multiply(0.16)
        } else {
            sidebar
        },
    );
    let page_bg = if liquid_glass {
        ui.painter.rect_filled(
            panes.split.trailing,
            0.0,
            theme.colors.view_bg.alpha_multiply(0.90),
        );
        theme.colors.view_bg
    } else {
        theme.colors.window_bg
    };
    let search_in_sidebar = liquid_glass && !panes.compact;
    if !search_in_sidebar && !dialog.search_expanded && search_query.is_empty() {
        *input = None;
    }
    let header = |section: Rect| {
        column(
            section,
            0.0,
            [
                Item::fixed(vec2(
                    section.width(),
                    if search_in_sidebar { 0. } else { 46.0 },
                )),
                Item::stretch(vec2(section.width(), 0.0)),
            ],
        )
    };
    let [nav_title, navigation] = header(panes.split.leading);
    let [page_title, mut content] = header(panes.split.trailing);
    ui.window_handle(Rect::from_min_size(bounds.min, vec2(bounds.width(), 46.)));
    if liquid_glass {
        let footer = Rect::from_min_max(vec2(content.left(), content.bottom() - 64.), content.max);
        content.max.y = footer.top();
        ui.painter.rect_filled(
            Rect::from_min_size(footer.min, vec2(footer.width(), 1.)),
            0.,
            theme.colors.window_fg.alpha_multiply(0.07),
        );
        ui.draw(
            Button::new("Done", Action::Dismiss)
                .style(ButtonStyle::PRIMARY)
                .radius(Radius::Fixed(6.)),
            Rect::from_center_size(
                vec2(footer.right() - 52., footer.center().y),
                vec2(64., 24.),
            ),
        );
    }
    let clearance = 46_f32.min(nav_title.width() * if panes.compact { 1.0 } else { 0.5 });
    let [search, settings_title, _] = row(
        nav_title,
        0.0,
        [
            Item::fixed(vec2(clearance, nav_title.height())),
            Item::stretch(vec2(0.0, nav_title.height())),
            Item::fixed(vec2(
                if panes.compact { 0.0 } else { clearance },
                nav_title.height(),
            )),
        ],
    );
    let search_action = Action::Choice(panel.pages.len());
    if !search_in_sidebar {
        ui.draw(
            Button::new(search_label, search_action)
                .selected(input.is_some())
                .radius(Radius::Fixed(9.))
                .child(Icon::new("system-search-symbolic")),
            Rect::from_center_size(search.center(), Vec2::splat(34.)),
        );
    }
    if !panes.compact && !liquid_glass {
        centered(ui, settings_title, panel.title(), theme.colors.sidebar_bg);
    }
    if liquid_glass && panes.compact {
        centered(ui, page_title, title_for_page, page_bg);
    } else if !liquid_glass {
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
            Button::new("Close", Action::Dismiss)
                .style(ButtonStyle::SURFACE)
                .radius(Radius::Full)
                .child(Icon::new("window-close-symbolic")),
            close,
        );
    }
    let mut nav = if search_in_sidebar {
        Rect::from_min_max(
            navigation.min + vec2(10., 12.),
            navigation.max - vec2(10., 4.),
        )
    } else {
        navigation.outset(vec2(-6.0, 0.0))
    };
    *search_region = None;
    let mut show_categories = true;
    let area = if panes.compact {
        content.outset(vec2(-PAGE_SIDE_PADDING, -4.))
    } else {
        nav
    };
    let show_field = |ui: &mut Ui<'_>, entry: &mut crate::app::TextField, field: Rect| {
        let component = nori_ui::TextField::new(entry);
        let component = if search_in_sidebar {
            component.placeholder("Search")
        } else {
            component.placeholder(placeholder).autofocus()
        };
        component.show_search(ui, field, Action::Entry, Action::ClearSearch, search_label);
    };
    let rest = if search_in_sidebar {
        let entry = input.get_or_insert_with(|| crate::app::TextField::new(String::new()));
        let [field, rest] = column(
            area,
            14.,
            [
                Item::fixed(vec2(area.width(), 28.)),
                Item::stretch(vec2(area.width(), 0.)),
            ],
        );
        show_field(ui, entry, field);
        rest
    } else {
        search_reveal.show(ui, area, 34., input.is_some(), |ui, slot| {
            let field = slot;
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
        })
    };
    let mut rest = rest;
    if !search_in_sidebar {
        rest.min.y += 6. + (rest.min.y - area.min.y) * (6. / 34.);
    }
    if !panes.compact {
        nav = rest;
    }
    if input.is_some() && (!search_query.is_empty() || panes.compact) {
        show_categories = false;
        let max = nori::virtual_list::VirtualList::max_offset(
            results.len(),
            ROW + NAV_GAP,
            rest.height(),
        );
        *search_region = Some((ui.surface_bounds(rest), max));
        if !search_query.is_empty() && results.is_empty() {
            ui.draw(Label::new("No results found"), rest);
        }
        ui.with_clip(rest, |ui| {
            for (index, slot) in
                search_scroll.cells(rest, results.len(), ROW + NAV_GAP, NAV_GAP, 0.)
            {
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
        });
        if panes.compact {
            dialog.settings_bar = None;
            return None;
        }
    }
    ui.with_clip(navigation, |ui| {
        let mut nav_items = ui.scratch.vec();
        nav_items.resize(
            if show_categories {
                panel.pages.len()
            } else {
                0
            },
            Item::fixed(vec2(nav.width(), if liquid_glass { 32. } else { NAV_ROW })),
        );
        for ((index, page), slot) in panel
            .pages
            .iter()
            .enumerate()
            .zip(stack(nav, NAV_GAP, &nav_items))
        {
            let selected = page.page == panel.category;
            let mut button = Button::new(&page.label, Action::Choice(index))
                .radius(Radius::Fixed(if liquid_glass {
                    9.
                } else {
                    theme.radius.min(8.0)
                }))
                .selected(selected);
            if liquid_glass && selected {
                button = button
                    .variant(ButtonVariant::Contained)
                    .color(ButtonColor::Primary);
            }
            button.draw_with(ui, slot, |painter, bounds, color| {
                let icon_size = if liquid_glass { 20.0 } else { ICON_SIZE };
                let bounds = if liquid_glass {
                    slot.outset(vec2(-7., 0.))
                } else {
                    bounds
                };
                let (symbol, label) = if panes.compact {
                    (
                        Rect::from_center_size(bounds.center(), Vec2::splat(icon_size)),
                        None,
                    )
                } else {
                    let [symbol, label] = row(
                        bounds,
                        if liquid_glass { 6. } else { 8. },
                        [
                            Item::square(icon_size),
                            Item::stretch(vec2(0.0, bounds.height())),
                        ],
                    );
                    (symbol, Some(label))
                };
                let icon = Icon::new(&page.icon);
                let icon = if liquid_glass {
                    icon.tile(panko::parse_css_color(&page.color).expect("settings category color"))
                } else {
                    icon
                };
                icon.size(icon_size).paint(painter, symbol, color);
                if let Some(label) = label {
                    painter.system_text_ellipsized(label, &page.label, FontId::body(), color);
                }
            });
        }
    });

    Some(content)
}

fn draw_page(dialog: &mut Dialog, ui: &mut Ui<'_>, content: Rect, appearance: Appearance) {
    let theme = ui.theme;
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
    let scroll = &mut dialog.settings_scroll;
    let focus_order = &mut dialog.focus_order;
    let scroll_limit = &mut dialog.settings_scroll_limit;
    let reveal = dialog.settings_section.take();
    let bar = &mut dialog.settings_bar;
    let bar_transform = &mut dialog.settings_bar_transform;
    let slider = &mut dialog.settings_slider;
    let liquid_glass = ui.theme.style == Style::LiquidGlass;
    let row_height = |row: &SettingRow| match row {
        SettingRow::Tags { height, .. } => *height,
        SettingRow::Detail { layout, .. } => layout.height,
        SettingRow::Artwork(_) => shrimply_inspector_core::info::ARTWORK_PREVIEW_HEIGHT as f32,
        SettingRow::Selector { .. } | SettingRow::Footer(_) => 34.,
        SettingRow::Add(_) => 40.,
        SettingRow::Action { .. } if theme.style == Style::Adwaita => 54.,
        SettingRow::Setting { subtitle, .. } if liquid_glass && subtitle.is_empty() => 38.,
        _ => ROW,
    };
    let adwaita = theme.style == Style::Adwaita;
    let viewport = content.outset(vec2(
        if properties {
            -16.
        } else if adwaita {
            let width = nori::adaptive::clamp_size(content.width(), 400., 600.);
            (width - content.width()) * 0.5 - 12.
        } else if liquid_glass {
            -16.
        } else {
            -PAGE_SIDE_PADDING
        },
        0.0,
    ));
    let heading = FontId::body().semibold();
    let title_height = |group: &crate::app::settings::model::Group| {
        if group.title.is_empty() && group.header.is_none() {
            0.
        } else if properties || adwaita || group.header.is_some() {
            34.
        } else {
            heading.line_height()
        }
    };
    let heading_gap = |height: f32| if height == 0. { 0. } else { GROUP_TITLE_GAP };
    let row_group = nori_ui::RowGroup::new(&theme);
    let remeasure = panel.layout_changed(viewport.width());
    let fields = &mut panel.fields;
    if remeasure {
        for entry in panel.groups.iter_mut().flat_map(|g| &mut g.rows) {
            if let SettingRow::Tags { pills, height, .. } = entry {
                let max = (viewport.width() - 28.).max(0.);
                *height = 52.;
                let mut x = 0.;
                let mut y = 52.;
                for (i, bounds) in pills {
                    let tag = choices[*i].tag();
                    let width = (FontId::body().width(tag) + 46.).ceil().min(max);
                    if x > 0. && x + width > max {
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
                let width = viewport.width() - 28. - if folder.is_some() { 42. } else { 0. };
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
    }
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
    let mut groups = ui.scratch.vec();
    let bottom_padding = if history { 16. } else { page_padding };
    let mut height = bottom_padding + page_padding;
    for (index, group) in panel.groups.iter().enumerate() {
        if index > 0 {
            height += group_gap;
        }
        if reveal.is_some_and(|(section, _)| section == index) {
            *scroll = height - page_padding;
        }
        let heading_height = title_height(group);
        let heading_height = heading_height + heading_gap(heading_height);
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
        for (row_index, (entry, range)) in row_group.layout(&group.rows, row_height).enumerate() {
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
                SettingRow::Tags { field, pills, .. } => {
                    focus_order.push(FocusTarget {
                        action: Action::Field(*field),
                        range: Some(start + range.start..start + range.start + 52.),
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
                SettingRow::Selector { choice, .. }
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
    ui.with_clip(content, |ui| {
        // Keep only visible tiles. During entrance/exit the surface is
        // transformed each frame, so record directly into the modal.
        let stable = ui.surface_transform() == panko::Affine2::IDENTITY;
        for (group, bounds) in panel.groups.iter_mut().zip(stack(list, group_gap, &groups)) {
            let ink = bounds.outset(Vec2::splat(group_gap / 2.));
            if ink.bottom() <= content.top() || ink.top() >= content.bottom() {
                group.layer = None;
                continue;
            }
            let heading_height = title_height(group);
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
                        SettingRow::Tags{field,..}|SettingRow::Detail { field, .. } => Some(fields[*field].revision()),
                        _ => None,
                    })
                    .max()
            });
            let mut paint = |ui: &mut Ui<'_>| {
                let [title, card] = column(
                    bounds,
                    heading_gap(heading_height),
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
                        34.
                    };
                    let [text, action] = row(
                        title,
                        6.,
                        [Item::stretch(title.size()), Item::fixed(vec2(width, 34.))],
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
                        let button=Button::new(&choices[*index].label,Action::Choice(*index));
                        let width=button.preferred_width().min(card.width());
                        ui.draw(button,Rect::from_center_size(card.center(),vec2(width,card.height())));
                        return;
                    }
                    [SettingRow::Selector { title, choice }] => {
                        let option = &choices[*choice];
                        ui.draw(
                            nori_ui::ComboRow::new(title, &option.label, Action::Choice(*choice))
                                .disabled(!option.enabled)
                                .expanded(),
                            card,
                        );
                        return;
                    }
                    [SettingRow::Artwork(bitmap)] => {
                        ui.draw(nori_ui::Image(bitmap), card);
                        return;
                    }
                    _ => {}
                }
                row_group.show(ui, card, &group.rows, row_height, |ui, entry, slot| {
                    if let SettingRow::Tags{field,title,add,pills,..}=entry{
                        let area=slot.outset(vec2(-14.,0.));
                        let [label,input]=nori_ui::layout::form_row(Rect::from_xywh(area.left(),area.top()+9.,area.width(),34.),title);
                        ui.draw(Label::new(title),label);
                        nori_ui::TextField::new(&mut fields[*field]).placeholder(add).show(ui,input,Action::Field(*field),add,nori_ui::Role::TextInput);
                        for (i,rect) in pills{
                            let option=&choices[*i];
                            let tag=option.tag();
                            let bounds=Rect::from_min_size(area.min+rect.min,rect.size());
                            Button::new(&option.label,Action::Choice(*i)).style(ButtonStyle::SURFACE).radius(Radius::Full).draw_with(ui,bounds,|painter,area,color|{
                                let [text,close]=row(area,4.,[Item::stretch(vec2(0., area.height())),Item::square(14.)]);
                                painter.system_text_ellipsized(text,tag,FontId::body(),color);
                                Icon::new("window-close-symbolic").size(14.).paint(painter,close,color);
                            });
                        }
                        return;
                    }
                    if let SettingRow::Detail {
                        label,
                        field,
                        folder,
                        layout,
                    } = entry
                    {
                        let mut area = slot.outset(vec2(-14., 0.));
                        if let Some(i) = folder {
                            let action = Action::Choice(*i);
                            let button = Rect::from_center_size(
                                vec2(area.right() - 17., area.center().y),
                                Vec2::splat(34.),
                            );
                            area.max.x -= 42.;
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
                    (appearance, draft),
                    |ui, _| paint(ui),
                );
            } else {
                group.layer = None;
                paint(ui);
            }
        }
    });
    if theme.style == Style::Adwaita && *scroll > 0. {
        ui.draw(
            nori_ui::scroll_effect::Undershoot(theme.colors.shade),
            content,
        );
    }
    *bar_transform = ui.surface_transform();
    *bar = scroll_bar(ui, content, height, *scroll, slider);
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
    entry: &SettingRow,
    slot: Rect,
    appearance: Appearance,
    number_edit: Option<&mut (usize, crate::app::TextField)>,
    elapsed: std::time::Duration,
) {
    let (title, subtitle, controls) = match entry {
        SettingRow::Dimensions { title, lock, edits } => {
            let area = slot.outset(vec2(-12., 0.));
            let locked = choices[*lock].selected;
            let [label, toggle, w, h] = row(
                area,
                4.,
                [
                    Item::stretch(vec2(0., area.height())),
                    Item::square(34.),
                    Item::fixed(vec2(94., 34.)),
                    Item::fixed(vec2(94., 34.)),
                ],
            );
            ui.draw(Label::new(title), label);
            ui.draw(
                Button::new(&choices[*lock].label, Action::Choice(*lock))
                    .selected(locked)
                    .role(nori_ui::Role::CheckBox)
                    .style(ButtonStyle::SURFACE)
                    .child(Icon::new(if locked {
                        "changes-prevent-symbolic"
                    } else {
                        "changes-allow-symbolic"
                    })),
                toggle,
            );
            let mut draft = number_edit;
            for ((axis, &i), target) in edits.iter().enumerate().zip([w, h]) {
                let action = Action::Choice(i);
                let name = ["Width", "Height"][axis];
                ui.draw(
                    nori_ui::EditableLabel::new(&choices[i].label, action)
                        .numeric(["W", "H"][axis], "")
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
            return;
        }
        SettingRow::Tags { .. }
        | SettingRow::Detail { .. }
        | SettingRow::Footer(_)
        | SettingRow::Artwork(_)
        | SettingRow::Selector { .. } => {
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
                        let [body, suffix] = row(
                            bounds.outset(vec2(-12., 0.)),
                            8.,
                            [Item::stretch(bounds.size()), Item::square(16.)],
                        );
                        ui.draw(Label::new(title).subtitle(subtitle), body);
                        ui.draw(Icon::new(icon), suffix);
                    }),
                slot,
            );
            return;
        }
        SettingRow::Loading(title) => {
            let [label, indicator] = row(
                slot.outset(vec2(-14., 0.)),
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
            let mut area = slot.outset(vec2(-12., 0.));
            if let Some(i) = menu {
                let [body, more] = row(
                    area,
                    6.,
                    [Item::stretch(vec2(0., area.height())), Item::square(34.)],
                );
                ui.draw(
                    Button::new(&choices[*i].label, Action::Choice(*i))
                        .tooltip(&choices[*i].label)
                        .disabled(!choices[*i].enabled)
                        .style(ButtonStyle::TEXT)
                        .child(Icon::new("view-more-symbolic")),
                    more,
                );
                area = body;
            }
            if !suffix.is_empty() {
                let [body, status] = row(
                    area,
                    8.,
                    [Item::stretch(vec2(0., area.height())), Item::square(16.)],
                );
                ui.draw(Icon::new(suffix), status);
                area = body;
            }
            if let Some((i, radio)) = selection {
                let action = Action::Choice(*i);
                let option = &choices[*i];
                let hit = Rect::from_min_max(slot.min, vec2(area.right(), slot.bottom()));
                let [check, body] = row(
                    area,
                    12.,
                    [Item::square(26.), Item::stretch(vec2(0., area.height()))],
                );
                ui.row_feedback(action, title, hit, !option.enabled);
                ui.with_activation_area(action, hit, |ui| {
                    ui.draw(
                        nori_ui::CheckButton::new(title, action)
                            .radio(*radio)
                            .checked(option.selected)
                            .disabled(!option.enabled),
                        check,
                    )
                });
                area = body;
            }
            if !prefix.is_empty() {
                let [icon, body] = row(
                    area,
                    8.,
                    [Item::square(16.), Item::stretch(vec2(0., area.height()))],
                );
                ui.draw(Icon::new(prefix), icon);
                area = body;
            }
            ui.draw(Label::new(title).subtitle(subtitle), area);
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
    if let [RowControl::Font { choice, google }] = controls.as_slice() {
        let action = Action::Choice(*choice);
        let option = &choices[*choice];
        let content = slot.outset(vec2(-14., 0.));
        let [label, trigger] = row(
            content,
            8.,
            [
                Item::stretch(vec2(0., content.height())),
                Item::fixed(vec2(content.width() * 0.5, 34.)),
            ],
        );
        ui.draw(Label::new(title).subtitle(subtitle), label);
        ui.with_activation_area(action, slot, |ui| {
            super::fonts::selector(ui, trigger, action, &option.label, *google, option.enabled);
        });
        return;
    }
    if let [RowControl::Button { choice, .. }] = controls.as_slice()
        && choices[*choice].combo()
    {
        let option = &choices[*choice];
        let value = option.setting_value(appearance).0;
        ui.draw(
            nori_ui::ComboRow::new(title, &value, Action::Choice(*choice))
                .subtitle(subtitle)
                .disabled(!option.enabled),
            slot,
        );
        return;
    }
    let draw = |ui: &mut Ui<'_>| {
        draw_controls(ui, choices, controls, slot, title, subtitle, appearance);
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

fn draw_controls(
    ui: &mut Ui<'_>,
    choices: &[Choice],
    controls: &[RowControl],
    slot: Rect,
    title: &str,
    subtitle: &str,
    appearance: Appearance,
) {
    let content = slot.outset(vec2(-13.0, 0.0));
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
            RowControl::Button {
                choice,
                icon,
                swatch,
            } => {
                let (label, dynamic_swatch) = choices[*choice].setting_value(appearance);
                let button = Button::new(&label, Action::Choice(*choice));
                if matches!(icon.as_str(), "list-add-symbolic" | "list-remove-symbolic") {
                    ICON_TARGET
                } else if icon.is_empty() && swatch.or(dynamic_swatch).is_none() {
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
    let slots = nori_ui::layout::aligned_row(content, 6.0, Justify::Start, &items);
    ui.draw(Label::new(title).subtitle(subtitle).font(font), slots[0]);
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
            RowControl::Button {
                choice,
                icon,
                swatch,
            } => {
                let option = &choices[*choice];
                let action = Action::Choice(*choice);
                let (label, dynamic_swatch) = option.setting_value(appearance);
                let button = Button::new(&label, action)
                    .style(if option.primary {
                        ButtonStyle::PRIMARY
                    } else {
                        ButtonStyle::SURFACE
                    })
                    .disabled(!option.enabled);
                if let Some(color) = swatch.or(dynamic_swatch) {
                    ui.draw(
                        button.leading(|ui: &mut Ui<'_>, swatch: Rect| {
                            shrimply_components_nori::color_picker::sample(
                                &ui.painter,
                                swatch,
                                color,
                                swatch.width() * 0.5,
                            );
                        }),
                        target,
                    );
                } else if bounds.width() <= ICON_TARGET && !icon.is_empty() {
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

pub(super) fn scroll_bar(
    ui: &mut Ui<'_>,
    content: Rect,
    height: f32,
    scroll: f32,
    slider: &mut nori::slider::Lifecycle,
) -> Option<nori::scrollbar::Scrollbar> {
    let theme = ui.theme;
    let bar = (height > content.height()).then(|| nori::scrollbar::Scrollbar {
        axis: nori::scrollbar::Axis::Vertical,
        layout: theme.scrollbar_layout(),
        bounds: content,
        content_length: f64::from(height),
        viewport_length: f64::from(content.height()),
        value: f64::from(scroll),
        color: theme.colors.view_fg,
        outline_color: theme.colors.scrollbar_outline,
        state: nori::slider::idle_state(),
    });

    let bar_frame = slider.frame(bar, ui.pointer.position);
    ui.controls.animating |= bar_frame.animating;
    if let Some(bar) = bar_frame.scrollbar {
        ui.draw(
            nori_ui::ScrollViewBar::new(bar).opacity(bar_frame.opacity),
            content,
        );
    }
    bar
}
