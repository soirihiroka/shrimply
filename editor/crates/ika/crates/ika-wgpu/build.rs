#[cfg(feature = "scene")]
mod shader_adapter;

fn main() {
    #[cfg(feature = "scene")]
    compile();
}

#[cfg(feature = "scene")]
fn compile() {
    use shrimply_slang_build::{Compiler, Target, generate_webgpu};
    use std::path::PathBuf;
    let shaders = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("shaders");
    let output = PathBuf::from(std::env::var_os("OUT_DIR").expect("Ika shader output"));
    let compiler = Compiler::new(&shaders, &output);
    println!("cargo:rerun-if-changed=shader_adapter.rs");
    let material_entries = &["vertex", "surface_overlay", "surface_backdrop"][..];
    for (module, entries) in [
        (
            "geometry",
            &["vertex", "fragment", "spatial_opaque", "translucent"][..],
        ),
        (
            "mesh_geometry",
            &["mesh_vertex", "mesh_opaque", "mesh_translucent"][..],
        ),
        ("stroke", &["stroke_vertex", "stroke_fragment"][..]),
        ("transparency", &["vertex", "fragment"][..]),
        ("waveform", &["waveform"][..]),
        ("audio_scope", &["analyze_audio", "draw_audio"][..]),
        ("backdrop_blur", &["vertex", "fragment"][..]),
        ("material_glass", material_entries),
        ("material_shadow", material_entries),
        ("material_hatches", material_entries),
        ("material_marble", material_entries),
        ("material_paper", material_entries),
        ("material_eggshell", material_entries),
        ("material_ripple", material_entries),
        ("material_layer", material_entries),
        ("custom_surface", material_entries),
    ] {
        let artifacts = compiler.compile(
            &shaders.join(format!("{module}.slang")),
            Target::Wgsl,
            entries,
        );
        if matches!(
            module,
            "geometry"
                | "stroke"
                | "transparency"
                | "waveform"
                | "audio_scope"
                | "backdrop_blur"
                | "material_layer"
        ) {
            std::fs::write(
                output.join(format!("{module}_bindings.rs")),
                generate_webgpu(&artifacts.abi, &artifacts.reflection),
            )
            .expect("write Ika shader bindings");
        }
    }
    shader_adapter::write(&output);
    shader_adapter::write_mesh(&output);
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        for name in ["geometry", "waveform"] {
            shader_adapter::write_external(&output, name);
        }
    }
}
