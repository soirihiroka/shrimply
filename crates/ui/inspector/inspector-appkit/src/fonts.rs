use super::control::Context;
use objc2::rc::{Retained, Weak};
use objc2_app_kit::{NSCellImagePosition, NSImage, NSTextField, NSView};
use objc2_foundation::{MainThreadMarker, NSString};
use shrimply_components_appkit::{ActionButton, column_append_intrinsic, column_stack, row_stack};
use shrimply_inspector_core::{InspectorControl, font_selector::FamilyEdit};
use shrimply_project_document::project::FontFamily;

pub(super) fn view(
    control: &InspectorControl,
    context: &Context,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let root = column_stack(6.0, mtm);
    let families: Vec<FontFamily> =
        serde_json::from_str(&control.value).expect("font presentation is valid");
    if families.is_empty() {
        column_append_intrinsic(
            &root,
            &NSTextField::labelWithString(&NSString::from_str("System default"), mtm),
        );
    }
    for (index, family) in families.iter().enumerate() {
        let row = row_stack(4.0, mtm);
        let button = picker_button(
            family.name(),
            Some((index, family.clone())),
            &root,
            control,
            context,
            mtm,
        );
        if matches!(family, FontFamily::GoogleFonts { .. }) {
            let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                &NSString::from_str("cloud"),
                Some(&NSString::from_str("Google Fonts")),
            );
            button.view().setImage(image.as_deref());
            button
                .view()
                .setImagePosition(NSCellImagePosition::ImageLeading);
        }
        row.addArrangedSubview(button.view());
        row.addArrangedSubview(&NSView::new(mtm));
        for (symbol, label, enabled, edit) in [
            (
                "chevron.up",
                "Move font up",
                index > 0,
                FamilyEdit::Move { index, offset: -1 },
            ),
            (
                "chevron.down",
                "Move font down",
                index + 1 < families.len(),
                FamilyEdit::Move { index, offset: 1 },
            ),
            ("trash", "Remove font", true, FamilyEdit::Remove(index)),
        ] {
            let context = context.clone();
            let control = control.clone();
            let button = ActionButton::symbol(
                symbol,
                label,
                move || {
                    context.end_editing();
                    context.refresh(context.controller.edit_control_font_family(
                        &context.target,
                        &control,
                        edit.clone(),
                    ))
                },
                mtm,
            );
            button.view().setEnabled(enabled);
            row.addArrangedSubview(button.view());
        }
        column_append_intrinsic(&root, &row);
    }
    let add = picker_button("Add font…", None, &root, control, context, mtm);
    column_append_intrinsic(&root, add.view());
    root.into_super()
}

fn picker_button(
    title: &str,
    selected: Option<(usize, FontFamily)>,
    root: &NSView,
    control: &InspectorControl,
    context: &Context,
    mtm: MainThreadMarker,
) -> ActionButton {
    let root = Weak::new(root);
    let context = context.clone();
    let control = control.clone();
    ActionButton::new(
        title,
        move || {
            context.end_editing();
            if let Some(window) = root.load().and_then(|root| root.window()) {
                let controller = context.controller.clone();
                let target = context.target.clone();
                let control = control.clone();
                let dirty = context.dirty.clone();
                let index = selected.as_ref().map(|(index, _)| *index);
                let current = selected.as_ref().map(|(_, family)| family.clone());
                let Ok(families) = controller.control_font_families(&target, &control) else {
                    return;
                };
                if index.is_some_and(|index| families.get(index) != current.as_ref()) {
                    return;
                }
                super::font_picker::show(
                    &window,
                    current,
                    move |family| {
                        if controller.target() != target
                            || controller.control_font_families(&target, &control)? != families
                        {
                            return Err(
                                shrimply_i18n::text("Inspector font list changed").into_owned()
                            );
                        }
                        let edit = match index {
                            Some(index) => FamilyEdit::Replace { index, family },
                            None => FamilyEdit::Append(family),
                        };
                        controller.edit_control_font_family(&target, &control, edit)?;
                        dirty.set(true);
                        Ok(())
                    },
                    mtm,
                );
            }
        },
        mtm,
    )
}
