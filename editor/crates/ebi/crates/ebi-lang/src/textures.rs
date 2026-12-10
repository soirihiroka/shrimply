//! The typed registry adapts the same pure operations used by retained sampling.
use crate::{
    native::configuration_builtin,
    prelude::{Builtin, Execution, parameter},
};
use ebi_core::math::mesh_shader::{Input, Stage};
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
    Mesh(Stage),
}

pub(crate) fn register(out: &mut Vec<Builtin>) {
    out.push(configuration_builtin(Native::Texture(Op::Texture)));
    let number = Type::Numeric(Unit::Number);
    let (material, material_documentation) = ebi_core::material::Op::Shader.declaration();
    let targets = [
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
    ];
    for (name, documentation, result, target) in targets {
        let mut parameters = vec![];
        if target == ShaderTarget::Texture {
            parameters.push(parameter(
                "size",
                Type::List(Box::new(number.clone()), ListLength::Exact(2)),
                false,
            ));
        }
        parameters.push(parameter("shader", target.function_type(), true));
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

impl ShaderTarget {
    pub(crate) fn mesh_parameter(constructor: &str, name: &str) -> Option<Stage> {
        (constructor == "Mesh3D")
            .then(|| {
                Stage::ALL
                    .into_iter()
                    .find(|stage| stage.parameter() == name)
            })
            .flatten()
    }

    pub(crate) fn function_type(self) -> Type {
        Type::Function(Signature {
            capabilities: shader_capabilities(),
            mutates: false,
            generics: vec![],
            default_count: 0,
            parameters: vec![FunctionParameter {
                name: "ctx".into(),
                ty: self.context(),
                kind: BindingKind::Let,
            }],
            result: Box::new(self.result()),
        })
    }

    pub(crate) fn context(self) -> Type {
        match self {
            Self::Mesh(stage) => mesh_context(stage),
            _ => context_type(),
        }
    }

    pub(crate) fn result(self) -> Type {
        match self {
            Self::Mesh(Stage::Vertex) => {
                ebi_core::math::projection::vector_type(Type::Numeric(Unit::Length), 3)
            }
            Self::Mesh(Stage::GenerateVertices) => Type::Record(
                [
                    (
                        "position".into(),
                        ebi_core::math::projection::vector_type(Type::Numeric(Unit::Length), 3),
                    ),
                    (
                        "normal".into(),
                        ebi_core::math::projection::vector_type(Type::Numeric(Unit::Number), 3),
                    ),
                ]
                .into(),
            ),
            Self::Mesh(Stage::GenerateTriangles) => {
                ebi_core::math::projection::vector_type(Type::Numeric(Unit::Number), 3)
            }
            _ => Type::Color,
        }
    }

    pub(crate) fn varying(self, signature: &Signature) -> Option<Input> {
        let input = match (
            self,
            signature.result.as_ref(),
            signature.parameters.as_slice(),
        ) {
            (Self::Mesh(Stage::Vertex), Type::Record(fields), [_])
                if fields.len() == 2 && fields.get("position") == Some(&self.result()) =>
            {
                input_layout(fields.get("varying")?)
            }
            (Self::Mesh(Stage::Fragment), Type::Color, [_, varying])
                if varying.kind == BindingKind::Let =>
            {
                input_layout(&varying.ty)
            }
            _ => None,
        };
        input.filter(|input| !input.has_texture())
    }

    pub(crate) fn accepts(self, signature: &Signature) -> bool {
        let Some(context) = signature.parameters.first() else {
            return false;
        };
        if !shader_function(signature)
            || signature.default_count != 0
            || context.kind != BindingKind::Let
            || context.ty != self.context()
        {
            return false;
        }
        (signature.parameters.len() == 1 && *signature.result == self.result())
            || self.varying(signature).is_some()
    }
}

pub(crate) fn mesh_context(stage: Stage) -> Type {
    if stage.generated() {
        return Type::Record(
            ["index", "triangle_count", "vertex_count"]
                .map(|name| (name.into(), Type::Numeric(Unit::Number)))
                .into(),
        );
    }
    let point = |unit| ebi_core::math::projection::vector_type(Type::Numeric(unit), 3);
    let mut fields = std::collections::BTreeMap::from([
        ("position".into(), point(Unit::Length)),
        ("normal".into(), point(Unit::Number)),
    ]);
    if stage == Stage::Fragment {
        fields.insert("front_facing".into(), Type::Bool);
        fields.insert("pixel_size".into(), Type::Numeric(Unit::Length));
    }
    Type::Record(fields)
}

pub(crate) fn input_layout(ty: &Type) -> Option<Input> {
    Some(match ty {
        Type::Bool => Input::Bool,
        Type::Color => Input::Color,
        Type::Texture => Input::Texture,
        Type::String | Type::StringLiteral(_) => Input::String,
        Type::Record(fields) => Input::Record(
            fields
                .iter()
                .map(|(name, ty)| Some((name.clone(), input_layout(ty)?)))
                .collect::<Option<_>>()?,
        ),
        Type::List(inner, ListLength::Exact(count)) if *count != 0 => {
            Input::List(Box::new(input_layout(inner)?), *count)
        }
        Type::List(inner, ListLength::Unknown) => {
            Input::DynamicList(Box::new(input_layout(inner)?))
        }
        Type::Array(inner) => Input::Array(Box::new(input_layout(inner)?)),
        Type::Option(inner) => Input::Optional(Box::new(input_layout(inner)?)),
        Type::Fraction => Input::Scalar(Unit::Number),
        _ => Input::Scalar(ebi_core::math::operations::scalar_unit(ty)?),
    })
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ShaderType {
    Number,
    Bool,
    Color,
    Texture,
    List(usize),
    Context,
    Record(Vec<(String, ShaderType)>),
    Sequence(Box<ShaderType>, usize),
    String,
    Array(Box<Input>),
    Optional(Box<ShaderType>),
}

pub(crate) fn shader_type(ty: &Type) -> Option<ShaderType> {
    Some(match ty {
        Type::Record(_) if ty == &context_type() => ShaderType::Context,
        _ => input_layout(ty)?.into(),
    })
}

impl From<Input> for ShaderType {
    fn from(input: Input) -> Self {
        match input {
            Input::Scalar(_) => Self::Number,
            Input::Bool => Self::Bool,
            Input::Color => Self::Color,
            Input::Texture => Self::Texture,
            Input::String => Self::String,
            Input::Array(item) | Input::DynamicList(item) => Self::Array(item),
            Input::Optional(item) => Self::Optional(Box::new((*item).into())),
            Input::Record(fields) => Self::Record(
                fields
                    .into_iter()
                    .map(|(name, field)| (name, field.into()))
                    .collect(),
            ),
            Input::List(item, count) => match *item {
                Input::Scalar(_) => Self::List(count),
                item => Self::Sequence(Box::new(item.into()), count),
            },
        }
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
