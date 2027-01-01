//! Initialize typed control storage independently of its native widget toolkit.
use shrimply_project_document::project::ItemAddress;

use crate::{ControlKind, InspectorControl, InspectorController, InspectorTarget};

#[cfg(not(target_arch = "wasm32"))]
fn apply_analysis(control: &mut InspectorControl, status: crate::AnalysisControlPresentation) {
    control.value = status.label.clone();
    control.tooltip = status.tooltip.as_str().into();
    control.busy = status.active();
    control.analysis = Some(status);
}

impl InspectorController {
    pub fn ensure_control_timeline(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
    ) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        if control
            .path
            .starts_with(crate::video::source_images::LAYER_PREFIX)
            && matches!(
                control.kind,
                ControlKind::LayeredBoolean
                    | ControlKind::LayeredVector2
                    | ControlKind::LayeredNumber
            )
        {
            return self.ensure_image_layer_control(target, control);
        }
        let path = control.timeline_path.as_deref().unwrap_or(&control.path);
        let layered = matches!(
            control.kind,
            ControlKind::LayeredNumber
                | ControlKind::LayeredSelector
                | ControlKind::LayeredVector2
                | ControlKind::LayeredVector3
                | ControlKind::LayeredColor
                | ControlKind::LayeredText
                | ControlKind::LayeredDrawing
        );
        if (path.starts_with("/modifiers/") || (path.contains("/alpha_mask/") && layered))
            && let Some(id) = control.target_id
        {
            self.ensure_modifier(target, path, id)?;
        }
        if let Some(id) = control.timeline_id
            && crate::live::automation_id(path).is_none()
        {
            self.ensure_timeline(target, path, id)?;
        }
        Ok(())
    }

    pub fn populate_background_control(
        &self,
        target: &InspectorTarget,
        control: &mut InspectorControl,
        servers: &[String],
    ) -> Result<(), String> {
        if matches!(
            control.action,
            Some(
                crate::InspectorControlAction::SetSam2Server { .. }
                    | crate::InspectorControlAction::SetPuppetServer { .. }
            )
        ) {
            let recent_servers = self
                .app_settings
                .as_ref()
                .map(|store| {
                    shrimply_editor_state::app_settings::snapshot(store).recent_compute_servers
                })
                .unwrap_or_default();
            let mut ordered: Vec<&String> = servers.iter().collect();
            ordered.sort_by_key(|server| {
                recent_servers
                    .iter()
                    .position(|r| r == *server)
                    .unwrap_or(usize::MAX)
            });
            let mut values = vec![String::new()];
            let mut labels = vec![
                if matches!(
                    control.action,
                    Some(crate::InspectorControlAction::SetPuppetServer { .. })
                ) {
                    "Localhost"
                } else {
                    "Automatic"
                }
                .to_owned(),
            ];
            for server in ordered {
                values.push(server.clone());
                labels.push(shrimply_compute_client::server_display_name(server).to_owned());
            }
            if !control.value.is_empty() && !values.contains(&control.value) {
                let display =
                    shrimply_compute_client::server_display_name(&control.value).to_owned();
                values.push(control.value.clone());
                labels.push(shrimply_i18n::text_args(
                    "%{label} (Unavailable)",
                    &[("label", display)],
                ));
            }
            control.values = values;
            control.labels = labels;
            return Ok(());
        }
        match control.kind {
            #[cfg(not(target_arch = "wasm32"))]
            ControlKind::Analysis => {
                let action = control.action.ok_or("analysis control has no action")?;
                let status = self
                    .control_analysis_presentation(target, action, servers)?
                    .ok_or("analysis action has no presentation")?;
                if status.active() {
                    self.observe_analysis_transition(target, action, &status);
                }
                control.sensitive = status.sensitive;
                apply_analysis(control, status);
            }
            #[cfg(not(target_arch = "wasm32"))]
            ControlKind::AudioCache | ControlKind::VisualCache => {
                let id = control.target_id.ok_or("cache control has no target")?;
                let status = crate::audio_cache::cache_analysis(self.observe_cache(target, id));
                if control.kind == ControlKind::VisualCache {
                    control.sensitive &=
                        self.analysis_backend.visual_cache.is_some() || status.active();
                }
                apply_analysis(control, status);
            }
            #[cfg(not(target_arch = "wasm32"))]
            ControlKind::BeatDetection => control.busy = self.audio_beat_detection_loading(target),
            ControlKind::CacheFormat
                if self.analysis_backend.visual_cache_images
                    && matches!(target, InspectorTarget::Item(ItemAddress::Video { .. })) =>
            {
                control.kind = ControlKind::ReadOnly;
                control.value = shrimply_i18n::text("Lossless image frames").into_owned();
                control.values.clear();
                control.labels.clear();
                control.editable = false;
            }
            _ => {}
        }
        Ok(())
    }

    pub fn activate_control(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
        servers: &[String],
    ) -> Result<(), String> {
        if !control.sensitive || !control.action_sensitive {
            return Err("inspector action is unavailable".into());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if matches!(
            control.kind,
            ControlKind::AudioCache | ControlKind::VisualCache
        ) {
            return self.toggle_cache(target, control.target_id.ok_or("cache target is required")?);
        }
        let action = control.action.ok_or("control has no action")?;
        if action == crate::InspectorControlAction::CreateEbiBinFile {
            if *target != InspectorTarget::MediaBin || self.target() != *target {
                return Err("The Media Bin is no longer selected".into());
            }
            return self.create_ebi_bin_file();
        }
        if let Some(result) = self.activate_live_action(target, action) {
            return result;
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(status) = self.control_analysis_presentation(target, action, servers)?
            && !status.sensitive
        {
            return Err("analysis action is unavailable".into());
        }
        match action {
            crate::InspectorControlAction::MeasureLoudness { modifier_id } => {
                self.measure_audio_loudness(target, modifier_id)
            }
            crate::InspectorControlAction::DeleteClipMarker { marker_id } => {
                self.delete_clip_marker(target, marker_id)
            }
            #[cfg(not(target_arch = "wasm32"))]
            crate::InspectorControlAction::ToggleSam2Analysis { modifier_id, .. } => {
                self.toggle_sam2_analysis(target, modifier_id, servers)
            }
            #[cfg(not(target_arch = "wasm32"))]
            crate::InspectorControlAction::ToggleCameraAnalysis => {
                self.toggle_camera_analysis(target, servers)
            }
            _ => self.trigger_video_control_action(target, action),
        }
    }
}
