//! Native exports for the shared Ebi editor.
pub use ebi_editor::surface::{BitmapStyle, Editor, Gutter, InlineSnapshot, PixelOrder};
pub use ebi_editor::{Command, KeyInput, Modifiers, Pointer};

#[cfg(feature = "copilot")]
pub mod copilot;
