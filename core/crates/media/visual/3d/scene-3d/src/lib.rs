mod glb;
mod obj;

use panko::Vec3;
use serde::{Deserialize, Serialize};
use shrimply_asset::{Asset, AssetSnapshot};
use shrimply_property_model::Color;
use shrimply_property_model::timeline_value::*;
pub use shrimply_transform_3d::{
    COLMAP_TRACKING_MODEL, CameraSource, ColmapCameraModel, ColmapQuality, MAX_EXPOSURE_EV,
    MAX_F_STOP, MIN_EXPOSURE_EV, MIN_F_STOP, Projection as CameraProjection,
    ResolvedTransform3D as ResolvedTransform3d, RotationOrder, TrackingCameraSource,
    TrackingSettings, Transform3D, VGGT_SLAM_TRACKING_MODEL, focal_length_mm, vertical_fov_degrees,
};

pub use obj::{MeshMaterial, ObjError, ObjMesh, TextureAtlas, TextureMapping, parse_obj};

pub fn load_model(asset: &AssetSnapshot) -> Result<ObjMesh, String> {
    let path = asset.path();
    let mesh = if path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("glb"))
    {
        glb::load_glb(asset).map_err(|error| error.to_string())
    } else {
        asset
            .open_reader()
            .map_err(|error| error.to_string())
            .and_then(|reader| {
                parse_obj(std::io::BufReader::new(reader)).map_err(|error| error.to_string())
            })
    }
    .map_err(|error| format!("could not load {}: {error}", path.display()))?;
    asset.verify_current()?;
    Ok(mesh)
}

pub const DEFAULT_CAMERA_VERTICAL_FOV_DEGREES: f32 = 50.0;
pub const DEFAULT_CAMERA_FRAMING_MARGIN: f32 = 1.1;
pub const DEFAULT_MODEL_POSITION: Vec3 = Vec3::ZERO;
pub const DEFAULT_MODEL_ANCHOR: Vec3 = Vec3::ZERO;
pub const DEFAULT_MODEL_ROTATION_DEGREES: Vec3 = Vec3::ZERO;
pub const DEFAULT_MODEL_SCALE: Vec3 = Vec3::ONE;
pub const DEFAULT_CAMERA_ROTATION_DEGREES: Vec3 = Vec3::ZERO;
pub const DEFAULT_ORTHOGRAPHIC_HEIGHT: f32 = 2.2;
pub const DEFAULT_FOCUS_DISTANCE: f32 = 0.0;
pub const DEFAULT_BACKGROUND_DISTANCE: f32 = 10.0;
pub const DEFAULT_COMPOSED_PLANE_INTENSITY: f32 = 1.0;
pub const DEFAULT_F_STOP: f32 = 2.8;
pub const DEFAULT_EXPOSURE_EV: f32 = 0.0;
pub const DEFAULT_MATERIAL_BASE_COLOR: Color<u8> = Color::<u8>::from_rgb(0xc8, 0xc8, 0xc8);
pub const DEFAULT_METALLIC: f32 = 0.0;
pub const DEFAULT_ROUGHNESS: f32 = 0.5;
pub const DEFAULT_SUBSURFACE: f32 = 0.0;
pub const DEFAULT_CLEARCOAT: f32 = 0.0;
pub const DEFAULT_SHEEN: f32 = 0.0;
pub const DEFAULT_TRANSMISSION: f32 = 0.0;
pub const DEFAULT_IOR: f32 = 1.5;
pub const DEFAULT_TOON_BANDS: f32 = 4.0;
pub const DEFAULT_TOON_COLOR_LEVELS: f32 = 8.0;
pub const DEFAULT_TOON_KUWAHARA_RADIUS: f32 = 2.0;
pub const DEFAULT_TOON_KUWAHARA_STRENGTH: f32 = 1.0;
pub const DEFAULT_TOON_SHADOW_COLOR: Color<u8> = Color::<u8>::from_rgb(0x22, 0x1b, 0x3d);
pub const DEFAULT_TOON_SHADOW_STRENGTH: f32 = 0.65;
pub const DEFAULT_TOON_SHADOW_DARKEST_TONE: f32 = 0.35;
pub const MIN_TOON_SHADOW_TONE: f32 = 0.05;
pub const DEFAULT_TOON_SHADOW_DOT_SIZE: f32 = 3.0;
pub const DEFAULT_TOON_SHADOW_DOT_DENSITY: f32 = 0.15;
pub const DEFAULT_TOON_SHADOW_DOT_DISTRIBUTION_RANDOMNESS: f32 = 0.0;
pub const DEFAULT_TOON_SHADOW_DOT_SIZE_RANDOMNESS: f32 = 0.0;
pub const DEFAULT_TOON_SHADOW_LINE_DIRECTION_DEGREES: f32 = 45.0;
pub const DEFAULT_TOON_SHADOW_LINE_WIDTH: f32 = 1.5;
pub const DEFAULT_TOON_SHADOW_LINE_DENSITY: f32 = 0.15;
pub const DEFAULT_TOON_SHADOW_LINE_DISTRIBUTION_RANDOMNESS: f32 = 0.0;
pub const DEFAULT_TOON_SHADOW_LINE_WIDTH_RANDOMNESS: f32 = 0.0;
pub const DEFAULT_TOON_SHADOW_PATTERN_SOFTNESS: f32 = 0.5;
pub const DEFAULT_TOON_SHADOW_CROSSHATCH_ANGLE_DEGREES: f32 = 90.0;
pub const DEFAULT_TOON_SHADOW_CROSSHATCH_MAX_DIRECTIONS: f32 = 4.0;
pub const DEFAULT_TOON_RIM_COLOR: Color<u8> = Color::<u8>::from_rgb(0x66, 0xe3, 0xff);
pub const DEFAULT_TOON_RIM_STRENGTH: f32 = 0.8;
pub const DEFAULT_TOON_RIM_POWER: f32 = 3.0;
pub const DEFAULT_TOON_SPECULAR_SIZE: f32 = 0.12;
pub const DEFAULT_TOON_SPECULAR_STRENGTH: f32 = 0.8;
pub const DEFAULT_TOON_OUTLINE_COLOR: Color<u8> = Color::<u8>::from_rgb(0x08, 0x09, 0x12);
pub const DEFAULT_TOON_OUTLINE_WIDTH: f32 = 2.0;
pub const DEFAULT_TOON_OUTLINE_OPACITY: f32 = 1.0;
pub const DEFAULT_TOON_OUTLINE_DEPTH_THRESHOLD: f32 = 0.02;
pub const DEFAULT_TOON_OUTLINE_NORMAL_ANGLE_DEGREES: f32 = 35.0;
pub const DEFAULT_TOON_OUTLINE_DOG_INNER_RADIUS: f32 = 1.0;
pub const DEFAULT_TOON_OUTLINE_DOG_RADIUS_RATIO: f32 = 1.6;
pub const DEFAULT_TOON_OUTLINE_DOG_THRESHOLD: f32 = 0.01;
pub const DEFAULT_TOON_OUTLINE_DOG_SHARPNESS: f32 = 16.0;
pub const DEFAULT_TOON_OUTLINE_OFFSET_VARIATION: f32 = 0.0;
pub const DEFAULT_TOON_OUTLINE_WIDTH_VARIATION: f32 = 0.0;
pub const DEFAULT_TOON_OUTLINE_OFFSET_FREQUENCY: f32 = 0.1;
pub const DEFAULT_TOON_OUTLINE_WIDTH_FREQUENCY: f32 = 0.1;
pub const DEFAULT_TOON_OUTLINE_AGGRESSIVENESS: f32 = 1.0;
pub const DEFAULT_TOON_OUTLINE_NOISE_SEED: f32 = 0.0;
pub const DEFAULT_TOON_OUTLINE_NOISE_EVOLUTION: f32 = 0.0;
pub const DEFAULT_ENVIRONMENT_ROTATION_DEGREES: Vec3 = Vec3::ZERO;
pub const DEFAULT_ENVIRONMENT_INTENSITY: f32 = 1.0;
pub const DEFAULT_SHADOW_RECEIVER_POSITION: Vec3 = Vec3::new(0.0, -1.0, 0.0);
pub const DEFAULT_SHADOW_RECEIVER_OPACITY: f32 = 1.0;
pub const MIN_VERTICAL_FOV_DEGREES: f32 = 1.0;
pub const MAX_VERTICAL_FOV_DEGREES: f32 = 179.0;
pub const MIN_ORTHOGRAPHIC_HEIGHT: f32 = 0.001;
pub const MIN_ROUGHNESS: f32 = 0.0;
pub const MIN_IOR: f32 = 0.5;
pub const MAX_IOR: f32 = 3.0;
pub const MIN_POINT_LIGHT_RANGE: f32 = 0.001;
pub const MIN_NEAR_PLANE: f32 = 0.001;

pub fn default_camera_distance() -> f32 {
    DEFAULT_CAMERA_FRAMING_MARGIN
        / (DEFAULT_CAMERA_VERTICAL_FOV_DEGREES * 0.5)
            .to_radians()
            .sin()
}

pub type AnimatedVec3 = TimelineValue<Vec3>;
pub type Transform3d = Transform3D<AnimatedVec3, TimelineValue<RotationOrder>>;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AntiAliasing {
    #[default]
    None,
    RotatedGrid2x,
    Grid4x,
    Stochastic8x,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundAddressMode {
    ExtendEdge,
    #[default]
    Repeat,
    Mirror,
}

timeline_struct! {
    #[serde(default)]
    pub struct Camera3d {
        plain source: CameraSource = CameraSource::Custom,
        plain projection: CameraProjection = CameraProjection::Perspective,
        #[serde(default)]
        plain anti_aliasing: AntiAliasing = AntiAliasing::RotatedGrid2x,
        tl position: Vec3 = Vec3::new(0.0, 0.0, default_camera_distance()),
        tl rotation_degrees: Vec3 = DEFAULT_CAMERA_ROTATION_DEGREES,
        tl vertical_fov_degrees: f32 = DEFAULT_CAMERA_VERTICAL_FOV_DEGREES,
        tl orthographic_height: f32 = DEFAULT_ORTHOGRAPHIC_HEIGHT,
        tl focus_distance: f32 = DEFAULT_FOCUS_DISTANCE,
        tl background_distance: f32 = DEFAULT_BACKGROUND_DISTANCE,
        plain background_plane_enabled: bool = true,
        tl background_intensity: f32 = DEFAULT_COMPOSED_PLANE_INTENSITY,
        plain background_address_mode: BackgroundAddressMode = BackgroundAddressMode::default(),
        tl f_stop: f32 = DEFAULT_F_STOP,
        tl exposure_ev: f32 = DEFAULT_EXPOSURE_EV,
    }
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Eq,
    PartialEq,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumIter,
)]
#[serde(rename_all = "snake_case")]
pub enum NormalMode {
    #[default]
    #[strum(to_string = "Phong")]
    Smooth,
    #[strum(to_string = "SLERP")]
    Spherical,
    #[strum(to_string = "PN triangles")]
    PnTriangle,
    Flat,
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Eq,
    PartialEq,
    Serialize,
    Deserialize,
    strum::Display,
    strum::EnumIter,
)]
#[serde(rename_all = "snake_case")]
pub enum ShadingModel {
    #[default]
    #[strum(to_string = "PBR")]
    Pbr,
    Toon,
    Depth,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathTracingMode {
    #[default]
    Off,
    Samples1,
    Samples2,
    Preview,
    Samples8,
    Quality,
    Samples32,
    Samples64,
    Samples128,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightSamplingQuality {
    Rays1,
    Rays2,
    Standard,
    #[default]
    High,
    Ultra,
    Rays32,
    Rays64,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToonOutlineMode {
    #[default]
    Off,
    Silhouette,
    SilhouetteAndCreases,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToonOutlineQuality {
    Standard,
    #[default]
    High,
    Ultra,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToonOutlineMethod {
    RayTraced,
    Fresnel,
    Hybrid,
    Sobel,
    RobertsCross,
    DifferenceOfGaussians,
    #[default]
    RegionBoundary,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToonTextureFilter {
    Direct,
    #[default]
    Kuwahara,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToonShadowKind {
    #[default]
    Solid,
    Dots,
    Lines,
    Crosshatch,
}

timeline_struct! {
    #[serde(default)]
    pub struct ToonOutline => #[derive(Clone, Copy, Debug)] pub struct ResolvedToonOutline {
        plain mode: ToonOutlineMode = ToonOutlineMode::Off,
        plain method: ToonOutlineMethod = ToonOutlineMethod::RegionBoundary,
        plain quality: ToonOutlineQuality = ToonOutlineQuality::High,
        tl color: Color<u8> = DEFAULT_TOON_OUTLINE_COLOR,
        tl width: f32 = DEFAULT_TOON_OUTLINE_WIDTH,
        tl opacity: f32 = DEFAULT_TOON_OUTLINE_OPACITY,
        tl depth_threshold: f32 = DEFAULT_TOON_OUTLINE_DEPTH_THRESHOLD,
        tl normal_angle_degrees: f32 = DEFAULT_TOON_OUTLINE_NORMAL_ANGLE_DEGREES,
        tl dog_inner_radius: f32 = DEFAULT_TOON_OUTLINE_DOG_INNER_RADIUS,
        tl dog_radius_ratio: f32 = DEFAULT_TOON_OUTLINE_DOG_RADIUS_RATIO,
        tl dog_threshold: f32 = DEFAULT_TOON_OUTLINE_DOG_THRESHOLD,
        tl dog_sharpness: f32 = DEFAULT_TOON_OUTLINE_DOG_SHARPNESS,
        tl offset_variation: f32 = DEFAULT_TOON_OUTLINE_OFFSET_VARIATION,
        tl width_variation: f32 = DEFAULT_TOON_OUTLINE_WIDTH_VARIATION,
        tl offset_frequency: f32 = DEFAULT_TOON_OUTLINE_OFFSET_FREQUENCY,
        tl width_frequency: f32 = DEFAULT_TOON_OUTLINE_WIDTH_FREQUENCY,
        tl aggressiveness: f32 = DEFAULT_TOON_OUTLINE_AGGRESSIVENESS,
        tl noise_seed: f32 = DEFAULT_TOON_OUTLINE_NOISE_SEED,
        tl noise_evolution: f32 = DEFAULT_TOON_OUTLINE_NOISE_EVOLUTION,
    }
}

timeline_struct! {
    #[serde(default)]
    pub struct ToonMaterial => #[derive(Clone, Copy, Debug)] pub struct ResolvedToonMaterial {
        tl bands: f32 = DEFAULT_TOON_BANDS,
        plain texture_filter: ToonTextureFilter = ToonTextureFilter::Kuwahara,
        tl color_levels: f32 = DEFAULT_TOON_COLOR_LEVELS,
        tl kuwahara_radius: f32 = DEFAULT_TOON_KUWAHARA_RADIUS,
        tl kuwahara_strength: f32 = DEFAULT_TOON_KUWAHARA_STRENGTH,
        plain shadow_kind: ToonShadowKind = ToonShadowKind::Solid,
        tl shadow_color: Color<u8> = DEFAULT_TOON_SHADOW_COLOR,
        tl shadow_strength: f32 = DEFAULT_TOON_SHADOW_STRENGTH,
        tl shadow_darkest_tone: f32 = DEFAULT_TOON_SHADOW_DARKEST_TONE,
        tl shadow_dot_size: f32 = DEFAULT_TOON_SHADOW_DOT_SIZE,
        tl shadow_dot_density: f32 = DEFAULT_TOON_SHADOW_DOT_DENSITY,
        tl shadow_dot_distribution_randomness: f32 = DEFAULT_TOON_SHADOW_DOT_DISTRIBUTION_RANDOMNESS,
        tl shadow_dot_size_randomness: f32 = DEFAULT_TOON_SHADOW_DOT_SIZE_RANDOMNESS,
        tl shadow_line_direction_degrees: f32 = DEFAULT_TOON_SHADOW_LINE_DIRECTION_DEGREES,
        tl shadow_line_width: f32 = DEFAULT_TOON_SHADOW_LINE_WIDTH,
        tl shadow_line_density: f32 = DEFAULT_TOON_SHADOW_LINE_DENSITY,
        tl shadow_line_distribution_randomness: f32 = DEFAULT_TOON_SHADOW_LINE_DISTRIBUTION_RANDOMNESS,
        tl shadow_line_width_randomness: f32 = DEFAULT_TOON_SHADOW_LINE_WIDTH_RANDOMNESS,
        tl shadow_pattern_softness: f32 = DEFAULT_TOON_SHADOW_PATTERN_SOFTNESS,
        tl shadow_crosshatch_angle_degrees: f32 = DEFAULT_TOON_SHADOW_CROSSHATCH_ANGLE_DEGREES,
        tl shadow_crosshatch_max_directions: f32 = DEFAULT_TOON_SHADOW_CROSSHATCH_MAX_DIRECTIONS,
        tl rim_color: Color<u8> = DEFAULT_TOON_RIM_COLOR,
        tl rim_strength: f32 = DEFAULT_TOON_RIM_STRENGTH,
        tl rim_power: f32 = DEFAULT_TOON_RIM_POWER,
        tl specular_size: f32 = DEFAULT_TOON_SPECULAR_SIZE,
        tl specular_strength: f32 = DEFAULT_TOON_SPECULAR_STRENGTH,
        sub outline: ToonOutline => ResolvedToonOutline = ToonOutline::default(),
    }
}

timeline_struct! {
    #[serde(default)]
    pub struct PbrMaterial => #[derive(Clone, Copy, Debug)] pub struct ResolvedPbrMaterial {
        tl base_color: Color<u8> = DEFAULT_MATERIAL_BASE_COLOR,
        tl metallic: f32 = DEFAULT_METALLIC,
        tl roughness: f32 = DEFAULT_ROUGHNESS,
        tl subsurface: f32 = DEFAULT_SUBSURFACE,
        tl clearcoat: f32 = DEFAULT_CLEARCOAT,
        tl sheen: f32 = DEFAULT_SHEEN,
        tl transmission: f32 = DEFAULT_TRANSMISSION,
        tl ior: f32 = DEFAULT_IOR,
        plain path_tracing: PathTracingMode = PathTracingMode::Off,
        plain light_sampling_quality: LightSamplingQuality = LightSamplingQuality::High,
        #[serde(alias = "optix_denoising", deserialize_with = "deserialize_denoising")]
        plain denoising: DenoisingMethod = DenoisingMethod::Auto,
        plain normal_mode: NormalMode = NormalMode::Smooth,
        plain shading_model: ShadingModel = ShadingModel::Pbr,
        sub toon: ToonMaterial => ResolvedToonMaterial = ToonMaterial::default(),
    }
}

pub fn material_colors(
    material: &PbrMaterial,
) -> [&TimelineValue<Color<u8>>; 4] {
    [
        &material.base_color,
        &material.toon.shadow_color,
        &material.toon.rim_color,
        &material.toon.outline.color,
    ]
}

timeline_struct! {
    #[serde(default)]
    pub struct ShadowReceiverPlane3d => #[derive(Clone, Copy, Debug)] pub struct ResolvedShadowReceiverPlane3d {
        tl enabled: TimelineBool => bool = TimelineBool::False,
        plain composite_enabled: bool = true,
        tl intensity: f32 = DEFAULT_COMPOSED_PLANE_INTENSITY,
        tl position: Vec3 = DEFAULT_SHADOW_RECEIVER_POSITION,
        tl rotation_degrees: Vec3 = Vec3::ZERO,
        tl opacity: f32 = DEFAULT_SHADOW_RECEIVER_OPACITY,
        tl shadow_strength: f32 = 1.0,
        tl reflection: f32 = 0.0,
        tl roughness: f32 = 0.0,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentSource {
    Composite,
    Image,
    Black,
}

timeline_struct! {
    #[serde(default)]
    pub struct Environment3d {
        #[serde(default)]
        plain source: Option<EnvironmentSource> = Some(EnvironmentSource::Composite),
        plain file: Option<Asset> = None,
        tl solid_color: Color<u8> = Color::<u8>::BLACK,
        tl rotation_degrees: Vec3 = DEFAULT_ENVIRONMENT_ROTATION_DEGREES,
        tl intensity: f32 = DEFAULT_ENVIRONMENT_INTENSITY,
    }
}

impl Environment3d {
    pub fn effective_source(&self) -> EnvironmentSource {
        self.source.unwrap_or(if self.file.is_some() {
            EnvironmentSource::Image
        } else {
            EnvironmentSource::Composite
        })
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ObjScene {
    pub model: Transform3d,
    pub camera: Camera3d,
    pub material: PbrMaterial,
    pub shadow_receiver: ShadowReceiverPlane3d,
    pub environment: Environment3d,
}

impl_visit_timelines!(ObjScene, fields: [model, camera, material, shadow_receiver, environment]);

#[derive(Clone, Copy, Debug)]
pub struct ResolvedCamera3d {
    pub projection: CameraProjection,
    pub anti_aliasing: AntiAliasing,
    pub position: Vec3,
    pub rotation_degrees: Vec3,
    pub vertical_fov_degrees: f32,
    pub orthographic_height: f32,
    pub focus_distance: f32,
    pub background_distance: f32,
    pub background_plane_enabled: bool,
    pub background_intensity: f32,
    pub background_address_mode: BackgroundAddressMode,
    pub f_stop: f32,
    pub exposure_ev: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u32)]
#[serde(rename_all = "snake_case")]
pub enum DenoisingMethod {
    Off = 0,
    #[default]
    Auto = 1,
    Optix = 2,
    OpenImageDenoise = 3,
    Atrous = 4,
    MetalSvgf = 5,
}

fn deserialize_denoising<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<DenoisingMethod, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Legacy(bool),
        Method(DenoisingMethod),
    }
    Ok(match Saved::deserialize(deserializer)? {
        Saved::Legacy(true) => DenoisingMethod::Auto,
        Saved::Legacy(false) => DenoisingMethod::Off,
        Saved::Method(method) => method,
    })
}

#[derive(Clone, Debug)]
pub struct ResolvedEnvironment3d {
    pub source: EnvironmentSource,
    pub file: Option<Asset>,
    pub solid_color: Color<u8>,
    pub rotation_degrees: Vec3,
    pub intensity: f32,
}

#[derive(Clone, Debug)]
pub struct ResolvedObjScene {
    pub model: ResolvedTransform3d,
    pub camera: ResolvedCamera3d,
    pub material: ResolvedPbrMaterial,
    pub shadow_receiver: ResolvedShadowReceiverPlane3d,
    pub environment: ResolvedEnvironment3d,
}

impl ResolvedObjScene {
    pub fn preview_control(
        &self,
        canvas_size: panko::Vec2,
    ) -> Option<shrimply_3d_control_core::Control> {
        shrimply_3d_control_core::Control::new(shrimply_3d_control_core::ControlInput {
            model: self.model,
            camera_position: self.camera.position,
            camera_rotation_degrees: self.camera.rotation_degrees,
            projection: self.camera.projection,
            vertical_fov_degrees: self.camera.vertical_fov_degrees,
            orthographic_height: self.camera.orthographic_height,
            canvas_size,
        })
    }
}
