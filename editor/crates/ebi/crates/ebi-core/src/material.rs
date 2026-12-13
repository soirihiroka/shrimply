//! Authored Box surface materials and their retained native constructors.

use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};

use crate::{Color, Fraction, List, Type, Unit, Value, math};

const MAX_SHADER_BYTES: usize = 32 * 1024;
const INPUT_COUNT: usize = 4;
pub const SHADER_INPUT_COMPONENTS: usize = INPUT_COUNT * 4;

define_string_enum! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(rename_all = "lowercase")]
    pub enum CornerStyle ("corner_style") {
        #[default]
        Round => "round",
        Continuous => "continuous",
    }
}

impl CornerStyle {
    pub fn is_round(&self) -> bool {
        *self == Self::Round
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Material {
    Glass {
        blur: f32,
        refraction: f32,
        tint: Color,
    },
    Shader {
        source: Arc<str>,
        inputs: [[f32; 4]; INPUT_COUNT],
        backdrop: bool,
        /// Estimated operations per fragment from the checked Ebi GPU compiler.
        #[serde(default)]
        work: usize,
    },
    Paper {
        color: Color,
        grain: f32,
        scale: f32,
        #[serde(default)]
        seed: f32,
    },
    Eggshell {
        color: Color,
        grain: f32,
        scale: f32,
    },
    Marble {
        color: Color,
        vein: Color,
        contrast: f32,
        scale: f32,
    },
    Hatches {
        color: Color,
        density: f32,
        angle: f32,
        width: f32,
        crosshatch: bool,
        length: f32,
        roughness: f32,
    },
}

macro_rules! mat_field {
    (@ty num($unit:expr, $range:expr, $def:expr)) => { Type::num($unit) };
    (@ty color($name:expr, $alpha:expr)) => { Type::Color };
    (@ty bool($def:expr)) => { Type::Bool };

    (@parse $v:expr, $field:ident, num($unit:expr, $range:expr, $def:expr)) => {
        parse_scalar($v, stringify!($field), $unit, $range)?
    };
    (@parse $v:expr, $field:ident, color($name:expr, $alpha:expr)) => {
        parse_color($v, stringify!($field))?
    };
    (@parse $v:expr, $field:ident, bool($def:expr)) => { $v.boolean()? };

    (@val $field:ident, num($unit:expr, $range:expr, $def:expr)) => {
        Value::num(math::functions::approximate(f64::from(*$field))?, $unit)
    };
    (@val $field:ident, color($name:expr, $alpha:expr)) => { Value::Color($field.clone()) };
    (@val $field:ident, bool($def:expr)) => { Value::Bool(*$field) };

    (@def num($unit:expr, $range:expr, $def:expr)) => { Ok::<Value, String>(Value::num($def, $unit)) };
    (@def color($name:expr, $alpha:expr)) => {
        Color::parse($name).map(|c| Value::Color(Color(c.0.with_alpha($alpha))))
    };
    (@def bool($def:expr)) => { Ok::<Value, String>(Value::Bool($def)) };
}

macro_rules! define_standard_materials {
    ($( $variant:ident ($tag:literal) { $( $field:ident : $kind:ident ( $($arg:expr),+ ) ),+ $(,)? } ),+ $(,)?) => {
        fn parse_standard(tag: &str, fields: &[Value]) -> Result<Option<Material>, String> {
            match (tag, fields) {
                $( ($tag, [$($field),+]) => Ok(Some(Material::$variant {
                    $( $field: mat_field!(@parse $field, $field, $kind($($arg),+)) ),+
                })), )+
                _ => Ok(None),
            }
        }
        fn value_standard(material: &Material) -> Result<Option<(Op, Vec<Value>)>, String> {
            match material {
                $( Material::$variant { $($field),+ } => Ok(Some((Op::$variant, vec![
                    $( mat_field!(@val $field, $kind($($arg),+)) ),+
                ]))), )+
                _ => Ok(None),
            }
        }
        fn parameters_standard(op: Op) -> Option<Vec<(&'static str, Type, bool)>> {
            match op {
                $( Op::$variant => Some(vec![
                    $( (stringify!($field), mat_field!(@ty $kind($($arg),+)), false) ),+
                ]), )+
                _ => None,
            }
        }
        fn execute_standard(op: Op, args: &imbl::OrdMap<String, Value>) -> Result<Option<Vec<Value>>, String> {
            match op {
                $( Op::$variant => Ok(Some(vec![
                    $( match args.get(stringify!($field)) {
                        Some(v) => v.clone(),
                        None => mat_field!(@def $kind($($arg),+))?,
                    } ),+
                ])), )+
                _ => Ok(None),
            }
        }
    };
}

define_standard_materials! {
    Glass ("glass") {
        blur: num(Unit::Length, 0.0..=f32::MAX, 4.into()),
        refraction: num(Unit::Length, 0.0..=f32::MAX, 3.into()),
        tint: color("light1", Fraction::new(48u64, 255u64)),
    },
    Paper ("paper") {
        color: color("light2", 1.into()),
        grain: num(Unit::Number, 0.0..=1.0, Fraction::new(1u64, 2u64)),
        scale: num(Unit::Number, 0.01..=100.0, 1.into()),
        seed: num(Unit::Number, 0.0..=16_777_215.0, 0.into()),
    },
    Eggshell ("eggshell") {
        color: color("light2", 1.into()),
        grain: num(Unit::Number, 0.0..=1.0, Fraction::new(1u64, 2u64)),
        scale: num(Unit::Number, 0.01..=100.0, 1.into()),
    },
    Marble ("marble") {
        color: color("light1", 1.into()),
        vein: color("light5", 1.into()),
        contrast: num(Unit::Number, 0.0..=1.0, Fraction::new(7u64, 20u64)),
        scale: num(Unit::Number, 0.01..=100.0, 1.into()),
    },
    Hatches ("hatches") {
        color: color("dark4", Fraction::new(18u64, 25u64)),
        density: num(Unit::Number, 0.01..=1000.0, 50.into()),
        angle: num(Unit::Angle, -f32::MAX..=f32::MAX, 45.into()),
        width: num(Unit::Length, 0.0..=100.0, Fraction::new(9u64, 20u64)),
        crosshatch: bool(true),
        length: num(Unit::Length, 1.0..=1000.0, 24.into()),
        roughness: num(Unit::Number, 0.0..=1.0, Fraction::new(4u64, 5u64)),
    },
}

impl Material {
    pub fn ty() -> Type {
        material_type().as_ref().clone()
    }

    pub fn from_value(value: &Value) -> Result<Self, String> {
        let Value::Variant { ty, tag, fields } = value else {
            return Err("material requires a Material constructor".into());
        };
        if ty.as_ref() != material_type().as_ref() {
            return Err("material requires a Material constructor".into());
        }
        if let Some(material) = parse_standard(tag.as_str(), fields.as_ref())? {
            return Ok(material);
        }
        match (tag.as_str(), fields.as_ref()) {
            ("shader", [Value::String(source), inputs, backdrop, work]) => {
                validate_shader_source(source)?;
                let inputs = inputs.list()?;
                if inputs.len() != SHADER_INPUT_COMPONENTS {
                    return Err("invalid packed Material.shader inputs".into());
                }
                let mut params = [[0.0; 4]; INPUT_COUNT];
                for (slot, input) in params.iter_mut().flatten().zip(inputs.iter()) {
                    let bits = u32::try_from(input.number()?.usize()?)
                        .map_err(|_| "invalid packed Material.shader input")?;
                    *slot = f32::from_bits(bits);
                    if !slot.is_finite() {
                        return Err("invalid packed Material.shader input".into());
                    }
                }
                Ok(Self::Shader {
                    source: source.clone(),
                    inputs: params,
                    backdrop: backdrop.boolean()?,
                    work: work.number()?.usize()?,
                })
            }
            _ => Err(format!("invalid Material.{tag} value")),
        }
    }

    pub fn value(&self) -> Result<Value, String> {
        let (op, fields) = match value_standard(self)? {
            Some(pair) => pair,
            None => match self {
                Self::Shader { source, inputs, backdrop, work } => (
                    Op::Shader,
                    vec![
                        Value::String(source.clone()),
                        packed_values(inputs),
                        Value::Bool(*backdrop),
                        Value::scalar(*work),
                    ],
                ),
                _ => unreachable!("standard material"),
            },
        };
        Ok(op.value(fields))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    Glass,
    Shader,
    Paper,
    Eggshell,
    Marble,
    Hatches,
}

impl Op {
    pub const ALL: [Self; 6] = [
        Self::Glass,
        Self::Shader,
        Self::Paper,
        Self::Eggshell,
        Self::Marble,
        Self::Hatches,
    ];

    pub fn declaration(self) -> (&'static str, &'static str) {
        match self {
            Self::Glass => (
                "Material.glass",
                "Blur, refract and tint the previously drawn scene inside a Box.",
            ),
            Self::Paper => (
                "Material.paper",
                "Draw smooth matte paper with fine pulp fibers and subtle grain. Animate seed to blend between repeatable patterns.",
            ),
            Self::Eggshell => (
                "Material.eggshell",
                "Draw a softly textured eggshell finish with a base color. Grain controls contrast from 0 to 1. Scale changes the texture size from 0.01 to 100.",
            ),
            Self::Marble => (
                "Material.marble",
                "Draw still, softly veined stone with a base color and vein color. Contrast sets vein strength and scale sets the size of the pattern.",
            ),
            Self::Hatches => (
                "Material.hatches",
                "Draw overlapping bundles of fine ink strokes. Density is measured in lines per 100 points. Roughness varies stroke direction. Crosshatch alternates between perpendicular directions.",
            ),
            Self::Shader => (
                "Material.shader",
                "Use an Ebi GPU function from ShaderContext to Color as a Box surface. The function runs directly in the surface render pass.",
            ),
        }
    }

    fn tag(self) -> &'static str {
        self.declaration()
            .0
            .split_once('.')
            .expect("qualified material constructor")
            .1
    }

    fn parameters(self) -> Vec<(&'static str, Type, bool)> {
        parameters_standard(self).unwrap_or_else(|| {
            vec![
                ("source", Type::String, true),
                ("inputs", Type::vec(Type::number(), SHADER_INPUT_COMPONENTS), false),
                ("backdrop", Type::Bool, false),
                ("work", Type::number(), true),
            ]
        })
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        let parameters = if self == Self::Shader {
            vec![
                ("wgsl", Type::String, true),
                ("dpi", Type::number(), true),
                ("work", Type::number(), true),
                ("inputs", Type::Unknown, false),
            ]
        } else {
            self.parameters()
        };
        (parameters, Material::ty())
    }

    fn value(self, fields: Vec<Value>) -> Value {
        Value::Variant {
            ty: material_type().clone(),
            tag: self.tag().into(),
            fields: fields.into(),
        }
    }

    pub fn execute(self, args: &imbl::OrdMap<String, Value>) -> Result<Value, String> {
        if let Some(fields) = execute_standard(self, args)? {
            let value = self.value(fields);
            Material::from_value(&value)?;
            return Ok(value);
        }
        let Some(Value::String(source)) = args.get("wgsl") else {
            return Err("Material.shader needs a compiled GPU function".into());
        };
        validate_shader_source(source)?;
        let work = args
            .get("work")
            .ok_or("a compiled material shader needs work evidence")?;
        let components =
            crate::math::texture::shader::packed_inputs(args, SHADER_INPUT_COMPONENTS)?;
        let mut inputs = [[0.0; 4]; INPUT_COUNT];
        for (slot, component) in inputs.iter_mut().flatten().zip(components) {
            *slot = component;
        }
        Ok(self.value(vec![
            Value::String(source.clone()),
            packed_values(&inputs),
            Value::Bool(false),
            work.clone(),
        ]))
    }
}

fn material_type() -> &'static Arc<Type> {
    static MATERIAL: OnceLock<Arc<Type>> = OnceLock::new();
    MATERIAL.get_or_init(|| {
        Arc::new(Type::Enum {
            name: "Material".into(),
            variants: Op::ALL
                .into_iter()
                .map(|op| {
                    (
                        op.tag().into(),
                        op.parameters().into_iter().map(|(_, ty, _)| ty).collect(),
                    )
                })
                .collect(),
        })
    })
}

fn packed_values(inputs: &[[f32; 4]; INPUT_COUNT]) -> Value {
    // Preserve every finite f32, including subnormal values, through Ebi's
    // exact rational transport without converting floats back to fractions.
    Value::List(List::typed(
        Type::number(),
        inputs
            .iter()
            .flatten()
            .map(|value| Value::scalar(u64::from(value.to_bits())))
            .collect(),
    ))
}

fn validate_shader_source(source: &str) -> Result<(), String> {
    if source.trim().is_empty() || source.len() > MAX_SHADER_BYTES {
        return Err(format!(
            "Material.shader source must have 1 to {MAX_SHADER_BYTES} bytes of WGSL"
        ));
    }
    Ok(())
}

fn parse_scalar(
    value: &Value,
    name: &str,
    unit: Unit,
    range: std::ops::RangeInclusive<f32>,
) -> Result<f32, String> {
    let number = value.number()?;
    let value = math::to_f64(number.value)?;
    if number.unit != unit
        || !(f64::from(*range.start())..=f64::from(*range.end())).contains(&value)
    {
        return Err(format!("Material {name} must be finite and in {range:?}"));
    }
    Ok(value as f32)
}

fn parse_color(value: &Value, name: &str) -> Result<Color, String> {
    match value {
        Value::Color(color) if color.has_valid_channels() => Ok(color.clone()),
        _ => Err(format!("Material {name} must be a valid Color")),
    }
}
