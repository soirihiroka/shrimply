use super::*;
use crate::app::{LauncherScreen, ProjectRow, SourceRow, TextField};
use nori::virtual_list::VirtualList;
use nori_ui::{
    ButtonColor, ButtonVariant, Label, ListItem, Theme as _,
    layout::{Item, row},
};
use shrimply_cross_ui_core::launcher;
use std::sync::LazyLock;

mod layout;

use layout::{CARD_GAP, TOOL_GAP};
pub use layout::{Layout, PROJECT_ROW, SOURCE_ROW};

pub(super) struct Context {
    pub layout: Layout,
    pub title: Rect,
}

pub(super) fn draw(
    ui: &mut Ui<'_>,
    screen: &mut LauncherScreen,
    Context { layout, title }: Context,
) {
    let LauncherScreen {
        project_rows,
        source_rows,
        projects,
        sources,
        search,
        refresh_indicator,
        toolbar_layer,
        sidebar_layer,
        project_layer,
        ..
    } = screen;
    let style = ui.theme.style;
    sidebar_layer.draw(
        ui,
        layout.sidebar,
        (style, layout.logo, sources.offset()),
        |ui, _| source_rows.with(|rows| sidebar(ui, layout, sources, rows)),
    );
    let area = Rect::from_min_max(
        title.min.min(layout.search.min),
        title.max.max(layout.open.max),
    );
    toolbar_layer.draw(ui, area, (style, title, search.revision()), |ui, _| {
        toolbar(ui, layout, title, search);
    });
    projects.set_scroll_behavior(ui.theme.scroll_behavior());
    ui.controls.animating |= projects.advance_overscroll();
    let empty = search.text().is_empty();
    project_layer.draw(
        ui,
        layout.projects,
        (style, projects.offset(), projects.overscroll(), empty),
        |ui, bounds| {
            project_rows.with(|rows| {
                project_list(ui, bounds, projects, rows, empty, refresh_indicator.get())
            })
        },
    );
}

pub(super) fn logo(ui: &Ui<'_>, bounds: Rect) {
    static LOGO: LazyLock<ika::svg::Svg> = LazyLock::new(|| {
        ika::svg::Svg::parse(
            ika::icons::svg("dev.shrimply.Shrimply")
                .expect("bundled Shrimply logo")
                .as_bytes(),
        )
        .expect("valid Shrimply logo")
    });
    LOGO.draw(ui.painter.canvas(), ika_rect(bounds), 1.0)
        .expect("draw Shrimply logo");
}

fn sidebar(
    ui: &mut Ui<'_>,
    layout: Layout,
    source_scroll: &mut VirtualList,
    sources: &[SourceRow],
) {
    let colors = ui.theme.colors;
    logo(ui, layout.logo);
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
        ui.draw(
            Button::new("Project Sources", Action::Sources)
                .style(ButtonStyle::TEXT)
                .child(Icon::new("view-grid-symbolic")),
            layout.source_picker,
        );
    } else {
        let cells = source_scroll.cells(layout.sources, sources.len(), SOURCE_ROW, 2.0, 0.0);
        for (index, source_row) in cells {
            let filter = &sources[index];
            let bounds = Rect::from_min_max(
                source_row.min.max(layout.sources.min),
                source_row.max.min(layout.sources.max),
            );
            if bounds.height() <= 0.0 {
                continue;
            }
            Button::new(&filter.name, Action::Source(index))
                .selected(filter.selected)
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
    ui.draw(
        Button::new("Settings", Action::Settings)
            .style(ButtonStyle::TEXT)
            .child(Icon::new("applications-system-symbolic")),
        layout.settings,
    );
}

fn toolbar(ui: &mut Ui<'_>, layout: Layout, title: Rect, search: &mut TextField) {
    let colors = ui.theme.colors;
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

    let field = layout.search;
    nori_ui::TextField::new(search)
        .placeholder("Search Projects")
        .show_search(
            ui,
            field,
            Action::Search,
            Action::ClearSearch,
            "Search Projects",
        );
    ui.draw(
        Button::new("Create Project", Action::NewProject)
            .radius(nori_ui::button::Radius::Full)
            .variant(ButtonVariant::Contained)
            .color(ButtonColor::Primary)
            .child(Icon::new("list-add-symbolic")),
        layout.create,
    );
    ui.draw(
        Button::new("Open Project", Action::OpenProject)
            .radius(nori_ui::button::Radius::Full)
            .style(ButtonStyle::SURFACE)
            .child(Icon::new("document-open-symbolic")),
        layout.open,
    );
}

fn project_list(
    ui: &mut Ui<'_>,
    list: Rect,
    scroll: &mut VirtualList,
    projects: &[ProjectRow],
    search_empty: bool,
    refreshing: bool,
) {
    let count = projects.len();
    let behavior = ui.theme.scroll_behavior();
    let pull = scroll.pull_progress();
    let overscroll = scroll.overscroll();
    let pull_space = if behavior.displace_content {
        if refreshing {
            SOURCE_ROW
        } else {
            overscroll * SOURCE_ROW / behavior.refresh_threshold.max(1.0)
        }
    } else {
        0.0
    };
    if pull == 0.0 && !refreshing && count == 0 {
        ui.painter.text(
            list.center(),
            Align2::CENTER_CENTER,
            if search_empty {
                "No Projects"
            } else {
                "No Matching Projects"
            },
            FontId::proportional(14.0),
            ui.theme.colors.window_fg,
        );
    }
    for (index, card) in scroll.cells(list, count, PROJECT_ROW, CARD_GAP, pull_space) {
        let project = &projects[index];
        ui.draw(
            ListItem::new(&project.title, Action::Project(index))
                .subtitle(&project.subtitle)
                .leading(Icon::new(project.icon))
                .trailing(
                    Button::new("Project Options", Action::ProjectOptions(index))
                        .child(Icon::new("view-more-symbolic")),
                )
                .clip_to(list),
            card,
        );
    }
    if overscroll != 0.0 || refreshing {
        ui.draw(
            nori_ui::ScrollViewEffects::new(nori_ui::theme::ScrollEffect {
                overscroll,
                pull_progress: pull,
                refreshing,
            }),
            list,
        );
    }
}
