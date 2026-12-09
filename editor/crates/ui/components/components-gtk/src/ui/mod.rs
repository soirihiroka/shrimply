mod category_dialog;
pub use category_dialog::CategoryDialog;

mod activity_indicator;
mod code_editor_surface;
mod color_picker;
mod color_swatch;
mod control_row;
mod frame_graph;
mod i18n;
mod inspector_card;
mod inspector_layered_property;
mod inspector_property_row;
mod keyed_box;
mod live_performance;
mod menu;
mod modifier_menu;
mod multiline_text_input;
mod number_picker;
mod pointer_lock;
mod progress_button;
mod read_only_field;
mod selector;
mod single_line_text_input;
mod split_button;
mod switch_row;
mod tabs;
mod tag_editor;
mod tag_pill;

pub use activity_indicator::ActivityIndicator;
pub use code_editor_surface::{
    EXPRESSION_FORMAT_ACTION, activate_code_editor_history_command, code_editor_surface,
};
pub use color_picker::{
    ColorPicker, ColorPickerBuilder, ColorPickerHandle, ColorPickerParts, WeakColorPickerHandle,
};
pub use control_row::control_row;
pub use frame_graph::{FrameGraph, SharedFrameGraphState};
pub use i18n::{I18nAlertDialogExt, I18nFileFilterExt, I18nMenuExt, I18nWidgetExt, menu_item_i18n};
pub use inspector_card::InspectorCard;
pub use inspector_layered_property::{InspectorLayeredProperty, InspectorLayeredPropertyBuilder};
pub use inspector_property_row::InspectorPropertyRow;
pub use keyed_box::KeyedBox;
pub use live_performance::live_performance;
pub use menu::{
    action_menu_sheet, adaptive_menu, adaptive_popover, menu_action, menu_sheet, unparent_on_close,
};
pub use modifier_menu::{
    SearchMenuItem, modifier_menu, searchable_menu, searchable_menu_at, searchable_popover,
};
pub use multiline_text_input::{MultilineTextInput, MultilineTextInputBuilder};
pub use number_picker::{
    Number2Picker, Number2PickerParts, Number3Picker, NumberPicker, NumberPickerHandle,
    number_field_row,
};
pub use pointer_lock::PointerLock;
pub use progress_button::{ProgressButton, ProgressButtonState};
pub use read_only_field::{ReadOnlyField, ReadOnlyFieldBuilder, property_row, read_only_field};
pub use selector::{
    StringChoice, StringSelector, adaptive_choice, dropdown, enum_dropdown, enum_selector,
    labeled_string_selector, selector, string_selector,
};
pub use shrimply_components_core::selector::{matches_query, search_rank};
pub use single_line_text_input::{SingleLineTextInput, SingleLineTextInputBuilder};
pub use split_button::split_button;
pub use switch_row::switch_row;
pub use tabs::{bind_stack_tabs, stack_tabs, tabs};
pub use tag_editor::tag_editor;
pub use tag_pill::tag_pill;

pub fn settings_dialog(
    title: &str,
    size: (i32, i32),
    page: &impl gtk::prelude::IsA<gtk::Widget>,
) -> (adw::Dialog, adw::HeaderBar) {
    let header = adw::HeaderBar::new();
    let content = adw::ToolbarView::new();
    content.add_top_bar(&header);
    content.set_content(Some(page));
    let dialog = adw::Dialog::builder()
        .title(title)
        .content_width(size.0)
        .content_height(size.1)
        .child(&content)
        .build();
    (dialog, header)
}
