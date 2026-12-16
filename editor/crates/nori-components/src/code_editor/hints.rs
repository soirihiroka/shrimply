//! Independent language popups share positioning, clipping and scrolling.
use super::*;
use ebi_editor::surface::code_popup;
use nori::animation::Instant;
use std::ops::Range;

pub(super) const MARKER_WIDTH: f32 = 18.;

#[derive(Default)]
pub(super) struct Hints {
    help: Option<HintBox>,
    details: Option<HintBox>,
    pub(super) hover: Option<HintBox>,
    leave_at: Option<Instant>,
}

pub(super) struct HintBox {
    bounds: Rect,
    text: String,
    pub(super) offset: f32,
    pub(super) limit: f32,
}

impl Hints {
    pub(super) fn contains(&self, p: Vec2) -> bool {
        [&self.hover, &self.details, &self.help]
            .into_iter()
            .flatten()
            .any(|h| h.bounds.contains(p))
    }
    pub(super) fn at_mut(&mut self, p: Vec2) -> Option<&mut HintBox> {
        [&mut self.hover, &mut self.details, &mut self.help]
            .into_iter()
            .flatten()
            .find(|h| h.bounds.contains(p))
    }
}

#[derive(Default)]
struct Hint {
    heading: String,
    body: String,
    active: Range<usize>,
    problem: Option<usize>,
    beside: bool,
}

impl CodeEditor {
    pub fn type_hint<A: Copy + Eq + Hash>(
        &mut self,
        ui: &mut Frame<'_, A, ResolvedTheme>,
        bounds: Rect,
        server: &mut crate::lsp::LanguageServer,
    ) -> Result<(), String> {
        let previous = std::mem::take(&mut self.assistance.hints);
        self.assistance.bulb = None;
        self.assistance.quick_fix = None;
        if !self.editor.focused()
            || self.editor.find_focused()
            || !ui.controls.window_active
            || self.draw_assistance(ui, bounds)
        {
            self.hover = None;
            return Ok(());
        }
        let now = Instant::now();
        let menu = self
            .editor
            .completion_popup
            .map(|p| p.bounds.translated(bounds.min));
        let caret = self.editor.caret_rect().translated(bounds.min);

        let mut occupied: Vec<_> = menu
            .into_iter()
            .chain(self.editor.find_bounds().map(|r| r.translated(bounds.min)))
            .collect();
        let steady = self
            .editor
            .scroll_axes
            .iter()
            .all(|list| list.overscroll() == 0.)
            && self.editor.composition_utf16().is_none();
        if steady
            && server.has_fixes(&self.editor)
            && let Some(stamp) = self.editor.input_stamp()
        {
            let rect = Rect::from_center_size(
                vec2(bounds.left() + MARKER_WIDTH / 2. + 2., caret.center().y),
                Vec2::splat(MARKER_WIDTH),
            );
            if rect.top() >= bounds.top()
                && rect.bottom() <= bounds.bottom()
                && !occupied
                    .iter()
                    .any(|r| !crate::math::is_empty(crate::math::clipped(rect, Some(*r))))
            {
                if ui.pointer.position.is_some_and(|p| rect.contains(p)) {
                    ui.painter
                        .rect_filled(rect, 4., ui.theme.colors.view_fg.alpha_multiply(0.10));
                }
                crate::icon(
                    &ui.painter,
                    "lightbulb-modern-symbolic",
                    rect.outset(Vec2::splat(-1.)),
                    ui.theme.colors.accent_orange_standalone,
                );
                self.assistance.bulb = Some((rect.translated(-bounds.min), stamp));
                occupied.push(rect);
            }
        }
        let mut help = Hint::default();
        if let Some(location) = &self.assistance.peek
            && let Some(src) = server.source(&location.uri)
        {
            let r = &location.range;
            let start = src[..r.start].rfind('\n').map_or(0, |i| i + 1);
            let end = src[r.end..]
                .match_indices('\n')
                .nth(4)
                .map_or(src.len(), |(i, _)| r.end + i);
            help.heading.push_str(&src[start..end]);
            help.active = r.start - start..r.end - start;
            help.body = location.uri.rsplit('/').next().unwrap().to_owned();
        } else if let Some(signature) = &self.assistance.signature
            && bounds.contains(caret.center())
        {
            help.active = signature.active.clone().unwrap_or_default();
            help.heading.push_str(&signature.label);
            help.body = if signature.count > 1 {
                format!(
                    "↑ ↓  {} of {}   {}",
                    signature.index + 1,
                    signature.count,
                    signature.documentation
                )
            } else {
                signature.documentation.clone()
            };
        }
        if !help.heading.is_empty() {
            self.assistance.hints.help =
                self.draw_hint(ui, bounds, caret, &mut occupied, previous.help, help)?;
        }
        if let Some(menu) = menu
            && let Some((_, selected)) = self.editor.completion()
        {
            let detail = server
                .completion_info(selected)
                .map_or("", |(_, text)| text);
            let doc = server.completion_documentation(selected).unwrap_or("");
            if !doc.is_empty() || FontId::monospace().width(detail) >= menu.width() * 0.6 {
                let hint = Hint {
                    heading: detail.to_owned(),
                    body: doc.to_owned(),
                    beside: true,
                    ..Default::default()
                };
                // Keep documentation off the current line when it stacks above the list.
                let reserved = occupied.len();
                occupied.push(Rect::from_min_max(
                    vec2(menu.left(), caret.top()),
                    vec2(menu.right(), caret.bottom()),
                ));
                self.assistance.hints.details =
                    self.draw_hint(ui, bounds, menu, &mut occupied, previous.details, hint)?;
                occupied.swap_remove(reserved);
            }
        }
        if self.assistance.dismissed_hover != ui.pointer.position {
            self.assistance.dismissed_hover = None;
        }
        let pointer = ui.pointer.position.filter(|&point| {
            steady
                && !ui.pointer.pressed
                && !ui.controls.touch
                && bounds.contains(point)
                && Some(point) != self.assistance.dismissed_hover
                && !occupied.iter().any(|r| r.contains(point))
        });
        let target = pointer.map(|point| {
            if let Some(hint) = &previous.hover
                && let Some((origin, _)) = self.hover
            {
                if crate::math::approaching_hint(origin, point, hint.bounds.translated(bounds.min))
                {
                    return origin;
                }
                // Allow a short detour without extending the deadline on each move.
                let leave_at = previous
                    .leave_at
                    .unwrap_or_else(|| now + std::time::Duration::from_millis(250));
                if now < leave_at {
                    self.assistance.hints.leave_at = Some(leave_at);
                    ui.controls.redraw_at(leave_at);
                    return origin;
                }
            }
            point
        });
        let mut byte = self.assistance.pinned;
        let target = if byte.is_some() {
            Some(caret.center())
        } else {
            target
        };
        if byte.is_none()
            && let Some(point) = target
        {
            if let Some((previous, deadline)) = self.hover
                && point == previous
            {
                if now < deadline {
                    ui.controls.redraw_at(deadline);
                } else {
                    byte = self.editor.source_glyph(point - bounds.min);
                }
            } else {
                let deadline = now + std::time::Duration::from_millis(400);
                self.hover = Some((point, deadline));
                ui.controls.redraw_at(deadline);
            }
        } else {
            self.hover = None;
        }
        let symbol = byte.filter(|&at| {
            self.editor.source()[at..]
                .starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | '$'))
        });
        server.hover(&self.editor, symbol)?;

        if let (Some(point), Some(at)) = (target, byte) {
            let anchor = Rect::from_center_size(point, vec2(0., FontId::monospace().line_height()));
            let hint = if let Some(d) = self.editor.diagnostic_at(at) {
                Hint {
                    body: d.message.clone(),
                    problem: Some(at),
                    ..Default::default()
                }
            } else if let Some((ty, docs)) = server.hover_info() {
                Hint {
                    heading: ty.to_owned(),
                    body: docs.to_owned(),
                    ..Default::default()
                }
            } else {
                return Ok(());
            };
            self.assistance.hints.hover =
                self.draw_hint(ui, bounds, anchor, &mut occupied, previous.hover, hint)?;
        }
        Ok(())
    }

    fn draw_hint<A: Copy + Eq + Hash>(
        &mut self,
        ui: &mut Frame<'_, A, ResolvedTheme>,
        bounds: Rect,
        anchor: Rect,
        occupied: &mut Vec<Rect>,
        previous: Option<HintBox>,
        hint: Hint,
    ) -> Result<Option<HintBox>, String> {
        let Hint {
            mut heading,
            body,
            active,
            problem,
            beside,
        } = hint;
        let style = popup_style(ui);
        let pad = vec2(
            style.row_padding + style.padding,
            style.padding + style.row_gap + 3.,
        );

        let foot = if problem.is_some() {
            style.row_height
        } else {
            0.
        };
        let minimum = vec2(
            bounds.width().min(150.),
            FontId::monospace().line_height() + pad.y * 2. + foot,
        );
        let Some(room) = crate::math::hint_room(bounds, anchor, occupied, beside, minimum) else {
            return Ok(None);
        };
        let width = (room.width() - 2. * pad.x).clamp(1., 460.);
        let code_len = heading.len();
        if !body.is_empty() {
            if !heading.is_empty() {
                heading.push('\n');
            }
            heading.push_str(&body);
        }
        let layout = self.editor.signature(&heading, code_len, width);
        let mut size = layout.size() + pad * 2.;
        if problem.is_some() {
            size.x = size.x.max(150.);
        }
        size.y += foot;

        let popup = if room.left() >= anchor.right() || room.right() <= anchor.left() {
            let size = size.min(room.size());
            let x = if room.right() <= anchor.left() {
                room.right() - size.x
            } else {
                room.left()
            };
            Rect::from_min_size(
                vec2(
                    x,
                    anchor
                        .top()
                        .clamp(room.top(), (room.bottom() - size.y).max(room.top())),
                ),
                size,
            )
        } else {
            code_popup(room, anchor, size, true)
        };
        occupied.push(popup);
        ui.menu_surface(popup, None, None, &style);
        let mut content = crate::math::inset_xy(popup, pad.x, pad.y);
        content.max.y -= foot;

        let local = popup.translated(-bounds.min);
        let limit = (layout.size().y - content.height()).max(0.);
        let offset = previous
            .filter(|h| h.bounds == local && h.text == heading)
            .map_or(0., |h| h.offset.min(limit));
        layout.draw_active(
            ui.painter.canvas(),
            content,
            active,
            ui.colors().primary.alpha_multiply(0.26),
            offset,
        )?;
        if let Some(at) = problem {
            let action = crate::math::hbar(content, content.bottom(), foot);
            self.assistance.quick_fix = Some((action.translated(-bounds.min), at));
            ui.painter.draw_ellipsized(
                action,
                "Quick Fix…",
                FontId::body(),
                ui.theme.colors.accent_blue_standalone,
            );
        }
        Ok(Some(HintBox {
            bounds: local,
            text: heading,
            offset,
            limit,
        }))
    }
}
