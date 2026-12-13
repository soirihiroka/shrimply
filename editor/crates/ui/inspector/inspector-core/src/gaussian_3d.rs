use shrimply_3dgs_core::{
    AnimatedTransform3d, Camera3d, CameraProjection, GaussianScene, MAX_EXPOSURE_EV, MAX_F_STOP,
    MIN_EXPOSURE_EV, MIN_F_STOP,
};
use shrimply_project_document::project::{ItemAddress, Project, Time};
use shrimply_property_model::timeline_value::TimelineValue;

use crate::present::{DEG_SYM, POS_3D, SectionBuilder, json, num};
use crate::{
    ControlKind, InspectorControl, InspectorRuntime, LayeredState, NumberMapping, NumberSpec,
    VideoCard,
};

pub const MODEL_ROTATION_ORDER_PATH: &str = "/content/model/rotation_order";
pub const VECTOR_COMMIT: &str = "edit-scene-3d-vec3";
pub const VECTOR_EXPRESSION_COMMIT: &str = "edit-scene-3d-vec3-expression";
pub const ROTATION_ORDER_COMMIT: &str = "edit-gaussian-rotation-order";
pub const PROJECTION_COMMIT: &str = "edit-gaussian-projection";
pub const SCALAR_COMMIT: &str = "edit-gaussian-scalar";

const DEF_MAX: f64 = 1_000_000.0;

pub fn cards(
    project: &Project,
    address: &ItemAddress,
    scene: &GaussianScene,
    runtime: InspectorRuntime,
    camera_models: Option<&Result<Vec<String>, String>>,
) -> [VideoCard; 2] {
    [
        model_card(&scene.model, runtime),
        camera_card(project, address, &scene.camera, runtime, camera_models),
    ]
}

fn builder(base: &str, runtime: InspectorRuntime) -> SectionBuilder {
    SectionBuilder::new(base, runtime)
        .commits(SCALAR_COMMIT, VECTOR_COMMIT, "")
        .vector_expr_commit(VECTOR_EXPRESSION_COMMIT)
        .scalar_width(9)
}

pub fn model_card(model: &AnimatedTransform3d, runtime: InspectorRuntime) -> VideoCard {
    let mut b = builder("/content/model", runtime);
    b.vec3("position", "Position", &model.position, POS_3D)
        .vec3("anchor", "Anchor", &model.anchor, POS_3D)
        .vec3("rotation_degrees", "Rotation", &model.rotation_degrees, DEG_SYM)
        .step(
            "rotation_order",
            "Rotation order",
            &model.rotation_order,
            ROTATION_ORDER_COMMIT,
            false,
        )
        .vec3_locked(
            "scale",
            "Scale",
            &model.scale,
            NumberSpec {
                minimum: 0.0,
                ..POS_3D
            },
            true,
        );
    VideoCard::new("gaussian-model", "Model", b.finish(None)).reset(
        "/content/model",
        json(&AnimatedTransform3d::default()),
        "reset-gaussian-model",
    )
}

pub fn camera_card(
    project: &Project,
    address: &ItemAddress,
    camera: &Camera3d,
    rt: InspectorRuntime,
    camera_models: Option<&Result<Vec<String>, String>>,
) -> VideoCard {
    let source =
        crate::camera_source::presentation(project, address, &camera.source, camera_models);
    let mut b = builder("/content/camera", rt);
    b.section = source.section;
    if source.custom {
        b.enum_choice(
            "projection",
            "Projection",
            camera.projection,
            &[
                (CameraProjection::Perspective, "Perspective"),
                (CameraProjection::Orthographic, "Orthographic"),
                (CameraProjection::Equirectangular, "Equirectangular"),
                (CameraProjection::Cylindrical, "Cylindrical"),
                (CameraProjection::Fisheye, "Fisheye"),
            ],
            PROJECTION_COMMIT,
        );
    }
    b.vec3("position", "Position", &camera.position, POS_3D)
        .vec3("rotation_degrees", "Rotation", &camera.rotation_degrees, DEG_SYM);
    if source.custom {
        match camera.projection {
            CameraProjection::Perspective => {
                b.add(scalar(
                    "/content/camera/vertical_fov_degrees",
                    "Focal length",
                    &camera.vertical_fov_degrees,
                    rt,
                    num(1.0, shrimply_3dgs_core::focal_length_mm(1.0), 0.1, 2, "mm"),
                    NumberMapping::FocalLengthMillimeters,
                ));
                b.add(scalar(
                    "/content/camera/focus_distance",
                    "Focus distance (0 = off)",
                    &camera.focus_distance,
                    rt,
                    num(0.0, DEF_MAX, 0.1, 2, ""),
                    NumberMapping::Linear,
                ));
                b.add(scalar(
                    "/content/camera/f_stop",
                    "Aperture",
                    &camera.f_stop,
                    rt,
                    num(f64::from(MIN_F_STOP), f64::from(MAX_F_STOP), 0.1, 2, ""),
                    NumberMapping::Linear,
                ));
            }
            CameraProjection::Orthographic => {
                b.add(scalar(
                    "/content/camera/orthographic_height",
                    "Orthographic height",
                    &camera.orthographic_height,
                    rt,
                    num(0.001, DEF_MAX, 0.1, 2, ""),
                    NumberMapping::Linear,
                ));
            }
            CameraProjection::Cylindrical => {
                b.add(scalar(
                    "/content/camera/vertical_fov_degrees",
                    "Vertical FOV",
                    &camera.vertical_fov_degrees,
                    rt,
                    num(1.0, 179.0, 0.1, 2, "deg"),
                    NumberMapping::Linear,
                ));
            }
            CameraProjection::Equirectangular => {}
            CameraProjection::Fisheye => {
                b.add(scalar(
                    "/content/camera/vertical_fov_degrees",
                    "FOV",
                    &camera.vertical_fov_degrees,
                    rt,
                    num(1.0, 360.0, 0.1, 2, "deg"),
                    NumberMapping::Linear,
                ));
            }
        }
        b.add(scalar(
            "/content/camera/exposure_ev",
            "Exposure",
            &camera.exposure_ev,
            rt,
            num(
                f64::from(MIN_EXPOSURE_EV),
                f64::from(MAX_EXPOSURE_EV),
                0.1,
                2,
                "",
            ),
            NumberMapping::Linear,
        ));
    }
    VideoCard::new("gaussian-camera", "Camera", b.finish(None)).reset(
        "/content/camera",
        json(&Camera3d::default()),
        "reset-gaussian-camera",
    )
}

fn scalar(
    path: &'static str,
    label: &'static str,
    value: &TimelineValue<f32>,
    runtime: InspectorRuntime,
    spec: NumberSpec,
    mapping: NumberMapping,
) -> InspectorControl {
    let stored = f64::from(value.value_at(runtime.local_time.unwrap_or(Time::ZERO)));
    InspectorControl::new(ControlKind::LayeredNumber, path, label)
        .value(mapping.display(stored, 1.0).to_string())
        .number(spec)
        .width_characters(9)
        .number_mapping(mapping)
        .layered(path, LayeredState::from(value))
        .timeline(
            value.id,
            crate::keyframe_graph::scalar_graph(value, runtime, |v| {
                mapping.display(f64::from(v), 1.0)
            }),
        )
        .live_commit(SCALAR_COMMIT)
}
