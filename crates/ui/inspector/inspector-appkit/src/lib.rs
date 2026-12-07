#![cfg(target_os = "macos")]

mod control;
mod editing;
mod file_properties;
mod files;
mod focus;
pub mod font_picker;
mod fonts;
mod info;
mod layered;
#[cfg(debug_assertions)]
mod layout_debug;
mod media_drop;
mod tag_rows;
mod tts;

use objc2::ClassType;
use objc2::rc::{Retained, Weak};
use objc2_app_kit::{NSStackView, NSView};
use objc2_foundation::{MainThreadMarker, NSEdgeInsets};
use shrimply_components_appkit::{
    InspectorCard, ScrollingColumn, Switch, Tab, Tabs, ViewHost, column_append_intrinsic,
    column_stack, inset,
};
use shrimply_editor_state::player_state;
use shrimply_inspector_core::{InspectorController, InspectorSection, InspectorTarget};
use shrimply_inspector_ffi::{InspectorDocument, InspectorItem, InspectorListItem};
use shrimply_project_document::project::Project;
use shrimply_timeline_edit::selection_state;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const CONTENT_SPACING: f64 = 10.0;
const CONTENT_INSET: f64 = 12.0;
const CONTROL_SPACING: f64 = 8.0;

pub struct Inspector {
    _focus_monitor: focus::FocusMonitor,
    state: Rc<State>,
}

struct State {
    #[cfg(debug_assertions)]
    layout_diagnostic_pending: Cell<bool>,
    server_url: Rc<RefCell<String>>,
    preferences: shrimply_editor_state::preferences::SharedPreferences,
    controller: InspectorController,
    player: player_state::SharedPlayerState,
    host: ViewHost,
    dirty: Rc<Cell<bool>>,
    force_rebuild: Rc<Cell<bool>>,
    polls: control::Polls,
    cards: RefCell<Vec<Rc<CardBody>>>,
    list: Rc<RefCell<shrimply_inspector_core::list::InspectorListState>>,
    focus: Rc<focus::FocusMap>,
    visible_document: RefCell<Option<InspectorDocument>>,
    visible_scroll: Rc<RefCell<Option<ScrollingColumn>>>,
    media_drop: RefCell<Weak<media_drop::MediaDrop>>,
    media_selection: Rc<RefCell<media_drop::Selection>>,
    font_activation: RefCell<Option<shrimply_inspector_core::font_cache::ProjectFontActivation>>,
}

struct CardBody {
    controls: Weak<NSStackView>,
    section: RefCell<InspectorSection>,
    dirty: Cell<bool>,
    expanded: Cell<bool>,
    context: control::Context,
}

impl CardBody {
    fn populate(&self, mtm: MainThreadMarker) {
        if !self.dirty.get() {
            return;
        }
        let Some(controls) = self.controls.load() else {
            return;
        };
        if editing::active(&controls) {
            return;
        }
        self.dirty.set(false);
        editing::finish(&controls);
        self.context.polls.borrow_mut().clear();
        for child in controls.arrangedSubviews().iter() {
            controls.removeArrangedSubview(&child);
            child.removeFromSuperview();
        }
        self.context.focus.prune();
        control::append_section(&controls, &self.section.borrow(), &self.context, None, mtm);
    }

    fn poll(&self, mtm: MainThreadMarker) {
        if !self.expanded.get()
            || self.controls.load().is_none_or(|controls| {
                controls.window().is_none() || controls.isHiddenOrHasHiddenAncestor()
            })
        {
            return;
        }
        self.populate(mtm);
        for poll in self.context.polls.borrow().iter() {
            poll();
        }
    }
}

impl Inspector {
    pub fn new(
        project: Rc<RefCell<Project>>,
        player: player_state::SharedPlayerState,
        selection: selection_state::SharedSelectionState,
        clipboard: shrimply_property_transfer::SharedClipboard,
        preview_focus: Option<shrimply_editor_state::preview_focus::SharedPreviewFocus>,
        preferences: shrimply_editor_state::preferences::SharedPreferences,
        mtm: MainThreadMarker,
    ) -> Self {
        let project_dialog = preview_focus.is_none();
        let preview_focus = preview_focus.unwrap_or_else(shrimply_editor_state::preview_focus::new);
        let dirty = Rc::new(Cell::new(true));
        if !project_dialog {
            selection_state::connect_named(&selection, "AppKit inspector selection", {
                let dirty = dirty.clone();
                move || dirty.set(true)
            });
            player_state::connect_named(&player, "AppKit inspector project", {
                let dirty = dirty.clone();
                move |event| {
                    if matches!(
                        event,
                        player_state::PlayerEvent::Project(player_state::ProjectChange {
                            inspector: true,
                            ..
                        })
                    ) || matches!(
                        event,
                        player_state::PlayerEvent::State(player_state::StateChange {
                            position: Some(
                                player_state::PositionChange::Seek
                                    | player_state::PositionChange::Step
                            ),
                            ..
                        })
                    ) {
                        dirty.set(true);
                    }
                }
            });
        }
        let snapshot = shrimply_editor_state::preferences::snapshot(&preferences);
        let font_activation = (!project_dialog)
            .then(|| {
                shrimply_inspector_core::font_cache::activate_project_google_fonts(
                    &project.borrow(),
                    &snapshot.default_text_font_family,
                )
            })
            .flatten();
        let controller = InspectorController::new(project, player.clone(), selection)
            .with_default_text_font(snapshot.default_text_font_family)
            .with_property_clipboard(clipboard)
            .with_preferences(preferences.clone())
            .with_analysis_backend(
                shrimply_inspector_core::InspectorAnalysisBackend::default()
                    .camera(shrimply_preview_render_metal::camera_reconstruction::analyze)
                    .transparent_fill(
                        shrimply_preview_render_metal::transparent_fill_analysis::analyze,
                    )
                    .visual_cache(shrimply_preview_render_metal::modifier_cache::bake),
            );
        let controller = if project_dialog {
            controller.for_project_dialog()
        } else {
            controller
        };
        let state = Rc::new(State {
            #[cfg(debug_assertions)]
            layout_diagnostic_pending: Cell::new(
                std::env::var_os("SHRIMPLY_INSPECTOR_LAYOUT_DEBUG").is_some(),
            ),
            server_url: Rc::new(RefCell::new(snapshot.compute_server_url)),
            preferences: preferences.clone(),
            controller: controller.clone(),
            player,
            focus: focus::FocusMap::new(controller, preview_focus),
            host: ViewHost::new(mtm),
            dirty,
            force_rebuild: Rc::new(Cell::new(false)),
            polls: Rc::new(RefCell::new(Vec::new())),
            cards: RefCell::new(Vec::new()),
            list: Rc::new(RefCell::new(Default::default())),
            visible_document: RefCell::new(None),
            visible_scroll: Rc::new(RefCell::new(None)),
            media_drop: RefCell::new(Weak::default()),
            media_selection: Default::default(),
            font_activation: RefCell::new(font_activation),
        });
        shrimply_editor_state::preferences::connect(&preferences, {
            let state = Rc::downgrade(&state);
            move |preferences| {
                let Some(state) = state.upgrade() else {
                    return;
                };
                if *state.server_url.borrow() != preferences.compute_server_url {
                    state.server_url.replace(preferences.compute_server_url);
                }
                state
                    .controller
                    .set_default_text_font(preferences.default_text_font_family);
                state.dirty.set(true);
            }
        });
        state.dirty.set(false);
        state.rebuild(mtm);
        let monitor = focus::FocusMonitor::new(state.host.view(), &state.focus, mtm);
        Self {
            _focus_monitor: monitor,
            state,
        }
    }

    pub fn view(&self) -> &NSView {
        self.state.host.view()
    }

    pub fn poll_bin_import(&self) -> Option<String> {
        self.state
            .controller
            .poll_bin_import()
            .and_then(Result::err)
    }

    pub fn poll(&self, mtm: MainThreadMarker) -> Vec<String> {
        if self
            .state
            .font_activation
            .borrow()
            .as_ref()
            .is_some_and(|fonts| fonts.finished())
        {
            self.state.font_activation.take();
            self.state.controller.refresh_video();
        }
        if shrimply_inspector_ffi::poll(&self.state.controller) {
            self.state.dirty.set(true);
        }
        let errors = shrimply_inspector_core::manim_parameters::take_scene_errors();
        if self.view().window().is_none() || self.view().isHiddenOrHasHiddenAncestor() {
            editing::finish(self.view());
            return errors;
        }
        #[cfg(debug_assertions)]
        if self.state.layout_diagnostic_pending.get()
            && self.view().frame().size.width > 0.0
            && self.view().frame().size.height > 0.0
        {
            self.state.layout_diagnostic_pending.set(false);
            self.view().layoutSubtreeIfNeeded();
            layout_debug::dump(self.view(), 0);
            layout_debug::expanded_cards(mtm);
        }
        // Keep the inspector tree stable throughout a scrub or native tracking
        // loop. Seeks update graph playheads in the document, which otherwise
        // rebuilds every control/graph on each pointer move. Retain dirty so the
        // final position is applied on the first poll after release.
        if self.state.dirty.get()
            && (player_state::snapshot(&self.state.player).scrubbing
                || unsafe {
                    objc2_foundation::NSRunLoop::currentRunLoop()
                        .currentMode()
                        .as_deref()
                        == Some(objc2_app_kit::NSEventTrackingRunLoopMode)
                })
        {
            return errors;
        }
        if self.state.dirty.replace(false) {
            self.state.rebuild(mtm);
        }
        for poll in self.state.polls.borrow().iter() {
            poll();
        }
        errors
    }
}

impl Drop for Inspector {
    fn drop(&mut self) {
        editing::deactivate_color_wells(self.view());
    }
}

impl State {
    fn rebuild(self: &Rc<Self>, mtm: MainThreadMarker) {
        // Live edits can change values, titles, and even reflected controls.
        // Preserve the native editor (including marked text and the shared color
        // panel connection) until it finishes. A new selection still replaces it.
        if !self.force_rebuild.get()
            && self
                .visible_document
                .borrow()
                .as_ref()
                .is_some_and(|previous| previous.target == self.controller.target())
            && (editing::active(self.host.view())
                || self
                    .media_drop
                    .borrow()
                    .load()
                    .is_some_and(|drop| drop.properties_open()))
        {
            self.dirty.set(true);
            return;
        }
        let document = shrimply_inspector_ffi::document(
            &self.controller,
            info::format_date,
            &self.server_url.borrow(),
            &shrimply_editor_state::preferences::snapshot(&self.preferences).last_tts_model,
        );
        if !self.force_rebuild.replace(false) {
            if self.visible_document.borrow().as_ref() == Some(&document) {
                return;
            }
            if self
                .visible_document
                .borrow()
                .as_ref()
                .is_some_and(|previous| same_card_structure(previous, &document))
            {
                let sections = document.categories.iter().flat_map(|category| {
                    category.items.iter().filter_map(|item| match item {
                        InspectorListItem::Item(item) => Some(&item.section),
                        InspectorListItem::Flat(_) => None,
                    })
                });
                for (card, section) in self.cards.borrow().iter().zip(sections) {
                    if *card.section.borrow() != *section {
                        card.section.replace(section.clone());
                        card.dirty.set(true);
                    }
                }
                self.visible_document.replace(Some(document));
                return;
            }
        }
        if let (Some(previous), Some(scroll)) = (
            self.visible_document.borrow().as_ref(),
            self.visible_scroll.borrow().as_ref(),
        ) {
            self.list
                .borrow_mut()
                .set_scroll_position(&previous.target, scroll.position());
        }
        editing::finish(self.host.view());
        self.polls.borrow_mut().clear();
        self.cards.borrow_mut().clear();
        self.focus.clear(&document.target);
        let scroll_position = self.list.borrow().scroll_position(&document.target);
        let view = self.document_view(&document, mtm);
        self.visible_document.replace(Some(document));
        self.host.set_content(view);
        self.host.view().layoutSubtreeIfNeeded();
        if let Some(scroll) = self.visible_scroll.borrow().as_ref() {
            scroll.set_position(scroll_position);
        }
    }

    fn media_bin(
        &self,
        actions: &[shrimply_inspector_core::InspectorControl],
        files: &[shrimply_inspector_core::InspectorControl],
        context: &control::Context,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        use objc2::MainThreadOnly;
        use objc2_app_kit::{
            NSCellImagePosition, NSColor, NSImageView, NSLayoutConstraintOrientation,
            NSLayoutPriorityDefaultLow, NSLayoutPriorityRequired, NSLineBreakMode, NSMenu,
            NSTextAlignment, NSTextField,
        };
        use objc2_foundation::{NSPoint, NSString, ns_string};
        use shrimply_components_appkit::{
            ActionButton, SingleLineTextInput, attach_menu, column_append, row_stack,
        };
        use shrimply_i18n::text;

        let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), ns_string!(""));
        menu.setAutoenablesItems(false);
        for action in actions {
            let model = shrimply_inspector_ffi::control::action(action);
            let label = NSString::from_str(&text(model.label));
            let item =
                unsafe { menu.addItemWithTitle_action_keyEquivalent(&label, None, ns_string!("")) };
            item.setEnabled(model.enabled);
            let context = context.clone();
            let action = action.clone();
            attach_menu(&item, move || context.activate(&action, mtm), mtm);
        }

        self.media_selection
            .borrow_mut()
            .retain(files.iter().map(|file| file.path.as_str()));
        let drop = media_drop::MediaDrop::new(context.clone(), self.media_selection.clone(), mtm);
        self.media_drop.replace(Weak::new(&*drop));
        let toolbar = row_stack(6.0, mtm);
        let column = column_stack(4.0, mtm);
        column.setDetachesHiddenViews(true);
        let rows: Vec<_> = files
            .iter()
            .map(|file| {
                let row = row_stack(6.0, mtm);
                row.setEdgeInsets(NSEdgeInsets {
                    top: 4.0,
                    left: 6.0,
                    bottom: 4.0,
                    right: 6.0,
                });
                if file.path.is_empty() {
                    row.addArrangedSubview(&NSTextField::labelWithString(
                        &NSString::from_str(&text(&file.label)),
                        mtm,
                    ));
                    column_append_intrinsic(&column, &row);
                    return (file.path.clone(), row);
                }
                let button = ActionButton::new(
                    &file.label,
                    {
                        let row = Weak::new(&*row);
                        let drop = Weak::new(&*drop);
                        move || {
                            if let (Some(row), Some(drop)) = (row.load(), drop.load()) {
                                drop.select_row(&row);
                            }
                        }
                    },
                    mtm,
                );
                let button = button.view();
                button.setBordered(false);
                button.setAlignment(NSTextAlignment::Natural);
                if !file.prefix_icon.is_empty() {
                    button.setImage(Some(&shrimply_components_appkit::symbol(
                        &file.prefix_icon,
                        "",
                    )));
                    button.setImagePosition(NSCellImagePosition::ImageLeading);
                }
                button.setUsesSingleLineMode(true);
                button.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
                button.setContentHuggingPriority_forOrientation(
                    NSLayoutPriorityDefaultLow,
                    NSLayoutConstraintOrientation::Horizontal,
                );
                button.setContentCompressionResistancePriority_forOrientation(
                    NSLayoutPriorityDefaultLow,
                    NSLayoutConstraintOrientation::Horizontal,
                );
                row.addArrangedSubview(button);
                if !file.value.is_empty() {
                    let value =
                        NSTextField::labelWithString(&NSString::from_str(&text(&file.value)), mtm);
                    value.setTextColor(Some(&NSColor::secondaryLabelColor()));
                    row.addArrangedSubview(&value);
                }
                if !file.tooltip.is_empty() {
                    row.setToolTip(Some(&NSString::from_str(&file.tooltip)));
                }
                if let Some((icon, label)) = file.media_access {
                    let label = text(label);
                    let status = NSImageView::imageViewWithImage(
                        &shrimply_components_appkit::symbol(icon, &label),
                        mtm,
                    );
                    status.setToolTip(Some(&NSString::from_str(&label)));
                    status.setContentHuggingPriority_forOrientation(
                        NSLayoutPriorityRequired,
                        NSLayoutConstraintOrientation::Horizontal,
                    );
                    row.addArrangedSubview(&status);
                }
                drop.attach_row(
                    &row,
                    button,
                    file.path.clone(),
                    file.drag_payload.clone(),
                    mtm,
                );
                column_append_intrinsic(&column, &row);
                (file.path.clone(), row)
            })
            .collect();
        let list = self.list.clone();
        let query = list.borrow().media_query.clone();
        let filter = move |query: String| {
            for (path, row) in &rows {
                row.setHidden(!shrimply_inspector_ffi::media_bin_matches(path, &query));
            }
            list.borrow_mut().media_query = query;
        };
        filter(query.clone());
        let search = SingleLineTextInput::new(
            &query,
            Some(&text("Search files")),
            None,
            filter,
            |_| {},
            mtm,
        );
        toolbar.addArrangedSubview(search.view());
        let add = ActionButton::symbol(
            "plus-symbolic",
            &text("Add to Media Bin"),
            {
                let menu = menu.clone();
                let toolbar = Weak::new(&*toolbar);
                move || {
                    if let Some(toolbar) = toolbar.load() {
                        menu.popUpMenuPositioningItem_atLocation_inView(
                            None,
                            NSPoint::new(toolbar.bounds().size.width, 0.0),
                            Some(&toolbar),
                        );
                    }
                }
            },
            mtm,
        );
        toolbar.addArrangedSubview(add.view());
        let horizontal_inset = NSEdgeInsets {
            top: 0.0,
            left: CONTENT_INSET,
            bottom: 0.0,
            right: CONTENT_INSET,
        };
        let files = inset(
            &column,
            NSEdgeInsets {
                bottom: CONTENT_INSET,
                ..horizontal_inset
            },
            mtm,
        );
        let scroll = ScrollingColumn::new(&files, mtm);
        unsafe {
            column.setMenu(Some(&menu));
            scroll.view().setMenu(Some(&menu));
            drop.setMenu(Some(&menu));
        }
        self.visible_scroll.replace(Some(scroll.clone()));
        let toolbar = inset(
            &toolbar,
            NSEdgeInsets {
                top: CONTENT_INSET,
                ..horizontal_inset
            },
            mtm,
        );
        drop.setSpacing(8.0);
        column_append_intrinsic(&drop, &toolbar);
        column_append(&drop, scroll.view());
        drop.into_super().into_super()
    }

    fn document_view(
        self: &Rc<Self>,
        document: &InspectorDocument,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let selected = self
            .list
            .borrow()
            .active_category(&document.target)
            .and_then(|key| {
                document
                    .categories
                    .iter()
                    .position(|category| category.key == key)
            })
            .unwrap_or_default();
        let context = control::Context {
            root: Weak::new(self.host.view()),
            focus: self.focus.clone(),
            preferences: self.preferences.clone(),
            server_url: self.server_url.clone(),
            controller: self.controller.clone(),
            target: document.target.clone(),
            dirty: self.dirty.clone(),
            force_rebuild: self.force_rebuild.clone(),
            polls: self.polls.clone(),
        };
        if let Some((actions, files)) = document.media_bin() {
            return self.media_bin(actions, files, &context, mtm);
        }
        let mut tabs = Vec::with_capacity(document.categories.len());
        let mut scrolls = Vec::with_capacity(document.categories.len());
        for category in &document.categories {
            let column = column_stack(CONTENT_SPACING, mtm);
            column.setHuggingPriority_forOrientation(
                objc2_app_kit::NSLayoutPriorityRequired,
                objc2_app_kit::NSLayoutConstraintOrientation::Vertical,
            );
            column.setClippingResistancePriority_forOrientation(
                objc2_app_kit::NSLayoutPriorityRequired,
                objc2_app_kit::NSLayoutConstraintOrientation::Vertical,
            );
            let info_label_width =
                (category.key == "info").then(|| info::label_width(category, mtm));
            for item in &category.items {
                match item {
                    InspectorListItem::Item(item) => column_append_intrinsic(
                        &column,
                        &self.card(&document.target, item, &context, mtm),
                    ),
                    InspectorListItem::Flat(section) => {
                        control::append_section(&column, section, &context, info_label_width, mtm);
                    }
                }
            }
            let padded = inset(
                &column,
                NSEdgeInsets {
                    top: CONTENT_INSET,
                    left: CONTENT_INSET,
                    bottom: CONTENT_INSET,
                    right: CONTENT_INSET,
                },
                mtm,
            );
            let scroll = ScrollingColumn::new(&padded, mtm);
            tabs.push(
                Tab::new(category.label, scroll.view().as_super().into())
                    .symbol(category.icon.symbolic_name()),
            );
            scrolls.push(scroll);
        }
        self.visible_scroll.replace(Some(scrolls[selected].clone()));
        let target = document.target.clone();
        let list = self.list.clone();
        let visible_scroll = self.visible_scroll.clone();
        let category_keys = document
            .categories
            .iter()
            .map(|category| category.key)
            .collect::<Vec<_>>();
        let tabs = Tabs::with_selection(
            tabs,
            selected,
            move |index| {
                let previous = visible_scroll.borrow().clone();
                if let Some(previous) = previous {
                    editing::finish(previous.view());
                }
                list.borrow_mut()
                    .set_active_category(&target, category_keys[index]);
                visible_scroll.replace(Some(scrolls[index].clone()));
            },
            mtm,
        );
        tabs.view().into()
    }

    fn card(
        &self,
        target: &InspectorTarget,
        item: &InspectorItem,
        context: &control::Context,
        mtm: MainThreadMarker,
    ) -> Retained<NSView> {
        let expanded = self.list.borrow().expanded(target, &item.presentation.key);
        let card = if let Some(action) = item.reset.clone() {
            let context = context.clone();
            InspectorCard::new(
                &item.presentation.title,
                expanded,
                move || context.apply(&action),
                mtm,
            )
        } else {
            InspectorCard::without_reset(&item.presentation.title, expanded, mtm)
        };
        self.focus.register(
            card.view(),
            target,
            shrimply_inspector_core::item::ControlPreviewFocus::new(
                &item.presentation.key,
                item.presentation.preview_target,
            ),
        );
        if let Some(toggle) = &item.toggle {
            let context = context.clone();
            let action = toggle.activate.clone();
            let toggle = Switch::new(
                toggle.active,
                Some(toggle.tooltip),
                move |_| context.apply(&action),
                mtm,
            );
            card.append_before_reset(toggle.view().as_super().as_super());
        }
        if let Some(toggle) = &item.button_toggle {
            let context = context.clone();
            let action = toggle.activate.clone();
            let button = shrimply_components_appkit::ActionButton::symbol_toggle(
                toggle.icon,
                toggle.tooltip,
                toggle.active,
                move |requested| {
                    context.end_editing();
                    let result = context
                        .controller
                        .apply_basic_action(&context.target, &action.action(requested));
                    let accepted = if result.is_ok() {
                        requested
                    } else {
                        !requested
                    };
                    if result.is_ok() {
                        context.focus.toggle(&context.target, &action, requested);
                    }
                    context.refresh(result.map(|_| ()));
                    accepted
                },
                mtm,
            );
            card.append_before_reset(button.view());
        }
        for action in &item.actions {
            let context = context.clone();
            let activate = action.activate.clone();
            let button = shrimply_components_appkit::ActionButton::symbol(
                action.icon,
                action.tooltip,
                move || context.apply(&activate),
                mtm,
            );
            button.view().setEnabled(action.sensitive);
            card.append_after_reset(button.view());
        }
        let controls = column_stack(CONTROL_SPACING, mtm);
        card.append(&controls);
        let body = Rc::new(CardBody {
            controls: Weak::new(&*controls),
            section: RefCell::new(item.section.clone()),
            dirty: Cell::new(true),
            expanded: Cell::new(expanded),
            context: control::Context {
                polls: Rc::new(RefCell::new(Vec::new())),
                ..context.clone()
            },
        });
        if expanded {
            body.populate(mtm);
        }
        self.cards.borrow_mut().push(body.clone());
        context.polls.borrow_mut().push(Box::new({
            let body = Rc::downgrade(&body);
            move || {
                if let Some(body) = body.upgrade() {
                    body.poll(mtm);
                }
            }
        }));
        let target = target.clone();
        let key = item.presentation.key.clone();
        let list = self.list.clone();
        card.connect_expansion(move |expanded, completed| {
            list.borrow_mut().set_expanded(&target, &key, expanded);
            body.expanded.set(expanded);
            if expanded && !completed {
                body.populate(mtm);
            } else if !expanded
                && !completed
                && let Some(controls) = body.controls.load()
            {
                editing::finish(&controls);
            }
        });
        card.view().into()
    }
}

fn same_card_structure(previous: &InspectorDocument, current: &InspectorDocument) -> bool {
    previous.target == current.target
        && previous.title == current.title
        && previous.categories.len() == current.categories.len()
        && previous
            .categories
            .iter()
            .zip(&current.categories)
            .all(|(previous, current)| {
                previous.key == current.key
                    && previous.label == current.label
                    && previous.icon == current.icon
                    && previous.items.len() == current.items.len()
                    && previous
                        .items
                        .iter()
                        .zip(&current.items)
                        .all(|(previous, current)| match (previous, current) {
                            (
                                InspectorListItem::Item(previous),
                                InspectorListItem::Item(current),
                            ) => {
                                previous.presentation == current.presentation
                                    && previous.reset == current.reset
                                    && previous.actions == current.actions
                                    && previous.toggle == current.toggle
                                    && previous.button_toggle == current.button_toggle
                            }
                            (
                                InspectorListItem::Flat(previous),
                                InspectorListItem::Flat(current),
                            ) => previous == current,
                            _ => false,
                        })
            })
}
