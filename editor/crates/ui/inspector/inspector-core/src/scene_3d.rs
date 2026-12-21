use shrimply_project_document::project::{Asset, ItemAddress, Project};
use shrimply_property_model::timeline_value::TimelineValue;
use shrimply_scene_3d::{
    AntiAliasing, BackgroundAddressMode, Camera3d, CameraProjection, DenoisingMethod,
    Environment3d, EnvironmentSource, LightSamplingQuality, MAX_EXPOSURE_EV, MAX_F_STOP,
    MIN_EXPOSURE_EV, MIN_F_STOP, MIN_TOON_SHADOW_TONE, ObjScene, PathTracingMode, PbrMaterial,
    SceneRenderer, ShadingModel, ToonOutlineMethod, ToonOutlineMode, ToonOutlineQuality,
    ToonShadowKind, ToonTextureFilter,
};

use crate::present::{
    DEF_MAX, DEG_SYM, POS_3D, SectionBuilder, UNIT, action_button, enum_choice, fields, json, num,
    range,
};
use crate::{
    InspectorControl, InspectorControlAction, InspectorController, InspectorItem, InspectorRuntime,
    InspectorTarget, NumberMapping,
};

const SCALAR_COMMIT: &str = "edit-scene-3d-scalar";
const VECTOR_COMMIT: &str = "edit-scene-3d-vec3";
const VECTOR_EXPR_COMMIT: &str = "edit-scene-3d-vec3-expression";
const COLOR_COMMIT: &str = "edit-scene-3d-color";

macro_rules! ec {
    ($b:expr, $p:expr, $l:expr, $v:expr, $c:expr, [ $($k:expr => $t:expr),* $(,)? ]) => {
        $b.enum_choice($p, $l, $v, &[ $( ($k, $t) ),* ], $c);
    };
}

pub(crate) struct CameraControls<'a> {
    pub source: &'a shrimply_3dgs_core::CameraSource,
    pub projection: CameraProjection,
    pub projection_commit: &'static str,
    pub position: &'a TimelineValue<panko::Vec3>,
    pub rotation_degrees: &'a TimelineValue<panko::Vec3>,
    pub vertical_fov_degrees: &'a TimelineValue<f32>,
    pub focus_distance: &'a TimelineValue<f32>,
    pub f_stop: &'a TimelineValue<f32>,
    pub orthographic_height: &'a TimelineValue<f32>,
    pub exposure_ev: &'a TimelineValue<f32>,
    pub constrained: bool,
    pub raster: bool,
}

pub(crate) fn populate_camera_controls(
    b: &mut SectionBuilder,
    project: &Project,
    address: &ItemAddress,
    camera_models: Option<&crate::camera_source::TrackingModels>,
    cam: &CameraControls<'_>,
    after_projection: impl FnOnce(&mut SectionBuilder, bool),
    before_exposure: impl FnOnce(&mut SectionBuilder),
) {
    let source = crate::camera_source::presentation(project, address, cam.source, camera_models);
    b.section = source.section;
    if source.custom {
        let options = [
            (CameraProjection::Perspective, "Perspective"),
            (CameraProjection::Orthographic, "Orthographic"),
            (CameraProjection::Equirectangular, "Equirectangular"),
            (CameraProjection::Cylindrical, "Cylindrical"),
            (CameraProjection::Fisheye, "Fisheye"),
        ];
        let options = if cam.raster {
            &options[..2]
        } else {
            &options[..]
        };
        b.enum_choice(
            "projection",
            "Projection",
            cam.projection,
            options,
            cam.projection_commit,
        );
        if !cam.raster {
            after_projection(b, source.custom);
        }
    }
    b.vec3("position", "Position", cam.position, POS_3D).vec3(
        "rotation_degrees",
        "Rotation",
        cam.rotation_degrees,
        DEG_SYM,
    );
    if !source.custom {
        return;
    }
    let lin = |b: &mut SectionBuilder, f, l, tl, spec| {
        b.f32_mapped(
            f,
            l,
            tl,
            spec,
            (NumberMapping::Linear, cam.constrained),
            false,
        );
    };
    match cam.projection {
        CameraProjection::Perspective => {
            b.f32_mapped(
                "vertical_fov_degrees",
                "Focal length",
                cam.vertical_fov_degrees,
                num(1.0, shrimply_3dgs_core::focal_length_mm(1.0), 0.1, 2, "mm"),
                (NumberMapping::FocalLengthMillimeters, cam.constrained),
                false,
            );
            if !cam.raster {
                lin(
                    b,
                    "focus_distance",
                    "Focus distance (0 = off)",
                    cam.focus_distance,
                    num(0.0, DEF_MAX, 0.1, 2, ""),
                );
                lin(
                    b,
                    "f_stop",
                    "Aperture",
                    cam.f_stop,
                    num(f64::from(MIN_F_STOP), f64::from(MAX_F_STOP), 0.1, 2, ""),
                );
            }
        }
        CameraProjection::Orthographic => {
            lin(
                b,
                "orthographic_height",
                "Orthographic height",
                cam.orthographic_height,
                num(0.001, DEF_MAX, 0.1, 2, ""),
            );
        }
        CameraProjection::Cylindrical => {
            lin(
                b,
                "vertical_fov_degrees",
                "Vertical FOV",
                cam.vertical_fov_degrees,
                num(1.0, 179.0, 0.1, 2, "deg"),
            );
        }
        CameraProjection::Equirectangular => {}
        CameraProjection::Fisheye => {
            lin(
                b,
                "vertical_fov_degrees",
                "FOV",
                cam.vertical_fov_degrees,
                num(1.0, 360.0, 0.1, 2, "deg"),
            );
        }
    }
    if !cam.raster {
        before_exposure(b);
    }
    lin(
        b,
        "exposure_ev",
        "Exposure",
        cam.exposure_ev,
        num(
            f64::from(MIN_EXPOSURE_EV),
            f64::from(MAX_EXPOSURE_EV),
            0.1,
            2,
            "",
        ),
    );
}

pub fn cards(
    project: &Project,
    address: &ItemAddress,
    scene: &ObjScene,
    runtime: InspectorRuntime,
    camera_models: Option<&crate::camera_source::TrackingModels>,
) -> impl Iterator<Item = InspectorItem> {
    let projection = match &scene.camera.source {
        shrimply_3dgs_core::CameraSource::Custom => Some(scene.camera.projection),
        #[cfg(not(target_arch = "wasm32"))]
        shrimply_3dgs_core::CameraSource::Tracking(source) => runtime.local_time.and_then(|time| {
            let item = project.video_item(address)?;
            shrimply_visual_core::camera_reconstruction::sample(item.id, source, time)
                .map(|sample| sample.projection)
        }),
        #[cfg(target_arch = "wasm32")]
        shrimply_3dgs_core::CameraSource::Tracking(_) => None,
    };
    [
        camera_card(project, address, scene, runtime, camera_models),
        render_card(scene, runtime, projection),
    ]
    .into_iter()
    .chain(
        (scene.renderer == SceneRenderer::RayTracing)
            .then(|| environment_card(&scene.environment, runtime)),
    )
}

fn builder(base: &str, runtime: InspectorRuntime) -> SectionBuilder {
    SectionBuilder::new(base, runtime)
        .commits(SCALAR_COMMIT, VECTOR_COMMIT, COLOR_COMMIT)
        .vector_expr_commit(VECTOR_EXPR_COMMIT)
        .scalar_width(9)
}

fn camera_card(
    project: &Project,
    address: &ItemAddress,
    scene: &ObjScene,
    rt: InspectorRuntime,
    camera_models: Option<&crate::camera_source::TrackingModels>,
) -> InspectorItem {
    let camera = &scene.camera;
    let mut b = builder("/content/camera", rt);
    populate_camera_controls(
        &mut b,
        project,
        address,
        camera_models,
        &CameraControls {
            source: &camera.source,
            projection: camera.projection,
            projection_commit: "edit-scene-3d-projection",
            position: &camera.position,
            rotation_degrees: &camera.rotation_degrees,
            vertical_fov_degrees: &camera.vertical_fov_degrees,
            focus_distance: &camera.focus_distance,
            f_stop: &camera.f_stop,
            orthographic_height: &camera.orthographic_height,
            exposure_ev: &camera.exposure_ev,
            constrained: true,
            raster: scene.renderer == SceneRenderer::Rasterization,
        },
        |b, _| {
            ec!(b, "anti_aliasing", "Anti-aliasing", camera.anti_aliasing, "edit-scene-3d-anti-aliasing", [
                AntiAliasing::None => "Off", AntiAliasing::RotatedGrid2x => "2× rotated grid",
                AntiAliasing::Grid4x => "4× grid", AntiAliasing::Stochastic8x => "8× stochastic",
            ]);
        },
        |b| {
            ec!(b, "background_plane_enabled", "Background plane", camera.background_plane_enabled, "edit-scene-3d-background-plane", [
                false => "Off", true => "On",
            ]);
            if camera.background_plane_enabled {
                fields!(b, camera;
                    f32_c background_distance => "Background distance", num(0.001, DEF_MAX, 0.1, 2, "");
                    f32_c background_intensity => "Background intensity", num(0.0, DEF_MAX, 0.1, 2, "");
                );
                ec!(b, "background_address_mode", "Background tiling", camera.background_address_mode, "edit-scene-3d-background-addressing", [
                    BackgroundAddressMode::ExtendEdge => "Extend edge", BackgroundAddressMode::Repeat => "Repeat",
                    BackgroundAddressMode::Mirror => "Mirror",
                ]);
            }
        },
    );
    InspectorItem::new("scene-3d-camera", "Camera", b.finish(None)).reset_video_field(
        "/content/camera",
        json(&Camera3d::default()),
        "reset-scene-3d-camera",
    )
}

fn render_card(
    scene: &ObjScene,
    rt: InspectorRuntime,
    projection: Option<CameraProjection>,
) -> InspectorItem {
    let material = &scene.material;
    let mut b = builder("/content/material", rt);
    if scene.renderer == SceneRenderer::Rasterization
        || projection.is_some_and(shrimply_scene_3d::supports_rasterization)
    {
        b.add(enum_choice(
            "/content/renderer",
            "Scene Renderer",
            scene.renderer,
            &[
                (SceneRenderer::RayTracing, "Ray tracing"),
                (SceneRenderer::Rasterization, "Rasterization"),
            ],
            "edit-scene-3d-renderer",
        ));
    }
    if scene.renderer == SceneRenderer::Rasterization {
        return InspectorItem::new("scene-3d-render", "Render Style", b.finish(None));
    }
    ec!(b, "shading_model", "Shader", material.shading_model, "edit-scene-3d-shading-model", [
        ShadingModel::Pbr => "PBR", ShadingModel::Toon => "Toon", ShadingModel::Depth => "Depth",
    ]);
    add_outline(&mut b, material);
    match material.shading_model {
        ShadingModel::Pbr => {
            ec!(b, "path_tracing", "Path tracing", material.path_tracing, "edit-scene-3d-path-tracing", [
                PathTracingMode::Off => "Off", PathTracingMode::Samples1 => "1", PathTracingMode::Samples2 => "2",
                PathTracingMode::Preview => "4", PathTracingMode::Samples8 => "8", PathTracingMode::Quality => "16",
                PathTracingMode::Samples32 => "32", PathTracingMode::Samples64 => "64", PathTracingMode::Samples128 => "128",
            ]);
            b.add(light_sampling(material.light_sampling_quality));
            let mut methods = vec![
                (DenoisingMethod::Auto, "Auto"),
                (DenoisingMethod::Off, "Off"),
            ];
            #[cfg(target_os = "macos")]
            methods.push((DenoisingMethod::MetalSvgf, "Metal SVGF"));
            #[cfg(any(target_os = "linux", target_os = "android", windows))]
            methods.push((DenoisingMethod::Atrous, "À-trous (basic GPU fallback)"));
            if !methods.iter().any(|(m, _)| *m == material.denoising) {
                methods.push((material.denoising, "Unavailable on this device"));
            }
            b.enum_choice(
                "denoising",
                "Denoiser",
                material.denoising,
                &methods,
                "edit-scene-3d-denoising",
            );
        }
        ShadingModel::Toon => add_toon(&mut b, material),
        ShadingModel::Depth => {}
    }
    InspectorItem::new("scene-3d-render", "Render Style", b.finish(None)).reset_video_field(
        "/content/material",
        json(&PbrMaterial::default()),
        "reset-scene-3d-render",
    )
}

fn light_sampling(value: LightSamplingQuality) -> InspectorControl {
    use LightSamplingQuality as Q;
    enum_choice(
        "/content/material/light_sampling_quality",
        "Shadow quality",
        value,
        &[
            (Q::Rays1, "1"),
            (Q::Rays2, "2"),
            (Q::Standard, "4"),
            (Q::High, "8"),
            (Q::Ultra, "16"),
            (Q::Rays32, "32"),
            (Q::Rays64, "64"),
        ],
        "edit-scene-3d-light-sampling",
    )
}

fn add_toon(b: &mut SectionBuilder, material: &PbrMaterial) {
    let t = &material.toon;
    let freq = num(0.001, 1.0, 0.001, 3, "/px");
    let pat_size = num(0.25, 64.0, 0.1, 2, "px");
    let nonneg = num(0.0, DEF_MAX, 0.1, 2, "");
    b.add(light_sampling(material.light_sampling_quality));
    fields!(b, t, "toon/";
        int_c bands => "Light bands", 2.0, 16.0, "";
        int_c color_levels => "Palette levels", 2.0, 32.0, "";
    );
    ec!(b, "toon/texture_filter", "Texture filter", t.texture_filter, "edit-scene-3d-texture-filter", [
        ToonTextureFilter::Direct => "Direct", ToonTextureFilter::Kuwahara => "Kuwahara · painterly",
    ]);
    if t.texture_filter == ToonTextureFilter::Kuwahara {
        fields!(b, t, "toon/"; int_c kuwahara_radius => "Kuwahara radius", 0.0, 4.0, "px"; f32_c kuwahara_strength => "Kuwahara strength", UNIT;);
    }
    ec!(b, "toon/shadow_kind", "Shadow kind", t.shadow_kind, "edit-scene-3d-shadow-kind", [
        ToonShadowKind::Solid => "Solid", ToonShadowKind::Dots => "Dots",
        ToonShadowKind::Lines => "Lines", ToonShadowKind::Crosshatch => "Crosshatch",
    ]);
    fields!(b, t, "toon/";
        color shadow_color => "Shadow color";
        f32_c shadow_strength => "Shadow strength", UNIT;
        f32_c shadow_darkest_tone => "Darkest tone", num(f64::from(MIN_TOON_SHADOW_TONE), 1.0, 0.1, 2, "");
    );
    match t.shadow_kind {
        ToonShadowKind::Solid => {}
        ToonShadowKind::Dots => fields!(b, t, "toon/";
            f32_c shadow_dot_size => "Dot size", pat_size;
            f32_c shadow_dot_density => "Dot density", freq;
            f32_c shadow_dot_distribution_randomness => "Distribution randomness", UNIT;
            f32_c shadow_dot_size_randomness => "Size randomness", UNIT;
        ),
        ToonShadowKind::Lines | ToonShadowKind::Crosshatch => {
            fields!(b, t, "toon/";
                f32_c shadow_line_direction_degrees => "Line direction", num(0.0, 180.0, 0.1, 2, "deg");
                f32_c shadow_line_width => "Line width", pat_size;
                f32_c shadow_line_density => "Line density", freq;
                f32_c shadow_line_distribution_randomness => "Distribution randomness", UNIT;
                f32_c shadow_line_width_randomness => "Width randomness", UNIT;
            );
            if t.shadow_kind == ToonShadowKind::Crosshatch {
                b.int_c(
                    "toon/shadow_crosshatch_max_directions",
                    "Maximum directions",
                    &t.shadow_crosshatch_max_directions,
                    1.0,
                    6.0,
                    "",
                );
            }
        }
    }
    if t.shadow_kind != ToonShadowKind::Solid {
        b.f32_c(
            "toon/shadow_pattern_softness",
            "Pattern softness",
            &t.shadow_pattern_softness,
            num(0.0, 4.0, 0.1, 2, "px"),
        );
    }
    fields!(b, t, "toon/";
        color rim_color => "Rim tint";
        f32_c rim_strength => "Rim strength", nonneg;
        f32_c rim_power => "Rim power", num(0.001, DEF_MAX, 0.1, 2, "");
        f32_c specular_size => "Specular size", UNIT;
        f32_c specular_strength => "Specular strength", nonneg;
    );
}

fn add_outline(b: &mut SectionBuilder, material: &PbrMaterial) {
    let o = &material.toon.outline;
    ec!(b, "toon/outline/mode", "Outline", o.mode, "edit-scene-3d-outline-mode", [
        ToonOutlineMode::Off => "Off", ToonOutlineMode::Silhouette => "Silhouette",
        ToonOutlineMode::SilhouetteAndCreases => "Silhouette + creases",
    ]);
    if o.mode == ToonOutlineMode::Off {
        return;
    }
    ec!(b, "toon/outline/method", "Outline method", o.method, "edit-scene-3d-outline-method", [
        ToonOutlineMethod::RayTraced => "Radial probes", ToonOutlineMethod::Fresnel => "Fresnel contour",
        ToonOutlineMethod::Hybrid => "Radial + Fresnel", ToonOutlineMethod::Sobel => "Sobel",
        ToonOutlineMethod::RobertsCross => "Roberts cross", ToonOutlineMethod::DifferenceOfGaussians => "XDoG",
        ToonOutlineMethod::RegionBoundary => "Feature contours · multipass",
    ]);
    if matches!(
        o.method,
        ToonOutlineMethod::RayTraced
            | ToonOutlineMethod::Hybrid
            | ToonOutlineMethod::DifferenceOfGaussians
    ) {
        let labels = if o.method == ToonOutlineMethod::DifferenceOfGaussians {
            [
                "Standard · 12 samples",
                "High · 24 samples",
                "Ultra · 48 samples",
            ]
        } else {
            [
                "Standard · 4 probes",
                "High · 8 probes",
                "Ultra · 16 probes",
            ]
        };
        ec!(b, "toon/outline/quality", "Outline quality", o.quality, "edit-scene-3d-outline-quality", [
            ToonOutlineQuality::Standard => labels[0], ToonOutlineQuality::High => labels[1], ToonOutlineQuality::Ultra => labels[2],
        ]);
    }
    b.color("toon/outline/color", "Default outline color", &o.color);
    let width = num(0.25, 16.0, 0.1, 2, "px");
    if o.method == ToonOutlineMethod::DifferenceOfGaussians {
        fields!(b, o, "toon/outline/";
            f32_c dog_inner_radius => "Sigma", width;
            f32_c dog_radius_ratio => "Sigma ratio", range(1.01, 4.0, "");
            f32_c dog_threshold => "Sensitivity", num(0.0, 0.25, 0.001, 3, "");
            f32_c dog_sharpness => "Sharpness", num(1.0, 64.0, 0.1, 2, "");
        );
    } else {
        b.f32_c("toon/outline/width", "Outline width", &o.width, width);
    }
    let var = num(0.0, 16.0, 0.1, 2, "px");
    let freq = num(0.001, 1.0, 0.001, 3, "/px");
    fields!(b, o, "toon/outline/";
        f32_c opacity => "Outline opacity", UNIT;
        f32_c aggressiveness => "Aggressiveness", num(0.1, 8.0, 0.1, 2, "");
        f32_c offset_variation => "Offset variation", var;
        f32_c offset_frequency => "Offset frequency", freq;
        f32_c width_variation => "Width variation", var;
        f32_c width_frequency => "Width frequency", freq;
        int_c noise_seed => "Noise seed", 0.0, f64::from(u32::MAX), "";
        f32_c noise_evolution => "Noise evolution", POS_3D;
    );
    if o.mode == ToonOutlineMode::SilhouetteAndCreases && o.method != ToonOutlineMethod::Fresnel {
        fields!(b, o, "toon/outline/";
            f32_c depth_threshold => "Depth threshold", UNIT;
            f32_c normal_angle_degrees => "Normal angle", num(0.0, 180.0, 0.1, 2, "deg");
        );
    }
}

pub fn environment_card(env: &Environment3d, rt: InspectorRuntime) -> InspectorItem {
    let source = env.effective_source();
    let mut b = builder("/content/environment", rt);
    ec!(b, "source", "Source", source, "edit-scene-3d-environment-source", [
        EnvironmentSource::Composite => "Composite", EnvironmentSource::Image => "HDRI",
        EnvironmentSource::Black => "Solid color",
    ]);
    if source == EnvironmentSource::Image {
        b.add(action_button(
            "/content/environment/file/select",
            "Image",
            if env.file.is_some() {
                "Replace image"
            } else {
                "Select image"
            },
            "folder-open-symbolic",
            InspectorControlAction::SelectScene3dEnvironment,
        ))
        .add(
            action_button(
                "/content/environment/file/clear",
                "",
                "Clear image",
                "window-close-symbolic",
                InspectorControlAction::ClearScene3dEnvironment,
            )
            .sensitive(env.file.is_some()),
        );
    }
    if source == EnvironmentSource::Black {
        b.color("solid_color", "Color", &env.solid_color);
    } else {
        b.vec3(
            "rotation_degrees",
            "Rotation",
            &env.rotation_degrees,
            DEG_SYM,
        );
    }
    b.f32_c(
        "intensity",
        "Intensity",
        &env.intensity,
        num(0.0, DEF_MAX, 0.1, 2, ""),
    );
    InspectorItem::new("scene-3d-environment", "Environment", b.finish(None)).reset_video_field(
        "/content/environment",
        json(&Environment3d::default()),
        "reset-scene-3d-environment",
    )
}

impl InspectorController {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_scene_3d_environment(
        &self,
        target: &InspectorTarget,
        path: &std::path::Path,
    ) -> Result<(), String> {
        ika_3d::load_environment(path).map_err(|e| e.to_string())?;
        self.edit_scene_3d(target, "edit-scene-3d-environment-file", |scene| {
            if scene.environment.file.as_deref() == Some(path)
                && scene.environment.source == Some(EnvironmentSource::Image)
            {
                return false;
            }
            scene.environment.file = Some(Asset::from(path));
            scene.environment.source = Some(EnvironmentSource::Image);
            true
        })
    }

    pub fn clear_scene_3d_environment(&self, target: &InspectorTarget) -> Result<(), String> {
        self.edit_scene_3d(target, "clear-scene-3d-environment-file", |scene| {
            if scene.environment.file.is_none()
                && scene.environment.source == Some(EnvironmentSource::Composite)
            {
                return false;
            }
            scene.environment.file = None;
            scene.environment.source = Some(EnvironmentSource::Composite);
            true
        })
    }

    fn edit_scene_3d(
        &self,
        target: &InspectorTarget,
        commit: &str,
        edit: impl FnOnce(&mut ObjScene) -> bool,
    ) -> Result<(), String> {
        self.edit_video_item(target, commit, true, |item| {
            let shrimply_project_document::project::VideoItemContent::Obj(scene) =
                &mut item.content
            else {
                return Err("scene 3D item is no longer available".into());
            };
            Ok(edit(scene))
        })
    }
}
