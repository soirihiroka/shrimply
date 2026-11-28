pub(crate) use shrimply_inspector_ffi::{
    BasicInspectorAction as InspectorAction, InspectorItem, InspectorListItem,
};
pub(crate) type HeaderAction = shrimply_inspector_core::item::HeaderAction<InspectorAction>;
