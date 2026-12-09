use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use objc2::{
    ClassType,
    rc::{Retained, Weak},
};
use objc2_app_kit::{NSTextField, NSView, NSWindow};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets};
use serde_json::Value;
use shrimply_components_appkit::{ScrollingColumn, ViewHost, column_stack, inset};
use shrimply_editor_state::{
    player_state::{self, SharedPlayerState},
    preferences::{self, SharedPreferences},
    preview_focus,
};
use shrimply_inspector_core::{InspectorController, InspectorTarget};
use shrimply_inspector_ffi::{
    InspectorCategory, InspectorHost, property_navigation, property_section,
};
use shrimply_project_document::project::Project;
use shrimply_timeline_edit::selection_state;

use crate::{State, control, editing, focus, info};

pub type PresentProperties = fn(&NSWindow, Properties, SharedPreferences, MainThreadMarker);

pub struct Properties {
    host: ViewHost,
    context: control::Context,
    project: Rc<RefCell<Project>>,
    player: SharedPlayerState,
    model: RefCell<Vec<InspectorCategory>>,
    revision: Cell<u64>,
    displayed: RefCell<Option<InspectorCategory>>,
    scroll: RefCell<Option<ScrollingColumn>>,
}

impl Properties {
    pub fn new(
        project: Rc<RefCell<Project>>,
        player: SharedPlayerState,
        preferences: SharedPreferences,
        target: InspectorTarget,
        mtm: MainThreadMarker,
    ) -> Option<Self> {
        if !available(&project.borrow(), &target) {
            return None;
        }
        let host = ViewHost::new(mtm);
        let controller = State::configure_inspector(
            InspectorController::new(project.clone(), player.clone(), selection_state::new()),
            preferences.clone(),
        );
        let model =
            shrimply_inspector_ffi::properties(&controller, target.clone(), info::format_date);
        let context = control::Context {
            root: Weak::new(host.view()),
            focus: focus::FocusMap::new(controller.clone(), preview_focus::new()),
            server_url: Rc::new(RefCell::new(
                preferences::snapshot(&preferences).compute_server_url,
            )),
            preferences,
            controller,
            target,
            dirty: Default::default(),
            force_rebuild: Default::default(),
            polls: Default::default(),
        };
        Some(Self {
            host,
            context,
            project,
            revision: Cell::new(player_state::snapshot(&player).revision),
            player,
            model: RefCell::new(model),
            displayed: RefCell::new(None),
            scroll: RefCell::new(None),
        })
    }

    pub fn view(&self) -> &NSView {
        self.host.view()
    }

    pub fn navigation(&self) -> Value {
        let revision = player_state::snapshot(&self.player).revision;
        if !editing::active(self.view())
            && (self.context.controller.poll_metadata()
                || self.revision.get() != revision
                || self.context.dirty.replace(false))
            && available(&self.project.borrow(), &self.context.target)
        {
            self.revision.set(revision);
            let next = shrimply_inspector_ffi::properties(
                &self.context.controller,
                self.context.target.clone(),
                info::format_date,
            );
            let mut model = self.model.borrow_mut();
            for previous in &mut *model {
                if let Some(updated) = next.iter().find(|category| category.key == previous.key) {
                    previous.clone_from(updated);
                }
            }
        }
        property_navigation(&self.model.borrow(), &self.context.target)
    }

    pub fn show(&self, id: &str, row: Option<usize>, mtm: MainThreadMarker) {
        let model = self.model.borrow();
        let Some(category) = model.iter().find(|category| category.key == id) else {
            return;
        };
        let section = property_section(category);
        if self.displayed.borrow().as_ref() != Some(category) {
            let position = self
                .displayed
                .borrow()
                .as_ref()
                .filter(|previous| previous.key == id)
                .and_then(|_| self.scroll.borrow().as_ref().map(ScrollingColumn::position));
            editing::finish(self.view());
            self.context.polls.borrow_mut().clear();
            self.context.focus.prune();
            let content = column_stack(crate::CONTENT_SPACING, mtm);
            control::append_section(
                &content,
                section,
                &self.context,
                Some(info::label_width(category, mtm)),
                mtm,
            );
            let padded = inset(
                &content,
                NSEdgeInsets {
                    top: crate::CONTENT_INSET,
                    left: crate::CONTENT_INSET,
                    bottom: crate::CONTENT_INSET,
                    right: crate::CONTENT_INSET,
                },
                mtm,
            );
            let scroll = ScrollingColumn::new(&padded, mtm);
            scroll.view().setDrawsBackground(false);
            self.host.set_content(scroll.view().as_super().into());
            self.view().layoutSubtreeIfNeeded();
            if let Some(position) = position {
                scroll.set_position(position);
            }
            self.displayed.replace(Some(category.clone()));
            self.scroll.replace(Some(scroll));
        }
        if let Some(index) = row
            && let Some(control) = section
                .controls
                .iter()
                .filter(|control| control.visible)
                .nth(index)
            && let Some(view) = find_label(self.view(), &shrimply_i18n::text(&control.label))
        {
            view.scrollRectToVisible(view.bounds());
        }
        for poll in self.context.polls.borrow().iter() {
            poll();
        }
    }
}

fn find_label(view: &NSView, label: &str) -> Option<Retained<NSView>> {
    if view
        .downcast_ref::<NSTextField>()
        .is_some_and(|field| field.stringValue().to_string() == label)
    {
        return Some(view.into());
    }
    view.subviews()
        .iter()
        .find_map(|child| find_label(&child, label))
}

fn available(project: &Project, target: &InspectorTarget) -> bool {
    match target {
        InspectorTarget::Item(item) => project.item(item).is_some(),
        InspectorTarget::Track(track) => project.track(track).is_some(),
        _ => false,
    }
}
