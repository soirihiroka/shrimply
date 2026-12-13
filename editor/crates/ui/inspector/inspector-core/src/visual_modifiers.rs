use shrimply_editor_state::player_state::{self, ProjectChange};
use shrimply_project_document::project::{ItemAddress, Time, VideoItem, VisualModifier};
use shrimply_property_model::modifier_model::ModifierModel;
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_visual_modifiers::{
    ModifierEffect, RasterModifierEffect, VectorModifierEffect, VisualKind,
};

use crate::{
    AnalysisControlPresentation, ControlKind, InspectorControl, InspectorControlAction,
    InspectorController, InspectorRuntime, InspectorSection, InspectorTarget, LayeredState,
    NumberSpec, TextKeyframeCommits,
};

mod cache;
pub(crate) use cache::ActiveVisualCaches;
mod color_grading;
mod dithering;
mod mask;
mod object_3d;
mod present;
mod sam2;
#[cfg(not(target_arch = "wasm32"))]
pub use sam2::sam2_analysis_control;
mod shape_3d;
mod text_3d;
mod transparent_fill;
mod vectorize;

pub use crate::alpha_mask::AlphaMaskPresentation as VisualModifierAlphaMaskPresentation;
#[cfg(not(target_arch = "wasm32"))]
pub use cache::visual_cache_status;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use sam2::ActiveAnalyses as ActiveSam2Analyses;
pub use sam2::{ANALYZE_TOOLTIP as SAM2_ANALYZE_TOOLTIP, EDIT_COMMIT as SAM2_EDIT_COMMIT};
pub use transparent_fill::EDIT_COMMIT as TRANSPARENT_FILL_EDIT_COMMIT;

const TEXT_3D_KEYFRAME_COMMITS: TextKeyframeCommits = TextKeyframeCommits {
    toggle: "3d-text-keyframes",
    add: "add-3d-text-keyframe",
    delete: "delete-3d-text-keyframe",
    move_keyframe: "move-3d-text-keyframe",
    paste: "paste-3d-text-keyframes",
    interpolation: "3d-text-interpolation",
    text_interpolation: "3d-text-change-interpolation",
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VisualModifierChoice {
    pub key: String,
    pub label: &'static str,
    pub search_text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VisualModifierPresentation {
    pub id: uuid::Uuid,
    pub index: usize,
    pub title: &'static str,
    pub enabled: bool,
    pub default_effect: serde_json::Value,
    pub can_move_up: bool,
    pub can_move_down: bool,
    pub can_remove: bool,
    pub body: Option<InspectorSection>,
    pub alpha_mask: Option<VisualModifierAlphaMaskPresentation>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VisualModifierChainAction {
    MoveUp,
    MoveDown,
    Remove,
}

pub fn visual_modifier_presentations(
    project: &shrimply_project_document::project::Project,
    address: &ItemAddress,
    item: &VideoItem,
    runtime: InspectorRuntime,
) -> Vec<VisualModifierPresentation> {
    item.modifiers
        .iter()
        .enumerate()
        .map(|(index, modifier)| VisualModifierPresentation {
            id: modifier.id,
            index,
            title: modifier.effect.display_name(),
            enabled: modifier.enabled,
            default_effect: serde_json::to_value(default_visual_modifier_effect(&modifier.effect))
                .expect("visual modifier effect must serialize"),
            can_move_up: visual_modifier_action_valid(
                item,
                modifier.id,
                VisualModifierChainAction::MoveUp,
            ),
            can_move_down: visual_modifier_action_valid(
                item,
                modifier.id,
                VisualModifierChainAction::MoveDown,
            ),
            can_remove: visual_modifier_action_valid(
                item,
                modifier.id,
                VisualModifierChainAction::Remove,
            ),
            body: present::effect_body(
                project,
                address,
                item,
                &modifier.effect,
                index,
                modifier.id,
                runtime,
            ),
            alpha_mask: matches!(
                modifier.effect,
                ModifierEffect::Raster(ref effect)
                    if !matches!(&**effect, RasterModifierEffect::Cache(_))
            )
            .then(|| {
                crate::alpha_mask::presentation(
                    modifier.alpha_mask.as_ref(),
                    &format!("/modifiers/{index}/alpha_mask"),
                    Some(modifier.id),
                    crate::alpha_mask::preview_focus(
                        item.id,
                        shrimply_project_document::project::VisualAlphaMaskTarget::Modifier(
                            modifier.id,
                        ),
                        true,
                    ),
                    runtime,
                )
            }),
        })
        .collect()
}

pub(crate) fn visual_modifier_color<'a>(
    item: &'a VideoItem,
    path: &str,
    timeline_id: uuid::Uuid,
) -> Option<&'a TimelineValue<shrimply_property_model::Color<u8>>> {
    visual_modifier_at_path(item, path)?.0.effect.color(timeline_id)
}

pub(crate) fn visual_modifier_color_by_id(
    item: &VideoItem,
    timeline_id: uuid::Uuid,
) -> Option<&TimelineValue<shrimply_property_model::Color<u8>>> {
    item.modifiers
        .iter()
        .find_map(|modifier| modifier.effect.color(timeline_id))
}

pub(crate) fn visual_modifier_number<'a>(
    item: &'a VideoItem,
    path: &str,
    id: uuid::Uuid,
) -> Option<&'a TimelineValue<f32>> {
    visual_modifier_at_path(item, path)?.0.number(id)
}

pub(crate) fn visual_modifier_matches(item: &VideoItem, path: &str, id: uuid::Uuid) -> bool {
    visual_modifier_at_path(item, path).is_some_and(|(modifier, _)| modifier.id == id)
}

pub(crate) fn visual_modifier_vector2<'a>(
    item: &'a VideoItem,
    path: &str,
    id: uuid::Uuid,
) -> Option<&'a TimelineValue<panko::Vec2>> {
    visual_modifier_at_path(item, path)?.0.number2(id)
}

pub(crate) fn visual_modifier_vector3<'a>(
    item: &'a VideoItem,
    path: &str,
    id: uuid::Uuid,
) -> Option<&'a TimelineValue<panko::Vec3>> {
    visual_modifier_at_path(item, path)?.0.effect.number3(id)
}

pub(crate) fn set_visual_modifier_field(
    item: &mut VideoItem,
    path: &str,
    text: &str,
) -> Option<Result<bool, String>> {
    text_3d::set_field(item, path, text)
        .or_else(|| shape_3d::set_field(item, path, text))
        .or_else(|| vectorize::set_field(item, path, text))
        .or_else(|| color_grading::set_field(item, path, text))
}

pub(crate) fn visual_modifier_text<'a>(
    item: &'a VideoItem,
    path: &str,
    id: uuid::Uuid,
) -> Option<&'a TimelineValue<String>> {
    visual_modifier_at_path(item, path)?.0.effect.text(id)
}

macro_rules! step_timeline_lookup {
    ($fn_name:ident, $ty:ty, $field:literal, |$effect:ident| $extract:expr) => {
        pub(crate) fn $fn_name<'a>(
            item: &'a VideoItem,
            path: &str,
            id: uuid::Uuid,
        ) -> Option<&'a TimelineValue<$ty>> {
            let (modifier, field) = visual_modifier_at_path(item, path)?;
            if field != $field {
                return None;
            }
            let $effect = &modifier.effect;
            let timeline: &TimelineValue<$ty> = $extract?;
            (timeline.id == id).then_some(timeline)
        }
    };
}

step_timeline_lookup!(
    erode_dilate_operation,
    shrimply_visual_modifiers::erode_dilate::ErodeDilateOperation,
    "effect/effect/config/operation",
    |effect| match effect {
        ModifierEffect::Raster(e) => match &**e {
            RasterModifierEffect::ErodeDilate(v) => Some(&v.operation),
            _ => None,
        },
        _ => None,
    }
);
step_timeline_lookup!(
    halftone_mode,
    shrimply_visual_modifiers::halftone::HalftoneMode,
    "effect/effect/config/mode",
    |effect| match effect {
        ModifierEffect::Raster(e) => match &**e {
            RasterModifierEffect::Halftone(v) => Some(&v.mode),
            _ => None,
        },
        _ => None,
    }
);
step_timeline_lookup!(
    kuwahara_version_timeline,
    shrimply_visual_modifiers::kuwahara::KuwaharaVersion,
    "effect/effect/config/version",
    |effect| match effect {
        ModifierEffect::Raster(e) => match &**e {
            RasterModifierEffect::Kuwahara(v) => Some(&v.version),
            _ => None,
        },
        _ => None,
    }
);
step_timeline_lookup!(
    rasterize_sample_method_timeline,
    shrimply_property_model::VideoSampleMethod,
    "effect/effect/sample_method",
    |effect| match effect {
        ModifierEffect::Rasterize(v) => Some(&v.sample_method),
        _ => None,
    }
);
step_timeline_lookup!(
    repeat_offset_axis_timeline,
    shrimply_visual_modifiers::repeat::RepeatOffsetAxis,
    "effect/effect/config/row_offset_axis",
    |effect| match effect {
        ModifierEffect::Vector(e) => match &**e {
            VectorModifierEffect::Repeat(v) => Some(&v.row_offset_axis),
            _ => None,
        },
        _ => None,
    }
);
step_timeline_lookup!(
    sampling_method_timeline,
    shrimply_property_model::VideoSampleMethod,
    "effect/effect/config/method",
    |effect| match effect {
        ModifierEffect::Raster(e) => match &**e {
            RasterModifierEffect::Sampling(v) => Some(&v.method),
            _ => None,
        },
        _ => None,
    }
);
step_timeline_lookup!(
    texture_bounds_address_mode_timeline,
    shrimply_property_model::TextureAddressMode,
    "effect/effect/config/address_mode",
    |effect| match effect {
        ModifierEffect::Raster(e) => match &**e {
            RasterModifierEffect::TextureBounds(v) => Some(&v.address_mode),
            _ => None,
        },
        _ => None,
    }
);
step_timeline_lookup!(
    dithering_pattern,
    shrimply_visual_modifiers::dithering::DitheringPattern,
    "effect/effect/config/pattern",
    |effect| match effect {
        ModifierEffect::Raster(e) => match &**e {
            RasterModifierEffect::Dithering(v) => Some(&v.pattern),
            _ => None,
        },
        _ => None,
    }
);
step_timeline_lookup!(
    dithering_color_mode,
    shrimply_visual_modifiers::dithering::DitheringColorMode,
    "effect/effect/config/color_mode",
    |effect| match effect {
        ModifierEffect::Raster(e) => match &**e {
            RasterModifierEffect::Dithering(v) => Some(&v.color_mode),
            _ => None,
        },
        _ => None,
    }
);
step_timeline_lookup!(
    mask_mode,
    shrimply_visual_modifiers::mask::MaskMode,
    "effect/effect/config/mode",
    |effect| match effect {
        ModifierEffect::Raster(e) => match &**e {
            RasterModifierEffect::Mask(v) => Some(&v.mode),
            _ => None,
        },
        _ => None,
    }
);

pub(crate) fn is_sampling_method(item: &VideoItem, path: &str) -> bool {
    visual_modifier_at_path(item, path).is_some_and(|(m, field)| {
        field == "effect/effect/config/method"
            && matches!(&m.effect, ModifierEffect::Raster(e) if matches!(&**e, RasterModifierEffect::Sampling(_)))
    })
}

pub(crate) fn is_mask_mode(item: &VideoItem, path: &str) -> bool {
    visual_modifier_at_path(item, path).is_some_and(|(m, field)| {
        field == "effect/effect/config/mode"
            && matches!(&m.effect, ModifierEffect::Raster(e) if matches!(&**e, RasterModifierEffect::Mask(_)))
    })
}

pub(crate) fn visual_modifier_at_path<'a, 'b>(
    item: &'a VideoItem,
    path: &'b str,
) -> Option<(&'a VisualModifier, &'b str)> {
    let (index, field) = path.strip_prefix("/modifiers/")?.split_once('/')?;
    Some((item.modifiers.get(index.parse::<usize>().ok()?)?, field))
}

pub fn default_visual_modifier_effect(effect: &ModifierEffect) -> ModifierEffect {
    if let ModifierEffect::Raster(effect) = effect {
        match &**effect {
            RasterModifierEffect::Transform(_) => {
                return ModifierEffect::raster(RasterModifierEffect::Transform(Default::default()));
            }
            RasterModifierEffect::Opacity(_) => {
                return ModifierEffect::raster(RasterModifierEffect::Opacity(Default::default()));
            }
            _ => {}
        }
    }
    let key = visual_modifier_key(effect);
    ModifierEffect::catalog()
        .find(|candidate| visual_modifier_key(candidate) == key)
        .expect("every visual modifier effect must have a catalog default")
}

pub(super) fn modifier_scalar_control(
    path: String,
    label: impl Into<String>,
    timeline: &TimelineValue<f32>,
    runtime: InspectorRuntime,
    number: NumberSpec,
    rotating: bool,
) -> InspectorControl {
    let value = timeline.value_at(runtime.local_time.unwrap_or(Time::ZERO));
    let control = InspectorControl::new(ControlKind::LayeredNumber, path.clone(), label)
        .value(value.to_string())
        .number(number)
        .width_characters(8)
        .layered(path, LayeredState::from(timeline))
        .timeline(
            timeline.id,
            crate::transform::scalar_graph(timeline, value, runtime),
        )
        .live_commit("visual-modifier-value");
    if rotating {
        control.rotating_icon("go-up-symbolic", 0.0)
    } else {
        control
    }
}

pub(super) fn modifier_vector2_control(
    path: String,
    label: impl Into<String>,
    timeline: &TimelineValue<panko::Vec2>,
    runtime: InspectorRuntime,
    number: NumberSpec,
    lock: bool,
) -> InspectorControl {
    let value = timeline.value_at(runtime.local_time.unwrap_or(Time::ZERO));
    let control = InspectorControl::new(ControlKind::LayeredVector2, path.clone(), label)
        .components(vec![value.x.to_string(), value.y.to_string()])
        .number(number)
        .width_characters(7)
        .prefixes(["X", "Y"])
        .layered(path, LayeredState::from(timeline))
        .timeline(
            timeline.id,
            crate::transform::vector_speed_graph(timeline, runtime),
        )
        .live_commit("visual-modifier-vector");
    if lock { control.lock() } else { control }
}

pub(super) fn modifier_vector3_control(
    path: String,
    label: impl Into<String>,
    timeline: &TimelineValue<panko::Vec3>,
    runtime: InspectorRuntime,
    number: NumberSpec,
    lock: bool,
    rotating: bool,
) -> InspectorControl {
    let value = timeline.value_at(runtime.local_time.unwrap_or(Time::ZERO));
    let control = InspectorControl::new(ControlKind::LayeredVector3, path.clone(), label)
        .components(vec![
            value.x.to_string(),
            value.y.to_string(),
            value.z.to_string(),
        ])
        .number(number)
        .width_characters(5)
        .prefixes(["X", "Y", "Z"])
        .layered(path, LayeredState::from(timeline))
        .timeline(timeline.id, vector3_speed_graph(timeline, runtime))
        .live_commit("visual-modifier-vector");
    let control = if lock { control.lock() } else { control };
    if rotating {
        control.rotating_icon("go-up-symbolic", 0.0)
    } else {
        control
    }
}

pub(super) fn modifier_color_control(
    path: String,
    label: impl Into<String>,
    timeline: &TimelineValue<shrimply_property_model::Color<u8>>,
    runtime: InspectorRuntime,
) -> InspectorControl {
    let value = timeline.value_at(runtime.local_time.unwrap_or(Time::ZERO));
    InspectorControl::new(ControlKind::LayeredColor, path.clone(), label)
        .components(vec![
            value.r.to_string(),
            value.g.to_string(),
            value.b.to_string(),
            value.a.to_string(),
        ])
        .layered(path, LayeredState::from(timeline))
        .timeline(
            timeline.id,
            crate::timeline_color::speed_graph(timeline, runtime),
        )
        .live_commit("visual-modifier-color")
}

pub(super) fn modifier_boolean_control(
    path: String,
    label: impl Into<String>,
    value: bool,
    commit: &'static str,
) -> InspectorControl {
    InspectorControl::new(ControlKind::Boolean, path, label)
        .value(value.to_string())
        .immediate_commit(commit)
}

pub(super) fn modifier_analysis_control(
    path: String,
    status: AnalysisControlPresentation,
    action: InspectorControlAction,
) -> InspectorControl {
    let mut control = InspectorControl::new(ControlKind::Analysis, path, "")
        .value(status.label.clone())
        .components(vec![
            status.progress.to_string(),
            u8::from(status.running).to_string(),
            u8::from(status.cancelling).to_string(),
            u8::from(status.suggested).to_string(),
        ])
        .sensitive(status.sensitive)
        .tooltip(status.tooltip.as_str())
        .busy(status.running || status.cancelling)
        .action(action);
    control.analysis = Some(status);
    control
}

pub(super) fn modifier_text_control(
    path: String,
    label: impl Into<String>,
    timeline: &TimelineValue<String>,
    runtime: InspectorRuntime,
) -> InspectorControl {
    let value = crate::timeline_text::value_at(timeline, runtime.local_time.unwrap_or(Time::ZERO));
    InspectorControl::new(ControlKind::LayeredText, path.clone(), label)
        .value(value)
        .layered(path, LayeredState::from(timeline))
        .timeline(
            timeline.id,
            crate::timeline_text::speed_graph(timeline, runtime),
        )
        .live_commit("edit-3d-text")
        .timeline_commits(TEXT_3D_KEYFRAME_COMMITS.toggle, "3d-text-expression")
        .text_keyframe_commits(TEXT_3D_KEYFRAME_COMMITS)
}

pub(crate) fn vector3_speed_graph(
    timeline: &TimelineValue<panko::Vec3>,
    runtime: InspectorRuntime,
) -> Option<crate::ScalarGraph> {
    crate::timeline_value::vector::scalar_speed_graph(timeline, runtime)
}

fn enum_text(value: impl serde::Serialize) -> String {
    serde_json::to_value(value)
        .expect("visual modifier enum must serialize")
        .as_str()
        .expect("visual modifier enum must serialize as text")
        .to_string()
}

pub fn visual_modifier_action_valid(
    item: &VideoItem,
    id: uuid::Uuid,
    action: VisualModifierChainAction,
) -> bool {
    edited_visual_modifier_chain(item, id, action).is_some()
}

pub fn visual_modifier_catalog(item: &VideoItem) -> Vec<VisualModifierChoice> {
    let Ok(state) = item.modifier_output_state() else {
        return Vec::new();
    };
    ModifierEffect::catalog()
        .filter_map(|effect| {
            let key = visual_modifier_key(&effect);
            let effect = effect.adapted_for(state)?;
            Some(VisualModifierChoice {
                key,
                label: effect.display_name(),
                search_text: std::iter::once(effect.display_name())
                    .chain(effect.keywords().iter().copied())
                    .collect::<Vec<_>>()
                    .join(" "),
            })
        })
        .collect()
}

impl InspectorController {
    pub fn set_visual_modifier_enabled(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        enabled: bool,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item_mut(video_address(target)?)
            .ok_or_else(|| "visual modifier item is no longer available".to_string())?;
        let index = item
            .modifiers
            .iter()
            .position(|modifier| modifier.id == id)
            .ok_or_else(|| "visual modifier is no longer available".to_string())?;
        if item.modifiers[index].enabled == enabled {
            return Ok(());
        }
        item.modifiers = visual_modifier_enabled_chain(item, id, enabled)
            .ok_or_else(|| "visual modifier cannot be toggled in this chain".to_string())?;
        shrimply_project_document::project::commit_edit(&project, "toggle-visual-modifier");
        drop(project);
        refresh(&self.player_state);
        Ok(())
    }

    pub fn reset_visual_modifier(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        effect: serde_json::Value,
    ) -> Result<(), String> {
        let effect = serde_json::from_value(effect)
            .map_err(|error| format!("invalid visual modifier: {error}"))?;
        self.reset_visual_modifier_effect(target, id, effect)
    }

    pub fn reset_visual_modifier_effect(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        effect: ModifierEffect,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item_mut(video_address(target)?)
            .ok_or_else(|| "visual modifier item is no longer available".to_string())?;
        let index = item
            .modifiers
            .iter()
            .position(|modifier| modifier.id == id)
            .ok_or_else(|| "visual modifier is no longer available".to_string())?;
        let mut modifiers = item.modifiers.clone();
        modifiers[index].effect = effect;
        modifiers[index].alpha_mask = None;
        if !modifier_chain_is_valid(item, &modifiers) {
            return Err("visual modifier reset would invalidate the chain".to_string());
        }
        item.modifiers = modifiers;
        shrimply_project_document::project::commit_edit(&project, "reset-visual-modifier");
        drop(project);
        refresh(&self.player_state);
        Ok(())
    }

    pub fn copy_visual_modifier(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        clipboard: &shrimply_property_transfer::SharedClipboard,
    ) -> Result<String, String> {
        let project = self.project.borrow();
        let modifier = project
            .video_item(video_address(target)?)
            .and_then(|item| item.modifiers.iter().find(|modifier| modifier.id == id))
            .ok_or_else(|| "visual modifier is no longer available".to_string())?;
        let title = modifier.effect.display_name().to_string();
        clipboard.borrow_mut().copy_visual_modifier(modifier);
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            ProjectChange {
                inspector: true,
                ..Default::default()
            },
        );
        Ok(title)
    }

    pub fn move_visual_modifier(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        offset: isize,
    ) -> Result<(), String> {
        let action = match offset {
            -1 => VisualModifierChainAction::MoveUp,
            1 => VisualModifierChainAction::MoveDown,
            _ => return Err("visual modifier move must be one position".to_string()),
        };
        self.edit_visual_modifier_chain(target, id, action)
    }

    pub fn remove_visual_modifier(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
    ) -> Result<(), String> {
        let project = self.project.borrow();
        let item = project
            .video_item(video_address(target)?)
            .ok_or_else(|| "visual modifier item is no longer available".to_string())?;
        if !visual_modifier_action_valid(item, id, VisualModifierChainAction::Remove) {
            return Err("visual modifier removal would invalidate the chain".to_string());
        }
        let cached = item
            .modifiers
            .iter()
            .find(|modifier| modifier.id == id)
            .is_some_and(|modifier| {
                matches!(
                    modifier.effect,
                    ModifierEffect::Raster(ref effect)
                        if matches!(&**effect, RasterModifierEffect::Cache(_))
                )
            });
        drop(project);
        #[cfg(not(target_arch = "wasm32"))]
        if cached {
            shrimply_visual_core::modifier_cache::invalidate(video_address(target)?, id)?;
        }
        self.edit_visual_modifier_chain(target, id, VisualModifierChainAction::Remove)
    }

    fn edit_visual_modifier_chain(
        &self,
        target: &InspectorTarget,
        id: uuid::Uuid,
        action: VisualModifierChainAction,
    ) -> Result<(), String> {
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item_mut(video_address(target)?)
            .ok_or_else(|| "visual modifier item is no longer available".to_string())?;
        let modifiers = edited_visual_modifier_chain(item, id, action)
            .ok_or_else(|| "visual modifier action would invalidate the chain".to_string())?;
        item.modifiers = modifiers;
        shrimply_project_document::project::commit_edit(
            &project,
            if action == VisualModifierChainAction::Remove {
                "remove-visual-modifier"
            } else {
                "move-visual-modifier"
            },
        );
        drop(project);
        refresh(&self.player_state);
        Ok(())
    }

    pub fn add_visual_modifier(
        &self,
        target: &InspectorTarget,
        key: &str,
    ) -> Result<uuid::Uuid, String> {
        let address = video_address(target)?;
        let position = crate::model::player_snapshot(&self.player_state).position;
        let revision = crate::model::player_snapshot(&self.player_state).revision;
        let mut project = self.project.borrow_mut();
        let audio = self.sample_audio(&project, position, revision);
        let item = project
            .video_item(address)
            .ok_or_else(|| "video item is no longer available".to_string())?;
        let state = item.modifier_output_state()?;
        let effect = ModifierEffect::catalog()
            .find(|effect| visual_modifier_key(effect) == key)
            .and_then(|effect| effect.adapted_for(state))
            .ok_or_else(|| format!("visual modifier is not available: {key}"))?;
        let effect = configured_effect(&project, item, position, &audio, effect);
        let modifier = VisualModifier::new(effect);
        let id = modifier.id;
        let item = project
            .video_item_mut(address)
            .expect("validated video item must remain available");
        let mut modifiers = item.modifiers.clone();
        modifiers.push(modifier);
        if !modifier_chain_is_valid(item, &modifiers) {
            return Err("visual modifier is not valid in this chain".to_string());
        }
        item.modifiers = modifiers;
        shrimply_project_document::project::commit_edit(&project, "add-visual-modifier");
        drop(project);
        refresh(&self.player_state);
        Ok(id)
    }

    pub fn can_paste_visual_modifiers(
        &self,
        target: &InspectorTarget,
        clipboard: &shrimply_property_transfer::SharedClipboard,
    ) -> bool {
        let Ok(address) = video_address(target) else {
            return false;
        };
        clipboard
            .borrow()
            .can_append_modifiers(&self.project.borrow(), std::slice::from_ref(address))
    }

    pub fn paste_visual_modifiers(
        &self,
        target: &InspectorTarget,
        clipboard: &shrimply_property_transfer::SharedClipboard,
    ) -> Result<usize, String> {
        let address = video_address(target)?.clone();
        let mut project = self.project.borrow_mut();
        let result = clipboard
            .borrow()
            .append_modifiers(&mut project, std::slice::from_ref(&address));
        if !result.changed {
            return Ok(0);
        }
        shrimply_project_document::project::commit_edit(&project, "paste-item-modifiers");
        drop(project);
        player_state::refresh_project(
            &self.player_state,
            ProjectChange {
                video: result.video,
                inspector: true,
                ..Default::default()
            },
        );
        Ok(result.modifiers_added)
    }
}

fn configured_effect(
    project: &shrimply_project_document::project::Project,
    item: &VideoItem,
    position: Time,
    audio: &shrimply_project_evaluation::FrameAudioAnalysis,
    mut effect: ModifierEffect,
) -> ModifierEffect {
    let canvas = project.canvas_size;
    let canvas_size = panko::Vec2::new(canvas.width.max(1) as f32, canvas.height.max(1) as f32);
    let fallback = canvas_size * 0.5;
    let center = shrimply_project_evaluation::resolve_item_transform_with_audio(
        project,
        item,
        position,
        audio,
        &mut Default::default(),
    )
    .position;
    let center = if center.is_finite() { center } else { fallback };
    match &mut effect {
        ModifierEffect::Vector(effect) => {
            if let VectorModifierEffect::Transform(transform) = &mut **effect {
                **transform =
                    shrimply_visual_modifiers::transform::TransformModifier::centered_at(center);
            }
        }
        ModifierEffect::Rasterize(rasterize) => {
            *rasterize = shrimply_visual_modifiers::rasterize::RasterizeModifier::new(canvas_size);
        }
        ModifierEffect::Raster(effect) => {
            if let RasterModifierEffect::Transform(transform) = &mut **effect {
                **transform =
                    shrimply_visual_modifiers::transform::TransformModifier::centered_at(center);
            }
        }
        ModifierEffect::Scene3d(_) | ModifierEffect::Vectorize(_) => {}
    }
    effect
}

fn visual_modifier_key(effect: &ModifierEffect) -> String {
    let value = serde_json::to_value(effect).expect("visual modifier catalog must serialize");
    let stage = value
        .get("stage")
        .and_then(serde_json::Value::as_str)
        .expect("visual modifier stage must serialize as text");
    value
        .get("effect")
        .and_then(|effect| effect.get("kind"))
        .and_then(serde_json::Value::as_str)
        .map_or_else(|| stage.to_string(), |kind| format!("{stage}:{kind}"))
}

fn video_address(target: &InspectorTarget) -> Result<&ItemAddress, String> {
    match target {
        InspectorTarget::Item(address @ ItemAddress::Video { .. }) => Ok(address),
        _ => Err("inspector target is not a video item".to_string()),
    }
}

pub fn edited_visual_modifier_chain(
    item: &VideoItem,
    id: uuid::Uuid,
    action: VisualModifierChainAction,
) -> Option<Vec<VisualModifier>> {
    let mut modifiers = item.modifiers.clone();
    let index = modifiers.iter().position(|modifier| modifier.id == id)?;
    match action {
        VisualModifierChainAction::MoveUp if index > 0 => modifiers.swap(index, index - 1),
        VisualModifierChainAction::MoveDown if index + 1 < modifiers.len() => {
            modifiers.swap(index, index + 1);
        }
        VisualModifierChainAction::Remove => {
            modifiers.remove(index);
        }
        _ => return None,
    }
    modifier_chain_is_valid(item, &modifiers).then_some(modifiers)
}

pub fn visual_modifier_enabled_chain(
    item: &VideoItem,
    id: uuid::Uuid,
    enabled: bool,
) -> Option<Vec<VisualModifier>> {
    let mut modifiers = item.modifiers.clone();
    modifiers
        .iter_mut()
        .find(|modifier| modifier.id == id)?
        .enabled = enabled;
    modifier_chain_is_valid(item, &modifiers).then_some(modifiers)
}

pub fn modifier_chain_is_valid(item: &VideoItem, modifiers: &[VisualModifier]) -> bool {
    let Ok(state) = item.modifier_output_state_for(modifiers) else {
        return false;
    };
    !item
        .compositing
        .alpha_mask
        .as_ref()
        .is_some_and(|mask| mask.enabled)
        || state.kind == VisualKind::Raster
}

fn refresh(state: &shrimply_editor_state::player_state::SharedPlayerState) {
    player_state::refresh_project(
        state,
        ProjectChange {
            video: true,
            inspector: true,
            ..Default::default()
        },
    );
}
