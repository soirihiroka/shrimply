pub mod extrude;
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

const DEFAULT_CAMERA_VERTICAL_FOV_DEGREES: f32 = 50.0;
pub const DEFAULT_COMPOSED_PLANE_INTENSITY: f32 = 1.0;
pub const DEFAULT_SHADOW_RECEIVER_POSITION: Vec3 = Vec3::new(0.0, -1.0, 0.0);
pub const DEFAULT_SHADOW_RECEIVER_OPACITY: f32 = 1.0;
pub const MIN_TOON_SHADOW_TONE: f32 = 0.05;
pub const MIN_VERTICAL_FOV_DEGREES: f32 = 1.0;
pub const MAX_VERTICAL_FOV_DEGREES: f32 = 179.0;
pub const MIN_ORTHOGRAPHIC_HEIGHT: f32 = 0.001;
pub const MIN_ROUGHNESS: f32 = 0.0;
pub const MIN_IOR: f32 = 0.5;
pub const MAX_IOR: f32 = 3.0;
pub const MIN_POINT_LIGHT_RANGE: f32 = 0.001;
pub const MIN_NEAR_PLANE: f32 = 0.001;

fn default_camera_distance() -> f32 {
    1.1 / (DEFAULT_CAMERA_VERTICAL_FOV_DEGREES * 0.5)
        .to_radians()
        .sin()
}

pub type AnimatedVec3 = TimelineValue<Vec3>;
pub type Transform3d = Transform3D<AnimatedVec3, TimelineValue<RotationOrder>>;

macro_rules! snake_enum {
    ($( $(#[$attr:meta])* pub enum $name:ident { $($body:tt)* } )*) => {
        $(
            #[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
            #[serde(rename_all = "snake_case")]
            $(#[$attr])*
            pub enum $name { $($body)* }
        )*
    };
}

snake_enum! {
    pub enum SceneRenderer {
        #[default]
        RayTracing,
        Rasterization,
    }

    pub enum AntiAliasing {
        #[default]
        None,
        RotatedGrid2x,
        Grid4x,
        Stochastic8x,
    }

    pub enum BackgroundAddressMode {
        ExtendEdge,
        #[default]
        Repeat,
        Mirror,
    }
}

timeline_struct! {
    #[serde(default)]
    pub struct Camera3d {
        plain source: CameraSource = CameraSource::Custom,
        plain projection: CameraProjection = CameraProjection::Perspective,
        #[serde(default)]
        plain anti_aliasing: AntiAliasing = AntiAliasing::RotatedGrid2x,
        tl position: Vec3 = Vec3::new(0.0, 0.0, default_camera_distance()),
        tl rotation_degrees: Vec3 = Vec3::ZERO,
        tl vertical_fov_degrees: f32 = DEFAULT_CAMERA_VERTICAL_FOV_DEGREES,
        tl orthographic_height: f32 = 2.2,
        tl focus_distance: f32 = 0.0,
        tl background_distance: f32 = 10.0,
        plain background_plane_enabled: bool = true,
        tl background_intensity: f32 = DEFAULT_COMPOSED_PLANE_INTENSITY,
        plain background_address_mode: BackgroundAddressMode = BackgroundAddressMode::default(),
        tl f_stop: f32 = 2.8,
        tl exposure_ev: f32 = 0.0,
    }
}

snake_enum! {
    #[derive(strum::Display, strum::EnumIter)]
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

    #[derive(strum::Display, strum::EnumIter)]
    pub enum ShadingModel {
        #[default]
        #[strum(to_string = "PBR")]
        Pbr,
        Toon,
        Depth,
    }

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

    pub enum ToonOutlineMode {
        #[default]
        Off,
        Silhouette,
        SilhouetteAndCreases,
    }

    pub enum ToonOutlineQuality {
        Standard,
        #[default]
        High,
        Ultra,
    }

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

    pub enum ToonTextureFilter {
        Direct,
        #[default]
        Kuwahara,
    }

    pub enum ToonShadowKind {
        #[default]
        Solid,
        Dots,
        Lines,
        Crosshatch,
    }
}

timeline_struct! {
    #[serde(default)]
    pub struct ToonOutline => #[derive(Clone, Copy, Debug)] pub struct ResolvedToonOutline {
        plain mode: ToonOutlineMode = ToonOutlineMode::Off,
        plain method: ToonOutlineMethod = ToonOutlineMethod::RegionBoundary,
        plain quality: ToonOutlineQuality = ToonOutlineQuality::High,
        tl color: Color<u8> = Color::<u8>::from_rgb(0x08, 0x09, 0x12),
        tl width: f32 = 2.0,
        tl opacity: f32 = 1.0,
        tl depth_threshold: f32 = 0.02,
        tl normal_angle_degrees: f32 = 35.0,
        tl dog_inner_radius: f32 = 1.0,
        tl dog_radius_ratio: f32 = 1.6,
        tl dog_threshold: f32 = 0.01,
        tl dog_sharpness: f32 = 16.0,
        tl offset_variation: f32 = 0.0,
        tl width_variation: f32 = 0.0,
        tl offset_frequency: f32 = 0.1,
        tl width_frequency: f32 = 0.1,
        tl aggressiveness: f32 = 1.0,
        tl noise_seed: f32 = 0.0,
        tl noise_evolution: f32 = 0.0,
    }
}

timeline_struct! {
    #[serde(default)]
    pub struct ToonMaterial => #[derive(Clone, Copy, Debug)] pub struct ResolvedToonMaterial {
        tl bands: f32 = 4.0,
        plain texture_filter: ToonTextureFilter = ToonTextureFilter::Kuwahara,
        tl color_levels: f32 = 8.0,
        tl kuwahara_radius: f32 = 2.0,
        tl kuwahara_strength: f32 = 1.0,
        plain shadow_kind: ToonShadowKind = ToonShadowKind::Solid,
        tl shadow_color: Color<u8> = Color::<u8>::from_rgb(0x22, 0x1b, 0x3d),
        tl shadow_strength: f32 = 0.65,
        tl shadow_darkest_tone: f32 = 0.35,
        tl shadow_dot_size: f32 = 3.0,
        tl shadow_dot_density: f32 = 0.15,
        tl shadow_dot_distribution_randomness: f32 = 0.0,
        tl shadow_dot_size_randomness: f32 = 0.0,
        tl shadow_line_direction_degrees: f32 = 45.0,
        tl shadow_line_width: f32 = 1.5,
        tl shadow_line_density: f32 = 0.15,
        tl shadow_line_distribution_randomness: f32 = 0.0,
        tl shadow_line_width_randomness: f32 = 0.0,
        tl shadow_pattern_softness: f32 = 0.5,
        tl shadow_crosshatch_angle_degrees: f32 = 90.0,
        tl shadow_crosshatch_max_directions: f32 = 4.0,
        tl rim_color: Color<u8> = Color::<u8>::from_rgb(0x66, 0xe3, 0xff),
        tl rim_strength: f32 = 0.8,
        tl rim_power: f32 = 3.0,
        tl specular_size: f32 = 0.12,
        tl specular_strength: f32 = 0.8,
        sub outline: ToonOutline => ResolvedToonOutline = ToonOutline::default(),
    }
}

timeline_struct! {
    #[serde(default)]
    pub struct PbrMaterial => #[derive(Clone, Copy, Debug)] pub struct ResolvedPbrMaterial {
        tl base_color: Color<u8> = Color::<u8>::from_rgb(0xc8, 0xc8, 0xc8),
        tl metallic: f32 = 0.0,
        tl roughness: f32 = 0.5,
        tl subsurface: f32 = 0.0,
        tl clearcoat: f32 = 0.0,
        tl sheen: f32 = 0.0,
        tl transmission: f32 = 0.0,
        tl ior: f32 = 1.5,
        plain path_tracing: PathTracingMode = PathTracingMode::Off,
        plain light_sampling_quality: LightSamplingQuality = LightSamplingQuality::High,
        #[serde(alias = "optix_denoising", deserialize_with = "deserialize_denoising")]
        plain denoising: DenoisingMethod = DenoisingMethod::Auto,
        plain normal_mode: NormalMode = NormalMode::Smooth,
        plain shading_model: ShadingModel = ShadingModel::Pbr,
        sub toon: ToonMaterial => ResolvedToonMaterial = ToonMaterial::default(),
    }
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
        tl rotation_degrees: Vec3 = Vec3::ZERO,
        tl intensity: f32 = 1.0,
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
    pub renderer: SceneRenderer,
    pub model: Transform3d,
    pub camera: Camera3d,
    pub material: PbrMaterial,
    pub shadow_receiver: ShadowReceiverPlane3d,
    pub environment: Environment3d,
}

pub fn supports_rasterization(projection: CameraProjection) -> bool {
    matches!(
        projection,
        CameraProjection::Perspective | CameraProjection::Orthographic
    )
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
    pub renderer: SceneRenderer,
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
