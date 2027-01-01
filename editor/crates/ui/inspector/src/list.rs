use std::collections::HashMap;

use crate::InspectorTarget;

#[derive(Default)]
pub struct InspectorListState {
    pub media_query: String,
    targets: HashMap<InspectorTarget, TargetListState>,
}

#[derive(Default)]
struct TargetListState {
    active_category: String,
    expanded_items: HashMap<String, bool>,
}

impl InspectorListState {
    pub fn active_category(&self, target: &InspectorTarget) -> Option<&str> {
        self.targets
            .get(target)
            .map(|state| state.active_category.as_str())
    }

    pub fn set_active_category(&mut self, target: &InspectorTarget, category: &str) {
        self.targets
            .entry(target.clone())
            .or_default()
            .active_category = category.to_string();
    }

    pub fn expanded(&self, target: &InspectorTarget, key: &str) -> bool {
        self.expanded_or(
            target,
            key,
            matches!(
                key,
                "live-input"
                    | "transform"
                    | "transition"
                    | "text"
                    | "caption-text"
                    | "tts"
                    | "keyboard"
                    | "keyboard-note"
                    | "ebi-parameters"
                    | "signals"
            ),
        )
    }

    pub fn expanded_or(&self, target: &InspectorTarget, key: &str, default: bool) -> bool {
        self.targets
            .get(target)
            .and_then(|state| state.expanded_items.get(key))
            .copied()
            .unwrap_or(default)
    }

    pub fn set_expanded(&mut self, target: &InspectorTarget, key: &str, expanded: bool) {
        self.targets
            .entry(target.clone())
            .or_default()
            .expanded_items
            .insert(key.to_string(), expanded);
    }
}
