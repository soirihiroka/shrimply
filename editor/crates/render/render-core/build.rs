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
    #[cfg(feature = "webgpu")]
    compile_effects(&compiler, &shader_dir, &output);
    fs::write(output.join("background.rs"), bindings).expect("write shared background WGSL ABI");
}

// Native dispatch arguments are tightly packed. WGSL uniforms pad nested
// structs, vectors and arrays, so reflect the destination of each word.
#[cfg(feature = "webgpu")]
fn compile_effects(
    compiler: &shrimply_slang_build::Compiler,
    shaders: &std::path::Path,
    output: &std::path::Path,
) {
    use std::fmt::Write;
    let mut code = String::new();
    let mut modules = Vec::new();
    for module in [
        "modifiers",
        "modifiers_blur",
        "modifiers_geometry",
        "optics",
        "modifiers_matte",
        "spatial",
    ] {
        let shader = compiler.compile(
            &shaders.join(format!("{module}.slang")),
            shrimply_slang_build::Target::Wgsl,
            &[],
        );
        code.push_str(&shrimply_slang_build::generate_wgpu_module_with_types(
            module,
            &shader.filename,
            &shader.abi,
            &shader.reflection,
            (module != "modifiers").then_some("modifiers"),
        ));
        modules.push(module);
    }
    code.push_str("const MODULES: &[(&str, &[modifiers::KernelSpec])] = &[");
    for module in modules {
        writeln!(code, "({module}::WGSL, {module}::KERNELS),").unwrap();
    }
    code.push_str("];");
    std::fs::write(output.join("kernels.rs"), code).unwrap();
}
