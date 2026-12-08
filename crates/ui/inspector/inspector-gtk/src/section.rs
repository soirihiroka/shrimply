use std::cell::RefCell;

use adw::prelude::*;
use hashbrown::HashMap;
use shrimply_components_gtk::{tr, ui::KeyedBox};
use shrimply_inspector_core::{ControlKind, ControlRowRole, InspectorControl};

use crate::{InspectorContext, control, ui::control_row};

pub(super) type UpdateControl = Box<dyn Fn(&InspectorControl)>;

pub(super) struct InspectorSection {
    pub(super) rows: gtk::Box,
    pub(super) update: RefCell<Option<UpdateControl>>,
}

impl InspectorSection {
    pub(super) fn controls() -> Self {
        Self {
            rows: gtk::Box::builder()
                .orientation(gtk::Orientation::Vertical)
                .spacing(8)
                .hexpand(true)
                .build(),
            update: Default::default(),
        }
    }

    pub(super) fn add_control_row(&self, label: &str, child: &impl IsA<gtk::Widget>) {
        self.add_wide_control(&control_row(label, child));
    }

    pub(super) fn add_wide_control(&self, child: &impl IsA<gtk::Widget>) {
        self.rows.append(child);
    }

    pub(super) fn into_widget(self) -> gtk::Widget {
        self.rows.upcast()
    }
}

pub(super) struct SectionView(KeyedBox<(String, usize), RowView>);

impl SectionView {
    pub(super) fn new() -> Self {
        Self(KeyedBox::new(gtk::Orientation::Vertical, 8))
    }

    pub(super) fn widget(&self) -> &gtk::Box {
        self.0.widget()
    }

    pub(super) fn reconcile(
        &mut self,
        model: &shrimply_inspector_core::InspectorSection,
        context: &InspectorContext,
    ) {
        let mut controls = model
            .controls
            .iter()
            .filter(|control| control.visible)
            .peekable();
        let mut occurrences = HashMap::new();
        let rows = std::iter::from_fn(|| {
            let first = controls.next()?;
            let mut row = vec![first];
            if let Some(group) = first.row_group {
                while controls
                    .peek()
                    .is_some_and(|control| control.row_group == Some(group))
                {
                    row.push(controls.next().expect("grouped control"));
                }
            } else if first.kind == ControlKind::InfoHeading || information_property(first) {
                while controls
                    .peek()
                    .is_some_and(|control| information_property(control))
                {
                    row.push(controls.next().expect("information property"));
                }
            }
            let occurrence = occurrences.entry(first.path.as_str()).or_insert(0);
            let key = (first.path.clone(), *occurrence);
            *occurrence += 1;
            Some((key, row))
        });
        self.0.reconcile(
            rows,
            |view, row| view.update(row),
            |row| RowView::build(row, context),
        );
    }
}

fn information_property(control: &InspectorControl) -> bool {
    control.kind == ControlKind::ReadOnly
        && control.preview_focus.is_none()
        && control.row_group.is_none()
}

struct RowView {
    controls: Vec<InspectorControl>,
    updates: Vec<Option<UpdateControl>>,
    _listener_scope: std::rc::Rc<()>,
}

impl RowView {
    fn build(controls: Vec<&InspectorControl>, context: &InspectorContext) -> (gtk::Widget, Self) {
        let context = context.with_listener_scope();
        let first = controls[0];
        let mut updates = Vec::new();
        let widget = if first.row_group.is_some() {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            for control in &controls {
                let native = InspectorSection::controls();
                let mut control = (*control).clone();
                let primary = control.row_role == ControlRowRole::Primary;
                if control.row_role == ControlRowRole::Auxiliary {
                    control.tooltip = control.label.clone();
                    control.label.clear();
                }
                control::add_control(&native, &context, &context.list_target, control);
                updates.push(native.update.take());
                let native = native.into_widget();
                native.set_hexpand(primary);
                row.append(&native);
            }
            row.upcast()
        } else if first.kind == ControlKind::InfoHeading || information_property(first) {
            let group = adw::PreferencesGroup::new();
            for control in &controls {
                if control.kind == ControlKind::InfoHeading {
                    group.set_title(tr!(&control.label).as_ref());
                } else {
                    group.add(&super::info::property_row(&control.label, &control.value));
                }
            }
            group.upcast()
        } else {
            let native = InspectorSection::controls();
            control::add_control(&native, &context, &context.list_target, first.clone());
            updates.push(native.update.take());
            native.into_widget()
        };
        let view = Self {
            controls: controls.into_iter().cloned().collect(),
            updates,
            _listener_scope: context.listener_scope,
        };
        (widget, view)
    }

    fn update(&mut self, next: &[&InspectorControl]) -> bool {
        if self.controls.len() != next.len()
            || !self
                .controls
                .iter()
                .zip(next.iter().copied())
                .enumerate()
                .all(|(index, (old, new))| {
                    old == new
                        || self.updates.get(index).is_some_and(Option::is_some)
                            && numeric_widget_matches(old, new)
                })
        {
            return false;
        }
        for (index, (old, new)) in self
            .controls
            .iter_mut()
            .zip(next.iter().copied())
            .enumerate()
        {
            if let Some(Some(update)) = self.updates.get(index) {
                update(new);
            }
            if &*old != new {
                old.clone_from(new);
            }
        }
        true
    }
}

fn numeric_widget_matches(old: &InspectorControl, new: &InspectorControl) -> bool {
    let mut layout = old.clone();
    layout.value.clone_from(&new.value);
    layout.components.clone_from(&new.components);
    layout.scalar_graph.clone_from(&new.scalar_graph);
    if old.automatic.is_some()
        && new.automatic.is_some()
        && !old.layered.keyframes
        && !new.layered.keyframes
        && !old.layered.expression
        && !new.layered.expression
    {
        // A live adjustment can create a constant manual curve and leave the editor layout intact.
        layout.automatic = new.automatic;
        layout.timeline_id = new.timeline_id;
    }
    layout == *new
}
