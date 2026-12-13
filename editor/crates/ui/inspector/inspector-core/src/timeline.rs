use panko::{Vec2, Vec3};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use shrimply_project_document::project::{ItemAddress, PaintDrawing, Time, VideoItem};
use shrimply_property_model::Color;
use shrimply_property_model::timeline_value::{
    CurveEditPolicy, CurveKeyframeInsert, TextInterpolation, TimelineBase, TimelineBool,
    TimelineCurveKeyframe, TimelineExpressionValue, TimelineStep, TimelineValue,
    TimelineValueType, edit_curve_value,
};

use crate::audio_modifiers::{audio_item_address, audio_modifier_evaluation_time};
use crate::model::EditKind;
use crate::{
    AudioModifierKeyframeMove, InspectorCommit, InspectorController, InspectorExpressionOutput,
    InspectorRuntime, InspectorTarget,
};

/// Dispatch any step-timeline path to its concrete `TimelineStep` type `T`.
macro_rules! dispatch_step {
    ($controller:expr, $target:expr, $path:expr, $ty:ident, $body:expr) => {{
        use shrimply_project_document::project::{
            BackgroundKind, Curve, GradientMode, GridLineStyle, NoiseColorMode, NoiseDistribution,
            PaintTaper, PerlinMode, RainbowBands, RainbowFill, ShapeKind, ShapeRoundingStrategy,
            TextDirection, TextFontStyle, TextHorizontalAlign, VerticalAlign, VoronoiFill,
            VoronoiMetric,
        };
        use shrimply_property_model::{LayerBlendMode, TextureAddressMode, VideoSampleMethod};
        use shrimply_visual_modifiers::{
            dithering::{DitheringColorMode, DitheringPattern},
            erode_dilate::ErodeDilateOperation,
            halftone::HalftoneMode,
            kuwahara::KuwaharaVersion,
            mask::MaskMode,
            repeat::RepeatOffsetAxis,
        };
        if $path.starts_with("/content/generator/") {
            let kind = {
                let project = $controller.project.borrow();
                let item = project
                    .video_item(video_item_address($target)?)
                    .ok_or("background item is no longer available")?;
                crate::background::generator(item)
                    .ok_or("background generator is no longer available")?
                    .kind()
            };
            match ($path, kind) {
                ("/content/generator/mode", BackgroundKind::ColorGradient) => { type $ty = GradientMode; $body }
                ("/content/generator/mode", BackgroundKind::PerlinNoise) => { type $ty = PerlinMode; $body }
                ("/content/generator/curve", _) => { type $ty = Curve; $body }
                ("/content/generator/line_style", _) => { type $ty = GridLineStyle; $body }
                ("/content/generator/distribution", _) => { type $ty = NoiseDistribution; $body }
                ("/content/generator/color_mode", _) => { type $ty = NoiseColorMode; $body }
                ("/content/generator/fill", BackgroundKind::Rainbow) => { type $ty = RainbowFill; $body }
                ("/content/generator/fill", BackgroundKind::Voronoi) => { type $ty = VoronoiFill; $body }
                ("/content/generator/bands", _) => { type $ty = RainbowBands; $body }
                ("/content/generator/metric", _) => { type $ty = VoronoiMetric; $body }
                _ => Err(format!("unknown background step timeline: {}", $path)),
            }
        } else if $path.ends_with("/effect/effect/config/method")
            && sampling_method_target(&$controller.project.borrow(), $target, $path)?
        {
            type $ty = VideoSampleMethod;
            $body
        } else if $path.ends_with("/effect/effect/config/mode")
            && mask_mode_target(&$controller.project.borrow(), $target, $path)?
        {
            type $ty = MaskMode;
            $body
        } else if let Some(timeline) = crate::generated::step_timeline($path) {
            match timeline {
                crate::generated::StepTimeline::Shape => { type $ty = ShapeKind; $body }
                crate::generated::StepTimeline::Rounding => { type $ty = ShapeRoundingStrategy; $body }
                crate::generated::StepTimeline::HorizontalAlign => { type $ty = TextHorizontalAlign; $body }
                crate::generated::StepTimeline::VerticalAlign => { type $ty = VerticalAlign; $body }
                crate::generated::StepTimeline::Direction => { type $ty = TextDirection; $body }
                crate::generated::StepTimeline::FontStyle => { type $ty = TextFontStyle; $body }
            }
        } else if crate::paint::paint_taper_path($path) {
            type $ty = PaintTaper;
            $body
        } else {
            match $path {
                crate::gaussian_3d::MODEL_ROTATION_ORDER_PATH => { type $ty = shrimply_3dgs_core::RotationOrder; $body }
                p if p == "/sample_method" || p.ends_with("/effect/effect/sample_method") => { type $ty = VideoSampleMethod; $body }
                "/compositing/blend_mode" => { type $ty = LayerBlendMode; $body }
                p if p.ends_with("/effect/effect/config/operation") => { type $ty = ErodeDilateOperation; $body }
                p if p.ends_with("/effect/effect/config/pattern") => { type $ty = DitheringPattern; $body }
                p if p.ends_with("/effect/effect/config/color_mode") => { type $ty = DitheringColorMode; $body }
                p if p.ends_with("/effect/effect/config/version") => { type $ty = KuwaharaVersion; $body }
                p if p.ends_with("/effect/effect/config/row_offset_axis") => { type $ty = RepeatOffsetAxis; $body }
                p if p.ends_with("/effect/effect/config/address_mode") => { type $ty = TextureAddressMode; $body }
                p if p.ends_with("/effect/effect/config/mode") => { type $ty = HalftoneMode; $body }
                _ => Err(format!("unknown step timeline: {}", $path)),
            }
        }
    }};
}

impl InspectorController {
    pub(crate) fn commit_timeline_json(
        &self,
        target: &InspectorTarget,
        kind: EditKind,
        path: &str,
        value: Value,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.replace_value_with_commit(
            target,
            kind,
            path,
            value,
            crate::refresh::audio_path_change(target, path, kind),
            commit,
        )
    }

    pub(crate) fn snapshot_json_timeline<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        label: &str,
    ) -> Result<(TimelineValue<T>, InspectorRuntime), String>
    where
        T: TimelineValueType + DeserializeOwned,
    {
        let snapshot = self.snapshot();
        if &snapshot.target != target {
            return Err("inspector target changed".to_string());
        }
        let value = serde_json::from_value(
            snapshot
                .value
                .pointer(path)
                .cloned()
                .ok_or_else(|| format!("{label} is no longer available: {path}"))?,
        )
        .map_err(|error| format!("invalid {label}: {error}"))?;
        Ok((value, snapshot.runtime))
    }

    pub(crate) fn edit_json_timeline<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        kind: EditKind,
        commit: InspectorCommit<'_>,
        edit: impl FnOnce(&mut TimelineValue<T>, InspectorRuntime) -> Result<bool, String>,
    ) -> Result<(), String>
    where
        T: TimelineValueType + DeserializeOwned + Serialize,
    {
        let (mut value, runtime) = self.snapshot_json_timeline::<T>(target, path, "timeline")?;
        if !edit(&mut value, runtime)? {
            return Ok(());
        }
        self.commit_timeline_json(target, kind, path, serialize_value(&value), commit)
    }

    pub(crate) fn store_keyframe_clipboard(
        &self,
        address: &ItemAddress,
        clipboard: Option<crate::keyframe_model::KeyframeClipboard>,
    ) -> usize {
        let Some(mut clipboard) = clipboard else {
            self.keyframe_clipboard.replace(None);
            return 0;
        };
        let project = self.project.borrow();
        if !crate::keyframe_model::normalize_clipboard_times(
            &project,
            Some(address),
            &mut clipboard,
        ) {
            self.keyframe_clipboard.replace(None);
            return 0;
        }
        let count = clipboard.len();
        self.keyframe_clipboard.replace(Some(clipboard));
        count
    }

    pub(crate) fn prepare_keyframe_paste(
        &self,
        address: &ItemAddress,
        time: Time,
        err: &str,
    ) -> Result<Option<(crate::keyframe_model::KeyframeClipboard, Vec<Time>)>, String> {
        let Some(clipboard) = self.keyframe_clipboard.borrow().clone() else {
            return Ok(None);
        };
        let project = self.project.borrow();
        let times =
            crate::keyframe_model::clipboard_paste_times(&project, Some(address), &clipboard, time)
                .ok_or_else(|| err.to_string())?;
        Ok(Some((clipboard, times)))
    }

    pub(crate) fn canonical_keyframe_time(
        &self,
        address: &ItemAddress,
        time: Time,
    ) -> Result<Time, String> {
        let project = self.project.borrow();
        project
            .keyframe_timeline_time(address, time)
            .and_then(|t| project.keyframe_time(address, t))
            .ok_or_else(|| "keyframe time is no longer available".to_string())
    }

    pub(crate) fn canonical_keyframe_moves(
        &self,
        address: &ItemAddress,
        moves: &[(Time, Time)],
    ) -> Result<Vec<(Time, Time)>, String> {
        moves
            .iter()
            .map(|&(old_time, time)| Ok((old_time, self.canonical_keyframe_time(address, time)?)))
            .collect()
    }

    pub fn current_keyframe_time(&self, target: &InspectorTarget) -> Result<Time, String> {
        let address = match target {
            InspectorTarget::Item(address) | InspectorTarget::Transition { item: address, .. } => {
                address
            }
            _ => return Err("inspector target has no keyframe time".to_string()),
        };
        self.project
            .borrow()
            .keyframe_time(
                address,
                shrimply_editor_state::player_state::current_time(&self.player_state),
            )
            .ok_or_else(|| "the current item keyframe time is no longer available".to_string())
    }

    pub(crate) fn seek_item_keyframe(&self, address: &ItemAddress, time: Time) -> Result<(), String> {
        let position = self
            .project
            .borrow()
            .keyframe_timeline_time(address, time)
            .ok_or("keyframe time is no longer available")?;
        shrimply_editor_state::player_state::seek_time(&self.player_state, position);
        Ok(())
    }

    // --- Generic JSON-backed timeline operations ---

    pub(crate) fn set_json_keyframes_enabled<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        enabled: bool,
        commit: InspectorCommit<'_>,
        normalize: impl FnOnce(&mut TimelineValue<T>),
    ) -> Result<(), String>
    where
        T: TimelineValueType + DeserializeOwned + Serialize,
    {
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, rt| {
            let time = rt
                .keyframe_playhead
                .ok_or("keyframe time is no longer available")?;
            let current = v.value_at(rt.local_time.unwrap_or(Time::ZERO));
            let changed = crate::keyframe_model::set_keyframes_enabled(v, time, current, enabled);
            if changed {
                normalize(v);
            }
            Ok(changed)
        })
    }

    pub(crate) fn move_json_keyframes<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        moves: &[(Time, Time)],
        commit: InspectorCommit<'_>,
    ) -> Result<Vec<Time>, String>
    where
        T: TimelineValueType + DeserializeOwned + Serialize,
    {
        let moves = self.canonical_keyframe_moves(video_item_address(target)?, moves)?;
        let (mut value, _) = self.snapshot_json_timeline::<T>(target, path, "timeline")?;
        if !crate::keyframe_model::move_discrete_keyframes(&mut value, &moves) {
            return Err("keyframe move targets are no longer available".to_string());
        }
        self.set_live_keyframe_graph_value_with_commit(target, path, serialize_value(&value), commit)?;
        Ok(moves.into_iter().map(|(_, time)| time).collect())
    }

    pub(crate) fn delete_discrete_json_keyframes<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        times: &[Time],
        use_frame_step: bool,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String>
    where
        T: TimelineValueType + DeserializeOwned + Serialize,
    {
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, rt| {
            let step = if use_frame_step { rt.frame_step } else { Time::ZERO };
            crate::keyframe_model::edit_keyframe_selection(v, times, |v, time| {
                Ok(crate::keyframe_model::delete_discrete_keyframe(v, time, step))
            })
        })
    }

    pub(crate) fn delete_eval_json_keyframes<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        times: &[Time],
        commit: InspectorCommit<'_>,
    ) -> Result<(), String>
    where
        T: TimelineValueType + DeserializeOwned + Serialize,
    {
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, rt| {
            let eval = rt
                .local_time
                .ok_or("evaluation time is no longer available")?;
            Ok(crate::keyframe_model::delete_keyframes(v, times, eval, Time::ZERO))
        })
    }

    pub(crate) fn add_curve_json_keyframe<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        time: Time,
        commit: InspectorCommit<'_>,
        clamp: impl FnMut(T) -> T,
        normalize: impl FnOnce(&mut TimelineValue<T>),
    ) -> Result<(), String>
    where
        T: TimelineValueType<Keyframe = TimelineCurveKeyframe<T>> + DeserializeOwned + Serialize,
    {
        let time = self.canonical_keyframe_time(scalar_item_address(target)?, time)?;
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, _| {
            let changed = shrimply_property_model::timeline_value::add_curve_keyframe(v, time, clamp);
            if changed {
                normalize(v);
            }
            Ok(changed)
        })
    }

    pub(crate) fn add_discrete_json_keyframe<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        time: Time,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String>
    where
        T: TimelineValueType + DeserializeOwned + Serialize,
    {
        let time = self.canonical_keyframe_time(video_item_address(target)?, time)?;
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, rt| {
            Ok(crate::keyframe_model::add_discrete_keyframe(v, time, rt.frame_step))
        })
    }

    pub(crate) fn copy_json_keyframes<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        selected: &[Time],
    ) -> Result<usize, String>
    where
        T: TimelineValueType + DeserializeOwned,
    {
        let (value, _) = self.snapshot_json_timeline::<T>(target, path, "timeline")?;
        let clipboard = crate::keyframe_model::copy_keyframes(&value, selected);
        Ok(self.store_keyframe_clipboard(scalar_item_address(target)?, clipboard))
    }

    pub(crate) fn paste_json_keyframes<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        time: Time,
        commit: InspectorCommit<'_>,
        post: impl FnOnce(&mut TimelineValue<T>, &[Time]),
    ) -> Result<usize, String>
    where
        T: TimelineValueType + DeserializeOwned + Serialize,
    {
        let Some((clipboard, times)) = self.prepare_keyframe_paste(
            scalar_item_address(target)?,
            time,
            "keyframes cannot be pasted at this time",
        )?
        else {
            return Ok(0);
        };
        let (mut value, _) = self.snapshot_json_timeline::<T>(target, path, "timeline")?;
        let Some(pasted) = crate::keyframe_model::paste_keyframes(&mut value, &clipboard, &times)
        else {
            return Ok(0);
        };
        post(&mut value, &pasted);
        self.commit_timeline_json(target, EditKind::Structural, path, serialize_value(&value), commit)?;
        Ok(pasted.len())
    }

    pub(crate) fn set_curve_json_interpolation<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        owner_id: uuid::Uuid,
        interpolation_index: usize,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String>
    where
        T: TimelineValueType<Keyframe = TimelineCurveKeyframe<T>> + DeserializeOwned + Serialize,
    {
        let interpolation = crate::keyframe_model::interpolation(interpolation_index)?;
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, _| {
            Ok(crate::keyframe_model::set_interpolation(v, owner_id, interpolation))
        })
    }

    // --- Specialized typed operations ---

    pub(crate) fn set_bool_value(
        &self,
        target: &InspectorTarget,
        path: &str,
        next: bool,
    ) -> Result<(), String> {
        self.edit_json_timeline::<TimelineBool>(
            target,
            path,
            EditKind::Live,
            InspectorCommit::Coalesced(crate::model::INSPECTOR_EDIT_COMMIT),
            |v, rt| {
                let time = rt
                    .keyframe_playhead
                    .ok_or("boolean keyframe time is no longer available")?;
                Ok(crate::keyframe_model::set_discrete_value(v, time, next.into(), rt.frame_step))
            },
        )
    }

    pub(crate) fn set_color_value(
        &self,
        target: &InspectorTarget,
        path: &str,
        next: Color<u8>,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.edit_json_timeline::<Color<u8>>(target, path, EditKind::Live, commit, |v, rt| {
            let time = rt
                .keyframe_playhead
                .ok_or("color keyframe time is no longer available")?;
            Ok(crate::timeline_color::set_value(
                v,
                rt.local_time.unwrap_or(Time::ZERO),
                time,
                next,
            ))
        })
    }

    pub(crate) fn set_text_value(
        &self,
        target: &InspectorTarget,
        path: &str,
        next: String,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.edit_json_timeline::<String>(target, path, EditKind::Live, commit, |v, rt| {
            let time = rt
                .keyframe_playhead
                .ok_or("text keyframe time is no longer available")?;
            Ok(crate::timeline_text::set_value(v, time, next, rt.frame_step))
        })
    }

    pub(crate) fn add_text_keyframe(
        &self,
        target: &InspectorTarget,
        path: &str,
        time: Time,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        let time = self.canonical_keyframe_time(video_item_address(target)?, time)?;
        self.edit_json_timeline::<String>(target, path, EditKind::Structural, commit, |v, rt| {
            Ok(crate::timeline_text::add_keyframe(v, time, rt.frame_step))
        })
    }

    pub(crate) fn set_text_keyframe_interpolation(
        &self,
        target: &InspectorTarget,
        path: &str,
        owner_id: uuid::Uuid,
        index: usize,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        let interpolation = crate::keyframe_model::interpolation(index)?;
        self.edit_json_timeline::<String>(target, path, EditKind::Structural, commit, |v, _| {
            Ok(crate::timeline_text::set_interpolation(v, owner_id, interpolation).unwrap_or(false))
        })
    }

    pub(crate) fn text_keyframe_text_interpolation(
        &self,
        target: &InspectorTarget,
        path: &str,
        owner_id: uuid::Uuid,
    ) -> Result<usize, String> {
        let (value, _) = self.snapshot_json_timeline::<String>(target, path, "text timeline")?;
        let interpolation = crate::timeline_text::text_interpolation(&value, owner_id)
            .ok_or("text keyframe is no longer available")?;
        TextInterpolation::ALL
            .iter()
            .position(|c| *c == interpolation)
            .ok_or_else(|| "text interpolation is unavailable".to_string())
    }

    pub(crate) fn set_text_keyframe_text_interpolation(
        &self,
        target: &InspectorTarget,
        path: &str,
        owner_id: uuid::Uuid,
        index: usize,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        let interpolation = TextInterpolation::ALL
            .get(index)
            .copied()
            .ok_or("text interpolation is invalid")?;
        self.edit_json_timeline::<String>(target, path, EditKind::Structural, commit, |v, _| {
            crate::timeline_text::set_text_interpolation(v, owner_id, interpolation)
        })
    }

    pub(crate) fn set_u32_value(
        &self,
        target: &InspectorTarget,
        path: &str,
        next: u32,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.edit_json_timeline::<u32>(target, path, EditKind::Live, commit, |v, rt| {
            let time = rt
                .keyframe_playhead
                .ok_or("integer keyframe time is unavailable")?;
            Ok(match &mut v.base {
                TimelineBase::Const(c) if *c == next => false,
                TimelineBase::Const(c) => {
                    *c = next;
                    true
                }
                TimelineBase::Keyframes(keys) => {
                    if let Some(k) = keys
                        .iter_mut()
                        .find(|k| crate::keyframe_model::same_frame(k.time, time, rt.frame_step))
                    {
                        let changed = k.time != time || k.value != next;
                        k.time = time;
                        k.value = next;
                        keys.sort_by_key(|k| k.time);
                        changed
                    } else {
                        keys.push(u32::keyframe(time, next));
                        keys.sort_by_key(|k| k.time);
                        true
                    }
                }
            })
        })
    }

    pub(crate) fn add_u32_keyframe(
        &self,
        target: &InspectorTarget,
        path: &str,
        time: Time,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        let time = self.canonical_keyframe_time(scalar_item_address(target)?, time)?;
        self.edit_json_timeline::<u32>(target, path, EditKind::Structural, commit, |v, _| {
            if !matches!(v.base, TimelineBase::Keyframes(_)) {
                return Ok(false);
            }
            let current = v.value_at(time);
            edit_curve_value(
                v,
                time,
                current,
                |_, _| false,
                CurveEditPolicy {
                    unchanged_keyframe_is_noop: false,
                    insert: CurveKeyframeInsert::InheritPreviousInterpolation,
                },
            );
            Ok(true)
        })
    }

    pub(crate) fn move_u32_keyframes(
        &self,
        target: &InspectorTarget,
        path: &str,
        changes: &[AudioModifierKeyframeMove],
        commit: InspectorCommit<'_>,
    ) -> Result<Vec<Time>, String> {
        if changes.is_empty() {
            return Ok(Vec::new());
        }
        let address = scalar_item_address(target)?;
        let changes = changes
            .iter()
            .map(|c| {
                let val = c.displayed_value * c.store_multiplier;
                if !val.is_finite() || val.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&val) {
                    return Err(format!("invalid background integer: {val}"));
                }
                Ok((c.old_time, self.canonical_keyframe_time(address, c.time)?, val as u32))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let (mut value, _) = self.snapshot_json_timeline::<u32>(target, path, "integer timeline")?;
        if !crate::keyframe_model::update_keyframes(&mut value, &changes) {
            return Err("integer keyframe move contains stale source keys".into());
        }
        self.set_live_keyframe_graph_value_with_commit(target, path, serialize_value(&value), commit)?;
        Ok(changes.iter().map(|c| c.1).collect())
    }

    pub(crate) fn move_scalar_keyframes(
        &self,
        target: &InspectorTarget,
        path: &str,
        changes: &[AudioModifierKeyframeMove],
        constraint: crate::NumberConstraint,
        commit: InspectorCommit<'_>,
    ) -> Result<Vec<Time>, String> {
        if changes.is_empty() {
            return Ok(Vec::new());
        }
        let address = scalar_item_address(target)?;
        let changes = changes
            .iter()
            .map(|c| {
                Ok((
                    c.old_time,
                    self.canonical_keyframe_time(address, c.time)?,
                    (c.displayed_value * c.store_multiplier) as f32,
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let (mut value, _) = self.snapshot_json_timeline::<f32>(target, path, "scalar timeline")?;
        if !crate::timeline_value::move_stored_scalar_keyframes(&mut value, &changes, constraint) {
            return Err("scalar keyframe move contains invalid values or stale source keys".into());
        }
        self.set_live_keyframe_graph_value_with_commit(target, path, serialize_value(&value), commit)?;
        Ok(changes.iter().map(|c| c.1).collect())
    }

    pub(crate) fn delete_scalar_keyframes(
        &self,
        target: &InspectorTarget,
        path: &str,
        times: &[Time],
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        self.edit_json_timeline::<f32>(target, path, EditKind::Structural, commit, |v, _| {
            crate::keyframe_model::edit_keyframe_selection(v, times, |v, time| {
                Ok(crate::keyframe_model::delete_scalar_keyframe(v, time))
            })
        })
    }

    pub(crate) fn add_paint_drawing_keyframe(
        &self,
        target: &InspectorTarget,
        path: &str,
        time: Time,
    ) -> Result<(), String> {
        let time = self.canonical_keyframe_time(video_item_address(target)?, time)?;
        self.edit_json_timeline::<PaintDrawing>(
            target,
            path,
            EditKind::Structural,
            InspectorCommit::Immediate("add-paint-drawing-keyframe"),
            |v, rt| {
                let TimelineBase::Keyframes(keyframes) = &mut v.base else {
                    return Ok(false);
                };
                if let Some(k) = keyframes
                    .iter_mut()
                    .find(|k| crate::keyframe_model::same_frame(k.time, time, rt.frame_step))
                {
                    if k.time == time {
                        return Ok(false);
                    }
                    k.time = time;
                } else {
                    keyframes.push(PaintDrawing::keyframe(time, PaintDrawing::default()));
                }
                keyframes.sort_by_key(|k| k.time);
                Ok(true)
            },
        )
    }

    // --- Step timeline dispatch ---

    pub(crate) fn set_step_keyframes_enabled(
        &self,
        target: &InspectorTarget,
        path: &str,
        enabled: bool,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        dispatch_step!(self, target, path, T, self.set_json_keyframes_enabled::<T>(target, path, enabled, commit, |_| {}))
    }

    pub(crate) fn move_step_keyframes(
        &self,
        target: &InspectorTarget,
        path: &str,
        moves: &[(Time, Time)],
        commit: InspectorCommit<'_>,
    ) -> Result<Vec<Time>, String> {
        dispatch_step!(self, target, path, T, self.move_json_keyframes::<T>(target, path, moves, commit))
    }

    pub(crate) fn delete_step_keyframes(
        &self,
        target: &InspectorTarget,
        path: &str,
        times: &[Time],
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        dispatch_step!(self, target, path, T, self.delete_discrete_json_keyframes::<T>(target, path, times, true, commit))
    }

    pub(crate) fn add_step_keyframe(
        &self,
        target: &InspectorTarget,
        path: &str,
        time: Time,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String> {
        dispatch_step!(self, target, path, T, self.add_discrete_json_keyframe::<T>(target, path, time, commit))
    }

    pub(crate) fn copy_step_keyframes(
        &self,
        target: &InspectorTarget,
        path: &str,
        selected: &[Time],
    ) -> Result<usize, String> {
        dispatch_step!(self, target, path, T, self.copy_json_keyframes::<T>(target, path, selected))
    }

    pub(crate) fn paste_step_keyframes(
        &self,
        target: &InspectorTarget,
        path: &str,
        time: Time,
        commit: InspectorCommit<'_>,
    ) -> Result<usize, String> {
        dispatch_step!(self, target, path, T, self.paste_json_keyframes::<T>(target, path, time, commit, |_, _| {}))
    }

    // --- Expression evaluation ---

    pub(crate) fn step_expression_output(
        &self,
        target: &InspectorTarget,
        path: &str,
        timeline_id: Option<uuid::Uuid>,
    ) -> Result<InspectorExpressionOutput<String>, String> {
        if let Some(id) = timeline_id {
            self.ensure_timeline(target, path, id)?;
        }
        dispatch_step!(self, target, path, T, {
            let outcome = self.video_expression_output::<T>(target, path)?;
            let value = T::variants()
                .iter()
                .find(|v| v.value == outcome.value)
                .expect("evaluated timeline step must be one of its declared variants")
                .key
                .to_string();
            Ok(InspectorExpressionOutput {
                value,
                error: outcome.error,
            })
        })
    }

    pub(crate) fn scalar_expression_output(
        &self,
        target: &InspectorTarget,
        path: &str,
        timeline_id: Option<uuid::Uuid>,
    ) -> Result<InspectorExpressionOutput, String> {
        if matches!(target, InspectorTarget::Item(ItemAddress::Video { .. })) {
            if path.starts_with("/modifiers/")
                && let Some(id) = timeline_id
            {
                return self.video_modifier_expression_output(
                    target,
                    path,
                    id,
                    crate::visual_modifiers::visual_modifier_number,
                );
            }
            if let Some(id) = timeline_id {
                self.ensure_timeline(target, path, id)?;
            }
            return self.video_expression_output(target, path);
        }
        let (value, _) = self.snapshot_json_timeline::<f32>(target, path, "inspector timeline")?;
        let project = self.project.borrow();
        let local_time = audio_modifier_evaluation_time(&project, &self.player_state, target)?;
        let item = project
            .audio_item(audio_item_address(target)?)
            .ok_or("audio item is no longer available")?;
        let evaluation = shrimply_project_evaluation::VisualEvaluation::for_audio_item_local_time(
            &project, item, local_time,
        );
        let outcome = shrimply_project_evaluation::resolve_with_error(
            &value,
            &evaluation,
            &mut self.expression_cache.borrow_mut(),
        );
        Ok(InspectorExpressionOutput {
            value: outcome.value,
            error: outcome.error,
        })
    }

    pub(crate) fn vector2_expression_output(
        &self,
        target: &InspectorTarget,
        path: &str,
        timeline_id: Option<uuid::Uuid>,
    ) -> Result<InspectorExpressionOutput<Vec2>, String> {
        if path.starts_with("/modifiers/")
            && let Some(id) = timeline_id
        {
            return self.video_modifier_expression_output(
                target,
                path,
                id,
                crate::visual_modifiers::visual_modifier_vector2,
            );
        }
        if let Some(id) = timeline_id {
            self.ensure_timeline(target, path, id)?;
        }
        self.video_expression_output(target, path)
    }

    pub(crate) fn vector3_expression_output(
        &self,
        target: &InspectorTarget,
        path: &str,
        timeline_id: uuid::Uuid,
    ) -> Result<InspectorExpressionOutput<Vec3>, String> {
        if path.starts_with("/modifiers/") {
            self.video_modifier_expression_output(
                target,
                path,
                timeline_id,
                crate::visual_modifiers::visual_modifier_vector3,
            )
        } else {
            self.ensure_timeline(target, path, timeline_id)?;
            self.video_expression_output(target, path)
        }
    }

    pub(crate) fn color_expression_output(
        &self,
        target: &InspectorTarget,
        path: &str,
        timeline_id: uuid::Uuid,
    ) -> Result<InspectorExpressionOutput<Color<u8>>, String> {
        self.video_modifier_expression_output(target, path, timeline_id, video_color_value)
    }

    pub(crate) fn text_expression_output(
        &self,
        target: &InspectorTarget,
        path: &str,
        timeline_id: uuid::Uuid,
    ) -> Result<InspectorExpressionOutput<String>, String> {
        self.video_modifier_expression_output(target, path, timeline_id, crate::timeline_text::video_value)
    }

    pub(crate) fn u32_expression_output(
        &self,
        target: &InspectorTarget,
        path: &str,
        timeline_id: uuid::Uuid,
    ) -> Result<InspectorExpressionOutput<u32>, String> {
        self.video_modifier_expression_output(target, path, timeline_id, video_integer_value)
    }

    pub(crate) fn video_expression_output<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
    ) -> Result<InspectorExpressionOutput<T>, String>
    where
        T: TimelineExpressionValue + DeserializeOwned,
    {
        self.eval_video_item(target, |item| {
            let serialized = transform_expression_value(item, path).unwrap_or_else(|| {
                serde_json::to_value(item)
                    .expect("video item must serialize")
                    .pointer(path)
                    .cloned()
                    .unwrap_or(Value::Null)
            });
            serde_json::from_value(serialized)
                .map_err(|error| format!("invalid timeline expression value at {path}: {error}"))
        })
    }

    pub(crate) fn video_modifier_expression_output<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        timeline_id: uuid::Uuid,
        timeline: for<'a> fn(&'a VideoItem, &str, uuid::Uuid) -> Option<&'a TimelineValue<T>>,
    ) -> Result<InspectorExpressionOutput<T>, String>
    where
        T: TimelineExpressionValue,
    {
        self.eval_video_item(target, |item| {
            timeline(item, path, timeline_id)
                .cloned()
                .ok_or_else(|| format!("expression timeline is unavailable: {path}"))
        })
    }

    fn eval_video_item<T: TimelineExpressionValue>(
        &self,
        target: &InspectorTarget,
        extract: impl FnOnce(&VideoItem) -> Result<TimelineValue<T>, String>,
    ) -> Result<InspectorExpressionOutput<T>, String> {
        if &self.target() != target {
            return Err("inspector target changed".to_string());
        }
        let player = crate::model::player_snapshot(&self.player_state);
        let project = self.project.borrow();
        let address = video_item_address(target)?;
        let position = project
            .timeline_time_to_sequence(&address.track(), player.position)
            .ok_or("expression time is no longer available")?;
        let item = project
            .video_item(address)
            .ok_or("expression item is no longer available")?;
        let value = extract(item)?;
        let audio = self.sample_audio(&project, player.position, player.revision);
        let evaluation = shrimply_project_evaluation::VisualEvaluation::for_item_with_audio(
            &project, item, position, &audio,
        );
        let outcome = shrimply_project_evaluation::resolve_with_error(
            &value,
            &evaluation,
            &mut self.expression_cache.borrow_mut(),
        );
        Ok(InspectorExpressionOutput {
            value: outcome.value,
            error: outcome.error,
        })
    }
}

pub(crate) fn serialize_value<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).expect("timeline value must serialize")
}

fn transform_expression_value(item: &VideoItem, path: &str) -> Option<Value> {
    let value = match path {
        "/transform/position" => serde_json::to_value(&item.transform.position),
        "/transform/anchor" => serde_json::to_value(&item.transform.anchor),
        "/transform/scale" => serde_json::to_value(&item.transform.scale),
        "/transform/shear" => serde_json::to_value(&item.transform.shear),
        "/transform/rotation_degrees" => serde_json::to_value(&item.transform.rotation_degrees),
        _ => return None,
    };
    Some(value.expect("transform timeline must serialize"))
}

fn video_color_value<'a>(
    item: &'a VideoItem,
    path: &str,
    timeline_id: uuid::Uuid,
) -> Option<&'a TimelineValue<Color<u8>>> {
    if path.starts_with("/content/generator/") {
        crate::background::color_value(item, timeline_id)
    } else if path.starts_with("/content/") {
        crate::paint::color_value(item, path, timeline_id)
            .or_else(|| crate::generated::color_value(item, path, timeline_id))
            .or_else(|| {
                let shrimply_project_document::project::VideoItemContent::Obj(scene) =
                    &item.content
                else {
                    return None;
                };
                crate::scene_3d::color(scene, timeline_id)
            })
    } else {
        crate::visual_modifiers::visual_modifier_color(item, path, timeline_id)
    }
}

fn video_integer_value<'a>(
    item: &'a VideoItem,
    path: &str,
    timeline_id: uuid::Uuid,
) -> Option<&'a TimelineValue<u32>> {
    if path.starts_with("/content/generator/") {
        crate::background::integer_value(item, timeline_id)
    } else {
        crate::generated::integer_value(item, path, timeline_id)
    }
}

pub(crate) fn video_item_address(target: &InspectorTarget) -> Result<&ItemAddress, String> {
    let InspectorTarget::Item(address @ ItemAddress::Video { .. }) = target else {
        return Err("keyframe target is not a video item".to_string());
    };
    Ok(address)
}

pub(crate) fn scalar_item_address(target: &InspectorTarget) -> Result<&ItemAddress, String> {
    match target {
        InspectorTarget::Item(
            address @ (ItemAddress::Audio { .. } | ItemAddress::Video { .. }),
        ) => Ok(address),
        _ => Err("scalar keyframe target is not an audio or video item".to_string()),
    }
}

fn sampling_method_target(
    project: &shrimply_project_document::project::Project,
    target: &InspectorTarget,
    path: &str,
) -> Result<bool, String> {
    let item = project
        .video_item(video_item_address(target)?)
        .ok_or("video item is no longer available")?;
    Ok(crate::visual_modifiers::is_sampling_method(item, path))
}

fn mask_mode_target(
    project: &shrimply_project_document::project::Project,
    target: &InspectorTarget,
    path: &str,
) -> Result<bool, String> {
    let item = project
        .video_item(video_item_address(target)?)
        .ok_or("video item is no longer available")?;
    Ok(crate::visual_modifiers::is_mask_mode(item, path))
}
