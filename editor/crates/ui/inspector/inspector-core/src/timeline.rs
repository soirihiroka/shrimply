use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use shrimply_project_document::project::{ItemAddress, Time, VideoItem};
use shrimply_property_model::timeline_value::{
    DiscreteEditPolicy, TimelineExpressionValue, TimelineValue, TimelineValueType,
    edit_discrete_value,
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
            TextDirection, TextFontStyle, TextHorizontalAlign, VerticalAlign as TextVerticalAlign,
            VoronoiFill, VoronoiMetric,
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
                    .video_item($crate::timeline::video_item_address($target)?)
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
            && $crate::timeline::modifier_path_matches(
                &$controller.project.borrow(),
                $target,
                $path,
                crate::visual_modifiers::is_sampling_method,
            )?
        {
            run!(VideoSampleMethod)
        } else if $path.ends_with("/effect/effect/config/mode")
            && $crate::timeline::modifier_path_matches(
                &$controller.project.borrow(),
                $target,
                $path,
                crate::visual_modifiers::is_mask_mode,
            )?
        {
            run!(MaskMode)
        } else if crate::paint::paint_taper_path($path) {
            run!(PaintTaper)
        } else {
            match $path {
                "/content/shape" => run!(ShapeKind),
                "/content/rounding_strategy" => run!(ShapeRoundingStrategy),
                "/content/h_align" => run!(TextHorizontalAlign),
                "/content/v_align" => run!(TextVerticalAlign),
                "/content/direction" => run!(TextDirection),
                "/content/font_style" => run!(TextFontStyle),
                crate::gaussian_3d::MODEL_ROTATION_ORDER_PATH => {
                    run!(shrimply_3dgs_core::RotationOrder)
                }
                "/compositing/blend_mode" => run!(LayerBlendMode),
                p if p == "/sample_method" || p.ends_with("/effect/effect/sample_method") => {
                    run!(VideoSampleMethod)
                }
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
        match $control.kind {
            crate::ControlKind::LayeredBoolean => {
                type $ty = shrimply_property_model::timeline_value::TimelineBool;
                $body
            }
            crate::ControlKind::LayeredSelector => {
                crate::timeline::dispatch_step!($controller, $target, $path, $ty, $body)
            }
            _ => crate::timeline::dispatch_layered!(curve: $controller, $control, $ty, $body, $err),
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

    pub(crate) fn snapshot_json_timeline<T: TimelineValueType + DeserializeOwned>(
        &self,
        target: &InspectorTarget,
        path: &str,
        label: &str,
    ) -> Result<(TimelineValue<T>, InspectorRuntime), String> {
        if self.target() != *target {
            return Err("inspector target changed".into());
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

    pub(crate) fn edit_json_timeline<T: TimelineValueType + DeserializeOwned + Serialize>(
        &self,
        target: &InspectorTarget,
        path: &str,
        kind: EditKind,
        commit: InspectorCommit<'_>,
        edit: impl FnOnce(&mut TimelineValue<T>, InspectorRuntime) -> Result<bool, String>,
    ) -> Result<(), String> {
        let (mut value, runtime) = self.snapshot_json_timeline::<T>(target, path, "timeline")?;
        if !edit(&mut value, runtime)? {
            return Ok(());
        }
        self.commit_timeline_json(target, kind, path, crate::present::json(&value), commit)
    }

    pub(crate) fn canonical_keyframe_time(
        &self,
        address: &ItemAddress,
        time: Time,
    ) -> Result<Time, String> {
        canonical_time(&self.project.borrow(), address, time)
    }

    pub fn current_keyframe_time(&self, target: &InspectorTarget) -> Result<Time, String> {
        let address = match target {
            InspectorTarget::Item(address) | InspectorTarget::Transition { item: address, .. } => {
                address
            }
            _ => return Err("inspector target has no keyframe time".into()),
        };
        self.project
            .borrow()
            .keyframe_time(
                address,
                shrimply_editor_state::player_state::current_time(&self.player_state),
            )
            .ok_or_else(|| "the current item keyframe time is no longer available".into())
    }

    pub(crate) fn move_typed_keyframes<T: TimelineValueType + DeserializeOwned + Serialize>(
        &self,
        target: &InspectorTarget,
        path: &str,
        changes: &[AudioModifierKeyframeMove],
        label: &str,
        commit: InspectorCommit<'_>,
        parse: impl Fn(f64) -> Result<T, String>,
    ) -> Result<Vec<Time>, String> {
        if changes.is_empty() {
            return Ok(Vec::new());
        }
        let address = scalar_item_address(target)?;
        let moves = {
            let project = self.project.borrow();
            changes
                .iter()
                .map(|c| {
                    Ok((
                        c.old_time,
                        canonical_time(&project, address, c.time)?,
                        parse(c.displayed_value * c.store_multiplier)?,
                    ))
                })
                .collect::<Result<Vec<_>, String>>()?
        };
        let (mut value, _) = self.snapshot_json_timeline::<T>(target, path, label)?;
        if !crate::keyframe_model::update_keyframes(&mut value, &moves) {
            return Err(format!(
                "{label} contains invalid values or stale source keys"
            ));
        }
        self.set_live_keyframe_graph_value_with_commit(
            target,
            path,
            crate::present::json(&value),
            commit,
        )?;
        Ok(moves.iter().map(|c| c.1).collect())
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

    pub(crate) fn video_expression_output<T: TimelineExpressionValue + DeserializeOwned>(
        &self,
        target: &InspectorTarget,
        path: &str,
    ) -> Result<InspectorExpressionOutput<T>, String> {
        if &self.target() != target {
            return Err("inspector target changed".into());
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

pub(crate) fn canonical_time(
    project: &shrimply_project_document::project::Project,
    address: &ItemAddress,
    time: Time,
) -> Result<Time, String> {
    project
        .keyframe_timeline_time(address, time)
        .and_then(|t| project.keyframe_time(address, t))
        .ok_or_else(|| "keyframe time is no longer available".into())
}

pub(crate) fn edit_text_value(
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
        return Err("keyframe target is not a video item".into());
    };
    Ok(address)
}

pub(crate) fn scalar_item_address(target: &InspectorTarget) -> Result<&ItemAddress, String> {
    match target {
        InspectorTarget::Item(
            address @ (ItemAddress::Audio { .. } | ItemAddress::Video { .. }),
        ) => Ok(address),
        _ => Err("scalar keyframe target is not an audio or video item".into()),
    }
}

pub(crate) fn modifier_path_matches(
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
