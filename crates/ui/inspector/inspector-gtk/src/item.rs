use std::rc::Rc;

use gtk::prelude::ObjectExt;

pub(super) use shrimply_inspector_core::item::PreviewFocusTarget;
use shrimply_inspector_core::{
    BasicInspectorAction,
    document::InspectorToggleAction,
    item::{
        HeaderAction as SharedHeaderAction, HeaderButtonToggle as SharedHeaderButtonToggle,
        HeaderToggle as SharedHeaderToggle, InspectorItemPresentation,
    },
};
use shrimply_inspector_ffi::InspectorItem;

use super::InspectorContext;

pub(super) type HeaderAction = SharedHeaderAction<Rc<dyn Fn()>>;
pub(super) type HeaderToggle = SharedHeaderToggle<Rc<dyn Fn(bool)>>;
pub(super) type HeaderButtonToggle = SharedHeaderButtonToggle<Rc<dyn Fn(bool)>>;

pub(super) struct HeaderModel {
    pub(super) presentation: InspectorItemPresentation,
    pub(super) reset: Option<BasicInspectorAction>,
    pub(super) actions: Vec<SharedHeaderAction<BasicInspectorAction>>,
    pub(super) toggle: Option<SharedHeaderToggle<BasicInspectorAction>>,
    pub(super) button_toggle: Option<SharedHeaderButtonToggle<InspectorToggleAction>>,
}

impl From<&InspectorItem> for HeaderModel {
    fn from(item: &InspectorItem) -> Self {
        Self {
            presentation: item.presentation.clone(),
            reset: item.reset.clone(),
            actions: item.actions.clone(),
            toggle: item.toggle.clone(),
            button_toggle: item.button_toggle.clone(),
        }
    }
}

pub(super) struct Header {
    pub(super) reset: Option<Rc<dyn Fn()>>,
    pub(super) actions: Vec<HeaderAction>,
    pub(super) toggle: Option<HeaderToggle>,
    pub(super) button_toggle: Option<HeaderButtonToggle>,
}

impl Header {
    pub fn new(model: &HeaderModel, context: &InspectorContext) -> Self {
        let action = |action: BasicInspectorAction| -> Rc<dyn Fn()> {
            let controller = context.inspector_core.clone();
            let target = context.list_target.clone();
            let anchor = context.category_bar.downgrade();
            Rc::new(move || {
                let message = match controller.apply_basic_action(&target, &action) {
                    Ok(message) => message,
                    Err(error) => Some(error),
                };
                if let Some(message) = message
                    && let Some(anchor) = anchor.upgrade()
                {
                    shrimply_components_gtk::toast::show_confirmation_text_for_widget(
                        &anchor, &message,
                    );
                }
            })
        };
        let reset = model.reset.clone().map(action);
        let actions = model
            .actions
            .iter()
            .map(|header| HeaderAction {
                icon: header.icon,
                tooltip: header.tooltip,
                sensitive: header.sensitive,
                activate: action(header.activate.clone()),
            })
            .collect();
        let toggle = model.toggle.as_ref().map(|header| {
            let activate = action(header.activate.clone());
            HeaderToggle {
                active: header.active,
                tooltip: header.tooltip,
                activate: Rc::new(move |_| activate()),
            }
        });
        let button_toggle = model.button_toggle.as_ref().map(|header| {
            let controller = context.inspector_core.clone();
            let target = context.list_target.clone();
            let anchor = context.category_bar.downgrade();
            let action = header.activate.clone();
            let preview_focus = context.preview_focus.clone();
            HeaderButtonToggle {
                icon: header.icon,
                active: header.active,
                tooltip: header.tooltip,
                activate: Rc::new(move |active| {
                    if let Err(error) =
                        controller.apply_basic_action(&target, &action.action(active))
                    {
                        if let Some(anchor) = anchor.upgrade() {
                            shrimply_components_gtk::toast::show_confirmation_text_for_widget(
                                &anchor, &error,
                            );
                        }
                        return;
                    }
                    if let Some(focus) = controller.toggle_preview_focus(&target, &action, active) {
                        crate::preview_focus::set(&preview_focus, focus);
                    }
                }),
            }
        });
        Self {
            reset,
            actions,
            toggle,
            button_toggle,
        }
    }
}
