#[cfg(not(target_arch = "wasm32"))]
use shrimply_visual::sam2::analysis as sam2_analysis;
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect,
    sam2::{Sam2Model, Sam2Modifier, Sam2PointLabel},
};

#[cfg(not(target_arch = "wasm32"))]
use crate::AnalysisControlPresentation;
use crate::{
    InspectorControlAction, InspectorController, InspectorRuntime, InspectorSection,
    InspectorTarget,
    present::{SectionBuilder, UNIT_X, action_button, choice, enum_text, layered_vec2, range},
};

pub const EDIT_COMMIT: &str = "edit-sam2-prompts";
#[cfg(not(target_arch = "wasm32"))]
pub const ANALYZE_TOOLTIP: &str =
    "Precompute compact CPU mask frames so normal playback does not run SAM2";

#[cfg(not(target_arch = "wasm32"))]
pub(crate) type ActiveAnalyses =
    std::collections::HashMap<sam2_analysis::AnalysisTarget, (u64, u64)>;

pub(super) fn presentation(
    address: &shrimply_project_document::project::ItemAddress,
    value: &Sam2Modifier,
    index: usize,
    modifier_id: uuid::Uuid,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    b.add(
        choice(
            b.path("model"),
            "Model",
            enum_text(value.model),
            &[
                ("tiny", "Tiny"),
                ("small", "Small"),
                ("base_plus", "Base+"),
                ("large", "Large"),
            ],
            EDIT_COMMIT,
        )
        .action(InspectorControlAction::SetSam2Model { modifier_id }),
    );
    b.add(
        choice(
            b.path("server"),
            "Server",
            value.server.as_deref().unwrap_or(""),
            &[("", "Automatic")],
            EDIT_COMMIT,
        )
        .action(InspectorControlAction::SetSam2Server { modifier_id }),
    )
    .f32(
        "threshold",
        "Threshold",
        &value.threshold,
        range(-8.0, 8.0, ""),
    )
    .f32(
        "softness",
        "Edge softness",
        &value.softness,
        range(0.0, 8.0, ""),
    );
    for (pi, point) in value.points.iter().enumerate() {
        b.add(
            layered_vec2(
                b.path(&format!("points/{pi}/position")),
                shrimply_i18n::text_args("Point %{number}", &[("number", (pi + 1).to_string())]),
                &point.position,
                runtime,
                UNIT_X,
                (["X", "Y"], false),
                "visual-modifier-vector",
            )
            .action(InspectorControlAction::SetSam2PointPosition {
                modifier_id,
                point_id: point.id,
            }),
        );
        b.add(
            choice(
                b.path(&format!("points/{pi}/label")),
                "Point type",
                enum_text(point.label),
                &[("foreground", "Foreground"), ("background", "Background")],
                EDIT_COMMIT,
            )
            .action(InspectorControlAction::SetSam2PointLabel {
                modifier_id,
                point_id: point.id,
            }),
        );
        b.add(
            action_button(
                b.path(&format!("points/{pi}/remove")),
                "",
                "Remove point",
                "user-trash-symbolic",
                InspectorControlAction::RemoveSam2Point {
                    modifier_id,
                    point_id: point.id,
                },
            )
            .tooltip("Remove point"),
        );
    }
    if let Some(box_prompt) = value.box_prompt {
        b.add(
            action_button(
                b.path("box_prompt/remove"),
                "Box",
                "Remove box",
                "user-trash-symbolic",
                InspectorControlAction::RemoveSam2Box {
                    modifier_id,
                    box_id: box_prompt.id,
                },
            )
            .tooltip("Remove box"),
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let can_analyze = !value.points.is_empty() || value.box_prompt.is_some();
        let prompt_signature = value.prompt_signature();
        let analysis = sam2_analysis_control(
            &sam2_analysis::AnalysisTarget {
                address: address.clone(),
                modifier_id,
            },
            value.analysis_generation,
            prompt_signature,
            can_analyze,
        );
        b.add(super::modifier_analysis_control(
            b.path("analyze"),
            analysis,
            InspectorControlAction::ToggleSam2Analysis {
                modifier_id,
                generation: value.analysis_generation,
                prompt_signature,
                can_analyze,
            },
        ));
    }
    #[cfg(target_arch = "wasm32")]
    let _ = address;
    b.toggle("invert", "Invert", value.invert, EDIT_COMMIT);
    b.finish(Some(modifier_id))
}

#[cfg(not(target_arch = "wasm32"))]
pub fn sam2_analysis_control(
    target: &sam2_analysis::AnalysisTarget,
    generation: u64,
    prompt_signature: u64,
    can_analyze: bool,
) -> AnalysisControlPresentation {
    use shrimply_resource_pipeline::process::ProcessState;
    let state = match sam2_analysis::get_for_prompt(target, generation, prompt_signature) {
        Some(sam2_analysis::Status::Running {
            message,
            completed_frames,
            total_frames,
            ..
        }) => ProcessState::running(message, completed_frames, total_frames),
        Some(sam2_analysis::Status::Complete { .. }) => ProcessState::Ready,
        Some(sam2_analysis::Status::Failed(error)) => ProcessState::Failed(error),
        Some(sam2_analysis::Status::Cancelling) => ProcessState::Cancelling,
        Some(sam2_analysis::Status::Cancelled) => ProcessState::Cancelled,
        None => ProcessState::Idle,
    };
    AnalysisControlPresentation::from_process(
        state,
        ANALYZE_TOOLTIP,
        can_analyze,
        "Analyze",
        "Reanalyze",
        "Cancelled",
    )
}

impl InspectorController {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn poll_sam2_analysis(&self) -> bool {
        let changed = {
            let mut active = self.sam2_analysis_transitions.borrow_mut();
            let prev = active.len();
            active.retain(|target, (generation, sig)| {
                matches!(
                    sam2_analysis::get_for_prompt(target, *generation, *sig),
                    Some(sam2_analysis::Status::Running { .. } | sam2_analysis::Status::Cancelling)
                )
            });
            prev != active.len()
        };
        if changed {
            self.refresh_analysis_output();
        }
        changed
    }

    pub fn set_sam2_model(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        model: Sam2Model,
    ) -> Result<(), String> {
        self.edit_sam2(target, modifier_id, true, |sam2| {
            let changed = sam2.model != model;
            sam2.model = model;
            Ok(changed)
        })
    }

    pub fn set_sam2_server(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        server: Option<String>,
    ) -> Result<(), String> {
        if let Some(url) = server.as_deref() {
            let qualified = shrimply_compute_client::qualified_compute_model(url, "sam2");
            self.record_compute_usage(&qualified);
        }
        self.edit_sam2(target, modifier_id, false, |sam2| {
            let changed = sam2.server != server;
            sam2.server = server;
            Ok(changed)
        })
    }

    pub fn set_sam2_point_position(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        point_id: uuid::Uuid,
        first: f64,
        second: f64,
    ) -> Result<(), String> {
        if !(0.0..=1.0).contains(&first) || !(0.0..=1.0).contains(&second) {
            return Err("SAM2 point coordinates must be between 0 and 1".into());
        }
        let path = {
            let project = self.project.borrow();
            let item = project
                .video_item(crate::timeline::video_item_address(target)?)
                .ok_or("SAM2 item is no longer available")?;
            let (mi, modifier) = item
                .modifiers
                .iter()
                .enumerate()
                .find(|(_, m)| m.id == modifier_id)
                .ok_or("SAM2 modifier is no longer available")?;
            let ModifierEffect::Raster(effect) = &modifier.effect else {
                return Err("SAM2 modifier is no longer available".into());
            };
            let RasterModifierEffect::Sam2(sam2) = &**effect else {
                return Err("SAM2 modifier is no longer available".into());
            };
            let pi = sam2
                .points
                .iter()
                .position(|p| p.id == point_id)
                .ok_or("SAM2 point is no longer available")?;
            format!("/modifiers/{mi}/effect/effect/config/points/{pi}/position")
        };
        self.set_vector2_value(
            target,
            &path,
            first,
            second,
            crate::InspectorCommit::Coalesced(EDIT_COMMIT),
        )
    }

    pub fn set_sam2_point_label(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        point_id: uuid::Uuid,
        label: Sam2PointLabel,
    ) -> Result<(), String> {
        self.edit_sam2(target, modifier_id, false, |sam2| {
            let point = sam2
                .points
                .iter_mut()
                .find(|p| p.id == point_id)
                .ok_or("SAM2 point is no longer available")?;
            let changed = point.label != label;
            point.label = label;
            Ok(changed)
        })
    }

    pub fn remove_sam2_point(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        point_id: uuid::Uuid,
    ) -> Result<(), String> {
        self.edit_sam2(target, modifier_id, false, |sam2| {
            let i = sam2
                .points
                .iter()
                .position(|p| p.id == point_id)
                .ok_or("SAM2 point is no longer available")?;
            sam2.points.remove(i);
            if sam2.points.is_empty() && sam2.box_prompt.is_none() {
                sam2.seed_position = None;
            }
            Ok(true)
        })
    }

    pub fn remove_sam2_box(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        box_id: uuid::Uuid,
    ) -> Result<(), String> {
        self.edit_sam2(target, modifier_id, false, |sam2| {
            if sam2.box_prompt.is_none_or(|b| b.id != box_id) {
                return Err("SAM2 box is no longer available".into());
            }
            sam2.box_prompt = None;
            if sam2.points.is_empty() {
                sam2.seed_position = None;
            }
            Ok(true)
        })
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn toggle_sam2_analysis(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        servers: &[String],
    ) -> Result<(), String> {
        let analysis_target = sam2_analysis::AnalysisTarget {
            address: crate::timeline::video_item_address(target)?.clone(),
            modifier_id,
        };
        let mut project = self.project.borrow_mut();
        let sam2 = Self::modifier_mut(
            &mut project,
            target,
            modifier_id,
            "SAM2 modifier is no longer available",
            super::extract_raster!(Sam2),
        )?;
        let (generation, sig) = (sam2.analysis_generation, sam2.prompt_signature());
        if let Some((run_id, _)) = sam2_analysis::active_run(&analysis_target, generation, sig)
            && sam2_analysis::cancel(&analysis_target, run_id)
        {
            drop(project);
            self.refresh_analysis_output();
            return Ok(());
        }
        if sam2.points.is_empty() && sam2.box_prompt.is_none() {
            return Err("SAM2 analysis requires a point or box prompt".into());
        }
        let recent_servers = self
            .app_settings
            .as_ref()
            .map(|store| {
                shrimply_editor_state::app_settings::snapshot(store).recent_compute_servers
            })
            .unwrap_or_default();
        let server_url = sam2
            .server
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                recent_servers
                    .iter()
                    .find(|s| servers.contains(s))
                    .cloned()
                    .or_else(|| servers.first().cloned())
            })
            .ok_or("Configure an Inference Server in Settings")?;
        self.record_compute_usage(&shrimply_compute_client::qualified_compute_model(
            &server_url,
            "sam2",
        ));
        let next_gen = generation.wrapping_add(1).max(1);
        sam2.analysis_generation = next_gen;
        shrimply_project_document::project::commit_edit(&project, EDIT_COMMIT);
        drop(project);
        sam2_analysis::start(
            analysis_target.clone(),
            next_gen,
            sam2_analysis::Status::Running {
                message: "Sending request…".into(),
                completed_frames: 0,
                total_frames: 0,
                prompt_signature: sig,
                server_url,
            },
        );
        self.sam2_analysis_transitions
            .borrow_mut()
            .insert(analysis_target, (next_gen, sig));
        self.refresh_analysis_output();
        Ok(())
    }

    fn edit_sam2(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        invalidate: bool,
        edit: impl FnOnce(&mut Sam2Modifier) -> Result<bool, String>,
    ) -> Result<(), String> {
        #[cfg(not(target_arch = "wasm32"))]
        let analysis_target = sam2_analysis::AnalysisTarget {
            address: crate::timeline::video_item_address(target)?.clone(),
            modifier_id,
        };
        #[cfg(target_arch = "wasm32")]
        let _ = invalidate;
        self.edit_visual_modifier(
            target,
            modifier_id,
            EDIT_COMMIT,
            "SAM2 modifier is no longer available",
            super::extract_raster!(Sam2),
            |sam2| {
                if !edit(sam2)? {
                    return Ok(false);
                }
                #[cfg(not(target_arch = "wasm32"))]
                if invalidate {
                    sam2_analysis::invalidate_if_stale(
                        &analysis_target,
                        sam2.analysis_generation,
                        sam2.prompt_signature(),
                    );
                }
                Ok(true)
            },
        )
    }
}
