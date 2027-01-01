mod preview;
use super::*;
use crate::app::property;
use crate::framegraph::{FrameGraph, widget_height};
use nori_ui::{Expander, Switch};
use shrimply_inspector::{
    CategoryIcon, HeaderCommand, InspectorControl, InspectorDocument, InspectorItem,
    control::{self as inspector_control, TimelineToggle},
};

#[derive(Clone, PartialEq)]
pub(super) enum Header {
    Tabs(usize),
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Props {
    category: usize,
    revision: Option<u64>,
    #[cfg(not(target_arch = "wasm32"))]
    recording: Option<bool>,
}

pub(super) fn draw(
    editor: &mut Editor,
    ui: &mut Ui<'_>,
    ctx: &mut Context<'_>,
    bounds: Rect,
    inspection_split: Option<&nori::split::Split>,
) {
    if bounds.width() < 1.0 {
        ctx.inspector_scroll.detach();
        return;
    }
    let doc = &editor.document;
    let category = (*ctx.inspector_tab).min(doc.categories.len().saturating_sub(1));
    *ctx.inspector_tab = category;
    let media_bin = doc.media_bin();
    let inset = if media_bin.is_some() { 12_f32 } else { 16_f32 };
    let margin = vec2(-inset.min(bounds.width() / 2.0), 0.0);
    let mut rows = bounds;
    let draw_media_header = |ui: &mut Ui<'_>, bar: Rect, search: &mut crate::app::TextField| {
        let content = bar.outset(margin);
        let top = bar.top() + 4.;
        let search_rect = Rect::from_xywh(
            content.left(),
            top,
            (content.width() - 40.0).max(0.0),
            BUTTON,
        );
        if search_rect.width() > 0.0 {
            let label = shrimply_i18n::text("Search files");
            nori_ui::TextField::new(search)
                .placeholder(&label)
                .show_search(
                    ui,
                    search_rect,
                    Action::MediaSearch,
                    Action::ClearSearch,
                    &label,
                );
        }
        if content.width() >= BUTTON {
            ui.draw(
                Button::new(&shrimply_i18n::text("Add to Media Bin"), Action::BinMenu)
                    .style(ButtonStyle::ACTION)
                    .child(Icon::new("plus-symbolic")),
                Rect::from_xywh(content.right() - BUTTON, top, BUTTON, BUTTON),
            );
        }
    };
    if let Some((_, files)) = media_bin
        && !ctx.expression_expanded
    {
        let doc_rev = editor.document_revision.get();
        editor.inspector_state.focus_regions.clear();
        editor.inspector_state.eq_plots.clear();
        let header_h = 4. + BUTTON + 8.;
        let count = editor.file_rows.indices(files.len()).len();
        nori_ui::ScrollView::new(bounds)
            .padding(vec2(-margin.x, 0.0))
            .with_top_bar(
                ui,
                ctx.inspector_scroll,
                header_h,
                |ui, bar| draw_media_header(ui, bar, &mut editor.search),
                |ui, view, scroll| {
                    editor.layers.media_bin.show_uniform(
                        ui,
                        view,
                        scroll,
                        count,
                        38.,
                        2.,
                        0.,
                        |row| {
                            let index = editor.file_rows.source(row);
                            (index, editor.files.contains(&files[index].path), doc_rev)
                        },
                        |ui, row, rect| {
                            let index = editor.file_rows.source(row);
                            let file = &files[index];
                            if file.path.is_empty() {
                                ui.label(rect.outset(vec2(-8.0, 0.0)), &file.label, 13.0);
                                return;
                            }
                            let selected = editor.files.contains(&file.path);
                            let tooltip = file
                                .media_access
                                .map(|(_, label)| shrimply_i18n::text(label));
                            Button::new(&file.label, Action::MediaFile(index))
                                .tooltip(tooltip.as_deref().unwrap_or_default())
                                .role(nori_ui::Role::ListBoxOption)
                                .style(ButtonStyle::TEXT)
                                .selected(selected)
                                .draw_with(ui, rect, |p, rect, color| {
                                    let mut rect = rect.outset(vec2(-8.0, 0.0));
                                    if let Some((name, _)) = file.media_access {
                                        nori_ui::icon(
                                            p,
                                            name,
                                            Rect::from_center_size(
                                                vec2(
                                                    rect.right() - ICON_SIZE / 2.,
                                                    rect.center().y,
                                                ),
                                                Vec2::splat(ICON_SIZE),
                                            ),
                                            color,
                                        );
                                        rect.max.x -= FILE_ICON_WIDTH;
                                    }
                                    let detail = if file.value.is_empty() {
                                        std::borrow::Cow::Borrowed("")
                                    } else {
                                        shrimply_i18n::text(&file.value)
                                    };
                                    media_file_label(
                                        p,
                                        rect,
                                        &file.prefix_icon,
                                        &file.label,
                                        &detail,
                                        color,
                                    );
                                });
                        },
                    );
                    view.paint_overscroll(ui, nori_ui::scrollbar::Axis::Vertical, scroll);
                },
            );
        return;
    }
    if media_bin.is_some() {
        let header_h = 4. + BUTTON + 8.;
        let slot = Rect::from_min_max(
            bounds.min,
            vec2(
                bounds.right(),
                (bounds.top() + header_h).min(bounds.bottom()),
            ),
        );
        rows.min.y = slot.bottom();
        draw_media_header(ui, slot, &mut editor.search);
    } else if doc.categories.len() > 1 {
        let header = Header::Tabs(category);
        let content = bounds.outset(margin);
        let top = bounds.top() + 12.;
        let toolbar = Rect::from_xywh(content.left(), top, content.width(), BUTTON);
        rows.min.y = (toolbar.bottom() + 8.).min(bounds.bottom());
        let slot = Rect::from_min_max(bounds.min, vec2(bounds.right(), rows.top()));
        if ctx.expression_expanded {
            editor.layers.inspector_header.paint_last(ui, slot.min);
        } else {
            editor
                .layers
                .inspector_header
                .draw(ui, slot, &header, |ui, _| {
                    editor.document_revision.get();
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
                    ui.draw(nori_ui::ToggleGroup::new(tabs, category).tabs(), toolbar);
                });
        }
    }
    let ebi = doc.ebi.is_some()
        && doc
            .categories
            .get(category)
            .is_some_and(|tab| tab.icon == CategoryIcon::Preview);
    let code = ebi && !editor.code.preview;
    if ebi {
        let bar = rows.outset(margin);
        let scratch = ui.scratch;
        let modes = [
            ("Code", "code-symbolic", false),
            ("Preview", "media-playback-start-symbolic", true),
        ]
        .into_iter()
        .map(|(label, icon, preview)| {
            (
                Button::new(
                    scratch.text(&shrimply_i18n::text(label)),
                    Action::EbiPreview(preview),
                ),
                Icon::new(icon),
            )
        });
        let width = (bar.width() - BUTTON).max(0.);
        ui.draw(
            nori_ui::ToggleGroup::new(modes, usize::from(editor.code.preview)).tabs(),
            Rect::from_xywh(bar.left(), bar.top(), width, BUTTON),
        );
        editor.layers.playback.inspect.info(
            ui,
            Rect::from_xywh(bar.right() - BUTTON, bar.top(), BUTTON, BUTTON),
        );
        rows.min.y = (bar.top() + BUTTON + 8.).min(rows.bottom());
    }
    // Live frames go straight to the parent canvas. Keep tab labels, the
    // transport and the property list on independent retained surfaces.
    if let Some(inspection) = &mut editor.inspection {
        let (lead, rest) = if let Some(split) = inspection_split {
            (split.leading, split.trailing)
        } else {
            let height =
                crate::editor::layout::InspectionMetrics::for_bounds(inspection, rows, !ebi)
                    .preferred
                    .min(rows.height());
            let lead = Rect::from_xywh(rows.left(), rows.top(), rows.width(), height);
            let rest = Rect::from_min_max(vec2(rows.left(), lead.bottom()), rows.max);
            (lead, rest)
        };
        let player = playback_state::snapshot(&inspection.state);
        let duration = inspection
            .range
            .map_or(player.duration, |[start, end]| end.saturating_sub(start));
        let (markers, active_range) = if ebi
            && !code
            && let Some(data) = &doc.ebi
            && let Some(tree) = &data.tree
        {
            sync_ebi_tree(&mut editor.inspector_state, &doc.target, tree, duration);
            let active = editor
                .inspector_state
                .tree_hovered
                .and_then(|i| editor.inspector_state.tree.get(i))
                .or_else(|| {
                    let selected = editor.inspector_state.tree_selected.as_deref()?;
                    editor
                        .inspector_state
                        .tree
                        .iter()
                        .find(|row| row.key() == selected)
                })
                .and_then(|row| row.normalized_range(duration));
            (editor.inspector_state.tree_keypoints.as_slice(), active)
        } else {
            editor.inspector_state.tree_hovered = None;
            (&[][..], None)
        };
        let clip = preview::Clip {
            inspection,
            #[cfg(not(target_arch = "wasm32"))]
            prefs: &editor.render_prefs,
            #[cfg(not(target_arch = "wasm32"))]
            main: editor.frame.as_ref(),
            #[cfg(target_arch = "wasm32")]
            media: &mut editor.media,
            timeline: &mut editor.timeline,
            #[cfg(not(target_arch = "wasm32"))]
            scale: ctx.scale,
            gpu: ctx.gpu,
            player,
            info: !ebi,
            markers,
            active_range,
        };
        clip.draw(ui, lead, &mut editor.layers.playback.inspect);
        rows = rest;
    }
    if ctx.expression_expanded {
        ctx.inspector_scroll.detach();
        editor.layers.inspector.paint_last(ui, rows.min);
        return;
    }
    let revision = editor
        .property_edit
        .as_ref()
        .map(|edit| edit.field.revision())
        .or_else(|| {
            editor
                .inspector_field(ui.controls.focused()?)
                .map(crate::app::TextField::revision)
        });
    let props = Props {
        category,
        revision,
        #[cfg(not(target_arch = "wasm32"))]
        recording: editor
            .timeline
            .in_roll()
            .then(|| editor.timeline.recording_notes()),
    };
    if code {
        ctx.inspector_scroll.detach();
        editor
            .layers
            .inspector
            .draw(ui, rows, &(props, 0.0), |ui, bounds| {
                editor.document_revision.get();
                editor.inspector_state.focus_regions.clear();
                editor.inspector_state.eq_plots.clear();
                editor.inspector_state.tree_hovered = None;
                editor.code.draw(ui, bounds);
            });
    } else if ebi && let Some(data) = &doc.ebi {
        let padding = vec2(inset, 4.);
        let tree_bounds = inspect_header(ui, data, rows, padding);
        if let Some(tree) = &data.tree {
            nori_ui::ScrollView::new(tree_bounds)
                .padding(vec2(padding.x, 0.0))
                .show_layer(
                    ui,
                    &mut editor.layers.inspector,
                    ctx.inspector_scroll,
                    &props,
                    |ui, content, scroll| {
                        editor.document_revision.get();
                        editor.inspector_state.focus_regions.clear();
                        editor.inspector_state.eq_plots.clear();
                        inspect_tree(
                            ui,
                            &mut editor.inspector_state,
                            &doc.target,
                            data,
                            tree,
                            content,
                            scroll,
                        );
                    },
                );
        } else {
            ctx.inspector_scroll.detach();
            editor.inspector_state.focus_regions.clear();
            editor.inspector_state.eq_plots.clear();
            editor.inspector_state.tree_hovered = None;
        }
    } else {
        nori_ui::ScrollView::new(rows)
            .padding(vec2(inset, 4.))
            .show_layer(
                ui,
                &mut editor.layers.inspector,
                ctx.inspector_scroll,
                &props,
                |ui, content, scroll| {
                    let mut list = List {
                        state: &mut editor.inspector_state,
                        edit: editor.property_edit.as_mut(),
                        inspector_scroll: scroll,
                    };
                    editor.document_revision.get();
                    list.state.focus_regions.clear();
                    list.state.eq_plots.clear();
                    list.state.tree_hovered = None;
                    let focus = shrimply_editor_state::preview_focus::snapshot(
                        &editor.session.preview_focus,
                    );
                    document(
                        ui,
                        &mut list,
                        doc,
                        props,
                        content,
                        focus.as_ref().map(|f| f.card_key.as_str()),
                    );
                },
            );
    }
}

struct List<'a> {
    state: &'a mut property::State,
    edit: Option<&'a mut property::Edit>,
    inspector_scroll: &'a mut nori::virtual_list::VirtualList,
}
fn sync_ebi_tree(
    state: &mut property::State,
    target: &shrimply_inspector::InspectorTarget,
    tree: &Arc<shrimply_inspector::video::ebi_inspection::Node>,
    duration: panko_core::Time,
) {
    use shrimply_inspector::video::ebi_inspection::Row as Entry;
    if state.tree_target.as_ref() != Some(target) {
        state.tree_target = Some(target.clone());
        state.tree_selected = None;
        state.tree_hovered = None;
        state.tree_root = None;
        state.tree_duration = panko_core::Time::ZERO;
        state.tree.clear();
    }
    let root_changed = state
        .tree_root
        .as_ref()
        .is_none_or(|prev| !Arc::ptr_eq(prev, tree));
    if root_changed
        || state
            .tree
            .first()
            .is_none_or(|row| !Arc::ptr_eq(&row.node, tree))
    {
        Entry::rebuild(&mut state.tree, tree, &state.list, target);
        state.tree_hovered = None;
    }
    if root_changed || state.tree_duration != duration {
        state.tree_root = Some(tree.clone());
        state.tree_keypoints = tree.keypoints(duration);
        state.tree_duration = duration;
    }
}

fn inspect_header(
    ui: &mut Ui<'_>,
    data: &shrimply_inspector::video::ebi_inspection::Inspection,
    mut bounds: Rect,
    padding: Vec2,
) -> Rect {
    use nori_ui::tree_view::ROW_HEIGHT;
    let path = data.source.path().to_string_lossy();
    let message = data
        .diagnostic
        .as_deref()
        .or_else(|| data.tree.is_none().then_some("Preparing animation…"));
    let mut header_y = bounds.top() + padding.y;
    let header_w = (bounds.width() - 2.0 * padding.x).max(0.0);
    for label in std::iter::once(path.as_ref()).chain(message) {
        if header_y + ROW_HEIGHT <= bounds.bottom() {
            ui.label(
                Rect::from_xywh(bounds.left() + padding.x, header_y, header_w, ROW_HEIGHT),
                label,
                13.,
            );
        }
        header_y += ROW_HEIGHT;
    }
    bounds.min.y = header_y.min(bounds.bottom());
    bounds
}

fn inspect_tree(
    ui: &mut Ui<'_>,
    state: &mut property::State,
    target: &shrimply_inspector::InspectorTarget,
    data: &shrimply_inspector::video::ebi_inspection::Inspection,
    tree: &Arc<shrimply_inspector::video::ebi_inspection::Node>,
    content: Rect,
    scroll: &mut nori::virtual_list::VirtualList,
) {
    use nori_ui::tree_view::{TreeRow, TreeView};
    let duration = if state.tree_duration > panko_core::Time::ZERO {
        state.tree_duration
    } else {
        data.duration.unwrap_or(panko_core::Time::ZERO)
    };
    sync_ebi_tree(state, target, tree, duration);
    let mut hovered = None;
    let selected_key = state.tree_selected.clone();
    let count = state.tree.len();
    TreeView::new()
        .row_gap(2.0)
        .embedded()
        .show(ui, content, scroll, count, |ui, index, slot| {
            let entry = &state.tree[index];
            let title = entry.title();
            let range = entry.node.range_label();
            let accessible = match &range {
                Some(range) => format!("{title}  {range}"),
                None => title.clone(),
            };
            let expanded = (!entry.node.children.is_empty()).then_some(entry.expanded);
            let selected = selected_key.as_deref() == Some(entry.key());
            let mut row = TreeRow::new(&accessible, entry.depth)
                .expanded(expanded)
                .selected(selected)
                .select(Action::SelectInspectNode(index));
            if expanded.is_some() {
                row = row.toggle(Action::InspectNode(index));
            }
            let row_state = slot.draw_with(ui, row, |ui, mut area, state| {
                let colors = ui.theme.colors;
                let font = FontId::proportional(12.0);
                if let Some(range) = &range {
                    let badge_font = FontId::monospace();
                    let badge_w = badge_font.width(range).min((area.width() * 0.48).max(0.0));
                    if badge_w > 0.0 {
                        let badge = Rect::from_xywh(
                            area.right() - badge_w,
                            area.top(),
                            badge_w,
                            area.height(),
                        );
                        ui.painter.text_ellipsized(
                            badge,
                            range,
                            badge_font,
                            colors.accent_slate_standalone,
                        );
                        area.max.x = (badge.left() - 6.0).max(area.left());
                    }
                }
                ui.painter
                    .text_ellipsized(area, &title, font, state.foreground);
            });
            if row_state.hovered || row_state.focused {
                hovered = Some(index);
            }
        });
    if state.tree_hovered != hovered {
        state.tree_hovered = hovered;
        ui.controls.animating = true;
    }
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
    ctx.inspector_scroll
        .set_extent(header + extent, bounds.height());
    let top = bounds.top() - ctx.inspector_scroll.visual_offset();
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
    props: Props,
    bounds: Rect,
    active: Option<&str>,
) {
    let Some(category) = doc.categories.get(props.category) else {
        return;
    };
    if category.icon == CategoryIcon::Performance {
        performance(ui, ctx, bounds);
        return;
    }
    let switch_size = Switch::<Action>::preferred_size(&ui.theme);
    let duration = std::time::Duration::from_millis(
        shrimply_nori_components::layered::REVEAL_DURATION_MS.into(),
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
    let mut total = 0.;
    let mut index = 0;
    for (id, item) in category.items.iter().enumerate() {
        let (section, card, expanded, progress) = match item {
            InspectorListItem::Item(item) => {
                let key = &item.presentation.key;
                let open = ctx.state.list.expanded(&doc.target, key);
                let reveal = if let Some(reveal) = ctx.state.transitions.get_mut(key.as_str()) {
                    reveal
                } else {
                    ctx.state
                        .transitions
                        .entry(key.clone())
                        .or_insert_with(|| nori_ui::layout::Revealer::new(open))
                };
                let progress = reveal.progress(
                    &mut ui.controls.animating,
                    open,
                    std::time::Duration::from_millis(180),
                );
                let header = HeaderState {
                    #[cfg(target_arch = "wasm32")]
                    recording: None,
                    #[cfg(not(target_arch = "wasm32"))]
                    recording: props
                        .recording
                        .filter(|_| matches!(key.as_str(), "keyboard" | "keyboard-note")),
                    grading: color_grading_header_control(item).map(
                        |(offset, modifier_id, editable)| {
                            let control = index + offset;
                            (
                                control,
                                ctx.state.grading_wb_pick == Some((control, modifier_id)),
                                editable,
                            )
                        },
                    ),
                };
                let width = header_width(item, switch_size.x, header);
                (
                    &item.section,
                    Some((
                        item,
                        header,
                        Expander::new(bounds.width(), width)
                            .dimmed(active.is_some_and(|id| id != key)),
                    )),
                    open,
                    progress,
                )
            }
            InspectorListItem::Flat(section) => (section, None, true, 1.),
        };
        let mut layouts = ui.scratch.vec();
        let mut body = 0.;
        if progress > 0. {
            let width = if card.is_some() {
                body += ROW_GAP;
                Expander::body_width(bounds.width())
            } else {
                bounds.width()
            };
            layouts.reserve_exact(section.controls.len());
            let mut hidden_below = usize::MAX;
            for (offset, control) in section.controls.iter().enumerate() {
                let tree_expanded = if let Some(tree) = &control.tree {
                    if tree.depth > hidden_below {
                        layouts.push(ControlLayout::default());
                        continue;
                    }
                    let open = tree.has_children
                        && ctx.state.list.expanded_or(
                            &doc.target,
                            &tree.key,
                            tree.default_expanded,
                        );
                    hidden_below = if tree.has_children && !open {
                        tree.depth
                    } else {
                        usize::MAX
                    };
                    tree.has_children.then_some(open)
                } else {
                    hidden_below = usize::MAX;
                    None
                };
                let mut layout = measure_control(
                    ui.scratch,
                    &ui.theme,
                    ctx.state,
                    control,
                    index + offset,
                    width,
                );
                layout.tree_expanded = tree_expanded;
                body += layout.height;
                layouts.push(layout);
            }
        }
        let height = card.map_or(0., |(_, _, expander)| expander.header_height())
            + (body * progress).round();
        let layouts = layouts.into_bump_slice();
        sections.push((
            id, index, section, card, expanded, total, height, body, layouts,
        ));
        total += height + ROW_GAP;
        index += section.controls.len();
    }
    ctx.inspector_scroll.set_extent(total, bounds.height());
    let offset = ctx.inspector_scroll.visual_offset();
    // Keep one more row mounted in either direction for focus traversal.
    let mounted = bounds.outset(vec2(0., BUTTON + ROW_GAP));
    for &(id, base, section, card, expanded, top, height, body, layouts) in &sections {
        let top = bounds.top() + top - offset;
        if top >= mounted.bottom() {
            break;
        }
        if top + height <= mounted.top() {
            continue;
        }
        let area = Rect::from_xywh(bounds.left(), top, bounds.width(), height);
        if let Some((item, ..)) = card {
            ctx.state.focus_regions.push((
                ui.surface_bounds(ui.hit_bounds(area)),
                shrimply_inspector::item::ControlPreviewFocus::new(
                    item.presentation.key.clone(),
                    item.presentation.preview_target,
                ),
            ));
        }
        let mut controls = |ui: &mut Ui<'_>, rect: Rect| {
            let mut y = rect.bottom() - body + if card.is_some() { 4. } else { 0. };
            for (offset, (control, &layout)) in section.controls.iter().zip(layouts).enumerate() {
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
        if let Some((item, header, expander)) = card {
            let title = shrimply_i18n::text(&item.presentation.title);
            expander.show(
                ui,
                area,
                Button::new(&title, Action::ExpandSection(id)),
                expanded,
                |ui, bounds| header_controls(ui, bounds, id, item, header, switch_size),
                controls,
            );
        } else {
            controls(ui, area);
        }
    }
}

const ACTION_GAP: f32 = 4.;

#[cfg(not(target_arch = "wasm32"))]
fn color_grading_header_control(item: &InspectorItem) -> Option<(usize, uuid::Uuid, bool)> {
    item.section
        .controls
        .iter()
        .enumerate()
        .find_map(|(offset, c)| {
            (c.kind == ControlKind::ColorGrading)
                .then(|| c.target_id.map(|id| (offset, id, c.value_editable())))
                .flatten()
        })
}

#[cfg(target_arch = "wasm32")]
fn color_grading_header_control(_item: &InspectorItem) -> Option<(usize, uuid::Uuid, bool)> {
    None
}

#[derive(Clone, Copy)]
struct HeaderState {
    recording: Option<bool>,
    grading: Option<(usize, bool, bool)>,
}

fn header_width(item: &InspectorItem, switch: f32, header: HeaderState) -> f32 {
    let count = item.actions.len()
        + usize::from(item.reset.is_some())
        + usize::from(item.button_toggle.is_some())
        + usize::from(header.grading.is_some())
        + usize::from(header.recording.is_some());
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

fn header_controls(
    ui: &mut Ui<'_>,
    bounds: Rect,
    id: usize,
    item: &InspectorItem,
    header: HeaderState,
    switch: Vec2,
) {
    let mut x = bounds.left();
    let scale = bounds.width() / header_width(item, switch.x, header);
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
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(recording) = header.recording {
        let (icon, label) = if recording {
            ("media-playback-stop-symbolic", "Stop recording notes")
        } else {
            ("media-record-symbolic", "Record notes")
        };
        let label = shrimply_i18n::text(label);
        ui.draw(
            Button::new(&label, Action::RecordNotes)
                .style(ButtonStyle::TEXT)
                .tooltip(&label)
                .child(Icon::new(icon)),
            next(BUTTON, BUTTON),
        );
    }
    if let Some((control, picking, editable)) = header.grading {
        let label = shrimply_i18n::text(if picking {
            "Cancel white balance picker"
        } else {
            "Pick white balance"
        });
        ui.draw(
            Button::new(
                &label,
                Action::ColorGrading(control, nori_ui::GradingAction::ToggleWhiteBalancePicker),
            )
            .style(ButtonStyle::TEXT)
            .selected(picking)
            .disabled(!editable)
            .child(Icon::new("pipette-symbolic")),
            next(BUTTON, BUTTON),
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
    tree_expanded: Option<bool>,
}

fn measure_control<'a>(
    scratch: nori_ui::frame::FrameScratch<'a>,
    theme: &impl nori_ui::Theme,
    state: &property::State,
    control: &InspectorControl,
    i: usize,
    width: f32,
) -> ControlLayout<'a> {
    if !control.visible || control.kind == ControlKind::InfoArtwork {
        return ControlLayout::default();
    }
    let label = if control.label.is_empty() {
        ""
    } else {
        scratch.text(&shrimply_i18n::text(&control.label))
    };
    let indent = indented_tree_depth(control).map_or(0., |depth| {
        nori_ui::tree_view::TreeRow::<Action>::label_left(
            depth,
            Rect::from_xywh(0., 0., width, BUTTON),
        )
    });
    let width = (width - indent).max(1.);
    let mut wrapped = false;
    let editor_height = match control.kind {
        ControlKind::ReadOnly
            if control.value.is_empty()
                && control.tree.as_ref().is_some_and(|tree| tree.has_children) =>
        {
            BUTTON
        }
        ControlKind::ReadOnly if control.value.is_empty() => {
            let width = if control.busy { width - BUTTON } else { width };
            FontId::body()
                .wrapped_height(label, width.max(1.))
                .ceil()
                .max(BUTTON)
        }
        ControlKind::ColorCurve => property::CURVE_HEIGHT + 2.0 * CURVE_PADDING,
        ControlKind::ParametricEq => 148.,
        ControlKind::ColorGrading => {
            let default_state = nori_ui::ColorGradingState::default();
            let cg_state = control
                .target_id
                .and_then(|id| state.grading_states.get(&id))
                .unwrap_or(&default_state);
            cg_state.height(theme, width)
        }
        ControlKind::FontFamilies => {
            (BUTTON + 2.) * state.families[&i].len().max(1) as f32 + BUTTON
        }
        kind if inspector_control::stacked_editor(control) => {
            BUTTON
                + match kind {
                    ControlKind::LayeredDrawing => FontId::body().line_height().ceil(),
                    ControlKind::LayeredText => 86.,
                    _ => 96.,
                }
        }
        kind if property::numeric(kind) && !label.is_empty() => {
            let actions = TOGGLES
                .iter()
                .filter(|t| t.presentation(control).is_some())
                .count();
            let label_height = crate::view::controls::number_row(
                Rect::from_xywh(0., 0., width, BUTTON),
                label,
                control.components.len(),
                control.width_characters,
                actions + usize::from(control.lock),
            )
            .extra_height;
            wrapped = label_height > 0.;
            BUTTON + label_height
        }
        _ => BUTTON,
    };
    let height = editor_height
        + ROW_GAP
        + state
            .graphs
            .rows
            .height(i, |row| widget_height(&row.state) + PANEL_GAP)
        + state
            .graphs
            .expressions
            .height(i, |expr| expr.height(width) + PANEL_GAP);
    ControlLayout {
        label,
        height,
        editor_height,
        wrapped,
        tree_expanded: None,
    }
}

fn indented_tree_depth(control: &InspectorControl) -> Option<usize> {
    let tree = control.tree.as_ref()?;
    (!tree.has_children
        && tree.depth > 0
        && !matches!(
            control.kind,
            ControlKind::Boolean | ControlKind::LayeredBoolean | ControlKind::BeatDetection
        ))
    .then_some(tree.depth)
}

fn draw_control(
    ui: &mut Ui<'_>,
    ctx: &mut List<'_>,
    control: &InspectorControl,
    i: usize,
    mut row: Rect,
    layout: ControlLayout<'_>,
) {
    let label = layout.label;
    if let Some(depth) = indented_tree_depth(control) {
        let mut inner = row;
        nori_ui::tree_view::TreeView::new()
            .guides(true)
            .slot(row)
            .draw_with(
                ui,
                nori_ui::tree_view::TreeRow::new("", depth),
                |_, area, _| inner = area,
            );
        row.min.x = inner.left();
    }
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
        |row| widget_height(&row.state) + PANEL_GAP,
        |ui, mut area, graph| {
            area.min.y += PANEL_GAP;
            let name = format!("{} {}", label, shrimply_i18n::text("Keyframes"));
            ui.draw(
                FrameGraph {
                    state: &mut graph.state,
                    label: &name,
                    index: i,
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
    let remove_label = shrimply_i18n::text("Remove");
    let down_label = shrimply_i18n::text("Move down");
    let up_label = shrimply_i18n::text("Move up");
    for (index, family) in families.iter().enumerate() {
        let mut right = bounds.right();
        for (op, name, icon, enabled) in [
            (Remove(index), &*remove_label, "user-trash-symbolic", true),
            (
                Down(index),
                &*down_label,
                "go-down-symbolic",
                index + 1 < families.len(),
            ),
            (Up(index), &*up_label, "go-up-symbolic", index > 0),
        ] {
            ui.draw(
                Button::new(name, action(op))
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
    status: &shrimply_inspector::AnalysisControlPresentation,
) {
    use nori_ui::Progress;
    use shrimply_inspector::AnalysisTooltip;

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
    let dim = ui.foreground().alpha_multiply(ui.colors().dim_opacity);
    if layout.wrapped {
        ui.draw(
            nori_ui::Label::new(label),
            Rect::from_xywh(
                row.left(),
                row.top(),
                row.width(),
                row.height() - BUTTON - PANEL_GAP,
            ),
        );
        row.min.y = row.bottom() - BUTTON;
    }
    let stacked = inspector_control::stacked_editor(control);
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
    if control.kind == ControlKind::ReadOnly
        && control.value.is_empty()
        && let Some(tree) = &control.tree
        && tree.has_children
    {
        use nori_ui::tree_view::{TreeRow, TreeView};
        let tree_row = TreeRow::new(label, tree.depth)
            .expanded(layout.tree_expanded)
            .toggle(Action::ToggleControlTree(i));
        TreeView::new()
            .guides(true)
            .slot(row)
            .draw_with(ui, tree_row, |ui, area, state| {
                ui.draw(nori_ui::Label::new(label).color(state.foreground), area);
            });
        return;
    }
    if control.kind == ControlKind::ReadOnly && control.value.is_empty() {
        if matches!(
            control.speech.as_deref(),
            Some(shrimply_inspector::tts::Binding::Status)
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
        return;
    }
    if let Some(status) = &control.analysis {
        progress_button(ui, action, row, control, status);
        return;
    }
    if matches!(
        control.kind,
        ControlKind::Boolean | ControlKind::LayeredBoolean | ControlKind::BeatDetection
    ) {
        if let Some(tree) = &control.tree {
            use nori_ui::tree_view::{TreeRow, TreeView};
            let switch = Switch::new(label, action)
                .checked(control.value == "true")
                .disabled(!editable)
                .busy(control.busy);
            let size = Switch::<Action>::preferred_size(&ui.theme).min(row.size());
            let track =
                Rect::from_center_size(vec2(row.right() - size.x / 2., row.center().y), size);
            let mut label_rect = row;
            label_rect.max.x = (track.left() - 6.).max(row.left());
            if !tree.has_children {
                ui.row_feedback(action, label, row, !editable);
            }
            let mut tree_row = TreeRow::new(label, tree.depth).expanded(layout.tree_expanded);
            if tree.has_children {
                tree_row = tree_row.toggle(Action::ToggleControlTree(i));
            }
            TreeView::new().guides(true).slot(label_rect).draw_with(
                ui,
                tree_row,
                |ui, area, state| {
                    ui.draw(nori_ui::Label::new(label).color(state.foreground), area);
                },
            );
            if tree.has_children {
                ui.draw(switch, track);
            } else {
                ui.with_activation_area(action, row, |ui| ui.draw(switch, track));
            }
            return;
        }
        let subtitle = if control.subtitle.is_empty() {
            std::borrow::Cow::Borrowed("")
        } else {
            shrimply_i18n::text(&control.subtitle)
        };
        Switch::new(label, action)
            .checked(control.value == "true")
            .disabled(!editable)
            .busy(control.busy)
            .show_row(ui, row.outset(panko::vec2(12., 0.)), &subtitle);
        return;
    }
    if stacked {
        ui.draw(nori_ui::Label::new(label), row);
        if control.kind == ControlKind::LayeredDrawing {
            ui.draw(nori_ui::Label::new(&control.value).color(dim), body);
        } else {
            show_field(ui, ctx, i, body, label);
        }
        return;
    }
    if control.kind.is_modifier_menu() {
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
        return;
    }
    if control.kind == ControlKind::ColorCurve {
        draw_color_curve(ui, ctx, i, row, control);
        return;
    }
    if control.kind == ControlKind::ParametricEq {
        draw_parametric_eq_curve(ui, ctx, i, row, control);
        return;
    }
    if control.kind == ControlKind::ColorGrading {
        draw_color_grading(ui, ctx, i, row, control);
        return;
    }
    if control.kind == ControlKind::Action {
        use shrimply_inspector::tts::{self, Binding, Part};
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
                ui.draw(nori_ui::Label::new(label).subtitle(&name), row);
            }
            return;
        }
        let model = inspector_control::action(control);
        let label = shrimply_i18n::text(model.label);
        use shrimply_inspector::ActionButtonStyle;
        let style = match control.action_style {
            ActionButtonStyle::Primary => ButtonStyle::PRIMARY,
            ActionButtonStyle::Destructive => ButtonStyle::ERROR,
            ActionButtonStyle::Flat => ButtonStyle::TEXT,
            ActionButtonStyle::Default => ButtonStyle::SURFACE,
        };
        let tooltip = shrimply_i18n::text(model.tooltip);
        let button = Button::new(&label, action)
            .tooltip(&tooltip)
            .style(style)
            .disabled(!model.enabled);
        if let Some(icon) = model.icon {
            ui.draw(button.leading(Icon::new(icon)), row);
        } else {
            ui.draw(button, row);
        }
        return;
    }
    if control.kind.is_selector() {
        if !control.icons.is_empty()
            && let Some(index) = property::selected(control)
        {
            let width = (control.icons.len() as f32 * BUTTON).min(row.width());
            let left = row.right() - width;
            let mut title = row;
            title.max.x = left;
            ui.draw(nori_ui::Label::new(label), title);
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
        return;
    }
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
        ui.draw(nori_ui::Label::new(label), title);
        field
    };
    match control.kind {
        ControlKind::Color | ControlKind::LayeredColor => {
            let color = crate::app::picker::property_color(control);
            let hex = shrimply_nori_components::color::color_hex(color, control.with_alpha);
            ui.draw(
                Button::new(&hex, action)
                    .style(ButtonStyle::SURFACE)
                    .disabled(!editable)
                    .leading(shrimply_nori_components::color_picker::Swatch(color)),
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
            let config = property::config(control);
            let scrubbing = ctx
                .state
                .scrubbing
                .as_ref()
                .filter(|(index, _)| *index == i)
                .map(|(_, values)| *values);
            for (axis, slot) in fields.enumerate() {
                let action = Action::Property(i, axis);
                let prefix = control.prefixes.get(axis).map_or("", String::as_str);
                use shrimply_nori_components::number::{format_value, parse_fraction};
                let value = scrubbing.map(|values| values[axis]).unwrap_or_else(|| {
                    parse_fraction(&property::value(control, axis)).expect("numeric presentation")
                });
                let text = format_value(&config, value);
                let name: std::borrow::Cow<'_, str> = if kind.is_vector() {
                    format!(
                        "{} {}",
                        label,
                        control
                            .prefixes
                            .get(axis)
                            .map_or(["X", "Y", "Z"][axis], String::as_str)
                    )
                    .into()
                } else {
                    std::borrow::Cow::Borrowed(label)
                };
                let draft = ctx
                    .edit
                    .as_mut()
                    .filter(|edit| edit.action == action)
                    .map(|edit| &mut edit.field);
                let input = nori_ui::EditableLabel::new(&text, action)
                    .input_label(&name)
                    .disabled(!editable)
                    .draft(draft, action, &name)
                    .numeric(prefix, control.number.unit);
                ui.draw(input, slot);
            }
        }
        _ => {
            ui.label(field, &control.value, 13.0);
        }
    }
}

const CURVE_PADDING: f32 = 12.0;

fn draw_color_curve(
    ui: &mut Ui<'_>,
    ctx: &List<'_>,
    index: usize,
    bounds: Rect,
    control: &InspectorControl,
) {
    use nori_ui::{Role, canvas::Stroke};
    if bounds.width() <= 2.0 * CURVE_PADDING {
        return;
    }
    let plot = bounds.outset(Vec2::splat(-CURVE_PADDING));
    let colors = ui.theme.colors;
    let cyclic = control.components.len() == 6;
    let segments = if cyclic { 6 } else { 4 };
    let color = match control.value.as_str() {
        "red" => Color::RED2,
        "green" => Color::GREEN2,
        "blue" => Color::BLUE2,
        _ => colors.accent_bg,
    };
    let hue_colors = [
        Color::RED2,
        Color::YELLOW2,
        Color::GREEN2,
        Color::from_rgb8(51, 209, 218),
        Color::BLUE2,
        Color::from_rgb8(218, 98, 206),
    ];
    let mut values = [0.0; 6];
    let values = &mut values[..control.components.len()];
    for (node, (value, s)) in values.iter_mut().zip(&control.components).enumerate() {
        // The graph immediately precedes its numeric controls. Both use the
        // same scrub transaction, including keyframe creation and undo.
        *value = match ctx.state.scrubbing {
            Some((i, live)) if i == index + 1 + node => panko_core::fraction_as_f64(live[0]) as f32,
            _ => s.parse::<f32>().expect("curve point"),
        }
        .clamp(if cyclic { -1.0 } else { 0.0 }, 1.0);
    }
    let pos = |x: f32, y: f32| {
        vec2(
            plot.left() + x * plot.width(),
            plot.bottom() - y * plot.height(),
        )
    };
    let project = |x, value| pos(x, if cyclic { 0.5 + 0.5 * value } else { value });
    ui.painter.rect_filled(bounds, 6., colors.view_bg);
    ui.painter
        .rect_stroke(bounds, 6., Stroke::new(1., colors.border));
    ui.painter.stroke_segments(
        (0..=segments)
            .map(|i| {
                let x = i as f32 / segments as f32;
                [pos(x, 0.), pos(x, 1.)]
            })
            .chain((0..=4).map(|i| {
                let y = i as f32 / 4.;
                [pos(0., y), pos(1., y)]
            })),
        Stroke::new(1., colors.border.alpha_multiply(0.55)),
    );
    ui.painter.stroke_segments(
        [[project(0., 0.), project(1., if cyclic { 0. } else { 1. })]],
        Stroke::new(1., colors.border),
    );
    let mut previous = project(0., values[0]);
    let samples = panko_media::color_curve(values, cyclic).expect("finite control points");
    ui.painter.stroke_segments(
        samples.enumerate().skip(1).map(|(i, y)| {
            let next = project(i as f32 / panko_media::CURVE_INTERVALS as f32, y);
            [std::mem::replace(&mut previous, next), next]
        }),
        Stroke::new(2., color),
    );
    for (node, value) in values.iter().enumerate() {
        let center = project(node as f32 / segments as f32, *value);
        let hit = Rect::from_center_size(center, Vec2::splat(20.));
        let action = Action::CurvePoint(index + 1 + node);
        let state = ui.control_state(action, hit, false, false);
        ui.register_control(
            action,
            &shrimply_i18n::text(&control.prefixes[node]),
            hit,
            state,
            Role::Slider,
        );
        let radius = if state.hovered || state.pressed {
            6.0
        } else {
            4.5
        };
        ui.painter.circle_filled(
            center,
            radius,
            if cyclic { hue_colors[node] } else { color },
        );
        ui.painter
            .circle_stroke(center, radius, Stroke::new(1.5, colors.view_bg));
    }
}

fn draw_parametric_eq_curve(
    ui: &mut Ui<'_>,
    ctx: &mut List<'_>,
    index: usize,
    bounds: Rect,
    control: &InspectorControl,
) {
    use nori_ui::{Role, canvas::Stroke};
    use panko_media::audio::{FilterResponse, svf_magnitude_db};
    let vals: [f32; 14] = if let Some((drag_idx, _, live)) = ctx.state.eq_drag
        && drag_idx == index
    {
        live
    } else {
        let parsed: Vec<f32> = control
            .components
            .iter()
            .filter_map(|s| s.parse::<f32>().ok())
            .collect();
        let Ok(arr) = <[f32; 14]>::try_from(parsed) else {
            return;
        };
        arr
    };
    if bounds.width() < 24. || bounds.height() < 24. {
        return;
    }
    let colors = ui.theme.colors;
    let pad = 8.0_f32;
    let plot = Rect::from_xywh(
        bounds.left() + pad,
        bounds.top() + pad,
        (bounds.width() - pad * 2.).max(1.),
        (bounds.height() - pad * 2.).max(1.),
    );
    let min_log = 20.0_f32.ln();
    let max_log = 20_000.0_f32.ln();
    let freq_x = |f: f32| {
        let t = ((f.clamp(20., 20_000.).ln() - min_log) / (max_log - min_log)).clamp(0., 1.);
        plot.left() + t * plot.width()
    };
    let db_y = |db: f32| {
        let t = ((24.0 - db.clamp(-24., 24.)) / 48.0).clamp(0., 1.);
        plot.top() + t * plot.height()
    };
    let sr = 48_000.0_f32;
    let hp_active = vals[0] > 20.5;
    let total_db = |f: f32| -> f32 {
        let mut db = 0.0_f32;
        if hp_active {
            db += svf_magnitude_db(FilterResponse::HighPass, sr, vals[0], vals[1], 0.0, f);
        }
        db += svf_magnitude_db(FilterResponse::LowShelf, sr, vals[2], vals[4], vals[3], f);
        db += svf_magnitude_db(FilterResponse::Bell, sr, vals[5], vals[7], vals[6], f);
        db += svf_magnitude_db(FilterResponse::Bell, sr, vals[8], vals[10], vals[9], f);
        db += svf_magnitude_db(
            FilterResponse::HighShelf,
            sr,
            vals[11],
            vals[13],
            vals[12],
            f,
        );
        db.clamp(-24., 24.)
    };
    ui.with_clip(bounds, |ui| {
        ui.painter.rect_filled(bounds, 6.0, colors.view_bg);
        ui.painter
            .rect_stroke(bounds, 6.0, Stroke::new(1.0, colors.border));
        let grid_color = colors.border.alpha_multiply(0.55);
        let grid_segs: Vec<[panko::Vec2; 2]> =
            [50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0]
                .into_iter()
                .map(|f| {
                    let x = freq_x(f);
                    [panko::vec2(x, plot.top()), panko::vec2(x, plot.bottom())]
                })
                .chain([-12.0, 12.0].into_iter().map(|db| {
                    let y = db_y(db);
                    [panko::vec2(plot.left(), y), panko::vec2(plot.right(), y)]
                }))
                .collect();
        ui.painter
            .stroke_segments(grid_segs, Stroke::new(1.0, grid_color));
        let zero_y = db_y(0.0);
        ui.painter.stroke_segments(
            [[
                panko::vec2(plot.left(), zero_y),
                panko::vec2(plot.right(), zero_y),
            ]],
            Stroke::new(1.0, colors.border),
        );
        let steps = 96_usize;
        let pts: Vec<panko::Vec2> = (0..=steps)
            .map(|s| {
                let frac = s as f32 / steps as f32;
                let f = (min_log + frac * (max_log - min_log)).exp();
                panko::vec2(freq_x(f), db_y(total_db(f)))
            })
            .collect();
        let fill_color = colors.accent_bg.alpha_multiply(0.16);
        let step_w = (plot.width() / steps as f32).ceil().max(1.0);
        for pt in &pts {
            let top = pt.y.min(zero_y);
            let h = (pt.y - zero_y).abs();
            if h > 0.5 {
                ui.painter
                    .rect_filled(Rect::from_xywh(pt.x, top, step_w, h), 0.0, fill_color);
            }
        }
        ui.painter.stroke_segments(
            pts.windows(2).map(|w| [w[0], w[1]]),
            Stroke::new(2.0, colors.accent_bg),
        );
        ctx.state.eq_plots.insert(index, ui.surface_bounds(plot));
        let plot_state = ui.control_state(Action::EqPlot(index), plot, false, false);
        ui.register_control(
            Action::EqPlot(index),
            &shrimply_i18n::text("Parametric EQ Frequency Response"),
            plot,
            plot_state,
            Role::Slider,
        );
        let nodes = [
            ("High-pass filter", vals[0], 0.0, vals[1], Color::RED2),
            ("Low frequencies", vals[2], vals[3], vals[4], Color::ORANGE2),
            ("Low mids", vals[5], vals[6], vals[7], Color::YELLOW2),
            ("High mids", vals[8], vals[9], vals[10], Color::GREEN2),
            (
                "High frequencies",
                vals[11],
                vals[12],
                vals[13],
                Color::BLUE2,
            ),
        ];
        let dragged_band = ctx
            .state
            .eq_drag
            .filter(|(idx, _, _)| *idx == index)
            .map(|(_, b, _)| b);
        let mut active_readout = None;
        for (band, (name, f, g, q, color)) in nodes.into_iter().enumerate() {
            let center = panko::vec2(freq_x(f), db_y(g));
            let hit = Rect::from_xywh(center.x - 9.0, center.y - 9.0, 18.0, 18.0);
            let action = Action::EqBand(index, band);
            let state = ui.control_state(action, hit, dragged_band == Some(band), false);
            let name = shrimply_i18n::text(name);
            ui.register_control(action, &name, hit, state, Role::Slider);
            let active = dragged_band == Some(band) || state.hovered || state.pressed;
            let radius = if active { 6.0 } else { 4.5 };
            if active {
                ui.painter
                    .circle_filled(center, 9.0, color.alpha_multiply(0.25));
                let freq_str = if f >= 1_000.0 {
                    format!("{:.2} kHz", f / 1_000.0)
                } else {
                    format!("{f:.0} Hz")
                };
                active_readout = Some(if band == 0 {
                    format!("{name}: {freq_str} · Q {q:.2}")
                } else {
                    format!("{name}: {freq_str} · {g:+.1} dB · Q {q:.2}")
                });
            }
            ui.painter.circle_filled(center, radius, color);
            ui.painter
                .circle_stroke(center, radius, Stroke::new(1.5, colors.view_bg));
        }
        if let Some(readout) = active_readout {
            ui.label(
                Rect::from_xywh(
                    plot.left() + 4.0,
                    plot.top() + 2.0,
                    plot.width() - 8.0,
                    16.0,
                ),
                &readout,
                11.0,
            );
        }
    });
}

fn draw_color_grading(
    ui: &mut Ui<'_>,
    ctx: &mut List<'_>,
    index: usize,
    bounds: Rect,
    control: &InspectorControl,
) {
    let Some(modifier_id) = control.target_id else {
        return;
    };
    let values = ctx
        .state
        .grading_live
        .filter(|(id, _)| *id == modifier_id)
        .map(|(_, v)| v)
        .unwrap_or_else(|| property::grading_values_from_control(control));
    let picking = ctx.state.grading_wb_pick == Some((index, modifier_id));
    let state = ctx.state.grading_states.entry(modifier_id).or_default();
    state.bypassed = !control.value_editable();
    state.picking_white_balance = picking;
    state.show(ui, bounds, &values, |action| {
        Action::ColorGrading(index, action)
    });
}
