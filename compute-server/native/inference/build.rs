use cudarc::nvrtc::{CompileOptions, compile_ptx_with_opts};
use shrimply_slang_build::{Compiler, Target, generate_cuda_module};
use std::{env, fs, path::PathBuf};

fn main() {
    let dir = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let shaders = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("shaders");
    let artifacts = Compiler::new(&shaders, &dir).precise_math().compile(
        &shaders.join("kernels.slang"),
        Target::Cuda,
        &[],
    );
    let reflection = serde_json::from_slice(&artifacts.reflection).unwrap();
    fs::write(
        dir.join("bindings.rs"),
        generate_cuda_module(&reflection, &artifacts.abi),
    )
    .unwrap();

    // Slang's PTX target promotes wave reductions to sm_70. Compile the emitted
    // CUDA with an explicit virtual architecture to retain Maxwell support.
    println!("cargo:rerun-if-env-changed=CUDA_HOME");
    let cuda = env::var("CUDA_HOME").unwrap_or_else(|_| "/usr/local/cuda".into());
    let options = CompileOptions {
        arch: Some(if cfg!(feature = "cuda13") {
            "compute_75"
        } else {
            "compute_52"
        }),
        include_paths: vec![format!("{cuda}/include")],
        options: vec!["--pre-include=cuda_fp16.h".into(), "--std=c++17".into()],
        ..Default::default()
    };
    let source = fs::read_to_string(dir.join(artifacts.filename)).unwrap();
    let ptx = compile_ptx_with_opts(source, options).unwrap();
    fs::write(dir.join("kernels.ptx"), ptx.to_src()).unwrap();
}
