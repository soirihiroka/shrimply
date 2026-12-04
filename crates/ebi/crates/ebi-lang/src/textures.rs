//! The typed registry adapts the same pure operations used by retained sampling.
use crate::{
    native::configuration_builtin,
    prelude::{Builtin, Execution, parameter},
};
use ebi_core::{
    BindingKind, FnCapabilities, FnCapability, FunctionParameter, ListLength, Signature, Type,
    Unit, code::values::Native, math::texture::Op,
};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShaderTarget {
    Source,
    Texture,
    Material,
}

pub(crate) fn register(out: &mut Vec<Builtin>) {
    out.push(configuration_builtin(Native::Texture(Op::Texture)));
    let number = Type::Numeric(Unit::Number);
    let (material, material_documentation) = ebi_core::material::Op::Shader.declaration();
    for (name, documentation, result, target) in [
        (
            Op::Shader.name(),
            Op::Shader.documentation(),
            Type::union([Type::Texture, Type::Shader]).expect("shader outputs"),
            ShaderTarget::Texture,
        ),
        (
            "shader_wgsl",
            "Compile an Ebi pixel shader to a standalone WGSL compute shader.",
            Type::String,
            ShaderTarget::Source,
        ),
        (
            material,
            material_documentation,
            ebi_core::Material::ty(),
            ShaderTarget::Material,
        ),
    ] {
        let mut parameters = vec![];
        if target == ShaderTarget::Texture {
            parameters.push(parameter(
                "size",
                Type::List(Box::new(number.clone()), ListLength::Exact(2)),
                false,
            ));
        }
        parameters.push(parameter(
            "shader",
            Type::Function(Signature {
                capabilities: shader_capabilities(),
                mutates: false,
                generics: vec![],
                default_count: 0,
                parameters: vec![FunctionParameter {
                    name: "ctx".into(),
                    ty: context_type(),
                    kind: BindingKind::Let,
                }],
                result: Box::new(Type::Color),
            }),
            true,
        ));
        out.push(Builtin {
            name,
            documentation,
            parameters,
            result,
            execute: Execution::Shader { target },
            check: |builtin, actual| match builtin.execute {
                Execution::Shader {
                    target: ShaderTarget::Texture,
                } => Ok(ebi_core::math::texture::shader::output_type(
                    actual.first() != Some(&Type::Unit),
                )),
                _ => Ok(builtin.result.clone()),
            },
            state_effect: false,
            timing: Default::default(),
            content: Default::default(),
        });
    }
}

pub(crate) const CONTEXT_FIELDS: [(&str, ShaderType, &str); 6] = [
    ("u", ShaderType::Number, "uv.x"),
    ("v", ShaderType::Number, "uv.y"),
    ("uv", ShaderType::List(2), "array<f32, 2>(uv.x, uv.y)"),
    (
        "resolution",
        ShaderType::List(2),
        "array<f32, 2>(f32(size.x), f32(size.y))",
    ),
    ("aspect", ShaderType::Number, "f32(size.x) / f32(size.y)"),
    ("dpi", ShaderType::Number, "dpi"),
];

pub(crate) fn context_type() -> Type {
    let number = Type::Numeric(Unit::Number);
    Type::Record(
        CONTEXT_FIELDS
            .into_iter()
            .map(|(name, ty, _)| {
                (
                    name.into(),
                    match ty {
                        ShaderType::List(count) => {
                            Type::List(Box::new(number.clone()), ListLength::Exact(count))
                        }
                        _ => number.clone(),
                    },
                )
            })
            .collect(),
    )
}

fn shader_capabilities() -> FnCapabilities {
    let mut allowed = FnCapabilities::default();
    allowed.insert(FnCapability::Sig);
    allowed
}

pub(crate) fn pixel_shader(signature: &Signature) -> bool {
    shader_function(signature)
        && signature.default_count == 0
        && matches!(signature.parameters.as_slice(), [parameter]
            if parameter.kind == BindingKind::Let && shader_type(&parameter.ty) == Some(ShaderType::Context))
        && *signature.result == Type::Color
}

pub(crate) fn shader_function(signature: &Signature) -> bool {
    shader_capabilities().allows(signature.capabilities)
        && !signature.mutates
        && signature.generics.is_empty()
        && signature.parameters.iter().all(|parameter| {
            matches!(parameter.kind, BindingKind::Let | BindingKind::Sig)
                && shader_type(&parameter.ty).is_some()
        })
        && shader_type(&signature.result).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShaderType {
    Number,
    Bool,
    Color,
    List(usize),
    Context,
}

pub(crate) fn shader_type(ty: &Type) -> Option<ShaderType> {
    match ty {
        Type::Bool => Some(ShaderType::Bool),
        Type::Color => Some(ShaderType::Color),
        Type::Record(_) if ty == &context_type() => Some(ShaderType::Context),
        Type::List(inner, ListLength::Exact(count))
            if (1..=ebi_core::math::texture::shader::MAX_INPUT_COMPONENTS).contains(count)
                && ebi_core::math::operations::scalar_unit(inner) == Some(Unit::Number) =>
        {
            Some(ShaderType::List(*count))
        }
        _ if ebi_core::math::operations::scalar_unit(ty) == Some(Unit::Number) => {
            Some(ShaderType::Number)
        }
        _ => None,
    }
}

pub(crate) fn methods() -> &'static [Builtin] {
    static METHODS: OnceLock<Vec<Builtin>> = OnceLock::new();
    METHODS.get_or_init(|| {
        Op::ALL
            .into_iter()
            .filter(|operation| !matches!(operation, Op::Texture | Op::Shader))
            .map(|op| configuration_builtin(Native::Texture(op)))
            .collect()
    })
}
pub(crate) fn methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    methods().iter().filter(move |method| {
        method
            .parameters
            .first()
            .is_some_and(|parameter| parameter.ty.accepts(receiver))
    })
}
