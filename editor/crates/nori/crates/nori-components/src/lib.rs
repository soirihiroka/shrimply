//! Composable controls and layout for native Nori surfaces.

mod alert;
pub use alert::AlertDialog;
pub use canvas::Paragraph;
pub mod button;
pub mod canvas;
mod check_button;
pub use check_button::CheckButton;
#[cfg(feature = "code-editor")]
pub mod code_editor;
#[cfg(feature = "code-editor")]
pub use code_editor::CodeEditor;
pub mod color_grading;
pub use color_grading::{
    ColorGradingState, ColorGradingValues, GradingAction, GradingParam, GradingTab, GradingWheel,
};
mod combo_row;
pub use combo_row::ComboRow;
mod composition;
pub mod dropdown;
mod glass_handle;
pub use glass_handle::GlassHandle;
mod expander;
pub use expander::Expander;
pub mod image;
pub use image::{Icon, Image};
pub mod label;
pub mod layout;
pub mod list_item;
#[cfg(feature = "lsp")]
pub mod lsp;
mod math;
pub use math::{clipped, progress_bar};
pub mod modal;
pub use composition::PageTransition;
mod progress;
pub use progress::LinearProgress;
mod property_row;
pub use property_row::{PropertyLayout, PropertyRow};
mod recycled_list;
pub use recycled_list::RecycledList;
mod row_group;
pub use row_group::RowGroup;
pub mod scale;
mod sheet;
pub use sheet::{NavigationSlide, Sheet, SheetResponse};
mod sidebar_item;
pub use sidebar_item::SidebarItem;
mod spin_row;
pub mod spinner;
pub use spin_row::SpinRow;
pub mod split_view;
pub use spinner::Spinner;
pub use split_view::{NavigationPage, Panes, SplitView};
pub mod scroll_effect;
pub mod scrollbar;
mod tab_bar;
pub mod text_entry;
pub mod text_field;
pub use tab_bar::TabBar;
mod toast;
pub use toast::ToastOverlay;
pub mod toggle;
mod toggle_group;
pub use toggle_group::ToggleGroup;
mod tool_rail;
pub use tool_rail::ToolRail;
pub mod tree;
pub mod tree_view;
mod value_row;
pub use value_row::ValueRow;
mod window_header;
pub use tree::Tree;
pub use tree_view::{RowPart, TreeRow, TreeRowSlot, TreeView, VisibleRow, flatten_visible};
pub use window_header::{Caption, WindowButtons, WindowHeader, leading_close_button};

pub use button::{Button, ButtonChild, ButtonColor, ButtonStyle, ButtonVariant};
pub use composition::{
    Component, Controls, Frame, Layer, LayerStats, Mount, Palette, SafeArea, ScrollView, Surface,
    Theme, View, icon,
};
pub use dropdown::{Dropdown, DropdownItems, DropdownOption, DropdownState};
pub use ika::gpu::scene::materials::EdgePocket as ScrollEdgeStyle;
pub use label::{Label, Readout};
pub use list_item::ListItem;
pub use modal::{BackPreview, Modal, ModalState};
pub use nori::input::drag;
pub use nori::virtual_list::{RecyclePool, ScrollInput, VariableHeights, VirtualList};
pub use nori_frame as frame;
pub use nori_input::{
    AutoScroll, ControlEvent, Dispatch, Pointer, Progress, Role, ScrollAxes, accesskit,
};
pub use nori_theme::{self as theme, ResolvedTheme, Style};
pub use scroll_effect::ScrollViewEffects;
pub use text_field::{EditableLabel, TextField};
pub use toggle::Switch;

fn next_revision() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

macro_rules! setters {
    ($($(#[$meta:meta])* $name:ident : $ty:ty),* $(,)?) => {
        $($(#[$meta])* pub fn $name(mut self, value: $ty) -> Self { self.$name = value; self })*
    };
    (some $($(#[$meta:meta])* $name:ident : $ty:ty),* $(,)?) => {
        $($(#[$meta])* pub fn $name(mut self, value: $ty) -> Self { self.$name = Some(value); self })*
    };
    (flag $($(#[$meta:meta])* $name:ident),* $(,)?) => {
        $($(#[$meta])* pub fn $name(mut self) -> Self { self.$name = true; self })*
    };
}
pub(crate) use setters;
