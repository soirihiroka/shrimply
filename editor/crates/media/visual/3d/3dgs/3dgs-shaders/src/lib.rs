use panko::{Mat4, Vec3};
use shrimply_3dgs_core::{
    Gaussian, GaussianCloud, MAX_EXPOSURE_EV, MAX_F_STOP, MIN_EXPOSURE_EV, MIN_F_STOP, Projection,
    RenderParams, camera_world, focal_length_mm,
};

include!(concat!(env!("OUT_DIR"), "/slang_bindings.rs"));
pub use gaussian as shader;

pub const DEPTH_OF_FIELD_SAMPLES: u32 = 8;
const MIN_CAMERA_DISTANCE: f32 = 0.001;
const MAX_CAMERA_DISTANCE: f32 = 1_000_000.0;

impl shader::GaussianUniforms {
    pub fn from_render_params(
        params: &RenderParams,
        cloud: &GaussianCloud,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        if width == 0 || height == 0 {
            return Err("3DGS render dimensions must be nonzero".into());
        }
        let camera_values = [
            params.camera.vertical_fov_degrees,
            params.camera.orthographic_height,
            params.camera.focus_distance,
            params.camera.f_stop,
            params.camera.exposure_ev,
        ];
        if camera_values.iter().any(|value| !value.is_finite()) {
            return Err("3DGS camera contains a non-finite evaluated value".into());
        }
        let source_to_scene = Mat4::from_scale(Vec3::new(1.0, -1.0, -1.0));
        let model = params.model.matrix_with_source(source_to_scene);
        let camera_world =
            camera_world(params.camera.position, params.camera.rotation_degrees);
        let object_to_camera = camera_world.inverse() * model;
        let camera_in_object = model.inverse().transform_point3(params.camera.position);
        if !object_to_camera.is_finite() || !camera_in_object.is_finite() {
            return Err("3DGS scene transform is not finite".into());
        }
        let vertical_fov = params
            .camera
            .vertical_fov_degrees
            .clamp(1.0, 179.0)
            .to_radians();
        let focal = height as f32 / (2.0 * (vertical_fov * 0.5).tan());
        let aperture_radius = if params.camera.projection == Projection::Perspective
            && params.camera.focus_distance > 0.0
        {
            (focal_length_mm(vertical_fov.to_degrees() as f64) as f32
                / 1_000.0)
                / (2.0
                    * params
                        .camera
                        .f_stop
                        .clamp(MIN_F_STOP, MAX_F_STOP))
        } else {
            0.0
        };
        let orthographic_height = params
            .camera
            .orthographic_height
            .clamp(MIN_CAMERA_DISTANCE, MAX_CAMERA_DISTANCE);
        let orthographic_width = orthographic_height * width as f32 / height as f32;
        let exposure = 2.0f32.powf(
            params.camera
                .exposure_ev
                .clamp(MIN_EXPOSURE_EV, MAX_EXPOSURE_EV),
        );
        if !focal.is_finite()
            || !aperture_radius.is_finite()
            || !orthographic_width.is_finite()
            || !exposure.is_finite()
        {
            return Err("3DGS camera settings exceed the renderable range".into());
        }
        Ok(Self {
            object_to_camera: object_to_camera.to_cols_array(),
            camera_in_object: camera_in_object.extend(0.0).to_array(),
            viewport_projection: [
                width as f32,
                height as f32,
                focal,
                match params.camera.projection {
                    Projection::Perspective => 1.0,
                    Projection::Orthographic => 0.0,
                    Projection::Equirectangular => 2.0,
                    Projection::Cylindrical => 3.0,
                    Projection::Fisheye => 4.0,
                },
            ],
            orthographic_source: [
                orthographic_width,
                orthographic_height,
                cloud.source_radius,
                exposure,
            ],
            source_center_degree: [
                cloud.source_center.x,
                cloud.source_center.y,
                cloud.source_center.z,
                cloud.spherical_harmonic_degree as f32,
            ],
            camera_lens: [
                params.camera
                    .focus_distance
                    .clamp(MIN_CAMERA_DISTANCE, MAX_CAMERA_DISTANCE),
                aperture_radius.max(0.0),
                if params.camera.projection == Projection::Fisheye {
                    params.camera
                        .vertical_fov_degrees
                        .clamp(1.0, 360.0)
                        .to_radians()
                        * 0.5
                } else {
                    (vertical_fov * 0.5).tan()
                },
                if aperture_radius > 0.0 {
                    crate::DEPTH_OF_FIELD_SAMPLES as f32
                } else {
                    1.0
                },
            ],
        })
    }
}

impl shader::GaussianSource {
    pub fn from_gaussian(gaussian: &Gaussian) -> Self {
        Self {
            position_opacity: gaussian.position.extend(gaussian.opacity).to_array(),
            scale: gaussian.scale.extend(0.0).to_array(),
            rotation: gaussian.rotation,
            dc: [
                gaussian.spherical_harmonics[0],
                gaussian.spherical_harmonics[1],
                gaussian.spherical_harmonics[2],
                0.0,
            ],
        }
    }
}
