use shrimply_3dgs_core::{AnimatedTransform3d, Camera3d, GaussianScene};
use shrimply_project_document::project::{ItemAddress, Project};

use crate::present::{DEG_SYM, POS_3D, SectionBuilder, fields, json};
use crate::{InspectorItem, InspectorRuntime, NumberSpec};

pub const MODEL_ROTATION_ORDER_PATH: &str = "/content/model/rotation_order";

pub fn cards(
    project: &Project,
    address: &ItemAddress,
    scene: &GaussianScene,
    runtime: InspectorRuntime,
    camera_models: Option<&crate::camera_source::TrackingModels>,
) -> [InspectorItem; 2] {
    let builder = |base| {
        SectionBuilder::new(base, runtime)
            .commits("edit-gaussian-scalar", "edit-scene-3d-vec3", "")
            .vector_expr_commit("edit-scene-3d-vec3-expression")
            .scalar_width(9)
    };
    let mut mb = builder("/content/model");
    fields!(mb, scene.model;
        vec3 position => "Position", POS_3D;
        vec3 anchor => "Anchor", POS_3D;
        vec3 rotation_degrees => "Rotation", DEG_SYM;
        step rotation_order => "Rotation order", "edit-gaussian-rotation-order";
        vec3_lock scale => "Scale", NumberSpec { minimum: 0.0, ..POS_3D };
    );
    let mut cb = builder("/content/camera");
    let c = &scene.camera;
    crate::scene_3d::populate_camera_controls(
        &mut cb,
        project,
        address,
        camera_models,
        &crate::scene_3d::CameraControls {
            source: &c.source,
            projection: c.projection,
            projection_commit: "edit-gaussian-projection",
            position: &c.position,
            rotation_degrees: &c.rotation_degrees,
            vertical_fov_degrees: &c.vertical_fov_degrees,
            focus_distance: &c.focus_distance,
            f_stop: &c.f_stop,
            orthographic_height: &c.orthographic_height,
            exposure_ev: &c.exposure_ev,
            constrained: false,
            raster: false,
        },
        |_, _| {},
        |_| {},
    );
    [
        InspectorItem::new("gaussian-model", "Model", mb.finish(None)).reset_video_field(
            "/content/model",
            json(&AnimatedTransform3d::default()),
            "reset-gaussian-model",
        ),
        InspectorItem::new("gaussian-camera", "Camera", cb.finish(None)).reset_video_field(
            "/content/camera",
            json(&Camera3d::default()),
            "reset-gaussian-camera",
        ),
    ]
}
