pub mod ray_query;
mod reflection;
mod slang;

pub const LIBRARY_DIR: &str = env!("SHRIMPLY_SLANG_LIBRARY_DIR");
pub const GENERATED_SHADER_MODULES: &str = env!("SHRIMPLY_SLANG_GENERATED_MODULES");
pub const ADW_TOML: &str = env!("SHRIMPLY_ADW_TOML");
pub const SHARED_SHADER_MODULES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../ika/crates/ika-compositing/shaders/modules"
);

pub use reflection::{
    generate_abi, generate_cuda_module, generate_wgpu_module, generate_wgpu_module_with_types,
};
pub use slang::{Artifacts, Compiler, Target, shader_sources};
