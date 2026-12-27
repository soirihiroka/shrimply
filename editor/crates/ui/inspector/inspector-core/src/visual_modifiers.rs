use shrimply_project_document::project::{
    CanvasSize, ItemAddress, Time, VideoItem, VisualModifier,
};
use shrimply_property_model::modifier_model::ModifierModel;
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_visual_modifiers::{ModifierEffect, RasterModifierEffect, SharedEffect, VisualKind};

use crate::{
    AnalysisControlPresentation, ControlKind, InspectorControl, InspectorControlAction,
    InspectorController, InspectorRuntime, InspectorTarget, KeyframeCommits,
};

mod color_grading;
mod dithering;
mod inochi;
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

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use sam2::ActiveAnalyses as ActiveSam2Analyses;

const TEXT_3D_KEYFRAME_COMMITS: KeyframeCommits = KeyframeCommits {
    toggle: "3d-text-keyframes",
    add: "add-3d-text-keyframe",
    delete: "delete-3d-text-keyframe",
    move_keyframe: "move-3d-text-keyframe",
    paste: "paste-3d-text-keyframes",
    interpolation: "3d-text-interpolation",
    text_interpolation: "3d-text-change-interpolation",
};

macro_rules! extract_raster {
    ($variant:ident) => {
        |effect: &mut shrimply_visual_modifiers::ModifierEffect| match effect {
            shrimply_visual_modifiers::ModifierEffect::Raster(e) => match &mut **e {
                shrimply_visual_modifiers::RasterModifierEffect::$variant(v) => Some(v),
                _ => None,
            },
            _ => None,
        }
    };
}
pub(super) use extract_raster;

pub(crate) fn visual_modifier_items(
    project: &shrimply_project_document::project::Project,
    address: &ItemAddress,
    item: &VideoItem,
    runtime: InspectorRuntime,
) -> Vec<crate::InspectorListItem> {
    item.modifiers
        .iter()
        .enumerate()
        .map(|(index, modifier)| {
            let id = modifier.id;
            let mut section =
                present::effect_body(project, address, item, &modifier.effect, index, id, runtime)
                    .unwrap_or_default();
            if let Some(aspect) = pixel_aspect(item, project.canvas_size, index, runtime) {
                section.add(
                    InspectorControl::new(
                        ControlKind::Number,
                        format!("/modifiers/{index}/pixel_aspect"),
                        "Pixel aspect ratio",
                    )
                    .value(aspect.ratio.to_string())
                    .number(crate::present::num(
                        0.0001,
                        crate::present::DEF_MAX,
                        0.01,
                        5,
                        "",
                    ))
                    .live_commit("edit-pixel-aspect"),
                );
            }
            for control in &mut section.controls {
                control.target_id.get_or_insert(id);
            }
            let mut card = crate::ui::modifier_item(
                format!("modifier:{id}"),
                id,
                modifier.effect.display_name(),
                modifier.enabled,
                "Enable modifier",
                section,
                (
                    edited_chain(item, id, Some(-1)).is_some(),
                    edited_chain(item, id, Some(1)).is_some(),
                    edited_chain(item, id, None).is_some(),
                ),
            );
            card.presentation = card.presentation.preview_target(
                shrimply_preview_provider_nori::PreviewTarget::new(
                    id,
                    shrimply_visual_modifiers::MODIFIER_PREVIEW_FACET,
                ),
            );
            if matches!(
                modifier.effect,
                ModifierEffect::Raster(ref e) if !matches!(&**e, RasterModifierEffect::Cache(_))
            ) {
                let target =
                    shrimply_project_document::project::VisualAlphaMaskTarget::Modifier(id);
                card = crate::alpha_mask::attach(
                    card,
                    target,
                    modifier.alpha_mask.as_ref(),
                    &format!("/modifiers/{index}/alpha_mask"),
                    Some(id),
                    crate::alpha_mask::preview_focus(item.id, target, true),
                    runtime,
                );
            }
            card.boxed()
        })
        .collect()
}

pub(crate) fn set_visual_modifier_field(
    item: &mut VideoItem,
    path: &str,
    text: &str,
) -> Option<Result<bool, String>> {
    text_3d::set_field(item, path, text)
        .or_else(|| vectorize::set_field(item, path, text))
        .or_else(|| color_grading::set_field(item, path, text))
}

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

pub(super) fn split_modifier_path<'a>(path: &'a str, prefix: &str) -> Option<(usize, &'a str)> {
    let (index, rest) = path.strip_prefix("/modifiers/")?.split_once('/')?;
    let field = rest.strip_prefix(prefix)?;
    Some((index.parse::<usize>().ok()?, field))
}

pub(crate) fn default_visual_modifier_effect(effect: &ModifierEffect) -> ModifierEffect {
    match effect {
        ModifierEffect::Scene3d(e) => ModifierEffect::scene_3d(e.default_same_kind()),
        ModifierEffect::Inochi2D(_) => ModifierEffect::Inochi2D(Default::default()),
        ModifierEffect::Vectorize(_) => ModifierEffect::Vectorize(Default::default()),
        ModifierEffect::Vector(e) => ModifierEffect::vector(e.default_same_kind()),
        ModifierEffect::Rasterize(_) => ModifierEffect::Rasterize(Default::default()),
        ModifierEffect::Raster(e) => ModifierEffect::raster(e.default_same_kind()),
    }
}

pub(crate) fn modifier_analysis_control(
    path: String,
    status: AnalysisControlPresentation,
    action: InspectorControlAction,
) -> InspectorControl {
    let mut control = InspectorControl::new(ControlKind::Analysis, path, "")
        .value(status.label.clone())
        .sensitive(status.sensitive)
        .tooltip(status.tooltip.as_str())
        .busy(status.active())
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
    crate::present::layered_text(
        path,
        label,
        timeline,
        runtime,
        "edit-3d-text",
        "3d-text-expression",
        TEXT_3D_KEYFRAME_COMMITS,
    )
}

pub(crate) fn visual_modifier_catalog(item: &VideoItem) -> Vec<crate::model::ModifierChoice> {
    let Ok(state) = item.modifier_output_state() else {
        return Vec::new();
    };
    ModifierEffect::catalog()
        .filter_map(|effect| {
            let key = visual_modifier_key(&effect);
            let effect = effect.adapted_for(state)?;
            Some(crate::model::ModifierChoice {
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
    pub(super) fn modifier_mut<'a, T>(
        project: &'a mut shrimply_project_document::project::Project,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        missing: &str,
        extract: impl FnOnce(&mut ModifierEffect) -> Option<&mut T>,
    ) -> Result<&'a mut T, String> {
        project
            .video_item_mut(crate::timeline::video_item_address(target)?)
            .and_then(|item| item.modifiers.iter_mut().find(|m| m.id == modifier_id))
            .and_then(|m| extract(&mut m.effect))
            .ok_or_else(|| missing.to_string())
    }

    pub(super) fn edit_visual_modifier<T>(
        &self,
        target: &InspectorTarget,
        modifier_id: uuid::Uuid,
        commit: &str,
        missing: &str,
        extract: impl FnOnce(&mut ModifierEffect) -> Option<&mut T>,
        edit: impl FnOnce(&mut T) -> Result<bool, String>,
    ) -> Result<(), String> {
        self.edit_video_item(target, commit, true, |item| {
            let value = item
                .modifiers
                .iter_mut()
                .find(|m| m.id == modifier_id)
                .and_then(|m| extract(&mut m.effect))
                .ok_or_else(|| missing.to_string())?;
            edit(value)
        })
    }

    pub(crate) fn edit_visual_modifier_op(
        &self,
        address: &ItemAddress,
        op: crate::model::ModifierOp<'_>,
    ) -> Result<(), String> {
        use crate::model::ModifierOp;
        if let ModifierOp::Add(key) = op {
            let snap = crate::model::player_snapshot(&self.player_state);
            let mut project = self.project.borrow_mut();
            let audio = self.sample_audio(&project, snap.position, snap.revision);
            let item = project
                .video_item(address)
                .ok_or("video item is no longer available")?;
            let state = item.modifier_output_state()?;
            let effect = ModifierEffect::catalog()
                .find(|e| visual_modifier_key(e) == key)
                .and_then(|e| e.adapted_for(state))
                .ok_or_else(|| format!("visual modifier is not available: {key}"))?;
            let modifier = VisualModifier::new(configured_effect(
                &project,
                item,
                snap.position,
                &audio,
                effect,
            ));
            let item = project
                .video_item_mut(address)
                .expect("validated video item");
            let mut modifiers = item.modifiers.clone();
            modifiers.push(modifier);
            if !modifier_chain_is_valid(item, &modifiers) {
                return Err("visual modifier is not valid in this chain".into());
            }
            item.modifiers = modifiers;
            shrimply_project_document::project::commit_edit(&project, "add-visual-modifier");
            drop(project);
            self.refresh_analysis_output();
            return Ok(());
        }
        let target = InspectorTarget::Item(address.clone());
        match op {
            ModifierOp::SetEnabled { id, enabled } => self.edit_validated_chain(
                &target,
                "toggle-visual-modifier",
                "visual modifier cannot be toggled in this chain",
                |modifiers| {
                    let m = modifiers
                        .iter_mut()
                        .find(|m| m.id == id)
                        .ok_or("visual modifier is no longer available")?;
                    if m.enabled == enabled {
                        return Ok(false);
                    }
                    m.enabled = enabled;
                    Ok(true)
                },
            ),
            ModifierOp::Reset(id) => self.edit_validated_chain(
                &target,
                "reset-visual-modifier",
                "visual modifier reset would invalidate the chain",
                |modifiers| {
                    let m = modifiers
                        .iter_mut()
                        .find(|m| m.id == id)
                        .ok_or("visual modifier is no longer available")?;
                    m.effect = default_visual_modifier_effect(&m.effect);
                    m.alpha_mask = None;
                    Ok(true)
                },
            ),
            ModifierOp::Move { id, offset } => {
                if !matches!(offset, -1 | 1) {
                    return Err("visual modifier move must be one position".into());
                }
                self.edit_video_item(&target, "move-visual-modifier", true, |item| {
                    item.modifiers = edited_chain(item, id, Some(offset))
                        .ok_or("visual modifier action would invalidate the chain")?;
                    Ok(true)
                })
            }
            ModifierOp::Remove(id) => {
                let cached = {
                    let project = self.project.borrow();
                    let item = project
                        .video_item(address)
                        .ok_or("visual modifier item is no longer available")?;
                    if edited_chain(item, id, None).is_none() {
                        return Err("visual modifier removal would invalidate the chain".into());
                    }
                    item.modifiers.iter().find(|m| m.id == id).is_some_and(|m| {
                        matches!(&m.effect, ModifierEffect::Raster(e) if matches!(&**e, RasterModifierEffect::Cache(_)))
                    })
                };
                #[cfg(not(target_arch = "wasm32"))]
                if cached {
                    shrimply_visual_core::modifier_cache::invalidate(address, id)?;
                }
                self.edit_video_item(&target, "remove-visual-modifier", true, |item| {
                    item.modifiers = edited_chain(item, id, None)
                        .ok_or("visual modifier action would invalidate the chain")?;
                    Ok(true)
                })
            }
            ModifierOp::Add(_) => unreachable!(),
        }
    }

    fn edit_validated_chain(
        &self,
        target: &InspectorTarget,
        commit: &'static str,
        invalid_err: &'static str,
        edit: impl FnOnce(&mut Vec<VisualModifier>) -> Result<bool, String>,
    ) -> Result<(), String> {
        self.edit_video_item(target, commit, true, |item| {
            let mut modifiers = item.modifiers.clone();
            if !edit(&mut modifiers)? {
                return Ok(false);
            }
            if !modifier_chain_is_valid(item, &modifiers) {
                return Err(invalid_err.into());
            }
            item.modifiers = modifiers;
            Ok(true)
        })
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
    let center = shrimply_project_evaluation::resolve_item_transform_with_audio(
        project,
        item,
        position,
        audio,
        &mut Default::default(),
    )
    .position;
    let center = if center.is_finite() {
        center
    } else {
        canvas_size * 0.5
    };
    if let Some(t) = effect.transform_mut() {
        *t = shrimply_visual_modifiers::transform::TransformModifier::centered_at(center);
    } else if let ModifierEffect::Rasterize(r) = &mut effect {
        *r = shrimply_visual_modifiers::rasterize::RasterizeModifier::new(canvas_size);
    }
    effect
}

fn visual_modifier_key(effect: &ModifierEffect) -> String {
    let value = crate::present::json(effect);
    let stage = value
        .get("stage")
        .and_then(serde_json::Value::as_str)
        .expect("visual modifier stage must serialize as text");
    value
        .get("effect")
        .and_then(|e| e.get("kind"))
        .and_then(serde_json::Value::as_str)
        .map_or_else(|| stage.to_string(), |kind| format!("{stage}:{kind}"))
}

fn edited_chain(
    item: &VideoItem,
    id: uuid::Uuid,
    offset: Option<isize>,
) -> Option<Vec<VisualModifier>> {
    let mut modifiers = item.modifiers.clone();
    let index = modifiers.iter().position(|m| m.id == id)?;
    match offset {
        Some(delta) => {
            let dest = index
                .checked_add_signed(delta)
                .filter(|&d| d < modifiers.len())?;
            modifiers.swap(index, dest);
        }
        None => {
            modifiers.remove(index);
        }
    }
    modifier_chain_is_valid(item, &modifiers).then_some(modifiers)
}

fn modifier_chain_is_valid(item: &VideoItem, modifiers: &[VisualModifier]) -> bool {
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

// The ratio is an inspector view of the sample grid and its following
// transform. No aspect value or hidden stretch is persisted in the project.
struct PixelAspect {
    ratio: f32,
    scale: panko::Vec2,
    transform: Option<usize>,
}

fn pixel_aspect(
    item: &VideoItem,
    canvas: CanvasSize,
    index: usize,
    runtime: InspectorRuntime,
) -> Option<PixelAspect> {
    use shrimply_visual_core::modifiers::math;
    let ModifierEffect::Rasterize(raster) =
        &item.modifiers.get(index).filter(|m| m.enabled)?.effect
    else {
        return None;
    };
    let time = crate::present::eval_time(runtime);
    if raster.size().active_expression().is_some() {
        return None;
    }
    let next = item.modifiers.get(index + 1).filter(|m| m.enabled);
    let transform = match next.and_then(|m| m.effect.shared()) {
        Some(SharedEffect::Transform(t)) => Some(t),
        _ => None,
    };
    let scale = if let Some(t) = transform {
        let t = &t.transform;
        if t.scale.active_expression().is_some()
            || t.shear.active_expression().is_some()
            || t.shear.value_at(time) != panko::Vec2::ZERO
            || next?.alpha_mask.as_ref().is_some_and(|m| m.enabled)
        {
            return None;
        }
        t.scale.value_at(time)
    } else {
        panko::Vec2::ONE
    };
    let ratio = math::pixel_aspect(
        [canvas.width, canvas.height],
        raster.size().value_at(time),
        scale,
    )?;
    Some(PixelAspect {
        ratio,
        scale,
        transform: transform.map(|_| index + 1),
    })
}

pub(super) fn set_pixel_aspect(
    item: &mut VideoItem,
    canvas: CanvasSize,
    index: usize,
    runtime: InspectorRuntime,
    text: &str,
) -> Result<bool, String> {
    use shrimply_visual_modifiers::transform::TransformModifier;
    let aspect = pixel_aspect(item, canvas, index, runtime)
        .ok_or("Pixel aspect is unavailable for this transform")?;
    let ratio = text
        .parse::<f32>()
        .map_err(|_| "Invalid pixel aspect ratio")?;
    let scale =
        shrimply_visual_core::modifiers::math::aspect_scale(aspect.scale, aspect.ratio, ratio)?;
    if scale == aspect.scale {
        return Ok(false);
    }
    let Some(transform) = aspect.transform else {
        let mut transform = TransformModifier::centered_at(
            panko::vec2(canvas.width as f32, canvas.height as f32) * 0.5,
        );
        transform.transform.scale.set_const(scale);
        item.modifiers.insert(
            index + 1,
            VisualModifier::new(ModifierEffect::raster(RasterModifierEffect::Transform(
                Box::new(transform),
            ))),
        );
        return Ok(true);
    };
    let t = item.modifiers[transform]
        .effect
        .transform_mut()
        .expect("resolved transform");
    crate::transform::edit_vec_curve(&mut t.transform.scale, runtime, scale, PartialEq::eq)
}
