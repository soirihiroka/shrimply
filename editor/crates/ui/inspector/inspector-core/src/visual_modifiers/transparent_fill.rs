#[cfg(not(target_arch = "wasm32"))]
use shrimply_visual_core::transparent_fill::analysis::{self as transparent_fill_analysis, Status};
use shrimply_visual_modifiers::transparent_fill::{MAXIMUM_GAP, TransparentFillModifier};
#[cfg(not(target_arch = "wasm32"))]
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect};

#[cfg(not(target_arch = "wasm32"))]
use crate::{
    AnalysisControlPresentation,
    model::{AnalysisTransitionKey, CachedTransparentFillStatus},
};
use crate::{
    ControlKind, InspectorControl, InspectorControlAction, InspectorController, InspectorRuntime,
    InspectorSection, InspectorTarget,
    present::{SectionBuilder, UNIT, UNIT_X, action_button, int_range},
};

pub const EDIT_COMMIT: &str = "edit-transparent-fill";
#[cfg(not(target_arch = "wasm32"))]
pub const ANALYZE_TOOLTIP: &str = "Precompute exact one-bit transparency masks for every frame";

pub(super) fn presentation(
    value: &TransparentFillModifier,
    index: usize,
    modifier_id: uuid::Uuid,
    #[cfg(not(target_arch = "wasm32"))] status: Status,
    runtime: InspectorRuntime,
) -> InspectorSection {
    let mut b = SectionBuilder::new(format!("/modifiers/{index}/effect/effect/config"), runtime);
    b.f32("tolerance", "Tolerance", &value.tolerance, UNIT);
    b.add(
        InspectorControl::new(ControlKind::Number, b.path("maximum_gap"), "Maximum gap")
            .value(value.maximum_gap.to_string())
            .number(int_range(0.0, f64::from(MAXIMUM_GAP), ""))
            .integer()
            .tooltip("0 disables gap closing; positive values set the maximum gap in pixels")
            .live_commit(EDIT_COMMIT),
    );
    for (pi, point) in value.points.iter().enumerate() {
        b.vec2(
            &format!("points/{pi}/position"),
            &shrimply_i18n::text_args("Point %{number}", &[("number", (pi + 1).to_string())]),
            &point.position,
            UNIT_X,
            false,
        );
        b.add(
            action_button(
                b.path(&format!("points/{pi}/remove")),
                "",
                "Remove point",
                "user-trash-symbolic",
                InspectorControlAction::RemoveTransparentFillPoint {
                    modifier_id,
                    point_id: point.id,
                },
            )
            .tooltip("Remove point"),
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    b.add(super::modifier_analysis_control(
        b.path("analyze"),
        analysis_status(status, !value.points.is_empty()),
        InspectorControlAction::ToggleTransparentFillAnalysis { modifier_id },
    ));
    b.finish(Some(modifier_id))
}

#[cfg(not(target_arch = "wasm32"))]
fn analysis_status(status: Status, can_analyze: bool) -> AnalysisControlPresentation {
    use shrimply_resource_pipeline::process::ProcessState;
    let state = match status {
        Status::Running { completed, total } => {
            ProcessState::running("Analyzing…", completed, total)
        }
        Status::Complete => ProcessState::Ready,
        Status::Failed(error) => ProcessState::Failed(error),
        Status::Cancelled => ProcessState::Cancelled,
        Status::Missing => ProcessState::Idle,
    };
    AnalysisControlPresentation::from_process(
        state,
        ANALYZE_TOOLTIP,
        can_analyze,
        "Analyze",
        "Reanalyze",
        "Analyze",
    )
}

impl InspectorController {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn poll_transparent_fill_analysis(&self) -> bool {
        self.retain_analysis_transitions();
        let active: Vec<_> = self.analysis_transitions.borrow().keys().cloned().collect();
        let mut finished = false;
        for key in active {
            let status = self
                .transparent_fill_prepared_status(
                    &InspectorTarget::Item(key.item.clone()),
                    key.modifier_id,
                )
                .map(|p| transparent_fill_analysis::status_prepared(&p));
            if !matches!(status, Ok(Status::Running { .. })) {
                self.analysis_transitions.borrow_mut().remove(&key);
                finished = true;
            }
        }
        if finished {
            self.refresh_analysis_output();
        }
        finished
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn retain_analysis_transitions(&self) {
        let project = self.project.borrow();
        self.analysis_transitions
            .borrow_mut()
            .retain(|k, generation| {
                transparent_fill_modifier_at(&project, &k.item, k.modifier_id)
                    .is_some_and(|fill| fill.analysis_generation == *generation)
            });
        self.transparent_fill_statuses.borrow_mut().retain(|k, _| {
            transparent_fill_modifier_at(&project, &k.item, k.modifier_id).is_some()
        });
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn observe_analysis_transition(
        &self,
        target: &InspectorTarget,
        action: InspectorControlAction,
        presentation: &AnalysisControlPresentation,
    ) -> bool {
        if action == InspectorControlAction::ToggleCameraAnalysis {
            let Ok(item) = crate::timeline::video_item_address(target) else {
                return false;
            };
            let mut active = self.camera_analysis_transitions.borrow_mut();
            return if presentation.active() {
                active.insert(item.clone());
                false
            } else {
                active.remove(item)
            };
        }
        let InspectorControlAction::ToggleTransparentFillAnalysis { modifier_id } = action else {
            return false;
        };
        let Ok(item) = crate::timeline::video_item_address(target).cloned() else {
            return false;
        };
        let key = AnalysisTransitionKey {
            item: item.clone(),
            modifier_id,
        };
        let Some(generation) =
            transparent_fill_modifier_at(&self.project.borrow(), &item, modifier_id)
                .map(|f| f.analysis_generation)
        else {
            self.analysis_transitions.borrow_mut().remove(&key);
            return false;
        };
        let mut transitions = self.analysis_transitions.borrow_mut();
        if presentation.active() {
            transitions.insert(key, generation);
            return false;
        }
        let finished = presentation.terminal && transitions.get(&key) == Some(&generation);
        transitions.remove(&key);
        finished
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn transparent_fill_analysis_control(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
    ) -> Result<AnalysisControlPresentation, String> {
        let status = transparent_fill_analysis::status_prepared(
            &self.transparent_fill_prepared_status(target, modifier_id)?,
        );
        let project = self.project.borrow();
        let fill = transparent_fill_modifier_at(
            &project,
            crate::timeline::video_item_address(target)?,
            modifier_id,
        )
        .ok_or("Transparent Fill modifier is no longer available")?;
        Ok(analysis_status(status, !fill.points.is_empty()))
    }

    pub fn remove_transparent_fill_point(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        point_id: uuid::Uuid,
    ) -> Result<(), String> {
        self.edit_visual_modifier(
            target,
            modifier_id,
            EDIT_COMMIT,
            "Transparent Fill modifier is no longer available",
            super::extract_raster!(TransparentFill),
            |fill| {
                let i = fill
                    .points
                    .iter()
                    .position(|p| p.id == point_id)
                    .ok_or("Transparent Fill point is no longer available")?;
                fill.points.remove(i);
                Ok(true)
            },
        )
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn toggle_transparent_fill_analysis(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
    ) -> Result<(), String> {
        let address = crate::timeline::video_item_address(target)?.clone();
        let active_run = transparent_fill_analysis::active_run_prepared(
            &self.transparent_fill_prepared_status(target, modifier_id)?,
        );
        if let Some(run_id) = active_run
            && transparent_fill_analysis::cancel(run_id)
        {
            return Ok(());
        }
        let analyze = self
            .analysis_backend
            .transparent_fill
            .ok_or("Transparent Fill analysis is unavailable on this renderer")?;
        let mut project = self.project.borrow_mut();
        let fill = Self::modifier_mut(
            &mut project,
            target,
            modifier_id,
            "Transparent Fill modifier is no longer available",
            super::extract_raster!(TransparentFill),
        )?;
        if fill.points.is_empty() {
            return Err("Transparent Fill analysis requires at least one point".into());
        }
        fill.analysis_generation = fill.analysis_generation.wrapping_add(1).max(1);
        let generation = fill.analysis_generation;
        shrimply_project_document::project::commit_edit(&project, EDIT_COMMIT);
        let snapshot = project.clone();
        drop(project);
        let result = analyze(snapshot, &address, modifier_id).map(drop);
        let key = AnalysisTransitionKey {
            item: address,
            modifier_id,
        };
        if result.is_ok() {
            self.analysis_transitions
                .borrow_mut()
                .insert(key, generation);
        } else {
            self.analysis_transitions.borrow_mut().remove(&key);
        }
        self.refresh_analysis_output();
        result
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn transparent_fill_prepared_status(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
    ) -> Result<transparent_fill_analysis::PreparedStatus, String> {
        let item = crate::timeline::video_item_address(target)?.clone();
        let key = AnalysisTransitionKey {
            item: item.clone(),
            modifier_id,
        };
        let revision = crate::model::player_snapshot(&self.player_state).revision;
        if let Some(cached) = self
            .transparent_fill_statuses
            .borrow()
            .get(&key)
            .filter(|c| c.revision == revision)
        {
            return Ok(cached.prepared.clone());
        }
        let prepared =
            transparent_fill_analysis::prepare_status(&self.project.borrow(), &item, modifier_id)?;
        self.transparent_fill_statuses.borrow_mut().insert(
            key,
            CachedTransparentFillStatus {
                revision,
                prepared: prepared.clone(),
            },
        );
        Ok(prepared)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn transparent_fill_modifier_at<'a>(
    project: &'a shrimply_project_document::project::Project,
    address: &shrimply_project_document::project::ItemAddress,
    modifier_id: uuid::Uuid,
) -> Option<&'a TransparentFillModifier> {
    project
        .video_item(address)?
        .modifiers
        .iter()
        .find(|m| m.id == modifier_id)
        .and_then(|m| match &m.effect {
            ModifierEffect::Raster(e) => match &**e {
                RasterModifierEffect::TransparentFill(fill) => Some(fill),
                _ => None,
            },
            _ => None,
        })
}
