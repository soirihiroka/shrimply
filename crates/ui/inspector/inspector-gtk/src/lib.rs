mod audio;
mod control;
mod ebi;
pub use ebi::EBI_SOURCE_SAVE_ACTION;
pub use project::project_info;
pub(crate) use shrimply_inspector_core::font_cache;
pub(crate) mod font_selector;
mod info;
pub use info::format_date;
mod item;
mod keyframe_graph;
pub(crate) use shrimply_inspector_core::keyframe_model;
mod list;
mod progress;
mod project;
mod section;

pub use shrimply_inspector_core::INSPECTOR_MIN_WIDTH;

pub fn font_family_selector(
    selected: &shrimply_project_document::project::FontFamily,
    on_change: impl Fn(shrimply_project_document::project::FontFamily) + 'static,
) -> gtk::Widget {
    font_selector::project_font_selector(selected, on_change)
}

use std::cell::{Cell, RefCell};

pub use panko::Color;
pub use shrimply_components_gtk::{desktop_open, ui};
pub use shrimply_editor_state::player_state;
pub use shrimply_editor_state::preview_focus;
pub use shrimply_project_document::time_format;
pub use shrimply_project_evaluation as transform_eval;
pub use shrimply_render_core::math;
pub use shrimply_timeline_edit::selection_state;

pub mod timeline {
    pub use shrimply_components_gtk::{canvas as renderer, cursor};
}

use hashbrown::HashMap;
use std::rc::Rc;

use crate::player_state::SharedPlayerState;
use crate::preview_focus::SharedPreviewFocus;
use crate::selection_state::SharedSelectionState;
use gtk::glib;
use gtk::prelude::*;
use shrimply_editor_state::preferences::SharedPreferences;
use shrimply_inspector_core::InspectorTarget;
use shrimply_project_document::project::{ItemAddress, Project};

type KeyframeGraphViewStates =
    Rc<RefCell<HashMap<String, shrimply_components_gtk::ui::SharedFrameGraphState>>>;
pub(crate) type InspectedItem = ItemAddress;

#[derive(Clone)]
struct InspectorState {
    core: shrimply_inspector_core::InspectorController,
    project_settings_only: bool,
    listener_scope: Rc<RefCell<Rc<()>>>,
    keyframe_graph_views: KeyframeGraphViewStates,
    fallback_focus: gtk::Widget,
    rebuild_pending: Rc<Cell<bool>>,
    list_state: Rc<RefCell<shrimply_inspector_core::list::InspectorListState>>,
    preferences: SharedPreferences,
    preview_focus: SharedPreviewFocus,
    active_inspector: Rc<RefCell<Option<InspectorTarget>>>,
    media_properties: Rc<glib::WeakRef<gtk::Popover>>,
    ebi_drafts: ebi::Drafts,
}

#[derive(Clone)]
pub(crate) struct InspectorContext {
    pub(crate) inspector_core: shrimply_inspector_core::InspectorController,
    pub(crate) project: Rc<RefCell<Project>>,
    pub(crate) player_state: SharedPlayerState,
    pub(crate) selected_item: Option<InspectedItem>,
    pub(crate) preferences: SharedPreferences,
    pub(crate) preview_focus: SharedPreviewFocus,
    pub(crate) preview_item: Option<ItemAddress>,
    keyframe_graph_views: KeyframeGraphViewStates,
    // Per-row inspector listeners must use this scope instead of GTK weak refs.
    // Removed widgets can stay alive through signal/controller cycles after rebuild.
    pub(crate) listener_scope: Rc<()>,
    pub(crate) refresh: Rc<dyn Fn()>,
    list_target: InspectorTarget,
    list_state: Rc<RefCell<shrimply_inspector_core::list::InspectorListState>>,
    category_bar: gtk::Box,
    media_properties: Rc<glib::WeakRef<gtk::Popover>>,
    ebi_drafts: ebi::Drafts,
}

impl InspectorContext {
    pub(crate) fn keyframe_graph_state(
        &self,
        scope: impl Into<String>,
        initial: shrimply_inspector_core::keyframe_graph::FrameGraphState,
    ) -> shrimply_components_gtk::ui::SharedFrameGraphState {
        let key =
            crate::keyframe_graph::view_state_scope(self.selected_item.as_ref(), &scope.into());
        self.keyframe_graph_views
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                shrimply_components_gtk::ui::SharedFrameGraphState::new(
                    shrimply_inspector_core::keyframe_graph::FrameGraphComponents::single(initial),
                )
            })
            .clone()
    }
}

pub fn new(
    project: Rc<RefCell<Project>>,
    player_state: SharedPlayerState,
    selection_state: SharedSelectionState,
    preview_focus: Option<SharedPreviewFocus>,
    preferences: SharedPreferences,
    fallback_focus: gtk::Widget,
    property_clipboard: shrimply_property_transfer::SharedClipboard,
) -> gtk::Widget {
    let project_dialog = preview_focus.is_none();
    let preview_focus = preview_focus.unwrap_or_else(preview_focus::new);
    let default_font =
        shrimply_editor_state::preferences::snapshot(&preferences).default_text_font_family;
    let core = shrimply_inspector_core::InspectorController::new(
        project.clone(),
        player_state.clone(),
        selection_state.clone(),
    )
    .with_default_text_font(default_font.clone())
    .with_property_clipboard(property_clipboard.clone())
    .with_preferences(preferences.clone());
    let core = if project_dialog {
        core.for_project_dialog()
    } else {
        core
    };
    #[cfg(target_os = "linux")]
    let core = core.with_analysis_backend(
        shrimply_inspector_core::InspectorAnalysisBackend::default()
            .camera(shrimply_preview_render_vulkan::analysis::camera)
            .transparent_fill(shrimply_preview_render_vulkan::analysis::transparent_fill),
    );
    if !project_dialog {
        activate_project_google_fonts(&project.borrow(), &default_font, &core);
    }
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let category_bar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    category_bar.set_visible(false);
    let state = InspectorState {
        core,
        project_settings_only: project_dialog,
        listener_scope: Rc::new(RefCell::new(Rc::new(()))),
        keyframe_graph_views: Rc::new(RefCell::new(HashMap::new())),
        fallback_focus,
        rebuild_pending: Rc::new(Cell::new(false)),
        list_state: Default::default(),
        preferences,
        preview_focus,
        active_inspector: Default::default(),
        media_properties: Default::default(),
        ebi_drafts: Default::default(),
    };
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&content)
        .hexpand(true)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
    layout.append(&category_bar);
    layout.append(&scrolled);

    if !project_dialog {
        let selection_content = content.clone();
        let selection_category_bar = category_bar.clone();
        let selection_scrolled = scrolled.clone();
        let selection_project = project.clone();
        let selection_player_state = player_state.clone();
        let selection_inspector_state = state.clone();
        selection_state::connect_named(
            &selection_state,
            "inspector selection rebuild",
            move || {
                queue_rebuild(
                    &selection_content,
                    &selection_category_bar,
                    &selection_scrolled,
                    &selection_project,
                    &selection_player_state,
                    &selection_inspector_state,
                );
            },
        );

        let project_content = content.clone();
        let project_category_bar = category_bar.clone();
        let project_scrolled = scrolled.clone();
        let project_for_listener = project.clone();
        let project_player_state = player_state.clone();
        let project_inspector_state = state.clone();
        player_state::connect_named(&player_state, "inspector project rebuild", move |event| {
            let crate::player_state::PlayerEvent::Project(change) = event else {
                return;
            };
            if !change.inspector {
                return;
            }
            queue_rebuild(
                &project_content,
                &project_category_bar,
                &project_scrolled,
                &project_for_listener,
                &project_player_state,
                &project_inspector_state,
            );
        });

        let poll_layout = layout.downgrade();
        let poll_content = content.downgrade();
        let poll_category_bar = category_bar.downgrade();
        let poll_scrolled = scrolled.downgrade();
        let poll_project = project.clone();
        let poll_player_state = player_state.clone();
        let poll_state = state.clone();
        let mut pending_dependencies = false;
        glib::timeout_add_local(shrimply_inspector_ffi::POLL_INTERVAL, move || {
            let (Some(layout), Some(content), Some(category_bar), Some(scrolled)) = (
                poll_layout.upgrade(),
                poll_content.upgrade(),
                poll_category_bar.upgrade(),
                poll_scrolled.upgrade(),
            ) else {
                return glib::ControlFlow::Break;
            };
            if let Some(Err(error)) = poll_state.core.poll_bin_import() {
                shrimply_components_gtk::toast::show_confirmation_text_for_widget(&layout, &error);
            }
            pending_dependencies |= shrimply_inspector_ffi::poll(&poll_state.core);
            if layout.is_mapped() && pending_dependencies {
                pending_dependencies = false;
                queue_rebuild(
                    &content,
                    &category_bar,
                    &scrolled,
                    &poll_project,
                    &poll_player_state,
                    &poll_state,
                );
            }
            glib::ControlFlow::Continue
        });
    }

    rebuild(
        &content,
        &category_bar,
        &scrolled,
        &project,
        &player_state,
        &state,
    );

    layout.upcast()
}

fn activate_project_google_fonts(
    project: &Project,
    default_font: &shrimply_project_document::project::FontFamily,
    controller: &shrimply_inspector_core::InspectorController,
) {
    let Some(activation) = font_cache::activate_project_google_fonts(project, default_font) else {
        return;
    };
    let controller = controller.clone();
    glib::spawn_future_local(async move {
        if activation.wait().await {
            controller.refresh_video();
        }
    });
}

fn queue_rebuild(
    content: &gtk::Box,
    category_bar: &gtk::Box,
    scrolled: &gtk::ScrolledWindow,
    project: &Rc<RefCell<Project>>,
    player_state: &SharedPlayerState,
    state: &InspectorState,
) {
    if state.rebuild_pending.replace(true) {
        return;
    }
    let content = content.clone();
    let category_bar = category_bar.clone();
    let scrolled = scrolled.clone();
    let project = project.clone();
    let player_state = player_state.clone();
    let state = state.clone();
    let refresh = move || {
        if content.root().is_some() {
            if state.core.control_edit_active()
                || (state.active_inspector.borrow().as_ref() == Some(&state.core.target())
                    && (state.media_properties.upgrade().is_some()
                        || inspector_focus(&content)
                            .is_some_and(|focus| focus.has_css_class(ebi::CODE_SURFACE_CLASS))))
            {
                return glib::ControlFlow::Continue;
            }
            *state.listener_scope.borrow_mut() = Rc::new(());
            rebuild(
                &content,
                &category_bar,
                &scrolled,
                &project,
                &player_state,
                &state,
            );
        }
        state.rebuild_pending.set(false);
        glib::ControlFlow::Break
    };
    glib::idle_add_local_once(move || {
        if refresh() == glib::ControlFlow::Continue {
            glib::timeout_add_local(shrimply_inspector_ffi::POLL_INTERVAL, refresh);
        }
    });
}

fn inspector_focus(content: &gtk::Box) -> Option<gtk::Widget> {
    content
        .root()
        .and_downcast::<gtk::Window>()
        .and_then(|window| GtkWindowExt::focus(&window))
}

fn rebuild(
    content: &gtk::Box,
    category_bar: &gtk::Box,
    scrolled: &gtk::ScrolledWindow,
    project: &Rc<RefCell<Project>>,
    player_state: &SharedPlayerState,
    state: &InspectorState,
) {
    let scoped_listeners = state.listener_scope.borrow().clone();
    if let Some(active) = state.active_inspector.borrow().as_ref() {
        let value = scrolled.vadjustment().value();
        state
            .list_state
            .borrow_mut()
            .set_scroll_position(active, value);
    }
    if inspector_focus(content)
        .is_some_and(|focus| focus.is_ancestor(content) || focus.is_ancestor(category_bar))
    {
        state.fallback_focus.grab_focus();
    }
    while let Some(child) = content.first_child() {
        content.remove(&child);
    }
    while let Some(child) = category_bar.first_child() {
        category_bar.remove(&child);
    }
    category_bar.set_visible(false);

    state.core.retain_analysis_transitions();
    let target = state.core.target();
    let scroll_value = state.list_state.borrow().scroll_position(&target);
    *state.active_inspector.borrow_mut() = Some(target.clone());
    let selected_item = match &target {
        InspectorTarget::Item(item) | InspectorTarget::Transition { item, .. } => {
            Some(item.clone())
        }
        _ => None,
    };
    let focused_preview = preview_focus::snapshot(&state.preview_focus);
    let (preview_item, keep_focus) = if let InspectorTarget::Item(item) = &target {
        let project = project.borrow();
        project
            .video_item(item)
            .map(|video| {
                let keep_focus = focused_preview.as_ref().is_some_and(|focused| {
                    shrimply_inspector_core::item::valid_preview_focus(
                        &focused.item,
                        focused.target,
                        item,
                        video,
                    )
                });
                (Some(item.clone()), keep_focus)
            })
            .unwrap_or_default()
    } else {
        (None, false)
    };
    // Clearing focus synchronously cancels preview interactions and may edit the project.
    if focused_preview.is_some() && !keep_focus {
        preview_focus::clear(&state.preview_focus);
    }

    let context = InspectorContext {
        inspector_core: state.core.clone(),
        project: project.clone(),
        player_state: player_state.clone(),
        selected_item,
        preferences: state.preferences.clone(),
        preview_focus: state.preview_focus.clone(),
        preview_item,
        keyframe_graph_views: state.keyframe_graph_views.clone(),
        listener_scope: scoped_listeners,
        refresh: {
            let content = content.downgrade();
            let category_bar = category_bar.downgrade();
            let scrolled = scrolled.downgrade();
            let project = project.clone();
            let player_state = player_state.clone();
            let state = state.clone();
            Rc::new(move || {
                let (Some(content), Some(category_bar), Some(scrolled)) = (
                    content.upgrade(),
                    category_bar.upgrade(),
                    scrolled.upgrade(),
                ) else {
                    return;
                };
                queue_rebuild(
                    &content,
                    &category_bar,
                    &scrolled,
                    &project,
                    &player_state,
                    &state,
                )
            })
        },
        list_target: target,
        list_state: state.list_state.clone(),
        media_properties: state.media_properties.clone(),
        category_bar: category_bar.clone(),
        ebi_drafts: state.ebi_drafts.clone(),
    };
    let preferences = shrimply_editor_state::preferences::snapshot(&state.preferences);
    let mut document = shrimply_inspector_ffi::document(
        &state.core,
        info::format_date,
        &preferences.compute_server_url,
        &preferences.last_tts_model,
    );
    if state.project_settings_only {
        for category in &mut document.categories {
            category.items.retain(|item| {
                matches!(item, shrimply_inspector_ffi::InspectorListItem::Flat(section)
                    if section.controls.iter().any(|control|
                        control.kind == shrimply_inspector_core::ControlKind::ProjectSettings))
            });
        }
    }
    for widget in list::render_document(document, &context, control::section) {
        content.append(&widget);
    }
    let scrolled = scrolled.clone();
    glib::idle_add_local_once(move || {
        let adjustment = scrolled.vadjustment();
        let max = (adjustment.upper() - adjustment.page_size()).max(adjustment.lower());
        adjustment.set_value(scroll_value.clamp(adjustment.lower(), max));
    });
}
