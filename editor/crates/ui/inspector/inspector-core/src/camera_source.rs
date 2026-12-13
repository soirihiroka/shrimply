use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

use shrimply_3dgs_core::{
    COLMAP_TRACKING_MODEL, CameraSource, ColmapCameraModel, ColmapQuality, TrackingCameraSource,
    TrackingSettings, VGGT_SLAM_TRACKING_MODEL,
};
use shrimply_project_document::project::{ItemAddress, Project, VideoItemContent};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_visual_core::camera_reconstruction::{self, AnalysisStatus};
use strum::IntoEnumIterator;

use crate::{
    AnalysisControlPresentation, AnalysisTooltip, ControlKind, InspectorControl,
    InspectorControlAction, InspectorController, InspectorSection, InspectorTarget, NumberSpec,
};

pub const MODEL_PATH: &str = "/content/camera/source/tracking/settings/model";
const SOURCE_PATH: &str = "/content/camera/source";
const QUALITY_PATH: &str = "/content/camera/source/tracking/settings/quality";
const ANALYSIS_FPS_PATH: &str = "/content/camera/source/tracking/settings/analysis_fps";
const CAMERA_MODEL_PATH: &str = "/content/camera/source/tracking/settings/camera_model";
const ANALYSIS_STATUS_PATH: &str = "/content/camera/source/tracking/analysis/status";
const ANALYZE_PATH: &str = "/content/camera/source/tracking/analysis/action";

pub type TrackingModels = Result<Vec<String>, String>;
static MODEL_CATALOGS: OnceLock<Mutex<HashMap<String, TrackingModels>>> = OnceLock::new();

pub struct CameraSourcePresentation {
    pub custom: bool,
    pub section: InspectorSection,
}

pub fn presentation(
    project: &Project,
    address: &ItemAddress,
    source: &CameraSource,
    models: Option<&TrackingModels>,
) -> CameraSourcePresentation {
    #[cfg(target_arch = "wasm32")]
    let running = false;
    #[cfg(not(target_arch = "wasm32"))]
    let status = match source {
        CameraSource::Tracking(t) => Some(project_status(project, address, t)),
        CameraSource::Custom => None,
    };
    #[cfg(not(target_arch = "wasm32"))]
    let running = status.as_ref().is_some_and(analysis_running);
    let mut section = InspectorSection::default();

    let mut source_choices = vec![("custom".to_string(), "Custom".to_string())];
    for (index, track) in project
        .video_tracks_for_path(address.sequence_path())
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(_, t)| t.id != address.track_id())
    {
        source_choices.push((
            track.id.to_string(),
            shrimply_i18n::text_args("Visual track %{number}", &[("number", index.to_string())]),
        ));
    }
    let selected_source = match source {
        CameraSource::Custom => "custom".to_string(),
        CameraSource::Tracking(t) => t.track_id.to_string(),
    };
    if !source_choices.iter().any(|(v, _)| v == &selected_source) {
        source_choices.push((
            selected_source.clone(),
            shrimply_i18n::text_args("Unavailable (%{id})", &[("id", selected_source.clone())]),
        ));
    }
    section.add(
        crate::selector::selector(
            SOURCE_PATH,
            "Camera source",
            selected_source,
            source_choices,
        )
        .sensitive(!running)
        .immediate_commit("edit-camera-source"),
    );

    let CameraSource::Tracking(source) = source else {
        return CameraSourcePresentation {
            custom: true,
            section,
        };
    };

    let available = models.and_then(|m| m.as_ref().ok());
    let mut model_values = available
        .cloned()
        .unwrap_or_else(|| vec![source.settings.model.clone()]);
    if !model_values.contains(&source.settings.model) {
        model_values.push(source.settings.model.clone());
    }
    let model_choices = model_values.into_iter().map(|model| {
        let label = match model.as_str() {
            COLMAP_TRACKING_MODEL => "COLMAP".to_string(),
            VGGT_SLAM_TRACKING_MODEL => "VGGT-SLAM".to_string(),
            _ => model.clone(),
        };
        let label = if available.is_some_and(|a| !a.contains(&model)) {
            shrimply_i18n::text_args("%{label} (Unavailable)", &[("label", label)])
        } else {
            label
        };
        (model, label)
    });
    section.add(
        crate::selector::selector(
            MODEL_PATH,
            "Tracking method",
            &source.settings.model,
            model_choices,
        )
        .sensitive(!running && available.is_some_and(|m| !m.is_empty()))
        .immediate_commit("edit-3d-tracking-model"),
    );

    if source.settings.model == COLMAP_TRACKING_MODEL {
        section.add(
            crate::selector::selector(
                QUALITY_PATH,
                "Quality",
                crate::present::enum_text(source.settings.quality),
                ColmapQuality::iter().map(|v| (crate::present::enum_text(v), v.to_string())),
            )
            .sensitive(!running)
            .immediate_commit("edit-colmap-quality"),
        );
        section.add(
            crate::selector::selector(
                CAMERA_MODEL_PATH,
                "Camera model",
                crate::present::enum_text(source.settings.camera_model),
                ColmapCameraModel::iter().map(|v| (crate::present::enum_text(v), v.to_string())),
            )
            .sensitive(!running)
            .immediate_commit("edit-colmap-camera-model"),
        );
    }

    section.add(
        InspectorControl::new(ControlKind::Number, ANALYSIS_FPS_PATH, "Analysis FPS")
            .value(source.settings.analysis_fps.to_string())
            .number(crate::present::int_range(1.0, 60.0, ""))
            .integer()
            .sensitive(!running)
            .immediate_commit("edit-colmap-analysis-fps"),
    );

    #[cfg(not(target_arch = "wasm32"))]
    {
        let status = status
            .as_ref()
            .expect("tracked camera must have analysis status");
        let status_text = match models {
            None => "Checking compute server...".to_string(),
            Some(Err(error)) => format!("Server unavailable: {error}"),
            Some(Ok(models)) if !models.contains(&source.settings.model) => {
                "Selected tracking method is unavailable".to_string()
            }
            _ => status_label(status),
        };
        section.add(
            InspectorControl::new(
                ControlKind::ReadOnly,
                ANALYSIS_STATUS_PATH,
                "Analysis status",
            )
            .value(status_text)
            .busy(running),
        );
        let can_analyze = available.is_some_and(|m| m.contains(&source.settings.model));
        section.add(crate::visual_modifiers::modifier_analysis_control(
            ANALYZE_PATH.to_string(),
            analysis_presentation(
                status,
                camera_reconstruction::has_matching_cache(
                    selected_item_id(project, address),
                    source,
                ),
                can_analyze,
            ),
            InspectorControlAction::ToggleCameraAnalysis,
        ));
    }
    CameraSourcePresentation {
        custom: false,
        section,
    }
}

pub fn cached_tracking_models(server_url: &str) -> Option<TrackingModels> {
    MODEL_CATALOGS
        .get_or_init(Mutex::default)
        .lock()
        .expect("camera tracking model cache must not be poisoned")
        .get(server_url)
        .cloned()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn tracking_models(server_url: &str) -> TrackingModels {
    if let Some(models) = cached_tracking_models(server_url) {
        return models;
    }
    let models = shrimply_compute_client::server_status(server_url).and_then(|status| {
        let models: Vec<_> = status
            .capabilities
            .into_iter()
            .filter_map(|c| c.strip_prefix("3dtracking:").map(str::to_string))
            .collect();
        (!models.is_empty())
            .then_some(models)
            .ok_or_else(|| "server does not advertise 3D tracking".to_string())
    });
    MODEL_CATALOGS
        .get_or_init(Mutex::default)
        .lock()
        .expect("camera tracking model cache must not be poisoned")
        .insert(server_url.to_string(), models.clone());
    models
}

#[cfg(not(target_arch = "wasm32"))]
pub fn status_label(status: &AnalysisStatus) -> String {
    let t = |s| shrimply_i18n::text(s).into_owned();
    match status {
        AnalysisStatus::NotAnalyzed => t("Not analyzed"),
        AnalysisStatus::OutOfDate => t("Out of date"),
        AnalysisStatus::Queued => t("Queued"),
        AnalysisStatus::Loading => t("Loading tracking model"),
        AnalysisStatus::Analyzing {
            message,
            completed_frames,
            total_frames,
        } if *total_frames != 0 => shrimply_i18n::text_args(
            "%{message} %{completed}/%{total}",
            &[
                ("message", t(message)),
                ("completed", completed_frames.to_string()),
                ("total", total_frames.to_string()),
            ],
        ),
        AnalysisStatus::Analyzing { message, .. } => t(message),
        AnalysisStatus::Cancelling => t("Cancelling"),
        AnalysisStatus::Cancelled => t("Cancelled"),
        AnalysisStatus::Ready { sample_count } => shrimply_i18n::text_args(
            "Ready (%{count} samples)",
            &[("count", sample_count.to_string())],
        ),
        AnalysisStatus::Failed { error } => format!("Failed: {error}"),
        AnalysisStatus::MissingSourceTrack => t("Source track unavailable"),
        AnalysisStatus::EmptySourceTrack => t("Source track is empty"),
    }
}

impl InspectorController {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn poll_camera_analysis(&self) -> bool {
        let changed = {
            let project = self.project.borrow();
            let mut active = self.camera_analysis_transitions.borrow_mut();
            let prev = active.len();
            active.retain(|address| {
                matches!(selected_source(&project, address), Ok(CameraSource::Tracking(s))
                    if analysis_running(&project_status(&project, address, s)))
            });
            prev != active.len()
        };
        if changed {
            self.refresh_analysis_output();
        }
        changed
    }

    pub fn set_camera_source_field(
        &self,
        target: &InspectorTarget,
        path: &str,
        text: &str,
    ) -> Option<Result<(), String>> {
        let commit = match path {
            SOURCE_PATH => "edit-camera-source",
            MODEL_PATH => "edit-3d-tracking-model",
            QUALITY_PATH => "edit-colmap-quality",
            ANALYSIS_FPS_PATH => "edit-colmap-analysis-fps",
            CAMERA_MODEL_PATH => "edit-colmap-camera-model",
            _ => return None,
        };
        Some(self.update_camera_source(target, commit, |source| {
            if path == SOURCE_PATH {
                let settings = match source {
                    CameraSource::Custom => TrackingSettings::default(),
                    CameraSource::Tracking(s) => s.settings.clone(),
                };
                *source = if text == "custom" {
                    CameraSource::Custom
                } else {
                    CameraSource::Tracking(TrackingCameraSource {
                        track_id: text
                            .parse()
                            .map_err(|_| format!("invalid camera source track: {text}"))?,
                        settings,
                    })
                };
                return Ok(());
            }
            let CameraSource::Tracking(tracked) = source else {
                return Err("camera tracking settings are no longer available".to_string());
            };
            match path {
                MODEL_PATH => tracked.settings.model = text.to_string(),
                QUALITY_PATH => {
                    tracked.settings.quality = crate::present::parse_enum(text, "camera setting")?
                }
                CAMERA_MODEL_PATH => {
                    tracked.settings.camera_model =
                        crate::present::parse_enum(text, "camera setting")?
                }
                ANALYSIS_FPS_PATH => {
                    let fps = text
                        .parse::<u32>()
                        .map_err(|_| format!("invalid camera analysis FPS: {text}"))?;
                    tracked.settings.analysis_fps = fps.clamp(1, 60);
                }
                _ => unreachable!(),
            }
            Ok(())
        }))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn camera_analysis_control(
        &self,
        target: &InspectorTarget,
        server_url: &str,
    ) -> Result<AnalysisControlPresentation, String> {
        let InspectorTarget::Item(address) = target else {
            return Err("camera source target is not an item".to_string());
        };
        let project = self.project.borrow();
        let CameraSource::Tracking(source) = selected_source(&project, address)? else {
            return Err("custom camera has no tracking analysis".to_string());
        };
        let can_analyze = cached_tracking_models(server_url)
            .and_then(Result::ok)
            .is_some_and(|m| m.contains(&source.settings.model));
        Ok(analysis_presentation(
            &project_status(&project, address, source),
            camera_reconstruction::has_matching_cache(selected_item_id(&project, address), source),
            can_analyze,
        ))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn toggle_camera_analysis(
        &self,
        target: &InspectorTarget,
        server_url: String,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address) = target else {
            return Err("camera source target is not an item".to_string());
        };
        let project = self.project.borrow();
        let CameraSource::Tracking(source) = selected_source(&project, address)? else {
            return Err("custom camera has no tracking analysis".to_string());
        };
        let source = source.clone();
        let item_id = selected_item_id(&project, address);
        if matches!(
            camera_reconstruction::status(item_id, &source),
            AnalysisStatus::Queued | AnalysisStatus::Loading | AnalysisStatus::Analyzing { .. }
        ) {
            camera_reconstruction::cancel(item_id, &source);
        } else {
            let analyze = self
                .analysis_backend
                .camera
                .ok_or("camera analysis is unavailable on this renderer")?;
            analyze(
                (*project).clone(),
                address.clone(),
                source.clone(),
                server_url,
            );
        }
        drop(project);
        let presentation = analysis_presentation(
            &camera_reconstruction::status(item_id, &source),
            camera_reconstruction::has_matching_cache(item_id, &source),
            true,
        );
        self.observe_analysis_transition(
            target,
            InspectorControlAction::ToggleCameraAnalysis,
            &presentation,
        );
        self.refresh_analysis_output();
        Ok(())
    }

    fn update_camera_source(
        &self,
        target: &InspectorTarget,
        commit_name: &'static str,
        update: impl FnOnce(&mut CameraSource) -> Result<(), String>,
    ) -> Result<(), String> {
        let InspectorTarget::Item(address) = target else {
            return Err("camera source target is not an item".to_string());
        };
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item_mut(address)
            .ok_or("camera source item is no longer available")?;
        let source = match &mut item.content {
            VideoItemContent::Obj(scene) => &mut scene.camera.source,
            VideoItemContent::Gaussian(scene) => &mut scene.camera.source,
            _ => return Err("camera source item is not a 3D scene".to_string()),
        };
        let previous = source.clone();
        update(source)?;
        if *source == previous {
            return Ok(());
        }
        shrimply_project_document::project::commit_edit(&project, commit_name);
        drop(project);
        self.refresh_analysis_output();
        Ok(())
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn analysis_presentation(
    status: &AnalysisStatus,
    matching: bool,
    can_analyze: bool,
) -> AnalysisControlPresentation {
    let running = analysis_running(status);
    let cancellable = matches!(
        status,
        AnalysisStatus::Queued | AnalysisStatus::Loading | AnalysisStatus::Analyzing { .. }
    );
    let progress = match status {
        AnalysisStatus::Analyzing {
            completed_frames,
            total_frames,
            ..
        } if *total_frames != 0 => *completed_frames as f64 / *total_frames as f64,
        _ => -1.0,
    };
    let label = if cancellable {
        "Cancel"
    } else if matches!(status, AnalysisStatus::Cancelling) {
        "Cancelling…"
    } else if matching
        || matches!(
            status,
            AnalysisStatus::OutOfDate | AnalysisStatus::Ready { .. }
        )
    {
        "Analyze Again"
    } else {
        "Analyze"
    };
    AnalysisControlPresentation {
        label: label.to_string(),
        progress,
        tooltip: AnalysisTooltip::MessageKey(""),
        sensitive: cancellable || (!running && can_analyze),
        running,
        cancelling: matches!(status, AnalysisStatus::Cancelling),
        terminal: !running,
        suggested: false,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn project_status(
    project: &Project,
    address: &ItemAddress,
    source: &TrackingCameraSource,
) -> AnalysisStatus {
    let Some(track) = project
        .video_tracks_for_path(address.sequence_path())
        .into_iter()
        .flatten()
        .find(|t| t.id == source.track_id)
    else {
        return AnalysisStatus::MissingSourceTrack;
    };
    if address.track_id() == track.id {
        return AnalysisStatus::Failed {
            error: "A 3D item cannot track its own visual track".to_string(),
        };
    }
    if track.items.is_empty() || track.items.iter().all(|item| item.end <= item.start) {
        return AnalysisStatus::EmptySourceTrack;
    }
    camera_reconstruction::status(selected_item_id(project, address), source)
}

#[cfg(not(target_arch = "wasm32"))]
fn analysis_running(status: &AnalysisStatus) -> bool {
    matches!(
        status,
        AnalysisStatus::Queued
            | AnalysisStatus::Loading
            | AnalysisStatus::Analyzing { .. }
            | AnalysisStatus::Cancelling
    )
}

fn selected_item_id(project: &Project, address: &ItemAddress) -> uuid::Uuid {
    project
        .video_item(address)
        .expect("camera source presentation requires an available 3D item")
        .id
}

fn selected_source<'a>(
    project: &'a Project,
    address: &ItemAddress,
) -> Result<&'a CameraSource, String> {
    let item = project
        .video_item(address)
        .ok_or("camera source item is no longer available")?;
    match &item.content {
        VideoItemContent::Obj(scene) => Ok(&scene.camera.source),
        VideoItemContent::Gaussian(scene) => Ok(&scene.camera.source),
        _ => Err("camera source item is not a 3D scene".to_string()),
    }
}
