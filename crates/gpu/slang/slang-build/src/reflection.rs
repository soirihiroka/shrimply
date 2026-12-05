//! Rust ABI generation from Slang reflection output.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

const CONSTANT_BUFFER_ALIGNMENT: usize = 16;

struct ReflectedEnum<'a> {
    name: &'a str,
    representation: &'a str,
    variants: Vec<(&'a str, i64)>,
}

#[derive(Clone, Copy)]
enum ReflectedPointer<'a> {
    Scalar(&'a str),
    Vector(&'a str, usize),
    Struct(&'a str),
}

struct AbiReflection<'a> {
    enums: Vec<ReflectedEnum<'a>>,
    enum_fields: HashMap<&'a str, HashMap<&'a str, &'a str>>,
    pointer_fields: HashMap<&'a str, HashMap<&'a str, ReflectedPointer<'a>>>,
    rust_types: HashMap<&'a str, &'a str>,
}

#[derive(Clone, Copy)]
struct StructOptions {
    alignment_override: Option<usize>,
    device_copy: bool,
}

pub fn generate_module(
    module: &str,
    spirv_filename: &str,
    reflection: &Value,
    abi_reflection: &[u8],
) -> String {
    let module = rust_identifier(module);
    assert_eq!(
        spirv_filename,
        format!("{module}.spv"),
        "SPIR-V artifact must be the module filename under OUT_DIR"
    );
    let parameters = reflection
        .get("parameters")
        .and_then(Value::as_array)
        .expect("Slang reflection has no parameters array");
    let entry_points = reflection
        .get("entryPoints")
        .and_then(Value::as_array)
        .expect("Slang reflection has no entryPoints array");

    let abi = parse_abi(abi_reflection);
    let mut output = format!("pub mod {module} {{\n");
    generate_enums(&abi.enums, &abi.rust_types, false, &mut output);
    let mut generated_structs = HashSet::new();
    for parameter in parameters {
        let ty = required(parameter, "type");
        let element = match required_string(ty, "kind") {
            "constantBuffer" => Some(required(ty, "elementType")),
            "resource"
                if ty.get("baseShape").and_then(Value::as_str) == Some("structuredBuffer") =>
            {
                ty.get("resultType")
                    .filter(|result| required_string(result, "kind") == "struct")
            }
            _ => None,
        };
        if let Some(element) = element {
            let size = ty
                .get("elementVarLayout")
                .and_then(|layout| layout.get("binding"))
                .map(|binding| required_usize(binding, "size"))
                .unwrap_or_else(|| reflected_struct_size(element));
            generate_structs(
                element,
                size,
                &abi,
                StructOptions {
                    alignment_override: Some(CONSTANT_BUFFER_ALIGNMENT),
                    device_copy: false,
                },
                &mut generated_structs,
                &mut output,
            );
        }
    }

    generate_descriptors(parameters, &mut output);
    generate_entry_points(entry_points, &mut output);
    output.push_str(&format!(
        "    pub static SPIRV_BYTES: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \"/{spirv_filename}\"));\n}}\n"
    ));
    output
}

pub fn generate_abi(reflection: &Value, abi_reflection: &[u8]) -> String {
    let entry_points = reflection
        .get("entryPoints")
        .and_then(Value::as_array)
        .expect("Slang reflection has no entryPoints array");
    let abi = parse_abi(abi_reflection);
    let mut output = String::from("// @generated from Slang host reflection.\n");
    generate_enums(&abi.enums, &abi.rust_types, true, &mut output);
    let mut generated_structs = HashSet::new();
    for entry_point in entry_points {
        for parameter in required(entry_point, "parameters")
            .as_array()
            .expect("Slang entry point parameters must be an array")
        {
            let ty = required(parameter, "type");
            if required_string(ty, "kind") != "struct" {
                continue;
            }
            generate_structs(
                ty,
                required_usize(required(parameter, "binding"), "size"),
                &abi,
                StructOptions {
                    alignment_override: None,
                    device_copy: true,
                },
                &mut generated_structs,
                &mut output,
            );
        }
    }
    output
}

pub fn generate_metal_module(
    module: &str,
    metal_filename: &str,
    reflection: &[u8],
    rust_types: &[(&str, &str)],
) -> String {
    let module = rust_identifier(module);
    assert_eq!(
        std::path::Path::new(metal_filename)
            .file_name()
            .and_then(std::ffi::OsStr::to_str),
        Some(metal_filename),
        "Metal artifact must be a filename under OUT_DIR"
    );
    assert!(
        metal_filename.ends_with(".metal"),
        "Metal artifact must have a .metal extension"
    );
    let reflection: Value = serde_json::from_slice(reflection)
        .unwrap_or_else(|error| panic!("parse Slang Metal reflection: {error}"));
    let parameters = reflection
        .get("parameters")
        .and_then(Value::as_array)
        .expect("Slang Metal reflection has no parameters array");
    let entry_points = reflection
        .get("entryPoints")
        .and_then(Value::as_array)
        .expect("Slang Metal reflection has no entryPoints array");

    let rust_types = rust_types.iter().copied().collect::<HashMap<_, _>>();
    let mut output = format!(
        "pub mod {module} {{\n    pub const METAL_SOURCE: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/{metal_filename}\"));\n"
    );
    let mut generated_layouts = HashSet::new();
    for parameter in parameters {
        let name = required_string(parameter, "name");
        rust_identifier(name);
        let binding = required(parameter, "binding");
        validate_metal_binding(parameter, required_string(binding, "kind"));
        output.push_str(&format!(
            "    pub const {}_BINDING: usize = {};\n",
            screaming_snake(name),
            required_usize(binding, "index")
        ));
        let ty = required(parameter, "type");
        if ty.get("baseShape").and_then(Value::as_str) == Some("structuredBuffer") {
            let element = required(ty, "resultType");
            let size = metal_uniform_size(element);
            output.push_str(&format!(
                "    pub const {}_ELEMENT_SIZE: usize = {size};\n",
                screaming_snake(name)
            ));
            generate_metal_layout_assertions(
                element,
                &rust_types,
                &mut generated_layouts,
                &mut output,
            );
        } else if required_string(ty, "kind") == "constantBuffer" {
            let element = required(ty, "elementType");
            let size = metal_uniform_size(element);
            output.push_str(&format!(
                "    pub const {}_ELEMENT_SIZE: usize = {size};\n",
                screaming_snake(name)
            ));
            generate_metal_layout_assertions(
                element,
                &rust_types,
                &mut generated_layouts,
                &mut output,
            );
        }
    }
    for entry in entry_points {
        let name = required_string(entry, "name");
        rust_identifier(name);
        let constant = screaming_snake(name);
        let stage = required_string(entry, "stage");
        assert!(
            matches!(stage, "compute" | "vertex" | "fragment"),
            "unsupported Metal shader stage `{stage}`"
        );
        output.push_str(&format!(
            "    pub const {constant}_ENTRY_POINT: &str = {name:?};\n"
        ));
        if stage == "compute" {
            let group = required(entry, "threadGroupSize")
                .as_array()
                .expect("Metal compute entry has no thread group size");
            assert_eq!(group.len(), 3, "Metal compute thread group must be 3D");
            output.push_str(&format!(
                "    pub const {constant}_THREAD_GROUP: [usize; 3] = [{}, {}, {}];\n",
                group[0].as_u64().expect("Metal thread group x"),
                group[1].as_u64().expect("Metal thread group y"),
                group[2].as_u64().expect("Metal thread group z")
            ));
        }
    }
    output.push_str("}\n");
    output
}

fn generate_metal_layout_assertions(
    layout: &Value,
    rust_types: &HashMap<&str, &str>,
    generated: &mut HashSet<String>,
    output: &mut String,
) {
    match required_string(layout, "kind") {
        "array" => generate_metal_layout_assertions(
            required(layout, "elementType"),
            rust_types,
            generated,
            output,
        ),
        "struct" => {
            let name = required_string(layout, "name");
            if !generated.insert(name.to_owned()) {
                return;
            }
            for field in required(layout, "fields")
                .as_array()
                .expect("reflected Metal struct has no fields")
            {
                generate_metal_layout_assertions(
                    required(field, "type"),
                    rust_types,
                    generated,
                    output,
                );
            }
            let Some(rust_type) = rust_types.get(name) else {
                return;
            };
            output.push_str(&format!(
                "    const _: () = {{\n        assert!(::std::mem::size_of::<{rust_type}>() == {});\n",
                metal_uniform_size(layout)
            ));
            for field in required(layout, "fields")
                .as_array()
                .expect("reflected Metal struct has no fields")
            {
                let field_name = rust_identifier(required_string(field, "name"));
                output.push_str(&format!(
                    "        assert!(::std::mem::offset_of!({rust_type}, {field_name}) == {});\n",
                    required_usize(required(field, "binding"), "offset")
                ));
            }
            output.push_str("    };\n");
        }
        _ => {}
    }
}

fn metal_uniform_size(layout: &Value) -> usize {
    required(layout, "sizes")
        .as_array()
        .expect("reflected Metal type has no sizes")
        .iter()
        .find(|size| required_string(size, "kind") == "uniform")
        .map(|size| required_usize(size, "value"))
        .expect("reflected Metal type has no uniform size")
}

fn validate_metal_binding(parameter: &Value, kind: &str) {
    let ty = required(parameter, "type");
    let type_kind = required_string(ty, "kind");
    let valid = match kind {
        "constantBuffer" => {
            type_kind == "constantBuffer"
                || type_kind == "resource"
                    && matches!(
                        ty.get("baseShape").and_then(Value::as_str),
                        Some("structuredBuffer" | "accelerationStructure")
                    )
        }
        "shaderResource" => {
            type_kind == "resource"
                && matches!(
                    ty.get("baseShape").and_then(Value::as_str),
                    Some("texture1D" | "texture2D" | "texture3D" | "textureCube")
                )
        }
        "samplerState" => type_kind == "samplerState",
        _ => false,
    };
    assert!(
        valid,
        "unsupported Metal binding `{kind}` for `{}`",
        required_string(parameter, "name")
    );
}

fn parse_abi(reflection: &[u8]) -> AbiReflection<'_> {
    let reflection = std::str::from_utf8(reflection).expect("Slang ABI reflection must be UTF-8");
    let mut enums = Vec::<ReflectedEnum>::new();
    let mut enum_fields = HashMap::new();
    let mut pointer_fields = HashMap::new();
    let mut rust_types = HashMap::new();
    for line in reflection.lines() {
        let mut columns = line.split('\t');
        let kind = columns.next().expect("ABI declaration kind");
        if kind == "rust-type" {
            let slang = rust_identifier(columns.next().expect("Slang type name"));
            let rust = columns.next().expect("Rust type name");
            assert!(
                columns.next().is_none(),
                "malformed Slang Rust type mapping"
            );
            assert!(
                rust_types.insert(slang, rust).is_none(),
                "duplicate Rust mapping for Slang type `{slang}`"
            );
            continue;
        }
        if kind == "enum-field" {
            let structure = rust_identifier(columns.next().expect("struct name"));
            let field = rust_identifier(columns.next().expect("field name"));
            let enumeration = rust_identifier(columns.next().expect("field enum type"));
            assert!(columns.next().is_none(), "malformed Slang enum field");
            assert!(
                enum_fields
                    .entry(structure)
                    .or_insert_with(HashMap::new)
                    .insert(field, enumeration)
                    .is_none(),
                "duplicate reflected enum field `{structure}.{field}`"
            );
            continue;
        }
        if kind == "pointer-field" {
            let structure = rust_identifier(columns.next().expect("struct name"));
            let field = rust_identifier(columns.next().expect("field name"));
            let pointer = match columns.next().expect("pointer target kind") {
                "scalar" => ReflectedPointer::Scalar(columns.next().expect("scalar type")),
                "vector" => ReflectedPointer::Vector(
                    columns.next().expect("vector scalar type"),
                    columns
                        .next()
                        .expect("vector element count")
                        .parse()
                        .expect("vector element count must be an integer"),
                ),
                "struct" => ReflectedPointer::Struct(columns.next().expect("struct type")),
                kind => panic!("unsupported reflected pointer target `{kind}`"),
            };
            assert!(columns.next().is_none(), "malformed Slang pointer field");
            assert!(
                pointer_fields
                    .entry(structure)
                    .or_insert_with(HashMap::new)
                    .insert(field, pointer)
                    .is_none(),
                "duplicate reflected pointer field `{structure}.{field}`"
            );
            continue;
        }
        assert_eq!(kind, "enum", "unsupported Slang ABI declaration `{kind}`");
        let name = columns.next().expect("enum name");
        let representation = columns.next().expect("enum representation");
        let variant = columns.next().expect("enum variant");
        let value = columns
            .next()
            .expect("enum value")
            .parse()
            .expect("enum value must be an integer");
        assert!(columns.next().is_none(), "malformed Slang enum reflection");
        rust_identifier(name);
        rust_identifier(variant);
        if enums.last().is_none_or(|reflected| reflected.name != name) {
            assert!(
                !enums.iter().any(|reflected| reflected.name == name),
                "Slang enum `{name}` is not contiguous in reflection"
            );
            enums.push(ReflectedEnum {
                name,
                representation,
                variants: Vec::new(),
            });
        }
        let reflected = enums.last_mut().expect("enum was inserted");
        assert_eq!(
            reflected.representation, representation,
            "Slang enum `{name}` changed representation"
        );
        reflected.variants.push((variant, value));
    }

    AbiReflection {
        enums,
        enum_fields,
        pointer_fields,
        rust_types,
    }
}

fn generate_enums(
    enums: &[ReflectedEnum<'_>],
    rust_types: &HashMap<&str, &str>,
    device_copy: bool,
    output: &mut String,
) {
    for reflected in enums {
        let rust_representation = match reflected.representation {
            "int32" => "i32",
            "uint32" => "u32",
            "uint8" => "u8",
            representation => panic!("unsupported Slang enum representation `{representation}`"),
        };
        let name = reflected.name;
        if let Some(rust_type) = rust_types.get(name) {
            output.push_str(&format!(
                "    const _: () = {{\n        assert!(::std::mem::size_of::<{rust_type}>() == {});\n        assert!(::std::mem::align_of::<{rust_type}>() == {});\n",
                match reflected.representation {
                    "int32" | "uint32" => std::mem::size_of::<u32>(),
                    "uint8" => std::mem::size_of::<u8>(),
                    _ => unreachable!(),
                },
                match reflected.representation {
                    "int32" | "uint32" => std::mem::align_of::<u32>(),
                    "uint8" => std::mem::align_of::<u8>(),
                    _ => unreachable!(),
                },
            ));
            for (variant, value) in &reflected.variants {
                output.push_str(&format!(
                    "        assert!({rust_type}::{variant} as {rust_representation} == {value});\n"
                ));
            }
            output.push_str("    };\n");
            continue;
        }
        output.push_str(&format!(
            "    #[repr({rust_representation})]\n    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, serde::Deserialize, serde::Serialize)]\n    #[serde(rename_all = \"snake_case\")]\n    pub enum {name} {{\n"
        ));
        for (index, (variant, value)) in reflected.variants.iter().enumerate() {
            if index == 0 {
                output.push_str("        #[default]\n");
            }
            output.push_str(&format!("        {variant} = {value},\n"));
        }
        output.push_str("    }\n");
        if device_copy {
            output.push_str(&format!(
                "    #[cfg(all(feature = \"cuda\", target_os = \"linux\"))]\n    unsafe impl shrimply_gpu_cuda::DeviceCopy for {name} {{}}\n"
            ));
        }
    }
}

fn generate_descriptors(parameters: &[Value], output: &mut String) {
    output.push_str(
        "    #[derive(Clone, Copy, Debug, Eq, PartialEq)]\n    pub enum DescriptorKind {\n        UniformBuffer,\n        SampledImage,\n        Sampler,\n        AccelerationStructure,\n        StorageImage,\n        StorageBuffer,\n    }\n    #[derive(Clone, Copy, Debug, Eq, PartialEq)]\n    pub struct Descriptor {\n        pub binding: u32,\n        pub set: u32,\n        pub kind: DescriptorKind,\n    }\n",
    );
    let mut descriptors = String::from("    pub const DESCRIPTORS: &[Descriptor] = &[\n");
    for parameter in parameters {
        let Some(binding) = parameter.get("binding") else {
            continue;
        };
        if required_string(binding, "kind") != "descriptorTableSlot" {
            continue;
        }
        let name = screaming_snake(required_string(parameter, "name"));
        let index = required_usize(binding, "index");
        let set = binding.get("space").map_or(0, |space| {
            space
                .as_u64()
                .expect("Slang descriptor space must be an integer") as usize
        });
        output.push_str(&format!(
            "    pub const {name}_BINDING: u32 = {index};\n    pub const {name}_DESCRIPTOR_SET: u32 = {set};\n"
        ));
        let ty = required(parameter, "type");
        let kind = match required_string(ty, "kind") {
            "constantBuffer" => "UniformBuffer",
            "samplerState" => "Sampler",
            "resource" => match required_string(ty, "baseShape") {
                "accelerationStructure" => "AccelerationStructure",
                "structuredBuffer" => "StorageBuffer",
                "texture2D" if ty.get("access").and_then(Value::as_str) == Some("readWrite") => {
                    "StorageImage"
                }
                "texture2D" => "SampledImage",
                shape => panic!("unsupported reflected descriptor resource `{shape}`"),
            },
            kind => panic!("unsupported reflected descriptor type `{kind}`"),
        };
        descriptors.push_str(&format!(
            "        Descriptor {{ binding: {index}, set: {set}, kind: DescriptorKind::{kind} }},\n"
        ));
    }
    descriptors.push_str("    ];\n");
    output.push_str(&descriptors);
}

fn generate_entry_points(entry_points: &[Value], output: &mut String) {
    for entry_point in entry_points {
        let name = required_string(entry_point, "name");
        rust_identifier(name);
        output.push_str(&format!(
            "    pub const {}_ENTRY_POINT: &::std::ffi::CStr = c\"{name}\";\n",
            screaming_snake(name)
        ));
    }
}

fn generate_struct(
    layout: &Value,
    size: usize,
    abi: &AbiReflection<'_>,
    alignment_override: Option<usize>,
    device_copy: bool,
) -> String {
    assert_eq!(
        required_string(layout, "kind"),
        "struct",
        "constant-buffer element must be a struct"
    );
    let name = rust_identifier(required_string(layout, "name"));
    let fields = layout
        .get("fields")
        .and_then(Value::as_array)
        .expect("reflected struct has no fields array");
    let alignment = alignment_override.unwrap_or_else(|| reflected_alignment(layout));
    let derives = if device_copy {
        "Clone, Copy"
    } else {
        "Clone, Copy, Debug, Default, PartialEq, serde::Deserialize, serde::Serialize"
    };
    let mut output = format!(
        "    #[repr(C, align({alignment}))]\n    #[derive({derives})]\n    pub struct {name} {{\n"
    );
    let mut end = 0;
    let mut padding = 0;
    let mut assertions = String::new();
    for field in fields {
        let field_name = rust_identifier(required_string(field, "name"));
        let binding = required(field, "binding");
        assert_eq!(
            required_string(binding, "kind"),
            "uniform",
            "constant-buffer field must have a uniform layout"
        );
        let offset = required_usize(binding, "offset");
        let field_size = required_usize(binding, "size");
        assert!(offset >= end, "overlapping reflected fields in {name}");
        if offset > end {
            output.push_str(&format!(
                "        {}_padding_{padding}: [u8; {}],\n",
                if device_copy { "pub " } else { "" },
                offset - end
            ));
            padding += 1;
        }
        let rust_type = abi
            .pointer_fields
            .get(name)
            .and_then(|fields| fields.get(field_name))
            .map(|pointer| reflected_pointer_rust_type(*pointer, &abi.rust_types))
            .or_else(|| {
                abi.enum_fields
                    .get(name)
                    .and_then(|fields| fields.get(field_name))
                    .map(|name| (*name).to_owned())
            })
            .unwrap_or_else(|| {
                reflected_rust_type(required(field, "type"), field_size, &abi.rust_types)
            });
        output.push_str(&format!("        pub {field_name}: {rust_type},\n"));
        assertions.push_str(&format!(
            "        assert!(::std::mem::offset_of!({name}, {field_name}) == {offset});\n"
        ));
        end = offset + field_size;
    }
    assert!(
        size >= end,
        "reflected size of {name} is smaller than its fields"
    );
    if size > end {
        output.push_str(&format!(
            "        {}_padding_{padding}: [u8; {}],\n",
            if device_copy { "pub " } else { "" },
            size - end
        ));
    }
    output.push_str("    }\n");
    if device_copy {
        output.push_str(&format!(
            "    #[cfg(all(feature = \"cuda\", target_os = \"linux\"))]\n    unsafe impl shrimply_gpu_cuda::DeviceCopy for {name} {{}}\n"
        ));
    }
    output.push_str(&format!(
        "    const _: () = {{\n        assert!(::std::mem::size_of::<{name}>() == {size});\n        assert!(::std::mem::align_of::<{name}>() == {alignment});\n{assertions}    }};\n"
    ));
    output
}

fn generate_structs(
    layout: &Value,
    size: usize,
    abi: &AbiReflection<'_>,
    options: StructOptions,
    generated: &mut HashSet<String>,
    output: &mut String,
) {
    assert_eq!(
        required_string(layout, "kind"),
        "struct",
        "constant-buffer element must be a struct"
    );
    let name = required_string(layout, "name");
    if generated.contains(name) {
        return;
    }
    if abi.rust_types.contains_key(name) {
        generated.insert(name.to_owned());
        let rust_type = abi.rust_types[name];
        let alignment = options
            .alignment_override
            .unwrap_or_else(|| reflected_alignment(layout));
        output.push_str(&format!(
            "    const _: () = {{\n        assert!(::std::mem::size_of::<{rust_type}>() == {size});\n        assert!(::std::mem::align_of::<{rust_type}>() == {alignment});\n"
        ));
        for field in required(layout, "fields")
            .as_array()
            .expect("reflected struct has no fields array")
        {
            let field_name = rust_identifier(required_string(field, "name"));
            let offset = required_usize(required(field, "binding"), "offset");
            output.push_str(&format!(
                "        assert!(::std::mem::offset_of!({rust_type}, {field_name}) == {offset});\n"
            ));
        }
        output.push_str("    };\n");
        return;
    }
    for field in required(layout, "fields")
        .as_array()
        .expect("reflected struct has no fields array")
    {
        let field_type = required(field, "type");
        match required_string(field_type, "kind") {
            "struct" => generate_structs(
                field_type,
                required_usize(required(field, "binding"), "size"),
                abi,
                options,
                generated,
                output,
            ),
            "array" => {
                let element = required(field_type, "elementType");
                if required_string(element, "kind") == "struct" {
                    generate_structs(
                        element,
                        required_usize(field_type, "uniformStride"),
                        abi,
                        options,
                        generated,
                        output,
                    );
                }
            }
            _ => {}
        }
    }
    assert!(
        generated.insert(name.to_owned()),
        "duplicate reflected struct `{name}`"
    );
    output.push_str(&generate_struct(
        layout,
        size,
        abi,
        options.alignment_override,
        options.device_copy,
    ));
}

fn reflected_alignment(layout: &Value) -> usize {
    required(layout, "sizes")
        .as_array()
        .expect("reflected type sizes must be an array")
        .iter()
        .find(|size| required_string(size, "kind") == "uniform")
        .map(|size| required_usize(size, "alignment"))
        .expect("reflected type has no uniform alignment")
}

fn reflected_struct_size(layout: &Value) -> usize {
    layout
        .get("fields")
        .and_then(Value::as_array)
        .expect("reflected struct has no fields array")
        .iter()
        .map(|field| {
            let binding = required(field, "binding");
            required_usize(binding, "offset") + required_usize(binding, "size")
        })
        .max()
        .unwrap_or(0)
}

fn reflected_rust_type(ty: &Value, size: usize, rust_types: &HashMap<&str, &str>) -> String {
    match required_string(ty, "kind") {
        "scalar" => {
            let scalar = rust_scalar(required_string(ty, "scalarType"));
            assert_eq!(size, scalar.1, "unexpected reflected scalar size");
            scalar.0.to_owned()
        }
        "vector" => {
            let scalar = reflected_scalar(required(ty, "elementType"));
            let count = required_usize(ty, "elementCount");
            assert_eq!(size, scalar.1 * count, "padded vectors are not supported");
            match (scalar.0, count) {
                ("f32", 3) => "shrimply_render_core::math::Float3".to_owned(),
                ("f32", 4) => "shrimply_render_core::math::Float4".to_owned(),
                _ => format!("[{}; {count}]", scalar.0),
            }
        }
        "matrix" => {
            let scalar = reflected_scalar(required(ty, "elementType"));
            let rows = required_usize(ty, "rowCount");
            let columns = required_usize(ty, "columnCount");
            assert_eq!(
                size,
                scalar.1 * rows * columns,
                "padded matrices are not supported"
            );
            if scalar.0 == "f32" && rows == 4 && columns == 4 {
                "shrimply_render_core::math::Float4x4".to_owned()
            } else {
                format!("[{}; {}]", scalar.0, rows * columns)
            }
        }
        "struct" => {
            let name = rust_identifier(required_string(ty, "name"));
            rust_types.get(name).copied().unwrap_or(name).to_owned()
        }
        "array" => {
            let count = required_usize(ty, "elementCount");
            let stride = required_usize(ty, "uniformStride");
            assert_eq!(size, stride * count, "unexpected reflected array size");
            format!(
                "[{}; {count}]",
                reflected_rust_type(required(ty, "elementType"), stride, rust_types)
            )
        }
        "pointer" => {
            assert_eq!(
                size,
                std::mem::size_of::<usize>(),
                "unexpected pointer size"
            );
            format!(
                "*const {}",
                reflected_pointer_type(required(ty, "valueType"), rust_types)
            )
        }
        kind => panic!("unsupported reflected Slang field type `{kind}`"),
    }
}

fn reflected_pointer_type(ty: &Value, rust_types: &HashMap<&str, &str>) -> String {
    if let Some(name) = ty.as_str() {
        return match name {
            "uint" => "u32".to_owned(),
            "uint8_t" => "u8".to_owned(),
            "float4" => "[f32; 4]".to_owned(),
            name => rust_types.get(name).copied().unwrap_or(name).to_owned(),
        };
    }
    match required_string(ty, "kind") {
        "scalar" => rust_scalar(required_string(ty, "scalarType")).0.to_owned(),
        "vector" => {
            let scalar = reflected_scalar(required(ty, "elementType")).0;
            format!("[{scalar}; {}]", required_usize(ty, "elementCount"))
        }
        "struct" => {
            let name = rust_identifier(required_string(ty, "name"));
            rust_types.get(name).copied().unwrap_or(name).to_owned()
        }
        kind => panic!("unsupported reflected Slang pointer target `{kind}`"),
    }
}

fn reflected_pointer_rust_type(
    pointer: ReflectedPointer<'_>,
    rust_types: &HashMap<&str, &str>,
) -> String {
    let target = match pointer {
        ReflectedPointer::Scalar(scalar) => rust_scalar(scalar).0.to_owned(),
        ReflectedPointer::Vector(scalar, count) => {
            format!("[{}; {count}]", rust_scalar(scalar).0)
        }
        ReflectedPointer::Struct(name) => rust_types.get(name).copied().unwrap_or(name).to_owned(),
    };
    format!("*const {target}")
}

fn reflected_scalar(ty: &Value) -> (&'static str, usize) {
    assert_eq!(
        required_string(ty, "kind"),
        "scalar",
        "vectors and matrices must contain scalars"
    );
    rust_scalar(required_string(ty, "scalarType"))
}

fn rust_scalar(scalar: &str) -> (&'static str, usize) {
    match scalar {
        "float32" => ("f32", std::mem::size_of::<f32>()),
        "int32" => ("i32", std::mem::size_of::<i32>()),
        "uint32" => ("u32", std::mem::size_of::<u32>()),
        "uint8" => ("u8", std::mem::size_of::<u8>()),
        "bool" => ("bool", std::mem::size_of::<bool>()),
        "uint64" => ("u64", std::mem::size_of::<u64>()),
        "uintptr" => ("usize", std::mem::size_of::<usize>()),
        _ => panic!("unsupported reflected Slang scalar `{scalar}`"),
    }
}

fn required<'a>(value: &'a Value, field: &str) -> &'a Value {
    value
        .get(field)
        .unwrap_or_else(|| panic!("Slang reflection is missing `{field}`"))
}

fn required_string<'a>(value: &'a Value, field: &str) -> &'a str {
    required(value, field)
        .as_str()
        .unwrap_or_else(|| panic!("Slang reflection `{field}` must be a string"))
}

fn required_usize(value: &Value, field: &str) -> usize {
    required(value, field)
        .as_u64()
        .unwrap_or_else(|| panic!("Slang reflection `{field}` must be an integer")) as usize
}

fn rust_identifier(identifier: &str) -> &str {
    assert!(
        !identifier.is_empty()
            && !identifier.starts_with(|character: char| character.is_ascii_digit())
            && identifier
                .chars()
                .all(|character| character == '_' || character.is_ascii_alphanumeric()),
        "`{identifier}` is not a supported Rust identifier"
    );
    identifier
}

fn screaming_snake(identifier: &str) -> String {
    let mut output = String::new();
    let mut previous_lowercase = false;
    for character in identifier.chars() {
        if character.is_ascii_uppercase() && previous_lowercase {
            output.push('_');
        }
        output.push(character.to_ascii_uppercase());
        previous_lowercase = character.is_ascii_lowercase();
    }
    output
}

/// Generate WebGPU resource bindings, uniform layouts, and stage interfaces.
pub fn generate_webgpu(abi: &[u8], reflection: &[u8]) -> String {
    use std::fmt::Write;

    let mut output = String::new();
    for line in std::str::from_utf8(abi)
        .expect("Slang WebGPU ABI must be UTF-8")
        .lines()
    {
        let fields = line.split('\t').collect::<Vec<_>>();
        match fields.as_slice() {
            ["enum", name, representation, variant, value] => {
                let name = screaming_snake(name);
                let variant = screaming_snake(variant);
                let ty = match *representation {
                    "uint32" => "u32",
                    "int32" => "i32",
                    "uint8" => "u8",
                    _ => panic!("Unsupported reflected enum representation {representation}"),
                };
                writeln!(output, "pub const {name}_{variant}: {ty} = {value};").unwrap();
            }
            ["webgpu-binding", name, group, binding] => {
                let name = screaming_snake(name);
                writeln!(output, "pub const {name}_GROUP: u32 = {group};").unwrap();
                writeln!(output, "pub const {name}_BINDING: u32 = {binding};").unwrap();
            }
            ["webgpu-layout", name, size] => {
                let name = screaming_snake(name);
                writeln!(output, "pub const {name}_SIZE: usize = {size};").unwrap();
            }
            ["webgpu-field", name, field, offset, size] => {
                let name = screaming_snake(name);
                let field = screaming_snake(field);
                writeln!(output, "pub const {name}_{field}_OFFSET: usize = {offset};").unwrap();
                writeln!(output, "pub const {name}_{field}_SIZE: usize = {size};").unwrap();
            }
            ["webgpu-entry", name] => {
                let symbol = screaming_snake(name);
                writeln!(output, "pub const {symbol}_ENTRY: &str = {name:?};").unwrap();
            }
            ["webgpu-workgroup", name, x, y, z] => {
                let symbol = screaming_snake(name);
                writeln!(
                    output,
                    "pub const {symbol}_WORKGROUP: [u32; 3] = [{x}, {y}, {z}];"
                )
                .unwrap();
            }
            _ => {}
        }
    }
    let layout: Value = serde_json::from_slice(reflection).expect("Slang WebGPU reflection");
    for entry in layout["entryPoints"]
        .as_array()
        .expect("Slang WebGPU entry points")
        .iter()
        .filter(|entry| entry["stage"] == "vertex")
    {
        let name = screaming_snake(required_string(entry, "name"));
        for parameter in required(entry, "parameters")
            .as_array()
            .expect("Slang vertex parameters")
        {
            let binding = &parameter["binding"];
            if binding["kind"] != "varyingInput" {
                continue;
            }
            let fields = parameter["type"]["fields"].as_array();
            let base = fields.map_or(0, |_| required_usize(binding, "index"));
            for field in fields.map_or(std::slice::from_ref(parameter), Vec::as_slice) {
                if field["semanticName"]
                    .as_str()
                    .is_some_and(|semantic| semantic.starts_with("SV_"))
                {
                    continue;
                }
                let location = base + required_usize(&field["binding"], "index");
                let field_name = screaming_snake(required_string(field, "name"));
                writeln!(
                    output,
                    "pub const {name}_INPUT_{field_name}: u32 = {location};"
                )
                .unwrap();
            }
        }
    }
    output
}
