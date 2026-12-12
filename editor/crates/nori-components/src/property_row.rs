//! Selectable property values. Short values align with the title, while
//! paragraphs wrap underneath it at the available width.
use crate::{
    Component, Frame, Label, Role, TextField, Theme,
    canvas::{FontId, Rect, vec2},
    text_entry::TextEntry,
};

#[derive(Clone, Copy, Default)]
pub struct PropertyLayout {
    pub height: f32,
    inline_width: Option<f32>,
    text_height: f32,
}

impl PropertyLayout {
    pub fn measure(label: &str, value: &str, width: f32, inline_limit: usize) -> Self {
        let body = FontId::body();
        let inline_width = (!value.contains('\n') && value.chars().count() <= inline_limit)
            .then(|| body.width(value).ceil() + 1.)
            .filter(|w| w + body.width(label) + 12. <= width);
        let text_height = if inline_width.is_some() {
            body.line_height()
        } else {
            FontId::supporting().wrapped_height(value, width).ceil()
        };
        let height = (text_height
            + if inline_width.is_none() {
                body.line_height()
            } else {
                0.
            })
            + 20.;
        Self {
            height: height.max(54.),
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
        let mut title = bounds;
        let mut value = bounds;
        let mut field = TextField::new(self.value);
        if let Some(width) = self.layout.inline_width {
            value.min.x = bounds.right() - width;
            title.max.x = value.left() - 12.;
        } else {
            let height = FontId::body().line_height();
            title.min.y = bounds.center().y - (height + self.layout.text_height) * 0.5;
            title.max.y = title.top() + height;
            value = Rect::from_min_size(
                vec2(bounds.left(), title.bottom()),
                vec2(bounds.width(), self.layout.text_height),
            );
            field = field
                .font(FontId::supporting())
                .foreground(ui.foreground().alpha_multiply(0.68));
        }
        ui.draw(Label::new(self.label), title);
        field.show(ui, value, self.select, self.label, Role::TextInput);
    }
}
