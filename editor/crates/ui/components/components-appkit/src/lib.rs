#![cfg(target_os = "macos")]

mod code_editor;
pub use code_editor::CodeEditorView;

mod action;
mod color_picker;
mod controls;
mod effect;
pub mod export_dialog;
mod font_picker;
mod frame_graph;
mod host;
mod inspector;
pub mod menu;
mod number_picker;
mod scoped_url;
pub use scoped_url::{ScopedUrl, pasteboard_file_urls};
mod scrolling;
mod spinner;
mod text_input;
pub mod transport;

pub use action::{attach as attach_control, attach_menu};
pub use color_picker::{ColorPicker, ColorPickerBuilder};
pub use controls::{
    ActionButton, ProgressButton, ProgressButtonState, ReadOnlyField, SearchChoices, StringChoice,
    StringSelector, Switch, Tab, Tabs, bundled_symbol, choice_menu, column_append,
    column_append_intrinsic, column_stack, control_row, control_row_with_suffix, group_box, inset,
    live_performance, modifier_menu, playback_shortcuts, row_stack, search_field,
    show_searchable_menu_at, show_searchable_popover_at, sized_symbol, split_button, switch_row,
    symbol, table_cell,
};
pub use effect::{EffectRole, EffectView};
pub use font_picker::{FontPicker, FontPickerBuilder, FontPickerItem};
pub use frame_graph::{FrameGraph, SharedFrameGraphState};
pub use host::ViewHost;
pub use inspector::{ExpressionEditor, InspectorCard, InspectorGraphProperty};
pub use number_picker::{
    Number2Picker, Number2PickerParts, Number3Picker, Number3PickerParts, NumberPicker,
    NumberPickerHandle, NumberPickerParts,
};
pub use scrolling::ScrollingColumn;
pub use spinner::{ActivityIndicator, Spinner};
pub use text_input::{MultilineTextInput, SingleLineTextInput};

pub const PROJECT_FILE_PASTEBOARD_TYPE: &str = "dev.shrimply.project-file";
