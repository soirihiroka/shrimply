use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use shrimply_project_document::project::{ItemAddress, PaintDrawing, Time, VideoItem};
use shrimply_property_model::Color;
use shrimply_property_model::timeline_value::{
    CurveEditPolicy, CurveKeyframeInsert, DiscreteEditPolicy, TextInterpolation, TimelineBase,
    TimelineBool, TimelineCurveKeyframe, TimelineExpressionValue, TimelineStep, TimelineValue,
    TimelineValueType, edit_curve_value, edit_discrete_value,
};

use crate::audio_modifiers::{audio_item_address, audio_modifier_evaluation_time};
use crate::model::{AudioModifierKeyframeMove, EditKind};
use crate::{
    InspectorCommit, InspectorController, InspectorExpressionOutput, InspectorRuntime,
    InspectorTarget,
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
        macro_rules! run {
            ($t:ty) => {{
                type $ty = $t;
                $body
            }};
        }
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
                ("/content/generator/mode", BackgroundKind::ColorGradient) => run!(GradientMode),
                ("/content/generator/mode", BackgroundKind::PerlinNoise) => run!(PerlinMode),
                ("/content/generator/curve", _) => run!(Curve),
                ("/content/generator/line_style", _) => run!(GridLineStyle),
                ("/content/generator/distribution", _) => run!(NoiseDistribution),
                ("/content/generator/color_mode", _) => run!(NoiseColorMode),
                ("/content/generator/fill", BackgroundKind::Rainbow) => run!(RainbowFill),
                ("/content/generator/fill", BackgroundKind::Voronoi) => run!(VoronoiFill),
                ("/content/generator/bands", _) => run!(RainbowBands),
                ("/content/generator/metric", _) => run!(VoronoiMetric),
                _ => Err(format!("unknown background step timeline: {}", $path)),
            }
        } else if $path.ends_with("/effect/effect/config/method")
            && modifier_path_matches(
                &$controller.project.borrow(),
                $target,
                $path,
                crate::visual_modifiers::is_sampling_method,
            )?
        {
            run!(VideoSampleMethod)
        } else if $path.ends_with("/effect/effect/config/mode")
            && modifier_path_matches(
                &$controller.project.borrow(),
                $target,
                $path,
                crate::visual_modifiers::is_mask_mode,
            )?
        {
            run!(MaskMode)
        } else if let Some(timeline) = crate::generated::step_timeline($path) {
            use crate::generated::StepTimeline::*;
            match timeline {
                Shape => run!(ShapeKind),
                Rounding => run!(ShapeRoundingStrategy),
                HorizontalAlign => run!(TextHorizontalAlign),
                VerticalAlign => run!(VerticalAlign),
                Direction => run!(TextDirection),
                FontStyle => run!(TextFontStyle),
            }
        } else if crate::paint::paint_taper_path($path) {
            run!(PaintTaper)
        } else {
            match $path {
                crate::gaussian_3d::MODEL_ROTATION_ORDER_PATH => {
                    run!(shrimply_3dgs_core::RotationOrder)
                }
                p if p == "/sample_method" || p.ends_with("/effect/effect/sample_method") => {
                    run!(VideoSampleMethod)
                }
                "/compositing/blend_mode" => run!(LayerBlendMode),
                p if p.ends_with("/effect/effect/config/operation") => run!(ErodeDilateOperation),
                p if p.ends_with("/effect/effect/config/pattern") => run!(DitheringPattern),
                p if p.ends_with("/effect/effect/config/color_mode") => run!(DitheringColorMode),
                p if p.ends_with("/effect/effect/config/version") => run!(KuwaharaVersion),
                p if p.ends_with("/effect/effect/config/row_offset_axis") => {
                    run!(RepeatOffsetAxis)
                }
                p if p.ends_with("/effect/effect/config/address_mode") => run!(TextureAddressMode),
                p if p.ends_with("/effect/effect/config/mode") => run!(HalftoneMode),
                _ => Err(format!("unknown step timeline: {}", $path)),
            }
        }
    }};
}

/// Dispatch any layered control to its concrete `TimelineValueType` `T`.
macro_rules! dispatch_layered {
    (curve: $controller:expr, $control:expr, $ty:ident, $body:expr, $err:expr) => {{
        use crate::{ControlKind, section::ScalarStorage};
        macro_rules! go {
            ($t:ty) => {{
                type $ty = $t;
                $body
            }};
        }
        if $control.scalar_storage == ScalarStorage::UnsignedInteger {
            go!(u32)
        } else {
            match $control.kind {
                ControlKind::LayeredNumber => go!(f32),
                ControlKind::LayeredVector2 => go!(panko::Vec2),
                ControlKind::LayeredVector3 => go!(panko::Vec3),
                ControlKind::LayeredColor => go!(shrimply_property_model::Color<u8>),
                ControlKind::LayeredText => go!(String),
                ControlKind::LayeredDrawing => {
                    go!(shrimply_project_document::project::PaintDrawing)
                }
                _ => Err($err.into()),
            }
        }
    }};
    ($controller:expr, $target:expr, $path:expr, $control:expr, $ty:ident, $body:expr, $err:expr) => {{
        use crate::{ControlKind, section::ScalarStorage};
        macro_rules! go {
            ($t:ty) => {{
                type $ty = $t;
                $body
            }};
        }
        if $control.scalar_storage == ScalarStorage::UnsignedInteger {
            go!(u32)
        } else {
            match $control.kind {
                ControlKind::LayeredNumber => go!(f32),
                ControlKind::LayeredVector2 => go!(panko::Vec2),
                ControlKind::LayeredVector3 => go!(panko::Vec3),
                ControlKind::LayeredColor => go!(shrimply_property_model::Color<u8>),
                ControlKind::LayeredText => go!(String),
                ControlKind::LayeredDrawing => {
                    go!(shrimply_project_document::project::PaintDrawing)
                }
                ControlKind::LayeredBoolean => {
                    go!(shrimply_property_model::timeline_value::TimelineBool)
                }
                ControlKind::LayeredSelector => {
                    crate::timeline::dispatch_step!($controller, $target, $path, $ty, $body)
                }
                _ => Err($err.into()),
            }
        }
    }};
}
pub(crate) use dispatch_layered;
pub(crate) use dispatch_step;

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
        if self.target() != *target {
            return Err("inspector target changed".to_string());
        }
        let project = self.project.borrow();
        let root = crate::model::target_value(&project, target)
            .ok_or_else(|| format!("{label} is no longer available: {path}"))?;
        let runtime = crate::model::target_runtime(&project, &self.player_state, target);
        let value = serde_json::from_value(
            root.pointer(path)
                .cloned()
                .ok_or_else(|| format!("{label} is no longer available: {path}"))?,
        )
        .map_err(|error| format!("invalid {label}: {error}"))?;
        Ok((value, runtime))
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
        if !crate::keyframe_model::normalize_clipboard_times(&project, address, &mut clipboard) {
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
            crate::keyframe_model::clipboard_paste_times(&project, address, &clipboard, time)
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

    pub(crate) fn seek_item_keyframe(
        &self,
        address: &ItemAddress,
        time: Time,
    ) -> Result<(), String> {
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
        self.set_live_keyframe_graph_value_with_commit(
            target,
            path,
            serialize_value(&value),
            commit,
        )?;
        Ok(moves.into_iter().map(|(_, time)| time).collect())
    }

    pub(crate) fn delete_discrete_json_keyframes<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
        times: &[Time],
        use_frame_step: bool,
        fallback: Option<T>,
        commit: InspectorCommit<'_>,
    ) -> Result<(), String>
    where
        T: TimelineValueType + DeserializeOwned + Serialize,
    {
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, rt| {
            let step = if use_frame_step {
                rt.frame_step
            } else {
                Time::ZERO
            };
            crate::keyframe_model::edit_keyframe_selection(v, times, |v, time| {
                Ok(crate::keyframe_model::delete_discrete_keyframe(
                    v,
                    time,
                    step,
                    fallback.clone(),
                ))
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
            Ok(crate::keyframe_model::delete_keyframes(
                v,
                times,
                eval,
                Time::ZERO,
            ))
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
            let changed =
                shrimply_property_model::timeline_value::add_curve_keyframe(v, time, clamp);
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
            Ok(crate::keyframe_model::add_discrete_keyframe(
                v,
                time,
                rt.frame_step,
            ))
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
        self.commit_timeline_json(
            target,
            EditKind::Structural,
            path,
            serialize_value(&value),
            commit,
        )?;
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
        T: TimelineValueType + DeserializeOwned + Serialize,
        T::Keyframe: crate::keyframe_model::CurveKeyframe<T>,
    {
        let interpolation = crate::keyframe_model::interpolation(interpolation_index)?;
        self.edit_json_timeline::<T>(target, path, EditKind::Structural, commit, |v, _| {
            Ok(crate::keyframe_model::set_interpolation(
                v,
                owner_id,
                interpolation,
            ))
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
                Ok(crate::keyframe_model::set_discrete_value(
                    v,
                    time,
                    next.into(),
                    rt.frame_step,
                ))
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
            Ok(shrimply_property_model::timeline_value::edit_curve_value(
                v,
                time,
                next,
                PartialEq::eq,
                CurveEditPolicy {
                    unchanged_keyframe_is_noop: true,
                    insert: if v.value_at(rt.local_time.unwrap_or(Time::ZERO)) == next {
                        CurveKeyframeInsert::Skip
                    } else {
                        CurveKeyframeInsert::Default
                    },
                },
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
            Ok(edit_text_value(v, time, next, rt.frame_step))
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
            let current = v.value_at(time);
            Ok(matches!(&v.base, TimelineBase::Keyframes(_))
                && edit_text_value(v, time, current, rt.frame_step))
        })
    }

    pub(crate) fn text_keyframe_text_interpolation(
        &self,
        target: &InspectorTarget,
        path: &str,
        owner_id: uuid::Uuid,
    ) -> Result<usize, String> {
        let (value, _) = self.snapshot_json_timeline::<String>(target, path, "text timeline")?;
        let TimelineBase::Keyframes(keyframes) = &value.base else {
            return Err("text keyframe is no longer available".into());
        };
        let interpolation = keyframes
            .iter()
            .find(|k| k.id == owner_id)
            .map(|k| k.text_interpolation_to_next)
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
            let TimelineBase::Keyframes(keyframes) = &mut v.base else {
                return Err("text keyframes are no longer enabled".into());
            };
            let keyframe = keyframes
                .iter_mut()
                .find(|k| k.id == owner_id)
                .ok_or("text keyframe is no longer available")?;
            if keyframe.text_interpolation_to_next == interpolation {
                return Ok(false);
            }
            keyframe.text_interpolation_to_next = interpolation;
            Ok(true)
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

    fn move_typed_keyframes<T: TimelineValueType + DeserializeOwned + Serialize>(
        &self,
        target: &InspectorTarget,
        path: &str,
        changes: &[AudioModifierKeyframeMove],
        label: &str,
        err: &str,
        commit: InspectorCommit<'_>,
        parse: impl Fn(f64) -> Result<T, String>,
        apply: impl FnOnce(&mut TimelineValue<T>, &[(Time, Time, T)]) -> bool,
    ) -> Result<Vec<Time>, String> {
        if changes.is_empty() {
            return Ok(Vec::new());
        }
        let address = scalar_item_address(target)?;
        let moves = changes
            .iter()
            .map(|c| {
                Ok((
                    c.old_time,
                    self.canonical_keyframe_time(address, c.time)?,
                    parse(c.displayed_value * c.store_multiplier)?,
                ))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let (mut value, _) = self.snapshot_json_timeline::<T>(target, path, label)?;
        if !apply(&mut value, &moves) {
            return Err(err.into());
        }
        self.set_live_keyframe_graph_value_with_commit(
            target,
            path,
            serialize_value(&value),
            commit,
        )?;
        Ok(moves.iter().map(|c| c.1).collect())
    }

    pub(crate) fn move_u32_keyframes(
        &self,
        target: &InspectorTarget,
        path: &str,
        changes: &[AudioModifierKeyframeMove],
        commit: InspectorCommit<'_>,
    ) -> Result<Vec<Time>, String> {
        self.move_typed_keyframes(
            target,
            path,
            changes,
            "integer timeline",
            "integer keyframe move contains stale source keys",
            commit,
            |val| {
                if !val.is_finite()
                    || val.fract() != 0.0
                    || !(0.0..=f64::from(u32::MAX)).contains(&val)
                {
                    return Err(format!("invalid background integer: {val}"));
                }
                Ok(val as u32)
            },
            |v, moves| crate::keyframe_model::update_keyframes(v, moves),
        )
    }

    pub(crate) fn move_scalar_keyframes(
        &self,
        target: &InspectorTarget,
        path: &str,
        changes: &[AudioModifierKeyframeMove],
        constraint: crate::NumberConstraint,
        commit: InspectorCommit<'_>,
    ) -> Result<Vec<Time>, String> {
        self.move_typed_keyframes(
            target,
            path,
            changes,
            "scalar timeline",
            "scalar keyframe move contains invalid values or stale source keys",
            commit,
            |val| Ok(val as f32),
            |v, moves| {
                let clamped: Vec<_> = moves
                    .iter()
                    .map(|&(old, time, stored)| (old, time, constraint.clamp_f32(stored)))
                    .collect();
                clamped.iter().all(|(_, _, stored)| stored.is_finite())
                    && crate::keyframe_model::update_keyframes(v, &clamped)
            },
        )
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

    // --- Expression evaluation ---

    pub(crate) fn step_expression_output(
        &self,
        target: &InspectorTarget,
        path: &str,
    ) -> Result<InspectorExpressionOutput<String>, String> {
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
    ) -> Result<InspectorExpressionOutput, String> {
        if matches!(target, InspectorTarget::Item(ItemAddress::Video { .. })) {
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

    pub(crate) fn video_expression_output<T>(
        &self,
        target: &InspectorTarget,
        path: &str,
    ) -> Result<InspectorExpressionOutput<T>, String>
    where
        T: TimelineExpressionValue + DeserializeOwned,
    {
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
        let serialized = transform_expression_value(item, path).unwrap_or_else(|| {
            serde_json::to_value(item)
                .expect("video item must serialize")
                .pointer(path)
                .cloned()
                .unwrap_or(Value::Null)
        });
        let value: TimelineValue<T> = serde_json::from_value(serialized)
            .map_err(|error| format!("invalid timeline expression value at {path}: {error}"))?;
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

fn edit_text_value(
    value: &mut TimelineValue<String>,
    time: Time,
    next: String,
    frame_step: Time,
) -> bool {
    edit_discrete_value(
        value,
        time,
        next,
        |left, right| crate::keyframe_model::same_frame(left, right, frame_step),
        DiscreteEditPolicy {
            unchanged_is_noop: true,
            sort_updated_keyframe: true,
        },
    )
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

fn modifier_path_matches(
    project: &shrimply_project_document::project::Project,
    target: &InspectorTarget,
    path: &str,
    check: fn(&VideoItem, &str) -> bool,
) -> Result<bool, String> {
    let item = project
        .video_item(video_item_address(target)?)
        .ok_or("video item is no longer available")?;
    Ok(check(item, path))
}
