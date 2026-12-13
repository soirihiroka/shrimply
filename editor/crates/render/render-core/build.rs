fn main() {
    #[cfg(feature = "background")]
    compile_shaders();
}

#[cfg(feature = "background")]
fn compile_shaders() {
    use std::{env, fs, path::PathBuf};

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-changed=../../gpu/slang/slang-build/compiler.cpp");

    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let shader_dir = manifest.join("shaders");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let compiler = shrimply_slang_build::Compiler::new(&shader_dir, &output);
    let artifacts = compiler.compile(
        &shader_dir.join("background.slang"),
        shrimply_slang_build::Target::Wgsl,
        &["render_background", "generate_background"],
    );
    let bindings = shrimply_slang_build::generate_wgpu_module(
        "background_shader",
        &artifacts.filename,
        &artifacts.abi,
        &artifacts.reflection,
    );
    fs::write(output.join("background.rs"), bindings).expect("write shared background WGSL ABI");
}
