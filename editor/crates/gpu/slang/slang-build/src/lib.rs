mod reflection;
mod slang;
mod spirv;

pub const LIBRARY_DIR: &str = env!("SHRIMPLY_SLANG_LIBRARY_DIR");
pub const SHARED_SHADER_MODULES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../ika/crates/ika-compositing/shaders/modules"
);

pub use reflection::{
    generate_abi, generate_metal_module, generate_module, generate_webgpu, generate_wgpu_module,
};
pub use slang::{Artifacts, Compiler, Target, shader_sources};
pub use spirv::order_declarations;
