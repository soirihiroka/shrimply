//! Authored Box surface materials and their retained native constructors.

use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};

use crate::{Color, Fraction, List, ListLength, Number, Type, Unit, Value, math};

const MAX_SHADER_BYTES: usize = 32 * 1024;
const INPUT_COUNT: usize = 4;
pub const SHADER_INPUT_COMPONENTS: usize = INPUT_COUNT * 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CornerStyle {
    #[default]
    Round,
    Continuous,
}

impl CornerStyle {
    pub fn ty() -> Type {
        Type::string_choices(["round", "continuous"])
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "round" => Ok(Self::Round),
            "continuous" => Ok(Self::Continuous),
            _ => Err(format!(
                "unknown corner_style {value:?}; use round or continuous"
            )),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Round => "round",
            Self::Continuous => "continuous",
        }
    }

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
    Ripple {
        tint: Color,
        origin: [f32; 2],
        progress: f32,
        grain: f32,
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
        match (tag.as_str(), fields.as_ref()) {
            ("glass", [blur, refraction, tint]) => Ok(Self::Glass {
                blur: scalar(blur, "blur", Unit::Length, 0.0..=f32::MAX)?,
                refraction: scalar(refraction, "refraction", Unit::Length, 0.0..=f32::MAX)?,
                tint: color(tint, "tint")?,
            }),
            ("ripple", [tint, origin, progress, grain]) => Ok(Self::Ripple {
                tint: color(tint, "tint")?,
                origin: vector(origin, "origin", 0.0..=1.0)?,
                progress: scalar(progress, "progress", Unit::Number, 0.0..=1.0)?,
                grain: scalar(grain, "grain", Unit::Number, 0.0..=1.0)?,
            }),
            ("paper" | "eggshell", [base, grain, scale, variation @ ..])
                if variation.len() == usize::from(tag == "paper") =>
            {
                let color = color(base, "color")?;
                let grain = scalar(grain, "grain", Unit::Number, 0.0..=1.0)?;
                let scale = scalar(scale, "scale", Unit::Number, 0.01..=100.0)?;
                Ok(if let [seed] = variation {
                    Self::Paper {
                        color,
                        grain,
                        scale,
                        seed: scalar(seed, "seed", Unit::Number, 0.0..=16_777_215.0)?,
                    }
                } else {
                    Self::Eggshell {
                        color,
                        grain,
                        scale,
                    }
                })
            }
            ("marble", [base, vein, contrast, scale]) => Ok(Self::Marble {
                color: color(base, "color")?,
                vein: color(vein, "vein")?,
                contrast: scalar(contrast, "contrast", Unit::Number, 0.0..=1.0)?,
                scale: scalar(scale, "scale", Unit::Number, 0.01..=100.0)?,
            }),
            ("hatches", [ink, density, angle, width, crosshatch, length, roughness]) => {
                Ok(Self::Hatches {
                    color: color(ink, "color")?,
                    density: scalar(density, "density", Unit::Number, 0.01..=1000.0)?,
                    angle: scalar(angle, "angle", Unit::Angle, -f32::MAX..=f32::MAX)?,
                    width: scalar(width, "width", Unit::Length, 0.0..=100.0)?,
                    crosshatch: crosshatch.boolean()?,
                    length: scalar(length, "length", Unit::Length, 1.0..=1000.0)?,
                    roughness: scalar(roughness, "roughness", Unit::Number, 0.0..=1.0)?,
                })
            }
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
        let rgba = |color: &Color| Value::Color(color.clone());
        let numeric = |value: f32, unit| {
            Ok::<_, String>(Value::Number(Number {
                value: math::functions::approximate(f64::from(value))?,
                unit,
            }))
        };
        let (op, fields) = match self {
            Self::Glass {
                blur,
                refraction,
                tint,
            } => (
                Op::Glass,
                vec![
                    numeric(*blur, Unit::Length)?,
                    numeric(*refraction, Unit::Length)?,
                    rgba(tint),
                ],
            ),
            Self::Ripple {
                tint,
                origin,
                progress,
                grain,
            } => (
                Op::Ripple,
                vec![
                    rgba(tint),
                    Value::List(List::typed(
                        Type::Numeric(Unit::Number),
                        origin
                            .iter()
                            .map(|&value| numeric(value, Unit::Number))
                            .collect::<Result<Vec<_>, _>>()?,
                    )),
                    numeric(*progress, Unit::Number)?,
                    numeric(*grain, Unit::Number)?,
                ],
            ),
            Self::Paper {
                color,
                grain,
                scale,
                ..
            }
            | Self::Eggshell {
                color,
                grain,
                scale,
            } => {
                let mut fields = vec![
                    rgba(color),
                    numeric(*grain, Unit::Number)?,
                    numeric(*scale, Unit::Number)?,
                ];
                let op = if let Self::Paper { seed, .. } = self {
                    fields.push(numeric(*seed, Unit::Number)?);
                    Op::Paper
                } else {
                    Op::Eggshell
                };
                (op, fields)
            }
            Self::Marble {
                color,
                vein,
                contrast,
                scale,
            } => (
                Op::Marble,
                vec![
                    rgba(color),
                    rgba(vein),
                    numeric(*contrast, Unit::Number)?,
                    numeric(*scale, Unit::Number)?,
                ],
            ),
            Self::Hatches {
                color,
                density,
                angle,
                width,
                crosshatch,
                length,
                roughness,
            } => (
                Op::Hatches,
                vec![
                    rgba(color),
                    numeric(*density, Unit::Number)?,
                    numeric(*angle, Unit::Angle)?,
                    numeric(*width, Unit::Length)?,
                    Value::Bool(*crosshatch),
                    numeric(*length, Unit::Length)?,
                    numeric(*roughness, Unit::Number)?,
                ],
            ),
            Self::Shader {
                source,
                inputs,
                backdrop,
                work,
            } => (
                Op::Shader,
                vec![
                    Value::String(source.clone()),
                    packed_values(inputs),
                    Value::Bool(*backdrop),
                    Value::Number(Number {
                        value: Fraction::from(*work),
                        unit: Unit::Number,
                    }),
                ],
            ),
        };
        Ok(op.value(fields))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    Glass,
    Ripple,
    Shader,
    Paper,
    Eggshell,
    Marble,
    Hatches,
}

impl Op {
    pub const ALL: [Self; 7] = [
        Self::Glass,
        Self::Ripple,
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
            Self::Ripple => (
                "Material.ripple",
                "Draw tinted press feedback with a normalized origin, progress, and grain.",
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
        let length = Type::Numeric(Unit::Length);
        let number = Type::Numeric(Unit::Number);
        match self {
            Self::Glass => vec![
                ("blur", length.clone(), false),
                ("refraction", length, false),
                ("tint", Type::Color, false),
            ],
            Self::Ripple => vec![
                ("tint", Type::Color, false),
                ("origin", numbers(2), false),
                ("progress", number.clone(), false),
                ("grain", number, false),
            ],
            Self::Paper | Self::Eggshell => {
                let mut parameters = vec![
                    ("color", Type::Color, false),
                    ("grain", number.clone(), false),
                    ("scale", number.clone(), false),
                ];
                if self == Self::Paper {
                    parameters.push(("seed", number, false));
                }
                parameters
            }
            Self::Marble => vec![
                ("color", Type::Color, false),
                ("vein", Type::Color, false),
                ("contrast", number.clone(), false),
                ("scale", number, false),
            ],
            Self::Hatches => vec![
                ("color", Type::Color, false),
                ("density", number.clone(), false),
                ("angle", Type::Numeric(Unit::Angle), false),
                ("width", length.clone(), false),
                ("crosshatch", Type::Bool, false),
                ("length", length, false),
                ("roughness", number, false),
            ],
            Self::Shader => vec![
                ("source", Type::String, true),
                ("inputs", numbers(SHADER_INPUT_COMPONENTS), false),
                ("backdrop", Type::Bool, false),
                ("work", Type::Numeric(Unit::Number), true),
            ],
        }
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        let parameters = if self == Self::Shader {
            let number = Type::Numeric(Unit::Number);
            vec![
                ("wgsl", Type::String, true),
                ("dpi", number.clone(), true),
                ("work", number, true),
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
        let raw = |name: &str, default| args.get(name).cloned().unwrap_or(default);
        let number = |value, unit| Value::Number(Number { value, unit });
        let default_color = |name, default, alpha| {
            args.get(name).cloned().map_or_else(
                || {
                    Color::parse(default)
                        .map(|color| Value::Color(Color(color.0.with_alpha(alpha))))
                },
                Ok,
            )
        };
        let fields = match self {
            Self::Glass => vec![
                raw("blur", number(4.into(), Unit::Length)),
                raw("refraction", number(3.into(), Unit::Length)),
                default_color("tint", "light1", Fraction::new(48u64, 255u64))?,
            ],
            Self::Ripple => vec![
                default_color("tint", "blue2", Fraction::new(176u64, 255u64))?,
                raw("origin", Value::from_vector(vec![0.5, 0.5], Unit::Number)?),
                raw("progress", number(Fraction::new(1u64, 2u64), Unit::Number)),
                raw("grain", number(Fraction::new(1u64, 4u64), Unit::Number)),
            ],
            Self::Paper | Self::Eggshell => {
                let mut fields = vec![
                    default_color("color", "light2", 1.into())?,
                    raw("grain", number(Fraction::new(1u64, 2u64), Unit::Number)),
                    raw("scale", number(1.into(), Unit::Number)),
                ];
                if self == Self::Paper {
                    fields.push(raw("seed", number(0.into(), Unit::Number)));
                }
                fields
            }
            Self::Marble => vec![
                default_color("color", "light1", 1.into())?,
                default_color("vein", "light5", 1.into())?,
                raw("contrast", number(Fraction::new(7u64, 20u64), Unit::Number)),
                raw("scale", number(1.into(), Unit::Number)),
            ],
            Self::Hatches => vec![
                default_color("color", "dark4", Fraction::new(18u64, 25u64))?,
                raw("density", number(50.into(), Unit::Number)),
                raw("angle", number(45.into(), Unit::Angle)),
                raw("width", number(Fraction::new(9u64, 20u64), Unit::Length)),
                raw("crosshatch", Value::Bool(true)),
                raw("length", number(24.into(), Unit::Length)),
                raw("roughness", number(Fraction::new(4u64, 5u64), Unit::Number)),
            ],
            Self::Shader => {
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
                return Ok(self.value(vec![
                    Value::String(source.clone()),
                    packed_values(&inputs),
                    Value::Bool(false),
                    work.clone(),
                ]));
            }
        };
        let value = self.value(fields);
        Material::from_value(&value)?;
        Ok(value)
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

fn numbers(count: usize) -> Type {
    Type::List(
        Box::new(Type::Numeric(Unit::Number)),
        ListLength::Exact(count),
    )
}

fn packed_values(inputs: &[[f32; 4]; INPUT_COUNT]) -> Value {
    // Preserve every finite f32, including subnormal values, through Ebi's
    // exact rational transport without converting floats back to fractions.
    Value::List(List::typed(
        Type::Numeric(Unit::Number),
        inputs
            .iter()
            .flatten()
            .map(|value| {
                Value::Number(Number {
                    value: Fraction::from(u64::from(value.to_bits())),
                    unit: Unit::Number,
                })
            })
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

fn scalar(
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

fn vector<const N: usize>(
    value: &Value,
    name: &str,
    range: std::ops::RangeInclusive<f32>,
) -> Result<[f32; N], String> {
    let value = value.list()?;
    if value.len() != N {
        return Err(format!("Material {name} needs exactly {N} numbers"));
    }
    let mut output = [0.0; N];
    for (slot, value) in output.iter_mut().zip(value.iter()) {
        *slot = scalar(value, name, Unit::Number, range.clone())?;
    }
    Ok(output)
}

fn color(value: &Value, name: &str) -> Result<Color, String> {
    match value {
        Value::Color(color) if color.has_valid_channels() => Ok(color.clone()),
        _ => Err(format!("Material {name} must be a valid Color")),
    }
}
