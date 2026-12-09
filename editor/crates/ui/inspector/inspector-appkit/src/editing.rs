use objc2_app_kit::{NSControl, NSTextView, NSView};
use shrimply_components_appkit::{CodeEditorView, ColorPicker};

pub(super) fn active(view: &NSView) -> bool {
    if view.window().is_none() || view.isHiddenOrHasHiddenAncestor() {
        return false;
    }
    if has_text_editor(view)
        || view
            .downcast_ref::<ColorPicker>()
            .is_some_and(ColorPicker::is_active)
    {
        return true;
    }
    view.subviews().iter().any(|child| active(&child))
}

fn has_text_editor(view: &NSView) -> bool {
    // A field editor is shared by the window and need not be a descendant of its
    // NSTextField. Walk the controls as well as checking standalone NSTextViews.
    view.downcast_ref::<NSControl>()
        .is_some_and(|control| control.currentEditor().is_some())
        || (view.downcast_ref::<CodeEditorView>().is_some()
            || view
                .downcast_ref::<NSTextView>()
                .is_some_and(NSTextView::isEditable))
            && view
                .window()
                .and_then(|window| window.firstResponder())
                .and_then(|responder| responder.downcast::<NSView>().ok())
                .is_some_and(|responder| std::ptr::eq(&*responder, view))
}

pub(super) fn finish(view: &NSView) {
    if has_text_editor(view) {
        assert!(
            view.window()
                .expect("active editor must have a window")
                .makeFirstResponder(None),
            "inspector editor refused to finish before removal"
        );
    }
    if let Some(picker) = view.downcast_ref::<ColorPicker>() {
        picker.cancel();
    }
    for child in view.subviews() {
        finish(&child);
    }
}

pub(super) fn cancel_color_pickers(view: &NSView) {
    if let Some(picker) = view.downcast_ref::<ColorPicker>() {
        picker.cancel();
    }
    for child in view.subviews() {
        cancel_color_pickers(&child);
    }
}
