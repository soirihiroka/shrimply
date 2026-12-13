use super::*;
use crate::app::{LauncherScreen, ProjectRow, SourceRow, TextField};
use nori::virtual_list::VirtualList;
use nori_ui::{
    Label, ListItem, Theme as _,
    layout::{Item, row},
};
use shrimply_cross_ui_core::launcher;
use std::sync::LazyLock;

mod layout;

use layout::{CARD_GAP, TOOL_GAP};
pub use layout::{Layout, Metrics};
use nori_ui::canvas::sp;

pub(super) struct Context {
    pub layout: Layout,
    pub title: Rect,
}

pub(super) fn draw(
    ui: &mut Ui<'_>,
    screen: &mut LauncherScreen,
    Context { layout, title }: Context,
) {
    let refreshing = screen.refreshing();
    let LauncherScreen {
        project_rows,
        source_rows,
        projects,
        project_bar,
        source_bar,
        sources,
        search,
        toolbar_layer,
        sidebar_layer,
        project_layer,
        ..
    } = screen;
    sidebar_layer.draw(
        ui,
        layout.sidebar,
        &(layout.logo, sources.offset()),
        |ui, _| source_rows.with(|rows| sidebar(ui, layout, sources, rows)),
    );
    let mut source_viewport = layout.sources;
    source_viewport.max.x = layout.sidebar.right();
    source_bar.show(
        ui,
        source_viewport,
        if layout.compact {
            0.
        } else {
            source_rows.with(|rows| rows.len()) as f32 * layout.source_stride
        },
        sources,
    );
    let area = Rect::from_min_max(
        title.min.min(layout.search.min),
        title.max.max(layout.open.max),
    );
    toolbar_layer.draw(ui, area, &(title, search.revision()), |ui, _| {
        toolbar(ui, layout, title, search);
    });
    projects.set_scroll_behavior(ui.theme.scroll_behavior());
    ui.controls.animating |= projects.advance_overscroll();
    let empty = search.text().is_empty();
    project_layer.draw(
        ui,
        layout.projects,
        &(projects.offset(), projects.overscroll(), empty, refreshing),
        |ui, _| {
            project_rows.with(|rows| project_list(ui, layout, projects, rows, empty, refreshing))
        },
    );
    project_bar.show_bar(
        ui,
        layout.project_viewport,
        project_rows.with(|rows| rows.len()) as f32 * layout.project_stride,
        projects,
    );
}

pub(super) fn logo(ui: &Ui<'_>, bounds: Rect) {
    thread_local! {static LOGO:ika::svg::Svg={
        ika::svg::Svg::parse(
            ika::icons::svg("dev.shrimply.Shrimply")
                .expect("bundled Shrimply logo")
                .as_bytes(),
        )
        .expect("valid Shrimply logo")
    };}
    LOGO.with(|logo| logo.draw(ui.painter.canvas(), ika_rect(bounds), 1.0))
        .expect("draw Shrimply logo");
}

fn identity() -> Label<'static> {
    static VERSION: LazyLock<String> = LazyLock::new(launcher::version);
    Label::new("Shrimply")
        .subtitle(&VERSION)
        .font(FontId::proportional(sp(18.0)).semibold())
}

fn sidebar(
    ui: &mut Ui<'_>,
    layout: Layout,
    source_scroll: &mut VirtualList,
    sources: &[SourceRow],
) {
    let colors = ui.theme.colors;
    logo(ui, layout.logo);
    if layout.compact {
        ui.draw(
            Button::new("Project Sources", Action::Sources)
                .style(ButtonStyle::TEXT)
                .child(Icon::new("view-grid-symbolic")),
            layout.source_picker,
        );
    } else {
        ui.draw(identity().color(colors.sidebar_fg), layout.identity_labels);
        let cells = source_scroll.cells(
            layout.sources,
            sources.len(),
            layout.source_stride,
            2.0,
            0.0,
        );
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
                        FontId::body(),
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
    let font = FontId::proportional(sp(15.0)).semibold();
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
            .style(ButtonStyle::PRIMARY)
            .child(Icon::new("list-add-symbolic")),
        layout.create,
    );
    ui.draw(
        Button::new("Open Project", Action::OpenProject)
            .style(ButtonStyle::SURFACE)
            .child(Icon::new("document-open-symbolic")),
        layout.open,
    );
}

fn project_list(
    ui: &mut Ui<'_>,
    layout: Layout,
    scroll: &mut VirtualList,
    projects: &[ProjectRow],
    search_empty: bool,
    refreshing: bool,
) {
    let list = layout.projects;
    let count = projects.len();
    if count == 0 {
        scroll.scroll(0., 0., false);
    }
    let behavior = ui.theme.scroll_behavior();
    let pull = scroll.pull_progress();
    let overscroll = scroll.overscroll();
    let pull_space = if behavior.displace_content {
        if refreshing {
            layout.source_stride
        } else {
            overscroll * layout.source_stride / behavior.refresh_threshold.max(1.0)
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
            FontId::body(),
            ui.theme.colors.window_fg,
        );
    }
    for (index, card) in scroll.cells(list, count, layout.project_stride, CARD_GAP, pull_space) {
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
