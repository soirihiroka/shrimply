//! Stateful code editing on a Nori surface.
use crate::{
    Component, Frame, ResolvedTheme, Role, ScrollAxes, ScrollView, Theme,
    canvas::{Affine2, FontId, Rect, Vec2, vec2},
    text_entry::CursorTimer,
};
use ebi_editor::utf16_at_byte;
pub use ebi_editor::{
    Command,
    surface::{Editor, Language},
};
use nori_input::{Key, KeyState, KeyboardEvent, PointerInput, TouchPhase};
use std::hash::Hash;
#[cfg(feature = "lsp")]
mod assistance;

/// Keep one instance per document to retain its history, selection and viewport.
/// Route input to the focused editor and call `changed` after editing.
pub struct CodeEditor {
    pub editor: Editor,
    /// Maps surface coordinates into the last painted viewport.
    pub to_local: Affine2,
    /// Surface coordinates for IME candidate placement.
    pub caret: Rect,
    pub axes: Option<ScrollAxes>,
    blink: CursorTimer,
    pointer_position: Option<Vec2>,
    menu_scroll: f32,
    #[cfg(feature = "lsp")]
    assistance: assistance::Assistance,
    #[cfg(feature = "lsp")]
    hover: Option<(Vec2, nori::animation::Instant)>,
}

impl CodeEditor {
    pub fn new(editor: Editor) -> Self {
        Self {
            editor,
            to_local: Affine2::IDENTITY,
            caret: Rect::default(),
            axes: None,
            blink: CursorTimer::default(),
            pointer_position: None,
            menu_scroll: 0.,
            #[cfg(feature = "lsp")]
            assistance: Default::default(),
            #[cfg(feature = "lsp")]
            hover: None,
        }
    }

    pub fn focus(&mut self, focus: bool) -> bool {
        if self.editor.focused() == focus {
            return false;
        }
        if !focus {
            self.pointer_position = None;
            #[cfg(feature = "lsp")]
            {
                self.assistance = Default::default();
                self.hover = None;
            }
            self.editor.cancel_composition();
        }
        self.editor.focus(focus);
        self.blink.restart();
        true
    }

    /// Restart the caret and consume the document's dirty flag.
    pub fn changed(&mut self) -> bool {
        self.blink.restart();
        self.editor.changed()
    }

    pub fn pointer(&mut self, mut input: PointerInput, phase: TouchPhase) -> bool {
        if phase == TouchPhase::Begin {
            self.focus(true);
        }
        input.sample.position = self.to_local.transform_point2(input.sample.position);
        self.pointer_position = Some(input.sample.position);
        #[cfg(feature = "lsp")]
        if self.popup_pointer(input, phase) {
            return true;
        }
        self.editor.pointer_event(input.event(phase))
    }

    pub fn text_cursor(&mut self, position: Vec2) -> bool {
        let point = self.to_local.transform_point2(position);
        #[cfg(feature = "lsp")]
        if self.assistance.contains(point) {
            return self.prompt_entry().is_some();
        }
        self.editor.text_cursor(point)
    }

    pub fn scroll(&mut self, event: &nori_input::scroll::ScrollEvent, delta: Vec2) -> bool {
        if let Some(point) = self.pointer_position {
            #[cfg(feature = "lsp")]
            if self.scroll_assistance(point, event, delta.y) {
                return true;
            }
            if let Some(mut menu) = self.editor.completion_popup
                && menu.bounds.contains(point)
                && let Some((items, selected)) = self.editor.completion()
            {
                let next = scroll_choice(
                    event,
                    delta.y,
                    &mut self.menu_scroll,
                    &mut menu,
                    selected,
                    items.len(),
                );
                self.editor.completion_popup = Some(menu);
                if next != selected {
                    self.editor.select_completion(next)
                }
                return true;
            }
        }
        #[cfg(feature = "lsp")]
        {
            self.hover = None;
        }
        self.editor.scroll_event(event, delta)
    }

    pub fn commit(&mut self, text: &str) {
        #[cfg(feature = "lsp")]
        if self.assistance.filter_input(Some(text)) {
            return;
        }
        #[cfg(feature = "lsp")]
        if let Some(entry) = self.prompt_entry() {
            entry.insert(text);
            return;
        }
        self.editor.cancel_composition();
        self.editor.insert(text);
    }

    /// IME selections are byte offsets into the preedit string.
    pub fn preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        #[cfg(feature = "lsp")]
        if self.assistance.filtering() {
            return;
        }
        #[cfg(feature = "lsp")]
        if let Some(entry) = self.prompt_entry() {
            entry.set_preedit(text, cursor);
            return;
        }
        if text.is_empty() {
            self.editor.cancel_composition();
            return;
        }
        let (a, b) = cursor.unwrap_or((text.len(), text.len()));
        self.editor
            .compose_utf16(None, text, utf16_at_byte(text, a)..utf16_at_byte(text, b));
    }

    /// Default shortcuts for hosts without their own command registry.
    pub fn key(&mut self, input: KeyboardEvent, text: Option<&str>) -> bool {
        if input.state == KeyState::Pressed && self.editor.composition_utf16().is_none() {
            if let Some((items, selected)) = self.editor.completion()
                && let Some(next) = page_choice(
                    input.key,
                    self.editor.completion_popup,
                    selected,
                    items.len(),
                )
            {
                self.editor.select_completion(next);
                return true;
            }
            if self.editor.editing_shortcut(input) || self.editor.shortcut(input) {
                return true;
            }
            let m = input.modifiers;
            let command = match input.key {
                Key::Character('i' | 'I') if m.primary() && !m.alt && !m.shift => Command::Complete,
                Key::Character('z' | 'Z') if m.alt && !m.primary() => Command::ToggleWordWrap,
                Key::Space | Key::Character(' ') if (m.ctrl || m.primary()) && !m.alt => {
                    Command::Complete
                }
                _ if !m.primary() || m.alt => return self.edit_key(input, text),
                Key::Character('z' | 'Z') if !m.shift => Command::Undo,
                Key::Character('z' | 'Z' | 'y' | 'Y') => Command::Redo,
                Key::Character('/') => Command::ToggleComment,
                _ => return self.edit_key(input, text),
            };
            #[cfg(feature = "lsp")]
            if matches!(command, Command::Undo | Command::Redo)
                && !self.editor.find_focused()
                && self
                    .editor
                    .history_group(matches!(command, Command::Redo))
                    .is_some()
            {
                self.assistance.history = Some(matches!(command, Command::Redo));
                return true;
            }
            self.editor.command(command, false, false);
            return true;
        }
        self.edit_key(input, text)
    }

    /// Dispatch editing keys after the host resolves its own shortcuts.
    pub fn edit_key(&mut self, input: KeyboardEvent, text: Option<&str>) -> bool {
        let KeyboardEvent {
            key,
            modifiers,
            state,
            ..
        } = input;
        if state == KeyState::Released {
            return false;
        }
        if self.editor.composition_utf16().is_some() && key != Key::Escape {
            return true;
        }
        let primary = modifiers.primary() && !modifiers.alt;
        use Command::*;
        let command = match key {
            Key::ArrowLeft => Left,
            Key::ArrowRight => Right,
            Key::ArrowUp => Up,
            Key::ArrowDown => Down,
            Key::Home => Home,
            Key::End => End,
            Key::Delete => Delete,
            Key::Backspace => Backspace,
            Key::Enter => Newline,
            Key::Tab => Tab,
            Key::Escape => Dismiss,
            Key::Character('a' | 'A') if primary => SelectAll,
            Key::Character('d' | 'D') if primary && !modifiers.shift => {
                return self.editor.select_next_occurrence();
            }
            _ => {
                if !primary
                    && !modifiers.meta
                    && let Some(value) = text.filter(|value| !value.chars().any(char::is_control))
                {
                    self.editor.type_text(value);
                }
                return true;
            }
        };
        self.editor.command(command, modifiers.shift, primary) || key != Key::Escape
    }

    pub fn component<'a, A: Copy + Eq + Hash + 'a>(
        &'a mut self,
        action: A,
        label: &'a str,
    ) -> impl Component<A, ResolvedTheme> + 'a {
        self.component_with_ghost(action, label, |_| None)
    }

    /// Evaluate inline suggestions against the current layout after a resize.
    pub fn component_with_ghost<'a, A: Copy + Eq + Hash + 'a>(
        &'a mut self,
        action: A,
        label: &'a str,
        ghost: impl FnOnce(&mut Editor) -> Option<&'a str> + 'a,
    ) -> impl Component<A, ResolvedTheme> + 'a {
        self.view(action, label, 0., ghost, |_| None)
    }

    /// Reserve a toolbar and let glass themes sample the scrolling lines beneath it.
    /// Draw toolbar controls over the returned component.
    pub fn with_top_bar<'a, A: Copy + Eq + Hash + 'a>(
        &'a mut self,
        action: A,
        label: &'a str,
        height: f32,
    ) -> impl Component<A, ResolvedTheme> + 'a {
        self.view(action, label, height, |_| None, |_| None)
    }

    /// Include the language server's completion kinds and selected signature.
    #[cfg(feature = "lsp")]
    pub fn with_lsp<'a, A: Copy + Eq + Hash + 'a>(
        &'a mut self,
        action: A,
        label: &'a str,
        header: f32,
        server: Option<&'a crate::lsp::LanguageServer>,
    ) -> impl Component<A, ResolvedTheme> + 'a {
        self.view(
            action,
            label,
            header,
            |_| None,
            move |index| {
                let server = server?;
                let (kind, detail) = server.completion_info(index)?;
                Some((kind, detail, server.completion_prefix(index)))
            },
        )
    }

    fn view<'a, A: Copy + Eq + Hash + 'a>(
        &'a mut self,
        action: A,
        label: &'a str,
        header: f32,
        ghost: impl FnOnce(&mut Editor) -> Option<&'a str> + 'a,
        metadata: impl Fn(usize) -> Option<(u64, &'a str, usize)> + 'a,
    ) -> impl Component<A, ResolvedTheme> + 'a {
        move |ui: &mut Frame<'_, A, ResolvedTheme>, outer: Rect| {
            let view = ScrollView::new(outer).edge_insets(header, 0.);
            let bounds = view.safe_viewport();
            if crate::math::is_empty(bounds) {
                return;
            }
            self.to_local =
                Affine2::from_translation(-bounds.min) * ui.surface_transform().inverse();
            ui.register_control(
                action,
                label,
                bounds,
                Default::default(),
                Role::MultilineTextInput,
            );
            let editor = &mut self.editor;
            editor.themed_viewport(
                bounds.width(),
                bounds.height(),
                ui.theme,
                FontId::monospace().resolved_size(),
            );
            let [x, y] = &mut editor.scroll_axes;
            crate::scrollbar::scroll_offset(ui, x);
            let offset = crate::scrollbar::scroll_offset(ui, y);
            let visible = editor.focused()
                && ui.controls.window_active
                && editor.composition_utf16().is_none()
                && editor.selected_text().is_empty();
            let (alpha, deadline) = self.blink.alpha(visible, ui.controls.cursor_blink);
            if let Some(at) = deadline {
                ui.controls.redraw_at(at);
            }
            let ghost = ghost(editor);
            let canvas = ui.painter.canvas();
            canvas.save();
            canvas.translate(bounds.min);
            let stretch =
                Vec2::from_array(editor.scroll_axes.each_ref().map(|list| list.stretch()));
            let underlap = if ui.theme.header_style().glass_actions && offset > 0. {
                header
            } else {
                0.
            };
            let local = Rect::from_min_size(Vec2::ZERO, bounds.size());
            let result =
                ScrollView::new(local).stretch_layer(canvas, editor.text_bounds(), stretch, || {
                    editor.draw(canvas, ghost, alpha, underlap)
                });
            let animating = editor.draw_indicators(canvas, |at| ui.controls.redraw_at(at));
            ui.controls.animating |= animating;
            canvas.restore();
            match result {
                Ok(animating) => ui.controls.animating |= animating,
                Err(error) => ui.label(bounds, &error, 13.),
            }
            let [x, y] = &mut editor.scroll_axes;
            if header > 0. {
                view.paint_edge_effects(ui, y);
                ui.draw(crate::scroll_effect::Undershoot(y), bounds);
            }
            view.paint_overscroll(ui, crate::scrollbar::Axis::Horizontal, x);
            view.paint_overscroll(ui, crate::scrollbar::Axis::Vertical, y);
            let caret = editor.caret_rect().translated(bounds.min);
            self.caret = ui.surface_bounds(caret);
            let (viewport, content) = editor.scroll_extents();
            self.axes = ScrollAxes::overflow(content.into(), viewport.into());
            let previous = editor.completion_popup.take();
            if editor.focused()
                && !editor.find_focused()
                && bounds.contains(caret.center())
                && let Some((items, selected)) = editor.completion()
            {
                let style = ui.theme.dropdown_style();
                let font = FontId::monospace();
                let row = style.row_height.max(font.line_height() + style.row_gap);
                let pad = style.padding;
                let icon_space = style.indicator_size + style.indicator_gap;
                let chrome = 2. * (pad + style.row_padding) + icon_space;
                let mut room = bounds;
                room.min.y += editor.text_bounds().top();
                let available = (caret.top() - room.top()).max(room.bottom() - caret.bottom());
                let count = (((available - 2. * pad - 4.) / row) as usize)
                    .min(9)
                    .min(items.len());
                if count == 0 || room.width() <= chrome {
                    editor.command(Command::Dismiss, false, false);
                    return;
                }
                let first = first_choice(previous, selected, count, items.len());
                let choices = &items[first..first + count];
                let width = items
                    .iter().take(64)
                    .map(|item| font.width(&item.name))
                    .fold(0., f32::max)
                    .ceil()
                    // Reserve a type column before the asynchronous answer
                    // arrives so that navigating suggestions never moves the menu.
                    + chrome + font.resolved_size() * 6.;
                let size = vec2(
                    width.max(style.minimum_width).min(360.),
                    2. * pad + row * count as f32,
                );
                let popup = crate::math::code_popup(room, caret, size, false);
                let rows = crate::math::inset_xy(popup, pad, pad);

                let hits = rows.translated(-bounds.min);

                ui.menu_surface(popup, None, None, &style);
                for (i, item) in choices.iter().enumerate() {
                    let slot = crate::math::hbar(rows, rows.top() + row * i as f32, row);
                    let active = i + first == selected;
                    let color = menu_row(ui, &style, slot, active);
                    let (kind, detail, prefix) =
                        metadata(first + i).unwrap_or((0, item.kind.label(), 0));
                    let colors = ui.theme.colors;
                    let (symbol, tint) = match kind {
                        2..=4 => ("cubes-symbolic", colors.accent_purple_standalone),
                        5 | 10 => ("wrench-symbolic", colors.accent_teal_standalone),
                        6 | 12 | 21 => ("tag-symbolic", colors.accent_blue_standalone),
                        7..=9 | 13 | 22 | 25 => ("box-symbolic", colors.accent_orange_standalone),
                        _ => ("code-symbolic", colors.accent_slate_standalone),
                    };
                    let mut label = crate::math::inset_x(slot, style.row_padding);
                    let size = style.indicator_size;
                    crate::icon(
                        &ui.painter,
                        symbol,
                        Rect::from_center_size(
                            vec2(label.left() + size / 2., label.center().y),
                            Vec2::splat(size),
                        ),
                        if active { color } else { tint },
                    );
                    label.min.x += icon_space;
                    let (matched, rest) = item
                        .name
                        .split_at_checked(prefix)
                        .unwrap_or(("", &item.name));
                    if !matched.is_empty() {
                        let emphasis = if active {
                            color
                        } else {
                            colors.accent_blue_standalone
                        };
                        label.min.x +=
                            ui.painter
                                .draw_ellipsized(label, matched, font.semibold(), emphasis);
                    }
                    label.min.x += ui.painter.draw_ellipsized(label, rest, font, color);
                    if active && !detail.is_empty() {
                        // TypeScript includes the qualified property name in its detail.
                        let detail = match kind {
                            5 | 6 | 10 | 21 => detail.split_once(": ").map_or(detail, |(_, ty)| ty),
                            _ => detail,
                        };
                        label.min.x = (label.left() + style.row_padding)
                            .max(label.right() - font.width(detail).ceil());
                        if label.width() > 0. {
                            ui.painter.draw_ellipsized(
                                label,
                                detail,
                                font,
                                color.alpha_multiply(0.72),
                            );
                        }
                    }
                }
                editor.completion_popup = Some(ebi_editor::surface::CompletionPopup {
                    bounds: popup.translated(-bounds.min),
                    rows: hits,
                    first,
                    row_height: row,
                });
            } else if editor.completion().is_some() && !editor.find_focused() {
                editor.command(Command::Dismiss, false, false);
            }
        }
    }

    #[cfg(feature = "lsp")]
    pub fn type_hint<A: Copy + Eq + Hash>(
        &mut self,
        ui: &mut Frame<'_, A, ResolvedTheme>,
        bounds: Rect,
        server: &mut crate::lsp::LanguageServer,
    ) -> Result<(), String> {
        use nori::animation::Instant;
        let previous = self.assistance.hint.take();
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
        let over_hint = ui.pointer.position.is_some_and(|point| {
            previous.is_some_and(|area| {
                let point = point - bounds.min;
                area.contains(point)
                    || self.hover.is_some_and(|(origin, _)| {
                        let origin = origin - bounds.min;
                        let edge = origin.clamp(area.min, area.max);
                        Rect::from_min_max(origin.min(edge), origin.max(edge))
                            .outset(Vec2::splat(6.))
                            .contains(point)
                    })
            })
        });
        let target = if over_hint {
            self.hover.map(|(p, _)| p)
        } else {
            ui.pointer.position.filter(|&point| {
                !ui.pointer.pressed
                    && !ui.controls.touch
                    && bounds.contains(point)
                    && self.assistance.signature.is_none()
                    && menu.is_none()
                    && self
                        .editor
                        .scroll_axes
                        .iter()
                        .all(|list| list.overscroll() == 0.)
                    && self.editor.composition_utf16().is_none()
            })
        };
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
        let style = ui.theme.dropdown_style();
        let pad = vec2(
            style.row_padding + style.padding,
            style.padding + style.row_gap + 3.,
        );
        let mut room = bounds;
        let mut anchor = caret;
        let mut active = 0..0;
        let mut problem = None;
        let mut beside = false;
        let mut heading = String::new();
        let body;
        if let Some(location) = &self.assistance.peek
            && let Some(src) = server.source(&location.uri)
        {
            let r = &location.range;
            let start = src[..r.start].rfind('\n').map_or(0, |i| i + 1);
            let end = src[r.end..]
                .match_indices('\n')
                .nth(4)
                .map_or(src.len(), |(i, _)| r.end + i);
            heading.push_str(&src[start..end]);
            active = r.start - start..r.end - start;
            body = location.uri.rsplit('/').next().unwrap().to_owned();
        } else if let Some(help) = &self.assistance.signature
            && bounds.contains(caret.center())
        {
            active = help.active.clone().unwrap_or_default();
            heading.push_str(&help.label);
            body = if help.count > 1 {
                format!(
                    "↑ ↓  {} of {}   {}",
                    help.index + 1,
                    help.count,
                    help.documentation
                )
            } else {
                help.documentation.clone()
            };
        } else if let Some(menu) = menu
            && let Some((_, selected)) = self.editor.completion()
        {
            let detail = server
                .completion_info(selected)
                .map_or("", |(_, text)| text);
            let doc = server.completion_documentation(selected).unwrap_or("");
            if doc.is_empty() && FontId::monospace().width(detail) < menu.width() * 0.6 {
                return Ok(());
            }
            heading.push_str(detail);
            body = doc.to_owned();
        } else if let Some(point) = target
            && let Some(at) = byte
        {
            anchor = Rect::from_center_size(point, vec2(0., FontId::monospace().line_height()));
            if let Some(d) = self.editor.diagnostic_at(at) {
                problem = Some(at);
                body = d.message.clone();
            } else if let Some((ty, docs)) = server.hover_info() {
                heading.push_str(ty);
                body = docs.to_owned();
            } else {
                return Ok(());
            }
        } else {
            return Ok(());
        };
        // Prefer signatures opposite the list and documentation beside it.
        // At the first or last line, use the space beyond the list as well.
        if let Some(menu) = menu {
            let left = bounds.left();
            let right = bounds.right();
            let top = caret.top().min(menu.top()) - 4.;
            let bottom = caret.bottom().max(menu.bottom()) + 4.;
            let above = top - bounds.top();
            let below = bounds.bottom() - bottom;
            let side_space = (right - menu.right()).max(menu.left() - left);
            if side_space >= 210.
                && (self.assistance.signature.is_none()
                    || above.max(below) < 4. * FontId::monospace().line_height())
            {
                beside = true;
                if right - menu.right() >= menu.left() - left {
                    room.min.x = menu.right() + 4.;
                } else {
                    room.max.x = menu.left() - 4.;
                }
            } else if above >= below {
                room.max.y = top;
            } else {
                room.min.y = bottom;
            }
        }
        let foot = if problem.is_some() {
            style.row_height
        } else {
            0.
        };
        let width = (room.width() - 2. * pad.x).min(460.);
        if width < 1. || room.height() <= 2. * pad.y + foot {
            return Ok(());
        }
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
        let popup = if let Some(menu) = menu
            && beside
        {
            let size = size.min(room.size());
            let x = if menu.left() > room.left() {
                room.right() - size.x
            } else {
                room.left()
            };
            Rect::from_min_size(vec2(x, menu.top().min(room.bottom() - size.y)), size)
        } else {
            crate::math::code_popup(room, anchor, size, true)
        };
        ui.menu_surface(popup, None, None, &style);
        let mut content = crate::math::inset_xy(popup, pad.x, pad.y);
        content.max.y -= foot;
        self.assistance.hint = Some(popup.translated(-bounds.min));
        self.assistance.hint_limit = (layout.size().y - content.height()).max(0.);
        self.assistance.hint_offset = if previous == self.assistance.hint {
            self.assistance.hint_offset.min(self.assistance.hint_limit)
        } else {
            0.
        };
        layout.draw_active(
            ui.painter.canvas(),
            content,
            active,
            ui.colors().primary.alpha_multiply(0.26),
            self.assistance.hint_offset,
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
        Ok(())
    }
}

fn menu_row<A: Copy + Eq + Hash>(
    ui: &mut Frame<'_, A, ResolvedTheme>,
    style: &nori_theme::DropdownStyle,
    slot: Rect,
    active: bool,
) -> crate::canvas::Color {
    let mut color = style.foreground;
    if active
        || ui
            .pointer
            .position
            .is_some_and(|point| slot.contains(point))
    {
        let colors = ui.colors();
        let (bg, fg) = if !active {
            (color.alpha_multiply(0.09), color)
        } else if let Some(fill) = style.hover_fill {
            fill
        } else if colors.tonal_surface {
            (colors.primary_container, colors.on_primary_container)
        } else {
            (colors.primary.alpha_multiply(0.17), color)
        };
        ui.painter.rect_filled(
            crate::math::inset_xy(slot, 0., style.row_gap / 2.),
            style.row_radius,
            bg,
        );
        color = fg;
    }
    color
}

fn first_choice(
    previous: Option<ebi_editor::surface::CompletionPopup>,
    selected: usize,
    count: usize,
    len: usize,
) -> usize {
    previous.map_or(0, |menu| menu.first).clamp(
        selected.saturating_sub(count - 1),
        selected.min(len - count),
    )
}

fn page_choice(
    key: Key,
    popup: Option<ebi_editor::surface::CompletionPopup>,
    selected: usize,
    len: usize,
) -> Option<usize> {
    let p = popup?;
    let page = (p.rows.height() / p.row_height).round() as usize;
    Some(match key {
        Key::PageUp => selected.saturating_sub(page),
        Key::PageDown => (selected + page).min(len - 1),
        Key::Home => 0,
        Key::End => len - 1,
        _ => return None,
    })
}

fn scroll_choice(
    event: &nori_input::scroll::ScrollEvent,
    delta: f32,
    remainder: &mut f32,
    menu: &mut ebi_editor::surface::CompletionPopup,
    selected: usize,
    len: usize,
) -> usize {
    use nori_input::scroll::{ScrollEvent, ScrollInput};
    match event {
        ScrollEvent::Begin => *remainder = 0.,
        ScrollEvent::Delta(input) => {
            *remainder += delta / menu.row_height;
            if matches!(input, ScrollInput::Wheel) && delta != 0. && remainder.abs() < 1. {
                *remainder = delta.signum();
            }
            let rows = remainder.trunc();
            *remainder -= rows;
            let visible = ((menu.rows.height() / menu.row_height).round() as usize).clamp(1, len);
            menu.first = menu
                .first
                .saturating_add_signed(rows as isize)
                .min(len - visible);
            return selected.clamp(menu.first, menu.first + visible - 1);
        }
        _ => {}
    }
    selected
}
