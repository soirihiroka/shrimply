use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Number, Value};
use shrimply_editor_state::player_state::{self, SharedPlayerState};
use shrimply_preview_provider_nori::PreviewTarget;
use shrimply_project_document::project::{
    AudioSource, Interpolation, ItemAddress, ItemMut, ItemRef, Project, TagEdit, Time,
    TransitionSide, VideoItemContent, VideoStabilizationMethod, edit_tags,
};
use shrimply_timeline_edit::selection_state::SharedSelectionState;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use crate::audio_modifiers::audio_title;
use crate::target::InspectorTarget;

mod audio;
pub(crate) use audio::ModifierOp;

pub(crate) fn player_snapshot(player: &SharedPlayerState) -> player_state::Snapshot {
    player_state::snapshot(player)
}

pub(crate) const INSPECTOR_EDIT_COMMIT: &str = "inspector-edit";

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

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ModifierChoice {
    pub key: String,
    pub label: &'static str,
    pub search_text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InspectorExpressionOutput<T = f32> {
    pub value: T,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum InspectorCommit<'a> {
    Deferred,
    Coalesced(&'a str),
    Immediate(&'a str),
}

pub(crate) struct AudioModifierKeyframeMove {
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
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) cache_transitions: Rc<RefCell<crate::audio_cache::ActiveCaches>>,
    pub(crate) analysis_backend: InspectorAnalysisBackend,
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
    pub(crate) visual_sources: Rc<RefCell<crate::video::source_images::Sources>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) bin_imports: Rc<RefCell<crate::project::BinImports>>,
    pub(crate) project_settings:
        Rc<RefCell<Option<shrimply_components_core::project_settings::ProjectSettings>>>,
    pub(crate) ebi_reflection: Rc<RefCell<crate::ebi_parameters::Tracker>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) last_process_revision: Rc<std::cell::Cell<u64>>,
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
            #[cfg(not(target_arch = "wasm32"))]
            cache_transitions: Rc::new(RefCell::new(Default::default())),
            analysis_backend: InspectorAnalysisBackend::default(),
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
            visual_sources: Rc::new(RefCell::new(Default::default())),
            #[cfg(not(target_arch = "wasm32"))]
            bin_imports: Rc::default(),
            project_settings: Rc::new(RefCell::new(None)),
            ebi_reflection: Rc::new(RefCell::new(Default::default())),
            #[cfg(not(target_arch = "wasm32"))]
            last_process_revision: Rc::new(std::cell::Cell::new(0)),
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

    #[cfg(target_arch = "wasm32")]
    pub fn with_audio_sampler(
        mut self,
        sampler: impl Fn(&Project, Time) -> shrimply_project_evaluation::FrameAudioAnalysis + 'static,
    ) -> Self {
        self.audio_sampler = Some(Rc::new(sampler));
        self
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

    pub fn set_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
    ) -> Result<(), String> {
        if path == "/enabled"
            && let InspectorTarget::Track(address) = target
        {
            let enabled = text
                .parse::<bool>()
                .map_err(|_| format!("invalid track enabled state: {text}"))?;
            return self.set_track_enabled(address, enabled);
        }
        if path == "/stabilization_method"
            && matches!(target, InspectorTarget::Item(ItemAddress::Video { .. }))
        {
            #[cfg(target_arch = "wasm32")]
            return Err("Video stabilization requires the native renderer".into());
            #[cfg(not(target_arch = "wasm32"))]
            return self.set_video_stabilization_method(target, text);
        }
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
            return self.edit_video_item(target, "video-stream", true, |item| {
                if item.track_id == track_id {
                    return Ok(false);
                }
                item.track_id = track_id;
                if item.alpha_mask_video == Some(track_id) {
                    item.alpha_mask_video = None;
                }
                Ok(true)
            });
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

    pub fn edit_project_tag(&self, edit: TagEdit<'_>) {
        let mut project = self.project.borrow_mut();
        let tags = edit_tags(&project.tags, edit);
        if project.tags == tags {
            return;
        }
        project.tags = tags;
        shrimply_project_document::project::commit_edit(&project, "project-tags");
        drop(project);
        player_state::refresh_project(&self.player_state, player_state::ProjectChange::default());
    }

    pub fn set_value(
        &self,
        target: &InspectorTarget,
        path: &str,
        replacement: Value,
    ) -> Result<(), String> {
        self.replace_value_with_commit(
            target,
            EditKind::Structural,
            path,
            replacement,
            crate::refresh::audio_path_change(target, path, EditKind::Structural),
            default_commit(EditKind::Structural),
        )
    }

    pub fn set_values(
        &self,
        target: &InspectorTarget,
        replacements: &[(String, Value)],
    ) -> Result<(), String> {
        self.edit_value_if_changed_with_refresh(
            target,
            EditKind::Structural,
            replacements.iter().any(|(path, _)| duration_path(path)),
            crate::refresh::audio_paths_change(
                target,
                replacements.iter().map(|(path, _)| path.as_str()),
                EditKind::Structural,
            ),
            |root| {
                let mut changed = false;
                for (path, replacement) in replacements {
                    changed |= shrimply_editing_api::inspector::replace_field(
                        root,
                        path,
                        replacement.clone(),
                    )?;
                }
                Ok(changed)
            },
        )
    }

    pub(crate) fn set_live_keyframe_graph_value_with_commit(
        &self,
        target: &InspectorTarget,
        path: &str,
        replacement: Value,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.replace_value_with_commit(
            target,
            EditKind::Live,
            path,
            replacement,
            crate::refresh::audio_scalar_graph_change(target),
            commit,
        )
    }

    pub(crate) fn set_optional_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: Option<&str>,
    ) -> Result<(), String> {
        if path == "/language"
            && let InspectorTarget::Track(address) = target
        {
            self.set_caption_track_language(address, value)
        } else {
            self.set_value(
                target,
                path,
                value.map_or(Value::Null, |v| Value::String(v.to_string())),
            )
        }
    }

    pub(crate) fn set_optional_number_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        value: Option<&str>,
    ) -> Result<(), String> {
        if path == "/alpha_mask_video"
            && matches!(target, InspectorTarget::Item(ItemAddress::Video { .. }))
        {
            let stream = value
                .map(|v| {
                    v.parse::<u32>()
                        .map_err(|_| format!("invalid video alpha-mask stream: {v}"))
                })
                .transpose()?;
            return self.edit_video_item(target, "video-alpha-mask-stream", true, |item| {
                if stream == Some(item.track_id) {
                    return Err("alpha-mask stream must differ from the video stream".into());
                }
                if item.alpha_mask_video == stream {
                    return Ok(false);
                }
                item.alpha_mask_video = stream;
                Ok(true)
            });
        }
        let value = value
            .map(|v| {
                v.parse::<u64>()
                    .map(Number::from)
                    .map(Value::Number)
                    .map_err(|_| format!("invalid numeric inspector value: {v}"))
            })
            .transpose()?
            .unwrap_or(Value::Null);
        self.set_value(target, path, value)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn set_video_stabilization_method(
        &self,
        target: &InspectorTarget,
        text: &str,
    ) -> Result<(), String> {
        let method: VideoStabilizationMethod =
            serde_json::from_value(Value::String(text.to_string()))
                .map_err(|error| format!("invalid inspector value: {error}"))?;
        self.edit_video_item(target, "video-stabilization-method", true, |item| {
            if item.stabilization_method() == method {
                return Ok(false);
            }
            shrimply_visual_core::stabilization::cancel(item);
            item.stabilize_video = !matches!(method, VideoStabilizationMethod::Off);
            item.stabilization_method = method;
            if item.stabilize_video {
                shrimply_visual_core::stabilization::request(item);
            }
            Ok(true)
        })
    }

    pub(crate) fn edit_video_item(
        &self,
        target: &InspectorTarget,
        commit: &str,
        inspector: bool,
        edit: impl FnOnce(&mut shrimply_project_document::project::VideoItem) -> Result<bool, String>,
    ) -> Result<(), String> {
        let address = crate::timeline::video_item_address(target)?;
        self.edit_project_if_changed(
            target,
            EditKind::Structural,
            false,
            Some(player_state::ProjectChange {
                video: true,
                inspector,
                ..Default::default()
            }),
            InspectorCommit::Immediate(commit),
            |project| {
                let item = project
                    .video_item_mut(address)
                    .ok_or("video item is no longer available")?;
                edit(item)
            },
        )
    }

    pub fn finish_live_edit(&self) {
        shrimply_project_document::project::finish_coalesced_edit();
    }

    pub fn finish_live_inspector_edit(&self, target: &InspectorTarget) -> Result<(), String> {
        if !target_exists(&self.project.borrow(), target) {
            return Err("inspector target is no longer available".to_string());
        }
        shrimply_project_document::project::finish_coalesced_edit();
        player_state::refresh_project(
            &self.player_state,
            player_state::ProjectChange {
                inspector: true,
                ..Default::default()
            },
        );
        Ok(())
    }

    pub(crate) fn replace_value_with_commit(
        &self,
        target: &InspectorTarget,
        kind: EditKind,
        path: &str,
        replacement: Value,
        refresh: Option<player_state::ProjectChange>,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.edit_value_if_changed_with_refresh_and_commit(
            target,
            kind,
            duration_path(path),
            refresh,
            commit,
            |value| shrimply_editing_api::inspector::replace_field(value, path, replacement),
        )
    }

    pub(crate) fn set_field_with_kind(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
        kind: EditKind,
    ) -> Result<(), String> {
        self.set_field_with_commit(target, path, text, kind, default_commit(kind))
    }

    pub(crate) fn set_field_with_commit(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
        kind: EditKind,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.edit_value_if_changed_with_refresh_and_commit(
            target,
            kind,
            duration_path(path),
            crate::refresh::audio_path_change(target, path, kind),
            commit,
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

    pub(crate) fn commit_target_edit(
        &self,
        target: &InspectorTarget,
        commit_name: &str,
    ) -> Result<(), String> {
        if commit_name.is_empty() {
            return Err("inspector edit has no commit name".to_string());
        }
        let project = self.project.borrow();
        if !target_exists(&project, target) {
            return Err("inspector target is no longer available".to_string());
        }
        shrimply_project_document::project::commit_edit(&project, commit_name);
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            crate::refresh::target_change(target, None, true),
        );
        Ok(())
    }

    pub(crate) fn set_components_with_commit(
        &self,
        target: &InspectorTarget,
        path: &str,
        components: &[(usize, String)],
        kind: EditKind,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.edit_value_if_changed_with_refresh_and_commit(
            target,
            kind,
            false,
            None,
            commit,
            |value| {
                let current = value
                    .pointer_mut(path)
                    .ok_or_else(|| format!("inspector field is no longer available: {path}"))?;
                let mut changed = false;
                for (component, text) in components {
                    let next = text
                        .parse::<Number>()
                        .map(Value::Number)
                        .map_err(|_| format!("invalid numeric inspector value: {text}"))?;
                    let slot = match current {
                        Value::Array(values) => values.get_mut(*component).ok_or_else(|| {
                            "inspector component is no longer available".to_string()
                        })?,
                        Value::Object(values) => {
                            let keys = vector_keys(values).ok_or_else(|| {
                                "inspector value is not a vector or color".to_string()
                            })?;
                            values
                                .get_mut(*keys.get(*component).ok_or_else(|| {
                                    "inspector component is no longer available".to_string()
                                })?)
                                .expect("inspector component key must exist")
                        }
                        _ => return Err("inspector value is not a vector or color".to_string()),
                    };
                    if *slot != next {
                        *slot = next;
                        changed = true;
                    }
                }
                Ok(changed)
            },
        )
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

    pub(crate) fn set_expression_enabled(
        &self,
        target: &InspectorTarget,
        path: &str,
        enabled: bool,
        default_expression: &str,
        kind: EditKind,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.edit_value_if_changed_with_refresh_and_commit(
            target,
            kind,
            false,
            crate::refresh::audio_path_change(target, path, kind),
            commit,
            |root| {
                let timeline = root
                    .pointer_mut(path)
                    .and_then(Value::as_object_mut)
                    .ok_or_else(|| {
                        format!("inspector timeline value is no longer available: {path}")
                    })?;
                match timeline.get_mut("expression") {
                    Some(Value::Object(expression)) => {
                        if expression.get("enabled").and_then(Value::as_bool) == Some(enabled) {
                            return Ok(false);
                        }
                        expression.insert("enabled".to_string(), Value::Bool(enabled));
                    }
                    Some(Value::Null) | None if enabled => {
                        timeline.insert(
                            "expression".to_string(),
                            serde_json::json!({
                                "id": uuid::Uuid::new_v4(),
                                "enabled": true,
                                "source": default_expression,
                            }),
                        );
                    }
                    Some(Value::Null) | None => return Ok(false),
                    Some(_) => return Err("inspector timeline expression is invalid".to_string()),
                }
                Ok(true)
            },
        )
    }

    pub(crate) fn set_expression_source(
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

    pub fn set_timeline_base_with_commit(
        &self,
        target: &InspectorTarget,
        path: &str,
        replacement: Value,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        let kind = EditKind::Live;
        let local_time = {
            let project = self.project.borrow();
            let value = target_value(&project, target)
                .ok_or_else(|| "inspector target is no longer available".to_string())?;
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
                        .ok_or("inspector timeline constant is invalid")?;
                    if *current == replacement {
                        return Ok(false);
                    }
                    *current = replacement;
                    return Ok(true);
                };
                let keyframes = base
                    .get_mut("keyframes")
                    .and_then(Value::as_array_mut)
                    .ok_or("inspector timeline keyframes are invalid")?;
                let mut found = None;
                for (i, kf) in keyframes.iter().enumerate() {
                    let t: Time = serde_json::from_value(
                        kf.get("time")
                            .cloned()
                            .ok_or("inspector keyframe time is missing")?,
                    )
                    .map_err(|e| format!("inspector keyframe time is invalid: {e}"))?;
                    if crate::keyframe_model::same_frame(t, local_time, frame_step) {
                        found = Some((i, t));
                        break;
                    }
                }
                if let Some((i, old_time)) = found {
                    let kf = keyframes[i]
                        .as_object_mut()
                        .ok_or("inspector keyframe is invalid")?;
                    let changed = kf.get("value") != Some(&replacement) || old_time != local_time;
                    kf.insert("value".into(), replacement);
                    kf.insert("time".into(), serialize(&local_time));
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
            .ok_or_else(|| "inspector target is no longer available".to_string())?;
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
        commit_project(&project, commit);
        let duration = affects_duration.then(|| project.duration());
        let mut change = refresh.unwrap_or_else(|| {
            crate::refresh::target_change(target, duration, kind != EditKind::Live)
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
}

pub(crate) fn default_commit(kind: EditKind) -> InspectorCommit<'static> {
    match kind {
        EditKind::Live => InspectorCommit::Coalesced(INSPECTOR_EDIT_COMMIT),
        EditKind::Structural | EditKind::Asset => InspectorCommit::Immediate(INSPECTOR_EDIT_COMMIT),
    }
}

pub(crate) fn target_details(project: &Project, target: &InspectorTarget) -> Vec<InspectorDetail> {
    match target {
        InspectorTarget::Project | InspectorTarget::MediaBin | InspectorTarget::Performance => {
            Vec::new()
        }
        InspectorTarget::Track(address) => crate::track::details(project, address),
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
            let fmt = shrimply_project_document::time_format::playback_time;
            let mut details = Vec::new();
            let mut push = |label, value| details.push(InspectorDetail { label, value });
            push("Type", kind.to_string());
            push("Item ID", address.item_id().to_string());
            push("Track ID", address.track_id().to_string());
            if !address.sequence_path().is_empty() {
                push(
                    "Sequence Path",
                    address
                        .sequence_path()
                        .iter()
                        .map(uuid::Uuid::to_string)
                        .collect::<Vec<_>>()
                        .join(" / "),
                );
            }
            if let Some((timeline_start, timeline_end)) = project.projected_item_times(address) {
                push("Timeline Start", fmt(timeline_start));
                push("Timeline End", fmt(timeline_end));
            }
            push("Local Start", fmt(start));
            push("Local End", fmt(end));
            if let Some(natural_duration) = natural_duration {
                push("Natural Duration", fmt(natural_duration));
            }
            push("Timeline Duration", fmt(end.saturating_sub(start)));
            if let Some(source_offset) = source_offset {
                push("Source Offset", fmt(source_offset));
            }
            if let Some((width, height)) = dimensions {
                push("Dimensions", format!("{width} × {height}"));
            }
            if let Some(file) = file.filter(|file| !file.as_os_str().is_empty()) {
                push("File Location", file.to_string_lossy().into_owned());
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

pub(crate) fn target_value(project: &Project, target: &InspectorTarget) -> Option<Value> {
    use shrimply_editing_api::inspector::{InspectorDocument, ProjectTarget};
    match target {
        InspectorTarget::Project => ProjectTarget.read(project).ok(),
        InspectorTarget::MediaBin | InspectorTarget::Performance => Some(Value::Null),
        InspectorTarget::Item(address) => address.read(project).ok(),
        InspectorTarget::Track(address) => address.read(project).ok(),
        InspectorTarget::Transition { item, side } => {
            fn entry<T: Serialize, C: Serialize>(
                side: TransitionSide,
                intro: Option<&T>,
                outro: Option<&T>,
                to_next: Option<&C>,
            ) -> Option<Value> {
                if side == TransitionSide::Outro
                    && let Some(t) = to_next
                {
                    return Some(serialize(t));
                }
                match side {
                    TransitionSide::Intro => Some(serialize(intro?)),
                    TransitionSide::Outro => Some(serialize(outro?)),
                }
            }
            match project.item(item)? {
                ItemRef::Video(item) => entry(
                    *side,
                    item.transitions.intro.as_ref(),
                    item.transitions.outro.as_ref(),
                    item.transitions.to_next.as_ref(),
                ),
                ItemRef::Audio(item) => entry(
                    *side,
                    item.transitions.intro.as_ref(),
                    item.transitions.outro.as_ref(),
                    item.transitions.to_next.as_deref(),
                ),
                ItemRef::Comment(_) | ItemRef::Caption(_) => None,
            }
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
        InspectorTarget::Transition { item, side } => {
            fn set<T: DeserializeOwned, C: DeserializeOwned>(
                side: TransitionSide,
                intro: &mut Option<T>,
                outro: &mut Option<T>,
                to_next: &mut Option<C>,
                value: Value,
            ) -> Result<(), String> {
                if side == TransitionSide::Outro && to_next.is_some() {
                    *to_next = Some(deserialize(value)?);
                } else {
                    *match side {
                        TransitionSide::Intro => intro,
                        TransitionSide::Outro => outro,
                    } = Some(deserialize(value)?);
                }
                Ok(())
            }
            match project
                .item_mut(item)
                .ok_or("inspector transition is no longer available")?
            {
                ItemMut::Video(item) => set(
                    *side,
                    &mut item.transitions.intro,
                    &mut item.transitions.outro,
                    &mut item.transitions.to_next,
                    value,
                )?,
                ItemMut::Audio(item) => set(
                    *side,
                    &mut item.transitions.intro,
                    &mut item.transitions.outro,
                    &mut item.transitions.to_next,
                    value,
                )?,
                ItemMut::Comment(_) => {
                    return Err("comments do not have inspector transitions".into());
                }
                ItemMut::Caption(_) => {
                    return Err("captions do not have inspector transitions".into());
                }
            }
        }
        InspectorTarget::Track(address) => address.replace(project, value)?,
    }
    Ok(())
}

pub(crate) fn commit_project(project: &Project, commit: InspectorCommit<'_>) {
    match commit {
        InspectorCommit::Deferred => {}
        InspectorCommit::Coalesced(name) => {
            shrimply_project_document::project::commit_coalesced_edit(project, name);
        }
        InspectorCommit::Immediate(name) => {
            shrimply_project_document::project::commit_edit(project, name);
        }
    }
}

fn serialize(value: &impl Serialize) -> Value {
    serde_json::to_value(value).expect("inspector target must serialize")
}

fn deserialize<T: DeserializeOwned>(value: Value) -> Result<T, String> {
    serde_json::from_value(value).map_err(|error| format!("invalid inspector value: {error}"))
}

fn vector_keys(values: &Map<String, Value>) -> Option<&'static [&'static str]> {
    const SETS: &[&[&str]] = &[&["r", "g", "b", "a"], &["x", "y", "z"], &["x", "y"]];
    SETS.iter().copied().find(|keys| {
        keys.iter()
            .all(|k| values.get(*k).is_some_and(Value::is_number))
    })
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
