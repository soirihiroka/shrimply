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
        ("waveform", &["waveform"][..], true),
        ("audio_scope", &["analyze_audio", "draw_audio"][..], true),
        ("backdrop_blur", &["vertex", "fragment"][..], true),
        ("material_glass", material_entries, false),
        ("material_shadow", material_entries, false),
        ("material_waveform", material_entries, false),
        ("material_hatches", material_entries, false),
        ("material_marble", material_entries, false),
        ("material_paper", material_entries, false),
        ("material_eggshell", material_entries, false),
        ("material_ripple", material_entries, false),
        ("material_stretch", material_entries, false),
        ("material_layer", material_entries, true),
        ("custom_surface", material_entries, false),
    ] {
        let artifacts = compiler.compile(
            &shaders.join(format!("{module}.slang")),
            Target::Wgsl,
            entries,
        );
        if emit_bindings {
            modules.push_str(&generate_wgpu_module(
                module,
                &artifacts.filename,
                &artifacts.abi,
                &artifacts.reflection,
            ));
        }
        if let Some(name) = module.strip_prefix("material_") {
            builtins.push((name.to_ascii_uppercase(), artifacts.filename));
        }
    }
    modules.push_str("pub mod builtin_materials {\n");
    for (name, file) in &builtins {
        modules.push_str(&format!(
            "    pub const {name}: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/{file}\"));\n"
        ));
    }
    let list = builtins
        .iter()
        .map(|(n, _)| n.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    modules.push_str(&format!(
        "    pub const ALL: [&str; {}] = [{list}];\n}}\n",
        builtins.len()
    ));
    std::fs::write(output.join("shaders.rs"), modules).expect("write Ika shader bindings");
    shader_adapter::write(&output);
    shader_adapter::write_mesh(&output);
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        for name in ["geometry", "waveform"] {
            shader_adapter::write_external(&output, name);
        }
    }
}
