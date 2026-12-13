use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::Arc,
};

use crate::vector_modifiers::Eval;
use hashbrown::HashMap;
use shrimply_asset::Asset;
use shrimply_project_document::project::{CanvasSize, VideoItem, VideoItemContent};
use shrimply_project_evaluation::{
    TransformExpressionCache, VisualEvaluation, resolve_obj_scene, resolve_text,
};
use shrimply_render_3d_core::{
    GroundParams, GroundShape, ObjRenderSession, PointLightParams, SceneIdentity, SceneObject,
    SceneRenderParams, SunLightParams, SurfaceMaterialParams,
    obj::{RenderQuality, ShadingModel},
};
use shrimply_visual_modifiers::{ModifierEffect, scene_3d::Scene3dModifierEffect};
use uuid::Uuid;

#[derive(Default)]
pub struct State {
    sessions: HashMap<Asset, ObjRenderSession>,
    generated: HashMap<Uuid, (u64, ObjRenderSession)>,
    composed: Option<Arc<ObjRenderSession>>,
    expressions: TransformExpressionCache,
}

enum ObjectSource {
    File(Asset),
    Generated(Uuid),
}

pub struct Request<'a> {
    pub project: &'a shrimply_project_document::project::Project,
    pub item: &'a VideoItem,
    pub position: panko_core::Time,
    pub audio_analysis: &'a shrimply_project_evaluation::FrameAudioAnalysis,
    pub render_canvas: CanvasSize,
    pub content_accurate: bool,
    pub sequence_path: &'a [Uuid],
    pub track_id: Uuid,
}

pub use shrimply_render_3d_core::PreparedFrame as Prepared;

impl State {
    pub fn prepare(&mut self, request: Request<'_>) -> Result<Prepared, String> {
        let VideoItemContent::Obj(scene) = &request.item.content else {
            return Err("OBJ renderer received a non-OBJ visual".into());
        };
        let eval = VisualEvaluation::for_item_with_audio(
            request.project,
            request.item,
            request.position,
            request.audio_analysis,
        );
        let resolved_scene = resolve_obj_scene(scene, &eval, &mut self.expressions);
        let mut params = SceneRenderParams::from(&resolved_scene);
        params.grounds.clear();
        params.shadow_receiver_enabled = false;
        if let Some(camera) = crate::camera_reconstruction::sample_for_visual(
            request.project,
            request.item,
            request.sequence_path,
            request.track_id,
            request.position,
        )? {
            let (position, rotation) = panko_geometry::apply_reconstructed_camera_motion(
                camera.position,
                camera.rotation,
                params.camera_position,
                params.camera_rotation_degrees,
            );
            params.camera_position = position;
            params.camera_rotation_degrees = shrimply_transform_3d::rotation_degrees(
                rotation,
                shrimply_transform_3d::RotationOrder::Xyz,
            );
            params.camera_projection = camera.projection;
            params.vertical_fov_degrees = camera.vertical_fov_degrees;
        }

        let mut objects = Vec::new();
        for modifier in request.item.modifiers.iter().filter(|m| m.enabled) {
            let ModifierEffect::Scene3d(effect) = &modifier.effect else {
                if matches!(&modifier.effect, ModifierEffect::Rasterize(_)) {
                    break;
                }
                continue;
            };
            let mut e = Eval {
                evaluation: &eval,
                expressions: &mut self.expressions,
            };
            let push_object =
                |e: &mut Eval<'_, '_>,
                 objects: &mut Vec<_>,
                 source,
                 model: &shrimply_scene_3d::Transform3d,
                 material: &shrimply_scene_3d::PbrMaterial| {
                    let object_scene = shrimply_scene_3d::ObjScene {
                        model: model.clone(),
                        material: material.clone(),
                        ..(**scene).clone()
                    };
                    objects.push((
                        source,
                        resolve_obj_scene(&object_scene, e.evaluation, e.expressions),
                    ));
                };
            match &**effect {
                Scene3dModifierEffect::Object(object) => {
                    if let Some(path) = object.file.clone() {
                        push_object(
                            &mut e,
                            &mut objects,
                            ObjectSource::File(path),
                            &object.transform,
                            &object.material,
                        );
                    }
                }
                Scene3dModifierEffect::Text(text) => {
                    let content = resolve_text(&text.text, e.evaluation, e.expressions);
                    let geometry = shrimply_text_3d::Geometry {
                        text: &content,
                        font_families: &text.font_families,
                        font_style: text.font_style,
                        font_variations: &text.font_variations,
                        font_weight: e.r(&text.font_weight),
                        h_align: text.h_align,
                        v_align: text.v_align,
                        direction: text.direction,
                        font_size: e.r(&text.font_size),
                        depth: e.r(&text.depth),
                        roundness: e.r(&text.roundness),
                        smoothness: e.r(&text.smoothness),
                    };
                    let key = text_geometry_key(&geometry);
                    push_object(
                        &mut e,
                        &mut objects,
                        ObjectSource::Generated(modifier.id),
                        &text.transform,
                        &text.material,
                    );
                    ensure_generated(&mut self.generated, modifier.id, key, "<3D text>", || {
                        shrimply_text_3d::generate_mesh(&geometry).map_err(|e| e.to_string())
                    })?;
                }
                Scene3dModifierEffect::Shape(shape) => {
                    let geometry = shrimply_shape_3d::Geometry {
                        shape: shape.shape,
                        size: e.r(&shape.size),
                        corner_radius: e.r(&shape.corner_radius),
                        rounding_strategy: shape.rounding_strategy,
                        edge_roundness: e.r(&shape.edge_roundness),
                        smoothness: e.r(&shape.smoothness),
                        star_points: e.r(&shape.star_points),
                        star_inner_radius_percent: e.r(&shape.star_inner_radius_percent),
                        arrow_shaft_width_percent: e.r(&shape.arrow_shaft_width_percent),
                        arrow_head_length_percent: e.r(&shape.arrow_head_length_percent),
                        cross_arm_thickness_percent: e.r(&shape.cross_arm_thickness_percent),
                        disk_inner_radius_percent: e.r(&shape.disk_inner_radius_percent),
                        disk_completion_degrees: e.r(&shape.disk_completion_degrees),
                        torus_inner_radius_percent: e.r(&shape.torus_inner_radius_percent),
                    };
                    let key = shape_geometry_key(geometry);
                    push_object(
                        &mut e,
                        &mut objects,
                        ObjectSource::Generated(modifier.id),
                        &shape.transform,
                        &shape.material,
                    );
                    ensure_generated(&mut self.generated, modifier.id, key, "<3D shape>", || {
                        shrimply_shape_3d::generate_mesh(geometry).map_err(|e| e.to_string())
                    })?;
                }
                Scene3dModifierEffect::Ground(ground) => {
                    use shrimply_visual_modifiers::scene_3d::GroundKind;
                    params.grounds.push(GroundParams {
                        shape: match ground.kind {
                            GroundKind::Infinite => GroundShape::Infinite,
                            GroundKind::Square => GroundShape::Square,
                        },
                        size: e.r(&ground.size),
                        composite_enabled: ground.composite_enabled,
                        intensity: e.r(&ground.intensity),
                        position: e.r(&ground.position),
                        rotation_degrees: e.r(&ground.rotation_degrees),
                        opacity: e.r(&ground.opacity),
                        shadow_strength: e.r(&ground.shadow_strength),
                        reflection: e.r(&ground.reflection),
                        roughness: e.r(&ground.roughness),
                    });
                }
                Scene3dModifierEffect::PointLight(light) => {
                    params.point_lights.push(PointLightParams {
                        position: e.r(&light.position),
                        color_linear: e.r(&light.color).to_linear(),
                        intensity: e.r(&light.intensity),
                        range: e.r(&light.range),
                        radius: e.r(&light.radius),
                    });
                }
                Scene3dModifierEffect::SunLight(light) => {
                    params.sun_lights.push(SunLightParams {
                        rotation_degrees: e.r(&light.rotation_degrees),
                        color_linear: e.r(&light.color).to_linear(),
                        intensity: e.r(&light.intensity),
                        angular_radius_degrees: e.r(&light.angular_radius_degrees),
                    });
                }
            }
        }

        for (source, _) in &objects {
            if let ObjectSource::File(path) = source {
                let current = self
                    .sessions
                    .get(path)
                    .map(|s| s.matches_asset(path))
                    .transpose()
                    .map_err(|e| e.to_string())?
                    .unwrap_or(false);
                if !current {
                    self.sessions.insert(
                        path.clone(),
                        ObjRenderSession::load(path).map_err(|e| e.to_string())?,
                    );
                }
            }
        }
        let scene_objects: Vec<_> = objects
            .iter()
            .map(|(source, scene)| SceneObject {
                session: match source {
                    ObjectSource::File(path) => self
                        .sessions
                        .get(path)
                        .expect("configured 3D object session is loaded"),
                    ObjectSource::Generated(id) => {
                        &self
                            .generated
                            .get(id)
                            .expect("configured 3D generated session is available")
                            .1
                    }
                },
                transform: scene.model,
                material: SurfaceMaterialParams::from(scene),
            })
            .collect();

        if let Some(g) = params.grounds.first() {
            params.shadow_receiver_enabled = true;
            params.ground_composite_enabled = g.composite_enabled;
            params.ground_intensity = g.intensity;
            params.shadow_receiver_position = g.position;
            params.shadow_receiver_rotation_degrees = g.rotation_degrees;
            params.shadow_receiver_opacity = g.opacity;
            params.ground_shadow_strength = g.shadow_strength;
            params.ground_reflection = g.reflection;
            params.ground_roughness = g.roughness;
        }
        params.transmission = if params.shading_model == ShadingModel::Pbr {
            objects
                .iter()
                .map(|(_, s)| s.material.transmission)
                .fold(0.0, f32::max)
        } else {
            0.0
        };
        let scene_identity = SceneIdentity::for_objects(&scene_objects);
        if self
            .composed
            .as_ref()
            .is_none_or(|s| s.identity() != &scene_identity)
        {
            self.composed = Some(Arc::new(
                ObjRenderSession::compose(&scene_objects).map_err(|e| e.to_string())?,
            ));
        }
        let session = self
            .composed
            .as_ref()
            .expect("composed 3D scene is available");
        params.model_position = session.mesh().source_center;
        params.model_anchor = panko::Vec3::ZERO;
        params.model_rotation_degrees = panko::Vec3::ZERO;
        params.model_rotation_order = shrimply_scene_3d::RotationOrder::Xyz;
        params.model_scale = panko::Vec3::splat(session.mesh().source_radius);
        params.render_quality = if request.content_accurate {
            RenderQuality::Final
        } else {
            RenderQuality::Interactive
        };
        let [width, height] = crate::generated::size(request.render_canvas);
        let uniforms = params.uniforms(width, height).map_err(|e| e.to_string())?;
        let environment = params
            .environment_file
            .as_ref()
            .map(Asset::snapshot)
            .transpose()
            .map_err(|e| e.to_string())?;
        Ok(Prepared {
            session: Arc::clone(session),
            params,
            uniforms,
            environment,
            width,
            height,
        })
    }
}

fn ensure_generated(
    generated: &mut HashMap<Uuid, (u64, ObjRenderSession)>,
    id: Uuid,
    key: u64,
    label: &str,
    build: impl FnOnce() -> Result<shrimply_scene_3d::ObjMesh, String>,
) -> Result<(), String> {
    if generated.get(&id).is_none_or(|(cached, _)| *cached != key) {
        let session =
            ObjRenderSession::generated(label, vec![key as u32, (key >> 32) as u32], build()?);
        generated.insert(id, (key, session));
    }
    Ok(())
}

fn hash_f32s(h: &mut DefaultHasher, values: &[f32]) {
    for &v in values {
        v.to_bits().hash(h);
    }
}

fn text_geometry_key(g: &shrimply_text_3d::Geometry<'_>) -> u64 {
    let mut h = DefaultHasher::new();
    ika_fonts::native::system_font_epoch()
        .expect("load shared native font map")
        .hash(&mut h);
    (
        g.text,
        g.font_families,
        g.font_style,
        g.h_align,
        g.v_align,
        g.direction,
    )
        .hash(&mut h);
    for v in g.font_variations {
        (v.axis.as_str(), v.value.to_bits()).hash(&mut h);
    }
    hash_f32s(
        &mut h,
        &[
            g.font_weight,
            g.font_size,
            g.depth,
            g.roundness,
            g.smoothness,
        ],
    );
    h.finish()
}

fn shape_geometry_key(g: shrimply_shape_3d::Geometry) -> u64 {
    let mut h = DefaultHasher::new();
    (g.shape, g.rounding_strategy).hash(&mut h);
    hash_f32s(
        &mut h,
        &[
            g.size.x,
            g.size.y,
            g.size.z,
            g.corner_radius,
            g.edge_roundness,
            g.smoothness,
            g.star_points,
            g.star_inner_radius_percent,
            g.arrow_shaft_width_percent,
            g.arrow_head_length_percent,
            g.cross_arm_thickness_percent,
            g.disk_inner_radius_percent,
            g.disk_completion_degrees,
            g.torus_inner_radius_percent,
        ],
    );
    h.finish()
}
