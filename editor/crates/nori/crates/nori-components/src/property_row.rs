//! Selectable property values. Short values align with the title, while
//! paragraphs wrap underneath it at the available width.
use crate::{
    Component, Frame, Label, Role, TextField, Theme,
    canvas::{FontId, Rect},
    layout::stack_vertical,
    text_entry::TextEntry,
};

#[derive(Clone, Copy, Default)]
pub struct PropertyLayout {
    pub height: f32,
    inline_width: Option<f32>,
    text_height: f32,
}

impl PropertyLayout {
    pub fn measure(
        theme: &impl Theme,
        label: &str,
        entry: &TextEntry,
        width: f32,
        inline_limit: usize,
    ) -> Self {
        let value = entry.text();
        let padding = if entry.is_read_only() {
            0.
        } else {
            2. * theme.entry_style(false).horizontal_padding
        };
        let body = FontId::body();
        let line_h = body.line_height();
        let inline_width = (!value.contains('\n') && value.chars().count() <= inline_limit)
            .then(|| body.width(value).ceil() + 1. + padding)
            .filter(|w| w + body.width(label) + 12. <= width);
        let (text_height, extra) = if inline_width.is_some() {
            (line_h, 0.)
        } else {
            (
                FontId::supporting()
                    .wrapped_height(value, (width - padding).max(1.))
                    .ceil(),
                line_h,
            )
        };
        Self {
            height: (text_height + extra + 20.).max(54.),
            inline_width,
            text_height,
        }
    }
}

pub struct PropertyRow<'a, A> {
    pub label: &'a str,
    pub value: &'a mut TextEntry,
    pub select: A,
    pub layout: PropertyLayout,
}

impl<A: Copy + Eq + std::hash::Hash, T: Theme> Component<A, T> for PropertyRow<'_, A> {
    fn draw(self, ui: &mut Frame<'_, A, T>, bounds: Rect) {
        let mut field = TextField::new(self.value);
        let [title, value] = if let Some(width) = self.layout.inline_width {
            let mut title = bounds;
            let mut value = bounds;
            value.min.x = bounds.right() - width;
            title.max.x = value.left() - 12.;
            [title, value]
        } else {
            field = field
                .font(FontId::supporting())
                .foreground(ui.foreground().alpha_multiply(0.68));
            stack_vertical(
                bounds,
                FontId::body().line_height(),
                Some(self.layout.text_height),
                0.,
            )
        };
        ui.draw(Label::new(self.label), title);
        field.show(ui, value, self.select, self.label, Role::TextInput);
    }
}
