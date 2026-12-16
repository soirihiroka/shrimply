#![recursion_limit = "256"]
mod expressions;
pub mod signals;

pub use shrimply_project_document::project;

use panko::Vec2;
use uuid::Uuid;

pub use expressions::{
    ExpressionDiagnostic, PropertyExpression, TransformExpressionCache, expression_symbols,
};
use panko_core::Fraction;
pub use panko_media::FrameVolumeMixer;
pub use shrimply_lip_sync::{FrameAudioAnalysis, FrameMouthMixer, MouthShape, MouthValue};

use shrimply_project_document::project::{
    AudioItem, CanvasSize, PaintDrawing, PaintFillOptions, PaintStrokeEndOptions,
    PaintStrokeOptions, PaintTextureOptions, Project, ResolvedPaintFillOptions,
    ResolvedPaintStrokeEndOptions, ResolvedPaintStrokeOptions, ResolvedPaintTextureOptions,
    ResolvedTransform, Time, Transform, VideoItem, generated_item_animation_time,
    generated_item_keyframe_span, generated_item_time,
};
use shrimply_property_model::timeline_value::*;

#[derive(Clone)]
pub struct VisualEvaluation {
    signals: Option<signals::Context>,
    pub(crate) item_id: Uuid,
    pub(crate) local_time: Time,
    pub(crate) expression_time: Time,
    pub(crate) duration: Time,
    pub(crate) item_start: Time,
    pub(crate) item_end: Time,
    pub(crate) fps: Fraction,
    pub(crate) canvas_size: CanvasSize,
    pub(crate) source_width: u32,
    pub(crate) source_height: u32,
    pub(crate) volume_mixer: FrameVolumeMixer,
    pub(crate) mouth_mixer: FrameMouthMixer,
    pub(crate) seed: u64,
    pub(crate) item_seed: u64,
}

impl VisualEvaluation {
    pub fn for_item(project: &Project, item: &VideoItem, position: Time) -> Self {
        let audio = FrameAudioAnalysis::silent(project.audio_tracks.len());
        Self::for_item_with_audio(project, item, position, &audio)
    }

    pub fn for_item_with_audio(
        project: &Project,
        item: &VideoItem,
        position: Time,
        audio: &FrameAudioAnalysis,
    ) -> Self {
        let mut sample = Self::video_sample(project, item, position, audio);
        sample.signals = signals::Context::video(project, item, position);
        sample
    }

    fn video_sample(
        project: &Project,
        item: &VideoItem,
        position: Time,
        audio: &FrameAudioAnalysis,
    ) -> Self {
        let local_time = generated_item_time(item, position).unwrap_or(Time::ZERO);
        Self::with_times(
            project,
            item,
            local_time,
            generated_item_animation_time(item, position),
            audio,
        )
    }

    pub fn for_audio_item_local_time(
        project: &Project,
        item: &AudioItem,
        local_time: Time,
    ) -> Self {
        let mut sample = Self::audio_sample(project, item, local_time);
        sample.signals =
            signals::Context::new(project, item, item.start.saturating_add(local_time), false);
        sample
    }

    fn audio_sample(project: &Project, item: &AudioItem, local_time: Time) -> Self {
        let item_seed = item.id.as_u128() as u64;
        Self {
            signals: None,
            item_id: item.id,
            local_time,
            expression_time: local_time,
            duration: item
                .end
                .saturating_sub(item.start)
                .max(item.start.saturating_sub(item.end)),
            item_start: item.start,
            item_end: item.end,
            fps: project.fps,
            canvas_size: project.canvas_size,
            source_width: 0,
            source_height: 0,
            volume_mixer: FrameVolumeMixer::silent(project.audio_tracks.len()),
            mouth_mixer: FrameMouthMixer::silent(project.audio_tracks.len()),
            seed: local_time.as_nanos_i128() as u64 ^ item_seed,
            item_seed,
        }
    }

    pub fn for_item_local_time_with_audio(
        project: &Project,
        item: &VideoItem,
        local_time: Time,
        audio: &FrameAudioAnalysis,
    ) -> Self {
        let mut sample = Self::with_times(project, item, local_time, local_time, audio);
        let position = item
            .start
            .saturating_add(local_time.signed_sub(item.animation_time_offset));
        sample.signals = signals::Context::video(project, item, position);
        sample
    }

    fn with_times(
        project: &Project,
        item: &VideoItem,
        local_time: Time,
        expression_time: Time,
        audio: &FrameAudioAnalysis,
    ) -> Self {
        let item_seed = item.id.as_u128() as u64;
        let duration = generated_item_keyframe_span(item)
            .map(|(start, end)| end.saturating_sub(start))
            .unwrap_or_else(|| item.end.saturating_sub(item.start));
        Self {
            signals: None,
            item_id: item.id,
            local_time,
            expression_time,
            duration,
            item_start: item.start,
            item_end: item.end,
            fps: item.evaluation_frame_rate(project.fps),
            canvas_size: project.canvas_size,
            source_width: item.source_width,
            source_height: item.source_height,
            volume_mixer: audio.volume.clone(),
            mouth_mixer: audio.mouth.clone(),
            seed: expression_time.as_nanos_i128() as u64 ^ item_seed,
            item_seed,
        }
    }

    pub fn local_time(&self) -> Time {
        self.local_time
    }

    pub fn at_local_time(&self, local_time: Time) -> Self {
        let mut evaluation = self.clone();
        if let Some(context) = &mut evaluation.signals {
            context.position = context
                .position
                .saturating_add(local_time.signed_sub(self.local_time));
        }
        evaluation.local_time = local_time;
        evaluation.expression_time = local_time;
        evaluation.seed = local_time.as_nanos_i128() as u64 ^ evaluation.item_seed;
        evaluation
    }
}

pub type TransformEvaluation = VisualEvaluation;

pub struct ExpressionOutcome<T> {
    pub value: T,
    pub error: Option<String>,
}

pub fn resolve<T: TimelineValueType>(
    value: &TimelineValue<T>,
    eval: &TransformEvaluation,
    cache: &mut TransformExpressionCache,
) -> T {
    resolve_with_error(value, eval, cache).value
}

pub fn resolve_with_error<T: TimelineValueType>(
    value: &TimelineValue<T>,
    eval: &TransformEvaluation,
    cache: &mut TransformExpressionCache,
) -> ExpressionOutcome<T> {
    let base = value.value_at(eval.local_time);
    let Some(expression) = value.active_expression() else {
        return ExpressionOutcome {
            value: base,
            error: None,
        };
    };
    match cache.resolve_property(eval, value.id, expression, &base) {
        Ok(value) => ExpressionOutcome { value, error: None },
        Err(error) => ExpressionOutcome {
            value: base,
            error: Some(error),
        },
    }
}

pub fn resolve_paint_drawing(
    value: &TimelineValue<PaintDrawing>,
    eval: &TransformEvaluation,
    cache: &mut TransformExpressionCache,
    palette_len: usize,
) -> PaintDrawing {
    let base = value.value_at(eval.local_time);
    let drawing = resolve(value, eval, cache);
    let valid = palette_len > 0
        && drawing.strokes.iter().all(|s| s.color_index < palette_len)
        && drawing.fills.iter().all(|f| f.color_index < palette_len);
    if valid { drawing } else { base }
}

macro_rules! resolve_struct {
    ($dst:path, $src:expr, $eval:expr, $cache:expr;
        $(copy: [$($c:ident),* $(,)?],)?
        $(val: [$($v:ident),* $(,)?],)?
        $(extra: { $($k:ident : $e:expr),* $(,)? },)?
    ) => {{
        let src = $src;
        $dst {
            $($($c: src.$c,)*)?
            $($($v: resolve(&src.$v, $eval, $cache),)*)?
            $($($k: $e,)*)?
        }
    }};
}

pub fn resolve_obj_scene(
    scene: &shrimply_scene_3d::ObjScene,
    eval: &VisualEvaluation,
    cache: &mut TransformExpressionCache,
) -> shrimply_scene_3d::ResolvedObjScene {
    use shrimply_scene_3d::{
        ResolvedCamera3d, ResolvedEnvironment3d, ResolvedObjScene, ResolvedPbrMaterial,
        ResolvedShadowReceiverPlane3d, ResolvedToonMaterial, ResolvedToonOutline,
        ResolvedTransform3d,
    };

    let toon = &scene.material.toon;
    ResolvedObjScene {
        model: resolve_struct!(ResolvedTransform3d, &scene.model, eval, cache;
            val: [position, anchor, rotation_degrees, rotation_order, scale],
        ),
        camera: resolve_struct!(ResolvedCamera3d, &scene.camera, eval, cache;
            copy: [projection, anti_aliasing, background_plane_enabled, background_address_mode],
            val: [
                position, rotation_degrees, vertical_fov_degrees, orthographic_height,
                focus_distance, background_distance, background_intensity, f_stop, exposure_ev,
            ],
        ),
        material: resolve_struct!(ResolvedPbrMaterial, &scene.material, eval, cache;
            copy: [path_tracing, light_sampling_quality, denoising, normal_mode, shading_model],
            val: [base_color, metallic, roughness, subsurface, clearcoat, sheen, transmission, ior],
            extra: {
                toon: resolve_struct!(ResolvedToonMaterial, toon, eval, cache;
                    copy: [texture_filter, shadow_kind],
                    val: [
                        bands, color_levels, kuwahara_radius, kuwahara_strength,
                        shadow_color, shadow_strength, shadow_darkest_tone,
                        shadow_dot_size, shadow_dot_density, shadow_dot_distribution_randomness,
                        shadow_dot_size_randomness, shadow_line_direction_degrees, shadow_line_width,
                        shadow_line_density, shadow_line_distribution_randomness,
                        shadow_line_width_randomness, shadow_pattern_softness,
                        shadow_crosshatch_angle_degrees, shadow_crosshatch_max_directions,
                        rim_color, rim_strength, rim_power, specular_size, specular_strength,
                    ],
                    extra: {
                        outline: resolve_struct!(ResolvedToonOutline, &toon.outline, eval, cache;
                            copy: [mode, method, quality],
                            val: [
                                color, width, opacity, depth_threshold, normal_angle_degrees,
                                dog_inner_radius, dog_radius_ratio, dog_threshold, dog_sharpness,
                                offset_variation, width_variation, offset_frequency,
                                width_frequency, aggressiveness, noise_seed, noise_evolution,
                            ],
                        ),
                    },
                ),
            },
        ),
        shadow_receiver: resolve_struct!(ResolvedShadowReceiverPlane3d, &scene.shadow_receiver, eval, cache;
            copy: [composite_enabled],
            val: [intensity, position, rotation_degrees, opacity, shadow_strength, reflection, roughness],
            extra: { enabled: resolve_bool(&scene.shadow_receiver.enabled, eval, cache) },
        ),
        environment: resolve_struct!(ResolvedEnvironment3d, &scene.environment, eval, cache;
            val: [solid_color, rotation_degrees, intensity],
            extra: {
                source: scene.environment.effective_source(),
                file: scene.environment.file.clone(),
            },
        ),
    }
}

pub fn resolve_gaussian_scene(
    scene: &shrimply_3dgs_core::GaussianScene,
    eval: &VisualEvaluation,
    cache: &mut TransformExpressionCache,
) -> shrimply_3dgs_core::RenderParams {
    shrimply_3dgs_core::RenderParams {
        model: resolve_struct!(shrimply_3dgs_core::Transform, &scene.model, eval, cache;
            val: [position, anchor, rotation_degrees, rotation_order, scale],
        ),
        camera: resolve_struct!(shrimply_3dgs_core::Camera, &scene.camera, eval, cache;
            copy: [projection],
            val: [
                position, rotation_degrees, vertical_fov_degrees, orthographic_height,
                focus_distance, f_stop, exposure_ev,
            ],
        ),
    }
}

pub fn resolve_item_transform_with_audio(
    project: &Project,
    item: &VideoItem,
    position: Time,
    audio: &FrameAudioAnalysis,
    cache: &mut TransformExpressionCache,
) -> ResolvedTransform {
    let eval = TransformEvaluation::for_item_with_audio(project, item, position, audio);
    resolve_transform(&item.transform, &eval, cache)
}

pub fn resolve_item_base_transform(
    _project: &Project,
    item: &VideoItem,
    position: Time,
) -> ResolvedTransform {
    let t = generated_item_time(item, position).unwrap_or(Time::ZERO);
    ResolvedTransform {
        position: item.transform.position.value_at(t),
        anchor: item.transform.anchor.value_at(t),
        scale: item.transform.scale.value_at(t),
        shear: item.transform.shear.value_at(t),
        rotation_degrees: item.transform.rotation_degrees.value_at(t),
    }
}

pub fn resolve_transform(
    transform: &Transform,
    eval: &TransformEvaluation,
    cache: &mut TransformExpressionCache,
) -> ResolvedTransform {
    resolve_struct!(ResolvedTransform, transform, eval, cache;
        val: [position, anchor, scale, shear, rotation_degrees],
    )
}

pub fn resolve_scalar(
    value: &TimelineValue<f32>,
    eval: &TransformEvaluation,
    cache: &mut TransformExpressionCache,
) -> f32 {
    resolve(value, eval, cache)
}

pub fn resolve_vec2(
    value: &TimelineValue<Vec2>,
    eval: &TransformEvaluation,
    cache: &mut TransformExpressionCache,
) -> Vec2 {
    resolve(value, eval, cache)
}

pub fn resolve_color(
    value: &TimelineValue<shrimply_property_model::Color<u8>>,
    eval: &TransformEvaluation,
    cache: &mut TransformExpressionCache,
) -> shrimply_project_document::project::Color<u8> {
    resolve(value, eval, cache)
}

pub fn resolve_text(
    value: &TimelineValue<String>,
    eval: &TransformEvaluation,
    cache: &mut TransformExpressionCache,
) -> String {
    resolve(value, eval, cache)
}

pub fn resolve_bool(
    value: &TimelineValue<TimelineBool>,
    eval: &TransformEvaluation,
    cache: &mut TransformExpressionCache,
) -> bool {
    resolve(value, eval, cache).get()
}

pub fn resolve_paint_stroke_options(
    stroke: &PaintStrokeOptions,
    eval: &VisualEvaluation,
    cache: &mut TransformExpressionCache,
) -> ResolvedPaintStrokeOptions {
    resolve_struct!(ResolvedPaintStrokeOptions, stroke, eval, cache;
        val: [
            width, thinning, smoothing, streamline,
            simplification_tolerance, maximum_subdivision_spacing,
        ],
        extra: {
            start: resolve_paint_stroke_end(&stroke.start, eval, cache),
            end: resolve_paint_stroke_end(&stroke.end, eval, cache),
        },
    )
}

pub fn resolve_paint_fill_options(
    fill: &PaintFillOptions,
    eval: &VisualEvaluation,
    cache: &mut TransformExpressionCache,
) -> ResolvedPaintFillOptions {
    ResolvedPaintFillOptions {
        closure_tolerance: resolve(&fill.closure_tolerance, eval, cache),
    }
}

pub fn resolve_paint_texture_options(
    texture: &PaintTextureOptions,
    eval: &VisualEvaluation,
    cache: &mut TransformExpressionCache,
) -> ResolvedPaintTextureOptions {
    resolve_struct!(ResolvedPaintTextureOptions, texture, eval, cache;
        val: [repeat_scale, rotation_degrees],
    )
}

pub fn resolve_path_offset_modifier(
    modifier: &shrimply_visual_modifiers::path_offset::PathOffsetModifier,
    eval: &VisualEvaluation,
    cache: &mut TransformExpressionCache,
) -> shrimply_paint_geometry::ResolvedPathOffset {
    shrimply_paint_geometry::ResolvedPathOffset {
        amplitude: resolve(&modifier.amplitude, eval, cache).max(0.0),
        spacing: resolve(&modifier.spacing, eval, cache).max(0.1),
        seed: resolve(&modifier.seed, eval, cache),
        evolution: resolve(&modifier.evolution, eval, cache),
    }
}

fn resolve_paint_stroke_end(
    end: &PaintStrokeEndOptions,
    eval: &VisualEvaluation,
    cache: &mut TransformExpressionCache,
) -> ResolvedPaintStrokeEndOptions {
    resolve_struct!(ResolvedPaintStrokeEndOptions, end, eval, cache;
        val: [taper, taper_distance],
        extra: { cap: resolve_bool(&end.cap, eval, cache) },
    )
}
