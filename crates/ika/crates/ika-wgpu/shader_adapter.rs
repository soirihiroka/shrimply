//! Keep the user shader ABI stable across Slang's WGSL symbol mangling.
use std::path::Path;

pub fn write(output: &Path) {
    let generated = std::fs::read_to_string(output.join("custom_surface.wgsl"))
        .expect("read Slang surface adapter");
    let mut module = naga::front::wgsl::parse_str(generated.trim_end_matches('\0'))
        .unwrap_or_else(|error| panic!("{}", error.emit_to_string(&generated)));
    let material = module
        .functions
        .iter()
        .find_map(|(_, function)| {
            compiler_name(function.name.as_deref()?, "material").then_some(function)
        })
        .expect("Slang surface adapter omitted the material call");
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

    for name in [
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
    ] {
        let (_, function) = module
            .functions
            .iter_mut()
            .find(|(_, function)| {
                function
                    .name
                    .as_deref()
                    .is_some_and(|symbol| compiler_name(symbol, name))
            })
            .unwrap_or_else(|| panic!("Slang omitted surface ABI function {name}"));
        function.name = Some(name.into());
    }
    let info = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::LINEAR_INTERPOLATION,
    )
    .validate(&module)
    .expect("validate Slang surface ABI");
    let source =
        naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty())
            .expect("write stable surface ABI");

    let start = source
        .find("fn material(")
        .expect("emitted material ABI function");
    let body = start
        + source[start..]
            .find('{')
            .expect("material ABI function body");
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
        .expect("balanced material ABI function");
    std::fs::write(
        output.join("surface_adapter.wgsl"),
        format!("{}{}", &source[..start], &source[end..]),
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

fn compiler_name(symbol: &str, spelling: &str) -> bool {
    symbol == spelling
        || symbol
            .strip_prefix(spelling)
            .and_then(|tail| tail.strip_prefix('_'))
            .is_some_and(|suffix| {
                !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit())
            })
}
