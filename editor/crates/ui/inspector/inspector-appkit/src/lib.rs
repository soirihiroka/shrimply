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
mod preview;
mod properties;
pub use properties::{PresentProperties, Properties};
pub use shrimply_inspector_core::InspectorTarget;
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
use shrimply_inspector_core::{InspectorController, InspectorSection, preview::Preview};
use shrimply_inspector_ffi::{
    InspectorDocument, InspectorHost, InspectorItem, InspectorListItem, MediaBinSelection,
};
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

pub enum InspectorScope {
    Editor {
        preview_focus: shrimply_editor_state::preview_focus::SharedPreviewFocus,
        present_properties: PresentProperties,
    },
    Project,
}

struct State {
    #[cfg(debug_assertions)]
    layout_diagnostic_pending: Cell<bool>,
    server_url: Rc<RefCell<String>>,
    preferences: shrimply_editor_state::preferences::SharedPreferences,
    controller: InspectorController,
    player: player_state::SharedPlayerState,
    host: ViewHost,
    project_dialog: bool,
    present_properties: Option<PresentProperties>,
    preview: RefCell<Option<preview::Playback>>,
    project: Rc<RefCell<Project>>,
    dirty: Rc<Cell<bool>>,
    force_rebuild: Rc<Cell<bool>>,
    polls: control::Polls,
    cards: RefCell<Vec<Rc<CardBody>>>,
    list: Rc<RefCell<shrimply_inspector_core::list::InspectorListState>>,
    focus: Rc<focus::FocusMap>,
    visible_document: RefCell<Option<InspectorDocument>>,
    visible_scroll: Rc<RefCell<Option<ScrollingColumn>>>,
    media_drop: RefCell<Weak<media_drop::MediaDrop>>,
    media_selection: Rc<RefCell<MediaBinSelection>>,
}

impl InspectorHost for State {
    const INLINE_PROPERTIES: bool = false;

    fn format_date(seconds: i64) -> Option<String> {
        info::format_date(seconds)
    }

    fn analysis_backend() -> shrimply_inspector_core::InspectorAnalysisBackend {
        shrimply_inspector_core::InspectorAnalysisBackend::default()
            .camera(shrimply_preview_render_metal::camera_reconstruction::analyze)
            .transparent_fill(shrimply_preview_render_metal::transparent_fill_analysis::analyze)
            .visual_cache(shrimply_preview_render_metal::modifier_cache::bake)
    }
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
        scope: InspectorScope,
        preferences: shrimply_editor_state::preferences::SharedPreferences,
        mtm: MainThreadMarker,
    ) -> Self {
        let dirty = Rc::new(Cell::new(true));
        let snapshot = shrimply_editor_state::preferences::snapshot(&preferences);
        let controller = State::configure_inspector(
            InspectorController::new(project.clone(), player.clone(), selection)
                .with_property_clipboard(clipboard),
            preferences.clone(),
        );
        let (controller, preview_focus, present_properties) = match scope {
            InspectorScope::Editor {
                preview_focus,
                present_properties,
            } => (
                controller.with_project_fonts(),
                preview_focus,
                Some(present_properties),
            ),
            InspectorScope::Project => (
                controller.for_project_dialog(),
                shrimply_editor_state::preview_focus::new(),
                None,
            ),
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
            project_dialog: present_properties.is_none(),
            present_properties,
            preview: Default::default(),
            project,
            dirty,
            force_rebuild: Rc::new(Cell::new(false)),
            polls: Rc::new(RefCell::new(Vec::new())),
            cards: RefCell::new(Vec::new()),
            list: Rc::new(RefCell::new(Default::default())),
            visible_document: RefCell::new(None),
            visible_scroll: Rc::new(RefCell::new(None)),
            media_drop: RefCell::new(Weak::default()),
            media_selection: Default::default(),
        });
        {
            let scope = Rc::downgrade(&state);
            let view = scope.clone();
            state.controller.connect_document_refresh(
                "AppKit inspector",
                !state.project_dialog,
                move || scope.strong_count() != 0,
                move || {
                    if let Some(view) = view.upgrade() {
                        view.dirty.set(true);
                    }
                },
            );
        }
        shrimply_editor_state::preferences::connect(&preferences, {
            let state = Rc::downgrade(&state);
            move |preferences| {
                let Some(state) = state.upgrade() else {
                    return;
                };
                if *state.server_url.borrow() != preferences.compute_server_url {
                    state.server_url.replace(preferences.compute_server_url);
                }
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

    pub fn select_project_category(&self, category: &str, mtm: MainThreadMarker) {
        let target = InspectorTarget::Project;
        let mut list = self.state.list.borrow_mut();
        if list.active_category(&target) != Some(category) {
            list.set_active_category(&target, category);
            drop(list);
            self.state.force_rebuild.set(true);
            self.state.rebuild(mtm);
        }
    }

    pub fn poll_bin_import(&self) -> Option<String> {
        self.state
            .controller
            .poll_bin_import()
            .and_then(Result::err)
    }

    pub fn poll(&self, mtm: MainThreadMarker) -> Vec<String> {
        if self.state.controller.poll_document_dependencies() {
            self.state.dirty.set(true);
        }
        let errors = shrimply_inspector_core::manim_parameters::take_scene_errors();
        if self.view().window().is_none() || self.view().isHiddenOrHasHiddenAncestor() {
            editing::finish(self.view());
            if let Some(preview) = self.state.preview.borrow().as_ref() {
                preview.hide();
            }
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
        if let Some(preview) = self.state.preview.borrow_mut().as_mut()
            && let Some(document) = self.state.visible_document.borrow().as_ref()
        {
            preview.poll(
                &self.state.project,
                &self.state.player,
                &self.state.preferences,
                document.preview.as_ref().unwrap_or(&Preview::Loading),
            );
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
        editing::cancel_color_pickers(self.view());
    }
}

impl State {
    fn rebuild(self: &Rc<Self>, mtm: MainThreadMarker) {
        let target = self.controller.target();
        if self
            .preview
            .borrow()
            .as_ref()
            .is_some_and(|view| view.target != target)
        {
            self.preview.take();
        }
        // Live edits can change values, titles, and even reflected controls.
        // Preserve marked text and the color draft until editing finishes.
        // A new inspector selection still replaces the editor.
        if !self.force_rebuild.get()
            && self
                .visible_document
                .borrow()
                .as_ref()
                .is_some_and(|previous| previous.target == target)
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
        if !self.project_dialog {
            let selected = self.list.borrow().active_category(&target)
                == Some(shrimply_inspector_core::preview::CATEGORY);
            self.controller.set_preview_visible(
                &target,
                selected && shrimply_inspector_core::preview::capture_target(&target).is_none(),
            );
        }
        let document = Self::inspector_document(&self.controller);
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
        use block2::RcBlock;
        use objc2::MainThreadOnly;
        use objc2::runtime::{AnyClass, Bool};
        use objc2_app_kit::{
            NSBezelStyle, NSCellImagePosition, NSColor, NSImage, NSImageView,
            NSLayoutConstraintOrientation, NSLayoutPriorityDefaultLow, NSLayoutPriorityRequired,
            NSLineBreakMode, NSMenu, NSTextAlignment, NSTextField,
        };
        use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, ns_string};
        use shrimply_components_appkit::{
            ActionButton, EffectRole, EffectView, attach_menu, column_append, row_stack,
            scroll_edge_fade, search_field, sized_symbol,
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
        let toolbar = row_stack(8.0, mtm);
        let column = column_stack(2.0, mtm);
        let top_space = NSView::new(mtm);
        column_append_intrinsic(&column, &top_space);
        column.setDetachesHiddenViews(true);
        for file in files {
            let row = row_stack(8.0, mtm);
            row.setEdgeInsets(NSEdgeInsets {
                top: 2.0,
                left: 6.0,
                bottom: 2.0,
                right: 6.0,
            });
            row.heightAnchor()
                .constraintGreaterThanOrEqualToConstant(28.0)
                .setActive(true);
            if file.path.is_empty() {
                row.addArrangedSubview(&NSTextField::labelWithString(
                    &NSString::from_str(&text(&file.label)),
                    mtm,
                ));
                column_append_intrinsic(&column, &row);
                continue;
            }
            let button = drop.file_button(&file.label);
            button.setAlignment(NSTextAlignment::Natural);
            if !file.prefix_icon.is_empty() {
                let icon = sized_symbol(&file.prefix_icon, "", 16.0);
                let size = NSSize::new(16.0, 16.0);
                // Include the spacing in the image so the icon remains part of the
                // native selection, keyboard and drag target.
                let draw = RcBlock::new(move |bounds: NSRect| {
                    icon.drawInRect(NSRect::new(
                        NSPoint::new(bounds.origin.x, bounds.mid().y - size.height / 2.0),
                        size,
                    ));
                    Bool::YES
                });
                let padded = NSImage::imageWithSize_flipped_drawingHandler(
                    NSSize::new(size.width + 8.0, size.height),
                    false,
                    &draw,
                );
                padded.setTemplate(true);
                button.setImage(Some(&padded));
                button.setImagePosition(NSCellImagePosition::ImageLeading);
                button.setImageHugsTitle(true);
            }
            button.setUsesSingleLineMode(true);
            button.setContentHuggingPriority_forOrientation(
                NSLayoutPriorityRequired,
                NSLayoutConstraintOrientation::Vertical,
            );
            button.setLineBreakMode(NSLineBreakMode::ByTruncatingMiddle);
            button.setContentHuggingPriority_forOrientation(
                NSLayoutPriorityDefaultLow,
                NSLayoutConstraintOrientation::Horizontal,
            );
            button.setContentCompressionResistancePriority_forOrientation(
                NSLayoutPriorityDefaultLow,
                NSLayoutConstraintOrientation::Horizontal,
            );
            row.addArrangedSubview(&button);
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
                let status =
                    NSImageView::imageViewWithImage(&sized_symbol(icon, &label, 16.0), mtm);
                status.setToolTip(Some(&NSString::from_str(&label)));
                status.setContentHuggingPriority_forOrientation(
                    NSLayoutPriorityRequired,
                    NSLayoutConstraintOrientation::Horizontal,
                );
                status
                    .widthAnchor()
                    .constraintEqualToConstant(16.0)
                    .setActive(true);
                status
                    .heightAnchor()
                    .constraintEqualToConstant(16.0)
                    .setActive(true);
                row.addArrangedSubview(&status);
            }
            drop.attach_row(
                &row,
                &button,
                file.path.clone(),
                file.drag_payload.clone(),
                mtm,
            );
            column_append_intrinsic(&column, &row);
        }
        let list = self.list.clone();
        let query = list.borrow().media_query.clone();
        let media_drop = Weak::new(&*drop);
        let filter = move |query: String| {
            if let Some(drop) = media_drop.load() {
                drop.filter(&query);
            }
            list.borrow_mut().media_query = query;
        };
        filter(query.clone());
        let search = search_field(&query, &text("Search files"), filter, mtm);
        search.setDrawsBackground(false);
        let search = inset(
            &search,
            NSEdgeInsets {
                top: 0.0,
                left: 6.0,
                bottom: 0.0,
                right: 6.0,
            },
            mtm,
        );
        let glass = EffectView::new(NSRect::ZERO, EffectRole::Toolbar, mtm);
        glass.set_corner_radius(14.0);
        glass.set_content_view(Some(&search));
        let glass = glass.view();
        glass.setContentHuggingPriority_forOrientation(
            NSLayoutPriorityDefaultLow,
            NSLayoutConstraintOrientation::Horizontal,
        );
        toolbar.addArrangedSubview(glass);
        let add = ActionButton::symbol_with_action(
            "plus-symbolic",
            &text("Add to Media Bin"),
            {
                let menu = menu.clone();
                move |button| {
                    let bounds = button.bounds();
                    let bottom = if button.isFlipped() {
                        bounds.max().y
                    } else {
                        bounds.min().y
                    };
                    menu.popUpMenuPositioningItem_atLocation_inView(
                        None,
                        NSPoint::new(bounds.min().x, bottom),
                        Some(button),
                    );
                }
            },
            mtm,
        );
        add.view().setBordered(true);
        add.view()
            .setBezelStyle(if AnyClass::get(c"NSGlassEffectView").is_some() {
                NSBezelStyle::Glass
            } else {
                NSBezelStyle::Push
            });
        toolbar.addArrangedSubview(add.view());
        glass
            .heightAnchor()
            .constraintEqualToAnchor(&add.view().heightAnchor())
            .setActive(true);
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
        scroll.view().setDrawsBackground(false);
        unsafe {
            column.setMenu(Some(&menu));
            scroll.view().setMenu(Some(&menu));
            drop.setMenu(Some(&menu));
        }
        self.visible_scroll.replace(Some(scroll.clone()));
        let pane = inset(
            scroll.view(),
            NSEdgeInsets {
                top: 0.0,
                left: 0.0,
                bottom: 0.0,
                right: 0.0,
            },
            mtm,
        );
        let fade = scroll_edge_fade(mtm);
        for overlay in [&*fade, &toolbar] {
            overlay.setTranslatesAutoresizingMaskIntoConstraints(false);
            pane.addSubview(overlay);
        }
        for constraint in [
            fade.leadingAnchor()
                .constraintEqualToAnchor(&pane.leadingAnchor()),
            fade.trailingAnchor()
                .constraintEqualToAnchor(&pane.trailingAnchor()),
            fade.topAnchor().constraintEqualToAnchor(&pane.topAnchor()),
            fade.bottomAnchor()
                .constraintEqualToAnchor_constant(&toolbar.bottomAnchor(), 10.0),
            toolbar
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&pane.leadingAnchor(), 8.0),
            pane.trailingAnchor()
                .constraintEqualToAnchor_constant(&toolbar.trailingAnchor(), 8.0),
            toolbar
                .topAnchor()
                .constraintEqualToAnchor_constant(&pane.topAnchor(), 6.0),
            top_space
                .heightAnchor()
                .constraintEqualToAnchor_constant(&toolbar.heightAnchor(), 12.0),
        ] {
            constraint.setActive(true);
        }
        column_append(&drop, &pane);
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
        for (index, category) in document.categories.iter().enumerate() {
            if self.project_dialog && index != selected {
                continue;
            }
            let scroll = if category.key == shrimply_inspector_core::preview::CATEGORY {
                let mut mounted = self.preview.borrow_mut();
                let playback = mounted.get_or_insert_with(|| {
                    let state = Rc::downgrade(self);
                    let target = document.target.clone();
                    preview::Playback::new(
                        target.clone(),
                        &self.player,
                        move || {
                            if let Some(state) = state.upgrade()
                                && let Some(parent) = state.host.view().window()
                                && parent.attachedSheet().is_none()
                                && let Some(properties) = Properties::new(
                                    state.project.clone(),
                                    state.player.clone(),
                                    state.preferences.clone(),
                                    target.clone(),
                                    mtm,
                                )
                            {
                                let present = state
                                    .present_properties
                                    .expect("editor properties presenter");
                                present(&parent, properties, state.preferences.clone(), mtm);
                            }
                        },
                        mtm,
                    )
                });
                playback.root.removeFromSuperview();
                ScrollingColumn::new(&playback.root, mtm)
            } else {
                let column = column_stack(CONTENT_SPACING, mtm);
                column.setHuggingPriority_forOrientation(
                    objc2_app_kit::NSLayoutPriorityRequired,
                    objc2_app_kit::NSLayoutConstraintOrientation::Vertical,
                );
                column.setClippingResistancePriority_forOrientation(
                    objc2_app_kit::NSLayoutPriorityRequired,
                    objc2_app_kit::NSLayoutConstraintOrientation::Vertical,
                );
                let label_width =
                    (category.key == "info").then(|| info::label_width(category, mtm));
                for item in &category.items {
                    match item {
                        InspectorListItem::Item(item) => column_append_intrinsic(
                            &column,
                            &self.card(&document.target, item, &context, mtm),
                        ),
                        InspectorListItem::Flat(section) => {
                            control::append_section(&column, section, &context, label_width, mtm);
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
                ScrollingColumn::new(&padded, mtm)
            };
            scroll.view().setDrawsBackground(false);
            if self.project_dialog || document.target == InspectorTarget::Performance {
                let view = scroll.view().as_super().into();
                self.visible_scroll.replace(Some(scroll));
                return view;
            }
            tabs.push(
                Tab::new(
                    shrimply_i18n::text(category.label).into_owned(),
                    scroll.view().as_super().into(),
                )
                .symbol(category.icon.symbolic_name()),
            );
            scrolls.push(scroll);
        }
        self.visible_scroll.replace(Some(scrolls[selected].clone()));
        let target = document.target.clone();
        let list = self.list.clone();
        let visible_scroll = self.visible_scroll.clone();
        let dirty = self.dirty.clone();
        let category_keys = document
            .categories
            .iter()
            .map(|category| category.key)
            .collect::<Vec<_>>();
        let tabs = Tabs::with_selection(
            tabs,
            selected,
            None,
            move |index| {
                let previous = visible_scroll.borrow().clone();
                if let Some(previous) = previous {
                    editing::finish(previous.view());
                }
                list.borrow_mut()
                    .set_active_category(&target, category_keys[index]);
                visible_scroll.replace(Some(scrolls[index].clone()));
                dirty.set(true);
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
