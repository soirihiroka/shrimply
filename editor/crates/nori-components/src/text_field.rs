use crate::{
    Component, Frame, Theme,
    canvas::{Color, FontId, Rect, Stroke, StrokeKind, vec2},
    layout::{Item, row},
    text_entry::{EntryStyle, TextEntry},
};

/// A single-line or wrapping input. Platform event adapters operate on its persistent `TextEntry` state.
pub struct TextField<'a> {
    entry: &'a mut TextEntry,
    placeholder: &'a str,
    focused: bool,
    autofocus: bool,
    search: bool,
    font: FontId,
    alignment: f32,
    trailing: f32,
    leading: f32,
    inline: bool,
    background: Option<Color>,
    foreground: Option<Color>,
}

impl<'a> TextField<'a> {
    pub fn new(entry: &'a mut TextEntry) -> Self {
        Self {
            entry,
            placeholder: "",
            focused: false,
            autofocus: false,
            search: false,
            inline: false,
            background: None,
            foreground: None,
            font: FontId::body(),
            alignment: 0.,
            trailing: 0.,
            leading: 0.,
        }
    }

    pub fn font(mut self, font: FontId) -> Self {
        self.font = font;
        self
    }
    pub fn centered(mut self, centered: bool) -> Self {
        self.alignment = if centered { 0.5 } else { 0. };
        self
    }

    pub fn placeholder(mut self, placeholder: &'a str) -> Self {
        self.placeholder = placeholder;
        self
    }

    /// Focus this input when its persistent entry first mounts.
    pub fn autofocus(mut self) -> Self {
        self.autofocus = true;
        self
    }

    pub fn foreground(mut self, color: Color) -> Self {
        self.foreground = Some(color);
        self
    }

    pub fn background(mut self, color: Color) -> Self {
        self.background = Some(color);
        self
    }

    pub fn search(mut self) -> Self {
        self.search = true;
        self
    }

    /// A search entry keeps the clear affordance out of the editable text
    /// area. Its own target supports keyboard and assistive activation.
    pub fn show_search<A: Copy + Eq + std::hash::Hash, T: Theme>(
        mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        action: A,
        clear: A,
        label: &str,
    ) {
        const CLEAR_SIZE: f32 = 22.;
        let show_clear = !self.entry.text().is_empty() && bounds.width() >= 3. * CLEAR_SIZE;
        self = self.search();
        if show_clear {
            self.trailing = CLEAR_SIZE;
        }
        self.show(frame, bounds, action, label, crate::Role::SearchInput);
        if show_clear {
            let slot = Rect::from_center_size(
                vec2(
                    bounds.right() - frame.theme.entry_style(true).horizontal_padding - 8.,
                    bounds.center().y,
                ),
                vec2(CLEAR_SIZE, CLEAR_SIZE),
            );
            frame.draw(
                crate::Button::new("Clear Search", clear)
                    .style(crate::ButtonStyle::TEXT)
                    .child(crate::Icon::new("edit-clear-symbolic")),
                slot,
            );
        }
    }

    /// Preference entry row. Keep the floating label and focus border out
    /// of the editable text and expose the entire row as one input.
    pub fn show_row<A: Copy + Eq + std::hash::Hash, T: Theme>(
        mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        action: A,
        label: &'a str,
        disabled: bool,
    ) {
        let focused = !disabled
            && (frame.controls.focused() == Some(action)
                || (self.autofocus && self.entry.geometry.is_none()));
        let role = if self.entry.is_password() {
            crate::Role::PasswordInput
        } else {
            crate::Role::TextInput
        };
        self.inline = true;
        let entry = frame.theme.entry_style(false);
        let inset = if entry.filled_row.is_some() { 16. } else { 12. };
        let mut area = bounds.outset(vec2(entry.horizontal_padding - inset, 0.));
        let visible = frame.is_visible_padded(bounds, 4.0) || focused;
        if visible {
            // AdwEntryRow interpolates the empty state over 150 ms.
            let (raised, focus, _) = frame.control_motion(
                action,
                label,
                nori_theme::ButtonState {
                    selected: focused || !self.entry.text().is_empty(),
                    pressed: focused,
                    ..Default::default()
                },
                nori_theme::Timing {
                    duration: std::time::Duration::from_millis(150),
                    easing: nori::animation::ease_out_cubic,
                },
            );
            if let Some(fill) = entry.filled_row {
                // Extend the lower corners past the clip for the flat baseline.
                let mut container = bounds;
                container.max.y += fill.top_radius;
                frame.with_clip(bounds, |ui| {
                    ui.painter
                        .rect_filled(container, fill.top_radius, fill.background);
                    let bottom = |h: f32| {
                        Rect::from_xywh(bounds.left(), bounds.bottom() - h, bounds.width(), h)
                    };
                    ui.painter.rect_filled(bottom(1.), 0., fill.indicator);
                    if focus > 0. {
                        ui.painter.rect_filled(
                            bottom(1. + focus),
                            0.,
                            fill.focused.alpha_multiply(focus),
                        );
                    }
                });
            } else if focus > 0. {
                frame.row_focus(bounds, entry, focus);
            }
            let mut title = self.text_bounds(area, &frame.theme);
            let center = title.center().y;
            let caption = FontId::supporting().line_height();
            let y = center + (title.top() + 6. + caption * 0.5 - center) * raised;
            title.min.y = y - caption * 0.5;
            title.max.y = y + caption * 0.5;
            let normal = self.font.resolved_size();
            let size = normal + (FontId::supporting().resolved_size() - normal) * raised;
            let color = if focused {
                entry.focused_label
            } else {
                entry.placeholder
            };
            frame
                .painter
                .draw_ellipsized(title, label, FontId::proportional(size), color);
            area.min.y += (7. + caption) * raised;
            area.max.y -= 5. * raised;
        }
        if disabled {
            frame.draw(self, area);
        } else {
            frame.with_activation_area(action, bounds, |ui| {
                self.show(ui, area, action, label, role)
            });
        }
    }

    /// Register one target for keyboard, pointer, IME and accessibility.
    pub fn show<A: Copy + Eq + std::hash::Hash, T: Theme>(
        mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        action: A,
        label: &str,
        role: crate::Role,
    ) {
        self.search = matches!(role, crate::Role::SearchInput);
        // A revealer or a sliding page starts fully clipped. Mount on the
        // first frame that can register a focus target.
        let mount = self.autofocus && self.entry.geometry.is_none();
        if mount {
            let hit = frame.hit_bounds(bounds);
            if !frame.is_interactive() || hit.width() <= 0. || hit.height() <= 0. {
                return;
            }
            frame.controls.request_focus(action);
        }
        self.focused = mount || frame.controls.focused() == Some(action);
        self.entry.geometry = Some(crate::text_entry::EntryGeometry {
            bounds,
            content: self.text_bounds(bounds, &frame.theme),
            transform: frame.surface_transform(),
        });
        let state = frame.control_state(action, bounds, false, false);
        if self.entry.is_read_only() && state.focused {
            frame.painter.rect_stroke(
                bounds.outset(crate::canvas::Vec2::splat(2.)),
                3.,
                Stroke::new(1., frame.theme.palette().primary),
                StrokeKind::Inside,
            );
        }
        let role = if self.entry.is_multiline() {
            crate::Role::MultilineTextInput
        } else {
            role
        };
        frame.register_control(action, label, bounds, state, role);
        frame.draw(self, bounds);
    }

    pub fn content_bounds(bounds: Rect) -> Rect {
        bounds.outset(vec2(-9.0_f32.min(bounds.width() * 0.5), 0.0))
    }

    pub fn text_bounds(&self, bounds: Rect, theme: &impl Theme) -> Rect {
        self.slots(bounds, theme)[1]
    }

    fn slots(&self, bounds: Rect, theme: &impl Theme) -> [Rect; 2] {
        let style = theme.entry_style(self.search);
        let gap = style.icon_gap;
        let mut content = if self.entry.is_read_only() {
            bounds
        } else {
            let mut area = bounds.outset(vec2(
                -style.horizontal_padding.min(bounds.width() * 0.5),
                0.,
            ));
            if self.entry.is_multiline() {
                area = area.outset(vec2(0., -8_f32.min(bounds.height() * 0.5)));
            }
            area
        };
        if self.entry.is_multiline() {
            // Keep wrapping stable when the last line starts to overflow.
            let gutter = nori::slider::hit_size(theme.scrollbar_layout());
            content.max.x = content.right().min(bounds.right() - gutter);
        }
        content.min.x += self.leading;
        content.max.x = (content.max.x - self.trailing).max(content.min.x);
        if !self.search {
            return [Rect::default(), content];
        }
        row(
            content,
            gap,
            [
                Item::square(16.0),
                Item::stretch(vec2(0., content.height())),
            ],
        )
    }
}

impl<A: Copy + Eq + std::hash::Hash, T: Theme> Component<A, T> for TextField<'_> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        if !self.focused && self.entry.multiline.is_none() && !frame.is_visible_padded(bounds, 4.0)
        {
            return;
        }
        let palette = frame.theme.palette();
        let style = frame.theme.entry_style(self.search);
        let [symbol, text] = self.slots(bounds, &frame.theme);
        let cursor_alpha = if self.entry.is_read_only() {
            0.
        } else {
            if !self.inline {
                paint_entry(
                    frame,
                    bounds,
                    style,
                    self.background.unwrap_or(style.background),
                    self.focused,
                    1.,
                );
            }
            if self.search {
                crate::icon(&frame.painter, "system-search-symbolic", symbol, style.icon);
            }
            let (cursor_alpha, next) = self.entry.cursor_alpha(
                self.focused && frame.controls.window_active,
                frame.controls.cursor_blink,
            );
            if let Some(at) = next {
                frame.controls.redraw_at(at);
            }
            cursor_alpha
        };
        self.entry.draw(
            &frame.painter,
            text,
            EntryStyle {
                font: self.font,
                alignment: self.alignment,
                cursor_alpha,
                placeholder: self.placeholder,
                placeholder_color: style.placeholder,
                focused: self.focused,
                foreground: self.foreground.unwrap_or(palette.foreground),
                selection_bg: palette.primary,
                selection_fg: palette.on_primary,
            },
        );
        if let Some(list) = &mut self.entry.multiline {
            let viewport =
                Rect::from_xywh(bounds.left(), text.top(), bounds.width(), text.height());
            crate::ScrollView::new(viewport).indicator(frame, list);
        }
    }
}

impl<A: Copy + Eq + std::hash::Hash, T: Theme> Frame<'_, A, T> {
    pub(crate) fn row_focus(&self, bounds: Rect, style: nori_theme::EntryStyle, amount: f32) {
        let ends = self
            .controls
            .row_radii
            .map(|radius| self.painter.corners(bounds, radius));
        self.field_focus(bounds, ends, style, amount);
    }

    fn field_focus(
        &self,
        bounds: Rect,
        [top, bottom]: [ika::draw::Corners; 2],
        style: nori_theme::EntryStyle,
        amount: f32,
    ) {
        let canvas = self.painter.canvas();
        let rect = crate::canvas::ika_rect(bounds);
        let color = style.focus.alpha_multiply(amount);
        let draw = |corners| canvas.border(rect, corners, style.focus_width * amount, color);
        if top == bottom {
            draw(top);
            return;
        }
        let middle = bounds.center().y.round();
        for (y, end, corners) in [
            (bounds.top(), middle, top),
            (middle, bounds.bottom(), bottom),
        ] {
            canvas.save();
            canvas.clip_rect(
                crate::canvas::ika_rect(Rect::from_xywh(bounds.left(), y, bounds.width(), end - y)),
                ika::draw::Corners::Round(0.),
            );
            draw(corners);
            canvas.restore();
        }
    }
}

fn paint_entry<A: Copy + Eq + std::hash::Hash, T: Theme>(
    frame: &Frame<'_, A, T>,
    bounds: Rect,
    style: nori_theme::EntryStyle,
    background: Color,
    focused: bool,
    amount: f32,
) {
    use ika::draw::Corners;
    use nori_theme::Shape;
    let short = bounds.size().min_element();
    let corners = match style.shape {
        Shape::Rounded(radius) => Corners::Round(radius.min(short * 0.5)),
        Shape::Continuous(radius) => Corners::smooth(radius, short),
        Shape::Capsule => Corners::Round(short * 0.5),
    };
    let canvas = frame.painter.canvas();
    let rect = crate::canvas::ika_rect(bounds);
    canvas.rect(rect, corners, background.alpha_multiply(amount));
    if focused {
        frame.field_focus(bounds, [corners; 2], style, amount);
    } else if !style.border.is_transparent() {
        canvas.border(rect, corners, 1., style.border.alpha_multiply(amount));
    }
}

/// A controlled inline editor. The caller owns the draft until commit or
/// cancellation, and can validate it without modifying the displayed value.
pub struct EditableLabel<'a, A> {
    inline: bool,
    number: Option<(&'a str, &'a str)>,
    value: &'a str,
    input_label: Option<&'a str>,
    disabled: bool,
    action: A,
    draft: Option<(&'a mut TextEntry, A, &'a str)>,
    font: FontId,
    alignment: f32,
}

impl<'a, A> EditableLabel<'a, A> {
    pub fn new(value: &'a str, action: A) -> Self {
        Self {
            value,
            inline: false,
            number: None,
            input_label: None,
            disabled: false,
            action,
            draft: None,
            font: FontId::body(),
            alignment: 0.,
        }
    }
    /// Keep the input role and accessible name when the draft is not mounted.
    pub fn input_label(mut self, name: &'a str) -> Self {
        self.input_label = Some(name);
        self
    }
    /// Let the surrounding row provide focus and background in both modes.
    pub fn inline_end(mut self) -> Self {
        self.inline = true;
        self.alignment = 1.;
        self
    }
    /// Keep units outside the editable string and the IME composition range.
    pub fn numeric(mut self, prefix: &'a str, unit: &'a str) -> Self {
        self.number = Some((prefix, unit));
        self.alignment = 1.;
        self.font = FontId::body().semibold();
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    pub fn draft(mut self, draft: Option<&'a mut TextEntry>, action: A, label: &'a str) -> Self {
        self.draft = draft.map(|draft| (draft, action, label));
        self
    }
    pub fn font(mut self, font: FontId) -> Self {
        self.font = font;
        self
    }
    pub fn centered(mut self, centered: bool) -> Self {
        self.alignment = if centered { 0.5 } else { 0. };
        self
    }
}

impl<A: Copy + Eq + std::hash::Hash, T: Theme> Component<A, T> for EditableLabel<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let content = TextField::content_bounds(bounds);
        let mut area = content;
        let mut text = area;
        let mut leading = 0.;
        let mut trailing = 0.;
        let label = self.input_label.unwrap_or(self.value);
        let state = frame.control_state(self.action, bounds, false, self.disabled);
        if self.draft.is_none() && !state.focused && !frame.is_visible_padded(bounds, 4.0) {
            let role = if self.input_label.is_some() {
                crate::Role::TextInput
            } else {
                crate::Role::Button
            };
            frame.register_control(self.action, label, bounds, state, role);
            if self.input_label.is_some()
                && let Some(target) = frame.last_target(self.action)
            {
                target.value = Some(self.value.into());
            }
            return;
        }
        let edit = self
            .draft
            .as_ref()
            .filter(|_| !self.disabled)
            .map(|(_, action, _)| *action);
        let mut color =
            frame
                .colors()
                .foreground
                .alpha_multiply(if self.disabled { 0.5 } else { 1. });
        if !self.inline {
            let amount = frame.edit_transition(self.action, edit);
            let button = crate::Button::new(label, self.action)
                .disabled(self.disabled)
                .style(if self.number.is_some() {
                    crate::ButtonStyle::SURFACE
                } else {
                    crate::ButtonStyle::TEXT
                });
            // Only the surfaces crossfade. The glyphs are always painted once at full opacity.
            if amount < 1. {
                color = frame.button_surface(&button, bounds, state, 1. - amount).1;
            }
            if amount > 0. {
                let style = frame.theme.entry_style(false);
                let focused = self.draft.as_ref().is_none_or(|(draft, action, _)| {
                    draft.geometry.is_none() || frame.controls.focused() == Some(*action)
                });
                paint_entry(frame, bounds, style, style.background, focused, amount);
            }
        }
        let mut measured_value = None;
        if let Some((prefix, unit)) = self.number {
            // Reserve affixes independently of the value. Only the digits can
            // scroll, participate in selection or move the IME candidate box.
            let min_digits = self.font.width("0").ceil() + 1.;
            let suffix = self.font.width(unit).ceil() + 4.;
            let start = self.font.width(prefix).ceil() + 4.;
            // Narrow vector controls share the row with a lock and action
            // buttons. Reclaim padding before truncating a numeric value.
            let value = self
                .draft
                .as_ref()
                .map_or(self.value, |(draft, _, _)| draft.text());
            let value_width = self.font.width(value);
            if self.draft.is_none() {
                measured_value = Some(value_width);
            }
            let required = value_width.ceil()
                + 1.
                + if prefix.is_empty() { 0. } else { start }
                + if unit.is_empty() { 0. } else { suffix };
            let extra = ((required - area.width()) * 0.5)
                .ceil()
                .clamp(0., (content.left() - bounds.left()).clamp(0., 6.));
            area = area.outset(vec2(extra, 0.));
            text = area;
            if !unit.is_empty() && suffix + min_digits <= text.width() {
                trailing = suffix;
                text.max.x -= suffix;
            }
            if !prefix.is_empty() && start + min_digits <= text.width() {
                leading = start;
                text.min.x += start;
            }
        }
        if let Some((draft, action, label)) = self.draft
            && !self.disabled
        {
            let mut field = TextField::new(draft).autofocus().font(self.font);
            field.inline = true;
            field.leading = text.left() - content.left();
            field.trailing = content.right() - text.right();
            field.alignment = self.alignment;
            field.show(frame, bounds, action, label, crate::Role::TextInput);
        } else {
            let role = if self.input_label.is_some() {
                crate::Role::TextInput
            } else {
                crate::Role::Button
            };
            if self.alignment > 0. {
                let width = measured_value.unwrap_or_else(|| self.font.width(self.value));
                text.min.x += (text.width() - width - 1.).max(0.) * self.alignment;
            }
            frame.register_control(self.action, label, bounds, state, role);
            if self.font.line_height() > bounds.height() {
                frame
                    .painter
                    .with_clip_rect(bounds)
                    .draw_ellipsized(text, self.value, self.font, color);
            } else {
                frame
                    .painter
                    .draw_ellipsized(text, self.value, self.font, color);
            }
            if self.input_label.is_some()
                && let Some(target) = frame.last_target(self.action)
            {
                target.value = Some(self.value.into());
            }
        }
        if let Some((prefix, unit)) = self.number {
            let dim =
                frame
                    .colors()
                    .foreground
                    .alpha_multiply(if self.disabled { 0.275 } else { 0.55 });
            for (label, left, space) in [
                (prefix, area.left(), leading),
                (unit, area.right() - trailing + 4., trailing),
            ] {
                if space > 4. {
                    frame.painter.draw_ellipsized(
                        Rect::from_xywh(left, area.top(), space - 4., area.height()),
                        label,
                        self.font,
                        dim,
                    );
                }
            }
        }
    }
}
