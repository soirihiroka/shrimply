#[cfg(not(target_arch = "wasm32"))]
mod preview;
use super::*;
use crate::app::property;
use nori_ui::{Expander, Switch};
use shrimply_framegraph_nori::view::{FrameGraph, plot_bounds};
use shrimply_inspector_core::InspectorControl;
use shrimply_inspector_ffi::control::TimelineToggle;
use shrimply_inspector_ffi::{HeaderCommand, InspectorDocument, InspectorItem, media_bin_matches};

pub(super) fn draw(
    editor: &mut Editor,
    ui: &mut Ui<'_>,
    ctx: &mut Context<'_>,
    bounds: Rect,
    skin: Skin,
) {
    if bounds.width() < 1.0 {
        return;
    }
    let doc = &editor.document;
    let category = (*ctx.inspector_tab).min(doc.categories.len().saturating_sub(1));
    *ctx.inspector_tab = category;
    let scroll = ctx.inspector_scroll.offset();
    let inset = 12.0_f32;
    let content = bounds.outset(vec2(-inset.min(bounds.width() / 2.0), 0.0));
    let mut top = bounds.top();
    if doc.media_bin().is_some() {
        top += 4.;
        let toolbar = Rect::from_xywh(content.left(), top, content.width(), BUTTON);
        editor
            .layers
            .media_toolbar
            .draw(ui, toolbar, (skin, editor.search.revision()), |ui, _| {
                let search = Rect::from_xywh(
                    content.left(),
                    top,
                    (content.width() - 40.0).max(0.0),
                    BUTTON,
                );
                if search.width() > 0.0 {
                    let field =
                        nori_ui::TextField::new(&mut editor.search).placeholder("Search files");
                    field.show_search(
                        ui,
                        search,
                        Action::MediaSearch,
                        Action::ClearSearch,
                        "Search files",
                    );
                }
                if content.width() >= BUTTON {
                    ui.draw(
                        Button::new("Add to Media Bin", Action::BinMenu)
                            .style(ButtonStyle::TEXT)
                            .child(Icon::new("plus-symbolic")),
                        Rect::from_xywh(content.right() - BUTTON, top, BUTTON, BUTTON),
                    );
                }
            });
        top += BUTTON + 8.0;
    }
    let rows = Rect::from_min_max(vec2(bounds.left(), top), bounds.max);
    if ctx.expression_expanded {
        *ctx.inspector_bar = Default::default();
        editor.layers.inspector.paint_last(ui, rows.min);
        return;
    }
    let revision = editor
        .property_edit
        .as_ref()
        .map(|edit| edit.field.revision())
        .or_else(|| {
            if let Action::InspectorText(i) = ui.controls.focused()? {
                return Some(editor.inspector_state.fields.get(&i)?.field.revision());
            }
            let Action::ExpressionText(i, part) = ui.controls.focused()? else {
                return None;
            };
            Some(
                editor
                    .inspector_state
                    .graphs
                    .expressions
                    .active
                    .get(&i)?
                    .text(part)
                    .revision(),
            )
        });
    #[cfg(not(target_arch = "wasm32"))]
    let player = editor
        .inspection
        .as_ref()
        .map(|_| player_state::snapshot(&editor.session.player_state));
    #[cfg(not(target_arch = "wasm32"))]
    let range = player.and_then(|_| editor.playback_range(crate::editor::Player::Inspect));
    #[cfg(not(target_arch = "wasm32"))]
    let gpu = &mut *ctx.gpu;
    #[cfg(not(target_arch = "wasm32"))]
    let scale = ctx.scale;
    #[cfg(target_arch = "wasm32")]
    let player = None;
    let mut list = List {
        state: &mut editor.inspector_state,
        edit: editor.property_edit.as_mut(),
        inspector_scroll: ctx.inspector_scroll,
        inspector_limit: ctx.inspector_limit,
    };
    editor.layers.inspector.draw(
        ui,
        rows,
        (skin, (category, scroll, revision, player)),
        |ui, bounds| {
            let ctx = &mut list;
            editor.document_revision.get();
            ctx.state.focus_regions.clear();
            ctx.state.scroll_top = 0.;
            let inset = if doc.media_bin().is_some() {
                12_f32
            } else {
                16_f32
            };
            let mut content = bounds.outset(vec2(-inset.min(bounds.width() / 2.), 0.));
            if let Some((_, files)) = doc.media_bin() {
                let query = editor.search.text();
                let visible = files
                    .iter()
                    .enumerate()
                    .filter(|(_, file)| media_bin_matches(&file.path, query));
                let (range, rows) = viewport(ctx, visible.clone().count(), content, 38.0);
                let offset = range.start;
                for (rect, (index, file)) in rows.zip(visible.skip(offset)) {
                    if file.path.is_empty() {
                        ui.label(rect.outset(vec2(-8.0, 0.0)), &file.label, 13.0);
                        continue;
                    }
                    let selected = editor.files.contains(&file.path);
                    Button::new(&file.label, Action::MediaFile(index))
                        .role(nori_ui::Role::ListBoxOption)
                        .style(ButtonStyle::TEXT)
                        .selected(selected)
                        .draw_with(ui, rect, |p, rect, color| {
                            let mut rect = rect.outset(vec2(-8.0, 0.0));
                            if !file.prefix_icon.is_empty() {
                                icon(
                                    p,
                                    &file.prefix_icon,
                                    vec2(rect.left() + 8.0, rect.center().y),
                                    16.0,
                                    color,
                                );
                                rect.min.x += 22.0;
                            }
                            if let Some((name, _)) = file.media_access {
                                icon(
                                    p,
                                    name,
                                    vec2(rect.right() - 8.0, rect.center().y),
                                    16.0,
                                    color,
                                );
                                rect.max.x -= 22.0;
                            }
                            if !file.value.is_empty() {
                                let label = shrimply_i18n::text(&file.value);
                                let width = FontId::supporting()
                                    .width(&label)
                                    .ceil()
                                    .min(rect.width() * 0.5);
                                let x = rect.right() - width;
                                p.system_text_ellipsized(
                                    Rect::from_xywh(x, rect.top(), width, rect.height()),
                                    label,
                                    FontId::supporting(),
                                    color,
                                );
                                rect.max.x = x - 6.0;
                            }
                            p.system_text_ellipsized(rect, &file.label, FontId::body(), color);
                        });
                }
            } else {
                if doc.categories.len() > 1 {
                    content.min.y += 12.;
                    let scratch = ui.scratch;
                    let tabs = doc.categories.iter().enumerate().map(|(i, tab)| {
                        (
                            Button::new(
                                scratch.text(&shrimply_i18n::text(tab.label)),
                                Action::Category(i),
                            ),
                            Icon::new(tab.icon.symbolic_name()),
                        )
                    });
                    ui.draw(
                        nori_ui::ToggleGroup::new(tabs, category).tabs(),
                        Rect::from_xywh(content.left(), content.top(), content.width(), BUTTON),
                    );
                    content.min.y += BUTTON + 8.0;
                }
                if doc
                    .categories
                    .get(category)
                    .is_some_and(|tab| tab.icon == shrimply_inspector_ffi::CategoryIcon::Code)
                {
                    *ctx.inspector_limit = 0.;
                    let page = Rect::from_min_max(vec2(bounds.left(), content.top()), bounds.max);
                    ui.with_clip(page, |ui| editor.code.draw(ui, page));
                } else {
                    #[cfg(not(target_arch = "wasm32"))]
                    if let (Some(inspection), Some(player)) = (&mut editor.inspection, player) {
                        let full =
                            Rect::from_min_max(vec2(bounds.left(), content.top()), bounds.max);
                        let clip = preview::Clip {
                            inspection,
                            session: &editor.session,
                            prefs: &editor.render_prefs.borrow(),
                            model: doc.preview.as_ref(),
                            scale,
                            gpu,
                            elapsed: editor.started.elapsed(),
                            player,
                            range,
                        };
                        content.min.y = clip.draw(ui, full);
                    }

                    let focus = shrimply_editor_state::preview_focus::snapshot(
                        &editor.session.preview_focus,
                    );
                    let viewport =
                        Rect::from_min_max(vec2(bounds.left(), content.top()), bounds.max);
                    ctx.state.scroll_top = viewport.top() - bounds.top();
                    #[cfg(not(target_arch = "wasm32"))]
                    let padding = vec2(inset, if editor.inspection.is_none() { 4. } else { 0. });
                    #[cfg(target_arch = "wasm32")]
                    let padding = vec2(inset, 4.);
                    nori_ui::ScrollView::new(viewport)
                        .padding(padding)
                        .show(ui, |ui, content| {
                            document(
                                ui,
                                ctx,
                                doc,
                                category,
                                content,
                                focus.as_ref().map(|f| f.card_key.as_str()),
                            )
                        });
                }
            }
        },
    );
    let mut viewport = rows;
    viewport.min.y += editor.inspector_state.scroll_top;
    ctx.inspector_bar.show(
        ui,
        viewport,
        viewport.height() + *ctx.inspector_limit,
        ctx.inspector_scroll,
    );
}

struct List<'a> {
    state: &'a mut property::State,
    edit: Option<&'a mut property::Edit>,
    inspector_scroll: &'a mut nori::virtual_list::VirtualList,
    inspector_limit: &'a mut f32,
}
fn set_extent(
    scroll: &mut nori::virtual_list::VirtualList,
    limit: &mut f32,
    total: f32,
    bounds: Rect,
) {
    *limit = (total - bounds.height()).max(0.);
    if scroll.offset() > *limit {
        scroll.scroll(0., *limit, false);
    }
}

fn viewport(
    ctx: &mut List<'_>,
    len: usize,
    bounds: Rect,
    height: f32,
) -> (std::ops::Range<usize>, impl Iterator<Item = Rect> + use<>) {
    *ctx.inspector_limit =
        nori::virtual_list::VirtualList::max_offset(len, height, bounds.height());
    let rows = ctx.inspector_scroll.visible(len, height, bounds.height());
    let cells = ctx
        .inspector_scroll
        .cells(bounds, len, height, 2., 0.)
        .map(|(_, rect)| rect);
    (rows, cells)
}

fn inspect(
    ui: &mut Ui<'_>,
    ctx: &mut List<'_>,
    target: &shrimply_inspector_core::InspectorTarget,
    data: &shrimply_inspector_core::video::ebi_inspection::Inspection,
    mut bounds: Rect,
) {
    use shrimply_components_nori::tree::{ROW_HEIGHT, Row};
    use shrimply_inspector_core::video::ebi_inspection::Row as Entry;
    let path = data.source.path().to_string_lossy();
    let message = data
        .diagnostic
        .as_deref()
        .or_else(|| data.tree.is_none().then_some("Preparing animation…"));
    for label in std::iter::once(path.as_ref()).chain(message) {
        ui.label(
            Rect::from_xywh(bounds.left(), bounds.top(), bounds.width(), ROW_HEIGHT),
            label,
            13.,
        );
        bounds.min.y += ROW_HEIGHT;
    }
    let Some(tree) = &data.tree else {
        *ctx.inspector_limit = 0.;
        return;
    };
    if ctx
        .state
        .tree
        .first()
        .is_none_or(|row| !Arc::ptr_eq(&row.node, tree))
    {
        Entry::rebuild(&mut ctx.state.tree, tree, &ctx.state.list, target);
    }
    let (range, cells) = viewport(ctx, ctx.state.tree.len(), bounds, ROW_HEIGHT);
    ui.with_clip(bounds, |ui| {
        for (index, rect) in range.zip(cells) {
            let entry = &ctx.state.tree[index];
            let label = entry.label();
            let expanded = (!entry.node.children.is_empty()).then_some(entry.expanded);
            let mut hovered = false;
            if let Some(open) = expanded {
                let action = Action::InspectNode(index);
                let state = ui.control_state(action, rect, open, false);
                ui.register_control(
                    action,
                    &label,
                    rect,
                    state,
                    nori_ui::Role::DisclosureTriangle,
                );
                hovered = state.hovered || state.focused;
            }
            Row {
                label: &label,
                depth: entry.depth,
                expanded,
            }
            .draw(&ui.painter, rect, ui.theme.colors.view_fg, hovered);
        }
    });
}

fn performance(ui: &mut Ui<'_>, ctx: &mut List<'_>, bounds: Rect) {
    let Some(live) = &mut ctx.state.performance else {
        return;
    };
    let labels = live.labels(nori_ui::layout::row_content(bounds).width());
    let group = nori_ui::RowGroup::new(&ui.theme);
    let height = |label: &nori_ui::label::WrappedLabel| (label.height().ceil() + 16.).max(52.);
    let extent = group
        .layout(labels, height)
        .last()
        .map_or(0., |(_, range)| range.end);
    let header = BUTTON + 8.;
    set_extent(
        ctx.inspector_scroll,
        ctx.inspector_limit,
        header + extent,
        bounds,
    );
    let top = bounds.top() - ctx.inspector_scroll.offset();
    let mut x = bounds.left();
    for (label, icon, action) in [
        ("Clear", "edit-clear-symbolic", Action::ClearPerformance),
        ("Copy JSON", "edit-copy-symbolic", Action::CopyPerformance),
    ] {
        let label = shrimply_i18n::text(label);
        ui.draw(
            Button::new(&label, action)
                .style(ButtonStyle::TEXT)
                .tooltip(&label)
                .child(Icon::new(icon)),
            Rect::from_xywh(x, top, BUTTON, BUTTON),
        );
        x += BUTTON + 4.;
    }
    let card = Rect::from_xywh(bounds.left(), top + header, bounds.width(), extent);
    group.show(ui, card, labels, height, |ui, label, slot| {
        ui.draw(label, nori_ui::layout::row_content(slot));
    });
}

fn document(
    ui: &mut Ui<'_>,
    ctx: &mut List<'_>,
    doc: &InspectorDocument,
    category: usize,
    bounds: Rect,
    active: Option<&str>,
) {
    let Some(category) = doc.categories.get(category) else {
        return;
    };
    if category.icon == shrimply_inspector_ffi::CategoryIcon::Performance {
        performance(ui, ctx, bounds);
        return;
    }
    if category.icon == shrimply_inspector_ffi::CategoryIcon::Preview
        && let Some(data) = &doc.ebi
    {
        inspect(ui, ctx, &doc.target, data, bounds);
        return;
    }
    let switch_size = Switch::<Action>::preferred_size(&ui.theme);
    let duration = std::time::Duration::from_millis(
        shrimply_components_core::layered::REVEAL_DURATION_MS.into(),
    );
    ctx.state
        .graphs
        .rows
        .advance(&mut ui.controls.animating, duration);
    ctx.state
        .graphs
        .expressions
        .advance(&mut ui.controls.animating, duration);
    let mut sections = ui.scratch.vec();
    let mut layouts = ui.scratch.vec();
    let mut total = 0.;
    let mut index = 0;
    for (id, item) in category.items.iter().enumerate() {
        let (section, card, expanded, progress) = match item {
            InspectorListItem::Item(item) => {
                let key = &item.presentation.key;
                let open = ctx.state.list.expanded(&doc.target, key);
                let reveal = ctx
                    .state
                    .transitions
                    .entry(key.clone())
                    .or_insert_with(|| nori_ui::layout::Revealer::new(open));
                let progress = reveal.progress(
                    &mut ui.controls.animating,
                    open,
                    std::time::Duration::from_millis(180),
                );
                let width = header_width(item, switch_size.x);
                (
                    &item.section,
                    Some((
                        item,
                        Expander::new(bounds.width(), width)
                            .dimmed(active.is_some_and(|id| id != key)),
                    )),
                    open,
                    progress,
                )
            }
            InspectorListItem::Flat(section) => (section, None, true, 1.),
        };
        let first = layouts.len();
        let mut body = 0.;
        if progress > 0. {
            let width = if card.is_some() {
                body += ROW_GAP;
                Expander::body_width(bounds.width())
            } else {
                bounds.width()
            };
            for (offset, control) in section.controls.iter().enumerate() {
                let layout = measure_control(ui.scratch, ctx.state, control, index + offset, width);
                body += layout.height;
                layouts.push(layout);
            }
        }
        let height =
            card.map_or(0., |(_, expander)| expander.header_height()) + (body * progress).round();
        sections.push((
            id, index, section, card, expanded, total, height, body, first,
        ));
        total += height + ROW_GAP;
        index += section.controls.len();
    }
    set_extent(ctx.inspector_scroll, ctx.inspector_limit, total, bounds);
    // Keep one more row mounted in either direction for focus traversal.
    let mounted = bounds.outset(vec2(0., BUTTON + ROW_GAP));
    for &(id, base, section, card, expanded, top, height, body, first) in &sections {
        let top = bounds.top() + top - ctx.inspector_scroll.offset();
        if top >= mounted.bottom() {
            break;
        }
        if top + height <= mounted.top() {
            continue;
        }
        let area = Rect::from_xywh(bounds.left(), top, bounds.width(), height);
        if let Some((item, _)) = card {
            ctx.state.focus_regions.push((
                ui.surface_bounds(ui.hit_bounds(area)),
                shrimply_inspector_core::item::ControlPreviewFocus::new(
                    item.presentation.key.clone(),
                    item.presentation.preview_target,
                ),
            ));
        }
        let mut controls = |ui: &mut Ui<'_>, rect: Rect| {
            let mut y = rect.bottom() - body + if card.is_some() { 4. } else { 0. };
            for (offset, control) in section.controls.iter().enumerate() {
                let layout = layouts[first + offset];
                let height = layout.height;
                if height == 0. {
                    continue;
                }
                if y >= mounted.bottom() {
                    break;
                }
                let row = Rect::from_xywh(rect.left(), y, rect.width(), height - ROW_GAP);
                if row.bottom() > mounted.top().max(rect.top()) {
                    if expanded && let Some(focus) = &control.preview_focus {
                        ctx.state
                            .focus_regions
                            .push((ui.surface_bounds(ui.hit_bounds(row)), focus.clone()));
                    }
                    draw_control(ui, ctx, control, base + offset, row, layout);
                }
                y += height;
            }
        };
        if let Some((item, expander)) = card {
            let title = shrimply_i18n::text(&item.presentation.title);
            expander.show(
                ui,
                area,
                Button::new(&title, Action::ExpandSection(id)),
                expanded,
                |ui, bounds| header_controls(ui, bounds, id, item, switch_size),
                controls,
            );
        } else {
            controls(ui, area);
        }
    }
}

const ACTION_GAP: f32 = 4.;

fn header_width(item: &InspectorItem, switch: f32) -> f32 {
    let count = item.actions.len()
        + usize::from(item.reset.is_some())
        + usize::from(item.button_toggle.is_some());
    let buttons = count as f32 * (BUTTON + ACTION_GAP);
    (buttons
        + if item.toggle.is_some() {
            switch + ACTION_GAP
        } else {
            0.
        }
        - ACTION_GAP)
        .max(0.)
}

fn header_controls(ui: &mut Ui<'_>, bounds: Rect, id: usize, item: &InspectorItem, switch: Vec2) {
    let mut x = bounds.left();
    let scale = bounds.width() / header_width(item, switch.x);
    let mut next = |width: f32, height: f32| {
        let rect = Rect::from_xywh(x, bounds.center().y - height / 2., width * scale, height);
        x += (width + ACTION_GAP) * scale;
        rect
    };
    if let Some(toggle) = &item.toggle {
        let name = shrimply_i18n::text(toggle.tooltip);
        ui.draw(
            Switch::new(&name, Action::Section(id, HeaderCommand::Toggle)).checked(toggle.active),
            next(switch.x, switch.y),
        );
    }
    let mut button = |command, label: &str, icon: &str, enabled: bool, checked: Option<bool>| {
        let name = shrimply_i18n::text(label);
        let mut button = Button::new(&name, Action::Section(id, command))
            .style(ButtonStyle::TEXT)
            .disabled(!enabled);
        if let Some(active) = checked {
            button = button.selected(active);
        }
        ui.draw(button.child(Icon::new(icon)), next(BUTTON, BUTTON));
    };
    if let Some(toggle) = &item.button_toggle {
        button(
            HeaderCommand::ButtonToggle,
            toggle.tooltip,
            toggle.icon,
            true,
            Some(toggle.active),
        );
    }
    if item.reset.is_some() {
        button(
            HeaderCommand::Reset,
            "Reset",
            "edit-undo-symbolic",
            true,
            None,
        );
    }
    for (i, entry) in item.actions.iter().enumerate() {
        button(
            HeaderCommand::Action(i),
            entry.tooltip,
            entry.icon,
            entry.sensitive,
            None,
        );
    }
}

use nori_ui::layout::FORM_GAP as PANEL_GAP;
const ROW_GAP: f32 = 8.;
const TOGGLES: [TimelineToggle; 3] = [
    TimelineToggle::Expression,
    TimelineToggle::Keyframes,
    TimelineToggle::Automatic,
];

#[derive(Default, Clone, Copy)]
struct ControlLayout<'a> {
    label: &'a str,
    height: f32,
    editor_height: f32,
    wrapped: bool,
}

fn measure_control<'a>(
    scratch: nori_ui::frame::FrameScratch<'a>,
    state: &property::State,
    control: &InspectorControl,
    i: usize,
    width: f32,
) -> ControlLayout<'a> {
    if !control.visible || control.kind == ControlKind::InfoArtwork {
        return ControlLayout::default();
    }
    let label = scratch.text(&shrimply_i18n::text(&control.label));
    let kind = control.kind;
    let mut wrapped = false;
    let editor_height = if kind == ControlKind::ReadOnly && control.value.is_empty() {
        let width = if control.busy { width - BUTTON } else { width };
        FontId::body()
            .wrapped_height(label, width.max(1.))
            .ceil()
            .max(BUTTON)
    } else if kind == ControlKind::BeatDetection {
        (FontId::body().line_height() + FontId::supporting().line_height() + 12.)
            .ceil()
            .max(BUTTON)
    } else if kind == ControlKind::FontFamilies {
        (BUTTON + 2.) * state.families[&i].len().max(1) as f32 + BUTTON
    } else if shrimply_inspector_ffi::control::stacked_editor(control) {
        BUTTON
            + match kind {
                ControlKind::LayeredDrawing => FontId::body().line_height().ceil(),
                ControlKind::LayeredText => 86.,
                _ => 96.,
            }
    } else if property::numeric(kind) && !label.is_empty() {
        let actions = TOGGLES
            .iter()
            .filter(|t| t.presentation(control).is_some())
            .count();
        let label_height = crate::view::controls::number_label_height(
            Rect::from_xywh(0., 0., width, BUTTON),
            label,
            control.components.len(),
            control.width_characters,
            actions + usize::from(control.lock),
        );
        wrapped = label_height > 0.;
        BUTTON + label_height
    } else {
        BUTTON
    };
    let height = editor_height
        + ROW_GAP
        + state
            .graphs
            .rows
            .height(i, |row| row.core.widget_height() + PANEL_GAP)
        + state
            .graphs
            .expressions
            .height(i, |expr| expr.height(width) + PANEL_GAP);
    ControlLayout {
        label,
        height,
        editor_height,
        wrapped,
    }
}

fn draw_control(
    ui: &mut Ui<'_>,
    ctx: &mut List<'_>,
    control: &InspectorControl,
    i: usize,
    row: Rect,
    layout: ControlLayout<'_>,
) {
    let label = layout.label;
    let mut edit = row;
    edit.max.y = edit.top() + layout.editor_height;
    draw_value(ui, ctx, control, i, edit, layout);
    let graphs = &mut ctx.state.graphs;
    let mut rest = row;
    rest.min.y = edit.bottom();
    rest = graphs.rows.show(
        i,
        ui,
        rest,
        |row| row.core.widget_height() + PANEL_GAP,
        |ui, mut area, graph| {
            area.min.y += PANEL_GAP;
            graph.plot = plot_bounds(area);
            let name = format!("{} {}", label, shrimply_i18n::text("Keyframes"));
            ui.draw(
                FrameGraph {
                    core: &graph.core,
                    label: &name,
                    canvas: Action::Graph(i),
                    command: |cmd| Action::GraphCommand(i, cmd),
                },
                area,
            );
        },
    );
    graphs.expressions.show(
        i,
        ui,
        rest,
        |expr| expr.height(row.width()) + PANEL_GAP,
        |ui, mut area, expr| {
            area.min.y += PANEL_GAP;
            expr.draw(ui, i, area);
        },
    );
}

fn font_list(
    ui: &mut Ui<'_>,
    mut bounds: Rect,
    i: usize,
    families: &[shrimply_project_document::project::FontFamily],
    editable: bool,
) {
    use crate::app::fonts::FamilyAction::*;
    use shrimply_project_document::project::FontFamily;
    let action = |op| Action::FontFamily(i, op);
    let side = BUTTON.min(bounds.width() / 5.);
    let gap = 2_f32.min(side * 0.1);
    if families.is_empty() {
        ui.label(
            Rect::from_xywh(bounds.left(), bounds.top(), bounds.width(), BUTTON),
            &shrimply_i18n::text("System default"),
            13.,
        );
    }
    for (index, family) in families.iter().enumerate() {
        let mut right = bounds.right();
        for (op, name, icon, enabled) in [
            (Remove(index), "Remove", "user-trash-symbolic", true),
            (
                Down(index),
                "Move down",
                "go-down-symbolic",
                index + 1 < families.len(),
            ),
            (Up(index), "Move up", "go-up-symbolic", index > 0),
        ] {
            ui.draw(
                Button::new(&shrimply_i18n::text(name), action(op))
                    .disabled(!editable || !enabled)
                    .style(ButtonStyle::TEXT)
                    .child(Icon::new(icon)),
                Rect::from_xywh(right - side, bounds.top(), side, BUTTON),
            );
            right -= side + gap;
        }
        let row = Rect::from_xywh(
            bounds.left(),
            bounds.top(),
            (right - bounds.left()).max(0.),
            BUTTON,
        );
        crate::view::fonts::selector(
            ui,
            row,
            action(Replace(index)),
            family.name(),
            matches!(family, FontFamily::GoogleFonts { .. }),
            editable,
        );
        bounds.min.y += BUTTON + 2.;
    }
    ui.draw(
        Button::new(&shrimply_i18n::text("Add font"), action(Add))
            .style(ButtonStyle::TEXT)
            .disabled(!editable)
            .child(Icon::new("list-add-symbolic")),
        Rect::from_xywh(
            bounds.right() - side,
            bounds.bottom() - BUTTON,
            side,
            BUTTON,
        ),
    );
}

fn show_field(ui: &mut Ui<'_>, ctx: &mut List<'_>, i: usize, field: Rect, label: &str) {
    let text = ctx.state.fields.get_mut(&i).expect("mounted text property");
    nori_ui::TextField::new(&mut text.field).show(
        ui,
        field,
        Action::InspectorText(i),
        label,
        nori_ui::Role::TextInput,
    );
}

fn progress_button(
    ui: &mut Ui<'_>,
    action: Action,
    row: Rect,
    control: &InspectorControl,
    status: &shrimply_inspector_core::AnalysisControlPresentation,
) {
    use nori_ui::Progress;
    use shrimply_inspector_core::AnalysisTooltip;

    let label = shrimply_i18n::text(&status.label);
    let width = Button::new(&label, action).preferred_width();
    let cancel = status
        .running
        .then(|| shrimply_i18n::text(status.button(true).label));
    let width = cancel
        .as_ref()
        .map_or(width, |cancel| {
            width.max(Button::new(cancel, action).preferred_width())
        })
        .min(row.width());
    let bounds = Rect::from_xywh(row.right() - width, row.top(), width, row.height());
    let disabled = !control.sensitive || !control.action_sensitive || !status.sensitive;
    let state = ui.control_state(action, bounds, false, disabled);
    let model = status.button(state.hovered || state.focused);
    let tooltip = match model.tooltip {
        AnalysisTooltip::MessageKey(message) => shrimply_i18n::text(message),
        AnalysisTooltip::RawError(error) => std::borrow::Cow::Borrowed(error.as_str()),
    };
    let caption = cancel
        .as_ref()
        .filter(|_| model.destructive)
        .unwrap_or(&label);
    let mut button = Button::new(caption, action)
        .disabled(disabled)
        .tooltip(&tooltip)
        .style(if model.destructive {
            ButtonStyle::ERROR
        } else if model.suggested {
            ButtonStyle::PRIMARY
        } else {
            ButtonStyle::SURFACE
        });
    if let Some(value) = model.progress {
        button = button.progress(if value < 0. {
            Progress::Indeterminate
        } else {
            Progress::Fraction(value.clamp(0., 1.) as f32)
        });
    }
    ui.draw(button, bounds);
}

fn draw_value(
    ui: &mut Ui<'_>,
    ctx: &mut List<'_>,
    control: &InspectorControl,
    i: usize,
    mut row: Rect,
    layout: ControlLayout<'_>,
) {
    let label = layout.label;
    let dim = ui.foreground().alpha_multiply(0.55);
    if layout.wrapped {
        ui.draw(
            nori_ui::Label::new(label).color(dim),
            Rect::from_xywh(
                row.left(),
                row.top(),
                row.width(),
                row.height() - BUTTON - PANEL_GAP,
            ),
        );
        row.min.y = row.bottom() - BUTTON;
    }
    let stacked = shrimply_inspector_ffi::control::stacked_editor(control);
    let mut body = row;
    if stacked {
        row.max.y = row.top() + BUTTON;
        body.min.y = row.bottom();
    }
    let mut header = row;
    for toggle in TOGGLES {
        if let Some(model) = toggle.presentation(control) {
            let x = header.right() - BUTTON;
            ui.draw(
                Button::new(
                    &shrimply_i18n::text(model.name),
                    Action::Animation(i, toggle),
                )
                .role(nori_ui::Role::CheckBox)
                .selected(model.selected)
                .disabled(!model.enabled)
                .child(Icon::new(model.icon)),
                Rect::from_xywh(x, row.top(), BUTTON, BUTTON),
            );
            header.max.x = x - 6.;
        }
    }
    row = header;
    let action = Action::Property(i, 0);
    let editable = control.value_editable();
    if control.kind == ControlKind::ReadOnly && control.value.is_empty() {
        if matches!(
            control.speech.as_deref(),
            Some(shrimply_inspector_core::tts::Binding::Status)
        ) {
            ui.register_status(action, label, row, control.busy);
        }
        if control.busy {
            ui.draw(
                nori_ui::Spinner::default(),
                Rect::from_center_size(
                    panko::vec2(row.left() + BUTTON * 0.5, row.center().y),
                    panko::Vec2::splat(FontId::body().line_height()),
                ),
            );
            row.min.x += BUTTON;
        }
        ui.draw(
            &nori_ui::Label::new(label).color(dim).wrapped(row.width()),
            row,
        );
    } else if let Some(status) = &control.analysis {
        progress_button(ui, action, row, control, status);
    } else if matches!(
        control.kind,
        ControlKind::Boolean | ControlKind::LayeredBoolean | ControlKind::BeatDetection
    ) {
        Switch::new(label, action)
            .checked(control.value == "true")
            .disabled(!editable)
            .busy(control.busy)
            .show_row(ui, row, &shrimply_i18n::text(&control.subtitle));
    } else if stacked {
        ui.draw(nori_ui::Label::new(label).color(dim), row);
        if control.kind == ControlKind::LayeredDrawing {
            ui.draw(nori_ui::Label::new(&control.value).color(dim), body);
        } else {
            show_field(ui, ctx, i, body, label);
        }
    } else if control.kind.is_modifier_menu() {
        let paste = control.values.iter().position(|v| v == "__paste__");
        let extra = if paste.is_some() { BUTTON + 6. } else { 0. };
        let button = Button::new(label, action)
            .font(FontId::body().semibold())
            .style(ButtonStyle::TEXT)
            .disabled(!control.sensitive || control.values.len() == usize::from(paste.is_some()))
            .leading(Icon::new("list-add-symbolic"));
        let width = button.preferred_width().min((row.width() - extra).max(0.));
        let left = row.center().x - (width + extra) * 0.5;
        ui.draw(button, Rect::from_xywh(left, row.top(), width, BUTTON));
        if let Some(index) = paste {
            ui.draw(
                Button::new(
                    &shrimply_i18n::text(&control.labels[index]),
                    Action::Property(i, 1),
                )
                .style(ButtonStyle::SURFACE)
                .child(Icon::new("edit-paste-symbolic")),
                Rect::from_xywh(left + width + 6., row.top(), BUTTON, BUTTON),
            );
        }
    } else if control.kind == ControlKind::Action {
        use shrimply_inspector_core::tts::{self, Binding, Part};
        if let Some(Binding::Input {
            part: Part::Audio(path),
            ..
        }) = control.speech.as_deref()
        {
            let choose_label = shrimply_i18n::text(tts::CHOOSE_AUDIO_LABEL);
            let tooltip = path
                .as_ref()
                .map(|p| p.to_string_lossy())
                .unwrap_or_else(|| shrimply_i18n::text(tts::AUDIO_EMPTY_LABEL));
            let choose = Button::new(&choose_label, action)
                .tooltip(&tooltip)
                .style(ButtonStyle::SURFACE)
                .disabled(!editable);
            let menu = Rect::from_xywh(row.right() - BUTTON, row.top(), BUTTON, BUTTON);
            ui.draw(
                Button::new(
                    &shrimply_i18n::text(tts::AUDIO_ACTIONS_LABEL),
                    Action::Property(i, 1),
                )
                .disabled(!editable || path.is_none())
                .child(Icon::new("pan-down-symbolic")),
                menu,
            );
            let width = choose.preferred_width().min((row.width() - BUTTON).max(0.));
            let left = menu.left() - width;
            ui.draw(choose, Rect::from_xywh(left, row.top(), width, BUTTON));
            let name = path
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy())
                .unwrap_or_default();
            row.max.x = left - ROW_GAP;
            if row.width() > 0. {
                ui.draw(nori_ui::Label::new(label).color(dim).subtitle(&name), row);
            }
            return;
        }
        let model = shrimply_inspector_ffi::control::action(control);
        let label = shrimply_i18n::text(model.label);
        use shrimply_inspector_core::ActionButtonStyle;
        let style = match control.action_style {
            ActionButtonStyle::Primary => ButtonStyle::PRIMARY,
            ActionButtonStyle::Destructive => ButtonStyle::ERROR,
            ActionButtonStyle::Flat => ButtonStyle::TEXT,
            ActionButtonStyle::Default => ButtonStyle::SURFACE,
        };
        let button = Button::new(&label, action)
            .style(style)
            .disabled(!model.enabled);
        if let Some(icon) = model.icon {
            ui.draw(button.leading(Icon::new(icon)), row);
        } else {
            ui.draw(button, row);
        }
    } else if control.kind.is_selector() {
        if !control.icons.is_empty()
            && let Some(index) = property::selected(control)
        {
            let width = (control.icons.len() as f32 * BUTTON).min(row.width());
            let left = row.right() - width;
            ui.label(
                Rect::from_xywh(
                    row.left(),
                    row.top(),
                    (left - row.left()).max(0.),
                    row.height(),
                ),
                label,
                13.,
            );
            let scratch = ui.scratch;
            let items = control.icons.iter().enumerate().map(|(option, icon)| {
                (
                    Button::new(
                        scratch.text(&shrimply_i18n::text(&control.labels[option])),
                        Action::Property(i, option),
                    )
                    .disabled(!editable),
                    Icon::new(icon),
                )
            });
            ui.draw(
                nori_ui::ToggleGroup::new(items, index),
                Rect::from_xywh(left, row.top(), width, row.height()),
            );
        } else {
            let current = property::value(control, 0);
            ui.draw(
                nori_ui::ComboRow::new(label, &current, action)
                    .expanded()
                    .disabled(!editable || control.values.is_empty()),
                row,
            );
        }
    } else {
        let field = if label.is_empty() || layout.wrapped {
            row
        } else {
            let [mut title, mut field] = nori_ui::layout::form_row(row, label);
            if control.kind == ControlKind::FontFamilies {
                title.max.x = title
                    .right()
                    .min(row.left() + FontId::body().width(label) + 4.);
                field.min.x = title.right() + 6.;
            }
            ui.draw(nori_ui::Label::new(label).color(dim), title);
            field
        };
        match control.kind {
            ControlKind::Color | ControlKind::LayeredColor => {
                let color = crate::app::picker::property_color(control);
                let hex = shrimply_components_core::color::color_hex(color, control.with_alpha);
                ui.draw(
                    Button::new(&hex, action)
                        .style(ButtonStyle::SURFACE)
                        .disabled(!editable)
                        .leading(shrimply_components_nori::color_picker::Swatch(color)),
                    field,
                );
            }
            ControlKind::FontFamilies => font_list(ui, field, i, &ctx.state.families[&i], editable),
            ControlKind::Text => show_field(ui, ctx, i, field, label),
            kind if property::numeric(kind) => {
                let count = if kind.is_vector() {
                    control.components.len()
                } else {
                    1
                };
                let lock = control.lock.then(|| {
                    (
                        Action::LockComponents(i),
                        !ctx.state.unlocked.contains(&control.path),
                    )
                });
                let fields = crate::view::controls::number_fields(ui, field, count, lock, editable);
                for (axis, slot) in fields.enumerate() {
                    let action = Action::Property(i, axis);
                    let prefix = control.prefixes.get(axis).map_or("", String::as_str);
                    use shrimply_components_core::number::{format_value, parse_fraction};
                    let value = ctx
                        .state
                        .scrubbing
                        .as_ref()
                        .filter(|(index, _)| *index == i)
                        .map(|(_, values)| values[axis])
                        .unwrap_or_else(|| {
                            parse_fraction(&property::value(control, axis))
                                .expect("numeric presentation")
                        });
                    let text = format_value(&property::config(control), value);
                    let name = if kind.is_vector() {
                        format!(
                            "{} {}",
                            label,
                            control
                                .prefixes
                                .get(axis)
                                .map_or(["X", "Y", "Z"][axis], String::as_str)
                        )
                    } else {
                        label.to_string()
                    };
                    let draft = ctx
                        .edit
                        .as_mut()
                        .filter(|edit| edit.action == action)
                        .map(|edit| &mut edit.field);
                    let input = nori_ui::EditableLabel::new(&text, action)
                        .input_label(&name)
                        .disabled(!editable)
                        .draft(draft, action, &name);
                    let input = input.numeric(prefix, control.number.unit);
                    ui.draw(input, slot);
                }
            }
            _ => {
                ui.label(field, &control.value, 13.0);
            }
        }
    }
}
