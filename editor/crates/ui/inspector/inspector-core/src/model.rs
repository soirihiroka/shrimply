use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Number, Value};
use shrimply_editor_state::player_state::{self, SharedPlayerState};
use shrimply_preview_provider_nori::PreviewTarget;
use shrimply_project_document::project::{
    AudioSource, Interpolation, ItemAddress, ItemMut, ItemRef, Project, Time, TrackRef,
    TransitionSide, VideoItemContent,
};
use shrimply_timeline_edit::selection_state::SharedSelectionState;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use crate::audio_modifiers::audio_title;
use crate::target::InspectorTarget;

mod audio;

thread_local! {
    static EDIT_POSITION: std::cell::Cell<Option<Time>> = const { std::cell::Cell::new(None) };
}

/// Inspector edits can retain their evaluation frame without seeking real playback.
pub(crate) fn player_snapshot(player: &SharedPlayerState) -> player_state::Snapshot {
    let mut snapshot = player_state::snapshot(player);
    if let Some(position) = EDIT_POSITION.get() {
        snapshot.position = position;
    }
    snapshot
}

pub(crate) fn with_edit_position<T>(position: Time, edit: impl FnOnce() -> T) -> T {
    struct Restore(Option<Time>);
    impl Drop for Restore {
        fn drop(&mut self) {
            EDIT_POSITION.set(self.0);
        }
    }
    let _restore = Restore(EDIT_POSITION.replace(Some(position)));
    edit()
}

pub const INSPECTOR_MIN_WIDTH: i32 = shrimply_components_core::layout::INSPECTOR_MIN_WIDTH as i32;
pub(crate) const INSPECTOR_EDIT_COMMIT: &str = "inspector-edit";

#[derive(Clone, Debug, PartialEq)]
pub struct InspectorSnapshot {
    pub target: InspectorTarget,
    pub title: String,
    pub value: Value,
    pub details: Vec<InspectorDetail>,
    pub media: Option<crate::info::InspectorMedia>,
    pub capabilities: InspectorCapabilities,
    pub runtime: InspectorRuntime,
    pub project: Option<crate::project::ProjectPresentation>,
    pub media_bin: crate::InspectorSection,
    pub track: Option<crate::track::TrackPresentation>,
    pub transition: Option<crate::transition::TransitionPresentation>,
    pub video: Option<crate::video::VideoPresentation>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InspectorRuntime {
    pub position: Time,
    pub local_time: Option<Time>,
    pub duration: Option<Time>,
    pub keyframe_range: Option<(Time, Time)>,
    pub frame_step: Time,
    pub keyframe_playhead: Option<Time>,
    pub frame_rate: shrimply_property_model::timeline_value::Fraction,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InspectorDetail {
    pub label: &'static str,
    pub value: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct InspectorCapabilities {
    pub vector_transitions: bool,
    pub text: bool,
    pub drawing: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum CacheStatus {
    Missing,
    Baking { completed: u64, total: u64 },
    Ready,
    Failed(String),
}

pub type AudioCacheStatus = CacheStatus;
pub type VisualCacheStatus = CacheStatus;

#[derive(Clone, Debug, PartialEq)]
pub struct CacheControlPresentation {
    pub label: &'static str,
    pub progress: f64,
    pub tooltip: String,
    pub baking: bool,
}

impl CacheControlPresentation {
    pub fn analysis(&self) -> crate::AnalysisControlPresentation {
        crate::AnalysisControlPresentation {
            label: self.label.into(),
            progress: self.progress,
            tooltip: crate::AnalysisTooltip::RawError(self.tooltip.clone()),
            sensitive: true,
            running: self.baking,
            cancelling: false,
            terminal: !self.baking,
            suggested: !self.baking,
        }
    }
}

pub fn cache_control_presentation(
    status: CacheStatus,
    baking_tooltip: &'static str,
) -> CacheControlPresentation {
    match status {
        CacheStatus::Missing => CacheControlPresentation {
            label: "Bake",
            progress: -1.0,
            tooltip: String::new(),
            baking: false,
        },
        CacheStatus::Baking { completed, total } => CacheControlPresentation {
            label: "Baking…",
            progress: if total == 0 {
                -1.0
            } else {
                completed as f64 / total as f64
            },
            tooltip: baking_tooltip.to_string(),
            baking: true,
        },
        CacheStatus::Ready => CacheControlPresentation {
            label: "Rebake",
            progress: -1.0,
            tooltip: String::new(),
            baking: false,
        },
        CacheStatus::Failed(error) => CacheControlPresentation {
            label: "Bake",
            progress: -1.0,
            tooltip: error,
            baking: false,
        },
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AudioModifierChoice {
    pub key: String,
    pub label: &'static str,
    pub search_text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InspectorExpressionOutput<T = f32> {
    pub value: T,
    pub error: Option<String>,
}

pub struct TimelineModeChange<'a> {
    pub keyframes: bool,
    pub enabled: bool,
    pub current: Value,
    pub default_expression: &'a str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InspectorCommit<'a> {
    Deferred,
    Coalesced(&'a str),
    Immediate(&'a str),
}

pub struct AudioModifierKeyframeMove {
    pub old_time: Time,
    pub time: Time,
    pub displayed_value: f64,
    pub store_multiplier: f64,
}

pub type CameraAnalysis =
    fn(Project, ItemAddress, shrimply_3dgs_core::TrackingCameraSource, String);
#[cfg(not(target_arch = "wasm32"))]
pub type TransparentFillAnalysis =
    fn(
        Project,
        &ItemAddress,
        uuid::Uuid,
    ) -> Result<shrimply_visual_core::transparent_fill::analysis::RunId, String>;
pub type VisualCacheBake = fn(Project, ItemAddress, uuid::Uuid) -> Result<(), String>;

#[derive(Clone, Copy, Default)]
pub struct InspectorAnalysisBackend {
    pub(crate) camera: Option<CameraAnalysis>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) transparent_fill: Option<TransparentFillAnalysis>,
    pub(crate) visual_cache: Option<VisualCacheBake>,
    pub(crate) visual_cache_images: bool,
}

impl InspectorAnalysisBackend {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn native() -> Self {
        #[cfg(target_os = "macos")]
        return Self::default()
            .camera(shrimply_preview_render_metal::camera_reconstruction::analyze)
            .transparent_fill(shrimply_preview_render_metal::transparent_fill_analysis::analyze)
            .visual_cache(shrimply_preview_render_metal::modifier_cache::bake);
        #[cfg(not(target_os = "macos"))]
        Self::default()
            .camera(shrimply_preview_render_vulkan::analysis::camera)
            .transparent_fill(shrimply_preview_render_vulkan::analysis::transparent_fill)
            .visual_cache_images(shrimply_preview_render_vulkan::modifier_cache::bake)
    }

    pub fn camera(mut self, analyze: CameraAnalysis) -> Self {
        self.camera = Some(analyze);
        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn transparent_fill(mut self, analyze: TransparentFillAnalysis) -> Self {
        self.transparent_fill = Some(analyze);
        self
    }

    pub fn visual_cache(mut self, bake: VisualCacheBake) -> Self {
        self.visual_cache = Some(bake);
        self.visual_cache_images = false;
        self
    }

    pub fn visual_cache_images(mut self, bake: VisualCacheBake) -> Self {
        self.visual_cache = Some(bake);
        self.visual_cache_images = true;
        self
    }
}

#[cfg(target_arch = "wasm32")]
type BrowserSampler = dyn Fn(&Project, Time) -> shrimply_project_evaluation::FrameAudioAnalysis;

#[derive(Clone)]
pub struct InspectorController {
    pub(crate) project: Rc<RefCell<Project>>,
    pub(crate) player_state: SharedPlayerState,
    pub(crate) selection_state: SharedSelectionState,
    fixed_target: Option<InspectorTarget>,
    pub(crate) preferences: Option<shrimply_editor_state::preferences::SharedPreferences>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) project_fonts: Rc<RefCell<Option<crate::font_cache::ProjectFontActivation>>>,
    pub(crate) property_clipboard: shrimply_property_transfer::SharedClipboard,
    pub(crate) keyframe_clipboard: Rc<crate::keyframe_model::KeyframeClipboardCache>,
    pub(crate) expression_cache: Rc<RefCell<shrimply_project_evaluation::TransformExpressionCache>>,
    #[cfg(target_arch = "wasm32")]
    audio_sampler: Option<Rc<BrowserSampler>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) audio_sampler: Rc<RefCell<shrimply_audio_engine::streaming::FrameAudioSampler>>,
    pub(crate) analysis_transitions: Rc<RefCell<HashMap<AnalysisTransitionKey, u64>>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) transparent_fill_statuses:
        Rc<RefCell<HashMap<AnalysisTransitionKey, CachedTransparentFillStatus>>>,
    pub(crate) visual_cache_transitions: Rc<RefCell<crate::visual_modifiers::ActiveVisualCaches>>,
    pub(crate) analysis_backend: InspectorAnalysisBackend,
    pub(crate) audio_cache_transitions: Rc<RefCell<crate::CacheStatusTracker<InspectorTarget>>>,
    pub(crate) beat_detection_loading: Rc<std::cell::Cell<bool>>,
    pub(crate) camera_analysis_transitions: Rc<RefCell<std::collections::HashSet<ItemAddress>>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) sam2_analysis_transitions: Rc<RefCell<crate::visual_modifiers::ActiveSam2Analyses>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) camera_models: Rc<RefCell<crate::model_catalog::ModelCatalog>>,
    pub(crate) voice_models: Rc<RefCell<crate::voice_models::VoiceModels>>,
    pub(crate) tts_runtime: Rc<RefCell<crate::tts::editor::Runtime>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) video_generation_runtime: Rc<RefCell<crate::video_generation::Runtime>>,
    pub(crate) media_metadata: Rc<RefCell<crate::info::metadata::Metadata>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) preview: Rc<RefCell<crate::preview::State>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) visual_sources: Rc<RefCell<crate::video::source_images::Sources>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) bin_imports: Rc<RefCell<crate::project::BinImports>>,
    pub(crate) project_settings:
        Rc<RefCell<Option<shrimply_components_core::project_settings::ProjectSettings>>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) ebi_reflection: Rc<RefCell<crate::ebi_parameters::Tracker>>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct CachedTransparentFillStatus {
    pub(crate) revision: u64,
    pub(crate) prepared: shrimply_visual_core::transparent_fill::analysis::PreparedStatus,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct AnalysisTransitionKey {
    pub(crate) item: ItemAddress,
    pub(crate) modifier_id: uuid::Uuid,
}

impl InspectorController {
    pub fn new(
        project: Rc<RefCell<Project>>,
        player_state: SharedPlayerState,
        selection_state: SharedSelectionState,
    ) -> Self {
        let media_metadata = Rc::new(RefCell::new(crate::info::metadata::Metadata::default()));
        let metadata = Rc::downgrade(&media_metadata);
        let alive = metadata.clone();
        player_state::connect_while_alive_named(
            &player_state,
            "inspect reconnected remote media",
            move || alive.strong_count() != 0,
            move |event| {
                if matches!(event, player_state::PlayerEvent::Project(change) if change.remote_media_reconnected)
                    && let Some(metadata) = metadata.upgrade()
                {
                    metadata.borrow_mut().remote_reconnected();
                }
            },
        );
        Self {
            project,
            player_state,
            selection_state,
            fixed_target: None,
            preferences: None,
            #[cfg(not(target_arch = "wasm32"))]
            project_fonts: Rc::default(),
            property_clipboard: shrimply_property_transfer::new_clipboard(),
            keyframe_clipboard: Rc::new(crate::keyframe_model::KeyframeClipboardCache::new()),
            expression_cache: Rc::new(RefCell::new(Default::default())),
            #[cfg(not(target_arch = "wasm32"))]
            audio_sampler: Rc::new(RefCell::new(
                shrimply_audio_engine::streaming::FrameAudioSampler::preview(
                    shrimply_audio_engine::streaming::EXPRESSION_SAMPLE_RATE_HZ,
                ),
            )),
            #[cfg(target_arch = "wasm32")]
            audio_sampler: None,
            analysis_transitions: Rc::new(RefCell::new(HashMap::new())),
            #[cfg(not(target_arch = "wasm32"))]
            transparent_fill_statuses: Rc::new(RefCell::new(HashMap::new())),
            visual_cache_transitions: Rc::new(RefCell::new(Default::default())),
            analysis_backend: InspectorAnalysisBackend::default(),
            audio_cache_transitions: Rc::new(RefCell::new(Default::default())),
            beat_detection_loading: Rc::new(std::cell::Cell::new(false)),
            camera_analysis_transitions: Rc::new(RefCell::new(Default::default())),
            #[cfg(not(target_arch = "wasm32"))]
            sam2_analysis_transitions: Rc::new(RefCell::new(Default::default())),
            #[cfg(not(target_arch = "wasm32"))]
            camera_models: Rc::new(RefCell::new(Default::default())),
            voice_models: Rc::new(RefCell::new(Default::default())),
            tts_runtime: Rc::new(RefCell::new(Default::default())),
            #[cfg(not(target_arch = "wasm32"))]
            video_generation_runtime: Rc::new(RefCell::new(Default::default())),
            media_metadata,
            #[cfg(not(target_arch = "wasm32"))]
            preview: Rc::default(),
            #[cfg(not(target_arch = "wasm32"))]
            visual_sources: Rc::new(RefCell::new(Default::default())),
            #[cfg(not(target_arch = "wasm32"))]
            bin_imports: Rc::default(),
            project_settings: Rc::new(RefCell::new(None)),
            #[cfg(not(target_arch = "wasm32"))]
            ebi_reflection: Rc::new(RefCell::new(Default::default())),
        }
    }

    /// Pin the current copy while an asynchronous paste checks the system marker.
    pub fn with_keyframe_clipboard_snapshot(&self) -> Self {
        Self {
            keyframe_clipboard: Rc::new((*self.keyframe_clipboard).clone()),
            ..self.clone()
        }
    }

    pub fn with_property_clipboard(
        mut self,
        clipboard: shrimply_property_transfer::SharedClipboard,
    ) -> Self {
        self.property_clipboard = clipboard;
        self
    }

    pub fn with_preferences(
        mut self,
        preferences: shrimply_editor_state::preferences::SharedPreferences,
    ) -> Self {
        self.preferences = Some(preferences);
        self
    }

    pub fn preferences(&self) -> &shrimply_editor_state::preferences::SharedPreferences {
        self.preferences
            .as_ref()
            .expect("inspector preferences must be configured")
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_project_fonts(self) -> Self {
        let preferences = shrimply_editor_state::preferences::snapshot(self.preferences());
        self.project_fonts
            .replace(crate::font_cache::activate_project_google_fonts(
                &self.project.borrow(),
                &preferences.default_text_font_family,
            ));
        self
    }

    pub fn with_analysis_backend(mut self, backend: InspectorAnalysisBackend) -> Self {
        self.analysis_backend = backend;
        self
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn audio_sampler(
        &self,
    ) -> Rc<RefCell<shrimply_audio_engine::streaming::FrameAudioSampler>> {
        self.audio_sampler.clone()
    }

    #[cfg(target_arch = "wasm32")]
    pub fn with_audio_sampler(
        mut self,
        sampler: impl Fn(&Project, Time) -> shrimply_project_evaluation::FrameAudioAnalysis + 'static,
    ) -> Self {
        self.audio_sampler = Some(Rc::new(sampler));
        self
    }

    pub fn audio_analysis_at(
        &self,
        position: Time,
    ) -> shrimply_project_evaluation::FrameAudioAnalysis {
        let revision = crate::model::player_snapshot(&self.player_state).revision;
        self.sample_audio(&self.project.borrow(), position, revision)
    }

    pub(crate) fn sample_audio(
        &self,
        project: &Project,
        position: Time,
        revision: u64,
    ) -> shrimply_project_evaluation::FrameAudioAnalysis {
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.audio_sampler
                .borrow_mut()
                .sample(project, position, revision)
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = revision;
            self.audio_sampler.as_ref().map_or_else(
                || {
                    shrimply_project_evaluation::FrameAudioAnalysis::silent(
                        project.audio_tracks.len(),
                    )
                },
                |sample| sample(project, position),
            )
        }
    }

    pub fn target(&self) -> InspectorTarget {
        self.fixed_target.clone().unwrap_or_else(|| {
            crate::target::resolve(&self.project.borrow(), &self.selection_state)
        })
    }

    pub fn for_project_dialog(mut self) -> Self {
        self.fixed_target = Some(InspectorTarget::Project);
        self.project_settings = Rc::default();
        self
    }

    pub fn for_media_bin(mut self) -> Self {
        self.fixed_target = Some(InspectorTarget::MediaBin);
        self
    }

    pub fn refresh_video(&self) {
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                video: true,
                ..player_state::ProjectChange::default()
            },
        );
    }

    pub fn refresh_analysis_output(&self) {
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                video: true,
                inspector: true,
                ..Default::default()
            },
        );
    }

    pub fn resolve_preview_focus(
        &self,
        target: &InspectorTarget,
        focus: &crate::item::ControlPreviewFocus,
    ) -> Option<shrimply_editor_state::preview_focus::FocusedPreview> {
        let InspectorTarget::Item(address) = target else {
            return None;
        };
        let project = self.project.borrow();
        let item = project.video_item(address)?;
        let resolved = focus.target.resolve(item.id);
        item.owns_preview_target(resolved).then(|| {
            shrimply_editor_state::preview_focus::FocusedPreview {
                item: address.clone(),
                card_key: focus.card_key.clone(),
                target: resolved,
            }
        })
    }

    pub fn toggle_preview_focus(
        &self,
        target: &InspectorTarget,
        action: &crate::document::InspectorToggleAction,
        enabled: bool,
    ) -> Option<shrimply_editor_state::preview_focus::FocusedPreview> {
        let InspectorTarget::Item(address) = target else {
            return None;
        };
        let id = self.project.borrow().video_item(address)?.id;
        let focus = match action {
            crate::document::InspectorToggleAction::AlphaMask(mask) => {
                crate::alpha_mask::preview_focus(id, *mask, enabled)
            }
        };
        self.resolve_preview_focus(target, &focus)
    }

    pub fn valid_preview_focus(
        &self,
        focused_item: &ItemAddress,
        focused_target: PreviewTarget,
        current_item: &ItemAddress,
    ) -> bool {
        self.project
            .borrow()
            .video_item(current_item)
            .is_some_and(|video| {
                crate::item::valid_preview_focus(focused_item, focused_target, current_item, video)
            })
    }

    pub fn snapshot(&self) -> InspectorSnapshot {
        self.snapshot_with_camera_models(None)
    }

    pub fn snapshot_with_camera_models(
        &self,
        camera_models: Option<&Result<Vec<String>, String>>,
    ) -> InspectorSnapshot {
        let target = self.target();
        self.snapshot_for(target, camera_models)
    }

    pub fn snapshot_for(
        &self,
        target: InspectorTarget,
        camera_models: Option<&Result<Vec<String>, String>>,
    ) -> InspectorSnapshot {
        let project = self.project.borrow();
        #[cfg(not(target_arch = "wasm32"))]
        if !matches!(
            &target,
            InspectorTarget::Project | InspectorTarget::Item(ItemAddress::Video { .. })
        ) {
            self.ebi_reflection.borrow_mut().clear();
        }
        let track = match &target {
            InspectorTarget::Track(address) => Some(
                crate::track::presentation(&project, address.clone())
                    .expect("resolved track inspector target must have a presentation"),
            ),
            _ => None,
        };
        let transition = match &target {
            InspectorTarget::Transition { item, side } => Some(
                crate::transition::presentation(&project, item, *side)
                    .expect("resolved transition inspector target must have a presentation"),
            ),
            _ => None,
        };
        let runtime = target_runtime(&project, &self.player_state, &target);
        let video = match &target {
            InspectorTarget::Item(address @ ItemAddress::Video { .. }) => {
                let preferences = self
                    .preferences
                    .as_ref()
                    .map(shrimply_editor_state::preferences::snapshot);
                let item = project
                    .video_item(address)
                    .expect("resolved video inspector target must remain available");
                let mut video = crate::video::presentation(
                    &project,
                    address,
                    item,
                    runtime,
                    camera_models,
                    preferences
                        .as_ref()
                        .map(|preferences| &preferences.default_text_font_family),
                );
                #[cfg(not(target_arch = "wasm32"))]
                if let Some((card, inspection)) = self.ebi_presentation(item) {
                    video.visual.insert(0, card);
                    video.ebi = Some(inspection);
                }
                Some(video)
            }
            _ => None,
        };
        let (title, value) = match (&track, &transition, &video) {
            (Some(track), _, _) => (track.title().to_string(), Value::Null),
            (_, Some(transition), _) => (transition.title.to_string(), transition.value.clone()),
            (_, _, Some(video)) => (video.title.to_string(), video.value.clone()),
            (None, None, None) if matches!(&target, InspectorTarget::Project) => {
                ("Project".to_string(), Value::Null)
            }
            (None, None, None) => target_value(&project, &target).expect(
                "resolved inspector target must remain available while the project is borrowed",
            ),
        };
        InspectorSnapshot {
            capabilities: transition
                .as_ref()
                .map(|transition| transition.capabilities)
                .unwrap_or_default(),
            details: target_details(&project, &target, track.as_ref()),
            media: crate::info::target_media(&project, &target),
            runtime,
            project: matches!(&target, InspectorTarget::Project)
                .then(|| crate::project::presentation(&project)),
            media_bin: if target == InspectorTarget::MediaBin {
                crate::project::media_bin(&project)
            } else {
                crate::InspectorSection::default()
            },
            track,
            transition,
            video,
            target,
            title,
            value,
        }
    }

    pub(crate) fn set_regular_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
    ) -> Result<(), String> {
        if let Some(result) = self.set_live_field(target, path, text) {
            return result;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(result) = self.relink_executable_source(target, path, text) {
            return result;
        }
        if path == "/name" && matches!(target, InspectorTarget::Project) {
            return self.project.borrow_mut().rename(text);
        }
        if path == "/track_id" && matches!(target, InspectorTarget::Item(ItemAddress::Video { .. }))
        {
            let track_id = text
                .parse::<u32>()
                .map_err(|_| format!("invalid video stream: {text}"))?;
            return self.set_video_stream(target, track_id);
        }
        if path == "/kind" && matches!(target, InspectorTarget::Transition { .. }) {
            return self.set_transition_kind(target, text);
        }
        let kind = if asset_path(path) {
            EditKind::Asset
        } else if structural_path(path) {
            EditKind::Structural
        } else {
            EditKind::Live
        };
        self.set_field_with_kind(target, path, text, kind)
    }

    fn set_field_with_kind(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
        kind: EditKind,
    ) -> Result<(), String> {
        self.edit_value_if_changed_with_refresh(
            target,
            kind,
            duration_path(path),
            crate::refresh::audio_path_change(target, path, kind),
            |value| {
                let current = value
                    .pointer_mut(path)
                    .ok_or_else(|| format!("inspector field is no longer available: {path}"))?;
                if !editable_path(path) {
                    return Err(format!("inspector field is read-only: {path}"));
                }
                let replacement = parsed_value(current, text)?;
                if *current == replacement {
                    return Ok(false);
                }
                *current = replacement;
                Ok(true)
            },
        )
    }

    pub fn set_components(
        &self,
        target: &InspectorTarget,
        path: &str,
        components: &[(usize, String)],
    ) -> Result<(), String> {
        self.edit_value(target, EditKind::Live, false, |value| {
            let current = value
                .pointer_mut(path)
                .ok_or_else(|| format!("inspector field is no longer available: {path}"))?;
            for (component, text) in components {
                let next = text
                    .parse::<Number>()
                    .map(Value::Number)
                    .map_err(|_| format!("invalid numeric inspector value: {text}"))?;
                match current {
                    Value::Array(values) => {
                        *values.get_mut(*component).ok_or_else(|| {
                            "inspector component is no longer available".to_string()
                        })? = next;
                    }
                    Value::Object(values) => {
                        let keys = vector_keys(values).ok_or_else(|| {
                            "inspector value is not a vector or color".to_string()
                        })?;
                        *values
                            .get_mut(*keys.get(*component).ok_or_else(|| {
                                "inspector component is no longer available".to_string()
                            })?)
                            .expect("inspector component key must exist") = next;
                    }
                    _ => return Err("inspector value is not a vector or color".to_string()),
                }
            }
            Ok(())
        })
    }

    pub fn set_fraction(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: panko_core::Fraction,
    ) -> Result<(), String> {
        if !panko_core::fraction_is_finite(value) {
            return Err("inspector fraction must be finite".to_string());
        }
        self.edit_value_if_changed_with_refresh(
            target,
            EditKind::Live,
            duration_path(path),
            crate::refresh::audio_path_change(target, path, EditKind::Live),
            |root| {
                let current = root
                    .pointer_mut(path)
                    .ok_or_else(|| format!("inspector time is no longer available: {path}"))?;
                *current = serde_json::json!({
                    "numerator": panko_core::fraction_numerator(value),
                    "denominator": panko_core::fraction_denominator(value),
                });
                Ok(true)
            },
        )
    }

    pub fn set_timeline_mode(
        &self,
        target: &InspectorTarget,
        path: &str,
        keyframes: bool,
        enabled: bool,
        current: Value,
        default_expression: &str,
    ) -> Result<(), String> {
        self.set_timeline_mode_with_kind(
            target,
            path,
            TimelineModeChange {
                keyframes,
                enabled,
                current,
                default_expression,
            },
            EditKind::Structural,
            InspectorCommit::Immediate(INSPECTOR_EDIT_COMMIT),
        )
    }

    pub fn set_timeline_mode_with_commit(
        &self,
        target: &InspectorTarget,
        path: &str,
        change: TimelineModeChange<'_>,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.set_timeline_mode_with_kind(target, path, change, EditKind::Structural, commit)
    }

    fn set_timeline_mode_with_kind(
        &self,
        target: &InspectorTarget,
        path: &str,
        change: TimelineModeChange<'_>,
        kind: EditKind,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        let local_time = if change.keyframes && change.enabled {
            let InspectorTarget::Item(address) = target else {
                return Err("keyframes require an item inspector target".to_string());
            };
            let project = self.project.borrow();
            let position = crate::model::player_snapshot(&self.player_state).position;
            project
                .keyframe_time(address, position)
                .ok_or_else(|| "the current item time is not available".to_string())?
        } else {
            Time::ZERO
        };
        self.edit_value_if_changed_with_refresh_and_commit(
            target,
            kind,
            false,
            crate::refresh::audio_path_change(target, path, kind),
            commit,
            |root| {
                let timeline = root.pointer_mut(path).ok_or_else(|| {
                    format!("inspector timeline value is no longer available: {path}")
                })?;
                if change.keyframes {
                    return crate::keyframe_model::set_json_keyframes_enabled(
                        timeline,
                        local_time,
                        change.current,
                        change.enabled,
                    );
                }
                let timeline = timeline.as_object_mut().ok_or_else(|| {
                    format!("inspector timeline value is no longer available: {path}")
                })?;
                match timeline.get_mut("expression") {
                    Some(Value::Object(expression)) => {
                        let current = expression
                            .get("enabled")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        if current == change.enabled {
                            return Ok(false);
                        }
                        expression.insert("enabled".to_string(), Value::Bool(change.enabled));
                    }
                    Some(expression @ Value::Null) if change.enabled => {
                        *expression = serde_json::json!({
                            "id": uuid::Uuid::new_v4(),
                            "enabled": true,
                            "source": change.default_expression,
                        });
                    }
                    Some(Value::Null) => return Ok(false),
                    Some(_) => return Err("inspector timeline expression is invalid".to_string()),
                    None if change.enabled => {
                        timeline.insert(
                            "expression".to_string(),
                            serde_json::json!({
                                "id": uuid::Uuid::new_v4(),
                                "enabled": true,
                                "source": change.default_expression,
                            }),
                        );
                    }
                    None => return Ok(false),
                }
                Ok(true)
            },
        )
    }

    pub fn set_expression_source(
        &self,
        target: &InspectorTarget,
        path: &str,
        source: &str,
    ) -> Result<(), String> {
        self.set_expression_source_with_kind(
            target,
            path,
            source,
            EditKind::Live,
            InspectorCommit::Coalesced(INSPECTOR_EDIT_COMMIT),
        )
    }

    pub fn set_expression_source_with_commit(
        &self,
        target: &InspectorTarget,
        path: &str,
        source: &str,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.set_expression_source_with_kind(target, path, source, EditKind::Live, commit)
    }

    fn set_expression_source_with_kind(
        &self,
        target: &InspectorTarget,
        path: &str,
        source: &str,
        kind: EditKind,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.edit_value_if_changed_with_refresh_and_commit(
            target,
            kind,
            false,
            (kind == EditKind::Live)
                .then(|| crate::refresh::audio_scalar_expression_change(target))
                .flatten(),
            commit,
            |root| {
                let expression = root
                    .pointer_mut(path)
                    .and_then(|timeline| timeline.get_mut("expression"))
                    .and_then(Value::as_object_mut)
                    .ok_or_else(|| "inspector timeline expression is not enabled".to_string())?;
                if expression.get("source").and_then(Value::as_str) == Some(source) {
                    return Ok(false);
                }
                expression.insert("source".to_string(), Value::String(source.to_string()));
                Ok(true)
            },
        )
    }

    pub fn set_timeline_base(
        &self,
        target: &InspectorTarget,
        path: &str,
        replacement: Value,
    ) -> Result<(), String> {
        self.set_timeline_base_with_commit(
            target,
            path,
            replacement,
            InspectorCommit::Coalesced(INSPECTOR_EDIT_COMMIT),
        )
    }

    pub fn set_timeline_base_with_commit(
        &self,
        target: &InspectorTarget,
        path: &str,
        replacement: Value,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.set_timeline_base_with_kind(target, path, replacement, EditKind::Live, commit)
    }

    fn set_timeline_base_with_kind(
        &self,
        target: &InspectorTarget,
        path: &str,
        replacement: Value,
        kind: EditKind,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        let local_time = {
            let project = self.project.borrow();
            let value = target_value(&project, target)
                .ok_or_else(|| "inspector target is no longer available".to_string())?
                .1;
            let keyframed = value
                .pointer(path)
                .and_then(|timeline| timeline.get("base"))
                .and_then(|base| base.get("keyframes"))
                .is_some();
            if keyframed {
                let InspectorTarget::Item(address) = target else {
                    return Err("keyframes require an item inspector target".to_string());
                };
                let position = crate::model::player_snapshot(&self.player_state).position;
                Some((
                    project
                        .keyframe_time(address, position)
                        .ok_or_else(|| "the current item time is not available".to_string())?,
                    target_runtime(&project, &self.player_state, target).frame_step,
                ))
            } else {
                None
            }
        };
        let refresh = matches!(path, "/content/shape")
            .then(|| crate::refresh::target_change(target, None, true));
        self.edit_value_if_changed_with_refresh_and_commit(
            target,
            kind,
            false,
            refresh.or_else(|| crate::refresh::audio_path_change(target, path, kind)),
            commit,
            |root| {
                let base = root
                    .pointer_mut(path)
                    .and_then(|timeline| timeline.get_mut("base"))
                    .and_then(Value::as_object_mut)
                    .ok_or_else(|| {
                        format!("inspector timeline value is no longer available: {path}")
                    })?;
                let Some((local_time, frame_step)) = local_time else {
                    let current = base
                        .get_mut("const")
                        .ok_or_else(|| "inspector timeline constant is invalid".to_string())?;
                    if *current == replacement {
                        return Ok(false);
                    }
                    *current = replacement;
                    return Ok(true);
                };
                let keyframes = base
                    .get_mut("keyframes")
                    .and_then(Value::as_array_mut)
                    .ok_or_else(|| "inspector timeline keyframes are invalid".to_string())?;
                let keyframe_times = keyframes
                    .iter()
                    .map(|keyframe| {
                        keyframe
                            .get("time")
                            .cloned()
                            .ok_or_else(|| "inspector keyframe time is missing".to_string())
                            .and_then(|time| {
                                serde_json::from_value::<Time>(time).map_err(|error| {
                                    format!("inspector keyframe time is invalid: {error}")
                                })
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                if let Some(index) = keyframe_times.iter().position(|keyframe_time| {
                    crate::keyframe_model::same_frame(*keyframe_time, local_time, frame_step)
                }) {
                    let keyframe = &mut keyframes[index];
                    let changed = keyframe.get("value") != Some(&replacement)
                        || keyframe_times[index] != local_time;
                    let keyframe = keyframe
                        .as_object_mut()
                        .ok_or_else(|| "inspector keyframe is invalid".to_string())?;
                    keyframe.insert("value".to_string(), replacement);
                    keyframe.insert("time".to_string(), serialize(&local_time));
                    crate::keyframe_model::sort_json_keyframes(keyframes)?;
                    return Ok(changed);
                }
                keyframes.push(serde_json::json!({
                    "id": uuid::Uuid::new_v4(),
                    "time": local_time,
                    "value": replacement,
                    "interpolation_to_next": Interpolation::default(),
                }));
                crate::keyframe_model::sort_json_keyframes(keyframes)?;
                Ok(true)
            },
        )
    }

    pub fn apply_project_settings(
        &self,
        canvas_size: shrimply_project_document::project::CanvasSize,
        frame_rate: panko_core::Fraction,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        let frame_rate_changed = project.fps != frame_rate;
        let resolution_changed = project.canvas_size != canvas_size;
        if !frame_rate_changed && !resolution_changed {
            return Ok(());
        }
        let mut candidate = project.clone();
        candidate.set_video_settings(canvas_size, frame_rate)?;
        shrimply_project_document::project::commit_edit_checked(&candidate, "project-settings")?;
        *project = candidate;
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                frame_rate: frame_rate_changed.then_some(frame_rate),
                video: true,
                captions: true,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }

    pub fn copy_array_item(
        &self,
        target: &InspectorTarget,
        path: &str,
        index: usize,
        clipboard: &shrimply_property_transfer::SharedClipboard,
    ) -> Result<(), String> {
        if path != "/modifiers" {
            return Err("this inspector list does not support copying".to_string());
        }
        let project = self.project.borrow();
        match target {
            InspectorTarget::Item(address @ ItemAddress::Video { .. }) => {
                let modifier = project
                    .video_item(address)
                    .and_then(|item| item.modifiers.get(index))
                    .ok_or_else(|| "visual modifier is no longer available".to_string())?;
                clipboard.borrow_mut().copy_visual_modifier(modifier);
            }
            InspectorTarget::Item(address @ ItemAddress::Audio { .. }) => {
                let modifier = project
                    .audio_item(address)
                    .and_then(|item| item.modifiers.get(index))
                    .ok_or_else(|| "audio modifier is no longer available".to_string())?;
                clipboard.borrow_mut().copy_audio_modifier(modifier);
            }
            _ => return Err("only audio and visual modifiers can be copied".to_string()),
        }
        Ok(())
    }

    pub fn move_array_item(
        &self,
        target: &InspectorTarget,
        path: &str,
        index: usize,
        offset: isize,
    ) -> Result<(), String> {
        self.edit_array(target, path, |values| {
            let destination = index.checked_add_signed(offset).ok_or_else(|| {
                "inspector array item cannot be moved outside the list".to_string()
            })?;
            if index >= values.len() || destination >= values.len() {
                return Err("inspector array item is no longer available".to_string());
            }
            values.swap(index, destination);
            Ok(())
        })
    }

    pub fn remove_array_item(
        &self,
        target: &InspectorTarget,
        path: &str,
        index: usize,
    ) -> Result<(), String> {
        self.edit_array(target, path, |values| {
            if index >= values.len() {
                return Err("inspector array item is no longer available".to_string());
            }
            values.remove(index);
            Ok(())
        })
    }

    fn edit_array(
        &self,
        target: &InspectorTarget,
        path: &str,
        edit: impl FnOnce(&mut Vec<Value>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.edit_value_if_changed(target, EditKind::Structural, false, |root| {
            let values = root
                .pointer_mut(path)
                .and_then(Value::as_array_mut)
                .ok_or_else(|| "inspector value is not an array".to_string())?;
            edit(values)?;
            Ok(true)
        })
    }

    fn edit_value(
        &self,
        target: &InspectorTarget,
        kind: EditKind,
        affects_duration: bool,
        edit: impl FnOnce(&mut Value) -> Result<(), String>,
    ) -> Result<(), String> {
        self.edit_value_if_changed(target, kind, affects_duration, |value| {
            edit(value)?;
            Ok(true)
        })
    }

    pub(crate) fn edit_value_if_changed(
        &self,
        target: &InspectorTarget,
        kind: EditKind,
        affects_duration: bool,
        edit: impl FnOnce(&mut Value) -> Result<bool, String>,
    ) -> Result<(), String> {
        self.edit_value_if_changed_with_refresh(target, kind, affects_duration, None, edit)
    }

    pub(crate) fn edit_value_if_changed_with_refresh(
        &self,
        target: &InspectorTarget,
        kind: EditKind,
        affects_duration: bool,
        refresh: Option<player_state::ProjectChange>,
        edit: impl FnOnce(&mut Value) -> Result<bool, String>,
    ) -> Result<(), String> {
        self.edit_value_if_changed_with_refresh_and_commit(
            target,
            kind,
            affects_duration,
            refresh,
            default_commit(kind),
            edit,
        )
    }

    pub(crate) fn edit_value_if_changed_with_refresh_and_commit(
        &self,
        target: &InspectorTarget,
        kind: EditKind,
        affects_duration: bool,
        refresh: Option<player_state::ProjectChange>,
        commit: InspectorCommit<'_>,
        edit: impl FnOnce(&mut Value) -> Result<bool, String>,
    ) -> Result<(), String> {
        self.edit_project_if_changed(target,kind,affects_duration,refresh,commit,|project| {
        let mut value = target_value(project, target)
            .ok_or_else(|| "inspector target is no longer available".to_string())?
            .1;
        let original = (kind == EditKind::Asset).then(|| value.clone());
        if !edit(&mut value)? {
            return Ok(false);
        }
        if matches!(
            target,
            InspectorTarget::Item(address)
                if project.video_item(address).is_some_and(|item| matches!(item.content, VideoItemContent::Paint(_)))
        ) {
            crate::paint::bump_serialized_revision(&mut value)?;
        }
        replace_target(project, target, value)?;
        if let Some(original)=original
            && let Err(error) = project.watch_assets()
        {
            replace_target(project, target, original)
                .expect("the previous inspector value must remain valid");
            project
                .watch_assets()
                .expect("restoring the previous inspector assets must succeed");
            return Err(format!("could not refresh edited project assets: {error}"));
        }
        Ok(true)
        })
    }

    pub(crate) fn edit_project_if_changed(
        &self,
        target: &InspectorTarget,
        kind: EditKind,
        affects_duration: bool,
        refresh: Option<player_state::ProjectChange>,
        commit: InspectorCommit<'_>,
        edit: impl FnOnce(&mut Project) -> Result<bool, String>,
    ) -> Result<(), String> {
        if matches!(
            commit,
            InspectorCommit::Coalesced("") | InspectorCommit::Immediate("")
        ) {
            return Err("inspector edit has no commit name".to_string());
        }
        let mut project = self.project.borrow_mut();
        if !edit(&mut project)? {
            return Ok(());
        }
        match commit {
            InspectorCommit::Deferred => {}
            InspectorCommit::Coalesced(name) => {
                shrimply_project_document::project::commit_coalesced_edit(&project, name);
            }
            InspectorCommit::Immediate(name) => {
                shrimply_project_document::project::commit_edit(&project, name);
            }
        }
        let duration = affects_duration.then(|| project.duration());
        let mut change = refresh.unwrap_or_else(|| match kind {
            EditKind::AudioModifierLive => player_state::ProjectChange {
                audio: true,
                audio_waveforms: true,
                live_preview: true,
                ..Default::default()
            },
            EditKind::AudioModifierStructural => player_state::ProjectChange {
                audio: true,
                audio_waveforms: true,
                inspector: true,
                ..Default::default()
            },
            EditKind::Live | EditKind::Structural | EditKind::Asset => {
                crate::refresh::target_change(target, duration, kind != EditKind::Live)
            }
        });
        if affects_duration {
            change.duration = duration;
        }
        if matches!(target, InspectorTarget::Project) && affects_duration {
            change.frame_rate = Some(project.fps);
        }
        drop(project);
        player_state::refresh_project(&self.player_state, change);
        Ok(())
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum EditKind {
    Live,
    Structural,
    Asset,
    AudioModifierLive,
    AudioModifierStructural,
}

pub(crate) fn default_commit(kind: EditKind) -> InspectorCommit<'static> {
    match kind {
        EditKind::Live | EditKind::AudioModifierLive => {
            InspectorCommit::Coalesced(INSPECTOR_EDIT_COMMIT)
        }
        EditKind::Structural | EditKind::Asset | EditKind::AudioModifierStructural => {
            InspectorCommit::Immediate(INSPECTOR_EDIT_COMMIT)
        }
    }
}

fn target_details(
    project: &Project,
    target: &InspectorTarget,
    track: Option<&crate::track::TrackPresentation>,
) -> Vec<InspectorDetail> {
    match target {
        InspectorTarget::Project | InspectorTarget::MediaBin | InspectorTarget::Performance => {
            Vec::new()
        }
        InspectorTarget::Track(_) => track
            .expect("resolved track inspector target must have cached presentation")
            .details(),
        InspectorTarget::Item(address) => {
            let Some(item) = project.item(address) else {
                return Vec::new();
            };
            let (kind, start, end, natural_duration, source_offset, dimensions, file) = match item {
                ItemRef::Comment(item) => ("Comment", item.start, item.end, None, None, None, None),
                ItemRef::Caption(item) => ("Caption", item.start, item.end, None, None, None, None),
                ItemRef::Video(item) => {
                    let natural_duration = if item.is_static_visual_media() || item.is_generated() {
                        None
                    } else {
                        shrimply_project_document::source_events::for_item(
                            item,
                            project.canvas_size,
                        )
                        .map_or(Some(item.source_duration), |events| events.natural_duration)
                    };
                    (
                        video_title(item),
                        item.start,
                        item.end,
                        natural_duration,
                        Some(item.source_time_offset()),
                        (item.source_width > 0 && item.source_height > 0)
                            .then_some((item.source_width, item.source_height)),
                        (!matches!(&item.content, VideoItemContent::FoldedSequence(_)))
                            .then_some(item.file.path()),
                    )
                }
                ItemRef::Audio(item) => (
                    audio_title(item),
                    item.start,
                    item.end,
                    (!matches!(&item.source, AudioSource::Generator(_)))
                        .then_some(item.source_duration),
                    Some(item.time_offset),
                    None,
                    item.uses_file_asset().then_some(item.file.path()),
                ),
            };
            let mut details = vec![
                InspectorDetail {
                    label: "Type",
                    value: kind.to_string(),
                },
                InspectorDetail {
                    label: "Item ID",
                    value: address.item_id().to_string(),
                },
                InspectorDetail {
                    label: "Track ID",
                    value: address.track_id().to_string(),
                },
            ];
            if !address.sequence_path().is_empty() {
                details.push(InspectorDetail {
                    label: "Sequence Path",
                    value: address
                        .sequence_path()
                        .iter()
                        .map(uuid::Uuid::to_string)
                        .collect::<Vec<_>>()
                        .join(" / "),
                });
            }
            if let Some((timeline_start, timeline_end)) = project.projected_item_times(address) {
                details.push(InspectorDetail {
                    label: "Timeline Start",
                    value: shrimply_project_document::time_format::playback_time(timeline_start),
                });
                details.push(InspectorDetail {
                    label: "Timeline End",
                    value: shrimply_project_document::time_format::playback_time(timeline_end),
                });
            }
            details.push(InspectorDetail {
                label: "Local Start",
                value: shrimply_project_document::time_format::playback_time(start),
            });
            details.push(InspectorDetail {
                label: "Local End",
                value: shrimply_project_document::time_format::playback_time(end),
            });
            if let Some(natural_duration) = natural_duration {
                details.push(InspectorDetail {
                    label: "Natural Duration",
                    value: shrimply_project_document::time_format::playback_time(natural_duration),
                });
            }
            details.push(InspectorDetail {
                label: "Timeline Duration",
                value: shrimply_project_document::time_format::playback_time(
                    end.saturating_sub(start),
                ),
            });
            if let Some(source_offset) = source_offset {
                details.push(InspectorDetail {
                    label: "Source Offset",
                    value: shrimply_project_document::time_format::playback_time(source_offset),
                });
            }
            if let Some((width, height)) = dimensions {
                details.push(InspectorDetail {
                    label: "Dimensions",
                    value: format!("{width} × {height}"),
                });
            }
            if let Some(file) = file.filter(|file| !file.as_os_str().is_empty()) {
                details.push(InspectorDetail {
                    label: "File Location",
                    value: file.to_string_lossy().into_owned(),
                });
            }
            details
        }
        InspectorTarget::Transition { .. } => Vec::new(),
    }
}

pub(crate) fn target_runtime(
    project: &Project,
    player: &SharedPlayerState,
    target: &InspectorTarget,
) -> InspectorRuntime {
    let snapshot = crate::model::player_snapshot(player);
    let address = match target {
        InspectorTarget::Item(address) | InspectorTarget::Transition { item: address, .. } => {
            Some(address)
        }
        InspectorTarget::Project
        | InspectorTarget::MediaBin
        | InspectorTarget::Performance
        | InspectorTarget::Track(_) => None,
    };
    let local_time = address.and_then(|address| {
        let sequence_time =
            project.timeline_time_to_sequence(&address.track(), snapshot.position)?;
        match project.item(address)? {
            ItemRef::Video(item) => {
                shrimply_project_document::project::generated_item_time(item, sequence_time)
            }
            ItemRef::Audio(item) => Some(sequence_time.saturating_sub(item.start)),
            ItemRef::Comment(item) => Some(sequence_time.saturating_sub(item.start)),
            ItemRef::Caption(item) => Some(sequence_time.saturating_sub(item.start)),
        }
    });
    let keyframe_range =
        address.and_then(|address| crate::target::keyframe_range(project, address));
    let duration = keyframe_range.map(|(start, end)| end.saturating_sub(start));
    let frame_step = crate::keyframe_model::project_frame_step(project, address);
    let keyframe_playhead =
        address.and_then(|address| project.keyframe_time(address, snapshot.position));
    InspectorRuntime {
        position: snapshot.position,
        local_time,
        duration,
        keyframe_range,
        frame_step,
        keyframe_playhead,
        frame_rate: snapshot.frame_rate,
    }
}

pub(crate) fn video_title(item: &shrimply_project_document::project::VideoItem) -> &'static str {
    if item.video_generation.is_some() {
        return "Video Generation";
    }
    match &item.content {
        VideoItemContent::Text(_) => "Text",
        VideoItemContent::Shape(_) => "Shape",
        VideoItemContent::Paint(_) => "Paint",
        VideoItemContent::Background(_) => "Background",
        VideoItemContent::Media => "Video",
        VideoItemContent::Image => "Image",
        VideoItemContent::Gif => "GIF",
        VideoItemContent::AnimatedImage => "Animated image",
        VideoItemContent::Svg => "SVG",
        VideoItemContent::Pdf(_) => "PDF",
        VideoItemContent::Manim(_) => "Manim",
        VideoItemContent::Ebi(_) => "Ebi",
        VideoItemContent::Blender(_) => "Blender",
        VideoItemContent::LayeredImage(_) => "Layered Image",
        VideoItemContent::Obj(_) => "OBJ",
        VideoItemContent::Gaussian(_) => "3D Gaussian Splat",
        VideoItemContent::FoldedSequence(_) => "Folded Sequence",
        VideoItemContent::Live(_) => "Live Video",
    }
}

/// Transaction guards need identity only. In particular, don't serialize the
/// whole video clip for every pointer sample.
pub(crate) fn target_exists(project: &Project, target: &InspectorTarget) -> bool {
    match target {
        InspectorTarget::Item(address) => project.item(address).is_some(),
        _ => target_value(project, target).is_some(),
    }
}

pub(crate) fn target_value(project: &Project, target: &InspectorTarget) -> Option<(String, Value)> {
    use shrimply_editing_api::inspector::{InspectorDocument, ProjectTarget};
    match target {
        InspectorTarget::Project => {
            Some(("Project".to_string(), ProjectTarget.read(project).ok()?))
        }
        InspectorTarget::MediaBin => Some(("Media Bin".to_owned(), Value::Null)),
        InspectorTarget::Performance => Some(("Performance".to_owned(), Value::Null)),
        InspectorTarget::Item(address) => {
            let item = project.item(address)?;
            let title = match &item {
                ItemRef::Comment(_) => "Comment",
                ItemRef::Caption(_) => "Caption",
                ItemRef::Video(item) => video_title(item),
                ItemRef::Audio(item) => audio_title(item),
            };
            Some((title.to_string(), address.read(project).ok()?))
        }
        InspectorTarget::Transition { item, side } => {
            let (title, value) = match project.item(item)? {
                ItemRef::Video(item) => {
                    if *side == TransitionSide::Outro
                        && let Some(transition) = item.transitions.to_next.as_ref()
                    {
                        ("Transition", serialize(transition))
                    } else {
                        (
                            match side {
                                TransitionSide::Intro => "Intro",
                                TransitionSide::Outro => "Outro",
                            },
                            serialize(match side {
                                TransitionSide::Intro => item.transitions.intro.as_ref()?,
                                TransitionSide::Outro => item.transitions.outro.as_ref()?,
                            }),
                        )
                    }
                }
                ItemRef::Audio(item) => {
                    if *side == TransitionSide::Outro
                        && let Some(transition) = item.transitions.to_next.as_ref()
                    {
                        ("Transition", serialize(transition))
                    } else {
                        (
                            match side {
                                TransitionSide::Intro => "Intro",
                                TransitionSide::Outro => "Outro",
                            },
                            serialize(match side {
                                TransitionSide::Intro => item.transitions.intro.as_ref()?,
                                TransitionSide::Outro => item.transitions.outro.as_ref()?,
                            }),
                        )
                    }
                }
                ItemRef::Comment(_) => return None,
                ItemRef::Caption(_) => return None,
            };
            Some((title.to_string(), value))
        }
        InspectorTarget::Track(address) => {
            let title = match project.track(address)? {
                TrackRef::Comment(_) => "Comment Track",
                TrackRef::Caption(_) => "Caption Track",
                TrackRef::Video(_) => "Video Track",
                TrackRef::Audio(_) => "Audio Track",
            };
            Some((title.to_string(), address.read(project).ok()?))
        }
    }
}

pub(crate) fn replace_target(
    project: &mut Project,
    target: &InspectorTarget,
    value: Value,
) -> Result<(), String> {
    use shrimply_editing_api::inspector::{InspectorDocument, ProjectTarget};
    match target {
        InspectorTarget::MediaBin | InspectorTarget::Performance => {
            return Err("the inspector view has no editable timeline target".into());
        }
        InspectorTarget::Project => ProjectTarget.replace(project, value)?,
        InspectorTarget::Item(address) => address.replace(project, value)?,
        InspectorTarget::Transition { item, side } => match project
            .item_mut(item)
            .ok_or_else(|| "inspector transition is no longer available".to_string())?
        {
            ItemMut::Video(item) => {
                if *side == TransitionSide::Outro && item.transitions.to_next.is_some() {
                    item.transitions.to_next = Some(deserialize(value)?);
                } else {
                    *match side {
                        TransitionSide::Intro => &mut item.transitions.intro,
                        TransitionSide::Outro => &mut item.transitions.outro,
                    } = Some(deserialize(value)?);
                }
            }
            ItemMut::Audio(item) => {
                if *side == TransitionSide::Outro && item.transitions.to_next.is_some() {
                    item.transitions.to_next = Some(Box::new(deserialize(value)?));
                } else {
                    *match side {
                        TransitionSide::Intro => &mut item.transitions.intro,
                        TransitionSide::Outro => &mut item.transitions.outro,
                    } = Some(deserialize(value)?);
                }
            }
            ItemMut::Comment(_) => {
                return Err("comments do not have inspector transitions".to_string());
            }
            ItemMut::Caption(_) => {
                return Err("captions do not have inspector transitions".to_string());
            }
        },
        InspectorTarget::Track(address) => address.replace(project, value)?,
    }
    Ok(())
}

fn serialize(value: &impl Serialize) -> Value {
    serde_json::to_value(value).expect("inspector target must serialize")
}

fn deserialize<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| format!("invalid inspector value: {error}"))
}

fn vector_keys(values: &Map<String, Value>) -> Option<Vec<&'static str>> {
    if ["r", "g", "b", "a"]
        .iter()
        .all(|key| values.get(*key).is_some_and(Value::is_number))
    {
        Some(vec!["r", "g", "b", "a"])
    } else if ["x", "y", "z"]
        .iter()
        .all(|key| values.get(*key).is_some_and(Value::is_number))
    {
        Some(vec!["x", "y", "z"])
    } else if ["x", "y"]
        .iter()
        .all(|key| values.get(*key).is_some_and(Value::is_number))
    {
        Some(vec!["x", "y"])
    } else {
        None
    }
}

pub(crate) fn parsed_value(current: &Value, text: &str) -> Result<Value, String> {
    match current {
        Value::Bool(_) => text
            .parse()
            .map(Value::Bool)
            .map_err(|_| "boolean inspector values must be true or false".to_string()),
        Value::Number(_) => text
            .parse::<Number>()
            .map(Value::Number)
            .map_err(|_| format!("invalid numeric inspector value: {text}")),
        Value::String(_) => Ok(Value::String(text.to_string())),
        Value::Null => Ok(if text.is_empty() {
            Value::Null
        } else {
            Value::String(text.to_string())
        }),
        Value::Array(_) | Value::Object(_) => {
            Err("compound inspector values must be edited as JSON".to_string())
        }
    }
}

fn editable_path(path: &str) -> bool {
    !path
        .rsplit('/')
        .next()
        .is_some_and(|name| matches!(name, "id" | "format_version" | "target_item_id"))
}

fn structural_path(path: &str) -> bool {
    path.rsplit('/').next().is_some_and(|name| {
        matches!(
            name,
            "kind"
                | "shape"
                | "model"
                | "enabled"
                | "beat_detection"
                | "track_id"
                | "speed_method"
                | "repeat_strategy"
                | "waveform"
                | "effect_evolve_seed"
                | "keyframes"
                | "expression"
                | "preserve_formants"
                | "engine"
                | "mode"
        )
    })
}

fn asset_path(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|name| matches!(name, "file" | "image_path" | "environment_file"))
}

pub(crate) fn duration_path(path: &str) -> bool {
    path.rsplit('/').next().is_some_and(|name| {
        matches!(
            name,
            "start" | "end" | "duration" | "playback_speed" | "fps" | "canvas_size"
        )
    })
}
