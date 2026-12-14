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

#[cfg(not(target_arch = "wasm32"))]
use crate::{AnalysisControlPresentation, AnalysisTooltip, InspectorControlAction};
use crate::{
    ControlKind, InspectorControl, InspectorController, InspectorSection, InspectorTarget,
};

pub const MODEL_PATH: &str = "/content/camera/source/tracking/settings/model";
const SOURCE_PATH: &str = "/content/camera/source";
const QUALITY_PATH: &str = "/content/camera/source/tracking/settings/quality";
const ANALYSIS_FPS_PATH: &str = "/content/camera/source/tracking/settings/analysis_fps";
const CAMERA_MODEL_PATH: &str = "/content/camera/source/tracking/settings/camera_model";
#[cfg(not(target_arch = "wasm32"))]
const ANALYSIS_STATUS_PATH: &str = "/content/camera/source/tracking/analysis/status";
#[cfg(not(target_arch = "wasm32"))]
const ANALYZE_PATH: &str = "/content/camera/source/tracking/analysis/action";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TrackingModelEntry {
    pub id: String,
    pub installed: bool,
}

pub type TrackingModels = Result<Vec<TrackingModelEntry>, String>;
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
        CameraSource::Custom => "custom".into(),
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
    let selected_model = available
        .and_then(|list| {
            list.iter()
                .find(|m| shrimply_compute_client::matches_model_id(&m.id, &source.settings.model))
                .map(|m| m.id.clone())
        })
        .unwrap_or_else(|| source.settings.model.clone());
    let mut model_values = available.cloned().unwrap_or_else(|| {
        vec![TrackingModelEntry {
            id: selected_model.clone(),
            installed: true,
        }]
    });
    if !model_values.iter().any(|m| m.id == selected_model) {
        model_values.push(TrackingModelEntry {
            id: selected_model.clone(),
            installed: true,
        });
    }
    let mut option_icons = Vec::with_capacity(model_values.len());
    let model_choices: Vec<(String, String)> = model_values
        .into_iter()
        .map(|entry| {
            let model = entry.id;
            let raw = shrimply_compute_client::raw_model_id(&model);
            let base_label = match raw {
                COLMAP_TRACKING_MODEL => "COLMAP".into(),
                VGGT_SLAM_TRACKING_MODEL => "VGGT-SLAM".into(),
                _ => raw.to_owned(),
            };
            let label = match shrimply_compute_client::parse_compute_model(&model) {
                Some((server, _)) => shrimply_compute_client::qualified_label(
                    &base_label,
                    shrimply_compute_client::server_display_name(server),
                ),
                None => base_label,
            };
            let is_unavailable = available.is_some_and(|a| !a.iter().any(|e| e.id == model));
            let label = if is_unavailable {
                shrimply_i18n::text_args("%{label} (Unavailable)", &[("label", label)])
            } else {
                label
            };
            option_icons.push(shrimply_compute_client::install_option_icon(
                entry.installed,
            ));
            (model, label)
        })
        .collect();
    section.add(
        crate::selector::selector(
            MODEL_PATH,
            "Tracking method",
            &selected_model,
            model_choices,
        )
        .option_icons(option_icons)
        .sensitive(!running && available.is_some_and(|m| !m.is_empty()))
        .immediate_commit("edit-3d-tracking-model"),
    );

    if shrimply_compute_client::raw_model_id(&selected_model) == COLMAP_TRACKING_MODEL {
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
        let is_available = available.is_some_and(|m| {
            m.iter().any(|c| {
                c.id == selected_model
                    || shrimply_compute_client::matches_model_id(&c.id, &source.settings.model)
            })
        });
        let status_text = match models {
            None => "Checking compute servers…".into(),
            Some(Err(error)) => format!("Server unavailable: {error}"),
            Some(Ok(_)) if !is_available => "Selected tracking method is unavailable".into(),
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
        let can_analyze = is_available;
        section.add(crate::visual_modifiers::modifier_analysis_control(
            ANALYZE_PATH.into(),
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

pub fn aggregated_cached_tracking_models(
    servers: &[String],
    recent_items: &[String],
    recent_servers: &[String],
) -> Option<TrackingModels> {
    if servers.is_empty() {
        return Some(Err("Configure an Inference Server in Preferences".into()));
    }
    let mut models = Vec::new();
    let mut any_loading = false;
    let mut last_error = None;
    for server in servers {
        match cached_tracking_models(server) {
            None => any_loading = true,
            Some(Err(error)) => last_error = Some(error),
            Some(Ok(list)) => {
                for entry in list {
                    models.push(TrackingModelEntry {
                        id: shrimply_compute_client::qualified_compute_model(server, &entry.id),
                        installed: entry.installed,
                    });
                }
            }
        }
    }
    if !models.is_empty() {
        shrimply_compute_client::sort_model_options(
            &mut models,
            recent_items,
            recent_servers,
            |e| (&e.id, e.installed),
        );
        Some(Ok(models))
    } else if any_loading {
        None
    } else if let Some(error) = last_error {
        Some(Err(error))
    } else {
        Some(Ok(Vec::new()))
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn tracking_models(server_url: String) -> TrackingModels {
    if let Some(models) = cached_tracking_models(&server_url) {
        return models;
    }
    let models = match shrimply_compute_client::server_status(&server_url).await {
        Ok(status) => {
            let entries: Vec<TrackingModelEntry> = status
                .capabilities
                .iter()
                .filter_map(|cap| cap.strip_prefix("3dtracking:"))
                .map(|id| TrackingModelEntry {
                    id: id.to_owned(),
                    installed: status.is_capability_installed("3dtracking:", id),
                })
                .collect();
            if entries.is_empty() {
                Err("server does not advertise 3D tracking".to_string())
            } else {
                Ok(entries)
            }
        }
        Err(error) => Err(error),
    };
    MODEL_CATALOGS
        .get_or_init(Mutex::default)
        .lock()
        .expect("camera tracking model cache must not be poisoned")
        .insert(server_url, models.clone());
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
                return Err("camera tracking settings are no longer available".into());
            };
            match path {
                MODEL_PATH => {
                    tracked.settings.model = text.into();
                    self.record_compute_usage(text);
                }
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
        servers: &[String],
    ) -> Result<AnalysisControlPresentation, String> {
        let project = self.project.borrow();
        let (address, source, item_id) = tracking_target(&project, target)?;
        let can_analyze = aggregated_cached_tracking_models(servers, &[], &[])
            .and_then(Result::ok)
            .is_some_and(|m| {
                m.iter().any(|c| {
                    c.id == source.settings.model
                        || shrimply_compute_client::raw_model_id(&c.id) == source.settings.model
                })
            });
        Ok(analysis_presentation(
            &project_status(&project, address, source),
            camera_reconstruction::has_matching_cache(item_id, source),
            can_analyze,
        ))
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn toggle_camera_analysis(
        &self,
        target: &InspectorTarget,
        servers: &[String],
    ) -> Result<(), String> {
        let project = self.project.borrow();
        let (address, source, item_id) = tracking_target(&project, target)?;
        let source = source.clone();
        if matches!(
            camera_reconstruction::status(item_id, &source),
            AnalysisStatus::Queued | AnalysisStatus::Loading | AnalysisStatus::Analyzing { .. }
        ) {
            camera_reconstruction::cancel(item_id, &source);
        } else {
            let prefs = self
                .preferences
                .as_ref()
                .map(shrimply_editor_state::preferences::snapshot);
            let recent_items = prefs
                .as_ref()
                .map_or(&[][..], |p| p.recent_compute_items.as_slice());
            let recent_servers = prefs
                .as_ref()
                .map_or(&[][..], |p| p.recent_compute_servers.as_slice());
            let server_url = if let Some((server, _)) =
                shrimply_compute_client::parse_compute_model(&source.settings.model)
            {
                server.to_owned()
            } else {
                aggregated_cached_tracking_models(servers, recent_items, recent_servers)
                    .and_then(Result::ok)
                    .and_then(|models| {
                        models.into_iter().find_map(|c| {
                            let (server, raw) =
                                shrimply_compute_client::parse_compute_model(&c.id)?;
                            (raw == source.settings.model).then(|| server.to_owned())
                        })
                    })
                    .or_else(|| {
                        recent_servers
                            .iter()
                            .find(|s| servers.contains(s))
                            .cloned()
                            .or_else(|| servers.first().cloned())
                    })
                    .ok_or("Configure an Inference Server in Preferences")?
            };
            let used_id = shrimply_compute_client::qualified_compute_model(
                &server_url,
                shrimply_compute_client::raw_model_id(&source.settings.model),
            );
            self.record_compute_usage(&used_id);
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
            return Err("camera source target is not an item".into());
        };
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item_mut(address)
            .ok_or("camera source item is no longer available")?;
        let source = match &mut item.content {
            VideoItemContent::Obj(scene) => &mut scene.camera.source,
            VideoItemContent::Gaussian(scene) => &mut scene.camera.source,
            _ => return Err("camera source item is not a 3D scene".into()),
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
        label: label.into(),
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
            error: "A 3D item cannot track its own visual track".into(),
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

#[cfg(not(target_arch = "wasm32"))]
fn selected_item_id(project: &Project, address: &ItemAddress) -> uuid::Uuid {
    project
        .video_item(address)
        .expect("camera source presentation requires an available 3D item")
        .id
}

#[cfg(not(target_arch = "wasm32"))]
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
        _ => Err("camera source item is not a 3D scene".into()),
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn tracking_target<'a>(
    project: &'a Project,
    target: &'a InspectorTarget,
) -> Result<(&'a ItemAddress, &'a TrackingCameraSource, uuid::Uuid), String> {
    let InspectorTarget::Item(address) = target else {
        return Err("camera source target is not an item".into());
    };
    let CameraSource::Tracking(source) = selected_source(project, address)? else {
        return Err("custom camera has no tracking analysis".into());
    };
    Ok((address, source, selected_item_id(project, address)))
}
