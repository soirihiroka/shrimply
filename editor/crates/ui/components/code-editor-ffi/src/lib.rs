//! Native exports for the shared Ebi editor.
pub use ebi_editor::surface::{Editor, Gutter, InlineSnapshot};
pub use ebi_editor::{Command, KeyInput, Modifiers, Pointer};

#[cfg(feature = "copilot")]
pub mod copilot;
