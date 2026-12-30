//! Canonical pure configuration constructors, shared by preparation and retained DAGs.
use crate::args::Args;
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
    SceneTexture(crate::math::scene_texture::Op),
    Plot(plot::Op),
    String(crate::math::string::Op),
    Len,
    TextCursor,
    Material(crate::material::Op),
    Effect(crate::effect::Op),
    MeshShader(crate::math::mesh_shader::Stage),
}

const RANGE_COORDS: [&str; 4] = ["start_line", "start_column", "end_line", "end_column"];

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
        crate::math::string::Op::from_name(name)
            .map(Self::String)
            .or_else(|| crate::math::texture::Op::from_name(name).map(Self::Texture))
            .or_else(|| crate::math::scene_texture::Op::from_name(name).map(Self::SceneTexture))
            .or_else(|| crate::math::color::Op::from_name(name).map(Self::Perceptual))
            .or_else(|| crate::curve::native::Op::from_name(name).map(Self::Curve))
            .or_else(|| crate::material::Op::from_name(name).map(Self::Material))
            .or_else(|| crate::effect::Op::from_name(name).map(Self::Effect))
            .or_else(|| crate::math::mesh_shader::Stage::from_name(name).map(Self::MeshShader))
            .or_else(|| {
                crate::math::spatial::Op::from_name(name)
                    .map(|op| Self::Plot(plot::Op::Spatial(op)))
            })
            .or_else(|| plot::Op::from_method(name).map(Self::Plot))
            .or_else(|| {
                [Self::Color, Self::Len]
                    .into_iter()
                    .chain(Self::CODE_VALUES.iter().copied())
                    .chain(plot::Op::ALL.into_iter().map(Self::Plot))
                    .find(|operation| operation.name() == name)
            })
    }

    pub fn name(self) -> &'static str {
        self.declaration().0
    }

    pub fn documentation(self) -> &'static str {
        self.declaration().1
    }

    pub fn declaration(self) -> (&'static str, &'static str) {
        match self {
            Self::Material(op) => op.declaration(),
            Self::MeshShader(op) => op.declaration(),
            Self::Effect(op) => op.declaration(),
            Self::Texture(op) => op.declaration(),
            Self::SceneTexture(op) => op.declaration(),
            Self::Plot(op) => op.declaration(),
            Self::String(op) => op.declaration(),
            Self::Perceptual(op) => op.declaration(),
            Self::Curve(op) => op.declaration(),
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
        match self {
            Self::Material(op) => op.signature(),
            Self::MeshShader(op) => op.signature(),
            Self::Effect(op) => op.signature(),
            Self::Texture(op) => op.signature(),
            Self::SceneTexture(op) => op.signature(),
            Self::Plot(op) => op.signature(),
            Self::String(op) => op.signature(),
            Self::Perceptual(op) => op.signature(),
            Self::Curve(op) => crate::curve::native::signature(op),
            Self::Color => (vec![("value", Type::String, false)], Type::Color),
            Self::Len => (vec![("items", Type::Unknown, true)], Type::number()),
            Self::CodeStyle => (
                style_fields().map(|(n, ty)| (n, ty, false)).into(),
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
                RANGE_COORDS.map(|n| (n, Type::number(), true)).into(),
                range_type(),
            ),
            Self::CodeLines => (
                vec![
                    ("start", Type::number(), true),
                    ("end", Type::number(), false),
                ],
                range_type(),
            ),
            Self::TextCursor => (crate::text::Cursor::parameters(), crate::text::Cursor::ty()),
            Self::CodeTheme => (
                theme_fields().map(|(n, ty)| (n, ty, false)).into(),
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
        if let Some(name) = actuals
            .keys()
            .find(|name| !parameters.iter().any(|(p, _, _)| *p == name.as_str()))
        {
            return Err(format!("{} has no '{name}' argument", self.name()));
        }
        match self {
            Self::Plot(plot::Op::Spatial(crate::math::spatial::Op::Gather)) => {
                let (Type::List(item, _), Type::List(_, size)) =
                    (&actuals["values"], &actuals["indices"])
                else {
                    return Err("expected field and index lists".into());
                };
                if let Some(value) = actuals.get("fallback")
                    && !item.accepts(value)
                {
                    return Err(format!("expected fallback of type {item}"));
                }
                Ok(Type::List(item.clone(), *size))
            }
            Self::Plot(plot::Op::Spatial(crate::math::spatial::Op::Enable)) => {
                Ok(Type::opt(actuals["value"].clone()))
            }
            Self::Plot(plot::Op::Spatial(op)) => {
                crate::math::spatial::bundle::checked_result(op, actuals, result)
            }
            Self::Curve(op) => crate::curve::native::checked_result(op, actuals, result),
            Self::Texture(op) => op.check(actuals, result),
            _ => Ok(result),
        }
    }

    /// Native constructors reserve their work before allocating immutable results.
    fn work(self, args: &imbl::OrdMap<String, Value>) -> Result<usize, String> {
        match self {
            Self::Texture(_) | Self::SceneTexture(_) => {
                unreachable!("texture work is reserved by atomic evaluate")
            }
            Self::Material(crate::material::Op::Shader) | Self::MeshShader(_) => args
                .get("work")
                .ok_or("a compiled material shader needs work evidence")?
                .number()?
                .usize(),
            Self::Perceptual(op) => Ok(op.work()),
            Self::Curve(op) => crate::curve::native::work(op, args),
            Self::Len => Ok(args
                .get("items")
                .and_then(|v| v.string().ok())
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
            Self::Texture(op) => return op.evaluate(args, reserve),
            Self::SceneTexture(op) => return op.evaluate(args, reserve),
            Self::Plot(op) => return op.evaluate(args, reserve),
            Self::String(op) => return op.evaluate(args, reserve),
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
        let a = Args::new(args);
        match self {
            Self::Material(op) => op.execute(args),
            Self::Effect(op) => op.execute(args),
            Self::Texture(op) => op.execute(args),
            Self::SceneTexture(op) => op.evaluate(args, |_| Ok(())),
            Self::Perceptual(op) => op.execute(args),
            Self::Plot(op) => op.evaluate(args, |_| Ok(())),
            Self::String(op) => op.evaluate(args, |_| Ok(())),
            Self::MeshShader(stage) => stage.compile(args),
            Self::Curve(op) => crate::curve::native::execute(op, args),
            Self::TextCursor => Ok(crate::text::Cursor::from_fields(args)?.value()),
            Self::Color => Ok(Value::Color(crate::Color::parse(
                a.str_or("value", "red3")?,
            )?)),
            Self::Len => {
                let items = args
                    .get("items")
                    .ok_or_else(|| format!("{} missing 'items'", self.name()))?;
                let size = match items {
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
            Self::CodeStyle => {
                let value = Value::record(
                    style_fields().map(|(n, _)| (n, Value::opt(args.get(n).cloned()))),
                );
                let _ = style(&value)?;
                Ok(value)
            }
            Self::CodeRule | Self::CodeSpan => Ok(Value::Record(args.clone())),
            Self::CodeRange => Ok(range_value(range(&Value::Record(args.clone()))?)),
            Self::CodeLines => {
                let a = Args::named(args, "CodeLines");
                let start = integer(a.req("start")?, "CodeLines start")?;
                let end = a
                    .get("end")
                    .map(|v| integer(v, "CodeLines end"))
                    .transpose()?
                    .unwrap_or(start);
                let r = Range {
                    start_line: start,
                    start_column: 1,
                    end_line: end.checked_add(1).ok_or("CodeLines end overflow")?,
                    end_column: 1,
                    origin: None,
                };
                r.validate()?;
                Ok(range_value(r))
            }
            Self::CodeTheme => {
                let d = Theme::default();
                let get_or = |name, default| args.get(name).cloned().unwrap_or(default);
                let value = Value::record([
                    (
                        "rules",
                        get_or("rules", Value::List(List::typed(rule_type(), vec![]))),
                    ),
                    ("selection", get_or("selection", Value::Color(d.selection))),
                    (
                        "line_number",
                        get_or("line_number", Value::Color(d.line_number)),
                    ),
                    (
                        "selection_radius",
                        get_or("selection_radius", Value::length(d.selection_radius)),
                    ),
                    (
                        "inactive_opacity",
                        get_or("inactive_opacity", Value::scalar(d.inactive_opacity)),
                    ),
                ]);
                theme(&value)?;
                Ok(value)
            }
        }
    }
}

fn style_fields() -> [(&'static str, Type); 7] {
    [
        ("fill", Type::Color),
        ("background", Type::Color),
        ("bold", Type::Bool),
        ("italic", Type::Bool),
        ("underline", Type::Bool),
        ("strike", Type::Bool),
        ("opacity", Type::number()),
    ]
}
fn theme_fields() -> [(&'static str, Type); 5] {
    [
        ("rules", Type::list(rule_type())),
        ("selection", Type::Color),
        ("inactive_opacity", Type::number()),
        ("line_number", Type::Color),
        ("selection_radius", Type::length()),
    ]
}
pub fn style_type() -> Type {
    Type::record(style_fields().map(|(n, ty)| (n, Type::opt(ty))))
}
pub fn origin_type() -> Type {
    Type::record([
        ("owner", Type::String),
        ("revision", Type::String),
        ("scope_id", Type::opt(Type::String)),
    ])
}
pub fn range_type() -> Type {
    Type::record(
        RANGE_COORDS
            .map(|n| (n, Type::number()))
            .into_iter()
            .chain(std::iter::once(("origin", Type::opt(origin_type())))),
    )
}
pub fn rule_type() -> Type {
    Type::record([("capture", Type::String), ("style", style_type())])
}
pub fn span_type() -> Type {
    Type::record([("range", range_type()), ("style", style_type())])
}
pub fn theme_type() -> Type {
    Type::record(theme_fields())
}
pub fn scalar(value: usize) -> Value {
    Value::scalar(value as u64)
}
pub fn document(value: &Value) -> Result<Arc<Document>, String> {
    match value {
        Value::Code(doc) => Ok(doc.clone()),
        _ => Err(format!(
            "Code source could not be resolved (found {}); use Code(src=\"file.py\")",
            value.ty()
        )),
    }
}
pub fn integer(value: &Value, label: &str) -> Result<usize, String> {
    value
        .number()?
        .usize()
        .map_err(|error| format!("{label}: {error}"))
}
pub fn fields(value: &Value) -> Result<&imbl::OrdMap<String, Value>, String> {
    value
        .fields()
        .map_err(|_| "expected typed Code record".into())
}

pub fn style(value: &Value) -> Result<Style, String> {
    let a = Args::named(fields(value)?, "CodeStyle");
    let opacity = a
        .opt_some("opacity")?
        .map(Value::number)
        .transpose()?
        .map(|n| n.value);
    if opacity.is_some_and(|v| v < 0.into() || v > 1.into()) {
        return Err("CodeStyle opacity must be in [0,1]".into());
    }
    let color = |n| {
        a.opt_some(n)?
            .map(|v| {
                v.color()
                    .cloned()
                    .map_err(|_| String::from("CodeStyle color must be Color"))
            })
            .transpose()
    };
    let flag = |n| a.opt_some(n)?.map(Value::boolean).transpose();
    Ok(Style {
        fill: color("fill")?,
        background: color("background")?,
        bold: flag("bold")?,
        italic: flag("italic")?,
        underline: flag("underline")?,
        strike: flag("strike")?,
        opacity,
    })
}

pub fn range(value: &Value) -> Result<Range, String> {
    let f = fields(value)?;
    let get = |name| integer(f.get(name).ok_or("CodeRange missing position")?, name);
    let origin = match f.get("origin") {
        None | Some(Value::None) => None,
        Some(Value::Some(value)) => {
            let a = Args::named(fields(value)?, "CodeRange origin");
            let scope_id = match a.req("scope_id")? {
                Value::None => None,
                Value::Some(v) => match v.as_ref() {
                    Value::String(s) => Some(s.clone()),
                    _ => return Err("CodeRange origin scope_id must be Option<String>".into()),
                },
                _ => return Err("CodeRange origin scope_id must be Option<String>".into()),
            };
            Some(Arc::new(RangeOrigin {
                owner: a.arc_str("owner")?,
                revision: a.arc_str("revision")?,
                scope_id,
            }))
        }
        Some(_) => {
            return Err(
                "CodeRange origin must be None or Some({owner, revision, scope_id})".into(),
            );
        }
    };
    let range = Range {
        start_line: get("start_line")?,
        start_column: get("start_column")?,
        end_line: get("end_line")?,
        end_column: get("end_column")?,
        origin,
    };
    range.validate()?;
    Ok(range)
}

pub fn range_value(range: Range) -> Value {
    let origin = range.origin.map(|o| {
        Value::record([
            ("owner", Value::String(o.owner.clone())),
            ("revision", Value::String(o.revision.clone())),
            (
                "scope_id",
                Value::opt(o.scope_id.clone().map(Value::String)),
            ),
        ])
    });
    Value::record([
        ("start_line", scalar(range.start_line)),
        ("start_column", scalar(range.start_column)),
        ("end_line", scalar(range.end_line)),
        ("end_column", scalar(range.end_column)),
        ("origin", Value::opt(origin)),
    ])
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
    Value::record([
        ("fill", Value::opt(style.fill.clone().map(Value::Color))),
        (
            "background",
            Value::opt(style.background.clone().map(Value::Color)),
        ),
        ("bold", Value::opt(style.bold.map(Value::Bool))),
        ("italic", Value::opt(style.italic.map(Value::Bool))),
        ("underline", Value::opt(style.underline.map(Value::Bool))),
        ("strike", Value::opt(style.strike.map(Value::Bool))),
        ("opacity", Value::opt(style.opacity.map(Value::scalar))),
    ])
}

pub fn theme_value(theme: &Theme) -> Value {
    let rules = Value::List(List::typed(
        rule_type(),
        theme
            .styles
            .iter()
            .map(|(capture, s)| {
                Value::record([
                    ("capture", Value::String(capture.as_str().into())),
                    ("style", style_value(s)),
                ])
            })
            .collect(),
    ));
    Value::record([
        ("rules", rules),
        ("selection", Value::Color(theme.selection.clone())),
        ("selection_radius", Value::length(theme.selection_radius)),
        ("line_number", Value::Color(theme.line_number.clone())),
        ("inactive_opacity", Value::scalar(theme.inactive_opacity)),
    ])
}

pub fn spans_value(spans: &[Override]) -> Value {
    Value::List(List::typed(
        span_type(),
        spans
            .iter()
            .map(|s| {
                Value::record([
                    ("range", range_value(s.range.clone())),
                    ("style", style_value(&s.style)),
                ])
            })
            .collect(),
    ))
}
