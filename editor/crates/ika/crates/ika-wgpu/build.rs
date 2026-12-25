#[cfg(feature = "scene")]
mod shader_adapter;

fn main() {
    #[cfg(feature = "scene")]
    compile();
}

#[cfg(feature = "scene")]
fn compile() {
    use shrimply_slang_build::{Compiler, Target, generate_wgpu_module};
    use std::path::PathBuf;
    let shaders = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("shaders");
    let output = PathBuf::from(std::env::var_os("OUT_DIR").expect("Ika shader output"));
    let compiler = Compiler::new(&shaders, &output);
    println!("cargo:rerun-if-changed=shader_adapter.rs");
    let material_entries = &["vertex", "surface_overlay", "surface_backdrop"][..];
    let mut modules = String::new();
    let mut builtins = Vec::new();
    let wasm = std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32");
    let webgl = wasm && cfg!(feature = "webgl");
    println!("cargo:rustc-check-cfg=cfg(ika_webgl)");
    if webgl {
        println!("cargo:rustc-cfg=ika_webgl");
    }
    let gl_out = output.join("webgl");
    let gl = webgl.then(|| {
        std::fs::create_dir_all(&gl_out).expect("create WebGL shader directory");
        Compiler::new(&shaders, &gl_out).define(c"IKA_WEBGL")
    });
    for (module, entries, emit_bindings) in [
        (
            "geometry",
            &[
                "vertex",
                "fragment",
                "flat_vertex",
                "flat_fragment",
                "spatial_opaque",
                "translucent",
            ][..],
            true,
        ),
        (
            "mesh_geometry",
            &["mesh_vertex", "mesh_opaque", "mesh_translucent"][..],
            false,
        ),
        ("stroke", &["stroke_vertex", "stroke_fragment"][..], true),
        ("transparency", &["vertex", "fragment"][..], true),
        (
            "mipgen",
            &[
                "vertex",
                "resolve_scene",
                "downsample_premul",
                "downsample_straight",
            ][..],
            true,
        ),
        (
            "waveform",
            &[
                "waveform",
                "accumulate_histogram",
                "draw_histogram",
                "accumulate_chroma",
                "draw_vectorscope",
                "draw_cie",
            ][..],
            true,
        ),
        ("audio_scope", &["analyze_audio", "draw_audio"][..], true),
        ("backdrop_blur", &["vertex", "fragment"][..], true),
        ("scene_raytrace", &["raytrace_main"][..], true),
        ("material_glass", material_entries, false),
        ("material_shadow", material_entries, false),
        ("material_waveform", material_entries, false),
        ("material_hatches", material_entries, false),
        ("material_marble", material_entries, false),
        ("material_paper", material_entries, false),
        ("material_eggshell", material_entries, false),
        ("material_ripple", material_entries, false),
        ("material_color_wheel", material_entries, false),
        ("material_wheel_arc", material_entries, false),
        ("material_stretch", material_entries, false),
        ("material_layer", material_entries, true),
        ("custom_surface", material_entries, false),
    ] {
        let source = shaders.join(format!("{module}.slang"));
        let artifacts = compiler.compile(&source, Target::Wgsl, entries);
        let portable = (matches!(module, "geometry" | "stroke") || entries == material_entries)
            && !matches!(module, "material_layer" | "material_waveform");
        if let Some(gl) = &gl
            && portable
        {
            gl.compile(&source, Target::Wgsl, entries);
        }
        if emit_bindings {
            let mut module_src = generate_wgpu_module(
                module,
                &artifacts.filename,
                &artifacts.abi,
                &artifacts.reflection,
            );
            if module == "scene_raytrace" && !wasm {
                let sw = std::fs::read_to_string(output.join(&artifacts.filename))
                    .expect("read scene_raytrace.wgsl");
                let hw = lower_scene_raytrace_hw_wgsl(&sw);
                std::fs::write(output.join("scene_raytrace_hw_rt.wgsl"), hw)
                    .expect("write scene_raytrace_hw_rt.wgsl");
                shrimply_slang_build::ray_query::inject_hw_rt_module_consts(
                    &mut module_src,
                    "scene_raytrace_hw_rt.wgsl",
                    "SCENE_TLAS_BINDING",
                    "BVH_NODES_BINDING",
                );
            }
            modules.push_str(&module_src);
        }
        if let Some(name) = module.strip_prefix("material_") {
            builtins.push((name.to_ascii_uppercase(), artifacts.filename, portable));
        }
    }
    modules.push_str("pub mod builtin_materials {\n");
    for (name, file, _) in &builtins {
        modules.push_str(&format!(
            "    pub static {name}: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/{file}\"));\n"
        ));
    }
    let list = builtins
        .iter()
        .map(|(n, _, _)| format!("&{n}"))
        .collect::<Vec<_>>()
        .join(", ");
    modules.push_str(&format!(
        "    pub const COUNT: usize = {};\n    pub static ALL: [&&str; COUNT] = [{list}];\n}}\n",
        builtins.len()
    ));
    shader_adapter::write(&output);
    shader_adapter::write_mesh(&output);
    if webgl {
        let pixel = compiler.compile(
            &shaders.join("pixel_webgl.slang"),
            Target::Wgsl,
            &["vertex", "fragment"],
        );
        modules.push_str(&generate_wgpu_module(
            "pixel_webgl",
            &pixel.filename,
            &pixel.abi,
            &pixel.reflection,
        ));
        shader_adapter::write_pixel(&output);
        shader_adapter::write(&gl_out);
        modules.push_str("pub const WEBGL_MATERIALS: &[Option<&str>] = &[\n");
        for (_, file, portable) in &builtins {
            if *portable {
                modules.push_str(&format!(
                    "    Some(include_str!(concat!(env!(\"OUT_DIR\"), \"/webgl/{file}\"))),\n"
                ));
            } else {
                modules.push_str("    None,\n");
            }
        }
        modules.push_str("];\n");
    }
    if wasm {
        for name in ["geometry", "waveform"] {
            shader_adapter::write_external(&output, name);
        }
    }
    std::fs::write(output.join("shaders.rs"), modules).expect("write Ika shader bindings");
}

#[cfg(feature = "scene")]
fn lower_scene_raytrace_hw_wgsl(wgsl: &str) -> String {
    use shrimply_slang_build::ray_query::{
        extract_param_names, replace_storage_with_tlas, skip_braced_item,
    };
    let mut out = String::with_capacity(wgsl.len() + 1024);
    out.push_str("enable wgpu_ray_query;\n");
    let lines: Vec<&str> = wgsl.lines().collect();
    let mut i = 0;
    let mut replaced_bvh = false;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.contains("var<storage, read> bvh_nodes_0") {
            out.push_str(&replace_storage_with_tlas(line, "scene_tlas_hw"));
            replaced_bvh = true;
            i += 1;
            continue;
        }
        if trimmed.starts_with("fn trace_scene_hit_") {
            let end = skip_braced_item(&lines, i);
            let params = extract_param_names(line);
            assert_eq!(params.len(), 7, "trace_scene_hit expects 7 parameters");
            let (ro, rd, t_min, t_max, hit_tri, hit_uv, hit_t) = (
                &params[0], &params[1], &params[2], &params[3], &params[4], &params[5], &params[6],
            );
            out.push_str(&format!(
                "{line}\n{{\n    (*{hit_tri}) = 0xFFFFFFFFu;\n    (*{hit_uv}) = vec2<f32>(0.0f);\n    (*{hit_t}) = {t_max};\n    var rq : ray_query;\n    rayQueryInitialize(&rq, scene_tlas_hw, RayDesc(RAY_FLAG_FORCE_OPAQUE | RAY_FLAG_SKIP_AABBS, 0xFFu, {t_min}, {t_max}, {ro}, {rd}));\n    while (rayQueryProceed(&rq)) {{}}\n    let committed = rayQueryGetCommittedIntersection(&rq);\n    if (committed.kind != RAY_QUERY_INTERSECTION_TRIANGLE)\n    {{\n        return false;\n    }}\n    (*{hit_tri}) = committed.primitive_index;\n    (*{hit_uv}) = committed.barycentrics;\n    (*{hit_t}) = committed.t;\n    return true;\n}}\n"
            ));
            i = end;
            continue;
        }
        out.push_str(line);
        out.push('\n');
        i += 1;
    }
    assert!(
        replaced_bvh,
        "failed to locate bvh_nodes_0 in scene_raytrace.wgsl"
    );
    out
}
