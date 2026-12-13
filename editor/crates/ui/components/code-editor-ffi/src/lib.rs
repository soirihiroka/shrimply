//! Native exports for the shared Ebi editor.
pub use ebi_editor::surface::{Editor, Gutter, InlineSnapshot, InputStamp};
pub use ebi_editor::{Command, KeyInput, Modifiers, Pointer, byte_at_utf16, utf16_at_byte};

#[cfg(feature = "copilot")]
pub mod copilot;
#[cfg(feature = "nori-field")]
pub mod nori;
