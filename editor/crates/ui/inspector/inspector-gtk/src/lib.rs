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
mod preview;
mod progress;
mod project;
mod properties;
mod section;

pub use shrimply_inspector_core::project::{INFO_PAGE, SETTINGS_PAGE};
pub use shrimply_inspector_core::{INSPECTOR_MIN_WIDTH, InspectorTarget};

pub const CLIP_GAIN_EDITOR_CLASS: &str = "clip-gain-editor";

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
use shrimply_inspector_core::{InspectorAnalysisBackend, InspectorController};
use shrimply_inspector_ffi::InspectorHost;
use shrimply_project_document::project::{ItemAddress, Project};

type KeyframeGraphViewStates =
    Rc<RefCell<HashMap<String, shrimply_components_gtk::ui::SharedFrameGraphState>>>;
pub(crate) type InspectedItem = ItemAddress;

struct InspectorState {
    core: shrimply_inspector_core::InspectorController,
    project: Rc<RefCell<Project>>,
    player_state: SharedPlayerState,
    project_settings_only: bool,
    keyframe_graph_views: KeyframeGraphViewStates,
    fallback_focus: gtk::Widget,
    refresh_pending: Cell<bool>,
    refresh: Rc<dyn Fn()>,
    content: glib::WeakRef<gtk::Box>,
    category_bar: glib::WeakRef<gtk::Box>,
    scrolled: glib::WeakRef<gtk::ScrolledWindow>,
    list_state: Rc<RefCell<shrimply_inspector_core::list::InspectorListState>>,
    preferences: SharedPreferences,
    preview_focus: SharedPreviewFocus,
    active_inspector: RefCell<Option<InspectorTarget>>,
    mounted: RefCell<Option<MountedInspector>>,
    media_properties: Rc<glib::WeakRef<gtk::Popover>>,
    ebi_drafts: ebi::Drafts,
}

impl InspectorHost for InspectorState {
    const INLINE_PROPERTIES: bool = false;

    fn format_date(seconds: i64) -> Option<String> {
        info::format_date(seconds)
    }

    fn analysis_backend() -> InspectorAnalysisBackend {
        let backend = InspectorAnalysisBackend::default();
        #[cfg(target_os = "linux")]
        let backend = backend
            .camera(shrimply_preview_render_vulkan::analysis::camera)
            .transparent_fill(shrimply_preview_render_vulkan::analysis::transparent_fill);
        backend
    }
}

enum MountedInspector {
    Document(list::DocumentView),
    MediaBin(Box<shrimply_inspector_ffi::InspectorDocument>),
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
    fn with_listener_scope(&self) -> Self {
        Self {
            listener_scope: Rc::new(()),
            ..self.clone()
        }
    }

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

pub struct Inspector {
    pub widget: gtk::Widget,
    state: Rc<InspectorState>,
}

impl Inspector {
    pub fn show_properties(&self, anchor: &gtk::Widget, target: InspectorTarget) {
        let Some(category_bar) = self.state.category_bar.upgrade() else {
            return;
        };
        let context = self.state.context(target, None, category_bar);
        properties::show(anchor, &context);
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
) -> Inspector {
    let project_dialog = preview_focus.is_none();
    let preview_focus = preview_focus.unwrap_or_else(preview_focus::new);
    let core = InspectorState::configure_inspector(
        InspectorController::new(project.clone(), player_state.clone(), selection_state)
            .with_property_clipboard(property_clipboard),
        preferences.clone(),
    );
    let core = if project_dialog {
        core.for_project_dialog()
    } else {
        core.with_project_fonts()
    };
    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let category_bar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    category_bar.set_visible(false);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&content)
        .hexpand(true)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let layout = gtk::Box::new(gtk::Orientation::Vertical, 0);
    layout.append(&category_bar);
    layout.append(&scrolled);

    let state = Rc::new_cyclic(|weak: &std::rc::Weak<InspectorState>| {
        let weak = weak.clone();
        InspectorState {
            core,
            project,
            player_state: player_state.clone(),
            project_settings_only: project_dialog,
            keyframe_graph_views: Default::default(),
            fallback_focus,
            refresh_pending: Cell::new(false),
            refresh: Rc::new(move || {
                if let Some(state) = weak.upgrade() {
                    queue_refresh(&state);
                }
            }),
            content: content.downgrade(),
            category_bar: category_bar.downgrade(),
            scrolled: scrolled.downgrade(),
            list_state: Default::default(),
            preferences,
            preview_focus,
            active_inspector: Default::default(),
            mounted: Default::default(),
            media_properties: Default::default(),
            ebi_drafts: Default::default(),
        }
    });
    let live_view = state.clone();
    layout.connect_map(move |_| (live_view.refresh)());

    if !project_dialog {
        let scope = Rc::downgrade(&state);
        let refresh = state.refresh.clone();
        state.core.connect_document_refresh(
            "GTK inspector",
            false,
            move || scope.strong_count() != 0,
            move || refresh(),
        );

        let poll_layout = layout.downgrade();
        let poll_state = Rc::downgrade(&state);
        let mut pending_dependencies = false;
        let mut live_telemetry = None;
        glib::timeout_add_local(shrimply_inspector_ffi::POLL_INTERVAL, move || {
            let (Some(layout), Some(state)) = (poll_layout.upgrade(), poll_state.upgrade()) else {
                return glib::ControlFlow::Break;
            };
            if let Some(Err(error)) = state.core.poll_bin_import() {
                shrimply_components_gtk::toast::show_confirmation_text_for_widget(&layout, &error);
            }
            pending_dependencies |= state.core.poll_document_dependencies();
            if layout.is_mapped() {
                let telemetry = match state.active_inspector.borrow().as_ref() {
                    Some(InspectorTarget::Item(item)) => {
                        let id = item.item_id();
                        let telemetry = shrimply_editor_state::live_state::telemetry(id);
                        (!telemetry.is_empty()).then_some((id, telemetry))
                    }
                    _ => None,
                };
                pending_dependencies |= live_telemetry != telemetry;
                live_telemetry = telemetry;
            }
            if layout.is_mapped() && pending_dependencies {
                pending_dependencies = false;
                (state.refresh)();
            }
            glib::ControlFlow::Continue
        });
    }

    reconcile(&content, &category_bar, &scrolled, &state);

    Inspector {
        widget: layout.upcast(),
        state,
    }
}

impl InspectorState {
    fn context(
        &self,
        target: InspectorTarget,
        preview_item: Option<ItemAddress>,
        category_bar: gtk::Box,
    ) -> InspectorContext {
        InspectorContext {
            inspector_core: self.core.clone(),
            project: self.project.clone(),
            player_state: self.player_state.clone(),
            selected_item: match &target {
                InspectorTarget::Item(item) | InspectorTarget::Transition { item, .. } => {
                    Some(item.clone())
                }
                _ => None,
            },
            preferences: self.preferences.clone(),
            preview_focus: self.preview_focus.clone(),
            preview_item,
            keyframe_graph_views: self.keyframe_graph_views.clone(),
            listener_scope: Rc::new(()),
            refresh: self.refresh.clone(),
            list_target: target,
            list_state: self.list_state.clone(),
            media_properties: self.media_properties.clone(),
            category_bar,
            ebi_drafts: self.ebi_drafts.clone(),
        }
    }
}

fn queue_refresh(state: &Rc<InspectorState>) {
    if state.refresh_pending.replace(true) {
        return;
    }
    let state = Rc::downgrade(state);
    let refresh = move || {
        let Some(state) = state.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if let (Some(content), Some(category_bar), Some(scrolled)) = (
            state.content.upgrade(),
            state.category_bar.upgrade(),
            state.scrolled.upgrade(),
        ) && content.root().is_some()
        {
            let same_target =
                state.active_inspector.borrow().as_ref() == Some(&state.core.target());
            if state.core.control_edit_active()
                || (same_target
                    && (state.media_properties.upgrade().is_some()
                        || inspector_focus(&content).is_some_and(|focus| {
                            focus.is_ancestor(&content)
                                && (focus.is::<gtk::Editable>() || focus.is::<gtk::TextView>())
                                && std::iter::successors(Some(focus), gtk::Widget::parent).any(
                                    |widget| widget.has_css_class(shrimply_tts_gtk::EDITOR_CLASS),
                                )
                        })))
            {
                return glib::ControlFlow::Continue;
            }
            state.refresh_pending.set(false);
            reconcile(&content, &category_bar, &scrolled, &state);
        } else {
            state.refresh_pending.set(false);
        }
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

fn reconcile(
    content: &gtk::Box,
    category_bar: &gtk::Box,
    scrolled: &gtk::ScrolledWindow,
    state: &InspectorState,
) {
    let target = state.core.target();
    let switched = state.active_inspector.borrow().as_ref() != Some(&target);
    if switched {
        if let Some(active) = state.active_inspector.borrow().as_ref() {
            state
                .list_state
                .borrow_mut()
                .set_scroll_position(active, scrolled.vadjustment().value());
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
        state.mounted.borrow_mut().take();
        *state.active_inspector.borrow_mut() = Some(target.clone());
    }
    let focused_preview = preview_focus::snapshot(&state.preview_focus);
    let (preview_item, keep_focus) = if let InspectorTarget::Item(item) = &target {
        let project = state.project.borrow();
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

    let context = state.context(target, preview_item, category_bar.clone());
    let mut document = InspectorState::inspector_document(&state.core);
    if state.project_settings_only {
        document
            .categories
            .retain(|category| category.key == SETTINGS_PAGE.0);
    }
    let mut mounted = state.mounted.borrow_mut();
    if let Some((actions, files)) = document.media_bin() {
        if !matches!(&*mounted, Some(MountedInspector::MediaBin(previous)) if previous.as_ref() == &document)
        {
            while let Some(child) = content.first_child() {
                content.remove(&child);
            }
            while let Some(child) = category_bar.first_child() {
                category_bar.remove(&child);
            }
            content.append(&control::media_bin(actions, files, &context));
            *mounted = Some(MountedInspector::MediaBin(Box::new(document)));
        }
    } else if let Some(MountedInspector::Document(view)) = mounted.as_mut() {
        view.reconcile(document, &context);
    } else {
        let mut view = list::DocumentView::new();
        view.reconcile(document, &context);
        view.connect_category_changed(&context);
        content.append(view.widget());
        *mounted = Some(MountedInspector::Document(view));
    }
    if switched {
        let scroll_value = state
            .list_state
            .borrow()
            .scroll_position(&context.list_target);
        let scrolled = scrolled.downgrade();
        glib::idle_add_local_once(move || {
            if let Some(scrolled) = scrolled.upgrade() {
                let adjustment = scrolled.vadjustment();
                let max = (adjustment.upper() - adjustment.page_size()).max(adjustment.lower());
                adjustment.set_value(scroll_value.clamp(adjustment.lower(), max));
            }
        });
    }
}
