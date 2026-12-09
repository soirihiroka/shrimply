use std::collections::HashMap;
use std::hash::Hash;

use gtk::prelude::*;

struct Child<View> {
    view: View,
    widget: gtk::Widget,
}

/// Keeps widgets mounted across model updates when their keys and views still match.
pub struct KeyedBox<Key, View> {
    container: gtk::Box,
    children: HashMap<Key, Child<View>>,
}

impl<Key: Eq + Hash, View> KeyedBox<Key, View> {
    pub fn new(orientation: gtk::Orientation, spacing: i32) -> Self {
        Self {
            container: gtk::Box::new(orientation, spacing),
            children: HashMap::new(),
        }
    }

    pub fn widget(&self) -> &gtk::Box {
        &self.container
    }

    pub fn reconcile<Model>(
        &mut self,
        models: impl IntoIterator<Item = (Key, Model)>,
        mut update: impl FnMut(&mut View, &Model) -> bool,
        mut build: impl FnMut(Model) -> (gtk::Widget, View),
    ) {
        let mut next = HashMap::with_capacity(self.children.len());
        let mut previous = None;
        for (key, model) in models {
            let existing = self.children.remove(&key).and_then(|mut child| {
                if update(&mut child.view, &model) {
                    Some(child)
                } else {
                    self.container.remove(&child.widget);
                    None
                }
            });
            let child = existing.unwrap_or_else(|| {
                let (widget, view) = build(model);
                self.container
                    .insert_child_after(&widget, previous.as_ref());
                Child { view, widget }
            });
            if child.widget.prev_sibling() != previous {
                self.container
                    .reorder_child_after(&child.widget, previous.as_ref());
            }
            previous = Some(child.widget.clone());
            assert!(next.insert(key, child).is_none(), "duplicate widget key");
        }
        for child in self.children.drain().map(|(_, child)| child) {
            self.container.remove(&child.widget);
        }
        self.children = next;
    }
}
