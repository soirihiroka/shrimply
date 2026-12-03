//! The typed registry adapts the same pure operations used by retained sampling.
use crate::{
    native,
    prelude::{Builtin, Execution, parameter},
};
use ebi_core::{
    BindingKind, FunctionParameter, ListLength, Signature, Type, Unit, code::values::Native,
    math::texture::Op,
};
use std::sync::OnceLock;
fn builtin(operation: Op) -> Builtin {
    let native = Native::Texture(operation);
    let (parameters, result) = native.signature();
    let mut builtin = Builtin::pure(
        native.name(),
        native.documentation(),
        parameters
            .into_iter()
            .map(|(name, ty, required)| parameter(name, ty, required))
            .collect(),
        result,
        native::configuration,
    );
    builtin.check = check;
    builtin
}
fn check(builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    let actuals = builtin
        .parameters
        .iter()
        .zip(actuals)
        .filter(|(_, ty)| **ty != Type::Unit)
        .map(|(parameter, ty)| (parameter.name.to_string(), ty.clone()))
        .collect();
    Native::from_name(builtin.name)
        .expect("registered texture operation")
        .check(&actuals)
}
pub(crate) fn register(out: &mut Vec<Builtin>) {
    out.push(builtin(Op::Texture));
    let number = Type::Numeric(Unit::Number);
    let shader = Type::Function(Signature {
        capabilities: Default::default(),
        mutates: false,
        generics: Vec::new(),
        default_count: 0,
        parameters: ["u", "v"]
            .map(|name| FunctionParameter {
                name: name.into(),
                ty: number.clone(),
                kind: BindingKind::Let,
            })
            .into(),
        result: Box::new(Type::Color),
    });
    for (name, documentation, result, bake) in [
        (
            Op::Shader.name(),
            Op::Shader.documentation(),
            Type::Texture,
            true,
        ),
        (
            "shader_wgsl",
            "Compile a pure Ebi pixel shader to a standalone WGSL compute shader.",
            Type::String,
            false,
        ),
    ] {
        let mut parameters = vec![];
        if bake {
            parameters.push(parameter(
                "size",
                Type::List(Box::new(number.clone()), ListLength::Exact(2)),
                true,
            ));
        }
        parameters.push(parameter("shader", shader.clone(), true));
        if bake {
            parameters.push(parameter("inputs", Type::Unknown, false));
        }
        out.push(Builtin {
            name,
            documentation,
            parameters,
            result,
            execute: Execution::Shader { bake },
            check: check_shader,
            state_effect: false,
            timing: Default::default(),
            content: Default::default(),
        });
    }
}

pub(crate) fn pixel_shader(signature: &Signature) -> bool {
    shader_function(signature)
        && signature.parameters.len() >= 2
        && signature.parameters[..2]
            .iter()
            .all(|parameter| parameter.ty == Type::Numeric(Unit::Number))
        && *signature.result == Type::Color
}

pub(crate) fn shader_function(signature: &Signature) -> bool {
    signature.capabilities.is_pure()
        && !signature.mutates
        && signature.generics.is_empty()
        && signature.default_count == 0
        && signature.parameters.iter().all(|parameter| {
            parameter.kind == BindingKind::Let && shader_type(&parameter.ty).is_some()
        })
        && shader_type(&signature.result).is_some()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShaderType {
    Number,
    Bool,
    Color,
    List(usize),
}

pub(crate) fn shader_type(ty: &Type) -> Option<ShaderType> {
    match ty {
        Type::Bool => Some(ShaderType::Bool),
        Type::Color => Some(ShaderType::Color),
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

fn check_shader(builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    if let [_, Type::Function(signature), inputs] = actuals {
        let parameters = &signature.parameters[2..];
        if let Type::Record(fields) = inputs {
            if let Some(extra) = fields
                .keys()
                .find(|name| !parameters.iter().any(|p| &p.name == *name))
            {
                return Err(format!("unknown shader input '{extra}'"));
            }
            for parameter in parameters {
                let actual = fields
                    .get(&parameter.name)
                    .ok_or_else(|| format!("missing shader input '{}'", parameter.name))?;
                if shader_type(actual) != shader_type(&parameter.ty)
                    || !parameter.ty.accepts(actual)
                {
                    return Err(format!(
                        "shader input '{}' requires {}, found {actual}",
                        parameter.name, parameter.ty
                    ));
                }
            }
        } else if *inputs != Type::Unit || !parameters.is_empty() {
            return Err("supply trailing shader parameters by name in the inputs record".into());
        }
    }
    Ok(builtin.result.clone())
}
pub(crate) fn methods() -> &'static [Builtin] {
    static METHODS: OnceLock<Vec<Builtin>> = OnceLock::new();
    METHODS.get_or_init(|| {
        Op::ALL
            .into_iter()
            .filter(|operation| !matches!(operation, Op::Texture | Op::Shader))
            .map(builtin)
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
