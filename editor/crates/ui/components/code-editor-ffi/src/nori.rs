//! One interactive Ika surface for script and property-expression editors.
use crate::Editor;
#[cfg(feature = "copilot")]
use crate::copilot::Inline;
use nori_ui::{
    Frame, ResolvedTheme, Role, ScrollAxes,
    canvas::{Affine2, Rect},
    text_entry::CursorTimer,
};
use std::hash::Hash;

pub struct CodeField {
    pub editor: Editor,
    #[cfg(feature = "copilot")]
    pub inline: Option<Inline>,
    pub to_local: Affine2,
    pub caret: Rect,
    pub axes: Option<ScrollAxes>,
    blink: CursorTimer,
}

impl CodeField {
    pub fn new(editor: Editor, #[cfg(feature = "copilot")] inline: Option<Inline>) -> Self {
        Self {
            editor,
            #[cfg(feature = "copilot")]
            inline,
            to_local: Affine2::IDENTITY,
            caret: Rect::default(),
            axes: None,
            blink: CursorTimer::default(),
        }
    }

    pub fn focus(&mut self, focus: bool) -> bool {
        if self.editor.focused() == focus {
            return false;
        }
        if !focus {
            self.editor.cancel_composition();
        }
        self.editor.focus(focus);
        self.blink.restart();
        true
    }

    pub fn changed(&mut self) -> bool {
        self.blink.restart();
        self.editor.changed()
    }

    #[cfg(feature = "copilot")]
    pub fn poll(&mut self) -> bool {
        self.inline
            .as_mut()
            .is_some_and(|inline| inline.tick(&self.editor))
    }

    pub fn show<A: Copy + Eq + Hash>(
        &mut self,
        ui: &mut Frame<'_, A, ResolvedTheme>,
        bounds: Rect,
        action: A,
        label: &str,
    ) {
        if bounds.height() <= 0. || bounds.width() <= 0. {
            return;
        }
        self.to_local = Affine2::from_translation(-bounds.min) * ui.surface_transform().inverse();
        ui.register_control(
            action,
            label,
            bounds,
            Default::default(),
            Role::MultilineTextInput,
        );
        let editor = &mut self.editor;
        editor.themed_viewport(bounds.width(), bounds.height(), ui.theme.colors);
        let visible = editor.focused()
            && ui.controls.window_active
            && editor.composition_utf16().is_none()
            && editor.selected_text().is_empty();
        let (alpha, deadline) = self.blink.alpha(visible, ui.controls.cursor_blink);
        editor.set_caret_alpha(alpha);
        if let Some(at) = deadline {
            ui.controls.redraw_at(at);
        }
        #[cfg(feature = "copilot")]
        let ghost = self.inline.as_mut().and_then(|inline| inline.ghost(editor));
        ui.controls.animating |= editor.tick().1;
        let canvas = ui.painter.canvas();
        canvas.save();
        canvas.translate(bounds.min);
        #[cfg(not(feature = "copilot"))]
        let ghost = None;
        let result = editor.draw_with_inline(canvas, ghost);
        canvas.restore();
        if let Err(error) = result {
            ui.label(bounds, &error, 13.);
        }
        self.caret = ui.surface_bounds(editor.caret_rect().translated(bounds.min));
        let (viewport, content) = editor.scroll_extents();
        self.axes = ScrollAxes::overflow(content.into(), viewport.into());
    }
}
