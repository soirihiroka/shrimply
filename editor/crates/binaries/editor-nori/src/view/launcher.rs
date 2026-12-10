use super::*;
use crate::app::LauncherScreen;
use nori_ui::text_entry::EntryStyle;
use nori_ui::{
    ButtonColor, ButtonVariant, Label, ListItem, Theme as _,
    layout::{Item, row},
};
use shrimply_cross_ui_core::launcher;
use std::sync::LazyLock;

mod layout;

use layout::{ACTION_SIZE, CARD_GAP, TOOL_GAP};
pub use layout::{Layout, PROJECT_ROW, SOURCE_ROW};

pub(super) struct Context {
    pub layout: Layout,
    pub title: Rect,
}

impl View for LauncherScreen {
    type Context<'a> = Context;

    fn draw(&mut self, ui: &mut Ui<'_>, Context { layout, title }: Context) {
        let Self {
            model,
            projects: scroll,
            sources: source_scroll,
            search,
            refreshing,
            ..
        } = self;
        let colors = ui.theme.colors;
        let sidebar = layout.sidebar;
        ui.painter.rect_filled(sidebar, 0.0, colors.sidebar_bg);
        ui.painter.line_segment(
            [vec2(sidebar.right(), 0.0), sidebar.max],
            Stroke::new(1.0, colors.sidebar_border),
        );
        static LOGO: LazyLock<ika::svg::Svg> = LazyLock::new(|| {
            ika::svg::Svg::parse(
                ika::icons::svg("dev.shrimply.Shrimply")
                    .expect("bundled Shrimply logo")
                    .as_bytes(),
            )
            .expect("valid Shrimply logo")
        });
        LOGO.draw(ui.painter.canvas(), ika_rect(layout.logo), 1.0)
            .expect("draw Shrimply logo");
        if !layout.compact {
            static VERSION: LazyLock<String> = LazyLock::new(launcher::version);
            ui.draw(
                Label::new("Shrimply")
                    .subtitle(&VERSION)
                    .font(FontId::proportional(18.0).semibold())
                    .color(colors.sidebar_fg),
                layout.identity_labels,
            );
        }
        if layout.compact {
            icon_button(
                ui,
                layout.source_picker,
                "Project Sources",
                "view-grid-symbolic",
                Action::Sources,
                ButtonStyle::TEXT,
            );
        } else {
            let mut cells = source_scroll
                .cells(
                    layout.sources,
                    model.sources().count(),
                    SOURCE_ROW,
                    2.0,
                    0.0,
                )
                .peekable();
            let first = cells.peek().map_or(0, |(index, _)| *index);
            for ((index, source_row), filter) in cells.zip(model.sources().skip(first)) {
                let bounds = Rect::from_min_max(
                    source_row.min.max(layout.sources.min),
                    source_row.max.min(layout.sources.max),
                );
                if bounds.height() <= 0.0 {
                    continue;
                }
                Button::new(&filter.name, Action::Source(index))
                    .selected(model.source() == filter.url)
                    .draw_with(ui, bounds, |painter, _, _| {
                        let inner = source_row.outset(vec2(-MARGIN, 0.0));
                        let [symbol, label] = row(
                            inner,
                            TOOL_GAP,
                            [
                                Item::square(ICON_SIZE),
                                Item::stretch(vec2(0.0, inner.height())),
                            ],
                        );
                        icon(
                            painter,
                            filter.icon,
                            symbol.center(),
                            symbol.width(),
                            colors.sidebar_fg,
                        );
                        painter.system_text_ellipsized(
                            label,
                            &filter.name,
                            FontId::proportional(14.0),
                            colors.sidebar_fg,
                        );
                    });
            }
        }
        icon_button(
            ui,
            layout.settings,
            "Settings",
            "applications-system-symbolic",
            Action::Settings,
            ButtonStyle::TEXT,
        );

        let font = FontId::proportional(15.0).semibold();
        let preferred_center = layout.projects.center().x;
        let half = font.width("Projects").min(title.width()) * 0.5;
        let center = preferred_center
            .max(title.left() + half)
            .min(title.right() - half);
        ui.painter.with_clip_rect(title).text(
            vec2(center, title.center().y),
            Align2::CENTER_CENTER,
            "Projects",
            font,
            colors.window_fg,
        );

        let list = layout.projects;
        let field = layout.search;
        let has_text = !search.text().is_empty();
        let foreground = colors.window_fg;
        let dim = foreground.alpha_multiply(0.65);
        let focused = ui.controls.focused() == Some(Action::Search);
        let field_bg = if ui.theme.style == shrimply_components_nori::theme::Style::Adwaita {
            foreground.alpha_multiply(0.10)
        } else {
            colors.card_bg
        };
        let field_radius = (ui.theme.radius * 2.0 / 3.0).min(ACTION_SIZE * 0.5);
        ui.painter.rect_filled(field, field_radius, field_bg);
        if !focused && ui.theme.bordered_surfaces {
            ui.painter.rect_stroke(
                field,
                field_radius,
                Stroke::new(1.0, colors.headerbar_border),
                StrokeKind::Inside,
            );
        }
        Button::new("Search Projects", Action::Search).draw_with(ui, field, |painter, _, _| {
            icon(
                painter,
                "system-search-symbolic",
                layout.search_icon.center(),
                ICON_SIZE,
                dim,
            );
            search.draw(
                painter,
                layout.search_text,
                EntryStyle {
                    placeholder: "Search Projects",
                    focused,
                    foreground,
                    selection_bg: colors.accent_bg,
                    selection_fg: colors.accent_fg,
                },
            );
        });
        if has_text {
            icon_button(
                ui,
                layout.clear_search,
                "Clear Search",
                "edit-clear-symbolic",
                Action::ClearSearch,
                ButtonStyle::TEXT,
            );
        }
        ui.draw(
            IconButton::new(
                "list-add-symbolic",
                Button::new("Create Project", Action::NewProject)
                    .variant(ButtonVariant::Contained)
                    .color(ButtonColor::Primary),
            ),
            layout.create,
        );
        icon_button(
            ui,
            layout.open,
            "Open Project",
            "document-open-symbolic",
            Action::OpenProject,
            ButtonStyle::SURFACE,
        );

        let canvas = ui.painter.canvas();
        canvas.save();
        canvas.clip_rect(ika_rect(list), Corners::Round(0.0));
        let count = model.project_count();
        let behavior = ui.theme.scroll_behavior();
        scroll.set_scroll_behavior(behavior);
        ui.controls.animating |= scroll.advance_overscroll();
        let pull = scroll.pull_progress();
        let overscroll = scroll.overscroll();
        let pull_space = if behavior.displace_content {
            if *refreshing {
                SOURCE_ROW
            } else {
                overscroll * SOURCE_ROW / behavior.refresh_threshold.max(1.0)
            }
        } else {
            0.0
        };
        if pull == 0.0 && !*refreshing && count == 0 {
            ui.painter.text(
                list.center(),
                Align2::CENTER_CENTER,
                if search.text().is_empty() {
                    "No Projects"
                } else {
                    "No Matching Projects"
                },
                FontId::proportional(14.0),
                foreground,
            );
        }
        for (index, card) in scroll.cells(list, count, PROJECT_ROW, CARD_GAP, pull_space) {
            let project = model.project(index).expect("visible project");
            let subtitle = launcher::project_subtitle(project);
            ui.draw(
                ListItem::new(&project.name, Action::Project(index))
                    .subtitle(&subtitle)
                    .start_icon(if project.remote.is_some() {
                        "folder-remote-symbolic"
                    } else {
                        "folder-symbolic"
                    })
                    .trailing(IconButton::new(
                        "view-more-symbolic",
                        Button::new("Project Options", Action::ProjectOptions(index)),
                    ))
                    .clip_to(list),
                card,
            );
        }
        if overscroll != 0.0 || *refreshing {
            ui.draw(
                nori_ui::ScrollViewEffects::new(nori_ui::theme::ScrollEffect {
                    overscroll,
                    pull_progress: pull,
                    refreshing: *refreshing,
                }),
                list,
            );
        }
        canvas.restore();
    }
}
