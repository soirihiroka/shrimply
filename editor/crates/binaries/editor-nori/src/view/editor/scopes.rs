use super::*;
use crate::editor::layout::{GAP, scope_body};
use nori_ui::{Role, ScrollView, canvas::Stroke};
use shrimply_components_nori::{
    color::color_hex,
    tree::{ROW_HEIGHT, Row},
};
use shrimply_i18n::text;
use shrimply_preview_render_core::scopes::Tree;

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
    if let Err(error) = editor.draw_scope(ctx.gpu, ui, scope_body(bounds), ctx.scale) {
        *ctx.status = error;
    }
    let (context, mode) = editor.scope.menu();
    let ebi = editor.scope.is_ebi();
    let tree = &mut editor.scope.tree;
    ui.with_clip(bounds, |ui| {
        let mut bar = Rect::from_xywh(
            bounds.left() + GAP,
            bounds.top() + GAP / 2.,
            (bounds.width() - 2. * GAP).max(0.),
            BUTTON,
        );
        if ebi {
            let label = text("Select element in preview");
            ui.draw(
                Button::new(&label, Action::PickElement)
                    .style(ButtonStyle::TEXT)
                    .tooltip(&label)
                    .selected(tree.picking)
                    .disabled(tree.elements.is_empty())
                    .child(Icon::new("pointer-left-symbolic")),
                Rect::from_xywh(bar.left(), bar.top(), BUTTON, BUTTON),
            );
            bar.min.x += BUTTON + GAP / 2.;
        }
        if bar.width() >= BUTTON {
            let label = mode.menu_label(context).expect("active scope mode");
            ui.draw(
                Button::new(&label, Action::ScopeMenu)
                    .style(ButtonStyle::SURFACE)
                    .tooltip(&label)
                    .trailing(Icon::new("pan-down-symbolic")),
                bar,
            );
        }
    });
    if !ebi {
        return;
    }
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
                row.draw(
                    &ui.painter,
                    rect,
                    ui.theme.colors.view_fg,
                    hovered || tree.hover == Some(index),
                );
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
    ui.painter.text_ellipsized(
        header.outset(vec2(-GAP, 0.)),
        format!("{kind}  #{}", element.id),
        FontId::monospace().semibold(),
        colors.sidebar_fg,
    );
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
    let font = FontId::monospace();
    let width = font.width("opacity: ").min(viewport.width() * 0.45);
    let cells = tree
        .properties
        .cells(viewport, rows.len(), font.line_height().ceil() + 4., 0., 0.);
    let painter = ui.painter.with_clip_rect(viewport);
    for (index, rect) in cells {
        let (key, value, swatch) = &rows[index];
        let mut rect = rect.outset(vec2(-GAP, 0.));
        painter.text_ellipsized(rect, format!("{key}:"), font, colors.accent_blue_standalone);
        rect.min.x += width;
        if let Some(color) = swatch {
            let chip =
                Rect::from_center_size(vec2(rect.left() + 6., rect.center().y), Vec2::splat(12.));
            painter.rect_filled(chip, 2., *color);
            painter.rect_stroke(chip, 2., Stroke::new(1., colors.border));
            rect.min.x += ICON_SIZE;
        }
        if *key == "source" {
            painter.text_ellipsized_start(rect, value, font, colors.view_fg);
        } else {
            painter.text_ellipsized(rect, value, font, colors.view_fg);
        }
    }
    drop(painter);
    ScrollView::new(viewport).overlay(ui, &mut tree.properties);
}
