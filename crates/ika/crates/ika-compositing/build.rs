fn main() {
    #[cfg(feature = "gpu")]
    compile();
    #[cfg(feature = "native")]
    compile_native();
}

#[cfg(feature = "native")]
fn compile_native() {
    use shrimply_slang_build::{Compiler, Target, generate_abi};
    use std::path::PathBuf;
    let shaders = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("shaders");
    let output = PathBuf::from(std::env::var_os("OUT_DIR").expect("Ika shader output"));
    let artifacts = Compiler::new(&shaders, &output).compile(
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
fn compile() {
    use shrimply_slang_build::{Compiler, Target, generate_webgpu};
    use std::path::PathBuf;
    let shaders = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("shaders");
    let output = PathBuf::from(std::env::var_os("OUT_DIR").expect("Ika shader output"));
    let artifacts = Compiler::new(&shaders, &output).compile(
        &shaders.join("composite.slang"),
        Target::Wgsl,
        &[
            "full_screen",
            "straight_alpha",
            "buffer_rgba",
            "pack_straight_rgba",
            "composite_aligned",
            "apply_pixel_effect",
        ],
    );
    std::fs::write(
        output.join("bindings.rs"),
        generate_webgpu(&artifacts.abi, &artifacts.reflection),
    )
    .expect("write Ika compositing bindings");
}
