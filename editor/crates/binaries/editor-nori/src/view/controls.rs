use super::*;

pub(super) fn icon(painter: &Painter<'_>, name: &str, position: Vec2, size: f32, color: Color) {
    nori_ui::icon(
        painter,
        name,
        Rect::from_center_size(position, Vec2::splat(size)),
        color,
    );
}

/// Extra height for the title when the numeric controls need their own line.
/// Use the same width request as the GTK number picker for each axis.
pub(super) fn number_label_height(
    row: Rect,
    label: &str,
    count: usize,
    width_characters: i32,
    buttons: usize,
) -> f32 {
    use nori_ui::layout::{FORM_GAP, form_row};
    use shrimply_components_core::number::PICKER_COLUMN_WIDTH;
    let count = count.max(1);
    let minimum = count as f32 * (width_characters * PICKER_COLUMN_WIDTH) as f32
        + buttons as f32 * row.height()
        + (count + buttons - 1) as f32 * FORM_GAP;
    let [title, field] = form_row(row, label);
    let font = FontId::body();
    if field.width() < minimum || title.width() < font.width(label) {
        font.line_height().ceil() + FORM_GAP
    } else {
        0.
    }
}

/// Vector components share the value column. Keep the lock square and
/// divide the remaining space equally, independent of the current digits.
pub(super) fn number_fields(
    ui: &mut Ui<'_>,
    mut field: Rect,
    count: usize,
    lock: Option<(Action, bool)>,
    enabled: bool,
) -> impl Iterator<Item = Rect> + use<> {
    use nori_ui::layout::FORM_GAP;
    if let Some((action, locked)) = lock {
        let side = field
            .height()
            .min(field.width())
            .min(ui.theme.sheet_style().control_height);
        let bounds = Rect::from_center_size(
            vec2(field.left() + side * 0.5, field.center().y),
            Vec2::splat(side),
        );
        field.min.x = (bounds.right() + FORM_GAP).min(field.right());
        ui.draw(
            Button::new("Lock proportions", action)
                .role(nori_ui::Role::CheckBox)
                .selected(locked)
                .tooltip("Lock proportions")
                .disabled(!enabled)
                .style(ButtonStyle::TEXT)
                .child(Icon::new(if locked {
                    "changes-prevent-symbolic"
                } else {
                    "changes-allow-symbolic"
                })),
            bounds,
        );
    }
    let gap = FORM_GAP.min(field.width() / count.max(1) as f32);
    let stride = (field.width() + gap) / count.max(1) as f32;
    (0..count).map(move |axis| {
        Rect::from_xywh(
            field.left() + stride * axis as f32,
            field.top(),
            stride - gap,
            field.height(),
        )
    })
}
