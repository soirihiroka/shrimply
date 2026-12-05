//! Native exports for the shared Ebi editor.
pub use ebi_editor::surface::{BitmapStyle, Editor, PixelOrder};
pub use ebi_editor::{Command, KeyInput, Modifiers, Pointer};

#[cfg(feature = "copilot")]
pub mod copilot;

#[derive(Clone, Copy, Eq, PartialEq)]
pub struct InlineSnapshot {
    pub revision: u64,
    pub caret: usize,
}

impl InlineSnapshot {
    pub fn capture(editor: &Editor) -> Option<Self> {
        let caret = editor.caret_byte();
        let after = &editor.source()[caret..];
        (editor.focused()
            && !editor.find_visible()
            && editor.selection_utf16().is_empty()
            && editor.composition_utf16().is_none()
            && editor.source().len() <= 16 * 1024
            && (after.is_empty() || after.starts_with(['\r', '\n'])))
        .then(|| Self {
            revision: editor.revision(),
            caret,
        })
    }
}
