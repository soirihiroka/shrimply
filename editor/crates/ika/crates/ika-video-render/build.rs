#[cfg(not(any(target_os = "linux", windows)))]
fn main() {}

#[cfg(any(target_os = "linux", windows))]
fn main() {
    desktop::run();
}

#[cfg(any(target_os = "linux", windows))]
mod desktop {
    use serde_json::Value;
    use shrimply_slang_build::{Compiler, Target, generate_webgpu, order_declarations};
    use std::{
        collections::{BTreeMap, HashSet},
        env,
        ffi::OsStr,
        fmt::Write,
        fs,
        path::{Path, PathBuf},
        process::Command,
    };

    const TARGETS: &[(bool, Target, &str, &str)] = &[
        (false, Target::Vulkan, "MODULES", ""),
        (true, Target::VulkanPortable, "PORTABLE_MODULES", "_portable"),
        (true, Target::VulkanWordStorage, "WORD_STORAGE_MODULES", "_word_storage"),
    ];

    const SPIRV_OPT_PASSES: &[&str] = &[
        "--scalar-block-layout", "--fold-spec-const-op-composite", "--eliminate-dead-branches",
        "--eliminate-dead-code-aggressive", "--eliminate-dead-functions", "--eliminate-local-single-block",
        "--eliminate-local-single-store", "--scalar-replacement=100", "--convert-local-access-chains",
        "--eliminate-local-single-block", "--eliminate-local-single-store", "--ssa-rewrite", "--ccp",
        "--simplify-instructions", "--eliminate-dead-branches", "--eliminate-dead-code-aggressive",
        "--eliminate-dead-functions", "--merge-return", "--merge-blocks", "--cfg-cleanup",
        "--simplify-instructions", "--eliminate-dead-code-aggressive",
    ];

    fn parse_json(bytes: &[u8], label: &str) -> Value {
        serde_json::from_slice(bytes).expect(label)
    }

    fn emit_module_header(out: &mut String, code: &str) {
        writeln!(out, "Module {{ code: include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{code}\")), kernels: &[").unwrap();
    }

    fn emit_struct_assertions(out: &mut String, rust_type: &str, label: &str, param: &Value, align_stride: bool) {
        for field in param["type"]["fields"].as_array().expect("ABI fields") {
            let name = field["name"].as_str().expect("field name");
            let offset = field["binding"]["offset"].as_u64().expect("field offset");
            writeln!(out, "assert!(std::mem::offset_of!({rust_type}, {name}) == {offset}, \"{label}: {name}\");").unwrap();
        }
        let size = param["binding"]["size"].as_u64().expect("struct size");
        if align_stride {
            writeln!(
                out,
                "assert!(std::mem::size_of::<{rust_type}>() == {size}usize.next_multiple_of(std::mem::align_of::<{rust_type}>()), \"{label} stride\");"
            )
            .unwrap();
        } else {
            writeln!(out, "assert!(std::mem::size_of::<{rust_type}>() == {size}, \"{label} size\");").unwrap();
        }
    }

    pub(super) fn run() {
        println!("cargo:rustc-check-cfg=cfg(ffmpeg_vulkan_queue_flags)");
        if matches!(env::var("CARGO_CFG_TARGET_OS").as_deref(), Ok("linux" | "windows")) {
            let avutil = pkg_config::Config::new()
                .cargo_metadata(false)
                .probe("libavutil")
                .expect("FFmpeg libavutil development files");
            let major: u32 = avutil.version.split('.').next().unwrap().parse().expect("libavutil major");
            if major >= 61 {
                println!("cargo:rustc-cfg=ffmpeg_vulkan_queue_flags");
            }
        }
        if env::var_os("CARGO_FEATURE_RENDERER").is_none() {
            return;
        }
        println!("cargo:rerun-if-env-changed=SPIRV_OPT");
        println!("cargo:rerun-if-env-changed=SPIRV_VAL");
        println!("cargo:rerun-if-changed=../../../../../vendor/vision/shaders");

        let crates = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let output = PathBuf::from(env::var_os("OUT_DIR").expect("Vulkan shader output"));
        compile_present_shaders(&output);

        let core_dir = crates.join("render/render-core/shaders");
        let core_compiler = Compiler::new(&core_dir, &output);
        let precise = Compiler::new(&core_dir, &output).precise_math();
        let obj_dir = crates.join("media/visual/3d/render-3d-core/shaders");
        let obj_compiler = Compiler::new(&obj_dir, &output);

        let mut generated = String::new();
        let mut object_abi = None;
        for &(portable, target, table, suffix) in TARGETS {
            writeln!(generated, "static {table}: &[Module] = &[").unwrap();
            compile_core(&mut generated, &core_dir, &output, &core_compiler, &precise, portable, target, suffix);
            compile_objects(&mut generated, &obj_dir, &output, &obj_compiler, portable, target, suffix, &mut object_abi);
            generated.push_str("];\n");
        }
        emit_compositing_abi(&mut generated, &crates.join("ika/crates/ika-compositing/shaders"), &output);
        fs::write(output.join("kernels.rs"), generated).expect("write Vulkan kernel layouts");
    }

    #[allow(clippy::too_many_arguments)]
    fn compile_core(
        out: &mut String,
        dir: &Path,
        output: &Path,
        compiler: &Compiler,
        precise: &Compiler,
        portable: bool,
        target: Target,
        suffix: &str,
    ) {
        let mut names = HashSet::new();
        for module in include_str!("../../../render/render-core/shaders/kernels.txt")
            .lines()
            .chain(["video", "denoise"])
            .chain(env::var_os("CARGO_FEATURE_ANDROID_MEDIA").map(|_| "sample_image"))
        {
            let active = if module == "tracking" { precise } else { compiler };
            let artifacts = active.compile_as(&dir.join(format!("{module}.slang")), &format!("{module}{suffix}"), target, &[]);
            let reflection = parse_json(&artifacts.reflection, "Slang Vulkan reflection");
            let entries = reflection["entryPoints"].as_array().expect("compute entries");
            for buffered in [false, true] {
                let selected: Vec<_> = entries
                    .iter()
                    .filter(|e| {
                        (matches!(e["name"].as_str(), Some("convolution" | "render_background" | "color_grading"))
                            || (portable && e["name"] == "composite_layered_image_layer"))
                            == buffered
                    })
                    .collect();
                if selected.is_empty() {
                    continue;
                }
                let wrapper;
                let code = if buffered {
                    wrapper = active.compile_as(&dir.join(format!("{module}_vulkan.slang")), &format!("{module}_vulkan{suffix}"), target, &[]);
                    &wrapper.filename
                } else if portable && module == "preview" {
                    let list: Vec<_> = selected.iter().map(|e| e["name"].as_str().unwrap()).collect();
                    wrapper = active.compile_as(&dir.join(format!("{module}.slang")), &format!("{module}{suffix}_entries"), target, &list);
                    &wrapper.filename
                } else {
                    &artifacts.filename
                };
                let prepared;
                let code = if module == "preview" && matches!(target, Target::VulkanWordStorage) {
                    prepared = prepare_portable_shader(output, code);
                    &prepared
                } else {
                    code
                };
                emit_module_header(out, code);
                for entry in selected {
                    let name = entry["name"].as_str().expect("kernel name");
                    assert!(names.insert(name.to_owned()), "Duplicate Vulkan kernel {name}");
                    let entry_name = if buffered { format!("{name}_vulkan") } else { name.to_string() };
                    let g = entry["threadGroupSize"].as_array().expect("compute group size");
                    writeln!(out, "KernelLayout {{ name: {name:?}, entry: {entry_name:?}, buffered: {buffered}, group: [{}, {}, {}], fields: &[", g[0], g[1], g[2]).unwrap();
                    for param in entry["parameters"].as_array().expect("kernel parameters") {
                        if param["binding"]["kind"] == "uniform" {
                            write_fields(out, param, "", 0);
                        }
                    }
                    out.push_str("] },\n");
                }
                out.push_str("] },\n");
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn compile_objects(
        out: &mut String,
        shaders: &Path,
        output: &Path,
        compiler: &Compiler,
        portable: bool,
        target: Target,
        suffix: &str,
        object_abi: &mut Option<(String, String)>,
    ) {
        const OBJECT_ENTRIES: &[&str] = &[
            "obj_compute", "obj_denoise_composite_compute", "obj_outline_distance_compute",
            "obj_outline_compute", "reflect_software",
        ];
        let word_storage = matches!(target, Target::VulkanWordStorage);
        let select: &[&str] = if word_storage { &[] } else if portable { &["reflect_software"] } else { OBJECT_ENTRIES };
        let objects = compiler.compile_as(&shaders.join("obj_software.slang"), &format!("obj_software{suffix}"), target, select);
        let reflection = parse_json(&objects.reflection, "Software OBJ reflection");
        let entries: Vec<_> = if word_storage {
            reflection["entryPoints"].as_array().expect("wavefront entrypoints").iter()
                .filter_map(|e| e["name"].as_str())
                .filter(|n| !n.starts_with("reflect_") && !matches!(*n, "obj_compute" | "obj_composite_upload_compute"))
                .collect()
        } else {
            OBJECT_ENTRIES[..OBJECT_ENTRIES.len() - 1].to_vec()
        };
        let entry_modules: Vec<_> = if portable {
            entries.iter().map(|e| compiler.compile_as(&shaders.join("obj_software.slang"), &format!("{e}{suffix}"), target, &[e])).collect()
        } else {
            Vec::new()
        };
        let features = enum_values(&objects.abi, "SoftwareObjectFeature");
        let mut options = String::new();
        for (c, v) in [("TRANSPORT", "Transport"), ("GROUNDS", "Grounds"), ("GROUND_REFLECTIONS", "GroundReflections")] {
            writeln!(options, "const {c}: u32 = {};", features[v]).unwrap();
        }
        fs::write(output.join("software_options.rs"), options).expect("write reflected software options");
        if word_storage {
            let scratch = reflection["entryPoints"].as_array().unwrap().iter()
                .find(|e| e["name"] == "reflect_wavefront").expect("wavefront scratch ABI");
            let mut sizes = String::new();
            for p in scratch["parameters"].as_array().unwrap() {
                let c = match p["name"].as_str().unwrap() {
                    "work" => "TRANSPORT_BYTES",
                    "sample" => "SAMPLE_BYTES",
                    "accumulation" => "ACCUMULATION_BYTES",
                    _ => panic!("unknown wavefront scratch"),
                };
                let size = p["binding"]["size"].as_u64().expect("scratch size");
                assert!(size > 0 && size.is_multiple_of(4), "word scratch layout");
                writeln!(sizes, "const {c}: usize = {size};").unwrap();
            }
            fs::write(output.join("software_scratch.rs"), sizes).expect("write reflected scratch sizes");
        }
        for module in if portable { entry_modules.as_slice() } else { std::slice::from_ref(&objects) } {
            let mod_ref = parse_json(&module.reflection, "Software OBJ entry reflection");
            let code = if word_storage { prepare_portable_shader(output, &module.filename) } else { module.filename.clone() };
            emit_module_header(out, &code);
            for entry in mod_ref["entryPoints"].as_array().expect("Software OBJ entries") {
                let name = entry["name"].as_str().expect("Software OBJ entry name");
                if name == "reflect_software" {
                    continue;
                }
                let g = entry["threadGroupSize"].as_array().expect("Software OBJ group size");
                writeln!(
                    out,
                    "KernelLayout {{ name: {name:?}, entry: {name:?}, buffered: false, group: [{}, {}, {}], fields: &[Field {{ name: \"data\", offset: 0, size: 8, boolean: false, unsigned: false }}] }},",
                    g[0], g[1], g[2]
                )
                .unwrap();
            }
            out.push_str("] },\n");
        }
        let reflected = reflection["entryPoints"].as_array().unwrap().iter()
            .find(|e| e["name"] == "reflect_software").expect("Software ABI entry");
        let mut assertions = String::from("const _: () = {\n");
        let mut uniform_packing = String::new();
        for param in reflected["parameters"].as_array().expect("Software ABI parameters") {
            let name = param["type"]["name"].as_str().expect("Software ABI struct name");
            if name == "SoftwareObjectOptions" {
                continue;
            }
            if name == "SceneUniforms" {
                let size = param["binding"]["size"].as_u64().expect("Scalar scene uniform size");
                uniform_packing = format!(
                    "fn pack_scene_uniforms(value: &shrimply_render_3d_core::obj::SceneUniforms) -> Vec<u8> {{\nlet mut output = vec![0; {size}];\n"
                );
                pack_fields(&mut uniform_packing, &param["type"], "value", "0", size);
                uniform_packing.push_str("output\n}\n");
                continue;
            }
            let rust_type = if name == "MeshInstance" { "shrimply_render_3d_core::obj::MeshInstance" } else { name };
            emit_struct_assertions(&mut assertions, rust_type, &format!("Software OBJ ABI: {name}"), param, false);
        }
        assertions.push_str("};\n");
        if let Some(reference) = object_abi.as_ref() {
            assert_eq!(reference, &(assertions, uniform_packing), "Portable Vulkan must preserve uploaded OBJ structure layouts");
        } else {
            fs::write(output.join("software_abi.rs"), &assertions).expect("write Software OBJ ABI checks");
            fs::write(output.join("software_uniforms.rs"), &uniform_packing).expect("write scalar scene packing");
            *object_abi = Some((assertions, uniform_packing));
        }
    }

    fn emit_compositing_abi(out: &mut String, abi_dir: &Path, output: &Path) {
        let compiler = Compiler::new(abi_dir, output);
        let mut reference_abi = None;
        for &(_, target, _, suffix) in TARGETS {
            let abi = compiler.compile_as(&abi_dir.join("reflection.slang"), &format!("reflection{suffix}"), target, &["reflect_abi"]);
            let reflected = parse_json(&abi.reflection, "Vulkan ABI reflection");
            let word_storage = matches!(target, Target::VulkanWordStorage);
            if let Some(reference) = &reference_abi {
                assert_eq!(
                    reflected_abi(reference, word_storage),
                    reflected_abi(&reflected, word_storage),
                    "Portable Vulkan must preserve uploaded structure layouts"
                );
            } else {
                reference_abi = Some(reflected.clone());
            }
            let layer = reflected["entryPoints"][0]["parameters"].as_array().expect("ABI parameters").iter()
                .find(|p| p["type"]["name"] == "Nv12LayerParams").expect("Vulkan layer ABI");
            out.push_str("const _: () = {\n");
            emit_struct_assertions(out, "shrimply_render_core::Nv12LayerParams", "Vulkan layer ABI mismatch", layer, true);
            if word_storage {
                for (field, byte) in [("sample_method", 1), ("address_mode", 2), ("kind", 3)] {
                    writeln!(
                        out,
                        "assert!(std::mem::offset_of!(shrimply_render_core::Nv12LayerParams, {field}) == std::mem::offset_of!(shrimply_render_core::Nv12LayerParams, blend_mode) + {byte}, \"Packed Vulkan layer byte offset\");"
                    )
                    .unwrap();
                }
            }
            out.push_str("};\n");
        }
    }

    fn reflected_abi(reflection: &Value, word_storage: bool) -> Value {
        Value::Array(
            reflection["entryPoints"][0]["parameters"].as_array().expect("ABI parameters").iter().map(|p| {
                let ty = p["type"]["name"].as_str().unwrap_or_default();
                let mut binding = p["binding"].clone();
                if word_storage && ty == "LayerCompositeParams" {
                    binding["size"] = binding["size"].as_u64().expect("composite size").next_multiple_of(8).into();
                }
                let fields = p["type"]["fields"].as_array().map(|fields| {
                    fields.iter().filter_map(|field| {
                        let name = field["name"].as_str().expect("ABI field name");
                        if word_storage && ty == "Nv12LayerParams" && matches!(name, "sample_method" | "address_mode" | "kind") {
                            return None;
                        }
                        let mut b = field["binding"].clone();
                        if word_storage && ((ty == "Nv12LayerParams" && name == "blend_mode") || (ty == "LayerCompositeParams" && name == "mode")) {
                            b["size"] = 4.into();
                        }
                        Some(serde_json::json!([field["name"], b]))
                    }).collect::<Vec<_>>()
                });
                serde_json::json!([p["name"], binding, fields])
            }).collect(),
        )
    }

    fn write_fields(output: &mut String, parameter: &Value, prefix: &str, base: u64) {
        let b = &parameter["binding"];
        let name = format!("{prefix}{}", parameter["name"].as_str().expect("parameter name"));
        let offset = base + b["offset"].as_u64().expect("uniform offset");
        let size = b["size"].as_u64().expect("uniform size");
        let boolean = parameter["type"]["scalarType"] == "bool";
        let unsigned = parameter["type"]["scalarType"] == "uint32";
        writeln!(output, "Field {{ name: {name:?}, offset: {offset}, size: {size}, boolean: {boolean}, unsigned: {unsigned} }},").unwrap();
        if let Some(fields) = parameter["type"]["fields"].as_array() {
            for field in fields {
                write_fields(output, field, &format!("{name}."), offset);
            }
        }
    }

    fn pack_fields(output: &mut String, ty: &Value, expr: &str, offset: &str, size: u64) {
        match ty["kind"].as_str().expect("reflected uniform type") {
            "struct" => {
                for field in ty["fields"].as_array().expect("uniform struct fields") {
                    let name = field["name"].as_str().unwrap();
                    let fo = field["binding"]["offset"].as_u64().unwrap();
                    let next_offset = offset.parse::<u64>().map_or_else(
                        |_| if fo == 0 { offset.to_owned() } else { format!("({offset} + {fo})") },
                        |base| (base + fo).to_string(),
                    );
                    pack_fields(output, &field["type"], &format!("{expr}.{name}"), &next_offset, field["binding"]["size"].as_u64().unwrap());
                }
            }
            "array" => {
                let count = ty["elementCount"].as_u64().expect("uniform array count");
                let var = format!("index_{}", expr.matches('.').count());
                writeln!(output, "for {var} in 0..{count} {{").unwrap();
                pack_fields(output, &ty["elementType"], &format!("{expr}[{var}]"), &format!("({offset} + {var} * {})", size / count), size / count);
                output.push_str("}\n");
            }
            _ => {
                let end = offset.parse::<u64>().map_or_else(|_| format!("{offset} + {size}"), |base| (base + size).to_string());
                writeln!(output, "output[{offset}..{end}].copy_from_slice(bytes(std::slice::from_ref(&{expr})));").unwrap();
            }
        }
    }

    fn enum_values(abi: &[u8], name: &str) -> BTreeMap<String, u32> {
        std::str::from_utf8(abi).expect("shader ABI is UTF-8").lines().filter_map(|line| {
            match line.split('\t').collect::<Vec<_>>().as_slice() {
                ["enum", ty, "uint32", variant, value] if *ty == name => Some(((*variant).to_owned(), value.parse().expect("unsigned shader option"))),
                _ => None,
            }
        }).collect()
    }

    fn run_spirv_tool(env_var: &str, default: &str, args: &[&OsStr], source: &str) {
        let tool = env::var_os(env_var).unwrap_or_else(|| default.into());
        let status = Command::new(tool).args(args).status().unwrap_or_else(|_| {
            panic!("Portable Vulkan shaders require SPIRV-Tools; install {default} or set {env_var}")
        });
        assert!(status.success(), "{default} failed for {source}: {status}");
    }

    fn prepare_portable_shader(output: &Path, source: &str) -> String {
        if env::var_os("CARGO_CFG_TARGET_OS").as_deref() == Some(OsStr::new("windows")) {
            return source.to_owned();
        }
        let filename = format!("{}_prepared.spv", source.strip_suffix(".spv").expect("SPIR-V artifact"));
        let destination = output.join(&filename);
        let temporary = destination.with_extension("tmp.spv");
        let input = output.join(source);
        let mut opt_args: Vec<&OsStr> = SPIRV_OPT_PASSES.iter().map(OsStr::new).collect();
        opt_args.extend([input.as_os_str(), OsStr::new("-o"), temporary.as_os_str()]);
        run_spirv_tool("SPIRV_OPT", "spirv-opt", &opt_args, source);
        let code = fs::read(&temporary).expect("read optimized Vulkan shader");
        fs::write(&temporary, order_declarations(&code)).expect("order Vulkan shader declarations");
        run_spirv_tool(
            "SPIRV_VAL", "spirv-val",
            &[OsStr::new("--target-env"), OsStr::new("vulkan1.1"), OsStr::new("--scalar-block-layout"), temporary.as_os_str()],
            source,
        );
        fs::rename(&temporary, &destination).expect("install validated Vulkan shader");
        filename
    }

    fn compile_present_shaders(output: &Path) {
        let shaders = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("shaders");
        let compiler = Compiler::new(&shaders, output);
        if env::var_os("CARGO_FEATURE_PREVIEW").is_some() {
            let mips = compiler.compile(&shaders.join("video_mips.slang"), Target::Wgsl, &["vertex", "fragment", "premultiply"]);
            fs::write(output.join("video_mips_bindings.rs"), generate_webgpu(&mips.abi, &mips.reflection))
                .expect("write Ika video mip bindings");
        }
        let artifacts = compiler.compile(&shaders.join("present.slang"), Target::VulkanWordStorage, &["vertex", "fragment"]);
        let reflection = parse_json(&artifacts.reflection, "Slang presentation reflection");
        let fields = reflection["parameters"].as_array().expect("presentation parameters").iter()
            .find(|p| p["name"] == "placement").expect("presentation placement")["type"]["elementType"]["fields"]
            .as_array().expect("presentation placement fields");
        for (name, offset, size) in [("rect", 0, 16), ("viewport", 16, 8), ("rotation", 24, 4), ("premultiplied", 28, 4)] {
            let field = fields.iter().find(|f| f["name"] == name).unwrap_or_else(|| panic!("missing presentation field {name}"));
            assert_eq!(field["binding"]["offset"].as_u64().unwrap_or_default(), offset);
            assert_eq!(field["binding"]["size"].as_u64(), Some(size));
        }
    }
}
