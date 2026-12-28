use super::*;
use crate::app::launcher;
use crate::app::{LauncherScreen, ProjectRow, SourceRow, TextField};
use nori::virtual_list::VirtualList;
use nori_ui::{Label, ListItem, Style, Theme as _};
use std::sync::LazyLock;

mod layout;

use layout::CARD_GAP;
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
    let glass_sidebar = ui.theme.header_style().glass_actions && !layout.compact;
    let source_view = if glass_sidebar {
        nori_ui::ScrollView::sidebar(
            layout.sidebar,
            layout.logo.top() - MARGIN - layout.sidebar.top(),
            layout.sidebar.bottom() - layout.sources.bottom(),
        )
    } else {
        let mut viewport = layout.sources;
        viewport.max.x = layout.sidebar.right();
        nori_ui::ScrollView::new(viewport)
    };
    let sources_offset = super::scroll_offset(ui, sources);
    sidebar_layer.draw(
        ui,
        layout.sidebar,
        &(layout.logo, sources_offset, sources.stretch()),
        |ui, _| source_rows.with(|rows| sidebar(ui, layout, source_view, sources, rows)),
    );
    if layout.compact {
        sources.detach();
    } else {
        source_view.paint_overlay(ui, sources);
    }
    ui.draw(
        Button::new(&shrimply_i18n::text("Settings"), Action::Settings)
            .style(ButtonStyle::TEXT)
            .child(Icon::new("applications-system-symbolic")),
        layout.settings,
    );
    projects.set_scroll_behavior(ui.theme.scroll_behavior());
    projects.set_refreshing(refreshing, nori_ui::theme::RefreshIndicator::RADIAL_INSET);
    let empty = search.text().is_empty();
    let rev = *projects_rev;
    let full_pane = Rect::from_min_max(
        vec2(layout.project_viewport.left(), 0.0),
        layout.project_viewport.max,
    );
    let top_h = layout.projects.top();
    let horiz_pad = (layout.projects.left() - full_pane.left()).max(0.0);
    let area = Rect::from_min_max(
        title.min.min(layout.search.min),
        title.max.max(layout.open.max),
    );
    nori_ui::ScrollView::new(full_pane)
        .padding(vec2(horiz_pad, 0.0))
        .scrollbar_insets(0., ui.theme.window_radius * 0.75)
        .with_top_bar(
            ui,
            projects,
            top_h,
            |ui, _| {
                if ui.theme.header_style().glass_actions {
                    toolbar(ui, layout, title, search);
                } else {
                    toolbar_layer.draw(ui, area, &(title, search.revision()), |ui, _| {
                        toolbar(ui, layout, title, search);
                    });
                }
            },
            |ui, view, projects| {
                project_rows.with(|rows| {
                    project_list(
                        ui,
                        view,
                        layout,
                        projects,
                        recycled_projects,
                        rows,
                        rev,
                        empty,
                        refreshing,
                    )
                });
            },
        );
    ui.sidebar_divider(layout.sidebar);
}

pub(super) fn logo(ui: &Ui<'_>, bounds: Rect) {
    const MACOS_SHRIMP: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../packaging/macos/Shrimply.icon/Assets/Shrimp.svg"
    ));
    const MACOS_DEV_SHRIMP: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../packaging/macos/dev/Shrimply.icon/Assets/Shrimp.svg"
    ));
    const MACOS_EYE: &str = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../../packaging/macos/Shrimply.icon/Assets/Eye.svg"
    ));

    fn is_dev() -> bool {
        shrimply_editing_api::protocol::BuildVersion::release_channel() == Some("dev")
    }

    thread_local! {
        static ADWAITA: ika::svg::Svg = {
            let icon = if is_dev() {
                "dev.shrimply.Shrimply.Dev"
            } else {
                "dev.shrimply.Shrimply"
            };
            ika::svg::Svg::parse(
                ika::icons::svg(icon)
                    .expect("bundled Shrimply logo")
                    .as_bytes(),
            )
            .expect("valid Shrimply logo")
        };
        static MACOS: [ika::svg::Svg; 2] = [
            ika::svg::Svg::parse(
                if is_dev() {
                    MACOS_DEV_SHRIMP
                } else {
                    MACOS_SHRIMP
                }
                .as_bytes(),
            )
            .expect("valid macOS shrimp logo"),
            ika::svg::Svg::parse(MACOS_EYE.as_bytes()).expect("valid macOS eye logo"),
        ];
        static ANDROID: ika::svg::Svg = {
            let (stop0, stop1, stop2) = if is_dev() {
                ("#f5c211", "#f49d13", "#e66c00")
            } else {
                ("#f6a054", "#fa745a", "#f8468d")
            };
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="128" height="128" viewBox="0 0 128 128"><defs><linearGradient id="shell" gradientUnits="userSpaceOnUse" x1="22" y1="18" x2="91" y2="102"><stop stop-color="{stop0}"/><stop offset=".48" stop-color="{stop1}"/><stop offset="1" stop-color="{stop2}"/></linearGradient></defs><g transform="translate(.5 4)"><path d="M12 18H78C99 18 116 37 116 60C116 83 100 102 80 102C91 102 99 92 99 81C99 69 91 61 80 61H48C28 61 12 42 12 18Z M12 77L80 102H34C21 102 12 92 12 77Z M48 77H59C71 77 80 88 80 102Z" fill="url(#shell)"/><circle cx="33.5" cy="34" r="4.5" fill="#302527"/></g></svg>"##
            );
            ika::svg::Svg::parse(svg.as_bytes()).expect("valid Android shrimp logo")
        };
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
    view: nori_ui::ScrollView,
    source_scroll: &mut VirtualList,
    sources: &[SourceRow],
) {
    let colors = ui.theme.colors;
    if layout.compact {
        logo(ui, layout.logo);
        ui.draw(
            Button::new(&shrimply_i18n::text("Project Sources"), Action::Sources)
                .style(ButtonStyle::TEXT)
                .child(Icon::new("view-grid-symbolic")),
            layout.source_picker,
        );
    } else {
        let stride = layout.source_stride;
        let gap = 2.;
        let lead = layout.sources.top() - view.content.top();
        source_scroll.set_extent(
            lead + sources.len() as f32 * stride - gap,
            view.content.height(),
        );
        let offset = source_scroll.visual_offset();
        let mut rows = layout.sources;
        let mut shift = Vec2::ZERO;
        if ui.theme.header_style().glass_actions {
            shift.y = -offset;
            rows.min.y = layout.sidebar.top();
            rows.max.y = layout.sidebar.bottom();
        }
        logo(ui, layout.logo.translated(shift));
        ui.draw(
            identity().color(colors.sidebar_fg),
            layout.identity_labels.translated(shift),
        );
        let first = layout.sources.top() - rows.top();
        let cells = VirtualList::cells_at(rows, sources.len(), stride, gap, offset - first);
        view.scrolled(source_scroll).clip(ui, |ui, _| {
            for (index, source_row) in cells {
                let filter = &sources[index];
                ui.draw(
                    nori_ui::SidebarItem::new(&filter.name, Action::Source(index), filter.icon)
                        .selected(filter.selected),
                    source_row,
                );
            }
        });
    }
}

fn toolbar(ui: &mut Ui<'_>, layout: Layout, title: Rect, search: &mut TextField) {
    let colors = ui.theme.colors;
    let font = FontId::proportional(sp(15.0)).semibold();
    let preferred_center = layout.projects.center().x;
    let projects = shrimply_i18n::text("Projects");
    let half = font.width(&projects).min(title.width()) * 0.5;
    let center = preferred_center
        .max(title.left() + half)
        .min(title.right() - half);
    ui.painter.with_clip_rect(title).text(
        vec2(center, title.center().y),
        TextAnchor::Center,
        projects,
        font,
        colors.window_fg,
    );

    let field = layout.search;
    let label = shrimply_i18n::text("Search Projects");
    nori_ui::TextField::new(search)
        .placeholder(&label)
        .show_search(ui, field, Action::Search, Action::ClearSearch, &label);
    ui.draw(
        Button::new(&shrimply_i18n::text("Create Project"), Action::NewProject)
            .style(ButtonStyle::ACTION_PRIMARY)
            .child(Icon::new("list-add-symbolic")),
        layout.create,
    );
    ui.draw(
        Button::new(&shrimply_i18n::text("Open Project"), Action::OpenProject)
            .style(ButtonStyle::ACTION)
            .child(Icon::new("document-open-symbolic")),
        layout.open,
    );
}

#[allow(clippy::too_many_arguments)]
fn project_list(
    ui: &mut Ui<'_>,
    view: nori_ui::ScrollView,
    layout: Layout,
    scroll: &mut VirtualList,
    recycled: &mut nori_ui::RecycledList<Action, (usize, u64)>,
    projects: &[ProjectRow],
    rev: u64,
    search_empty: bool,
    refreshing: bool,
) {
    let list = view.content;
    let count = projects.len();
    let pull = scroll.pull_progress();
    let dismissing = scroll.is_refresh_dismissing();
    if pull == 0.0 && !refreshing && !dismissing && count == 0 {
        scroll.set_extent(0.0, list.height());
        ui.painter.text(
            list.center(),
            TextAnchor::Center,
            shrimply_i18n::text(if search_empty {
                "No Projects"
            } else {
                "No Matching Projects"
            }),
            FontId::body(),
            ui.theme.colors.window_fg,
        );
    } else {
        recycled.show_uniform(
            ui,
            view,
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
                            Button::new(
                                &shrimply_i18n::text("Project options"),
                                Action::ProjectOptions(index),
                            )
                            .child(Icon::new("view-more-symbolic")),
                        ),
                    card,
                );
            },
        );
    }
    ui.draw(
        nori_ui::ScrollViewEffects::refresh(scroll, refreshing),
        view.safe_viewport(),
    );
}
