use super::*;
use crate::app::{LauncherScreen, ProjectRow, SourceRow, TextField};
use nori::virtual_list::VirtualList;
use nori_ui::{
    Label, ListItem, Style, Theme as _,
    layout::{Item, row},
};
use crate::cross_ui::launcher;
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
        sources,
        search,
        toolbar_layer,
        sidebar_layer,
        project_list: recycled_projects,
        projects_rev,
        ..
    } = screen;
    let behavior = ui.theme.scroll_behavior();
    sources.set_scroll_behavior(behavior);
    ui.controls.animating |= sources.advance_overscroll();
    sidebar_layer.draw(
        ui,
        layout.sidebar,
        &(layout.logo, sources.displaced_offset(behavior)),
        |ui, _| source_rows.with(|rows| sidebar(ui, layout, sources, rows)),
    );
    let mut source_viewport = layout.sources;
    source_viewport.max.x = layout.sidebar.right();
    if layout.compact {
        sources.detach();
    } else {
        nori_ui::ScrollView::new(source_viewport).overlay(ui, sources);
    }
    let area = Rect::from_min_max(
        title.min.min(layout.search.min),
        title.max.max(layout.open.max),
    );
    toolbar_layer.draw(ui, area, &(title, search.revision()), |ui, _| {
        toolbar(ui, layout, title, search);
    });
    projects.set_scroll_behavior(behavior);
    projects.set_refresh_rest(if behavior.displace_content && refreshing {
        layout.source_stride
    } else {
        0.0
    });
    ui.controls.animating |= projects.advance_overscroll();
    let empty = search.text().is_empty();
    let rev = *projects_rev;
    project_rows.with(|rows| {
        project_list(
            ui,
            layout,
            projects,
            recycled_projects,
            rows,
            rev,
            empty,
            refreshing,
        )
    });
    nori_ui::ScrollView::new(layout.project_viewport)
        .scrollbar_insets(0., ui.theme.window_radius * 0.75)
        .indicator(ui, projects);
}

pub(super) fn logo(ui: &Ui<'_>, bounds: Rect) {
    const MACOS_SHRIMP: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../packaging/macos/Shrimply.icon/Assets/Shrimp.svg"
    ));
    const MACOS_EYE: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../packaging/macos/Shrimply.icon/Assets/Eye.svg"
    ));
    const ANDROID_LOGO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128"><defs><linearGradient id="shell" gradientUnits="userSpaceOnUse" x1="22" y1="18" x2="91" y2="102"><stop stop-color="#f6a054"/><stop offset=".48" stop-color="#fa745a"/><stop offset="1" stop-color="#f8468d"/></linearGradient></defs><g transform="translate(.5 4)"><path d="M12 18H78C99 18 116 37 116 60C116 83 100 102 80 102C91 102 99 92 99 81C99 69 91 61 80 61H48C28 61 12 42 12 18Z M12 77L80 102H34C21 102 12 92 12 77Z M48 77H59C71 77 80 88 80 102Z" fill="url(#shell)"/><circle cx="33.5" cy="34" r="4.5" fill="#302527"/></g></svg>"##;

    thread_local! {
        static ADWAITA: ika::svg::Svg = ika::svg::Svg::parse(
            ika::icons::svg("dev.shrimply.Shrimply")
                .expect("bundled Shrimply logo")
                .as_bytes(),
        )
        .expect("valid Shrimply logo");
        static MACOS: [ika::svg::Svg; 2] = [
            ika::svg::Svg::parse(MACOS_SHRIMP.as_bytes()).expect("valid macOS shrimp logo"),
            ika::svg::Svg::parse(MACOS_EYE.as_bytes()).expect("valid macOS eye logo"),
        ];
        static ANDROID: ika::svg::Svg =
            ika::svg::Svg::parse(ANDROID_LOGO.as_bytes()).expect("valid Android shrimp logo");
    }
    let canvas = ui.painter.canvas();
    match ui.theme.style {
        Style::Adwaita => ADWAITA
            .with(|logo| logo.draw(canvas, ika_rect(bounds), 1.0))
            .expect("draw Shrimply logo"),
        Style::LiquidGlass => {
            // Shrimp.svg and Eye.svg sit at 0.8 scale inside the 128x128 macOS icon canvas.
            let expanded = ika_rect(Rect::from_center_size(
                bounds.center(),
                bounds.size() * 1.25,
            ));
            MACOS.with(|layers| {
                for layer in layers {
                    layer
                        .draw(canvas, expanded, 1.0)
                        .expect("draw macOS Shrimply logo");
                }
            });
        }
        Style::MaterialExpressive => ANDROID
            .with(|logo| logo.draw(canvas, ika_rect(bounds), 1.0))
            .expect("draw Android Shrimply logo"),
    }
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
        let liquid_glass = ui.theme.style == Style::LiquidGlass;
        let icon_color = if liquid_glass {
            ui.colors().primary
        } else {
            colors.sidebar_fg
        };
        for (index, source_row) in cells {
            let filter = &sources[index];
            let bounds = Rect::from_min_max(
                source_row.min.max(layout.sources.min),
                source_row.max.min(layout.sources.max),
            );
            if bounds.height() <= 0.0 {
                continue;
            }
            let mut button =
                Button::new(&filter.name, Action::Source(index)).selected(filter.selected);
            if liquid_glass {
                button = button.radius(nori_ui::button::Radius::Fixed(ui.theme.radius));
            }
            let font = if liquid_glass && filter.selected {
                FontId::body().semibold()
            } else {
                FontId::body()
            };
            button.draw_with(ui, bounds, |painter, _, _| {
                let inner = source_row.outset(vec2(-MARGIN, 0.0));
                let [symbol, label] = row(
                    inner,
                    TOOL_GAP,
                    [
                        Item::square(ICON_SIZE),
                        Item::stretch(vec2(0.0, inner.height())),
                    ],
                );
                nori_ui::icon(painter, filter.icon, symbol, icon_color);
                painter.system_text_ellipsized(label, &filter.name, font, colors.sidebar_fg);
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

#[allow(clippy::too_many_arguments)]
fn project_list(
    ui: &mut Ui<'_>,
    layout: Layout,
    scroll: &mut VirtualList,
    recycled: &mut nori_ui::RecycledList<Action, (usize, u64)>,
    projects: &[ProjectRow],
    rev: u64,
    search_empty: bool,
    refreshing: bool,
) {
    let list = layout.projects;
    let count = projects.len();
    let pull = scroll.pull_progress();
    let overscroll = scroll.overscroll();
    let dismissing = scroll.is_refresh_dismissing();
    if pull == 0.0 && !refreshing && !dismissing && count == 0 {
        scroll.set_extent(0.0, list.height());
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
    } else {
        recycled.show_uniform(
            ui,
            list,
            scroll,
            count,
            layout.project_stride,
            CARD_GAP,
            0.0,
            |index| (index, rev),
            |ui, index, card| {
                let project = &projects[index];
                ui.draw(
                    ListItem::new(&project.title, Action::Project(index))
                        .subtitle(&project.subtitle)
                        .leading(Icon::new(project.icon))
                        .trailing(
                            Button::new("Project Options", Action::ProjectOptions(index))
                                .child(Icon::new("view-more-symbolic")),
                        ),
                    card,
                );
            },
        );
    }
    if overscroll != 0.0 || refreshing || dismissing {
        ui.draw(
            nori_ui::ScrollViewEffects::new(nori_ui::theme::ScrollEffect {
                overscroll,
                pull_progress: pull,
                refreshing: refreshing || dismissing,
            }),
            list,
        );
    }
}
