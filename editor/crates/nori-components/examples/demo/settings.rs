use super::*;
use nori::split::Split;

type Ui<'a> = Frame<'a, Action, ResolvedTheme>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Page {
    Appearance,
    Dividers,
    Colors,
    Controls,
    Overlays,
    List,
}

use Page::*;

const PAGES: &[(Page, &str, &str, Color)] = &[
    (
        Appearance,
        "Appearance",
        "appearance-symbolic",
        Color::PURPLE3,
    ),
    (
        Dividers,
        "Dividers",
        "sidebar-show-symbolic",
        Color::ORANGE3,
    ),
    (
        Colors,
        "Theme color",
        "applications-graphics-symbolic",
        Color::BLUE3,
    ),
    (Controls, "Controls", "sliders-symbolic", Color::GREEN3),
    (
        Overlays,
        "Menus and dialogs",
        "layers-symbolic",
        Color::RED3,
    ),
    (List, "Project list", "view-list-symbolic", Color::YELLOW3),
];

#[derive(Default)]
pub(super) struct Settings {
    pub history: Vec<(Option<Page>, f32)>,
    visited: std::collections::HashSet<Option<Page>>,
    preparing: Option<std::sync::mpsc::Receiver<nori_components::canvas::PreparedText>>,
    pub page: Option<Page>,
    pub accent: Option<Color<u8>>,
    pub system_accent: Option<Color<u8>>,
    pub material: Option<[panko::perceptual::material::Expressive; 2]>,
    pub split: Option<(Split, Rect)>,
    pub sidebar_width: Option<f32>,
    fraction: Option<f32>,
}

#[derive(Clone, Copy)]
pub(super) struct Values {
    pub page: Option<Page>,
    pub dark: bool,
    pub spin: i32,
    pub enabled: bool,
    pub slider: f32,
    pub scrub: f32,
    pub playing: bool,
    pub checked: bool,
    pub combo: usize,
    pub grip: f32,
    pub caption_inset: f32,
    pub wide: bool,
}

impl Settings {
    pub fn back_action(&self, page: Option<Page>, wide: bool) -> Action {
        if page.is_some()
            && (!wide
                || self
                    .history
                    .last()
                    .is_some_and(|(parent, _)| parent.is_some()))
        {
            Action::Page(None)
        } else {
            Action::SelectSection(Section::All)
        }
    }

    // The outgoing fade gives the destination a head start on text shaping.
    // Never wait for the worker on the frame thread.
    pub fn prepare(
        &mut self,
        theme: ResolvedTheme,
        size: Vec2,
        scale: f32,
        values: Values,
        query: &str,
    ) {
        if let Some(task) = &self.preparing {
            match task.try_recv() {
                Ok(text) => text.install(),
                Err(std::sync::mpsc::TryRecvError::Empty) => return,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    panic!("page preparation failed")
                }
            }
            self.preparing = None;
        }
        if self.visited.insert(values.page) {
            let query = query.to_owned();
            let accent = self.seed(theme);
            let (send, receive) = std::sync::mpsc::channel();
            self.preparing = Some(receive);
            std::thread::spawn(move || {
                let mut settings = Settings {
                    accent: Some(accent),
                    ..Default::default()
                };
                let text = Frame::prepare_text(theme, size, scale, |ui, bounds| {
                    settings.draw(
                        ui,
                        bounds,
                        &mut VirtualList::default(),
                        values,
                        &mut TextEntry::new(query),
                    );
                });
                let _ = send.send(text);
            });
        }
    }

    fn seed(&self, theme: ResolvedTheme) -> Color<u8> {
        self.accent.or(self.system_accent).unwrap_or_else(|| {
            if theme.style == Style::MaterialExpressive {
                panko::perceptual::material::Expressive::DEFAULT_SEED
            } else {
                Color::from_srgba(theme.colors.accent_bg.to_array())
            }
        })
    }
    pub fn set_channel(&mut self, index: usize, value: f32, theme: ResolvedTheme) {
        let mut color = self.seed(theme).to_array();
        color[index] = (value * f32::from(u8::MAX)).round() as u8;
        self.accent = Some(color.into());
    }
    pub fn drag(&mut self, drag: &nori::split::Drag, point: Vec2) {
        if let Some((split, _)) = &self.split {
            let bounds = split.bounds();
            let width = split.axis.available(bounds);
            if width > 0. {
                self.fraction = Some((drag.position(bounds, point) / width).clamp(0., 1.));
            }
        }
    }

    pub fn index(
        ui: &mut Ui<'_>,
        bounds: Rect,
        scroll: &mut VirtualList,
        selected: Option<Page>,
        search: &mut TextEntry,
    ) {
        let sheet = ui.theme.sheet_style();
        let glass = ui.theme.header_style().glass_actions;
        let inset = ui.theme.header_style().inset;
        let field = Rect::from_xywh(
            bounds.left() + inset,
            bounds.top() + inset,
            bounds.width() - 2. * inset,
            sheet.sidebar_search.unwrap_or(sheet.control_height),
        );
        let top = field.bottom() + inset;
        let view = if glass {
            ScrollView::sidebar(bounds, top - bounds.top(), 0.)
        } else {
            ScrollView::new(Rect::from_min_max(vec2(bounds.left(), top), bounds.max))
        }
        .padding(vec2(inset, 0.));
        scroll.bounce_when_short = glass;
        let (row, gap) = Sheet::sidebar_row(&ui.theme);
        let group = if sheet.grouped_sidebar {
            RowGroup::new(&ui.theme)
        } else {
            RowGroup::spaced(gap)
        };
        let query = search.text().trim().to_lowercase();
        let mut pages = ui.scratch.vec();
        pages.extend(
            PAGES
                .iter()
                .filter(|item| query.is_empty() || item.1.to_lowercase().contains(&query)),
        );
        let height = group.extent(pages.len(), row);
        view.show(ui, scroll, height, |ui, area, offset| {
            if pages.is_empty() {
                ui.draw(Label::new("No matching settings"), area);
                return;
            }
            let list = Rect::from_xywh(area.left(), area.top() - offset, area.width(), height);
            group.show(
                ui,
                list,
                &pages,
                |_| row,
                |ui, &&(page, title, icon, accent), slot| {
                    let action = if selected.is_some() {
                        Action::Category(page)
                    } else {
                        Action::Page(Some(page))
                    };
                    ui.draw(
                        SidebarItem::new(title, action, icon)
                            .selected(selected == Some(page))
                            .grouped(sheet.grouped_sidebar)
                            .accent(Color::from_srgba(accent.to_array())),
                        slot,
                    );
                },
            );
        });
        TextField::new(search)
            .placeholder(if glass { "Search" } else { "Search settings" })
            .show_search(
                ui,
                field,
                Action::Search,
                Action::ClearSearch,
                "Search settings",
            );
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui<'_>,
        bounds: Rect,
        scroll: &mut VirtualList,
        values: Values,
        search: &mut TextEntry,
    ) {
        let sheet = ui.theme.sheet_style();
        let colors = ui.colors();
        let header = ui.theme.header_style().height;
        let row = sheet.row_height;
        let gap = (sheet.two_line_height - row).max(ui.theme.row_group_style().gap);
        let inset = gap.min(row / 4.);
        let title = values
            .page
            .and_then(|p| PAGES.iter().find(|item| item.0 == p))
            .map_or("Settings", |item| item.1);
        let mut bar = Rect::from_min_size(bounds.min, vec2(bounds.width(), header));
        bar.min.x += values.caption_inset;
        let action = self.back_action(values.page, values.wide);
        let body = Rect::from_min_max(vec2(bounds.left(), bar.bottom()), bounds.max);
        let group = RowGroup::new(&ui.theme);
        let view = if ui.theme.header_style().glass_actions {
            ScrollView::new(bounds).edge_insets(header, 0.)
        } else {
            ScrollView::new(body)
        }
        .padding(Vec2::splat(inset));
        match values.page {
            None => Self::index(ui, body, scroll, None, search),
            Some(Dividers) => {
                let height = view.content.height().max(row * 5.);
                view.show(ui, scroll, height, |ui, area, offset| {
                    let top = area.top() - offset;
                    let caption = Rect::from_xywh(area.left(), top, area.width(), row);
                    ui.draw(Label::new("Horizontal divider"), caption);
                    ui.divider(
                        Rect::from_xywh(area.left(), caption.bottom(), area.width(), 1.),
                        false,
                    );
                    ui.draw(
                        Label::new("Drag to resize"),
                        caption.translated(vec2(0., row)),
                    );
                    let region = Rect::from_xywh(
                        area.left(),
                        top + row * 2.,
                        area.width(),
                        height - row * 2.,
                    );
                    let split = Split::new(
                        Axis::Horizontal,
                        region,
                        region.width() * self.fraction.unwrap_or(0.5),
                        [row; 2],
                    );
                    ui.with_rounded_clip(region, colors.corner_radius, |ui| {
                        for (pane, fill, ink) in [
                            (
                                split.leading,
                                colors.primary_container,
                                colors.on_primary_container,
                            ),
                            (split.trailing, colors.list_surface, colors.on_list_surface),
                        ] {
                            ui.painter.rect_filled(pane, 0., fill);
                            let percent = format!("{:.0}%", 100. * pane.width() / region.width());
                            let font = FontId::body().semibold();
                            Label::new(&percent).font(font).paint_row(
                                &ui.painter,
                                Rect::from_center_size(
                                    pane.center(),
                                    vec2(font.width(&percent).ceil(), row),
                                ),
                                ink,
                            );
                        }
                    });
                    let handle = ui.resize_handle_progress(&split, values.grip);
                    if ui.is_interactive() {
                        self.split = Some((split, ui.hit_bounds(handle)));
                    }
                });
            }
            Some(List) => {
                let stride = sheet.two_line_height + inset;
                let count = SEARCH_PRESETS.len();
                view.show(ui, scroll, stride * count as f32, |ui, area, offset| {
                    for i in 0..count {
                        let slot = Rect::from_xywh(
                            area.left(),
                            area.top() + i as f32 * stride - offset,
                            area.width(),
                            sheet.two_line_height,
                        );
                        if slot.bottom() > area.top() && slot.top() < area.bottom() {
                            draw_project_card(ui, i, slot);
                        }
                    }
                });
            }
            Some(page) => {
                let actions = [
                    ("Menu", Action::OverlayPopupMenu),
                    ("Search presets", Action::OpenSearchDropdown),
                    ("Alert", Action::OpenAlert),
                    ("Delete confirmation", Action::OpenDestructiveAlert),
                    ("Settings sheet", Action::OpenSheet),
                ];
                const ROWS: &[usize] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
                let rows = match page {
                    Appearance => ROWS,
                    Controls => &ROWS[3..],
                    Colors => &ROWS[..4],
                    Overlays => &ROWS[..actions.len()],
                    _ => unreachable!(),
                };
                let height = group.extent(rows.len(), sheet.two_line_height);
                view.show(ui, scroll, height, |ui, area, offset| {
                    let list =
                        Rect::from_xywh(area.left(), area.top() - offset, area.width(), height);
                    group.show(
                        ui,
                        list,
                        rows,
                        |_| sheet.two_line_height,
                        |ui, &index, slot| {
                            let inner = inset_row(slot);
                            if page == Overlays {
                                let (name, action) = actions[index];
                                ui.draw(
                                    Button::new(name, action).style(ButtonStyle::SURFACE),
                                    inner,
                                );
                            } else if page == Colors {
                                let color = self.seed(ui.theme);
                                if index == 0 {
                                    let hex =
                                        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b);
                                    ui.painter.rect_filled(
                                        Rect::from_min_size(inner.min, vec2(row, inner.height())),
                                        colors.corner_radius,
                                        Color::from(color),
                                    );
                                    ui.draw(
                                        Label::new(&hex),
                                        Rect::from_min_max(
                                            inner.min + vec2(row + inset, 0.),
                                            inner.max,
                                        ),
                                    );
                                } else {
                                    let channel = index - 1;
                                    let label = ["Red", "Green", "Blue"][channel];
                                    ui.draw(
                                        Label::new(label),
                                        Rect::from_min_size(inner.min, vec2(row, inner.height())),
                                    );
                                    ui.draw(
                                        Scale::new(
                                            label,
                                            Action::Channel(channel),
                                            f32::from(color.to_array()[channel])
                                                / f32::from(u8::MAX),
                                        ),
                                        Rect::from_min_max(
                                            inner.min + vec2(row + inset, 0.),
                                            inner.max,
                                        ),
                                    );
                                }
                            } else {
                                match index {
                                    0 => Switch::new("Dark appearance", Action::DarkMode)
                                        .checked(values.dark)
                                        .show_row(ui, slot, ""),
                                    1 => ui.draw(
                                        ValueRow::new(
                                            "Theme color",
                                            "",
                                            Action::Page(Some(Colors)),
                                            Icon::new("preferences-color-symbolic"),
                                        ),
                                        slot,
                                    ),
                                    2 => theme_switch(ui, inner, ui.theme.style),
                                    3 => ui.draw(
                                        SpinRow {
                                            title: "Font size",
                                            subtitle: "",
                                            value: &values.spin.to_string(),
                                            draft: None,
                                            edit: Action::SpinEdit,
                                            steps: [
                                                (Action::SpinDec, "Decrease", values.spin > 8),
                                                (Action::SpinInc, "Increase", values.spin < 96),
                                            ],
                                            disabled: false,
                                        },
                                        slot,
                                    ),
                                    4 => Switch::new("Preview", Action::SwitchOne)
                                        .checked(values.enabled)
                                        .show_row(ui, slot, ""),
                                    5 => ui.draw(
                                        ComboRow::new(
                                            "Contrast",
                                            COMBO_OPTIONS[values.combo],
                                            Action::Combo,
                                        ),
                                        slot,
                                    ),
                                    6 => ui.draw(
                                        Scale::new("Progress", Action::SliderMain, values.slider),
                                        inner,
                                    ),
                                    7 => ui.draw(
                                        Button::new("Export", Action::ExportProgress)
                                            .progress(Progress::Fraction(values.slider)),
                                        inner,
                                    ),
                                    8 => ui.draw(
                                        CheckButton::new("Snap to grid", Action::CheckOne)
                                            .checked(values.checked)
                                            .labeled(),
                                        inner,
                                    ),
                                    9 => draw_transport_group(
                                        ui,
                                        Rect::from_center_size(
                                            inner.center(),
                                            WindowHeader::action_group_size(3),
                                        ),
                                        values.playing,
                                        [Action::StepBack, Action::PlayPause, Action::StepForward],
                                    ),
                                    10 => ui.draw(
                                        Scale::new("Playback", Action::BottomScrub, values.scrub),
                                        inner,
                                    ),
                                    _ => ui.draw(
                                        Button::new("Open sheet", Action::OpenSheet)
                                            .style(ButtonStyle::PRIMARY),
                                        inner,
                                    ),
                                }
                            }
                        },
                    );
                });
            }
        }
        Sheet::draw_back(ui, bar.min + Vec2::splat(header / 2.), action);
        bar.min.x += header;
        Sheet::leading_title(ui, bar, title, colors.background);
    }
}
