use super::*;
use crate::editor::layout::{GAP, scope_body};
use nori_ui::{ButtonColor, Paragraph, Role, ScrollView, canvas::Stroke};
use shrimply_components_nori::{
    color::color_hex,
    tree::{ROW_HEIGHT, Row},
};
use shrimply_i18n::text;
use shrimply_preview_render_core::scopes::{Context as ScopeContext, Mode, Pane, Tree};

pub(super) fn draw(
    editor: &mut Editor,
    ui: &mut Ui<'_>,
    layout: &Layout,
    ctx: &mut Context<'_>,
    bounds: Rect,
) {
    if bounds.width() <= 0. {
        return;
    }
    ui.painter.rect_filled(bounds, 0., ui.theme.colors.view_bg);
    let body = scope_body(bounds);
    let scope = editor.draw_scope(ctx.gpu, ui, body, ctx.scale);
    report_draw_error(ctx.toasts, &mut editor.layers.scope_error, scope.err());
    let header = Rect::from_min_max(bounds.min, vec2(bounds.right(), body.top()));
    ui.with_clip(header, |ui| tabs(&editor.scope, ui, header));
    if editor.scope.is_console() {
        ui.with_clip(body, |ui| console(editor, ui, body));
        return;
    }
    if !editor.scope.is_ebi() {
        return;
    }
    let tree = &mut editor.scope.tree;
    let Some(split) = &layout.elements else {
        // The selected clip changed while synchronizing this frame.
        ui.controls.animating = true;
        return;
    };
    elements(tree, ui, split.leading);
    properties(tree, ui, split.trailing);
    let hovering = tree.hover.is_some();
    if let Some(quad) = tree.highlight()
        && !layout.preview_covered()
        && layout.preview.size().min_element() > 0.
    {
        let view = editor.element_layout(layout.preview);
        let points = quad.map(|p| layout.preview.min + view.viewport.canvas_point_to_screen(p));
        let color = ui.theme.colors.accent_bg;
        ui.painter
            .with_clip_rect(view.clip_rect.translated(layout.preview.min))
            .with_clip_rect(view.viewport.content_rect.translated(layout.preview.min))
            .convex_polygon(
                &points,
                if hovering {
                    color.alpha_multiply(0.12)
                } else {
                    Color::TRANSPARENT
                },
                Stroke::new(1.5, color),
            );
    }
}

fn tabs(scope: &Pane, ui: &mut Ui<'_>, header: Rect) {
    let (context, active) = scope.menu();
    let colors = ui.theme.colors;
    ui.painter.rect_filled(header, 0., colors.headerbar_bg);
    ui.painter.rect_filled(
        Rect::from_xywh(header.left(), header.bottom() - 1., header.width(), 1.),
        0.,
        colors.border,
    );
    let mut bar = header.outset(Vec2::splat(-GAP / 2.));
    if bar.width() < BUTTON {
        return;
    }
    if context == Some(ScopeContext::Ebi) && bar.width() >= BUTTON * 2. {
        let label = text("Select element in preview");
        ui.draw(
            Button::new(&label, Action::PickElement)
                .style(ButtonStyle::TEXT)
                .tooltip(&label)
                .selected(scope.tree.picking)
                .disabled(scope.is_ebi() && scope.tree.elements.is_empty() && !scope.tree.picking)
                .child(Icon::new("pointer-left-symbolic")),
            Rect::from_xywh(bar.left(), bar.top(), BUTTON, BUTTON),
        );
        bar.min.x += BUTTON;
    }

    let mut total = 0.;
    let mut active_width = 0.;
    let tabs = Mode::ALL.map(|mode| {
        let label = if mode == Mode::Selection && context == Some(ScopeContext::Ebi) {
            text("Elements")
        } else {
            mode.menu_label(context)?
        };
        let label = ui.scratch.text(&label);
        let selected = mode == active;
        let tab = Button::new(label, Action::Scope(mode))
            .font(FontId::body())
            .style(ButtonStyle::TEXT)
            .role(Role::Tab)
            .tooltip(label)
            .selected(selected);
        let width = tab.preferred_width().max(BUTTON);
        total += width;
        if selected {
            active_width = width;
        }
        Some((selected, tab, width))
    });
    let overflow = total > bar.width();
    if overflow {
        bar.max.x -= BUTTON;
    }
    // Keep the longest leading run that fits alongside the selected tab.
    let mut spare = bar.width() - active_width;
    for (selected, mut tab, width) in tabs.into_iter().flatten() {
        if !selected {
            spare -= width;
            if spare < 0. {
                continue;
            }
        }
        let width = width.min(bar.width());
        if width < BUTTON {
            break;
        }
        let rect = Rect::from_xywh(bar.left(), bar.top(), width, BUTTON);
        if selected {
            tab = tab.color(ButtonColor::Primary);
            ui.painter.rect_filled(
                Rect::from_xywh(
                    rect.left() + GAP / 2.,
                    header.bottom() - 3.,
                    width - GAP,
                    3.,
                ),
                1.5,
                colors.accent_bg,
            );
        }
        ui.draw(tab, rect);
        bar.min.x += width;
    }
    if overflow {
        let label = text("More tabs");
        ui.draw(
            Button::new(&label, Action::ScopeMenu)
                .style(ButtonStyle::TEXT)
                .tooltip(&label)
                .child(Icon::new("view-more-horizontal-symbolic")),
            Rect::from_xywh(bar.right(), bar.top(), BUTTON, BUTTON),
        );
    }
}

fn console(editor: &mut Editor, ui: &mut Ui<'_>, mut bounds: Rect) {
    let entries = &editor.console.entries;
    let list = &mut editor.console_scroll;
    let colors = ui.theme.colors;
    if bounds.width() < BUTTON * 2. || bounds.height() < BUTTON {
        list.detach();
        return;
    }
    let mut right = bounds.right();
    for (key, action, icon) in [
        ("Clear", Action::ClearConsole, "edit-clear-all-symbolic"),
        ("Copy", Action::CopyConsole, "edit-copy-symbolic"),
    ] {
        let label = text(key);
        right -= BUTTON;
        ui.draw(
            Button::new(&label, action)
                .style(ButtonStyle::TEXT)
                .tooltip(&label)
                .disabled(entries.is_empty())
                .child(Icon::new(icon)),
            Rect::from_xywh(right, bounds.top(), BUTTON, BUTTON),
        );
    }
    bounds.min.y += BUTTON;
    if entries.is_empty() {
        list.set_extent(0., bounds.height());
        list.detach();
        ui.painter.centered_text_ellipsized(
            bounds,
            &text("No log messages"),
            FontId::body(),
            colors.view_fg,
        );
        return;
    }
    let props = (editor.console.revision, list.offset(), list.stretch());
    editor
        .layers
        .console
        .draw(ui, bounds, &props, |ui, bounds| {
            let font = FontId::monospace();
            let line = font.line_height().ceil();
            let mut height = 0.;
            let rows = entries
                .iter()
                .map(|(level, message)| {
                    let paragraph =
                        Paragraph::new(message, font, bounds.width() - 2. * GAP, line, false);
                    let y = height;
                    height += paragraph.extent() + GAP;
                    (level, paragraph, y)
                })
                .collect::<Vec<_>>();
            let following = list.offset() >= list.limit() && !list.dragging();
            list.set_extent(height, bounds.height());
            if following {
                list.reveal(height..height);
            }
            let offset = list.displaced_offset(ui.theme.scroll_behavior());
            ScrollView::new(bounds)
                .scrolled(list)
                .clip(ui, |ui, content| {
                    for (level, paragraph, y) in rows {
                        let top = content.top() + y - offset;
                        if top >= content.bottom() {
                            break;
                        }
                        if top + paragraph.extent() + GAP <= content.top() {
                            continue;
                        }
                        let color = match *level {
                            tracing::Level::ERROR => colors.error,
                            tracing::Level::WARN => colors.warning,
                            tracing::Level::DEBUG | tracing::Level::TRACE => {
                                colors.accent_slate_standalone
                            }
                            _ => colors.view_fg,
                        };
                        ui.painter.rect_filled(
                            Rect::from_xywh(content.left(), top, content.width(), 1.),
                            0.,
                            colors.border,
                        );
                        paragraph.draw(
                            &ui.painter,
                            vec2(content.left() + GAP, top + GAP / 2.),
                            color,
                        );
                    }
                });
        });
    ScrollView::new(bounds).overlay(ui, list);
}

fn elements(tree: &mut Tree, ui: &mut Ui<'_>, bounds: Rect) {
    if !tree.picking {
        tree.hover = None;
    }
    if tree.visible.is_empty() {
        tree.list.detach();
        ui.label(
            bounds.outset(vec2(-GAP, 0.)),
            &text("No visible Ebi elements"),
            13.,
        );
        return;
    }
    ScrollView::new(bounds)
        .scrolled(&tree.list)
        .clip(ui, |ui, content| {
            for (row, rect) in tree
                .list
                .cells(content, tree.visible.len(), ROW_HEIGHT, 0., 0.)
            {
                let index = tree.visible[row];
                let element = &tree.elements[index];
                let kind = element.kind.unwrap_or("Group");
                let class = tree
                    .source
                    .as_ref()
                    .and_then(|s| s.element_utilities(&element.id));
                let label = match class {
                    Some(class) => format!("<{kind} class=\"{class}\">"),
                    None => format!("<{kind}>"),
                };
                let row = Row {
                    label: &label,
                    depth: element.depth,
                    expanded: tree.expanded(index),
                };
                let mut target = rect;
                let mut hovered = false;
                if let Some(open) = row.expanded {
                    target.min.x = row.label_left(rect).min(rect.right());
                    let arrow = Rect::from_min_max(rect.min, vec2(target.left(), rect.bottom()));
                    let action = Action::FoldElement(index);
                    let state = ui.control_state(action, arrow, open, false);
                    ui.register_control(action, &label, arrow, state, Role::DisclosureTriangle);
                    hovered = state.hovered || state.focused;
                }
                let selected = tree.selected == Some(index);
                let action = Action::SelectElement(index);
                let state = ui.control_state(action, target, selected, false);
                ui.register_control(action, &label, target, state, Role::ListBoxOption);
                hovered |= state.hovered || state.focused;
                if hovered && !tree.picking {
                    tree.hover = Some(index);
                }
                if selected {
                    ui.painter.rect_filled(
                        rect,
                        0.,
                        ui.theme.colors.accent_bg.alpha_multiply(0.24),
                    );
                }
                let colors = ui.theme.colors;
                let mut area = row.draw_disclosure(
                    &ui.painter,
                    rect,
                    colors.view_fg,
                    hovered || tree.hover == Some(index),
                );
                let font = FontId::monospace();
                if let Some((tag, value)) = label.split_once(" class=") {
                    for (part, color) in [
                        (tag, colors.accent_blue_standalone),
                        (" class=", colors.accent_teal_standalone),
                        (value, colors.accent_green_standalone),
                    ] {
                        ui.painter.text_ellipsized(area, part, font, color);
                        area.min.x += font.width(part);
                        if area.width() <= 0. {
                            break;
                        }
                    }
                } else {
                    ui.painter
                        .text_ellipsized(area, &label, font, colors.accent_blue_standalone);
                }
            }
        });
    ScrollView::new(bounds).overlay(ui, &mut tree.list);
}

fn properties(tree: &mut Tree, ui: &mut Ui<'_>, bounds: Rect) {
    let Some(element) = tree.selected.and_then(|i| tree.elements.get(i)) else {
        tree.properties.detach();
        return;
    };
    let colors = &ui.theme.colors;
    let mut header = bounds;
    header.max.y = (bounds.top() + ROW_HEIGHT).min(bounds.bottom());
    ui.painter.rect_filled(header, 0., colors.sidebar_bg);
    let kind = element.kind.unwrap_or("Group");
    let mut selector = header.outset(vec2(-GAP, 0.));
    let font = FontId::monospace();
    ui.painter.text_ellipsized(
        selector,
        kind,
        font.semibold(),
        colors.accent_blue_standalone,
    );
    selector.min.x += font.semibold().width(kind) + GAP;
    if selector.width() > 0. {
        ui.painter.text_ellipsized_start(
            selector,
            format!("#{}", element.id),
            font,
            colors.sidebar_fg,
        );
    }
    let mut rows = Vec::new();
    for (key, stops) in [("fill", &element.fill), ("stroke", &element.stroke)] {
        for &[r, g, b, a, offset] in stops.iter() {
            let color = Color::<u8>::from_srgba([r, g, b, a]);
            let mut value = color_hex(color, color.a != u8::MAX);
            if stops.len() > 1 {
                value.push_str(&format!("  {:.1}%", offset * 100.));
            }
            rows.push((key, value, Some(Color::from(color))));
        }
    }
    if let Some(opacity) = element.opacity {
        rows.push(("opacity", format!("{opacity:.2}"), None));
    }
    let [origin, right, _, bottom] = element.quad.map(Vec2::from_array);
    for (key, value) in [
        ("x", origin.x),
        ("y", origin.y),
        ("width", origin.distance(right)),
        ("height", origin.distance(bottom)),
    ] {
        rows.push((key, format!("{value:.1}px"), None));
    }
    if let Some(source) = &tree.source {
        if let Some(class) = source.element_utilities(&element.id) {
            rows.push(("class", class.to_owned(), None));
        }
        if let Some((path, line, column)) = source.element_location(&element.id) {
            rows.push(("source", format!("{path}:{line}:{column}"), None));
        }
    }
    let viewport = Rect::from_min_max(vec2(bounds.left(), header.bottom()), bounds.max);
    let width = font.width("opacity: ").min(viewport.width() * 0.45);
    let cells = tree
        .properties
        .cells(viewport, rows.len(), font.line_height().ceil() + 4., 0., 0.);
    let painter = ui.painter.with_clip_rect(viewport);
    for (index, rect) in cells {
        let (key, value, swatch) = &rows[index];
        let mut rect = rect.outset(vec2(-GAP, 0.));
        painter.text_ellipsized(rect, format!("{key}:"), font, colors.accent_teal_standalone);
        rect.min.x += width;
        if let Some(color) = swatch {
            let chip =
                Rect::from_center_size(vec2(rect.left() + 6., rect.center().y), Vec2::splat(12.));
            painter.rect_filled(chip, 2., *color);
            painter.rect_stroke(chip, 2., Stroke::new(1., colors.border));
            rect.min.x += ICON_SIZE;
        }
        if *key == "source" {
            painter.text_ellipsized_start(rect, value, font, colors.accent_slate_standalone);
        } else {
            let color = if *key == "class" {
                colors.accent_green_standalone
            } else {
                colors.accent_orange_standalone
            };
            painter.text_ellipsized(rect, value, font, color);
        }
    }
    drop(painter);
    ScrollView::new(viewport).overlay(ui, &mut tree.properties);
}
