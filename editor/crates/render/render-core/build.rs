#[cfg(feature = "background")]
use std::{env, fs, path::PathBuf};

#[cfg(feature = "background")]
use serde_json::Value;

fn main() {
    #[cfg(feature = "background")]
    compile_shaders();
}

#[cfg(feature = "background")]
fn compile_shaders() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-changed=../../gpu/slang/slang-build/compiler.cpp");

    let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let shader_directory = manifest.join("shaders");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let compiler = shrimply_slang_build::Compiler::new(&shader_directory, &output);
    let background = compiler.compile(
        &shader_directory.join("background_spirv.slang"),
        shrimply_slang_build::Target::Spirv,
        &["main"],
    );
    let reflection: Value =
        serde_json::from_slice(&background.reflection).expect("parse shared background reflection");
    let mut bindings = shrimply_slang_build::generate_module(
        "background_spirv",
        &background.filename,
        &reflection,
        &background.abi,
    );
    bindings.push_str("pub fn background_arguments<E>(uniforms: &background_spirv::BackgroundUniforms, mut field: impl FnMut(&str, &[u8]) -> Result<(), E>) -> Result<(), E> {\n");
    fn uniform_type(reflection: &Value) -> &Value {
        let uniforms = reflection["parameters"]
            .as_array()
            .expect("background parameters")
            .iter()
            .find(|parameter| parameter["name"] == "uniforms")
            .expect("background uniforms");
        &uniforms["type"]["elementType"]
    }
    let enum_fields = std::str::from_utf8(&background.abi)
        .expect("background ABI is UTF-8")
        .lines()
        .filter_map(|line| {
            let mut columns = line.split('\t');
            (columns.next()? == "enum-field").then(|| {
                (
                    columns.next().expect("enum struct"),
                    columns.next().expect("enum field"),
                )
            })
        })
        .collect::<std::collections::HashSet<_>>();
    background_fields(
        &mut bindings,
        uniform_type(&reflection),
        "uniforms",
        &enum_fields,
        None,
    );
    bindings.push_str("Ok(())\n}\n");
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32") {
        let shader = compiler.compile(
            &shader_directory.join("background_webgpu.slang"),
            shrimply_slang_build::Target::Wgsl,
            &["generate_background"],
        );
        let reflection: Value =
            serde_json::from_slice(&shader.reflection).expect("WebGPU background reflection");
        bindings.push_str("pub mod background_webgpu {\n");
        bindings.push_str(&shrimply_slang_build::generate_webgpu(
            &shader.abi,
            &shader.reflection,
        ));
        bindings.push_str(r#"pub const SOURCE: &str = include_str!(concat!(env!("OUT_DIR"), "/background_webgpu.wgsl"));
pub fn pack(uniforms: &super::background_spirv::BackgroundUniforms) -> [u8; UNIFORMS_SIZE] {
let mut bytes = [0; UNIFORMS_SIZE];
"#);
        background_fields(
            &mut bindings,
            uniform_type(&reflection),
            "uniforms",
            &enum_fields,
            Some(0),
        );
        bindings.push_str("bytes } }\n");
    }
    fs::write(output.join("background.rs"), bindings).expect("write shared background ABI");
}

// Emit typed leaf values. Metal repacks these names using its own reflected
// offsets; Vulkan keeps the original reflected constant-buffer representation.
#[cfg(feature = "background")]
fn background_fields(
    output: &mut String,
    ty: &Value,
    prefix: &str,
    enum_fields: &std::collections::HashSet<(&str, &str)>,
    web_offset: Option<u64>,
) {
    use std::fmt::Write;
    for field in ty["fields"].as_array().expect("background struct fields") {
        let field_name = field["name"].as_str().expect("field name");
        let name = format!("{prefix}.{field_name}");
        let field_type = &field["type"];
        let offset = web_offset
            .map(|base| base + field["binding"]["offset"].as_u64().expect("uniform offset"));
        let bytes = match field_type["kind"].as_str().expect("field kind") {
            "struct" => {
                background_fields(output, field_type, &name, enum_fields, offset);
                continue;
            }
            "scalar" => {
                let rust_type = match field_type["scalarType"].as_str().expect("scalar type") {
                    "float32" => "f32",
                    "uint32" => "u32",
                    kind => panic!("unsupported background scalar {kind}"),
                };
                if enum_fields.contains(&(ty["name"].as_str().expect("struct name"), field_name)) {
                    format!("&({name} as {rust_type}).to_ne_bytes()")
                } else {
                    format!("&{name}.to_ne_bytes()")
                }
            }
            "vector" => {
                assert_eq!(field_type["elementType"]["scalarType"], "float32");
                format!("{name}.map(f32::to_ne_bytes).as_flattened()")
            }
            kind => panic!("unsupported background field {kind}"),
        };
        if let Some(start) = offset {
            let end = start + field["binding"]["size"].as_u64().expect("uniform size");
            writeln!(output, "bytes[{start}..{end}].copy_from_slice({bytes});").unwrap();
        } else {
            writeln!(output, "field({name:?}, {bytes})?;").unwrap();
        }
    }
}
