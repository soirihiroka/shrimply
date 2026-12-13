use shrimply_3dgs_core::{AnimatedTransform3d, Camera3d, GaussianScene};
use shrimply_project_document::project::{ItemAddress, Project};

use crate::present::{DEG_SYM, POS_3D, SectionBuilder, json};
use crate::{InspectorItem, InspectorRuntime, NumberSpec};

pub const MODEL_ROTATION_ORDER_PATH: &str = "/content/model/rotation_order";
const VECTOR_COMMIT: &str = "edit-scene-3d-vec3";
const VECTOR_EXPRESSION_COMMIT: &str = "edit-scene-3d-vec3-expression";
const ROTATION_ORDER_COMMIT: &str = "edit-gaussian-rotation-order";
const PROJECTION_COMMIT: &str = "edit-gaussian-projection";
const SCALAR_COMMIT: &str = "edit-gaussian-scalar";

pub fn cards(
    project: &Project,
    address: &ItemAddress,
    scene: &GaussianScene,
    runtime: InspectorRuntime,
    camera_models: Option<&Result<Vec<String>, String>>,
) -> [InspectorItem; 2] {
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

fn model_card(model: &AnimatedTransform3d, runtime: InspectorRuntime) -> InspectorItem {
    let mut b = builder("/content/model", runtime);
    b.vec3("position", "Position", &model.position, POS_3D)
        .vec3("anchor", "Anchor", &model.anchor, POS_3D)
        .vec3(
            "rotation_degrees",
            "Rotation",
            &model.rotation_degrees,
            DEG_SYM,
        )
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
    InspectorItem::new("gaussian-model", "Model", b.finish(None)).reset_video_field(
        "/content/model",
        json(&AnimatedTransform3d::default()),
        "reset-gaussian-model",
    )
}

fn camera_card(
    project: &Project,
    address: &ItemAddress,
    camera: &Camera3d,
    rt: InspectorRuntime,
    camera_models: Option<&Result<Vec<String>, String>>,
) -> InspectorItem {
    let mut b = builder("/content/camera", rt);
    crate::scene_3d::populate_camera_controls(
        &mut b,
        project,
        address,
        camera_models,
        &crate::scene_3d::CameraControls {
            source: &camera.source,
            projection: camera.projection,
            projection_commit: PROJECTION_COMMIT,
            position: &camera.position,
            rotation_degrees: &camera.rotation_degrees,
            vertical_fov_degrees: &camera.vertical_fov_degrees,
            focus_distance: &camera.focus_distance,
            f_stop: &camera.f_stop,
            orthographic_height: &camera.orthographic_height,
            exposure_ev: &camera.exposure_ev,
            constrained: false,
        },
        |_, _| {},
        |_| {},
    );
    InspectorItem::new("gaussian-camera", "Camera", b.finish(None)).reset_video_field(
        "/content/camera",
        json(&Camera3d::default()),
        "reset-gaussian-camera",
    )
}
