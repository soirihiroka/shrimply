mod history;

use super::{Action, FontId, ICON_SIZE, Rect, Ui, vec2};
use crate::app::{
    Appearance, Choice, Dialog, FocusTarget, TextField,
    settings::{
        Page, RowControl, SettingRow,
        model::{Group, HistoryRef, PageLayout, Panel},
    },
};
use ika::fonts::typography::HeadingLevel;
use ika::layout::flow::Justify;
use nori_ui::{
    Button, ButtonStyle, Icon, Label, Pointer, Theme as _,
    button::Radius,
    canvas::sp,
    layout::{Item, column, row, row_content},
};
use panko::Vec2;
use shrimply_nori_components::layout::category_dialog as category;
use shrimply_nori_components::theme::{Style, Theme};
use std::ops::Range;

const NAV_GAP: f32 = 2.0;
const ROW: f32 = 52.;
const PAIR_MIN_WIDTH: f32 = 500.;
const FORM_LABEL_OPACITY: f32 = 0.65;
const PAGE_SIDE_PADDING: f32 = 12.0;
const PAGE_VERTICAL_PADDING: f32 = 24.0;
const GROUP_SPACING: f32 = 24.0;
const GROUP_TITLE_GAP: f32 = 6.0;
const ICON_TARGET: f32 = 30.0;

fn panel_group(theme: Theme, form: bool) -> nori_ui::RowGroup {
    if form {
        nori_ui::RowGroup::spaced(12.)
    } else {
        nori_ui::RowGroup::new(&theme)
    }
}

fn field_height(control: f32, form: bool) -> f32 {
    if form { control } else { control.max(ROW) }
}

fn area_for(slot: Rect, form: bool) -> Rect {
    if form { slot } else { row_content(slot) }
}

fn row_height(theme: Theme, row: &SettingRow, form: bool) -> f32 {
    let base = field_height(nori_ui::layout::FormRow::control_height(&theme), form);
    match row {
        SettingRow::Entry { height, .. } => height.max(base),
        SettingRow::Dimensions { split, .. } => base + split.extra_height,
        SettingRow::Detail { layout, .. } => layout.height,
        SettingRow::Artwork(_) => shrimply_inspector::info::ARTWORK_PREVIEW_HEIGHT as f32,
        SettingRow::Footer(_) if form => 44.,
        SettingRow::Footer(_) => theme.sheet_style().control_height,
        SettingRow::Add(_) => 40.,
        SettingRow::Item { .. } if theme.style != Style::MaterialExpressive => base,
        SettingRow::Item { subtitle, .. }
        | SettingRow::Spin { subtitle, .. }
        | SettingRow::Setting { subtitle, .. }
            if !form =>
        {
            let style = theme.sheet_style();
            if subtitle.is_empty() {
                style.row_height
            } else {
                style.two_line_height.max(base)
            }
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
        SettingRow::Pair(pair) => {
            let stacked = width < sp(PAIR_MIN_WIDTH);
            let cell_width = if stacked { width } else { width * 0.5 };
            let height = pair
                .iter()
                .map(|cell| measure_row(ui, choices, cell, appearance, cell_width, form))
                .fold(0., f32::max);
            if stacked { height * 2. } else { height }
        }
        SettingRow::Item {
            title, subtitle, ..
        } => {
            let slots = item_slots(entry, slot, theme.sheet_style().control_height);
            Label::new(title)
                .subtitle(subtitle)
                .row_height(slots.label.width())
        }
        SettingRow::Spin {
            title, subtitle, ..
        } => nori_ui::SpinRow::<Action>::preferred_height(&theme, title, subtitle, width),
        SettingRow::Setting {
            title,
            subtitle,
            controls,
        } => match preference(ui, choices, controls, appearance, form, title, subtitle) {
            Some(pref) => pref.preferred_height(&theme, width),
            None => {
                let slots = control_slots(
                    ui,
                    choices,
                    controls,
                    slot,
                    title.is_empty() && subtitle.is_empty(),
                );
                Label::new(title)
                    .subtitle(subtitle)
                    .row_height(slots[0].width())
            }
        },
        _ => minimum,
    };
    minimum.max(natural)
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

fn group_heading(control_height: f32, group: &Group, full_height: bool) -> (f32, f32) {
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

fn modal_size(
    panel: &Panel,
    theme: Theme,
    parent: Rect,
    appearance: Appearance,
    form: bool,
    footer_action: bool,
) -> Vec2 {
    let style = theme.sheet_style();
    let export = panel.category == Page::Export;
    if export || form {
        // AdwPreferencesPage propagates natural height. The modal constrains
        // that request to the space available inside the window margins.
        let groups = &panel.groups[..panel.groups.len() - usize::from(footer_action)];
        let rows = groups
            .iter()
            .enumerate()
            .map(|(index, g)| {
                let (title, gap) =
                    group_heading(style.control_height, g, theme.style == Style::Adwaita);
                let extent = panel
                    .layout
                    .as_ref()
                    .filter(|layout| layout.appearance == appearance)
                    .and_then(|layout| layout.groups.get(index))
                    .map_or_else(
                        || {
                            panel_group(theme, form)
                                .layout(&g.rows, |row| row_height(theme, row, form))
                                .last()
                                .map_or(0., |(_, range)| range.end)
                        },
                        |ranges| ranges.last().map_or(0., |range| range.end),
                    );
                title + gap + extent
            })
            .sum::<f32>();
        let footer = if style.actions_in_header || (form && !footer_action) {
            0.
        } else {
            style.footer.height
        };
        let height = (style.header_height
            + footer
            + 2. * PAGE_VERTICAL_PADDING
            + rows
            + GROUP_SPACING * groups.len().saturating_sub(1) as f32)
            .min(style.form_max_height.unwrap_or(parent.height()));
        vec2(if form { sp(520.).max(520.) } else { 640. }, height)
    } else if panel.category == Page::Properties("history") {
        vec2(1160., 710.)
    } else if panel.server_config {
        vec2(540., 550.)
    } else if panel.category == Page::CaptionSpeech {
        vec2(720., 640.)
    } else if panel.pages.is_empty() {
        vec2(640., 620.)
    } else {
        vec2(category::WIDTH as f32, category::HEIGHT as f32)
    }
}

pub(crate) fn draw(
    dialog: &mut Dialog,
    ui: &mut Ui<'_>,
    parent: Rect,
    pointer: Pointer,
    appearance: Appearance,
) {
    dialog.focus_order.clear();
    let panel = dialog.panel.as_ref().expect("settings modal");
    let standalone = panel.pages.is_empty();
    let config = panel.server_config;
    let export = panel.category == Page::Export;
    let style = ui.theme.sheet_style();
    let form = dialog.creation.is_some();
    // When the theme reserves a persistent action bar, move the primary
    // footer row there. It must not remain in the scroll or tab order.
    let footer_action = form && matches!(style.dismiss, nori_ui::theme::DismissPlacement::Footer);
    let size = modal_size(panel, ui.theme, parent, appearance, form, footer_action);
    let split_width = sp(category::COLLAPSE_WIDTH);
    // Choose the presentation before reserving margins. A split needs
    // strictly more than its collapse width, even at the tightest fit.
    let minimum = if standalone {
        size.x.min(split_width)
    } else {
        split_width.floor() + 1.
    };
    let mut modal = super::dialog::modal(dialog, size).margin(style.margin);
    let motion = ui.theme.modal_style();
    if style.dialog_chrome && (motion.bottom_sheet)(parent.size(), size, false).is_some() {
        let swipe = dialog.sheet_swipe.get_or_insert_default();
        modal = modal.bottom_sheet(swipe.progress(
            &mut ui.controls.animating,
            motion.motion,
            dialog.closed_at.is_some(),
        ));
    } else {
        dialog.sheet_swipe = None;
    }
    if ui.theme.style == Style::LiquidGlass {
        let extra = parent.width() - minimum;
        modal = if extra < 0. {
            modal.bottom_sheet(0.)
        } else {
            modal.horizontal_margin(style.margin.min((extra * 0.5).floor()))
        };
    }
    let detail_back = (!standalone && dialog.navigation == nori_ui::NavigationPage::Detail)
        .then_some(dialog.back_preview)
        .flatten();
    let modal_back = detail_back
        .is_none()
        .then_some(dialog.back_preview)
        .flatten();
    let surface = modal
        .back_preview(modal_back)
        .background(ui.colors().background)
        .show(ui, parent, pointer, |ui, bounds| {
            dialog.modal_bounds = Some(ui.surface_bounds(bounds));
            if standalone {
                use nori_ui::SheetResponse;
                let response = if export || footer_action {
                    let index = dialog.choices.len() - 1;
                    let submit = &dialog.choices[index];
                    let label = ui.scratch.text(&submit.label);
                    SheetResponse::confirm(
                        Button::new(label, Action::Choice(index)).disabled(!submit.enabled),
                        Action::Dismiss,
                    )
                } else if config {
                    SheetResponse::Done(Action::Dismiss)
                } else {
                    SheetResponse::Close(Action::Dismiss)
                };
                let sheet = nori_ui::Sheet::with_content(
                    ui,
                    bounds,
                    bounds,
                    false,
                    response,
                    |ui, content, edge_insets| {
                        draw_sheet_page(
                            dialog,
                            ui,
                            bounds,
                            content,
                            edge_insets,
                            appearance,
                            footer_action,
                        );
                    },
                );
                nori_ui::Sheet::title(ui, sheet.header, &dialog.title, ui.colors().background);
            } else {
                let mut slide = std::mem::take(&mut dialog.slide);
                let mut page = dialog.navigation;
                if page == nori_ui::NavigationPage::Both
                    && (ui.controls.focused() == Some(Action::Entry)
                        || !dialog.search_query.is_empty())
                {
                    page = nori_ui::NavigationPage::Sidebar;
                }
                nori_ui::SplitView::settings(bounds.width()).navigate_with_back(
                    ui,
                    bounds,
                    &mut page,
                    &mut slide,
                    detail_back,
                    |ui, sidebar, detail| {
                        navigation(dialog, ui, bounds, sidebar, detail, appearance);
                    },
                );
                dialog.slide = slide;
                dialog.navigation = page;
                match page {
                    nori_ui::NavigationPage::Sidebar => {
                        dialog.scroll.detach();
                        if let Some(graph) = dialog.panel.as_mut().and_then(Panel::history_graph) {
                            graph.scroll.detach();
                        }
                    }
                    nori_ui::NavigationPage::Detail => {
                        dialog.search_scroll.detach();
                        // Unmount persistent search when the sidebar leaves the tree.
                        dialog.input = None;
                        dialog.search_expanded = false;
                    }
                    nori_ui::NavigationPage::Both => {}
                }
            }
        });
    if dialog.modal_bounds.is_some() {
        dialog.modal_bounds = Some(surface);
    }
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
        let background = if theme.glass_style().is_some() {
            // Native sheet sidebars pick up only a faint wash of parent color.
            color.alpha_multiply(0.96)
        } else {
            color
        };
        ui.painter.rect_filled(area, 0., background);
    }
    let header_action = panel.header_action.filter(|_| detail.is_some());
    let response = header_action.map_or(nori_ui::SheetResponse::Close(Action::Dismiss), |index| {
        let choice = &dialog.choices[index];
        let label = ui.scratch.text(&choice.label);
        nori_ui::SheetResponse::Secondary {
            dismiss: Action::Dismiss,
            action: Button::new(label, Action::Choice(index))
                .role(nori_ui::Role::ComboBox)
                .disabled(!choice.enabled),
        }
    });
    if sidebar.is_none()
        && ui.is_interactive()
        && let Some(index) = header_action
    {
        crate::app::push_focus(&mut dialog.focus_order, Action::Choice(index), None);
    }
    let show_detail = detail.is_some();
    let mut sheet = nori_ui::Sheet::with_content(
        ui,
        bounds,
        detail.unwrap_or(bounds),
        false,
        response,
        |ui, content, edge_insets| {
            if show_detail {
                draw_sheet_page(dialog, ui, bounds, content, edge_insets, appearance, false);
            }
        },
    );
    if let Some(mut nav) = sidebar {
        if detail.is_none() {
            nav.max.y = sheet.content.bottom();
        }
        draw_sidebar(dialog, ui, nav, sheet.header, detail.is_none());
    }
    if show_detail {
        if sidebar.is_none() {
            sheet.back_button(ui, Action::SettingsBack);
        }
        if sidebar.is_some() && theme.style == Style::LiquidGlass {
            nori_ui::Sheet::leading_title(
                ui,
                sheet.header.outset(vec2(-PAGE_SIDE_PADDING - 4., 0.)),
                &dialog.title,
                theme.colors.window_bg,
            );
        } else {
            nori_ui::Sheet::title(ui, sheet.header, &dialog.title, theme.colors.window_bg);
        }
    }
}

fn sheet_scrollbar_insets(content: Rect, bounds: Rect, radius: f32) -> [f32; 2] {
    let inset = |at_edge: bool| if at_edge { radius * 0.75 } else { 0. };
    [
        inset(content.top() <= bounds.top() + 1.),
        inset(content.bottom() >= bounds.bottom() - 1.),
    ]
}

fn draw_sidebar(
    dialog: &mut Dialog,
    ui: &mut Ui<'_>,
    mut navigation: Rect,
    sheet_header: Rect,
    compact: bool,
) {
    let panel = dialog.panel.as_ref().expect("settings modal");
    // The detail pane already registered its controls in split mode.
    let first = if compact {
        0
    } else {
        ui.controls.targets().iter().count()
    };
    let search_label = panel.search_label();
    let placeholder = match panel.category {
        Page::Shortcuts(_) => search_label,
        Page::Properties(_) => "Search properties",
        _ => "Search settings",
    };
    let input = &mut dialog.input;
    let results = &dialog.search_results;
    let search_query = &dialog.search_query;
    let search_scroll = &mut dialog.search_scroll;
    let search_reveal = &mut dialog.search_reveal;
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
    if !search_in_sidebar {
        let search = Rect::from_min_size(header.min, Vec2::splat(clearance));
        ui.draw(
            Button::new(search_label, Action::Choice(panel.pages.len()))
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
        navigation.outset(Vec2::splat(if sheet_style.dialog_chrome {
            -24.
        } else {
            -PAGE_SIDE_PADDING
        }))
    } else {
        navigation.outset(vec2(-gutter, 0.0))
    };
    let show_field = |ui: &mut Ui<'_>, entry: &mut TextField, field: Rect| {
        let mut component =
            nori_ui::TextField::new(entry).placeholder(if search_in_sidebar && !grouped {
                "Search"
            } else {
                placeholder
            });
        if dialog.search_expanded {
            component = component.autofocus();
        }
        component.show_search(ui, field, Action::Entry, Action::ClearSearch, search_label);
    };
    let mut pinned = None;
    let mut passive;
    let mut nav = if let Some(height) = sidebar_search {
        let entry = if ui.is_interactive() {
            input.get_or_insert_with(|| TextField::new(String::new()))
        } else {
            passive = TextField::new(search_query.clone());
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
        if theme.header_style().glass_actions {
            pinned = Some((entry, field));
        } else {
            show_field(ui, entry, field);
        }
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
                    let mut empty = TextField::new(String::new());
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
    if !search_in_sidebar {
        nav.min.y += gutter * (1. + (nav.min.y - area.min.y) / sheet_style.control_height);
        nav.max.y = (nav.bottom() - gutter).max(nav.top());
    }
    let searching = !search_query.is_empty();
    let refs = if compact || searching {
        &[][..]
    } else {
        panel.history_refs()
    };
    let count = if searching {
        results.len()
    } else {
        panel.pages.len() + refs.len()
    };
    let (height, gap) = if searching {
        (
            sheet_style
                .two_line_height
                .max(FontId::body().line_height() + FontId::supporting().line_height() + 12.),
            NAV_GAP,
        )
    } else {
        nori_ui::Sheet::sidebar_row(&theme)
    };
    let grouped = grouped && !searching && refs.is_empty();
    let stride = height + gap;
    let extent = (count as f32 * stride - gap).max(0.);
    let view = if pinned.is_some() {
        nori_ui::ScrollView::sidebar(
            navigation,
            nav.top() - navigation.top(),
            navigation.bottom() - nav.bottom(),
        )
    } else {
        nori_ui::ScrollView::new(Rect::from_xywh(
            navigation.left(),
            nav.top(),
            navigation.width(),
            nav.height(),
        ))
    };
    let rows = Rect::from_xywh(
        nav.left(),
        view.viewport().top(),
        nav.width(),
        view.viewport().height(),
    );
    if ui.is_interactive() {
        header_focus(&mut dialog.focus_order, ui, first);
    }
    view.show(ui, search_scroll, extent, |ui, _, search_offset| {
        let cells = nori_ui::VirtualList::cells_at(
            rows,
            count,
            stride,
            gap,
            search_offset - (nav.top() - rows.top()),
        );
        if searching {
            if results.is_empty() {
                ui.draw(Label::new("No results found"), nav);
            }
            for (index, slot) in cells {
                let item = &results[index];
                Button::new(&item.label, Action::SettingsSearchResult(index))
                    .radius(Radius::Fixed(theme.radius.min(8.0)))
                    .draw_with(ui, slot, |painter, bounds, color| {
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
                    });
            }
            return;
        }
        if grouped {
            let list = Rect::from_xywh(nav.left(), nav.top() - search_offset, nav.width(), extent);
            let mut indices = ui.scratch.vec();
            indices.extend(0..count);
            nori_ui::RowGroup::new(&theme).show(
                ui,
                list,
                &indices,
                |_| height,
                |ui, &index, slot| draw_sidebar_page(ui, panel, index, slot, compact, true),
            );
        } else {
            for (i, slot) in cells {
                if i < panel.pages.len() {
                    draw_sidebar_page(ui, panel, i, slot, compact, false);
                } else {
                    match &refs[i - panel.pages.len()] {
                        HistoryRef::Heading(label) => {
                            ui.draw(
                                Label::new(label).font(FontId::supporting().semibold()),
                                slot.outset(vec2(-12., 0.)),
                            );
                        }
                        HistoryRef::Link { choice, icon } => {
                            let c = &dialog.choices[*choice];
                            ui.draw(
                                nori_ui::SidebarItem::new(&c.label, Action::Choice(*choice), icon)
                                    .selected(c.selected),
                                slot,
                            );
                        }
                    }
                }
            }
        }
    });
    if let Some((entry, field)) = pinned {
        // Paint the field over the soft edge and keep it before rows in tab order.
        let first = ui.controls.targets().iter().count();
        show_field(ui, entry, field);
        if ui.is_interactive() {
            header_focus(&mut dialog.focus_order, ui, first);
        }
    }
    if ui.is_interactive() {
        for index in 0..count {
            let top = index as f32 * stride;
            crate::app::push_focus(
                &mut dialog.focus_order,
                if searching {
                    Action::SettingsSearchResult(index)
                } else if index >= panel.pages.len() {
                    match refs[index - panel.pages.len()] {
                        HistoryRef::Heading(_) => continue,
                        HistoryRef::Link { choice, .. } => Action::Choice(choice),
                    }
                } else {
                    Action::Choice(index)
                },
                Some(top..top + height),
            );
        }
    }
}

fn draw_sidebar_page(
    ui: &mut Ui<'_>,
    panel: &Panel,
    index: usize,
    slot: Rect,
    compact: bool,
    grouped: bool,
) {
    let page = &panel.pages[index];
    let item = nori_ui::SidebarItem::new(&page.label, Action::Choice(index), &page.icon)
        .selected(!compact && page.page == panel.category)
        .grouped(grouped)
        .accent(panko::Color::from_srgba(page.color.to_array()));
    ui.draw(item, slot);
}

fn header_focus(focus_order: &mut Vec<FocusTarget>, ui: &Ui<'_>, first: usize) {
    focus_order.extend(
        ui.controls
            .targets()
            .iter()
            .skip(first)
            .filter(|t| !t.disabled)
            .map(|t| FocusTarget {
                action: t.action,
                range: None,
                tab_stop: t.tab_stop,
            }),
    );
}

#[derive(Clone, Copy)]
struct PageCtx<'a> {
    choices: &'a [Choice],
    appearance: Appearance,
    form: bool,
    control_height: f32,
}

fn measure_page(
    ui: &Ui<'_>,
    ctx: PageCtx<'_>,
    body: &mut [Group],
    fields: &[TextField],
    viewport: Rect,
) -> Vec<Vec<Range<f32>>> {
    let base = field_height(ctx.control_height, ctx.form);
    let folder_space = ctx.control_height + 8.;
    let row_width = area_for(viewport, ctx.form).width();
    for entry in body.iter_mut().flat_map(|g| &mut g.rows) {
        match entry {
            SettingRow::Dimensions {
                title,
                edits,
                property,
                split,
                ..
            } => {
                *split = super::controls::number_row(
                    Rect::from_xywh(0., 0., row_width, ctx.control_height),
                    title,
                    edits.len(),
                    property.control.width_characters,
                    1,
                );
            }
            SettingRow::Entry {
                field,
                title,
                pills,
                height,
                ..
            } => {
                *height =
                    base + if fields[*field].is_multiline() {
                        2. * FontId::body().line_height()
                    } else {
                        0.
                    } + nori_ui::layout::FormRow::entry(row_width, title).extra_height;
                let mut x = 0.;
                let mut y = *height;
                for (i, bounds) in pills {
                    let width = (FontId::body().width(ctx.choices[*i].tag()) + 46.)
                        .ceil()
                        .min(row_width);
                    if x > 0. && x + width > row_width {
                        x = 0.;
                        y += 36.;
                    }
                    *bounds = Rect::from_xywh(x, y, width, 30.);
                    *height = y + 38.;
                    x += width + 6.;
                }
            }
            SettingRow::Detail {
                label,
                folder,
                field,
                layout,
            } => {
                let width = row_width - if folder.is_some() { folder_space } else { 0. };
                *layout = nori_ui::PropertyLayout::measure(
                    &ui.theme,
                    label,
                    &fields[*field],
                    width,
                    if folder.is_some() {
                        0
                    } else {
                        shrimply_nori_components::presentation::INLINE_VALUE_MAX_CHARS
                    },
                );
            }
            _ => {}
        }
    }
    let width = viewport.width();
    body.iter()
        .map(|group| {
            panel_group(ui.theme, ctx.form)
                .layout(&group.rows, |entry| {
                    measure_row(ui, ctx.choices, entry, ctx.appearance, width, ctx.form)
                })
                .map(|(_, range)| range)
                .collect()
        })
        .collect()
}

fn push_row_focus(
    focus_order: &mut Vec<FocusTarget>,
    choices: &[Choice],
    entry: &SettingRow,
    start: f32,
    range: &Range<f32>,
    tab_stop: Option<usize>,
) {
    let full = start + range.start..start + range.end;
    let mut push = |action: Action, span: Range<f32>, stop: bool| {
        focus_order.push(FocusTarget {
            action,
            range: Some(span),
            tab_stop: stop,
        });
    };
    let mut add = |choice: usize| {
        if choices[choice].enabled {
            let radio = matches!(entry, SettingRow::Item { selection: Some((i, true)), .. } if *i == choice);
            push(
                Action::Choice(choice),
                full.clone(),
                !radio || Some(choice) == tab_stop,
            );
        }
    };
    match entry {
        SettingRow::Pair(pair) => {
            for cell in pair.iter() {
                push_row_focus(focus_order, choices, cell, start, range, tab_stop);
            }
        }
        SettingRow::Dimensions { lock, edits, .. } => {
            add(*lock);
            for &i in edits {
                add(i);
            }
        }
        SettingRow::Fields { cells, remove } => {
            for (field, _) in cells {
                push(Action::Field(*field), full.clone(), true);
            }
            push(Action::Choice(*remove), full, true);
        }
        SettingRow::Entry { field, pills, .. } => {
            let end = pills
                .first()
                .map_or(range.end, |(_, rect)| range.start + rect.top());
            push(
                Action::Field(*field),
                start + range.start..start + end,
                true,
            );
            for (i, rect) in pills {
                push(
                    Action::Choice(*i),
                    start + range.start + rect.top()..start + range.start + rect.bottom(),
                    true,
                );
            }
        }
        SettingRow::Detail { field, folder, .. } => {
            if let Some(i) = folder {
                add(*i);
            }
            push(Action::Field(*field), full, true);
        }
        SettingRow::Footer(choice) | SettingRow::Add(choice) => add(*choice),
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
        SettingRow::Spin { edit, steps, .. } => {
            add(*edit);
            for &step in steps {
                add(step);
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
        SettingRow::Artwork(_) | SettingRow::Loading(_) => {}
    }
}

fn group_draft_revision(
    rows: &[SettingRow],
    fields: &[TextField],
    number_edit: Option<&(usize, TextField)>,
) -> Option<u64> {
    number_edit
        .and_then(|(index, entry)| {
            rows.iter()
                .any(|row| {
                    matches!(row, SettingRow::Spin { edit, .. } if index == edit)
                        || matches!(row, SettingRow::Dimensions { edits, .. } if edits.contains(index))
                })
                .then(|| entry.revision())
        })
        .or_else(|| {
            rows.iter()
                .filter_map(|row| match row {
                    SettingRow::Entry { field, .. } | SettingRow::Detail { field, .. } => {
                        Some(fields[*field].revision())
                    }
                    _ => None,
                })
                .max()
        })
}

fn draw_sheet_page(
    dialog: &mut Dialog,
    ui: &mut Ui<'_>,
    bounds: Rect,
    content: Rect,
    edge_insets: [f32; 2],
    appearance: Appearance,
    footer_action: bool,
) {
    let theme = ui.theme;
    let control_height = nori_ui::layout::FormRow::control_height(&theme);
    let panel = dialog.panel.as_mut().expect("settings modal");
    let properties = matches!(panel.category, Page::Properties(_));
    let history = panel.category == Page::Properties("history");
    if let Some(graph) = panel.history_graph() {
        if dialog.focus_order.is_empty() && ui.is_interactive() {
            header_focus(&mut dialog.focus_order, ui, 0);
        }
        history::draw(
            ui,
            content,
            edge_insets,
            graph,
            &dialog.choices,
            &mut dialog.focus_order,
            &mut dialog.scroll,
        );
        return;
    }
    let (page_padding, group_gap, bottom_padding) = if history {
        (4., 12., 16.)
    } else if properties {
        (16., 8., 16.)
    } else {
        (PAGE_VERTICAL_PADDING, GROUP_SPACING, PAGE_VERTICAL_PADDING)
    };
    let choices = &dialog.choices;
    let number_edit = &mut dialog.number_edit;
    let scroll = &mut dialog.scroll;
    let focus_order = &mut dialog.focus_order;
    let reveal = dialog.settings_section.take();
    let form = dialog.creation.is_some();
    let adwaita = theme.style == Style::Adwaita;
    let side_padding = if theme.style == Style::MaterialExpressive {
        24.
    } else if properties || theme.style == Style::LiquidGlass {
        16.
    } else if adwaita {
        let width = nori::adaptive::clamp_size(content.width(), sp(400.), sp(600.));
        (content.width() - width) * 0.5 + 12.
    } else {
        PAGE_SIDE_PADDING
    };
    let view = nori_ui::ScrollView::new(content)
        .padding(vec2(side_padding, 0.0))
        .edge_insets(edge_insets[0], edge_insets[1]);
    let [top, bottom] =
        sheet_scrollbar_insets(view.safe_viewport(), bounds, ui.colors().dialog_radius);
    let view = view.scrollbar_insets(top, bottom);
    let viewport = view.content;
    let heading = FontId::body().semibold();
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
    let ctx = PageCtx {
        choices,
        appearance,
        form,
        control_height,
    };
    if remeasure {
        // Natural sheet height depends on wrapping at the allocated content width.
        if form || panel.category == Page::Export {
            ui.controls.redraw_at(web_time::Instant::now());
        }
        let groups = measure_page(ui, ctx, body, fields, viewport);
        panel.layout = Some(PageLayout {
            width: viewport.width(),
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
        header_focus(focus_order, ui, 0);
    }
    let mut group_heights = ui.scratch.vec();
    let mut height = bottom_padding + page_padding;
    for (index, group) in body.iter().enumerate() {
        if index > 0 {
            height += group_gap;
        }
        let top = height - page_padding;
        if reveal.is_some_and(|(section, _)| section == index) {
            scroll.offset = top;
        }
        let (title, gap) = group_heading(control_height, group, properties || adwaita);
        let heading_height = title + gap;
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
        let start = top + heading_height;
        let mut group_height = heading_height;
        // Search results index the original settings, even when two share a row.
        let mut row_index = 0;
        for (entry, range) in group.rows.iter().zip(&ranges[index]) {
            let next = row_index
                + if matches!(entry, SettingRow::Pair(_)) {
                    2
                } else {
                    1
                };
            if let Some((section, Some(target))) = reveal
                && section == index
                && (row_index..next).contains(&target)
            {
                scroll.offset = start + range.start;
            }
            row_index = next;
            push_row_focus(focus_order, choices, entry, start, range, tab_stop);
            group_height = heading_height + range.end;
        }
        group_heights.push((group_height, title, gap));
        height += group_height;
    }
    scroll.set_extent(height, viewport.height());
    let scroll_offset = super::scroll_offset(ui, scroll);
    let list = Rect::from_min_size(
        viewport.min + vec2(0.0, page_padding - scroll_offset),
        vec2(viewport.width(), height - page_padding - bottom_padding),
    );
    view.scrolled(scroll).clip(ui, |ui, _| {
        // Keep only visible tiles. During entrance/exit the surface is
        // transformed each frame, so record directly into the modal.
        let stable = ui.surface_transform() == panko::Affine2::IDENTITY;
        let mut y = list.top();
        for ((group, ranges), &(group_height, heading_height, heading_gap)) in
            body.iter_mut().zip(ranges).zip(&group_heights)
        {
            let bounds = Rect::from_xywh(list.left(), y, list.width(), group_height);
            y += group_height + group_gap;
            let ink = bounds.outset(Vec2::splat(group_gap / 2.));
            if ink.bottom() <= content.top() || ink.top() >= content.bottom() {
                group.layer = None;
                continue;
            }
            let draft = group_draft_revision(&group.rows, fields, number_edit.as_ref());
            let mut paint = |ui: &mut Ui<'_>, bounds: Rect| {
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
                        [
                            Item::stretch(vec2(0., title.height())),
                            Item::fixed(vec2(width, control_height)),
                        ],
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
                        let button = Button::new(&choice.label, Action::Choice(*index))
                            .disabled(!choice.enabled);
                        if choice.primary {
                            ui.draw(button.style(ButtonStyle::PRIMARY), card);
                        } else {
                            let width = button.preferred_width().min(card.width());
                            ui.draw(
                                button,
                                Rect::from_center_size(card.center(), vec2(width, card.height())),
                            );
                        }
                        return;
                    }
                    [SettingRow::Artwork(bitmap)] => {
                        ui.draw(nori_ui::Image(bitmap), card);
                        return;
                    }
                    _ => {}
                }
                panel_group(theme, form).show_layout(
                    ui,
                    card,
                    group.rows.iter().zip(ranges.iter().cloned()),
                    |ui, entry, slot| draw_row(ui, ctx, entry, slot, fields, number_edit.as_mut()),
                );
            };
            let inset = Vec2::splat(-group_gap / 2.);
            if stable && let Some(mount) = ui.controls.mount() {
                let layer = group.layer.get_or_insert_with(|| mount.layer());
                let props = (appearance, draft);
                // Editable rows need window coordinates for selection and IME placement.
                // Crop tall groups to the viewport.
                if draft.is_some() || ink.height() > viewport.height() {
                    layer.draw(ui, ink, &props, |ui, ink| paint(ui, ink.outset(inset)));
                } else {
                    layer.draw_local(ui, ink, &props, |ui, ink| paint(ui, ink.outset(inset)));
                }
            } else {
                group.layer = None;
                paint(ui, bounds);
            }
        }
    });
    ui.draw(nori_ui::scroll_effect::Undershoot(scroll), content);
    if !ui.is_interactive() {
        focus_order.truncate(retained);
    }
    view.paint_overlay(ui, scroll);
}

fn form_label<'a>(ui: &Ui<'_>, title: &'a str, form: bool) -> Label<'a> {
    let label = Label::new(title);
    if form {
        label.color(ui.foreground().alpha_multiply(FORM_LABEL_OPACITY))
    } else {
        label
    }
}

fn draw_row(
    ui: &mut Ui<'_>,
    ctx: PageCtx<'_>,
    entry: &SettingRow,
    slot: Rect,
    fields: &mut [TextField],
    number_edit: Option<&mut (usize, TextField)>,
) {
    let PageCtx {
        choices,
        appearance,
        form,
        control_height,
    } = ctx;
    match entry {
        SettingRow::Pair(pair) => {
            let slots = if slot.width() < sp(PAIR_MIN_WIDTH) {
                column(slot, 0., [Item::stretch(vec2(slot.width(), 0.)); 2])
            } else {
                row(slot, 0., [Item::stretch(vec2(0., slot.height())); 2])
            };
            for (cell, bounds) in pair.iter().zip(slots) {
                draw_row(ui, ctx, cell, bounds, fields, None);
            }
        }
        SettingRow::Fields { cells, remove } => {
            let mut items = ui.scratch.vec();
            for _ in cells {
                items.push(Item::stretch(vec2(0., control_height)));
            }
            items.push(Item::square(ICON_TARGET));
            let slots = nori_ui::layout::aligned_row(row_content(slot), 6., Justify::Start, &items);
            for ((field, label), bounds) in cells.iter().zip(&slots) {
                nori_ui::TextField::new(&mut fields[*field])
                    .placeholder(label)
                    .show(
                        ui,
                        *bounds,
                        Action::Field(*field),
                        label,
                        nori_ui::Role::TextInput,
                    );
            }
            let label = &choices[*remove].label;
            ui.draw(
                Button::new(label, Action::Choice(*remove))
                    .tooltip(label)
                    .radius(Radius::Full)
                    .child(Icon::new("list-remove-symbolic")),
                slots[cells.len()],
            );
        }
        SettingRow::Entry {
            field,
            title,
            add,
            pills,
            ..
        } => {
            let area = area_for(slot, form);
            let base = field_height(control_height, form);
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
                        painter.text_ellipsized(text, tag, FontId::body(), color);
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
            let area = area_for(slot, form);
            let locked = choices[*lock].selected;
            let [label, field] = split.slots(Rect::from_center_size(
                area.center(),
                vec2(area.width(), control_height + split.extra_height),
            ));
            ui.draw(form_label(ui, title, form), label);
            let targets = super::controls::number_fields(
                ui,
                field,
                edits.len(),
                Some((Action::Choice(*lock), locked)),
                true,
            );
            let mut draft = number_edit;
            for ((axis, &i), target) in edits.iter().enumerate().zip(targets) {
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
        SettingRow::Detail {
            label,
            field,
            folder,
            layout,
        } => {
            let mut area = row_content(slot);
            if let Some(i) = folder {
                let action = Action::Choice(*i);
                let button = Rect::from_center_size(
                    vec2(area.right() - control_height * 0.5, area.center().y),
                    Vec2::splat(control_height),
                );
                area.max.x -= control_height + 8.;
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
        }
        SettingRow::Loading(title) => {
            let [label, indicator] = row(
                row_content(slot),
                8.,
                [Item::stretch(slot.size()), Item::square(20.)],
            );
            ui.draw(Label::new(title), label);
            ui.draw(nori_ui::Spinner::default(), indicator);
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
        }
        SettingRow::Setting {
            title,
            subtitle,
            controls,
        } => {
            if let Some(pref) = preference(ui, choices, controls, appearance, form, title, subtitle)
            {
                pref.draw(ui, slot);
                return;
            }
            let draw = |ui: &mut Ui<'_>| {
                draw_controls(ui, choices, controls, slot, title, subtitle);
            };
            match controls.as_slice() {
                [RowControl::Toggle { choice, checked }] => {
                    let option = &choices[*choice];
                    nori_ui::Switch::new(title, Action::Choice(*choice))
                        .checked(*checked)
                        .disabled(!option.enabled)
                        .show_row(ui, slot, subtitle);
                }
                [RowControl::Button { choice, .. }] => {
                    ui.with_activation_area(Action::Choice(*choice), slot, draw);
                }
                _ => draw(ui),
            }
        }
        SettingRow::Footer(_) | SettingRow::Artwork(_) => {
            unreachable!("standalone group row")
        }
    }
}

enum Preference<'a> {
    Font(nori_ui::ValueRow<'a, Action, Icon<'a>>),
    Color(nori_ui::ValueRow<'a, Action, shrimply_nori_components::color_picker::Swatch>),
    Combo(nori_ui::ComboRow<'a, Action>),
}

impl Preference<'_> {
    fn preferred_height(self, theme: &Theme, width: f32) -> f32 {
        match self {
            Self::Combo(row) => row.preferred_height(theme, width),
            Self::Color(row) => row.preferred_height(width),
            Self::Font(row) => row.preferred_height(width),
        }
    }

    fn draw(self, ui: &mut Ui<'_>, slot: Rect) {
        match self {
            Self::Font(row) => ui.draw(row, slot),
            Self::Color(row) => ui.draw(row, slot),
            Self::Combo(row) => ui.draw(row, slot),
        }
    }
}

fn preference<'a>(
    ui: &Ui<'a>,
    choices: &'a [Choice],
    controls: &[RowControl],
    appearance: Appearance,
    form: bool,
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
                shrimply_nori_components::color_picker::color_row(title, value, action, color)
                    .subtitle(subtitle)
                    .disabled(!option.enabled),
            ));
        }
        if option.combo() {
            let row = nori_ui::ComboRow::new(title, value, action)
                .subtitle(subtitle)
                .disabled(!option.enabled);
            return Some(Preference::Combo(if form {
                row.expanded().label_opacity(FORM_LABEL_OPACITY)
            } else {
                row
            }));
        }
    }
    None
}

fn control_slots(
    ui: &Ui<'_>,
    choices: &[Choice],
    controls: &[RowControl],
    slot: Rect,
    buttons_only: bool,
) -> Vec<Rect> {
    const GAP: f32 = 6.;
    let content = row_content(slot);
    let font = FontId::body();
    let mut items = ui.scratch.vec();
    items.push(Item::stretch(vec2(0.0, content.height())));
    let columns = controls.len().max(1) as f32;
    let available = if buttons_only {
        (content.width() - GAP * columns).max(0.)
    } else {
        (content.width() * 0.58).max(ICON_TARGET)
    };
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
    nori_ui::layout::aligned_row(content, GAP, Justify::Start, &items)
}

fn draw_controls(
    ui: &mut Ui<'_>,
    choices: &[Choice],
    controls: &[RowControl],
    slot: Rect,
    title: &str,
    subtitle: &str,
) {
    let slots = control_slots(
        ui,
        choices,
        controls,
        slot,
        title.is_empty() && subtitle.is_empty(),
    );
    Label::new(title)
        .subtitle(subtitle)
        .paint_row(&ui.painter, slots[0], ui.foreground());
    for (control, bounds) in controls.iter().zip(slots[1..].iter().copied()) {
        match control {
            RowControl::Font { .. } => unreachable!("standalone font selector"),
            RowControl::Value(value) => ui.draw(Label::new(value), bounds),
            RowControl::Toggle { choice, checked } => {
                let option = &choices[*choice];
                ui.draw(
                    nori_ui::Switch::new(&option.label, Action::Choice(*choice))
                        .checked(*checked)
                        .disabled(!option.enabled),
                    bounds,
                );
            }
            RowControl::Button { choice, icon, .. } => {
                let option = &choices[*choice];
                let button = Button::new(&option.label, Action::Choice(*choice))
                    .style(if option.primary {
                        ButtonStyle::PRIMARY
                    } else {
                        ButtonStyle::SURFACE
                    })
                    .disabled(!option.enabled);
                if bounds.width() <= ICON_TARGET && !icon.is_empty() {
                    ui.draw(button.radius(Radius::Full).child(Icon::new(icon)), bounds);
                } else if icon.is_empty() {
                    ui.draw(button, bounds);
                } else {
                    ui.draw(button.trailing(Icon::new(icon)), bounds);
                }
            }
        }
    }
}
