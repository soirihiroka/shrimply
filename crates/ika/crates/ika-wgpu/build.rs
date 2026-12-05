fn main() {
    #[cfg(feature = "scene")]
    compile();
}

#[cfg(feature = "scene")]
fn compile() {
    use shrimply_slang_build::{Compiler, Target};
    use std::path::PathBuf;
    let shaders = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("shaders");
    let output = PathBuf::from(std::env::var_os("OUT_DIR").expect("Ika shader output"));
    let compiler = Compiler::new(&shaders, &output);
    for (module, entries) in [
        (
            "geometry",
            &["vertex", "fragment", "spatial_opaque", "translucent"][..],
        ),
        ("stroke", &["stroke_vertex", "stroke_fragment"][..]),
        ("transparency", &["vertex", "fragment"][..]),
    ] {
        compiler.compile(
            &shaders.join(format!("{module}.slang")),
            Target::Wgsl,
            entries,
        );
    }
}
