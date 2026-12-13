//! Initialize typed control storage independently of its native widget toolkit.
use shrimply_project_document::project::ItemAddress;

use crate::{ControlKind, InspectorControl, InspectorController, InspectorTarget};

impl InspectorController {
    pub fn ensure_control_timeline(
        &self,
        target: &InspectorTarget,
        control: &InspectorControl,
    ) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        if control.kind == ControlKind::LayeredBoolean
            && control.path.starts_with("/content/layers/")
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
        let modifier = path.starts_with("/modifiers/");
        let mask = path.contains("/alpha_mask/");
        if (modifier || (mask && layered))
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
        server_url: &str,
    ) -> Result<(), String> {
        match control.kind {
            #[cfg(not(target_arch = "wasm32"))]
            ControlKind::Analysis => {
                let status = self
                    .control_analysis_presentation(
                        target,
                        control.action.ok_or("analysis control has no action")?,
                        server_url,
                    )?
                    .ok_or("analysis action has no presentation")?;
                if status.active() {
                    self.observe_analysis_transition(
                        target,
                        control.action.expect("analysis action was resolved"),
                        &status,
                    );
                }
                control.sensitive = status.sensitive;
                control.busy = status.active();
                control.value = status.label.clone();
                control.tooltip = status.tooltip.as_str().into();
                control.analysis = Some(status);
            }
            #[cfg(not(target_arch = "wasm32"))]
            ControlKind::AudioCache | ControlKind::VisualCache => {
                let id = control.target_id.ok_or("cache control has no target")?;
                let status = self.observe_cache(target, id);
                let status = crate::audio_cache::cache_analysis(status);
                if control.kind == ControlKind::VisualCache {
                    control.sensitive &=
                        self.analysis_backend.visual_cache.is_some() || status.active();
                }
                control.value = status.label.clone();
                control.tooltip = status.tooltip.as_str().into();
                control.busy = status.active();
                control.analysis = Some(status);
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
        server_url: &str,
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
        if let Some(status) = self.control_analysis_presentation(target, action, server_url)?
            && !status.sensitive
        {
            return Err("analysis action is unavailable".into());
        }
        match action {
            #[cfg(not(target_arch = "wasm32"))]
            crate::InspectorControlAction::ToggleSam2Analysis { modifier_id, .. } => {
                self.toggle_sam2_analysis(target, modifier_id, server_url.into())
            }
            #[cfg(not(target_arch = "wasm32"))]
            crate::InspectorControlAction::ToggleCameraAnalysis => {
                self.toggle_camera_analysis(target, server_url.into())
            }
            _ => self.trigger_video_control_action(target, action),
        }
    }
}
