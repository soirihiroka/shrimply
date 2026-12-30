//! Keep the user shader ABI stable across Slang's WGSL symbol mangling.
use std::path::Path;

pub fn write(output: &Path) {
    let mut module = read_module(output, "custom_surface");
    let material = find_function(&module, "material");
    let input_type = material.arguments[0].ty;
    let mut input = module.types[input_type].clone();
    input.name = Some("SurfaceInput".into());
    let naga::TypeInner::Struct { members, .. } = &mut input.inner else {
        panic!("Slang surface input must be a struct");
    };
    assert_eq!(members.len(), 4);
    for (member, name) in members.iter_mut().zip(["uv", "local", "bounds", "pixel"]) {
        member.name = Some(name.into());
    }
    module.types.replace(input_type, input);

    preserve_functions(
        &mut module,
        [
            "material",
            "param",
            "backdrop",
            "frosted_backdrop",
            "ika_periodic_coverage",
            "ika_shade_surface",
            "ika_noise_hash",
            "ika_noise_gradient",
            "ika_gradient_noise",
            "ika_filtered_gradient_noise",
        ],
    );
    let source = stable_source(&module);
    std::fs::write(
        output.join("surface_adapter.wgsl"),
        remove_function(&source, "material"),
    )
    .expect("write generated surface adapter");
    let resources = module
        .global_variables
        .iter()
        .filter(|(_, variable)| variable.binding.is_some())
        .count();
    std::fs::write(output.join("surface_adapter_layout.rs"), format!(
        "const SURFACE_ADAPTER_RESOURCES: usize = {resources};\nconst SURFACE_ADAPTER_ENTRIES: usize = {};\n",
        module.entry_points.len()
    )).expect("write surface ABI validation counts");
}

pub fn write_mesh(output: &Path) {
    let mut noise = read_module(output, "mesh_noise");
    noise.entry_points.clear();
    let noise_hooks = [
        "ika_perlin_noise",
        "ika_simplex_noise",
        "ika_white_noise",
        "ika_voronoi_noise",
        "ika_gabor_noise",
        "ika_mesh_remainder",
    ];
    preserve_functions(&mut noise, noise_hooks);
    std::fs::write(output.join("generator_noise.wgsl"), stable_source(&noise))
        .expect("write generated noise library");
    let mut module = read_module(output, "mesh_geometry");
    preserve_functions(&mut module, noise_hooks);
    let hooks = ["ika_mesh_vertex", "ika_mesh_fragment"];
    preserve_functions(
        &mut module,
        [hooks[0], hooks[1], "ika_mesh_sample", "ika_mesh_footprint"],
    );
    let output_type = find_function(&module, "ika_mesh_vertex")
        .result
        .as_ref()
        .expect("mesh vertex hook returns varyings")
        .ty;
    let mut output_type_def = module.types[output_type].clone();
    output_type_def.name = Some("IkaMeshOutput".into());
    module.types.replace(output_type, output_type_def);
    let mut source = stable_source(&module);
    for hook in hooks {
        source = remove_function(&source, hook);
    }
    std::fs::write(output.join("mesh_adapter.wgsl"), source).expect("write generated mesh adapter");
}

// Slang emits texture_2d for the shared video input. Specialize that input
// for WebGPU VideoFrames, which have one mip and clamp-to-edge sampling.
pub fn write_external(output: &Path, name: &str) {
    use naga::{Expression, ImageClass, SampleLevel, TypeInner};
    let mut module = read_module(output, name);
    let mut inputs = module.global_variables.iter().filter_map(|(_, var)| {
        matches!(
            module.types[var.ty].inner,
            TypeInner::Image {
                class: ImageClass::Sampled { .. },
                ..
            }
        )
        .then_some(var.ty)
    });
    let image = inputs.next().expect("video input");
    assert!(
        inputs.next().is_none(),
        "expected a single sampled video input"
    );
    let mut external = module.types[image].clone();
    let TypeInner::Image { class, .. } = &mut external.inner else {
        unreachable!()
    };
    *class = ImageClass::External;
    module.types.replace(image, external);
    for function in module.functions.iter_mut().map(|(_, f)| f).chain(
        module
            .entry_points
            .iter_mut()
            .map(|entry| &mut entry.function),
    ) {
        for (_, expr) in function.expressions.iter_mut() {
            match expr {
                Expression::ImageLoad { level, .. } => *level = None,
                Expression::ImageSample {
                    level,
                    clamp_to_edge,
                    ..
                } => {
                    *level = SampleLevel::Zero;
                    *clamp_to_edge = true;
                }
                _ => {}
            }
        }
    }
    std::fs::write(
        output.join(format!("{name}_external.wgsl")),
        stable_source(&module),
    )
    .expect("write WebGPU video shader");
}

fn read_module(output: &Path, name: &str) -> naga::Module {
    let generated = std::fs::read_to_string(output.join(format!("{name}.wgsl")))
        .unwrap_or_else(|error| panic!("read Slang {name} adapter: {error}"));
    naga::front::wgsl::parse_str(generated.trim_end_matches('\0'))
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&generated)))
}

fn find_function<'a>(module: &'a naga::Module, name: &str) -> &'a naga::Function {
    module
        .functions
        .iter()
        .find_map(|(_, f)| compiler_name(f.name.as_deref()?, name).then_some(f))
        .unwrap_or_else(|| panic!("Slang omitted shader ABI function {name}"))
}

fn preserve_functions<const N: usize>(module: &mut naga::Module, names: [&str; N]) {
    for name in names {
        let (_, function) = module
            .functions
            .iter_mut()
            .find(|(_, f)| f.name.as_deref().is_some_and(|s| compiler_name(s, name)))
            .unwrap_or_else(|| panic!("Slang omitted shader ABI function {name}"));
        function.name = Some(name.into());
    }
}

fn stable_source(module: &naga::Module) -> String {
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::LINEAR_INTERPOLATION
            | naga::valid::Capabilities::TEXTURE_EXTERNAL,
    )
    .validate(module)
    .expect("validate Slang shader ABI");
    naga::back::wgsl::write_string(module, &info, naga::back::wgsl::WriterFlags::empty())
        .expect("write stable shader ABI")
}

fn remove_function(source: &str, name: &str) -> String {
    let start = source
        .find(&format!("fn {name}("))
        .expect("emitted shader ABI function");
    let body = start + source[start..].find('{').expect("shader ABI function body");
    let mut depth = 0;
    let end = source[body..]
        .char_indices()
        .find_map(|(index, c)| {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(body + index + 1);
                    }
                }
                _ => {}
            }
            None
        })
        .expect("balanced shader ABI function");
    format!("{}{}", &source[..start], &source[end..])
}

fn compiler_name(symbol: &str, spelling: &str) -> bool {
    symbol == spelling
        || symbol
            .strip_prefix(spelling)
            .and_then(|tail| tail.strip_prefix('_'))
            .is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
            })
}

pub fn write_pixel(output: &Path) {
    let mut module = read_module(output, "pixel_webgl");
    preserve_functions(&mut module, ["ika_pixel", "ika_input"]);
    std::fs::write(
        output.join("pixel_adapter.wgsl"),
        remove_function(&stable_source(&module), "ika_pixel"),
    )
    .expect("write WebGL pixel adapter");
}
