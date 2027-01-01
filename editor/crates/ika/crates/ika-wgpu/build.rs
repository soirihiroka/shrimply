#[cfg(feature = "scene")]
mod shader_adapter;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(ika_optix)");
    #[cfg(feature = "scene")]
    {
        optix();
        compile();
    }
}

#[cfg(feature = "scene")]
fn optix() {
    use std::{env, path::PathBuf};
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("linux")
        || env::var_os("HOST") != env::var_os("TARGET")
    {
        return;
    }
    println!("cargo:rerun-if-env-changed=CUDA_HOME");
    let cuda = PathBuf::from(env::var_os("CUDA_HOME").unwrap_or_else(|| "/usr/local/cuda".into()))
        .join("include");
    let sdk = PathBuf::from("../../../../../external/optix-dev/include");
    if !cuda.join("cuda.h").is_file() || !sdk.join("optix.h").is_file() {
        return;
    }
    println!("cargo:rerun-if-changed=src/optix.cpp");
    println!("cargo:rerun-if-changed={}", cuda.join("cuda.h").display());
    println!("cargo:rerun-if-changed={}", sdk.display());
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .include(cuda)
        .include(sdk)
        .file("src/optix.cpp")
        .compile("ika_optix");
    println!("cargo:rustc-link-lib=dl");
    println!("cargo:rustc-cfg=ika_optix");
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
                "atlas_straight",
                "atlas_premul",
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
        (
            "scene_raytrace",
            &[
                "raytrace_main",
                "bed_vertex",
                "bed_fragment",
                "bed_moving",
                "bed_parallel",
                "bed_history",
                "bed_resolve",
            ][..],
            true,
        ),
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
                let hw = shrimply_slang_build::ray_query::lower_hw_ray_query_wgsl(&sw, true);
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
    compiler.compile_as(
        &shaders.join("mesh_geometry.slang"),
        "mesh_noise",
        Target::Wgsl,
        &["mesh_noise"],
    );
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
