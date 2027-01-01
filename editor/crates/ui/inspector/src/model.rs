use serde::de::DeserializeOwned;
use serde_json::{Map, Number, Value};
use shrimply_editor_state::playback_state::{self, ProjectChange, SharedPlaybackState};
use shrimply_preview_provider::PreviewTarget;
#[cfg(not(target_arch = "wasm32"))]
use shrimply_project_document::project::VideoStabilizationMethod;
use shrimply_project_document::project::{
    AudioSource, Interpolation, ItemAddress, ItemMut, ItemRef, Project, TagEdit, Time,
    TransitionSide, VideoItemContent, edit_tags,
};
use shrimply_timeline_edit::selection_state::SharedSelectionState;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use crate::{audio_modifiers::audio_title, target::InspectorTarget};

mod audio;
pub(crate) use audio::ModifierOp;
pub use audio::ParametricEqBandEdit;

pub(crate) fn player_snapshot(player: &SharedPlaybackState) -> playback_state::Snapshot {
    playback_state::snapshot(player)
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

pub use shrimply_project_evaluation::ExpressionOutcome as InspectorExpressionOutput;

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

pub type CameraAnalysis = fn(Project, ItemAddress, shrimply_3dgs::TrackingCameraSource, String);
#[cfg(not(target_arch = "wasm32"))]
pub type TransparentFillAnalysis =
    fn(
        Project,
        &ItemAddress,
        uuid::Uuid,
    ) -> Result<shrimply_visual::transparent_fill::analysis::RunId, String>;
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
            .camera(shrimply_compositor::analysis::camera)
            .transparent_fill(shrimply_compositor::analysis::transparent_fill)
            .visual_cache_images(shrimply_compositor::modifier_cache::bake)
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
        (self.visual_cache, self.visual_cache_images) = (Some(bake), false);
        self
    }

    pub fn visual_cache_images(mut self, bake: VisualCacheBake) -> Self {
        (self.visual_cache, self.visual_cache_images) = (Some(bake), true);
        self
    }
}

#[cfg(target_arch = "wasm32")]
type BrowserSampler = dyn Fn(&Project, Time) -> shrimply_project_evaluation::FrameAudioAnalysis;

#[derive(Clone)]
pub struct InspectorController {
    pub(crate) project: Rc<RefCell<Project>>,
    pub(crate) playback_state: SharedPlaybackState,
    pub(crate) selection_state: SharedSelectionState,
    fixed_target: Option<InspectorTarget>,
    pub(crate) app_settings: Option<shrimply_editor_state::app_settings::SharedSettings>,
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
    pub(crate) camera_models:
        Rc<RefCell<crate::model_catalog::ModelCatalog<crate::camera_source::TrackingModelEntry>>>,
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
        Rc<RefCell<Option<shrimply_nori_components::project_settings::ProjectSettings>>>,
    pub(crate) ebi_reflection: Rc<RefCell<crate::ebi_parameters::Tracker>>,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) last_process_revision: Rc<std::cell::Cell<u64>>,
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) struct CachedTransparentFillStatus {
    pub(crate) revision: u64,
    pub(crate) prepared: shrimply_visual::transparent_fill::analysis::PreparedStatus,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct AnalysisTransitionKey {
    pub(crate) item: ItemAddress,
    pub(crate) modifier_id: uuid::Uuid,
}

impl InspectorController {
    pub fn new(
        project: Rc<RefCell<Project>>,
        playback_state: SharedPlaybackState,
        selection_state: SharedSelectionState,
    ) -> Self {
        let media_metadata: Rc<RefCell<crate::info::metadata::Metadata>> = Rc::default();
        let metadata = Rc::downgrade(&media_metadata);
        let alive = metadata.clone();
        playback_state::connect_while_alive_named(
            &playback_state,
            "inspect reconnected remote media",
            move || alive.strong_count() != 0,
            move |event| {
                if matches!(event, playback_state::PlaybackEvent::Project(c) if c.remote_media_reconnected)
                    && let Some(m) = metadata.upgrade()
                {
                    m.borrow_mut().remote_reconnected();
                }
            },
        );
        Self {
            project,
            playback_state,
            selection_state,
            fixed_target: None,
            app_settings: None,
            #[cfg(not(target_arch = "wasm32"))]
            project_fonts: Rc::default(),
            property_clipboard: shrimply_property_transfer::new_clipboard(),
            keyframe_clipboard: Rc::default(),
            expression_cache: Rc::default(),
            #[cfg(not(target_arch = "wasm32"))]
            audio_sampler: Rc::new(RefCell::new(
                shrimply_audio_engine::streaming::FrameAudioSampler::preview(
                    shrimply_audio_engine::streaming::EXPRESSION_SAMPLE_RATE_HZ,
                ),
            )),
            #[cfg(target_arch = "wasm32")]
            audio_sampler: None,
            analysis_transitions: Rc::default(),
            #[cfg(not(target_arch = "wasm32"))]
            transparent_fill_statuses: Rc::default(),
            #[cfg(not(target_arch = "wasm32"))]
            cache_transitions: Rc::default(),
            analysis_backend: InspectorAnalysisBackend::default(),
            beat_detection_loading: Rc::default(),
            camera_analysis_transitions: Rc::default(),
            #[cfg(not(target_arch = "wasm32"))]
            sam2_analysis_transitions: Rc::default(),
            #[cfg(not(target_arch = "wasm32"))]
            camera_models: Rc::default(),
            voice_models: Rc::default(),
            tts_runtime: Rc::default(),
            #[cfg(not(target_arch = "wasm32"))]
            video_generation_runtime: Rc::default(),
            media_metadata,
            #[cfg(not(target_arch = "wasm32"))]
            visual_sources: Rc::default(),
            #[cfg(not(target_arch = "wasm32"))]
            bin_imports: Rc::default(),
            project_settings: Rc::default(),
            ebi_reflection: Rc::default(),
            #[cfg(not(target_arch = "wasm32"))]
            last_process_revision: Rc::default(),
        }
    }

    pub(crate) fn refresh(&self, change: ProjectChange) {
        playback_state::refresh_project(&self.playback_state, change);
    }

    pub(crate) fn refresh_inspector(&self) {
        self.refresh(ProjectChange {
            inspector: true,
            ..Default::default()
        });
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

    pub fn with_settings(
        mut self,
        app_settings: shrimply_editor_state::app_settings::SharedSettings,
    ) -> Self {
        self.app_settings = Some(app_settings);
        self
    }

    pub fn app_settings(&self) -> &shrimply_editor_state::app_settings::SharedSettings {
        self.app_settings
            .as_ref()
            .expect("inspector settings must be configured")
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn with_project_fonts(self) -> Self {
        let prefs = shrimply_editor_state::app_settings::snapshot(self.app_settings());
        self.project_fonts
            .replace(crate::font_cache::activate_project_google_fonts(
                &self.project.borrow(),
                &prefs.default_text_font_family,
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
        self.refresh(ProjectChange {
            video: true,
            ..Default::default()
        });
    }

    pub fn refresh_analysis_output(&self) {
        self.refresh(ProjectChange {
            video: true,
            inspector: true,
            ..Default::default()
        });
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
            .is_some_and(|v| {
                crate::item::valid_preview_focus(focused_item, focused_target, current_item, v)
            })
    }

    pub fn set_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
    ) -> Result<(), String> {
        if let InspectorTarget::Item(address @ ItemAddress::Audio { .. }) = target
            && (path == "/source/bpm"
                || (path.starts_with("/source/notes/")
                    && matches!(
                        path_tail(path),
                        Some("start" | "length" | "attack_ms" | "release_ms")
                    )))
        {
            let value = Value::Number(
                text.parse()
                    .map_err(|_| format!("invalid numeric inspector value: {text}"))?,
            );
            if path.ends_with("/attack_ms") {
                return self.set_value(target, path, value);
            }
            return self.edit_project_if_changed(
                target,
                EditKind::Structural,
                true,
                None,
                InspectorCommit::Immediate("edit-keyboard"),
                |project| {
                    let mut data =
                        target_value(project, target).ok_or("Keyboard clip unavailable")?;
                    if !shrimply_editing_api::inspector::replace_field(&mut data, path, value)? {
                        return Ok(false);
                    }
                    let mut edited = project.clone();
                    replace_target(&mut edited, target, data)?;
                    let item = edited
                        .audio_item_mut(address)
                        .ok_or("Keyboard clip unavailable")?;
                    if shrimply_audio_engine::extend_keyboard(project, address, item) {
                        return Err("The keyboard note would overlap the next clip".into());
                    }
                    edited.validate()?;
                    *project = edited;
                    Ok(true)
                },
            );
        }
        if path == "/enabled"
            && let InspectorTarget::Track(address) = target
        {
            let enabled = text
                .parse()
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
        if let Some(r) = self.set_live_field(target, path, text) {
            return r;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(r) = self.relink_executable_source(target, path, text) {
            return r;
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
        if matches!(path, "/kind" | "/linked" | "/incoming/kind")
            && matches!(target, InspectorTarget::Transition { .. })
        {
            return self.set_transition_field(target, path, text, "transition-kind", true);
        }
        let kind = if asset_path(path) {
            EditKind::Asset
        } else if structural_path(path) {
            EditKind::Structural
        } else {
            EditKind::Live
        };
        self.set_field_with_commit(target, path, text, kind, default_commit(kind))
    }

    pub fn edit_project_tag(&self, edit: TagEdit<'_>) {
        let mut project = self.project.borrow_mut();
        let tags = edit_tags(&project.tags, edit);
        if project.tags != tags {
            project.tags = tags;
            shrimply_project_document::project::commit_edit(&project, "project-tags");
            drop(project);
            self.refresh(ProjectChange::default());
        }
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
        self.edit_value_if_changed_with_refresh_and_commit(
            target,
            EditKind::Structural,
            replacements.iter().any(|(p, _)| duration_path(p)),
            crate::refresh::audio_paths_change(
                target,
                replacements.iter().map(|(p, _)| p.as_str()),
                EditKind::Structural,
            ),
            default_commit(EditKind::Structural),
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
                value.map_or(Value::Null, |v| Value::String(v.into())),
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
                let changed = item.alpha_mask_video != stream;
                item.alpha_mask_video = stream;
                Ok(changed)
            });
        }
        let value = value
            .map(|v| {
                v.parse::<u64>()
                    .map(|n| Value::Number(Number::from(n)))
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
        let method: VideoStabilizationMethod = crate::present::parse_enum(text, "inspector value")?;
        self.edit_video_item(target, "video-stabilization-method", true, |item| {
            if item.stabilization_method() == method {
                return Ok(false);
            }
            shrimply_visual::stabilization::cancel(item);
            item.stabilize_video = !matches!(method, VideoStabilizationMethod::Off);
            item.stabilization_method = method;
            if item.stabilize_video {
                shrimply_visual::stabilization::request(item);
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
            Some(ProjectChange {
                video: true,
                inspector,
                ..Default::default()
            }),
            InspectorCommit::Immediate(commit),
            |project| {
                edit(
                    project
                        .video_item_mut(address)
                        .ok_or("video item is no longer available")?,
                )
            },
        )
    }

    pub fn finish_live_edit(&self) {
        shrimply_project_document::project::finish_coalesced_edit();
    }

    pub fn finish_live_inspector_edit(&self, target: &InspectorTarget) -> Result<(), String> {
        if !target_exists(&self.project.borrow(), target) {
            return Err("inspector target is no longer available".into());
        }
        self.finish_live_edit();
        self.refresh_inspector();
        Ok(())
    }

    pub(crate) fn replace_value_with_commit(
        &self,
        target: &InspectorTarget,
        kind: EditKind,
        path: &str,
        replacement: Value,
        refresh: Option<ProjectChange>,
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
                let changed = *current != replacement;
                if changed {
                    *current = replacement;
                }
                Ok(changed)
            },
        )
    }

    pub(crate) fn commit_target_edit(
        &self,
        target: &InspectorTarget,
        commit_name: &str,
    ) -> Result<(), String> {
        if commit_name.is_empty() {
            return Err("inspector edit has no commit name".into());
        }
        let project = self.project.borrow();
        if !target_exists(&project, target) {
            return Err("inspector target is no longer available".into());
        }
        shrimply_project_document::project::commit_edit(&project, commit_name);
        drop(project);
        self.refresh(crate::refresh::target_change(target, None, true));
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
                        Value::Array(vs) => vs
                            .get_mut(*component)
                            .ok_or("inspector component is no longer available")?,
                        Value::Object(vs) => {
                            let keys = vector_keys(vs)
                                .ok_or("inspector value is not a vector or color")?;
                            vs.get_mut(
                                *keys
                                    .get(*component)
                                    .ok_or("inspector component is no longer available")?,
                            )
                            .expect("inspector component key must exist")
                        }
                        _ => return Err("inspector value is not a vector or color".into()),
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
            return Err("inspector fraction must be finite".into());
        }
        self.edit_value_if_changed_with_refresh_and_commit(
            target,
            EditKind::Live,
            duration_path(path),
            crate::refresh::audio_path_change(target, path, EditKind::Live),
            default_commit(EditKind::Live),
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
            target, kind, false, crate::refresh::audio_path_change(target, path, kind), commit,
            |root| {
                let timeline = root.pointer_mut(path).and_then(Value::as_object_mut)
                    .ok_or_else(|| format!("inspector timeline value is no longer available: {path}"))?;
                match timeline.get_mut("expression") {
                    Some(Value::Object(expr)) => {
                        if expr.get("enabled").and_then(Value::as_bool) == Some(enabled) {
                            return Ok(false);
                        }
                        expr.insert("enabled".into(), Value::Bool(enabled));
                    }
                    Some(Value::Null) | None if enabled => {
                        timeline.insert("expression".into(), serde_json::json!({
                            "id": uuid::Uuid::new_v4(), "enabled": true, "source": default_expression,
                        }));
                    }
                    Some(Value::Null) | None => return Ok(false),
                    Some(_) => return Err("inspector timeline expression is invalid".into()),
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
                let expr = root
                    .pointer_mut(path)
                    .and_then(|t| t.get_mut("expression"))
                    .and_then(Value::as_object_mut)
                    .ok_or("inspector timeline expression is not enabled")?;
                if expr.get("source").and_then(Value::as_str) == Some(source) {
                    return Ok(false);
                }
                expr.insert("source".into(), Value::String(source.into()));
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
        let refresh = matches!(path, "/content/shape")
            .then(|| crate::refresh::target_change(target, None, true))
            .or_else(|| crate::refresh::audio_path_change(target, path, kind));
        self.edit_project_if_changed(
            target,
            kind,
            duration_path(path),
            refresh,
            commit,
            |project| {
                let mut root = target_value(project, target)
                    .ok_or("inspector target is no longer available")?;
                let base = root
                    .pointer_mut(path)
                    .and_then(|t| t.get_mut("base"))
                    .and_then(Value::as_object_mut)
                    .ok_or_else(|| {
                        format!("inspector timeline value is no longer available: {path}")
                    })?;
                let changed = if let Some(keyframes) =
                    base.get_mut("keyframes").and_then(Value::as_array_mut)
                {
                    let InspectorTarget::Item(address) = target else {
                        return Err("keyframes require an item inspector target".into());
                    };
                    let position = player_snapshot(&self.playback_state).position;
                    let local_time = project
                        .keyframe_time(address, position)
                        .ok_or("the current item time is not available")?;
                    let frame_step =
                        crate::keyframe_model::project_frame_step(project, Some(address));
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
                        let changed =
                            kf.get("value") != Some(&replacement) || old_time != local_time;
                        kf.insert("value".into(), replacement);
                        kf.insert("time".into(), crate::present::json(&local_time));
                        crate::keyframe_model::sort_json_keyframes(keyframes)?;
                        changed
                    } else {
                        keyframes.push(serde_json::json!({
                            "id": uuid::Uuid::new_v4(), "time": local_time,
                            "value": replacement, "interpolation_to_next": Interpolation::default(),
                        }));
                        crate::keyframe_model::sort_json_keyframes(keyframes)?;
                        true
                    }
                } else {
                    let current = base
                        .get_mut("const")
                        .ok_or("inspector timeline constant is invalid")?;
                    let changed = *current != replacement;
                    if changed {
                        *current = replacement;
                    }
                    changed
                };
                if !changed {
                    return Ok(false);
                }
                bump_paint_revision(project, target, &mut root)?;
                replace_target(project, target, root)?;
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
        let fps_changed = project.fps != frame_rate;
        if !fps_changed && project.canvas_size == canvas_size {
            return Ok(());
        }
        let mut candidate = project.clone();
        candidate.set_video_settings(canvas_size, frame_rate)?;
        shrimply_project_document::project::commit_edit_checked(&candidate, "project-settings")?;
        *project = candidate;
        drop(project);
        self.refresh(ProjectChange {
            frame_rate: fps_changed.then_some(frame_rate),
            video: true,
            captions: true,
            inspector: true,
            ..Default::default()
        });
        Ok(())
    }

    pub(crate) fn edit_value_if_changed_with_refresh_and_commit(
        &self,
        target: &InspectorTarget,
        kind: EditKind,
        affects_duration: bool,
        refresh: Option<ProjectChange>,
        commit: InspectorCommit<'_>,
        edit: impl FnOnce(&mut Value) -> Result<bool, String>,
    ) -> Result<(), String> {
        self.edit_project_if_changed(target, kind, affects_duration, refresh, commit, |project| {
            let mut value =
                target_value(project, target).ok_or("inspector target is no longer available")?;
            let original = (kind == EditKind::Asset).then(|| value.clone());
            if !edit(&mut value)? {
                return Ok(false);
            }
            bump_paint_revision(project, target, &mut value)?;
            replace_target(project, target, value)?;
            if let Some(original) = original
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
        refresh: Option<ProjectChange>,
        commit: InspectorCommit<'_>,
        edit: impl FnOnce(&mut Project) -> Result<bool, String>,
    ) -> Result<(), String> {
        if matches!(
            commit,
            InspectorCommit::Coalesced("") | InspectorCommit::Immediate("")
        ) {
            return Err("inspector edit has no commit name".into());
        }
        let mut project = self.project.borrow_mut();
        if !edit(&mut project)? {
            return Ok(());
        }
        let linked = matches!(target,InspectorTarget::Item(address @ ItemAddress::Video{..}) if project.sync_ebi_audio(address));
        commit_project(&project, commit);
        let duration = affects_duration.then(|| project.duration());
        let mut change = refresh.unwrap_or_else(|| {
            crate::refresh::target_change(target, duration, kind != EditKind::Live)
        });
        change.audio |= linked;
        if affects_duration {
            change.duration = duration;
        }
        if matches!(target, InspectorTarget::Project) && affects_duration {
            change.frame_rate = Some(project.fps);
        }
        drop(project);
        self.refresh(change);
        Ok(())
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum EditKind {
    Live,
    Structural,
    Asset,
}

fn bump_paint_revision(
    project: &Project,
    target: &InspectorTarget,
    value: &mut Value,
) -> Result<(), String> {
    if let InspectorTarget::Item(a) = target
        && project
            .video_item(a)
            .is_some_and(|i| matches!(i.content, VideoItemContent::Paint(_)))
    {
        crate::paint::bump_serialized_revision(value)?;
    }
    Ok(())
}

pub(crate) fn default_commit(kind: EditKind) -> InspectorCommit<'static> {
    match kind {
        EditKind::Live => InspectorCommit::Coalesced(INSPECTOR_EDIT_COMMIT),
        EditKind::Structural | EditKind::Asset => InspectorCommit::Immediate(INSPECTOR_EDIT_COMMIT),
    }
}

pub(crate) fn target_details(project: &Project, target: &InspectorTarget) -> Vec<InspectorDetail> {
    match target {
        InspectorTarget::Track(address) => crate::track::details(project, address),
        InspectorTarget::Item(address) => {
            let Some(item) = project.item(address) else {
                return Vec::new();
            };
            let (kind, start, end, natural_duration, source_offset, dimensions, file) = match item {
                ItemRef::Comment(i) => ("Comment", i.start, i.end, None, None, None, None),
                ItemRef::Caption(i) => ("Caption", i.start, i.end, None, None, None, None),
                ItemRef::Video(i) => {
                    let nat = if i.is_static_visual_media() || i.is_generated() {
                        None
                    } else {
                        shrimply_project_document::source_events::for_item(i, project.canvas_size)
                            .map_or(Some(i.source_duration), |e| e.natural_duration)
                    };
                    (
                        video_title(i),
                        i.start,
                        i.end,
                        nat,
                        Some(i.source_time_offset()),
                        (i.source_width > 0 && i.source_height > 0)
                            .then_some((i.source_width, i.source_height)),
                        (!matches!(&i.content, VideoItemContent::FoldedSequence(_)))
                            .then_some(i.file.path()),
                    )
                }
                ItemRef::Audio(i) => (
                    audio_title(i),
                    i.start,
                    i.end,
                    (!matches!(
                        &i.source,
                        AudioSource::Generator(_) | AudioSource::Keyboard(_) | AudioSource::Ebi(_)
                    ))
                    .then_some(i.source_duration),
                    Some(i.time_offset),
                    None,
                    i.uses_file_asset().then_some(i.file.path()),
                ),
            };
            let fmt = shrimply_project_document::time_format::playback_time;
            let mut details = vec![
                InspectorDetail {
                    label: "Type",
                    value: kind.into(),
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
            let mut push = |label, value| details.push(InspectorDetail { label, value });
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
            if let Some((ts, te)) = project.projected_item_times(address) {
                push("Timeline Start", fmt(ts));
                push("Timeline End", fmt(te));
            }
            push("Local Start", fmt(start));
            push("Local End", fmt(end));
            if let Some(d) = natural_duration {
                push("Natural Duration", fmt(d));
            }
            push("Timeline Duration", fmt(end.saturating_sub(start)));
            if let Some(o) = source_offset {
                push("Source Offset", fmt(o));
            }
            if let Some((w, h)) = dimensions {
                push("Dimensions", format!("{w} × {h}"));
            }
            if let Some(f) = file.filter(|f| !f.as_os_str().is_empty()) {
                push("File Location", f.to_string_lossy().into_owned());
            }
            details
        }
        _ => Vec::new(),
    }
}

pub(crate) fn target_runtime(
    project: &Project,
    player: &SharedPlaybackState,
    target: &InspectorTarget,
) -> InspectorRuntime {
    let snapshot = player_snapshot(player);
    let address = match target {
        InspectorTarget::Item(a) | InspectorTarget::Transition { item: a, .. } => Some(a),
        _ => None,
    };
    let local_time = address.and_then(|address| {
        let seq = project.timeline_time_to_sequence(&address.track(), snapshot.position)?;
        match project.item(address)? {
            ItemRef::Video(item) => {
                shrimply_project_document::project::generated_item_time(item, seq)
            }
            ItemRef::Audio(item) => Some(seq.saturating_sub(item.start)),
            ItemRef::Comment(item) => Some(seq.saturating_sub(item.start)),
            ItemRef::Caption(item) => Some(seq.saturating_sub(item.start)),
        }
    });
    let keyframe_range = address.and_then(|a| crate::target::keyframe_range(project, a));
    InspectorRuntime {
        position: snapshot.position,
        local_time,
        duration: keyframe_range.map(|(s, e)| e.saturating_sub(s)),
        keyframe_range,
        frame_step: crate::keyframe_model::project_frame_step(project, address),
        keyframe_playhead: address.and_then(|a| project.keyframe_time(a, snapshot.position)),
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
        VideoItemContent::Asciinema(_) => "Asciinema",
        VideoItemContent::Pdf(_) => "PDF",
        VideoItemContent::Manim(_) => "Manim",
        VideoItemContent::Ebi(_) => "Ebi",
        VideoItemContent::Blender(_) => "Blender",
        VideoItemContent::WebAnimation(_) => "Web Animation",
        VideoItemContent::Browser { .. } => "Browser",
        VideoItemContent::LayeredImage(_) => "Layered Image",
        VideoItemContent::Obj(_) => "OBJ",
        VideoItemContent::Gaussian(_) => "3D Gaussian Splat",
        VideoItemContent::FoldedSequence(_) => "Sequence",
        VideoItemContent::Live(_) => "Live Video",
    }
}

/// Identity check without serializing the target.
pub(crate) fn target_exists(project: &Project, target: &InspectorTarget) -> bool {
    target.available(project)
}

pub(crate) fn target_value(project: &Project, target: &InspectorTarget) -> Option<Value> {
    use shrimply_editing_api::inspector::{InspectorDocument, ProjectTarget};
    match target {
        InspectorTarget::Project => ProjectTarget.read(project).ok(),
        InspectorTarget::MediaBin | InspectorTarget::Performance => Some(Value::Null),
        InspectorTarget::Item(address) => address.read(project).ok(),
        InspectorTarget::Track(address) => address.read(project).ok(),
        InspectorTarget::Transition { item, side } => {
            crate::transition::Selected::resolve(project.item(item)?, *side)
                .map(|t| crate::present::json(&t))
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
        InspectorTarget::Track(address) => address.replace(project, value)?,
        InspectorTarget::Transition { item, side } => {
            fn set<T: DeserializeOwned, C: DeserializeOwned>(
                side: TransitionSide,
                intro: &mut Option<T>,
                outro: &mut Option<T>,
                to_next: &mut Option<C>,
                value: Value,
            ) -> Result<(), String> {
                if side == TransitionSide::Outro && to_next.is_some() {
                    *to_next = Some(crate::present::from_json(value)?);
                } else {
                    *match side {
                        TransitionSide::Intro => intro,
                        TransitionSide::Outro => outro,
                    } = Some(crate::present::from_json(value)?);
                }
                Ok(())
            }
            match project
                .item_mut(item)
                .ok_or("inspector transition is no longer available")?
            {
                ItemMut::Video(i) => set(
                    *side,
                    &mut i.transitions.intro,
                    &mut i.transitions.outro,
                    &mut i.transitions.to_next,
                    value,
                )?,
                ItemMut::Audio(i) => set(
                    *side,
                    &mut i.transitions.intro,
                    &mut i.transitions.outro,
                    &mut i.transitions.to_next,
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
            .map_err(|_| "boolean inspector values must be true or false".into()),
        Value::Number(_) => text
            .parse::<Number>()
            .map(Value::Number)
            .map_err(|_| format!("invalid numeric inspector value: {text}")),
        Value::String(_) => Ok(Value::String(text.into())),
        Value::Null => Ok(if text.is_empty() {
            Value::Null
        } else {
            Value::String(text.into())
        }),
        Value::Array(_) | Value::Object(_) => {
            Err("compound inspector values must be edited as JSON".into())
        }
    }
}

fn path_tail(path: &str) -> Option<&str> {
    path.rsplit('/').next()
}

fn editable_path(path: &str) -> bool {
    !path_tail(path).is_some_and(|n| matches!(n, "id" | "format_version" | "target_item_id"))
}

fn structural_path(path: &str) -> bool {
    path_tail(path).is_some_and(|n| {
        matches!(
            n,
            "kind"
                | "shape"
                | "model"
                | "enabled"
                | "beat_detection"
                | "track_id"
                | "role"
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
    path_tail(path).is_some_and(|n| matches!(n, "file" | "image_path" | "environment_file"))
}

pub(crate) fn duration_path(path: &str) -> bool {
    path_tail(path).is_some_and(|n| {
        matches!(
            n,
            "start" | "end" | "duration" | "playback_speed" | "fps" | "canvas_size"
        )
    })
}
