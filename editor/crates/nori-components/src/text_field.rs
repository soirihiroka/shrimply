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
    start_icon: Option<&'a str>,
    font: FontId,
    alignment: f32,
    trailing: f32,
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
            start_icon: None,
            search: false,
            inline: false,
            background: None,
            foreground: None,
            font: FontId::body(),
            alignment: 0.,
            trailing: 0.,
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

    pub fn start_icon(mut self, icon: &'a str) -> Self {
        self.start_icon = Some(icon);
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

    pub fn trailing_space(mut self, width: f32) -> Self {
        self.trailing = width.max(0.);
        self
    }

    pub fn search(mut self) -> Self {
        self.search = true;
        self.start_icon = Some("system-search-symbolic");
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
                vec2(Self::content_bounds(bounds).right() - 8., bounds.center().y),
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
        let mount = self.autofocus && self.entry.geometry.is_none();
        if mount {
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
        if self.entry.is_read_only() {
            bounds
        } else {
            self.slots(bounds, theme.entry_style(self.search).icon_gap)[1]
        }
    }

    fn slots(&self, bounds: Rect, gap: f32) -> [Rect; 2] {
        let mut content = Self::content_bounds(bounds);
        if self.entry.is_multiline() {
            content = content.outset(vec2(0., -8_f32.min(bounds.height() * 0.5)));
        }
        content.max.x = (content.max.x - self.trailing).max(content.min.x);
        let Some(_) = self.start_icon else {
            return [Rect::default(), content];
        };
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
        let palette = frame.theme.palette();
        let style = frame.theme.entry_style(self.search);
        let (text, cursor_alpha) = if self.entry.is_read_only() {
            (bounds, 0.)
        } else {
            if !self.inline {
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
                canvas.rect(rect, corners, self.background.unwrap_or(style.background));
                if self.focused {
                    canvas.border(rect, corners, 2., style.focus);
                } else if !style.border.is_transparent() {
                    canvas.border(rect, corners, 1., style.border);
                }
            }
            let [symbol, text] = self.slots(bounds, style.icon_gap);
            if let Some(icon) = self.start_icon {
                crate::icon(&frame.painter, icon, symbol, style.icon);
            }
            let (cursor_alpha, next) = self.entry.cursor_alpha(
                self.focused && frame.controls.window_active,
                frame.controls.cursor_blink,
            );
            if let Some(at) = next {
                frame.controls.redraw_at(at);
            }
            (text, cursor_alpha)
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
        if let Some((draft, action, label)) = self.draft
            && !self.disabled
        {
            let mut field = TextField::new(draft).autofocus().font(self.font);
            field.inline = self.inline;
            field.alignment = self.alignment;
            field.show(frame, bounds, action, label, crate::Role::TextInput);
        } else {
            crate::Button::new(self.input_label.unwrap_or(self.value), self.action)
                .role(if self.input_label.is_some() {
                    crate::Role::TextInput
                } else {
                    crate::Role::Button
                })
                .disabled(self.disabled)
                .style(if self.number.is_some() {
                    crate::ButtonStyle::SURFACE
                } else {
                    crate::ButtonStyle::TEXT
                })
                .draw_with(frame, bounds, |painter, _, color| {
                    let mut text = TextField::content_bounds(bounds);
                    if let Some((prefix, unit)) = self.number {
                        let dim = color.alpha_multiply(0.55);
                        let space = (text.width() - self.font.width(self.value)).max(0.);
                        let suffix = self.font.width(unit).ceil() + 4.;
                        if !unit.is_empty() && suffix <= space {
                            let x = text.right() - suffix;
                            painter.system_text_ellipsized(
                                Rect::from_xywh(x + 4., text.top(), suffix - 4., text.height()),
                                unit,
                                self.font,
                                dim,
                            );
                            text.max.x = x;
                        }
                        let x =
                            (text.right() - self.font.width(self.value).ceil()).max(text.left());
                        if !prefix.is_empty() && self.font.width(prefix) + 4. <= x - text.left() {
                            painter.system_text_ellipsized(text, prefix, self.font, dim);
                        }
                        text.min.x = x;
                    } else if self.alignment > 0. {
                        text.min.x += (text.width() - self.font.width(self.value) - 1.).max(0.)
                            * self.alignment;
                    }
                    painter.system_text_ellipsized(text, self.value, self.font, color);
                });
            if self.input_label.is_some()
                && let Some(target) = frame.last_target(self.action)
            {
                target.value = Some(self.value.into());
            }
        }
    }
}
