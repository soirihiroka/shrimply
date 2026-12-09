//! Canonical pure configuration constructors, shared by preparation and retained DAGs.
use crate::math::projection::native as plot;
use crate::{
    code::{
        Document,
        view::{Override, Range, RangeOrigin, Style, Theme},
    },
    *,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
#[derive(Clone, Copy, Debug)]
pub struct NativeCost {
    pub work: usize,
    pub bytes: usize,
    pub output_bytes: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Native {
    Color,
    CodeStyle,
    CodeRule,
    CodeSpan,
    CodeRange,
    CodeLines,
    CodeTheme,
    #[serde(alias = "Camera")]
    Curve(crate::curve::native::Op),
    Perceptual(crate::math::color::Op),
    Texture(crate::math::texture::Op),
    Plot(plot::Op),
    String(crate::math::string::Op),
    Len,
    TextCursor,
    Material(crate::material::Op),
    Effect(crate::effect::Op),
    MeshShader(crate::math::mesh_shader::Stage),
}
impl Native {
    pub const CODE_VALUES: &'static [Self] = &[
        Self::CodeStyle,
        Self::CodeRule,
        Self::CodeSpan,
        Self::CodeRange,
        Self::CodeLines,
        Self::CodeTheme,
        Self::TextCursor,
    ];
    pub fn from_name(name: &str) -> Option<Self> {
        if let Some(operation) = crate::math::string::Op::from_name(name) {
            return Some(Self::String(operation));
        }
        if let Some(operation) = crate::math::texture::Op::from_name(name) {
            return Some(Self::Texture(operation));
        }
        if let Some(operation) = crate::math::color::Op::from_name(name) {
            return Some(Self::Perceptual(operation));
        }
        if let Some(operation) = crate::curve::native::Op::from_name(name) {
            return Some(Self::Curve(operation));
        }
        if let Some(operation) = crate::math::spatial::Op::ALL
            .into_iter()
            .find(|op| op.declaration().0 == name)
        {
            return Some(Self::Plot(plot::Op::Spatial(operation)));
        }
        if let Some(operation) = plot::Op::from_method(name) {
            return Some(Self::Plot(operation));
        }
        [Self::Color, Self::Len]
            .into_iter()
            .chain(Self::CODE_VALUES.iter().copied())
            .chain(crate::material::Op::ALL.into_iter().map(Self::Material))
            .chain(
                crate::math::mesh_shader::Stage::ALL
                    .into_iter()
                    .map(Self::MeshShader),
            )
            .chain(crate::effect::Op::ALL.into_iter().map(Self::Effect))
            .chain(plot::Op::ALL.into_iter().map(Self::Plot))
            .find(|operation| operation.name() == name)
    }
    pub fn name(self) -> &'static str {
        self.declaration().0
    }
    pub fn documentation(self) -> &'static str {
        self.declaration().1
    }
    pub fn declaration(self) -> (&'static str, &'static str) {
        match self {
            Self::Material(operation) => operation.declaration(),
            Self::MeshShader(stage) => stage.declaration(),
            Self::Effect(operation) => operation.declaration(),
            Self::Texture(operation) => operation.declaration(),
            Self::Plot(operation) => operation.declaration(),
            Self::String(operation) => operation.declaration(),
            Self::Perceptual(operation) => operation.declaration(),
            Self::Curve(operation) => operation.declaration(),
            Self::Color => (
                "Color",
                "Make a color from a supported color string, such as a CSS hex color or a named color.",
            ),
            Self::Len => (
                "len",
                "Count items in a collection or Unicode scalar values in a String. Use `len(value)` or `value.len()` for the same result.\n\
                 @param items - The text or collection to measure.\n\
                 @returns The count as a Number.",
            ),
            Self::CodeStyle => (
                "CodeStyle",
                "Specify text and background paint, text decorations, and opacity for a code span.",
            ),
            Self::CodeRule => (
                "CodeRule",
                "Associate a syntax capture name with a code style.",
            ),
            Self::CodeSpan => ("CodeSpan", "Associate a code range with an override style."),
            Self::CodeRange => (
                "CodeRange",
                "Define source coordinates for a range of code. A range queried from a view is bound to its source revision.",
            ),
            Self::CodeLines => (
                "CodeLines",
                "Define a code range by inclusive line numbers.",
            ),
            Self::CodeTheme => (
                "CodeTheme",
                "Configure syntax capture styles, selection paint, dimming, and line-number styles.",
            ),
            Self::TextCursor => (
                "TextCursor",
                "Style a cursor at a 1-based line and column in Text or Code.",
            ),
        }
    }
    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        let num = Type::Numeric(Unit::Number);
        match self {
            Self::Material(operation) => operation.signature(),
            Self::MeshShader(stage) => stage.signature(),
            Self::Effect(operation) => operation.signature(),
            Self::Texture(operation) => operation.signature(),
            Self::Plot(operation) => operation.signature(),
            Self::String(operation) => operation.signature(),
            Self::Perceptual(operation) => operation.signature(),
            Self::Curve(operation) => crate::curve::native::signature(operation),
            Self::Color => (vec![("value", Type::String, false)], Type::Color),
            Self::Len => (vec![("items", Type::Unknown, true)], num),
            Self::CodeStyle => (
                vec![
                    ("fill", Type::Color, false),
                    ("background", Type::Color, false),
                    ("bold", Type::Bool, false),
                    ("italic", Type::Bool, false),
                    ("underline", Type::Bool, false),
                    ("strike", Type::Bool, false),
                    ("opacity", num, false),
                ],
                style_type(),
            ),
            Self::CodeRule => (
                vec![
                    ("capture", Type::String, true),
                    ("style", style_type(), true),
                ],
                rule_type(),
            ),
            Self::CodeSpan => (
                vec![("range", range_type(), true), ("style", style_type(), true)],
                span_type(),
            ),
            Self::CodeRange => (
                ["start_line", "start_column", "end_line", "end_column"]
                    .map(|name| (name, num.clone(), true))
                    .into(),
                range_type(),
            ),
            Self::CodeLines => (
                vec![("start", num.clone(), true), ("end", num, false)],
                range_type(),
            ),
            Self::TextCursor => (crate::text::Cursor::parameters(), crate::text::Cursor::ty()),
            Self::CodeTheme => (
                vec![
                    (
                        "rules",
                        Type::List(Box::new(rule_type()), crate::ListLength::Unknown),
                        false,
                    ),
                    ("selection", Type::Color, false),
                    ("inactive_opacity", num, false),
                    ("line_number", Type::Color, false),
                    ("selection_radius", Type::Numeric(Unit::Length), false),
                ],
                theme_type(),
            ),
        }
    }
    pub fn check(self, actuals: &std::collections::BTreeMap<String, Type>) -> Result<Type, String> {
        let (parameters, result) = self.signature();
        for (name, ty, required) in &parameters {
            if let Some(actual) = actuals.get(*name) {
                if !ty.accepts(actual) {
                    return Err(format!(
                        "{} {name}: expected {ty}, found {actual}",
                        self.name()
                    ));
                }
            } else if *required {
                return Err(format!("{} missing '{name}'", self.name()));
            }
        }
        if let Some(name) = actuals.keys().find(|name| {
            !parameters
                .iter()
                .any(|(parameter, _, _)| *parameter == name.as_str())
        }) {
            return Err(format!("{} has no '{name}' argument", self.name()));
        }
        if let Self::Curve(operation) = self {
            crate::curve::native::checked_result(operation, actuals, result)
        } else if let Self::Texture(operation) = self {
            operation.check(actuals, result)
        } else {
            Ok(result)
        }
    }
    /// Native constructors reserve their work before allocating immutable results.
    fn work(self, args: &imbl::OrdMap<String, Value>) -> Result<usize, String> {
        match self {
            Self::Texture(_) => unreachable!("texture work is reserved by atomic evaluate"),
            Self::Material(crate::material::Op::Shader) | Self::MeshShader(_) => args
                .get("work")
                .ok_or("a compiled material shader needs work evidence")?
                .number()?
                .usize(),
            Self::Perceptual(operation) => Ok(operation.work()),
            Self::Curve(operation) => crate::curve::native::work(operation, args),
            Self::Len => Ok(args
                .get("items")
                .and_then(|value| value.string().ok())
                .map_or(0, str::len)),
            _ => Ok(0),
        }
    }
    /// Reserve the actual execution choice while a cached result remains pinned.
    pub fn evaluate(
        self,
        args: &imbl::OrdMap<String, Value>,
        mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        match self {
            Self::Texture(operation) => return operation.evaluate(args, reserve),
            Self::Plot(operation) => return operation.evaluate(args, reserve),
            Self::String(operation) => return operation.evaluate(args, reserve),
            _ => {}
        }
        let shader_bytes = if matches!(
            self,
            Self::Material(crate::material::Op::Shader) | Self::MeshShader(_)
        ) {
            args.get("wgsl")
                .ok_or("a compiled material shader needs source")?
                .string()?
                .len()
        } else {
            0
        };
        reserve(NativeCost {
            work: self.work(args)?,
            bytes: shader_bytes,
            output_bytes: shader_bytes,
        })?;
        self.execute(args)
    }
    pub fn execute(self, args: &imbl::OrdMap<String, Value>) -> Result<Value, String> {
        match self {
            Self::Material(operation) => return operation.execute(args),
            Self::MeshShader(stage) => return stage.compile(args),
            Self::Effect(operation) => return operation.execute(args),
            Self::Texture(operation) => return operation.execute(args),
            Self::Plot(operation) => return operation.evaluate(args, |_| Ok(())),
            Self::String(operation) => return operation.evaluate(args, |_| Ok(())),
            _ => {}
        }
        if let Self::Perceptual(operation) = self {
            return operation.execute(args);
        }
        if let Self::Curve(operation) = self {
            return crate::curve::native::execute(operation, args);
        }
        let required = |name: &str| {
            args.get(name)
                .ok_or_else(|| format!("{} missing '{name}'", self.name()))
        };
        match self.name() {
            "TextCursor" => Ok(crate::text::Cursor::from_fields(args)?.value()),
            "Color" => Ok(Value::Color(crate::Color::parse(
                args.get("value")
                    .map(Value::string)
                    .transpose()?
                    .unwrap_or("red3"),
            )?)),
            "len" => {
                let size = match required("items")? {
                    Value::String(text) => text.chars().count(),
                    Value::Dict(items) => items.len(),
                    Value::Data(items) => match items.as_ref() {
                        serde_json::Value::Object(items) => items.len(),
                        serde_json::Value::Array(items) => items.len(),
                        _ => return Err("len requires object or array Data".into()),
                    },
                    value => value.list()?.len(),
                };
                Ok(scalar(size))
            }
            "CodeStyle" => {
                let mut fields = imbl::OrdMap::new();
                for name in [
                    "fill",
                    "background",
                    "bold",
                    "italic",
                    "underline",
                    "strike",
                    "opacity",
                ] {
                    fields.insert(
                        name.into(),
                        args.get(name)
                            .cloned()
                            .map(|value| Value::Some(Arc::new(value)))
                            .unwrap_or(Value::None),
                    );
                }
                let value = Value::Record(fields);
                let _ = style(&value)?;
                Ok(value)
            }
            "CodeRule" | "CodeSpan" => Ok(Value::Record(
                args.iter()
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect(),
            )),
            "CodeRange" => {
                let value = Value::Record(args.clone());
                Ok(range_value(range(&value)?))
            }
            "CodeLines" => {
                let start = integer(required("start")?, "CodeLines start")?;
                let end = args
                    .get("end")
                    .map(|value| integer(value, "CodeLines end"))
                    .transpose()?
                    .unwrap_or(start);
                let range = Range {
                    start_line: start,
                    start_column: 1,
                    end_line: end.checked_add(1).ok_or("CodeLines end overflow")?,
                    end_column: 1,
                    origin: None,
                };
                range.validate()?;
                Ok(range_value(range))
            }
            "CodeTheme" => {
                let defaults = Theme::default();
                let mut fields = imbl::OrdMap::new();
                fields.insert(
                    "rules".into(),
                    args.get("rules")
                        .cloned()
                        .unwrap_or_else(|| Value::List(List::typed(rule_type(), vec![]))),
                );
                for (name, color) in [
                    ("selection", defaults.selection),
                    ("line_number", defaults.line_number),
                ] {
                    fields.insert(
                        name.into(),
                        args.get(name).cloned().unwrap_or(Value::Color(color)),
                    );
                }
                fields.insert(
                    "selection_radius".into(),
                    args.get("selection_radius")
                        .cloned()
                        .unwrap_or(Value::Number(Number {
                            value: defaults.selection_radius,
                            unit: Unit::Length,
                        })),
                );
                fields.insert(
                    "inactive_opacity".into(),
                    args.get("inactive_opacity")
                        .cloned()
                        .unwrap_or(Value::Number(Number {
                            value: defaults.inactive_opacity,
                            unit: Unit::Number,
                        })),
                );
                let value = Value::Record(fields);
                theme(&value)?;
                Ok(value)
            }
            _ => unreachable!("registered native configuration constructor"),
        }
    }
}
pub fn record(fields: impl IntoIterator<Item = (&'static str, Type)>) -> Type {
    Type::Record(
        fields
            .into_iter()
            .map(|(name, ty)| (name.into(), ty))
            .collect(),
    )
}
pub fn option(ty: Type) -> Type {
    Type::Option(Box::new(ty))
}
pub fn style_type() -> Type {
    record([
        ("fill", option(Type::Color)),
        ("background", option(Type::Color)),
        ("bold", option(Type::Bool)),
        ("italic", option(Type::Bool)),
        ("underline", option(Type::Bool)),
        ("strike", option(Type::Bool)),
        ("opacity", option(Type::Numeric(Unit::Number))),
    ])
}
pub fn origin_type() -> Type {
    record([
        ("owner", Type::String),
        ("revision", Type::String),
        ("scope_id", option(Type::String)),
    ])
}
pub fn range_type() -> Type {
    record(
        ["start_line", "start_column", "end_line", "end_column"]
            .map(|name| (name, Type::Numeric(Unit::Number)))
            .into_iter()
            .chain(std::iter::once(("origin", option(origin_type())))),
    )
}
pub fn rule_type() -> Type {
    record([("capture", Type::String), ("style", style_type())])
}
pub fn span_type() -> Type {
    record([("range", range_type()), ("style", style_type())])
}
pub fn theme_type() -> Type {
    record([
        (
            "rules",
            Type::List(Box::new(rule_type()), crate::ListLength::Unknown),
        ),
        ("selection", Type::Color),
        ("selection_radius", Type::Numeric(Unit::Length)),
        ("inactive_opacity", Type::Numeric(Unit::Number)),
        ("line_number", Type::Color),
    ])
}
pub fn scalar(value: usize) -> Value {
    Value::Number(Number {
        value: Fraction::from(value as u64),
        unit: Unit::Number,
    })
}
pub fn document(value: &Value) -> Result<Arc<Document>, String> {
    if let Value::Code(document) = value {
        Ok(document.clone())
    } else {
        Err(format!(
            "Code source could not be resolved (found {}); use Code(src=\"file.py\")",
            value.ty()
        ))
    }
}
pub fn integer(value: &Value, label: &str) -> Result<usize, String> {
    value
        .number()?
        .usize()
        .map_err(|error| format!("{label}: {error}"))
}
pub fn fields(value: &Value) -> Result<&imbl::OrdMap<String, Value>, String> {
    if let Value::Record(fields) = value {
        Ok(fields)
    } else {
        Err("expected typed Code record".into())
    }
}
pub fn style(value: &Value) -> Result<Style, String> {
    let f = fields(value)?;
    let optional = |name: &str| -> Result<Option<&Value>, String> {
        match f.get(name) {
            Some(Value::Some(value)) => Ok(Some(value.as_ref())),
            Some(Value::None) | None => Ok(None),
            _ => Err(format!("CodeStyle {name} requires an optional value")),
        }
    };
    let opacity = optional("opacity")?
        .map(Value::number)
        .transpose()?
        .map(|number| number.value);
    if opacity.is_some_and(|value| value < 0.into() || value > 1.into()) {
        return Err("CodeStyle opacity must be in [0,1]".into());
    }
    let color = |name| -> Result<Option<Color>, String> {
        optional(name)?
            .map(|value| {
                if let Value::Color(color) = value {
                    Ok(color.clone())
                } else {
                    Err("CodeStyle color must be Color".into())
                }
            })
            .transpose()
    };
    Ok(Style {
        fill: color("fill")?,
        background: color("background")?,
        bold: optional("bold")?.map(Value::boolean).transpose()?,
        italic: optional("italic")?.map(Value::boolean).transpose()?,
        underline: optional("underline")?.map(Value::boolean).transpose()?,
        strike: optional("strike")?.map(Value::boolean).transpose()?,
        opacity,
    })
}
pub fn range(value: &Value) -> Result<Range, String> {
    let f = fields(value)?;
    let get = |name| integer(f.get(name).ok_or("CodeRange missing position")?, name);
    let range = Range {
        start_line: get("start_line")?,
        start_column: get("start_column")?,
        end_line: get("end_line")?,
        end_column: get("end_column")?,
        origin: match f.get("origin") {
            None | Some(Value::None) => None,
            Some(Value::Some(value)) => {
                let origin = fields(value)?;
                let get = |name| {
                    origin
                        .get(name)
                        .ok_or_else(|| format!("CodeRange origin missing {name}"))
                };
                let string = |name| match get(name)? {
                    Value::String(value) => Ok(value.clone()),
                    _ => Err(format!("CodeRange origin {name} must be String")),
                };
                let scope_id = match get("scope_id")? {
                    Value::None => None,
                    Value::Some(value) => match value.as_ref() {
                        Value::String(value) => Some(value.clone()),
                        _ => return Err("CodeRange origin scope_id must be Option<String>".into()),
                    },
                    _ => return Err("CodeRange origin scope_id must be Option<String>".into()),
                };
                Some(Arc::new(RangeOrigin {
                    owner: string("owner")?,
                    revision: string("revision")?,
                    scope_id,
                }))
            }
            Some(_) => {
                return Err(
                    "CodeRange origin must be None or Some({owner, revision, scope_id})".into(),
                );
            }
        },
    };
    range.validate()?;
    Ok(range)
}
pub fn range_value(range: Range) -> Value {
    Value::Record(
        [
            ("start_line".to_string(), scalar(range.start_line)),
            ("start_column".to_string(), scalar(range.start_column)),
            ("end_line".to_string(), scalar(range.end_line)),
            ("end_column".to_string(), scalar(range.end_column)),
            (
                "origin".to_string(),
                range
                    .origin
                    .map(|origin| {
                        Value::Some(Arc::new(Value::Record(
                            [
                                ("owner".to_string(), Value::String(origin.owner.clone())),
                                (
                                    "revision".to_string(),
                                    Value::String(origin.revision.clone()),
                                ),
                                (
                                    "scope_id".to_string(),
                                    origin
                                        .scope_id
                                        .as_ref()
                                        .map(|id| Value::Some(Arc::new(Value::String(id.clone()))))
                                        .unwrap_or(Value::None),
                                ),
                            ]
                            .into_iter()
                            .collect(),
                        )))
                    })
                    .unwrap_or(Value::None),
            ),
        ]
        .into_iter()
        .collect(),
    )
}
pub fn spans(value: &Value) -> Result<Vec<Override>, String> {
    value
        .list()?
        .iter()
        .map(|value| {
            let f = fields(value)?;
            Ok(Override {
                range: range(f.get("range").ok_or("CodeSpan missing range")?)?,
                style: style(f.get("style").ok_or("CodeSpan missing style")?)?,
            })
        })
        .collect()
}
pub fn theme(value: &Value) -> Result<Theme, String> {
    let f = fields(value)?;
    let mut theme = Theme::default();
    if let Some(rules) = f.get("rules") {
        for rule in rules.list()?.iter() {
            let rule = fields(rule)?;
            let capture = rule
                .get("capture")
                .ok_or("CodeRule missing capture")?
                .string()?;
            if capture.is_empty() {
                return Err("CodeRule capture cannot be empty".into());
            }
            theme
                .styles
                .entry(capture.into())
                .or_default()
                .overlay(&style(rule.get("style").ok_or("CodeRule missing style")?)?);
        }
    }
    for (name, target) in [
        ("selection", &mut theme.selection),
        ("line_number", &mut theme.line_number),
    ] {
        if let Some(Value::Color(color)) = f.get(name) {
            *target = color.clone();
        }
    }
    if let Some(value) = f.get("inactive_opacity") {
        theme.inactive_opacity = value.number()?.value;
    }
    if let Some(value) = f.get("selection_radius") {
        let radius = value.number()?;
        if radius.unit != Unit::Length || radius.value < 0.into() {
            return Err("CodeTheme selection_radius must be a nonnegative length".into());
        }
        theme.selection_radius = radius.value;
    }
    if theme.inactive_opacity < 0.into() || theme.inactive_opacity > 1.into() {
        return Err("CodeTheme inactive_opacity must be in [0,1]".into());
    }
    Ok(theme)
}

pub fn style_value(style: &Style) -> Value {
    let option = |value: Option<Value>| {
        value
            .map(|value| Value::Some(Arc::new(value)))
            .unwrap_or(Value::None)
    };
    Value::Record(
        [
            ("fill", option(style.fill.clone().map(Value::Color))),
            (
                "background",
                option(style.background.clone().map(Value::Color)),
            ),
            ("bold", option(style.bold.map(Value::Bool))),
            ("italic", option(style.italic.map(Value::Bool))),
            ("underline", option(style.underline.map(Value::Bool))),
            ("strike", option(style.strike.map(Value::Bool))),
            (
                "opacity",
                option(style.opacity.map(|value| {
                    Value::Number(Number {
                        value,
                        unit: Unit::Number,
                    })
                })),
            ),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect(),
    )
}
pub fn theme_value(theme: &Theme) -> Value {
    let rules = Value::List(List::typed(
        rule_type(),
        theme
            .styles
            .iter()
            .map(|(capture, style)| {
                Value::Record(
                    [
                        (
                            "capture".to_string(),
                            Value::String(capture.as_str().into()),
                        ),
                        ("style".to_string(), style_value(style)),
                    ]
                    .into_iter()
                    .collect(),
                )
            })
            .collect(),
    ));
    Value::Record(
        [
            ("rules", rules),
            ("selection", Value::Color(theme.selection.clone())),
            (
                "selection_radius",
                Value::Number(Number {
                    value: theme.selection_radius,
                    unit: Unit::Length,
                }),
            ),
            ("line_number", Value::Color(theme.line_number.clone())),
            (
                "inactive_opacity",
                Value::Number(Number {
                    value: theme.inactive_opacity,
                    unit: Unit::Number,
                }),
            ),
        ]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect(),
    )
}
pub fn spans_value(spans: &[Override]) -> Value {
    Value::List(List::typed(
        span_type(),
        spans
            .iter()
            .map(|span| {
                Value::Record(
                    [
                        ("range".to_string(), range_value(span.range.clone())),
                        ("style".to_string(), style_value(&span.style)),
                    ]
                    .into_iter()
                    .collect(),
                )
            })
            .collect(),
    ))
}
