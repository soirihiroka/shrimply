//! Register scene composition and world-space geometry for Ebi.
use crate::{
    native::{self, Context},
    prelude::{Builtin, element_parameters, opt},
};
use ebi_core::{
    Property, Type, Value,
    args::Args,
    code::values::Native,
    math::{
        self,
        projection::{self, Camera, Landscape, Plot, Scene, Series, StrandInstances, field_vector},
    },
};
use imbl::OrdMap;
pub(crate) mod model;
mod view;

pub(crate) fn builtins() -> impl Iterator<Item = Builtin> {
    view::builtins()
        .into_iter()
        .chain(model::builtins())
        .chain(["Scene3D", "Plot3D"].into_iter().map(|name| {
            let renderer_ty = Type::union_of([
                Type::StringLiteral("raster".into()),
                Type::StringLiteral("ray_tracing".into()),
            ]);
            let mut parameters = vec![
                opt("series", Type::list(Series::input_type())),
                opt("children", Type::list(Series::input_type())),
                opt("depth", Type::number()),
                opt("camera", Camera::ty()),
                opt("renderer", renderer_ty),
                opt("ray_wind", Type::number()),
                opt("ray_strands", Type::list(Landscape::strand_type())),
                opt("ray_strand_instances", StrandInstances::list_type()),
                opt("ray_trees", Type::list(Type::vec(Type::number(), 4))),
                opt("ray_water", Type::vec(Type::number(), 4)),
                opt("ray_bed", Type::vec(Type::number(), 4)),
                opt("ray_strata", Type::vec(Type::number(), 4)),
                opt("ray_botany", Type::vec(Type::number(), 4)),
                opt("ray_samples", Type::number()),
                opt("ray_optix", Type::number()),
                opt("ray_optix_upscale", Type::Bool),
                opt("ray_history", Type::number()),
                opt(
                    "ray_adaptive",
                    Type::record([
                        ("min_samples", Type::number()),
                        ("threshold", Type::number()),
                    ]),
                ),
                opt(
                    "ray_landscape",
                    Type::record([
                        ("scale", Type::length()),
                        ("path", Type::vec(Type::number(), 4)),
                        ("slope", Type::vec(Type::number(), 4)),
                        ("scatter", Type::vec(Type::number(), 4)),
                        ("seed", Type::number()),
                        ("soil", Type::vec(Type::number(), 280)),
                        ("rock", Type::vec(Type::number(), 280)),
                        (
                            "blocks",
                            Type::list(Type::record([
                                ("center", Type::vec(Type::number(), 3)),
                                ("radius", Type::vec(Type::number(), 3)),
                                ("shape", Type::vec(Type::number(), 4)),
                            ])),
                        ),
                    ]),
                ),
                opt("ray_bounces", Type::number()),
                opt(
                    "ray_volume",
                    Type::list(Type::record([
                        ("center", Type::vec(Type::length(), 3)),
                        ("sigma", Type::vec(Type::length(), 3)),
                        ("wave", Type::vec(Type::number(), 3)),
                        ("contrast", Type::number()),
                        ("phase", Type::number()),
                        ("extinction", Type::number()),
                    ])),
                ),
                opt("ray_scatter", Type::vec(Type::number(), 4)),
                opt("ray_sun_radius", Type::num(ebi_core::Unit::Angle)),
                opt("ray_exposure", Type::number()),
                opt("ray_sun", Type::vec(Type::number(), 3)),
                opt("ray_sky", Type::vec(Type::number(), 3)),
                opt("ray_haze", Type::vec(Type::number(), 4)),
                opt("ray_light", Type::vec(Type::number(), 4)),
            ];
            parameters.extend(element_parameters());
            parameters.push(opt("ray_strand_ids", Type::list(Type::number())));
            parameters.push(opt("ray_grid", math::spatial::density_type()));
            Builtin::pure(
                name,
                "Compose 3D objects through a shared live camera and depth buffer.",
                parameters,
                Type::Element,
                scene,
            )
        }))
        .chain(
            projection::native::Op::ALL
                .into_iter()
                .chain(
                    math::spatial::Op::ALL
                        .into_iter()
                        .map(projection::native::Op::Spatial),
                )
                .map(|operation| {
                    let mut builtin = native::configuration_builtin(Native::Plot(operation));
                    for parameter in &mut builtin.parameters {
                        if let Some(stage) = crate::textures::ShaderTarget::mesh_parameter(
                            builtin.name,
                            parameter.name,
                        ) {
                            parameter.ty =
                                crate::textures::ShaderTarget::Mesh(stage).function_type();
                        }
                    }
                    builtin
                }),
        )
}

fn scene(_name: &str, args: &OrdMap<String, Value>, context: Context<'_>) -> Result<Value, String> {
    if args.contains_key("children") && args.contains_key("series") {
        return Err("Scene3D accepts objects as children or through series=".into());
    }
    let a = Args::new(args);
    let renderer = match a.opt_str("renderer")? {
        Some(raw) => ebi_core::math::model_3d::parse_renderer_mode(raw)?,
        None => Default::default(),
    };
    let ray_samples = a.opt_usize_in("ray_samples", 1, 256)?.map(|n| n as u32);
    let ray_light = a.get("ray_light").map(Scene::read_light).transpose()?;
    fn light_vector<const N: usize>(a: Args<'_>, key: &str) -> Result<Option<[f32; N]>, String> {
        let Some(v) = a.get(key) else { return Ok(None) };
        let components = projection::read_vector::<N>(v, ebi_core::Unit::Number)?.map(|v| v as f32);
        if components.iter().any(|x| !x.is_finite() || *x < 0.) {
            return Err(format!("{key} requires finite nonnegative values"));
        }
        Ok(Some(components))
    }
    let ray_bounces = a.opt_usize_in("ray_bounces", 0, 2)?.map(|n| n as u32);
    let ray_sky = light_vector(a, "ray_sky")?;
    let ray_sun = light_vector(a, "ray_sun")?;
    let ray_haze = light_vector(a, "ray_haze")?;
    let camera = projection::native::camera(a.get("camera"))?;
    if !camera.perspective && ray_haze.is_some_and(|v: [f32; 4]| v[3] > 0.) {
        return Err("positive ray_haze extinction requires a perspective camera".into());
    }
    let landscape = if let Some(value) = a.get("ray_landscape") {
        if !camera.perspective || a.get("children").is_some() || a.get("series").is_some() {
            return Err("ray_landscape requires a perspective camera and no mesh inputs".into());
        }
        let t = Args::new(value.fields()?);
        let (scale, terrain) = Landscape::read_terrain(t, a)?;
        let wind = a.f64_or("ray_wind", 0.)? as f32;
        let seed = t.usize_in("seed", 0, 16_777_215, 0)? as u32;
        let counts = field_vector::<4>(t, "scatter")?;
        if !(-1.0..=1.0).contains(&wind)
            || counts
                .iter()
                .zip([12000., 32000., 1600., 800.])
                .any(|(&v, m)| v < 0. || v > m || v.fract() != 0.)
        {
            return Err("ray_landscape expects scale 0.1..1000pt, wind -1..1 and integer counts up to [12000,32000,1600,800]".into());
        }
        // Two 8 -> 16 -> 8 neural material decoders in shader row order.
        let mut decoders = Vec::with_capacity(140);
        for field in ["soil", "rock"] {
            let weights = field_vector::<280>(t, field)?;
            decoders.extend_from_slice(weights.as_chunks::<4>().0);
        }
        let mut blocks = Vec::new();
        for b in t.req("blocks")?.list()? {
            let r = Args::new(b.fields()?);
            let [x, y, z] = field_vector(r, "center")?;
            let [rx, ry, rz] = field_vector(r, "radius")?;
            let shape = field_vector::<4>(r, "shape")?;
            if blocks.len() >= 256
                || rx.min(ry).min(rz) < 0.001
                || shape[1..].iter().any(|v| v.abs() > 2.)
            {
                return Err("ray_landscape accepts up to 256 blocks with positive radii, lean, dip and erosion within ±2".into());
            }
            blocks.push([[x, y, z, 0.], [rx, ry, rz, 0.], shape]);
        }
        let mut trees = Vec::new();
        if let Some(sites) = a.opt_list("ray_trees")? {
            for site in sites {
                let tree =
                    projection::read_vector::<4>(site, ebi_core::Unit::Number)?.map(|v| v as f32);
                if trees.len() >= 24
                    || !tree.iter().all(|v| v.is_finite())
                    || !(0.2..=30.).contains(&tree[2])
                    || !(0.1..=15.).contains(&tree[3])
                {
                    return Err("ray_trees accepts up to 24 [east, north, height 0.2..30, crown radius 0.1..15] sites".into());
                }
                trees.push(tree);
            }
        }
        let adaptive = if let Some(value) = a.get("ray_adaptive") {
            let sampling = Args::new(value.fields()?);
            let minimum = sampling.usize("min_samples")?;
            let threshold = sampling.f64("threshold")?;
            if !(4..=ray_samples.unwrap_or(Scene::DEFAULT_RAY_SAMPLES) as usize).contains(&minimum)
                || !((threshold as f32) > 0. && threshold <= 1.)
            {
                return Err("ray_adaptive expects min_samples from 4 through ray_samples and threshold in (0, 1]".into());
            }
            Some((minimum as u32, threshold as f32))
        } else {
            None
        };
        let optix_upscale = a.bool_or("ray_optix_upscale", false)?;
        let optix = if a.opt("ray_optix").is_some() {
            Some(a.f64_in("ray_optix", 0., 1., 0.)? as f32)
        } else if optix_upscale {
            return Err("ray_optix_upscale requires ray_optix".into());
        } else {
            None
        };
        let history = a
            .opt_usize_in("ray_history", 0, 16_777_215)?
            .map(|n| n as u32);
        if history.is_some() && optix.is_none() {
            return Err("ray_history requires ray_optix".into());
        }
        let (strands, strand_budget) = Landscape::read_fixed_strands(a, scale)?;
        let strand_source = a
            .opt("ray_strand_instances")
            .cloned()
            .map(std::sync::Arc::new);
        let strand_instances =
            Landscape::read_batches(strand_source.as_deref(), scale, strand_budget)?;
        let strand_ids = a
            .opt("ray_strand_ids")
            .map(Landscape::read_ids)
            .transpose()?;
        Some(Box::new(Landscape {
            adaptive,
            optix,
            optix_upscale,
            history,
            trees,
            strands,
            strand_instances,
            strand_budget,
            strand_source,
            strand_ids,
            scale,
            wind,
            bed: terrain.relief,
            strata: Landscape::surface(a, "ray_strata", Landscape::default_strata())?,
            botany: Landscape::surface(a, "ray_botany", Landscape::default_botany())?,
            water: a
                .get("ray_water")
                .map(Landscape::read_water)
                .transpose()?
                .unwrap_or_default(),
            path: terrain.path,
            slope: terrain.slope,
            seed,
            scatter: counts.map(|v| v as u32),
            blocks,
            decoders: decoders.into(),
        }))
    } else {
        None
    };
    if landscape.is_none() {
        if a.bool_or("ray_optix_upscale", false)? {
            return Err("ray_optix_upscale requires ray_landscape".into());
        }
        for key in [
            "ray_wind",
            "ray_adaptive",
            "ray_optix",
            "ray_history",
            "ray_water",
            "ray_trees",
            "ray_strands",
            "ray_strand_ids",
            "ray_strand_instances",
            "ray_bed",
            "ray_strata",
            "ray_botany",
        ] {
            if a.get(key).is_some() {
                return Err(format!("{key} requires ray_landscape"));
            }
        }
    }
    let mut ray_volume = Vec::new();
    if let Some(kernels) = a.opt_list("ray_volume")? {
        if kernels.is_empty() || kernels.len() > 16 || ray_haze.is_some() {
            return Err("ray_volume expects 1..16 kernels and replaces ray_haze".into());
        }
        for kernel in kernels {
            let k = Args::new(kernel.fields()?);
            let triple = |name, unit| {
                projection::read_vector::<3>(k.req(name)?, unit).map(|v| v.map(|n| n as f32))
            };
            let [x, y, z] = triple("center", ebi_core::Unit::Length)?;
            let [sx, sy, sz] = triple("sigma", ebi_core::Unit::Length)?;
            let [u, v, w] = triple("wave", ebi_core::Unit::Number)?;
            let extinction = k.f64("extinction")? as f32;
            let phase = k.f64("phase")? as f32;
            let contrast = k.f64("contrast")? as f32;
            if ![x, y, z, u, v, w, phase].into_iter().all(f32::is_finite)
                || ![sx, sy, sz].into_iter().all(|s| (0.001..=1e6).contains(&s))
                || !(0. ..=1.).contains(&contrast)
                || !(0. ..=1e4).contains(&extinction)
                || u.hypot(v).hypot(w) > 12.
            {
                return Err("invalid ray_volume kernel: finite center and phase, sigma 0.001..1000000pt, wave magnitude up to 12, contrast 0..1 and extinction 0..10000 required".into());
            }
            ray_volume.push([
                [x, y, z, extinction],
                [1. / sx, 1. / sy, 1. / sz, contrast],
                [u, v, w, phase],
            ]);
        }
    }
    let ray_grid = a
        .opt("ray_grid")
        .map(math::spatial::density_grid)
        .transpose()?;
    if ray_grid.is_some() && ray_haze.is_some() {
        return Err("ray_grid replaces ray_haze".into());
    }
    let has_volume = ray_grid.is_some() || !ray_volume.is_empty();
    let ray_scatter = if let Some(v) = a.get("ray_scatter") {
        let s = projection::read_vector::<4>(v, ebi_core::Unit::Number)?.map(|x| x as f32);
        if !has_volume
            || !s[..3].iter().all(|x| (0. ..=1.).contains(x))
            || !(-0.98..=0.98).contains(&s[3])
        {
            return Err(
                "ray_scatter needs ray_volume or ray_grid, RGB albedo in 0..1 and anisotropy in -0.98..0.98"
                    .into(),
            );
        }
        s
    } else {
        [0.9, 0.9, 0.9, 0.4]
    };
    let ray_sun_radius = a.opt_f64("ray_sun_radius")?.map(|r| r as f32);
    if ray_sun_radius.is_some_and(|v| !(0. ..=45.).contains(&v)) {
        return Err("ray_sun_radius must be in 0deg..45deg".into());
    }
    let ray_exposure = a.f64_or("ray_exposure", 0.)? as f32;
    if !(-24. ..=24.).contains(&ray_exposure) {
        return Err("ray_exposure must be in -24..24 stops".into());
    }
    if (ray_samples.is_some()
        || landscape.is_some()
        || has_volume
        || ray_sun_radius.is_some()
        || a.get("ray_exposure").is_some()
        || ray_light.is_some()
        || ray_sky.is_some()
        || ray_sun.is_some()
        || ray_haze.is_some()
        || ray_bounces.is_some())
        && renderer != ika::core_3d::asset::SceneRendererMode::RayTracing
    {
        return Err("ray lighting and sampling options require the ray_tracing renderer".into());
    }
    let scene = Scene {
        ray_bounces: ray_bounces.or_else(|| landscape.as_ref().map(|_| 0)),
        landscape,
        ray_samples,
        ray_light,
        ray_sky,
        ray_sun,
        ray_haze,
        camera,
        ray_exposure,
        ray_sun_radius,
        ray_volume,
        ray_grid,
        ray_scatter,
        depth: Scene::depth(a.f64_or("depth", Scene::full_depth())?)?,
        renderer,
        series: a
            .get("children")
            .or_else(|| a.get("series"))
            .map(|series| Scene::read_series(series, context.limits.max_elements, renderer))
            .transpose()?
            .unwrap_or_default(),
        limit: context.limits.max_elements,
    };
    native::projected_element(args, &context, Plot::Scene(Box::new(scene)), [360., 290.])
}

pub(crate) fn retained_property(name: &str, field: &str) -> Option<Property> {
    match (name, field) {
        ("Scene2D", "camera") => Some(Property::Camera2D),
        ("Attach", "offset") => Some(Property::AttachmentOffset),
        ("Scene3D" | "Plot3D", "camera") => Some(Property::PlotCamera),
        ("Scene3D" | "Plot3D", "ray_light") => Some(Property::PlotRayLight),
        ("Scene3D" | "Plot3D", "ray_grid") => Some(Property::PlotDensityGrid),
        ("Scene3D" | "Plot3D", "ray_water") => Some(Property::PlotWater),
        ("Scene3D" | "Plot3D", "ray_history") => Some(Property::PlotHistory),
        ("Scene3D" | "Plot3D", "ray_strand_instances") => Some(Property::PlotStrandInstances),
        ("Scene3D" | "Plot3D", "ray_strand_ids") => Some(Property::PlotStrandIds),
        ("Scene3D" | "Plot3D", "ray_wind") => Some(Property::PlotWind),
        ("Scene3D" | "Plot3D", "depth") => Some(Property::PlotDepth),
        ("Scene3D" | "Plot3D", "series" | "children") => Some(Property::PlotSeries),
        _ => None,
    }
}
