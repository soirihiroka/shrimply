#[cfg(target_os = "macos")]
fn main() {
    use objc2_foundation::NSString;
    use objc2_metal::{
        MTLCompileOptions, MTLCreateSystemDefaultDevice, MTLDevice, MTLLibrary,
        MTLMathFloatingPointFunctions, MTLMathMode,
    };
    use std::{fmt::Write, path::PathBuf};

    let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../render-core/shaders");
    println!("cargo:rerun-if-changed=../../../../vendor/vision/shaders");
    let output = PathBuf::from(std::env::var_os("OUT_DIR").expect("Metal shader output"));
    let compiler = shrimply_slang_build::Compiler::new(&directory, &output);
    let precise_compiler = shrimply_slang_build::Compiler::new(&directory, &output).precise_math();
    let device = MTLCreateSystemDefaultDevice().expect("Metal compiler device unavailable");
    let mut generated = String::from("static MODULES: &[Module] = &[\n");
    // Compile the shared compositor and Metal video kernels.
    for module in include_str!("../render-core/shaders/kernels.txt")
        .lines()
        .chain(["video_metal"])
    {
        let compiler = if module == "tracking" {
            &precise_compiler
        } else {
            &compiler
        };
        let (artifacts, changed) = cached_artifacts(&directory, &output, module).map_or_else(
            || {
                (
                    compiler.compile(
                        &directory.join(format!("{module}.slang")),
                        shrimply_slang_build::Target::Metal,
                        &[],
                    ),
                    true,
                )
            },
            |artifacts| (artifacts, false),
        );
        let source =
            std::fs::read_to_string(output.join(&artifacts.filename)).expect("read Metal source");
        let library = changed.then(|| {
            let options = (module == "tracking").then(|| {
                let options = MTLCompileOptions::new();
                options.setMathMode(MTLMathMode::Safe);
                options.setMathFloatingPointFunctions(MTLMathFloatingPointFunctions::Precise);
                options
            });
            device
                .newLibraryWithSource_options_error(
                    &NSString::from_str(&source),
                    options.as_deref(),
                )
                .unwrap_or_else(|error| panic!("compile Metal module {module}: {error}"))
        });
        let reflection: serde_json::Value =
            serde_json::from_slice(&artifacts.reflection).expect("Slang Metal reflection");
        let abi = std::str::from_utf8(&artifacts.abi).expect("Slang Metal ABI");
        writeln!(
            generated,
            "Module {{ name: {module:?}, source: include_str!(concat!(env!(\"OUT_DIR\"), \"/{}\")), kernels: &[",
            artifacts.filename
        )
        .unwrap();
        for entry in reflection["entryPoints"]
            .as_array()
            .expect("compute entries")
        {
            assert_eq!(entry["stage"], "compute", "Metal entry must be compute");
            let name = entry["name"].as_str().expect("kernel name");
            if let Some(library) = &library {
                let metal_name = if name == "main" { "main_0" } else { name };
                library
                    .newFunctionWithName(&NSString::from_str(metal_name))
                    .unwrap_or_else(|| panic!("Metal module {module} omitted kernel {name}"));
            }
            let group = entry["threadGroupSize"]
                .as_array()
                .expect("compute group size");
            writeln!(
                generated,
                "KernelLayout {{ name: {name:?}, group: [{}, {}, {}], fields: &[",
                group[0], group[1], group[2]
            )
            .unwrap();
            for parameter in entry["parameters"].as_array().expect("kernel parameters") {
                if parameter["binding"]["kind"] == "uniform" {
                    write_fields(&mut generated, parameter, "", 0);
                }
            }
            generated.push_str("], textures: &[\n");
            for line in abi.lines() {
                let mut fields = line.split('\t');
                if fields.next() == Some("metal-texture") && fields.next() == Some(name) {
                    writeln!(generated, "{:?},", fields.next().expect("texture name")).unwrap();
                }
            }
            generated.push_str("] },\n");
        }
        generated.push_str("] },\n");
    }
    generated.push_str("];\n");
    std::fs::write(output.join("kernels.rs"), generated)
        .expect("write reflected Metal kernel layouts");
}

#[cfg(target_os = "macos")]
fn cached_artifacts(
    directory: &std::path::Path,
    output: &std::path::Path,
    module: &str,
) -> Option<shrimply_slang_build::Artifacts> {
    let mtime = |path: &std::path::Path| path.metadata().ok()?.modified().ok();
    let dir_files = |dir: std::path::PathBuf, keep: fn(&std::path::Path) -> bool| {
        std::fs::read_dir(dir).ok().map(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| keep(p))
                .collect::<Vec<_>>()
        })
    };

    let metal_name = format!("{module}.metal");
    let (code, reflection, abi) = (
        output.join(&metal_name),
        output.join(format!("{module}.metal.reflection.json")),
        output.join(format!("{module}.metal.abi")),
    );
    let generated = [&code, &reflection, &abi]
        .into_iter()
        .map(|p| mtime(p))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .min()?;
    let slang_name = format!("{module}.slang");
    let source = directory.join(&slang_name);
    let source = if source.is_file() {
        source
    } else {
        std::path::Path::new(shrimply_slang_build::SHARED_SHADER_MODULES).join(&slang_name)
    };
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let slang_build = manifest.join("../../gpu/slang/slang-build");
    let mut inputs = vec![
        source,
        manifest.join("build.rs"),
        slang_build.join("compiler.cpp"),
        slang_build.join("build.rs"),
        slang_build.join("src/slang.rs"),
    ];
    if module == "tracking" {
        inputs.push(directory.join("../../../../../vendor/vision/shaders/tracking.slang"));
    }
    for dir in [
        directory.join("modules"),
        std::path::PathBuf::from(shrimply_slang_build::SHARED_SHADER_MODULES),
    ] {
        inputs.extend(dir_files(dir, |p| {
            p.extension().is_some_and(|e| e == "slang")
        })?);
    }
    inputs.extend(dir_files(
        std::path::PathBuf::from(shrimply_slang_build::LIBRARY_DIR),
        |p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("libslang"))
        },
    )?);
    let newest_input = inputs
        .iter()
        .map(|p| mtime(p))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .max()?;
    (generated >= newest_input).then(|| shrimply_slang_build::Artifacts {
        filename: metal_name,
        reflection: std::fs::read(reflection).expect("read cached Metal reflection"),
        abi: std::fs::read(abi).expect("read cached Metal ABI"),
    })
}

#[cfg(target_os = "macos")]
fn write_fields(output: &mut String, parameter: &serde_json::Value, prefix: &str, base: u64) {
    use std::fmt::Write;
    let binding = &parameter["binding"];
    let name = format!(
        "{prefix}{}",
        parameter["name"].as_str().expect("parameter name")
    );
    let offset = base + binding["offset"].as_u64().expect("uniform offset");
    let size = binding["size"].as_u64().expect("uniform size");
    writeln!(
        output,
        "Field {{ name: {name:?}, offset: {offset}, size: {size} }},"
    )
    .unwrap();
    // Metal constant structs may pad vectors differently from CUDA's device ABI.
    // Named nested fields let all backends' callers supply the same values safely.
    if let Some(fields) = parameter["type"]["fields"].as_array() {
        for field in fields {
            write_fields(output, field, &format!("{name}."), offset);
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
