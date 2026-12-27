use crate::{
    Button, ButtonStyle, Component, Frame, Icon, Role, ScrollView, Theme,
    canvas::{Color, FontId, Rect, Stroke, Vec2, corners, ika_rect, vec2},
    layout::{Item, row},
    math::{hbar, inset_x, inset_xy, is_empty, lerp, square_at},
    text_entry::{EntryGeometry, EntryStyle, TextEntry},
};
use std::{hash::Hash, time::Duration};

/// A single-line or wrapping input. Platform event adapters operate on its persistent `TextEntry` state.
pub struct TextField<'a> {
    entry: &'a mut TextEntry,
    placeholder: &'a str,
    pub(crate) focused: bool,
    focus_progress: Option<f32>,
    autofocus: bool,
    search: bool,
    alert_style: Option<nori_theme::EntryStyle>,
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
            focus_progress: None,
            autofocus: false,
            search: false,
            alert_style: None,
            inline: false,
            background: None,
            foreground: None,
            font: FontId::body(),
            alignment: 0.,
            trailing: 0.,
            leading: 0.,
        }
    }

    crate::setters!(font: FontId, trailing: f32, placeholder: &'a str);
    crate::setters!(some foreground: Color, background: Color);
    crate::setters!(flag
        /// Focus this input when its persistent entry first mounts.
        autofocus,
        search
    );

    pub fn centered(mut self, centered: bool) -> Self {
        self.alignment = if centered { 0.5 } else { 0. };
        self
    }

    /// A search entry keeps the clear affordance out of the editable text
    /// area. Its own target supports keyboard and assistive activation.
    pub fn show_search<A: Copy + Eq + Hash, T: Theme>(
        mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        action: A,
        clear: A,
        label: &str,
    ) {
        let glass = frame.theme.header_style().glass_actions;
        const CLEAR_SIZE: f32 = 22.;
        let material = frame.theme.entry_style(true).focused_background.is_some();
        let cell = glass || material;
        let side = if cell { bounds.height() } else { CLEAR_SIZE };
        let show_clear = !self.entry.text().is_empty() && bounds.width() >= side + 2. * CLEAR_SIZE;
        self.search = true;
        let style = self.style(&frame.theme, bounds);
        if show_clear {
            self.trailing = if cell {
                (side - style.horizontal_padding).max(0.)
            } else {
                side
            };
        }
        self.show(frame, bounds, action, label, Role::SearchInput);
        if !show_clear {
            return;
        }
        let inset = if cell {
            side * 0.5
        } else {
            style.horizontal_padding + 8.
        };
        let slot = square_at(vec2(bounds.right() - inset, bounds.center().y), side);
        if glass {
            // The entire trailing cell activates clear, including the space
            // around the 13 pt symbol. Leave the cross transparent over glass.
            let state = frame.control_state(clear, slot, false, false);
            frame.register_control(clear, "Clear Search", slot, state, Role::Button);
            if let Some(target) = frame.last_target(clear) {
                target.tab_stop = false;
            }
            let ink = if state.pressed {
                frame.colors().foreground
            } else {
                style.icon
            };
            let symbol = crate::math::search_clear_path(slot.center() + Vec2::Y * 0.5);
            frame
                .painter
                .canvas()
                .fill(&symbol, ink, ika::draw::FillRule::EvenOdd);
        } else {
            frame.draw(
                Button::new("Clear Search", clear)
                    .style(ButtonStyle::TEXT)
                    .child(Icon::new("edit-clear-symbolic")),
                slot,
            );
        }
    }

    /// Preference entry row. Keep the floating label and focus border out
    /// of the editable text and expose the entire row as one input.
    pub fn show_row<A: Copy + Eq + Hash, T: Theme>(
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
        self.inline = true;
        let entry = frame.theme.entry_style(false);
        let inset = if entry.filled_row.is_some() { 16. } else { 12. };
        let mut area = bounds.outset(vec2(entry.horizontal_padding - inset, 0.));
        if frame.is_visible_padded(bounds, 4.0) || focused {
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
                    duration: Duration::from_millis(150),
                    easing: nori::animation::ease_out_cubic,
                },
            );
            self.focus_progress = Some(focus);
            // A populated field must never paint its value under an expanded label.
            let raised = if self.entry.text().is_empty() {
                raised
            } else {
                1.
            };
            if let Some(fill) = entry.filled_row {
                // Extend the lower corners past the clip for the flat baseline.
                let mut container = bounds;
                container.max.y += fill.top_radius;
                frame.with_clip(bounds, |ui| {
                    ui.painter
                        .rect_filled(container, fill.top_radius, fill.background);
                    ui.painter.rect_filled(
                        hbar(bounds, bounds.bottom() - 1., 1.),
                        0.,
                        fill.indicator,
                    );
                    if focus > 0. {
                        let h = 1. + focus;
                        ui.painter.rect_filled(
                            hbar(bounds, bounds.bottom() - h, h),
                            0.,
                            fill.focused.alpha_multiply(focus),
                        );
                    }
                });
            } else if focus > 0. {
                frame.row_focus(bounds, entry, focus);
            }
            let title = self.text_bounds(area, &frame.theme);
            let caption = FontId::supporting().line_height();
            let y = lerp(title.center().y, title.top() + 6. + caption * 0.5, raised);
            let size = lerp(
                self.font.resolved_size(),
                FontId::supporting().resolved_size(),
                raised,
            );
            let color = if focused {
                entry.focused_label
            } else {
                entry.placeholder
            };
            frame.painter.draw_ellipsized(
                hbar(title, y - caption * 0.5, caption),
                label,
                FontId::proportional(size),
                color,
            );
            area.min.y += (7. + caption) * raised;
            area.max.y -= 5. * raised;
        }
        if disabled {
            frame.draw(self, area);
        } else {
            frame.with_activation_area(action, bounds, |ui| {
                self.show(ui, area, action, label, Role::TextInput)
            });
        }
    }

    /// Present a single prompt in the extra slot of an alert.
    pub fn show_alert<A: Copy + Eq + Hash, T: Theme>(
        mut self,
        frame: &mut Frame<'_, A, T>,
        mut bounds: Rect,
        action: A,
        label: &str,
    ) {
        if frame.theme.header_style().glass_actions {
            let mut style = frame.theme.entry_style(true);
            // The 3.5 pt ring straddles the bezel by half a point.
            let outset = style.focus_width - 0.5;
            bounds = bounds.outset(vec2(outset - 12., outset));
            style.horizontal_padding = 6. + outset;
            let (background, border) = if frame.colors().dark {
                (
                    Color::from_rgb8(22, 22, 22),
                    Color::<f32>::WHITE.alpha_multiply(0.047),
                )
            } else {
                (
                    Color::<f32>::WHITE,
                    Color::<f32>::BLACK.alpha_multiply(0.08),
                )
            };
            style.background = background.alpha_multiply(0.85);
            style.border = border;
            style.placeholder = style.icon;
            self.alert_style = Some(style);
            if self.entry.geometry.is_none() {
                self.entry.select_all();
            }
        }
        self.autofocus()
            .show(frame, bounds, action, label, Role::TextInput);
    }

    /// Register one target for keyboard, pointer, IME and accessibility.
    pub fn show<A: Copy + Eq + Hash, T: Theme>(
        mut self,
        frame: &mut Frame<'_, A, T>,
        bounds: Rect,
        action: A,
        label: &str,
        role: Role,
    ) {
        self.search = matches!(role, Role::SearchInput);
        // A revealer or a sliding page starts fully clipped. Mount on the
        // first frame that can register a focus target.
        let mount = self.autofocus && self.entry.geometry.is_none();
        if mount {
            if !frame.is_interactive() || is_empty(frame.hit_bounds(bounds)) {
                return;
            }
            frame.controls.request_focus(action);
        }
        self.focused = mount || frame.controls.focused() == Some(action);
        // A row already owns the transition for this action and label.
        if self.focus_progress.is_none() {
            let focus_timing = nori_theme::Timing {
                duration: Duration::from_millis(if self.focused { 180 } else { 140 }),
                easing: nori::animation::ease_out_cubic,
            };
            let (focus_progress, _, _) = frame.control_transitions(
                action,
                label,
                nori_theme::ButtonState {
                    selected: self.focused,
                    ..Default::default()
                },
                [focus_timing; 3],
            );
            self.focus_progress = Some(if mount { 1.0 } else { focus_progress });
        }
        self.entry.geometry = Some(EntryGeometry {
            bounds,
            content: self.text_bounds(bounds, &frame.theme),
            transform: frame.surface_transform(),
        });
        let state = frame.control_state(action, bounds, false, false);
        if self.entry.is_read_only() && state.focused {
            frame.painter.stroke_inside(
                bounds.outset(Vec2::splat(2.)),
                3.,
                1.,
                frame.colors().primary,
            );
        }
        let role = if self.entry.is_password() {
            Role::PasswordInput
        } else if self.entry.is_multiline() {
            Role::MultilineTextInput
        } else {
            role
        };
        frame.register_control(action, label, bounds, state, role);
        frame.draw(self, bounds);
    }

    pub fn content_bounds(bounds: Rect) -> Rect {
        inset_x(bounds, 9.0)
    }

    pub fn text_bounds(&self, bounds: Rect, theme: &impl Theme) -> Rect {
        self.slots(bounds, theme, self.style(theme, bounds))[1]
    }

    fn style(&self, theme: &impl Theme, bounds: Rect) -> nori_theme::EntryStyle {
        let mut style = self
            .alert_style
            .unwrap_or_else(|| theme.entry_style(self.search));
        if self.search && theme.header_style().glass_actions {
            // Native 28 pt sidebar and 36 pt toolbar fields start text
            // 28 and 32 pt from the leading edge, respectively.
            style.horizontal_padding = (bounds.height() * 0.5 - 6.).max(0.);
        }
        style
    }

    fn slots(&self, bounds: Rect, theme: &impl Theme, style: nori_theme::EntryStyle) -> [Rect; 2] {
        let mut content = if self.entry.is_read_only() {
            bounds
        } else {
            inset_xy(
                bounds,
                style.horizontal_padding,
                if self.entry.is_multiline() { 8. } else { 0. },
            )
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
            style.icon_gap,
            [
                Item::square(if style.focused_background.is_some() {
                    24.
                } else {
                    16.
                }),
                Item::stretch(vec2(0., content.height())),
            ],
        )
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for TextField<'_> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        if !self.focused && self.entry.multiline.is_none() && !frame.is_visible_padded(bounds, 4.0)
        {
            return;
        }
        let palette = frame.colors();
        let mut style = self.style(&frame.theme, bounds);
        let focus = self.focus_progress.unwrap_or(f32::from(self.focused));
        if style.focused_background.is_some() {
            style.icon = style.icon.lerp(style.focused_label, focus);
        }
        let glass_search = self.search && frame.theme.header_style().glass_actions;
        let [symbol, text] = self.slots(bounds, &frame.theme, style);
        let cursor_alpha = if self.entry.is_read_only() {
            0.
        } else {
            if !self.inline {
                let focus_t = focus;
                if self.alert_style.is_some() {
                    let background = self.background.unwrap_or(style.background);
                    let inset = Vec2::splat(style.focus_width - 0.5);
                    let inner = bounds.outset(-inset);
                    frame.painter.rect_filled(inner, 6., background);
                    frame
                        .painter
                        .stroke_inside(inner.outset(Vec2::ONE), 7., 1., style.border);
                    let ring = bounds.outset(Vec2::splat((1. - focus_t) * 5.));
                    let radius = style.horizontal_padding;
                    frame.painter.canvas().continuous_border(
                        ika_rect(ring),
                        [radius, radius - inset.x * focus_t],
                        style.focus_width * focus_t,
                        style.focus.alpha_multiply(focus_t),
                    );
                } else {
                    let background = style
                        .focused_background
                        .map(|active| {
                            self.background
                                .unwrap_or(style.background)
                                .lerp(active, focus_t)
                        })
                        .or(self.background);
                    frame.paint_entry(bounds, style, background, focus_t, 1.);
                }
            }
            if glass_search {
                let offset = if frame.controls.in_modal() {
                    vec2(0., 0.5)
                } else {
                    vec2(-2.5, 0.5)
                };
                let center = symbol.center() + offset - Vec2::splat(1.5);
                let stroke = Stroke::new(1.15, style.icon);
                frame.painter.circle_stroke(center, 4.5, stroke);
                frame.painter.rounded_stroke(
                    &[center + Vec2::splat(3.2), center + Vec2::splat(6.5)],
                    Stroke::new(1.5, style.icon),
                );
            } else if self.search {
                crate::icon(&frame.painter, "system-search-symbolic", symbol, style.icon);
            }
            let (cursor_alpha, next) = self.entry.cursor_alpha(
                self.focused && frame.controls.window_active,
                frame.cursor_blink(),
            );
            if let Some(at) = next {
                frame.controls.redraw_at(at);
            }
            cursor_alpha
        };
        let material = style.filled_row.is_some() || style.focused_background.is_some();
        let centered_caret = self.alert_style.is_some() || glass_search;
        let (selection_bg, selection_fg, caret) = if material {
            (
                palette.primary.alpha_multiply(0.4),
                self.foreground.unwrap_or(palette.foreground),
                style.focused_label,
            )
        } else if centered_caret {
            let accent = frame.colors().primary;
            if palette.dark {
                (
                    Color::from_rgb8(63, 99, 139),
                    Color::WHITE,
                    style.focused_label,
                )
            } else {
                (
                    Color::<f32>::WHITE.lerp(accent, 76. / 255.),
                    Color::BLACK,
                    style.focused_label,
                )
            }
        } else {
            (
                palette.primary,
                palette.on_primary,
                if style.focused_background.is_some() {
                    style.focused_label
                } else {
                    self.foreground.unwrap_or(palette.foreground)
                },
            )
        };
        let foreground = if glass_search {
            let ink = if palette.dark {
                Color::<f32>::WHITE
            } else {
                Color::<f32>::BLACK
            };
            ink.alpha_multiply(
                match (frame.controls.in_modal(), self.focused, palette.dark) {
                    (true, true, false) => 0.675,
                    (true, false, true) => 0.9,
                    (false, false, true) => 0.50,
                    (false, false, false) => 0.55,
                    _ => 0.85,
                },
            )
        } else {
            palette.foreground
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
                foreground: self.foreground.unwrap_or(foreground),
                round_mask: frame.theme.header_style().glass_actions,
                selection_bg,
                selection_fg,
                caret,
                centered_caret: centered_caret || material,
            },
        );
        if let Some(at) = self.entry.touch_deadline() {
            frame.controls.redraw_at(at);
        }
        if let Some(list) = &mut self.entry.multiline {
            ScrollView::new(hbar(bounds, text.top(), text.height())).indicator(frame, list);
        }
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Frame<'_, A, T> {
    pub(crate) fn row_focus(&self, bounds: Rect, style: nori_theme::EntryStyle, amount: f32) {
        let ends = self
            .controls
            .scope
            .row_radii
            .map(|r| self.painter.corners(bounds, r));
        self.field_focus(bounds, ends, style, amount);
    }

    pub(crate) fn paint_entry(
        &self,
        bounds: Rect,
        style: nori_theme::EntryStyle,
        background: Option<Color>,
        focus_progress: f32,
        amount: f32,
    ) {
        use nori_theme::Shape;
        let short = bounds.size().min_element();
        let make_shape = |extra: f32| match style.shape {
            Shape::Rounded(r) => corners(
                (r + extra).min((short + extra * 2.) * 0.5),
                short + extra * 2.,
                false,
            ),
            Shape::Continuous(r) => corners(r + extra, short + extra * 2., true),
            Shape::Capsule => corners((short + extra * 2.) * 0.5, short + extra * 2., false),
        };
        let shape = make_shape(0.);
        let canvas = self.painter.canvas();
        let rect = ika_rect(bounds);
        let glass =
            matches!(style.shape, Shape::Capsule) && self.theme.header_style().glass_actions;
        if glass && background.is_none() {
            self.search_surface(bounds, self.controls.in_modal());
        } else {
            canvas.rect(
                rect,
                shape,
                background
                    .unwrap_or(style.background)
                    .alpha_multiply(amount),
            );
        }
        let focus = focus_progress.clamp(0., 1.);
        if focus < 0.999 && !style.border.is_transparent() {
            canvas.border(
                rect,
                shape,
                1.,
                style.border.alpha_multiply((1. - focus) * amount),
            );
        }
        if focus > 0.001 {
            // macOS NSFocusRing animates inward onto the field edge while fading in.
            let expand = if self.theme.header_style().glass_actions {
                (1. - focus) * 5.0
            } else {
                0.
            };
            let expand = if glass {
                let inset = if self.controls.in_modal() { 0.5 } else { 0. };
                expand + style.focus_width - inset
            } else {
                expand
            };
            let focus_bounds = bounds.outset(Vec2::splat(expand));
            let focus_shape = make_shape(expand);
            self.field_focus(focus_bounds, [focus_shape; 2], style, focus * amount);
        }
    }

    fn field_focus(
        &self,
        bounds: Rect,
        [top, bottom]: [ika::draw::Corners; 2],
        style: nori_theme::EntryStyle,
        amount: f32,
    ) {
        let rect = ika_rect(bounds);
        let width = style.focus_width * amount;
        let color = style.focus.alpha_multiply(amount);
        if top == bottom {
            self.painter.canvas().border(rect, top, width, color);
            return;
        }
        let mid = bounds.center().y.round();
        for (y, end, shape) in [(bounds.top(), mid, top), (mid, bounds.bottom(), bottom)] {
            let clip = hbar(bounds, y, end - y);
            if !is_empty(clip) {
                self.painter
                    .with_clip_rect(clip)
                    .canvas()
                    .border(rect, shape, width, color);
            }
        }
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

    crate::setters!(disabled: bool, font: FontId);
    crate::setters!(some
        /// Keep the input role and accessible name when the draft is not mounted.
        input_label: &'a str
    );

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

    pub fn draft(mut self, draft: Option<&'a mut TextEntry>, action: A, label: &'a str) -> Self {
        self.draft = draft.map(|draft| (draft, action, label));
        self
    }

    pub fn centered(mut self, centered: bool) -> Self {
        self.alignment = if centered { 0.5 } else { 0. };
        self
    }
}

pub(crate) fn entry_radius(
    theme: &impl Theme,
    fallback: crate::button::Radius,
) -> crate::button::Radius {
    if theme.button_appearance().pressed_radius.is_some() {
        return fallback;
    }
    match theme.entry_style(false).shape {
        nori_theme::Shape::Rounded(r) | nori_theme::Shape::Continuous(r) => {
            crate::button::Radius::Fixed(r)
        }
        nori_theme::Shape::Capsule => crate::button::Radius::Full,
    }
}

impl<A: Copy + Eq + Hash, T: Theme> Component<A, T> for EditableLabel<'_, A> {
    fn draw(self, frame: &mut Frame<'_, A, T>, bounds: Rect) {
        let content = TextField::content_bounds(bounds);
        let (mut area, mut text, mut leading, mut trailing) = (content, content, 0., 0.);
        let (action, value, input_label) = (self.action, self.value, self.input_label);
        let label = input_label.unwrap_or(value);
        let state = frame.control_state(action, bounds, false, self.disabled);
        let register_display = |frame: &mut Frame<'_, A, T>| {
            let role = if input_label.is_some() {
                Role::TextInput
            } else {
                Role::Button
            };
            frame.register_control(action, label, bounds, state, role);
            if input_label.is_some()
                && let Some(target) = frame.last_target(action)
            {
                target.value = Some(value.into());
            }
        };
        if self.draft.is_none() && !state.focused && !frame.is_visible_padded(bounds, 4.0) {
            register_display(frame);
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
            let amount = frame.edit_transition(action, edit);
            let mut button = Button::new(label, action).disabled(self.disabled).style(
                if self.number.is_some() {
                    ButtonStyle::SURFACE
                } else {
                    ButtonStyle::TEXT
                },
            );
            // Match the entry's corner radius so fields never change shape on click
            // outside Material Expressive's intentional shape morphing.
            button = button.radius(entry_radius(&frame.theme, crate::button::Radius::Style));
            if amount < 1. {
                color = frame.button_surface(&button, bounds, state, 1. - amount).1;
            }
            if amount > 0. {
                let style = frame.theme.entry_style(false);
                let focused = self.draft.as_ref().is_none_or(|(draft, action, _)| {
                    draft.geometry.is_none() || frame.controls.focused() == Some(*action)
                });
                frame.paint_entry(
                    bounds,
                    style,
                    Some(style.background),
                    f32::from(focused),
                    amount,
                );
            }
        }
        let mut measured_value = None;
        if let Some((prefix, unit)) = self.number {
            let min_digits = self.font.width("0").ceil() + 1.;
            let affix = |s: &str| {
                if s.is_empty() {
                    0.
                } else {
                    self.font.width(s).ceil() + 4.
                }
            };
            let (start, suffix) = (affix(prefix), affix(unit));
            let val_text = self
                .draft
                .as_ref()
                .map_or(value, |(draft, _, _)| draft.text());
            let value_width = self.font.width(val_text);
            if self.draft.is_none() {
                measured_value = Some(value_width);
            }
            let extra = ((value_width.ceil() + 1. + start + suffix - area.width()) * 0.5)
                .ceil()
                .clamp(0., (content.left() - bounds.left()).clamp(0., 6.));
            area = area.outset(vec2(extra, 0.));
            text = area;
            if suffix > 0. && suffix + min_digits <= text.width() {
                trailing = suffix;
                text.max.x -= suffix;
            }
            if start > 0. && start + min_digits <= text.width() {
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
            field.show(frame, bounds, action, label, Role::TextInput);
        } else {
            if self.alignment > 0. {
                let width = measured_value.unwrap_or_else(|| self.font.width(value));
                text.min.x += (text.width() - width - 1.).max(0.) * self.alignment;
            }
            register_display(frame);
            frame
                .painter
                .draw_ellipsized_clipped(bounds, text, value, self.font, color, false);
        }
        if let Some((prefix, unit)) = self.number {
            let dim =
                frame
                    .colors()
                    .foreground
                    .alpha_multiply(if self.disabled { 0.275 } else { 0.55 });
            for (affix, left, space) in [
                (prefix, area.left(), leading),
                (unit, area.right() - trailing + 4., trailing),
            ] {
                if space > 4. {
                    frame.painter.draw_ellipsized(
                        Rect::from_xywh(left, area.top(), space - 4., area.height()),
                        affix,
                        self.font,
                        dim,
                    );
                }
            }
        }
    }
}
