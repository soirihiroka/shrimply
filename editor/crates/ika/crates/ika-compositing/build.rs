fn main() {
    #[cfg(any(feature = "gpu", feature = "native"))]
    {
        use std::path::PathBuf;
        let shaders = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("shaders");
        let output = PathBuf::from(std::env::var_os("OUT_DIR").expect("Ika shader output"));
        let compiler = shrimply_slang_build::Compiler::new(&shaders, &output);
        #[cfg(feature = "gpu")]
        compile_webgpu(&compiler, &shaders, &output);
        #[cfg(feature = "native")]
        compile_native(&compiler, &shaders, &output);
    }
}

#[cfg(feature = "native")]
fn compile_native(
    compiler: &shrimply_slang_build::Compiler,
    shaders: &std::path::Path,
    output: &std::path::Path,
) {
    use shrimply_slang_build::{Target, generate_abi};
    let artifacts = compiler.compile(
        &shaders.join("reflection.slang"),
        Target::Host,
        &["reflect_abi"],
    );
    let reflection = serde_json::from_slice(&artifacts.reflection)
        .expect("parse Ika compositor host reflection");
    std::fs::write(
        output.join("abi.rs"),
        generate_abi(&reflection, &artifacts.abi),
    )
    .expect("write Ika compositor host ABI");
}

#[cfg(feature = "gpu")]
fn compile_webgpu(
    compiler: &shrimply_slang_build::Compiler,
    shaders: &std::path::Path,
    output: &std::path::Path,
) {
    use shrimply_slang_build::{Target, generate_wgpu_module};
    let artifacts = compiler.compile(
        &shaders.join("composite.slang"),
        Target::Wgsl,
        &[
            "full_screen",
            "straight_alpha",
            "buffer_rgba",
            "pack_straight_rgba",
            "composite_aligned",
            "apply_pixel_effect",
            "apply_color_grading",
        ],
    );
    std::fs::write(
        output.join("bindings.rs"),
        generate_wgpu_module(
            "composite",
            &artifacts.filename,
            &artifacts.abi,
            &artifacts.reflection,
        ),
    )
    .expect("write Ika compositing bindings");
}
