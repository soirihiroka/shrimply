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
    native: bool,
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
                    native: true,
                },
                &mut generated_structs,
                &mut output,
            );
        }
    }
    output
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
        if kind.starts_with("webgpu-") {
            continue;
        }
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
    with_serde: bool,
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
        if with_serde {
            output.push_str(&format!(
                "    #[repr({rust_representation})]\n    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq, serde::Deserialize, serde::Serialize)]\n    #[serde(rename_all = \"snake_case\")]\n    pub enum {name} {{\n"
            ));
        } else {
            output.push_str(&format!(
                "    #[repr({rust_representation})]\n    #[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]\n    pub enum {name} {{\n"
            ));
        }
        for (index, (variant, value)) in reflected.variants.iter().enumerate() {
            if index == 0 {
                output.push_str("        #[default]\n");
            }
            output.push_str(&format!("        {variant} = {value},\n"));
        }
        output.push_str("    }\n");
        output.push_str(&format!(
            "    impl {name} {{\n        pub fn from_raw(value: {rust_representation}) -> Self {{\n            match value {{\n"
        ));
        for (variant, value) in &reflected.variants {
            output.push_str(&format!("                {value} => Self::{variant},\n"));
        }
        output.push_str(&format!(
            "                other => panic!(\"invalid {name} value {{other}}\"),\n            }}\n        }}\n    }}\n"
        ));
    }
}

fn generate_struct(
    layout: &Value,
    size: usize,
    abi: &AbiReflection<'_>,
    alignment_override: Option<usize>,
    native: bool,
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
    let derives = if native {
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
                if native { "pub " } else { "" },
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
                    .map(|en| abi.rust_types.get(en).copied().unwrap_or(en).to_owned())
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
            if native { "pub " } else { "" },
            size - end
        ));
    }
    output.push_str("    }\n");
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
        options.native,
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
            format!("[{}; {count}]", scalar.0)
        }
        "matrix" => {
            let scalar = reflected_scalar(required(ty, "elementType"));
            let rows = required_usize(ty, "rowCount");
            let columns = required_usize(ty, "columnCount");
            if size == scalar.1 * rows * columns {
                format!("[{}; {}]", scalar.0, rows * columns)
            } else if let Some(stride) = ty.get("matrixLayoutMode").map(|_| size / columns)
                && stride * columns == size
                && stride.is_multiple_of(scalar.1)
            {
                format!("[[{}; {}]; {columns}]", scalar.0, stride / scalar.1)
            } else if size.is_multiple_of(scalar.1) {
                format!("[{}; {}]", scalar.0, size / scalar.1)
            } else {
                panic!("padded matrices of size {size} are not supported")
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

fn thread_group_size(entry: &Value) -> [u32; 3] {
    serde_json::from_value(required(entry, "threadGroupSize").clone())
        .expect("invalid compute threadGroupSize")
}

/// Generate the native parameter ABI and launch metadata for CUDA compute kernels.
pub fn generate_cuda_module(reflection: &Value, abi_reflection: &[u8]) -> String {
    use std::fmt::Write;
    let mut output = generate_abi(reflection, abi_reflection);
    output.push_str(
        "#[derive(Clone, Copy)]
pub struct Kernel<P> {
    pub name: &'static ::std::ffi::CStr,
    pub block: [u32;3],
    _params: ::std::marker::PhantomData<P>,
}\n",
    );
    for entry in required(reflection, "entryPoints").as_array().unwrap() {
        assert_eq!(required_string(entry, "stage"), "compute");
        let name = rust_identifier(required_string(entry, "name"));
        let mut uniforms = required(entry, "parameters")
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["binding"]["kind"] == "uniform");
        let param = uniforms
            .next()
            .expect("CUDA kernel requires a uniform parameter struct");
        assert!(
            uniforms.next().is_none(),
            "expected one parameter struct for {name}"
        );
        let ty = required(param, "type");
        assert_eq!(required_string(ty, "kind"), "struct");
        let params = rust_identifier(required_string(ty, "name"));
        let constant = screaming_snake(name);
        let block = thread_group_size(entry);
        writeln!(
            output,
            "pub const {constant}: Kernel<{params}> = Kernel {{name:c{name:?}, block:{block:?}, _params: ::std::marker::PhantomData}};"
        )
        .unwrap();
    }
    output
}

/// Generate a complete typed Rust module for a WGSL shader:
/// - `WGSL` source constant
/// - `#[repr(C)]` enums and structs with exact WGSL layout assertions & `as_bytes()`
/// - `BINDINGS` metadata + per-binding `GROUP` / `BINDING` constants
/// - `KERNELS` compute entry metadata (entry name, workgroup size, flattened uniform field table)
/// - vertex varying input locations
pub fn generate_wgpu_module(
    module: &str,
    wgsl_filename: &str,
    abi: &[u8],
    reflection: &[u8],
) -> String {
    generate_wgpu_module_with_types(module, wgsl_filename, abi, reflection, None)
}

pub fn generate_wgpu_module_with_types(
    module: &str,
    wgsl_filename: &str,
    abi: &[u8],
    reflection: &[u8],
    shared_types: Option<&str>,
) -> String {
    use std::fmt::Write;

    let module = rust_identifier(module);
    let layout: Value = serde_json::from_slice(reflection).expect("Slang WGSL reflection JSON");
    let parameters = layout
        .get("parameters")
        .and_then(Value::as_array)
        .expect("Slang WGSL reflection has no parameters array");
    let entry_points = layout
        .get("entryPoints")
        .and_then(Value::as_array)
        .expect("Slang WGSL reflection has no entryPoints array");
    let parsed_abi = parse_abi(abi);

    let mut out = format!(
        "#[allow(dead_code, clippy::too_many_arguments)]\npub mod {module} {{\n    pub const WGSL: &str = include_str!(concat!(env!(\"OUT_DIR\"), \"/{wgsl_filename}\"));\n"
    );

    generate_enums(&parsed_abi.enums, &parsed_abi.rust_types, false, &mut out);

    let mut generated_structs = HashSet::new();
    for parameter in parameters {
        let ty = required(parameter, "type");
        let element = match required_string(ty, "kind") {
            "constantBuffer" => Some((required(ty, "elementType"), true)),
            "resource"
                if ty.get("baseShape").and_then(Value::as_str) == Some("structuredBuffer") =>
            {
                ty.get("resultType")
                    .filter(|r| required_string(r, "kind") == "struct")
                    .map(|r| (r, false))
            }
            _ => None,
        };
        if let Some((element, is_cbuf)) = element {
            let size = ty
                .get("elementVarLayout")
                .and_then(|l| l.get("binding"))
                .and_then(|b| b.get("size"))
                .and_then(Value::as_u64)
                .map(|s| s as usize)
                .or_else(|| reflected_uniform_size(element))
                .unwrap_or_else(|| reflected_struct_size(element));
            let alignment = reflected_uniform_alignment(element).unwrap_or(if is_cbuf {
                CONSTANT_BUFFER_ALIGNMENT
            } else {
                4
            });
            generate_wgpu_structs(
                element,
                size,
                alignment,
                &parsed_abi,
                &mut generated_structs,
                &mut out,
            );
        }
    }

    // Binding metadata
    if let Some(module) = shared_types {
        writeln!(
            out,
            "    pub use super::{module}::{{BindingKind, BindingSpec, FieldSpec, KernelSpec}};"
        )
        .unwrap();
    } else {
        out.push_str(
        "    #[repr(C)]\n    #[derive(Clone, Copy, Debug, Eq, PartialEq)]\n    pub enum BindingKind {\n        UniformBuffer,\n        StorageBuffer { read_only: bool },\n        Texture2d,\n        StorageTexture2d,\n        Sampler,\n        AccelerationStructure,\n    }\n    #[repr(C)]\n    #[derive(Clone, Copy, Debug, Eq, PartialEq)]\n    pub struct BindingSpec {\n        pub name: &'static str,\n        pub group: u32,\n        pub binding: u32,\n        pub kind: BindingKind,\n    }\n    #[repr(C)]\n    #[derive(Clone, Copy, Debug, Eq, PartialEq)]\n    pub struct FieldSpec {\n        pub name: &'static str,\n        pub offset: usize,\n        pub size: usize,\n        pub is_bool: bool,\n        pub is_unsigned: bool,\n        pub words: &'static [usize],\n    }\n    #[repr(C)]\n    #[derive(Clone, Copy, Debug, Eq, PartialEq)]\n    pub struct KernelSpec {\n        pub name: &'static str,\n        pub workgroup: [u32; 3],\n        pub uniform_binding: Option<u32>,\n        pub uniform_size: usize,\n        pub bindings: &'static [BindingSpec],\n        pub fields: &'static [FieldSpec],\n    }\n",
    );
        out.push_str(include_str!("field.rs"));
    }
    let mut binding_rows = String::from("    pub const BINDINGS: &[BindingSpec] = &[\n");
    let mut uniform_fields_by_param: HashMap<&str, (usize, Vec<UniformFieldLayout>)> =
        HashMap::new();
    for parameter in parameters {
        let Some(binding) = parameter.get("binding") else {
            continue;
        };
        let bkind = required_string(binding, "kind");
        if !matches!(
            bkind,
            "descriptorTableSlot"
                | "constantBuffer"
                | "shaderResource"
                | "samplerState"
                | "unorderedAccess"
        ) {
            continue;
        }
        let pname = required_string(parameter, "name");
        let const_name = screaming_snake(pname);
        let index = required_usize(binding, "index");
        let group = binding.get("space").and_then(Value::as_u64).unwrap_or(0) as usize;
        writeln!(out, "    pub const {const_name}_GROUP: u32 = {group};").unwrap();
        writeln!(out, "    pub const {const_name}_BINDING: u32 = {index};").unwrap();
        let ty = required(parameter, "type");
        let kind_expr = wgpu_binding_kind_expr(ty);
        if required_string(ty, "kind") == "constantBuffer" {
            let elem = required(ty, "elementType");
            let size = reflected_uniform_size(elem).unwrap_or_else(|| reflected_struct_size(elem));
            let mut fields = Vec::new();
            collect_flat_fields(elem, "", 0, size, &mut fields);
            uniform_fields_by_param.insert(pname, (size, fields));
        }
        writeln!(
            binding_rows,
            "        BindingSpec {{ name: {pname:?}, group: {group}, binding: {index}, kind: {kind_expr} }},"
        )
        .unwrap();
    }
    binding_rows.push_str("    ];\n");
    out.push_str(&binding_rows);

    // Emit flat uniform tables for global constant buffers (when present)
    for (pname, (size, fields)) in &uniform_fields_by_param {
        let cname = screaming_snake(pname);
        writeln!(out, "    pub const {cname}_SIZE: usize = {size};").unwrap();
        writeln!(out, "    pub const {cname}_FIELDS: &[FieldSpec] = &[").unwrap();
        write_fields(&mut out, fields);
        out.push_str("    ];\n");
    }

    // Entry points + compute kernels
    let mut kernel_rows = String::from("    pub const KERNELS: &[KernelSpec] = &[\n");
    for entry in entry_points {
        let ename = required_string(entry, "name");
        rust_identifier(ename);
        let cname = screaming_snake(ename);
        let stage = required_string(entry, "stage");
        writeln!(out, "    pub const {cname}_ENTRY: &str = {ename:?};").unwrap();
        if stage == "compute" {
            let [x, y, z] = thread_group_size(entry);
            writeln!(
                out,
                "    pub const {cname}_WORKGROUP: [u32; 3] = [{x}, {y}, {z}];"
            )
            .unwrap();
            let mut ep_fields = Vec::new();
            let mut ep_bindings = Vec::new();
            let mut ep_size = 0usize;
            if let Some(params) = entry.get("parameters").and_then(Value::as_array) {
                for p in params {
                    let Some(b) = p.get("binding") else {
                        continue;
                    };
                    match b.get("kind").and_then(Value::as_str) {
                        Some("uniform") => {
                            let offset = required_usize(b, "offset");
                            let size = required_usize(b, "size");
                            ep_size = ep_size.max(offset + size);
                            collect_flat_fields(
                                required(p, "type"),
                                required_string(p, "name"),
                                offset,
                                size,
                                &mut ep_fields,
                            );
                        }
                        Some(
                            "descriptorTableSlot"
                            | "constantBuffer"
                            | "shaderResource"
                            | "samplerState"
                            | "unorderedAccess",
                        ) => {
                            let pname = required_string(p, "name");
                            let index = required_usize(b, "index");
                            let space =
                                b.get("space").and_then(Value::as_u64).unwrap_or(0) as usize;
                            let kind_expr = wgpu_binding_kind_expr(required(p, "type"));
                            ep_bindings.push((pname, space, index, kind_expr));
                        }
                        _ => {}
                    }
                }
            }
            let uniform_binding = if ep_size > 0 {
                entry
                    .get("scope")
                    .filter(|s| s.get("kind").and_then(Value::as_str) == Some("constantBuffer"))
                    .and_then(|s| s.get("binding"))
                    .and_then(|b| b.get("index"))
                    .and_then(Value::as_u64)
                    .map(|idx| idx as u32)
            } else {
                None
            };
            let ep_aligned_size = ep_size.next_multiple_of(16);
            let bindings_const = format!("{cname}_BINDINGS");
            writeln!(out, "    pub const {bindings_const}: &[BindingSpec] = &[").unwrap();
            for (pname, space, index, kind_expr) in &ep_bindings {
                writeln!(
                    out,
                    "        BindingSpec {{ name: {pname:?}, group: {space}, binding: {index}, kind: {kind_expr} }},"
                )
                .unwrap();
            }
            out.push_str("    ];\n");
            let fields_const = format!("{cname}_FIELDS");
            writeln!(out, "    pub const {fields_const}: &[FieldSpec] = &[").unwrap();
            write_fields(&mut out, &ep_fields);
            out.push_str("    ];\n");
            writeln!(
                kernel_rows,
                "        KernelSpec {{ name: {ename:?}, workgroup: [{x}, {y}, {z}], uniform_binding: {uniform_binding:?}, uniform_size: {ep_aligned_size}, bindings: {bindings_const}, fields: {fields_const} }},"
            )
            .unwrap();
        } else if stage == "vertex" {
            for parameter in required(entry, "parameters")
                .as_array()
                .expect("WGSL vertex parameters")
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
                        out,
                        "    pub const {cname}_INPUT_{field_name}: u32 = {location};"
                    )
                    .unwrap();
                }
            }
        }
    }
    kernel_rows.push_str("    ];\n");
    out.push_str(&kernel_rows);

    out.push_str("}\n");
    out
}

fn reflected_uniform_size(layout: &Value) -> Option<usize> {
    layout
        .get("sizes")
        .and_then(Value::as_array)?
        .iter()
        .find(|s| s.get("kind").and_then(Value::as_str) == Some("uniform"))
        .and_then(|s| s.get("value").or_else(|| s.get("size")))
        .and_then(Value::as_u64)
        .map(|v| v as usize)
}

fn reflected_uniform_alignment(layout: &Value) -> Option<usize> {
    layout
        .get("sizes")
        .and_then(Value::as_array)?
        .iter()
        .find(|s| s.get("kind").and_then(Value::as_str) == Some("uniform"))
        .and_then(|s| s.get("alignment"))
        .and_then(Value::as_u64)
        .map(|v| v as usize)
}

fn wgpu_binding_kind_expr(ty: &Value) -> &'static str {
    match required_string(ty, "kind") {
        "constantBuffer" => "BindingKind::UniformBuffer",
        "samplerState" => "BindingKind::Sampler",
        "resource" => match required_string(ty, "baseShape") {
            "accelerationStructure" => "BindingKind::AccelerationStructure",
            "structuredBuffer" | "byteBuffer" | "byteAddressBuffer" => {
                if ty.get("access").and_then(Value::as_str) == Some("readWrite") {
                    "BindingKind::StorageBuffer { read_only: false }"
                } else {
                    "BindingKind::StorageBuffer { read_only: true }"
                }
            }
            "texture1D" | "texture2D" | "texture3D" | "textureCube"
                if ty.get("access").and_then(Value::as_str) == Some("readWrite") =>
            {
                "BindingKind::StorageTexture2d"
            }
            "texture1D" | "texture2D" | "texture3D" | "textureCube" => "BindingKind::Texture2d",
            shape => panic!("unsupported WGSL resource `{shape}`"),
        },
        other => panic!("unsupported WGSL binding type `{other}`"),
    }
}

struct UniformFieldLayout {
    name: String,
    offset: usize,
    size: usize,
    is_bool: bool,
    is_unsigned: bool,
    words: Vec<usize>,
}

fn write_fields(out: &mut String, fields: &[UniformFieldLayout]) {
    use std::fmt::Write;
    for UniformFieldLayout {
        name,
        offset,
        size,
        is_bool,
        is_unsigned,
        words,
    } in fields
    {
        writeln!(out,"        FieldSpec {{ name: {name:?}, offset: {offset}, size: {size}, is_bool: {is_bool}, is_unsigned: {is_unsigned}, words: &{words:?} }},").unwrap();
    }
}

/// Return the scalar offsets in packed argument order relative to this field.
/// Slang inserts padding at each struct and array boundary in WGSL uniforms.
fn collect_flat_fields(
    ty: &Value,
    prefix: &str,
    base_offset: usize,
    total_size: usize,
    out: &mut Vec<UniformFieldLayout>,
) -> Vec<usize> {
    let mut field = UniformFieldLayout {
        name: prefix.to_owned(),
        offset: base_offset,
        size: total_size,
        is_bool: false,
        is_unsigned: false,
        words: Vec::new(),
    };
    let mut words = Vec::new();
    match required_string(ty, "kind") {
        "struct" => {
            for f in required(ty, "fields").as_array().expect("struct fields") {
                let name = required_string(f, "name");
                let full = if prefix.is_empty() {
                    name.to_owned()
                } else {
                    format!("{prefix}.{name}")
                };
                let b = required(f, "binding");
                let offset = required_usize(b, "offset");
                let children = collect_flat_fields(
                    required(f, "type"),
                    &full,
                    base_offset + offset,
                    required_usize(b, "size"),
                    out,
                );
                words.extend(children.into_iter().map(|i| i + offset));
            }
        }
        "array" => {
            if let (Some(count), Some(stride)) =
                (ty["elementCount"].as_u64(), ty["uniformStride"].as_u64())
            {
                for i in 0..count as usize {
                    let offset = i * stride as usize;
                    let children = collect_flat_fields(
                        required(ty, "elementType"),
                        &format!("{prefix}[{i}]"),
                        base_offset + offset,
                        stride as usize,
                        out,
                    );
                    words.extend(children.into_iter().map(|v| v + offset));
                }
            }
        }
        "scalar" => {
            let scalar = required_string(ty, "scalarType");
            field.is_bool = scalar == "bool";
            field.is_unsigned = matches!(scalar, "uint32" | "uint16" | "uint8" | "uint64");
            field.size = rust_scalar(scalar).1;
            if field.size == 4 {
                words.push(0);
            }
        }
        "vector" => words.extend((0..required_usize(ty, "elementCount")).map(|i| 4 * i)),
        "matrix" => {}
        _ => return Vec::new(),
    }
    if !prefix.is_empty() {
        if words.len() * 4 < field.size {
            field.words = words.clone();
        }
        out.push(field);
    }
    words
}

fn generate_wgpu_structs(
    layout: &Value,
    size: usize,
    alignment: usize,
    abi: &AbiReflection<'_>,
    generated: &mut HashSet<String>,
    output: &mut String,
) {
    let name = required_string(layout, "name");
    if generated.contains(name) {
        return;
    }
    if abi.rust_types.contains_key(name) {
        generated.insert(name.to_owned());
        let rust_type = abi.rust_types[name];
        output.push_str(&format!(
            "    const _: () = {{\n        assert!(::std::mem::size_of::<{rust_type}>() == {size});\n"
        ));
        for field in required(layout, "fields")
            .as_array()
            .expect("reflected WGSL struct fields")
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
        .expect("reflected WGSL struct fields")
    {
        let field_type = required(field, "type");
        match required_string(field_type, "kind") {
            "struct" => {
                let fsize = required_usize(required(field, "binding"), "size");
                let falign = reflected_uniform_alignment(field_type).unwrap_or(4);
                generate_wgpu_structs(field_type, fsize, falign, abi, generated, output);
            }
            "array" => {
                let element = required(field_type, "elementType");
                if required_string(element, "kind") == "struct" {
                    let stride = required_usize(field_type, "uniformStride");
                    let ealign = reflected_uniform_alignment(element).unwrap_or(4);
                    generate_wgpu_structs(element, stride, ealign, abi, generated, output);
                }
            }
            _ => {}
        }
    }
    assert!(
        generated.insert(name.to_owned()),
        "duplicate reflected WGSL struct `{name}`"
    );
    let align = alignment.max(1);
    let fields = layout
        .get("fields")
        .and_then(Value::as_array)
        .expect("reflected WGSL struct has no fields array");
    // A reflected array may exceed Rust's 32-element limit for derived Default.
    let mut defaults = Vec::new();
    let mut large_array = false;
    let mut struct_str = format!(
        "    #[repr(C, align({align}))]\n    #[derive(Clone, Copy, Debug, PartialEq)]\n    pub struct {name} {{\n"
    );
    let mut end = 0usize;
    let mut padding = 0usize;
    let mut assertions = String::new();
    let mut ctor_args = Vec::new();
    let mut ctor_inits = Vec::new();
    let mut add_padding =
        |layout: &mut String, ctor: &mut Vec<String>, defaults: &mut Vec<String>, pad: usize| {
            layout.push_str(&format!("        _padding_{padding}: [u8; {pad}],\n"));
            let init = format!("_padding_{padding}: [0; {pad}]");
            defaults.push(init.clone());
            ctor.push(init);
            padding += 1;
        };
    for field in fields {
        let field_name = rust_identifier(required_string(field, "name"));
        let binding = required(field, "binding");
        let offset = required_usize(binding, "offset");
        let field_size = required_usize(binding, "size");
        assert!(offset >= end, "overlapping reflected fields in {name}");
        if offset > end {
            add_padding(
                &mut struct_str,
                &mut ctor_inits,
                &mut defaults,
                offset - end,
            );
            large_array |= offset - end > 32;
        }
        let rust_type = abi
            .enum_fields
            .get(name)
            .and_then(|fs| fs.get(field_name))
            .map(|en| abi.rust_types.get(en).copied().unwrap_or(en).to_owned())
            .unwrap_or_else(|| {
                reflected_rust_type(required(field, "type"), field_size, &abi.rust_types)
            });
        struct_str.push_str(&format!("        pub {field_name}: {rust_type},\n"));
        assertions.push_str(&format!(
            "        assert!(::std::mem::offset_of!({name}, {field_name}) == {offset});\n"
        ));
        let ty = required(field, "type");
        if required_string(ty, "kind") == "array" && required_usize(ty, "elementCount") > 32 {
            large_array = true;
            defaults.push(format!(
                "{field_name}: ::std::array::from_fn(|_| Default::default())"
            ));
        } else {
            defaults.push(format!("{field_name}: Default::default()"));
        }
        ctor_args.push(format!("{field_name}: {rust_type}"));
        ctor_inits.push(field_name.to_owned());
        end = offset + field_size;
    }
    let aligned_size = size.next_multiple_of(align);
    assert!(
        aligned_size >= end,
        "reflected size of {name} is smaller than its fields"
    );
    if aligned_size > end {
        add_padding(
            &mut struct_str,
            &mut ctor_inits,
            &mut defaults,
            aligned_size - end,
        );
        large_array |= aligned_size - end > 32;
    }
    struct_str.push_str("    }\n");
    if large_array {
        struct_str.push_str(&format!(
            "    impl Default for {name} {{ fn default() -> Self {{ Self {{ {} }} }} }}\n",
            defaults.join(", ")
        ));
    } else {
        struct_str.insert_str(0, "    #[derive(Default)]\n");
    }
    struct_str.push_str(&format!("    impl {name} {{\n"));
    if ctor_args.len() <= 16 {
        struct_str.push_str(&format!(
            "        pub const fn new({}) -> Self {{\n            Self {{ {} }}\n        }}\n",
            ctor_args.join(", "),
            ctor_inits.join(", ")
        ));
    }
    struct_str.push_str(
        "        pub fn as_bytes(&self) -> &[u8] {\n            unsafe { ::std::slice::from_raw_parts((self as *const Self).cast::<u8>(), ::std::mem::size_of::<Self>()) }\n        }\n    }\n",
    );
    struct_str.push_str(&format!(
        "    const _: () = {{\n        assert!(::std::mem::size_of::<{name}>() == {aligned_size});\n        assert!(::std::mem::align_of::<{name}>() == {align});\n{assertions}    }};\n"
    ));
    output.push_str(&struct_str);
}
