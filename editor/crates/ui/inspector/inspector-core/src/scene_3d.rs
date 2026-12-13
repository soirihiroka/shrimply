use shrimply_project_document::project::{Asset, ItemAddress, Project, Time};
use shrimply_property_model::{Color, timeline_value::TimelineValue};
use shrimply_scene_3d::{
    AntiAliasing, BackgroundAddressMode, Camera3d, CameraProjection, DenoisingMethod,
    Environment3d, EnvironmentSource, LightSamplingQuality, MAX_EXPOSURE_EV, MAX_F_STOP,
    MIN_EXPOSURE_EV, MIN_F_STOP, MIN_TOON_SHADOW_TONE, ObjScene, PathTracingMode, PbrMaterial,
    ShadingModel, ToonOutlineMethod, ToonOutlineMode, ToonOutlineQuality, ToonShadowKind,
    ToonTextureFilter,
};

use crate::present::{
    DEG_SYM, POS_3D, SectionBuilder, UNIT, action_button, enum_choice, int_range, json, num, range,
};
use crate::{
    ControlKind, InspectorControl, InspectorControlAction, InspectorController, InspectorRuntime,
    InspectorTarget, LayeredState, NumberConstraint, NumberMapping, NumberSpec, VideoCard,
};

pub(crate) const CAMERA_PROJECTION_PATH: &str = "/content/camera/projection";
pub(crate) const CAMERA_BACKGROUND_ENABLED_PATH: &str = "/content/camera/background_plane_enabled";
pub(crate) const CAMERA_BACKGROUND_ADDRESS_PATH: &str = "/content/camera/background_address_mode";
pub(crate) const SHADING_PATH: &str = "/content/material/shading_model";
pub(crate) const OUTLINE_MODE_PATH: &str = "/content/material/toon/outline/mode";
pub(crate) const OUTLINE_METHOD_PATH: &str = "/content/material/toon/outline/method";
pub(crate) const TEXTURE_FILTER_PATH: &str = "/content/material/toon/texture_filter";
pub(crate) const SHADOW_KIND_PATH: &str = "/content/material/toon/shadow_kind";
pub(crate) const PATH_TRACING_PATH: &str = "/content/material/path_tracing";
pub(crate) const LIGHT_SAMPLING_PATH: &str = "/content/material/light_sampling_quality";
pub(crate) const DENOISING_PATH: &str = "/content/material/denoising";
pub(crate) const ENVIRONMENT_SOURCE_PATH: &str = "/content/environment/source";

const SCALAR_COMMIT: &str = "edit-scene-3d-scalar";
const VECTOR_COMMIT: &str = "edit-scene-3d-vec3";
const VECTOR_EXPR_COMMIT: &str = "edit-scene-3d-vec3-expression";
const COLOR_COMMIT: &str = "edit-scene-3d-color";

const DEF_MIN: f64 = -1_000_000.0;
const DEF_MAX: f64 = 1_000_000.0;

pub fn cards(
    project: &Project,
    address: &ItemAddress,
    scene: &ObjScene,
    runtime: InspectorRuntime,
    camera_models: Option<&Result<Vec<String>, String>>,
) -> [VideoCard; 3] {
    [
        camera_card(project, address, &scene.camera, runtime, camera_models),
        render_card(&scene.material, runtime),
        environment_card(&scene.environment, runtime),
    ]
}

fn builder(base: &str, runtime: InspectorRuntime) -> SectionBuilder {
    SectionBuilder::new(base, runtime)
        .commits(SCALAR_COMMIT, VECTOR_COMMIT, COLOR_COMMIT)
        .vector_expr_commit(VECTOR_EXPR_COMMIT)
        .scalar_width(9)
}

fn add_num(
    b: &mut SectionBuilder,
    field: &str,
    label: &str,
    tl: &TimelineValue<f32>,
    runtime: InspectorRuntime,
    spec: NumberSpec,
    (integer, focal): (bool, bool),
) {
    let path = b.path(field);
    let mapping = if focal {
        NumberMapping::FocalLengthMillimeters
    } else {
        NumberMapping::Linear
    };
    let stored = f64::from(tl.value_at(runtime.local_time.unwrap_or(Time::ZERO)));
    let constraint = NumberConstraint {
        minimum: (spec.minimum != DEF_MIN).then_some(spec.minimum),
        maximum: if focal {
            Some(179.0)
        } else {
            (spec.maximum != DEF_MAX).then_some(spec.maximum)
        },
        integer,
    };
    let control = InspectorControl::new(ControlKind::LayeredNumber, &path, label)
        .value(mapping.display(stored, 1.0).to_string())
        .number(spec)
        .number_constraint(constraint)
        .width_characters(9)
        .number_mapping(mapping)
        .layered(path, LayeredState::from(tl))
        .timeline(
            tl.id,
            crate::keyframe_graph::scalar_graph(tl, runtime, |v| {
                mapping.display(f64::from(v), 1.0)
            }),
        )
        .live_commit(SCALAR_COMMIT);
    b.add(if integer { control.integer() } else { control });
}

fn add_floats(
    b: &mut SectionBuilder,
    rt: InspectorRuntime,
    items: &[(&str, &str, &TimelineValue<f32>, NumberSpec)],
) {
    for &(field, label, tl, spec) in items {
        add_num(b, field, label, tl, rt, spec, (false, false));
    }
}

fn add_ints(
    b: &mut SectionBuilder,
    rt: InspectorRuntime,
    items: &[(&str, &str, &TimelineValue<f32>, (f64, f64), &'static str)],
) {
    for &(field, label, tl, (min, max), unit) in items {
        add_num(b, field, label, tl, rt, int_range(min, max, unit), (true, false));
    }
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
    let nonneg = num(0.0, DEF_MAX, 0.1, 2, "");
    let pos = num(0.001, DEF_MAX, 0.1, 2, "");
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
            "edit-scene-3d-projection",
        )
        .enum_choice(
            "anti_aliasing",
            "Anti-aliasing",
            camera.anti_aliasing,
            &[
                (AntiAliasing::None, "Off"),
                (AntiAliasing::RotatedGrid2x, "2× rotated grid"),
                (AntiAliasing::Grid4x, "4× grid"),
                (AntiAliasing::Stochastic8x, "8× stochastic"),
            ],
            "edit-scene-3d-anti-aliasing",
        );
    }
    b.vec3("position", "Position", &camera.position, POS_3D)
        .vec3(
            "rotation_degrees",
            "Rotation",
            &camera.rotation_degrees,
            DEG_SYM,
        );
    if source.custom {
        match camera.projection {
            CameraProjection::Perspective => {
                add_num(
                    &mut b,
                    "vertical_fov_degrees",
                    "Focal length",
                    &camera.vertical_fov_degrees,
                    rt,
                    num(1.0, shrimply_scene_3d::focal_length_mm(1.0), 0.1, 2, "mm"),
                    (false, true),
                );
                add_floats(
                    &mut b,
                    rt,
                    &[
                        ("focus_distance", "Focus distance (0 = off)", &camera.focus_distance, nonneg),
                        ("f_stop", "Aperture", &camera.f_stop, num(f64::from(MIN_F_STOP), f64::from(MAX_F_STOP), 0.1, 2, "")),
                    ],
                );
            }
            CameraProjection::Orthographic => add_floats(&mut b, rt, &[("orthographic_height", "Orthographic height", &camera.orthographic_height, pos)]),
            CameraProjection::Cylindrical => add_floats(&mut b, rt, &[("vertical_fov_degrees", "Vertical FOV", &camera.vertical_fov_degrees, num(1.0, 179.0, 0.1, 2, "deg"))]),
            CameraProjection::Equirectangular => {}
            CameraProjection::Fisheye => add_floats(&mut b, rt, &[("vertical_fov_degrees", "FOV", &camera.vertical_fov_degrees, num(1.0, 360.0, 0.1, 2, "deg"))]),
        }
        b.enum_choice(
            "background_plane_enabled",
            "Background plane",
            camera.background_plane_enabled,
            &[(false, "Off"), (true, "On")],
            "edit-scene-3d-background-plane",
        );
        if camera.background_plane_enabled {
            add_floats(
                &mut b,
                rt,
                &[
                    ("background_distance", "Background distance", &camera.background_distance, pos),
                    ("background_intensity", "Background intensity", &camera.background_intensity, nonneg),
                ],
            );
            b.enum_choice(
                "background_address_mode",
                "Background tiling",
                camera.background_address_mode,
                &[
                    (BackgroundAddressMode::ExtendEdge, "Extend edge"),
                    (BackgroundAddressMode::Repeat, "Repeat"),
                    (BackgroundAddressMode::Mirror, "Mirror"),
                ],
                "edit-scene-3d-background-addressing",
            );
        }
        add_floats(
            &mut b,
            rt,
            &[(
                "exposure_ev",
                "Exposure",
                &camera.exposure_ev,
                num(f64::from(MIN_EXPOSURE_EV), f64::from(MAX_EXPOSURE_EV), 0.1, 2, ""),
            )],
        );
    }
    VideoCard::new("scene-3d-camera", "Camera", b.finish(None)).reset(
        "/content/camera",
        json(&Camera3d::default()),
        "reset-scene-3d-camera",
    )
}

pub fn render_card(material: &PbrMaterial, rt: InspectorRuntime) -> VideoCard {
    let mut b = builder("/content/material", rt);
    b.enum_choice(
        "shading_model",
        "Shader",
        material.shading_model,
        &[
            (ShadingModel::Pbr, "PBR"),
            (ShadingModel::Toon, "Toon"),
            (ShadingModel::Depth, "Depth"),
        ],
        "edit-scene-3d-shading-model",
    );
    add_outline(&mut b, material, rt);
    match material.shading_model {
        ShadingModel::Pbr => {
            b.enum_choice(
                "path_tracing",
                "Path tracing",
                material.path_tracing,
                &[
                    (PathTracingMode::Off, "Off"),
                    (PathTracingMode::Samples1, "1"),
                    (PathTracingMode::Samples2, "2"),
                    (PathTracingMode::Preview, "4"),
                    (PathTracingMode::Samples8, "8"),
                    (PathTracingMode::Quality, "16"),
                    (PathTracingMode::Samples32, "32"),
                    (PathTracingMode::Samples64, "64"),
                    (PathTracingMode::Samples128, "128"),
                ],
                "edit-scene-3d-path-tracing",
            )
            .add(light_sampling(material.light_sampling_quality));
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
        ShadingModel::Toon => add_toon(&mut b, material, rt),
        ShadingModel::Depth => {}
    }
    VideoCard::new("scene-3d-render", "Render Style", b.finish(None)).reset(
        "/content/material",
        json(&PbrMaterial::default()),
        "reset-scene-3d-render",
    )
}

fn light_sampling(value: LightSamplingQuality) -> InspectorControl {
    enum_choice(
        "/content/material/light_sampling_quality",
        "Shadow quality",
        value,
        &[
            (LightSamplingQuality::Rays1, "1"),
            (LightSamplingQuality::Rays2, "2"),
            (LightSamplingQuality::Standard, "4"),
            (LightSamplingQuality::High, "8"),
            (LightSamplingQuality::Ultra, "16"),
            (LightSamplingQuality::Rays32, "32"),
            (LightSamplingQuality::Rays64, "64"),
        ],
        "edit-scene-3d-light-sampling",
    )
}

fn add_toon(b: &mut SectionBuilder, material: &PbrMaterial, rt: InspectorRuntime) {
    let t = &material.toon;
    let freq = num(0.001, 1.0, 0.001, 3, "/px");
    let pat_size = num(0.25, 64.0, 0.1, 2, "px");
    let nonneg = num(0.0, DEF_MAX, 0.1, 2, "");
    b.add(light_sampling(material.light_sampling_quality));
    add_ints(
        b,
        rt,
        &[
            ("toon/bands", "Light bands", &t.bands, (2.0, 16.0), ""),
            ("toon/color_levels", "Palette levels", &t.color_levels, (2.0, 32.0), ""),
        ],
    );
    b.enum_choice(
        "toon/texture_filter",
        "Texture filter",
        t.texture_filter,
        &[
            (ToonTextureFilter::Direct, "Direct"),
            (ToonTextureFilter::Kuwahara, "Kuwahara · painterly"),
        ],
        "edit-scene-3d-texture-filter",
    );
    if t.texture_filter == ToonTextureFilter::Kuwahara {
        add_ints(b, rt, &[("toon/kuwahara_radius", "Kuwahara radius", &t.kuwahara_radius, (0.0, 4.0), "px")]);
        add_floats(b, rt, &[("toon/kuwahara_strength", "Kuwahara strength", &t.kuwahara_strength, UNIT)]);
    }
    b.enum_choice(
        "toon/shadow_kind",
        "Shadow kind",
        t.shadow_kind,
        &[
            (ToonShadowKind::Solid, "Solid"),
            (ToonShadowKind::Dots, "Dots"),
            (ToonShadowKind::Lines, "Lines"),
            (ToonShadowKind::Crosshatch, "Crosshatch"),
        ],
        "edit-scene-3d-shadow-kind",
    )
    .color("toon/shadow_color", "Shadow color", &t.shadow_color);
    add_floats(
        b,
        rt,
        &[
            ("toon/shadow_strength", "Shadow strength", &t.shadow_strength, UNIT),
            ("toon/shadow_darkest_tone", "Darkest tone", &t.shadow_darkest_tone, num(f64::from(MIN_TOON_SHADOW_TONE), 1.0, 0.1, 2, "")),
        ],
    );
    match t.shadow_kind {
        ToonShadowKind::Solid => {}
        ToonShadowKind::Dots => add_floats(
            b,
            rt,
            &[
                ("toon/shadow_dot_size", "Dot size", &t.shadow_dot_size, pat_size),
                ("toon/shadow_dot_density", "Dot density", &t.shadow_dot_density, freq),
                ("toon/shadow_dot_distribution_randomness", "Distribution randomness", &t.shadow_dot_distribution_randomness, UNIT),
                ("toon/shadow_dot_size_randomness", "Size randomness", &t.shadow_dot_size_randomness, UNIT),
            ],
        ),
        ToonShadowKind::Lines | ToonShadowKind::Crosshatch => {
            add_floats(
                b,
                rt,
                &[
                    ("toon/shadow_line_direction_degrees", "Line direction", &t.shadow_line_direction_degrees, num(0.0, 180.0, 0.1, 2, "deg")),
                    ("toon/shadow_line_width", "Line width", &t.shadow_line_width, pat_size),
                    ("toon/shadow_line_density", "Line density", &t.shadow_line_density, freq),
                    ("toon/shadow_line_distribution_randomness", "Distribution randomness", &t.shadow_line_distribution_randomness, UNIT),
                    ("toon/shadow_line_width_randomness", "Width randomness", &t.shadow_line_width_randomness, UNIT),
                ],
            );
            if t.shadow_kind == ToonShadowKind::Crosshatch {
                add_ints(b, rt, &[("toon/shadow_crosshatch_max_directions", "Maximum directions", &t.shadow_crosshatch_max_directions, (1.0, 6.0), "")]);
            }
        }
    }
    if t.shadow_kind != ToonShadowKind::Solid {
        add_floats(b, rt, &[("toon/shadow_pattern_softness", "Pattern softness", &t.shadow_pattern_softness, num(0.0, 4.0, 0.1, 2, "px"))]);
    }
    b.color("toon/rim_color", "Rim tint", &t.rim_color);
    add_floats(
        b,
        rt,
        &[
            ("toon/rim_strength", "Rim strength", &t.rim_strength, nonneg),
            ("toon/rim_power", "Rim power", &t.rim_power, num(0.001, DEF_MAX, 0.1, 2, "")),
            ("toon/specular_size", "Specular size", &t.specular_size, UNIT),
            ("toon/specular_strength", "Specular strength", &t.specular_strength, nonneg),
        ],
    );
}

fn add_outline(b: &mut SectionBuilder, material: &PbrMaterial, rt: InspectorRuntime) {
    let o = &material.toon.outline;
    b.enum_choice(
        "toon/outline/mode",
        "Outline",
        o.mode,
        &[
            (ToonOutlineMode::Off, "Off"),
            (ToonOutlineMode::Silhouette, "Silhouette"),
            (
                ToonOutlineMode::SilhouetteAndCreases,
                "Silhouette + creases",
            ),
        ],
        "edit-scene-3d-outline-mode",
    );
    if o.mode == ToonOutlineMode::Off {
        return;
    }
    b.enum_choice(
        "toon/outline/method",
        "Outline method",
        o.method,
        &[
            (ToonOutlineMethod::RayTraced, "Radial probes"),
            (ToonOutlineMethod::Fresnel, "Fresnel contour"),
            (ToonOutlineMethod::Hybrid, "Radial + Fresnel"),
            (ToonOutlineMethod::Sobel, "Sobel"),
            (ToonOutlineMethod::RobertsCross, "Roberts cross"),
            (ToonOutlineMethod::DifferenceOfGaussians, "XDoG"),
            (
                ToonOutlineMethod::RegionBoundary,
                "Feature contours · multipass",
            ),
        ],
        "edit-scene-3d-outline-method",
    );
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
        b.enum_choice(
            "toon/outline/quality",
            "Outline quality",
            o.quality,
            &[
                (ToonOutlineQuality::Standard, labels[0]),
                (ToonOutlineQuality::High, labels[1]),
                (ToonOutlineQuality::Ultra, labels[2]),
            ],
            "edit-scene-3d-outline-quality",
        );
    }
    b.color("toon/outline/color", "Default outline color", &o.color);
    let width = num(0.25, 16.0, 0.1, 2, "px");
    if o.method == ToonOutlineMethod::DifferenceOfGaussians {
        add_floats(
            b,
            rt,
            &[
                ("toon/outline/dog_inner_radius", "Sigma", &o.dog_inner_radius, width),
                ("toon/outline/dog_radius_ratio", "Sigma ratio", &o.dog_radius_ratio, range(1.01, 4.0, "")),
                ("toon/outline/dog_threshold", "Sensitivity", &o.dog_threshold, num(0.0, 0.25, 0.001, 3, "")),
                ("toon/outline/dog_sharpness", "Sharpness", &o.dog_sharpness, num(1.0, 64.0, 0.1, 2, "")),
            ],
        );
    } else {
        add_floats(b, rt, &[("toon/outline/width", "Outline width", &o.width, width)]);
    }
    let var = num(0.0, 16.0, 0.1, 2, "px");
    let freq = num(0.001, 1.0, 0.001, 3, "/px");
    add_floats(
        b,
        rt,
        &[
            ("toon/outline/opacity", "Outline opacity", &o.opacity, UNIT),
            ("toon/outline/aggressiveness", "Aggressiveness", &o.aggressiveness, num(0.1, 8.0, 0.1, 2, "")),
            ("toon/outline/offset_variation", "Offset variation", &o.offset_variation, var),
            ("toon/outline/offset_frequency", "Offset frequency", &o.offset_frequency, freq),
            ("toon/outline/width_variation", "Width variation", &o.width_variation, var),
            ("toon/outline/width_frequency", "Width frequency", &o.width_frequency, freq),
        ],
    );
    add_ints(b, rt, &[("toon/outline/noise_seed", "Noise seed", &o.noise_seed, (0.0, f64::from(u32::MAX)), "")]);
    add_floats(b, rt, &[("toon/outline/noise_evolution", "Noise evolution", &o.noise_evolution, POS_3D)]);
    if o.mode == ToonOutlineMode::SilhouetteAndCreases && o.method != ToonOutlineMethod::Fresnel {
        add_floats(
            b,
            rt,
            &[
                ("toon/outline/depth_threshold", "Depth threshold", &o.depth_threshold, UNIT),
                ("toon/outline/normal_angle_degrees", "Normal angle", &o.normal_angle_degrees, num(0.0, 180.0, 0.1, 2, "deg")),
            ],
        );
    }
}

pub fn environment_card(env: &Environment3d, rt: InspectorRuntime) -> VideoCard {
    let source = env.effective_source();
    let mut b = builder("/content/environment", rt);
    b.enum_choice(
        "source",
        "Source",
        source,
        &[
            (EnvironmentSource::Composite, "Composite"),
            (EnvironmentSource::Image, "HDRI"),
            (EnvironmentSource::Black, "Solid color"),
        ],
        "edit-scene-3d-environment-source",
    );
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
        b.vec3("rotation_degrees", "Rotation", &env.rotation_degrees, DEG_SYM);
    }
    add_floats(&mut b, rt, &[("intensity", "Intensity", &env.intensity, num(0.0, DEF_MAX, 0.1, 2, ""))]);
    VideoCard::new("scene-3d-environment", "Environment", b.finish(None)).reset(
        "/content/environment",
        json(&Environment3d::default()),
        "reset-scene-3d-environment",
    )
}

pub fn color(scene: &ObjScene, id: uuid::Uuid) -> Option<&TimelineValue<Color<u8>>> {
    shrimply_scene_3d::material_colors(&scene.material)
        .into_iter()
        .chain([&scene.environment.solid_color])
        .find(|value| value.id == id)
}

pub fn is_timeline_path(path: &str) -> bool {
    path.starts_with("/content/material/toon/")
        || matches!(
            path,
            "/content/camera/position"
                | "/content/camera/rotation_degrees"
                | "/content/camera/vertical_fov_degrees"
                | "/content/camera/focus_distance"
                | "/content/camera/f_stop"
                | "/content/camera/orthographic_height"
                | "/content/camera/background_distance"
                | "/content/camera/background_intensity"
                | "/content/camera/exposure_ev"
                | "/content/environment/rotation_degrees"
                | "/content/environment/solid_color"
                | "/content/environment/intensity"
        )
}

impl InspectorController {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn set_scene_3d_environment(
        &self,
        target: &InspectorTarget,
        path: &std::path::Path,
    ) -> Result<(), String> {
        shrimply_render_3d_core::load_environment(path).map_err(|error| error.to_string())?;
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
        let mut project = self.project.borrow_mut();
        let item = project
            .video_item_mut(crate::timeline::video_item_address(target)?)
            .ok_or_else(|| "video item is no longer available".to_string())?;
        let shrimply_project_document::project::VideoItemContent::Obj(scene) = &mut item.content
        else {
            return Err("scene 3D item is no longer available".to_string());
        };
        if !edit(scene) {
            return Ok(());
        }
        shrimply_project_document::project::commit_edit(&project, commit);
        drop(project);
        self.refresh_analysis_output();
        Ok(())
    }
}
