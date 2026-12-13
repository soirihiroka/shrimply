//! Bounded native design utilities. Explicit constructor arguments always win.
mod gradient;
use crate::{
    ast::{Expr, ExprKind},
    native::Context,
    prelude::{Builtin, opt},
};
use ebi_core::{args::Args, paint::MAX_GRADIENT_STOPS, *};
pub(crate) use gradient::Gradient;
use imbl::OrdMap;

pub(crate) fn builtins() -> Vec<Builtin> {
    let Type::Record(fields) = Paint::gradient_type() else {
        unreachable!()
    };
    vec![Builtin::pure(
        "LinearGradient",
        "Construct a gradient paint from colors or a list of stops and an orientation.",
        vec![
            opt("from", Type::Color),
            opt("to", Type::Color),
            opt("angle", Type::angle()),
            opt("stops", fields["stops"].clone()),
        ],
        Paint::gradient_type(),
        gradient,
    )]
}
fn gradient(
    _name: &str,
    args: &OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    let count = a.opt_list("stops")?.map_or(2, |values| values.len());
    context.charge_work(count)?;
    if count > MAX_GRADIENT_STOPS {
        return Err(format!(
            "LinearGradient supports at most {MAX_GRADIENT_STOPS} stops"
        ));
    }
    if args.contains_key("stops") && (args.contains_key("from") || args.contains_key("to")) {
        return Err("LinearGradient accepts stops or from/to, not both".into());
    }
    let stops = if let Some(stops) = a.get("stops") {
        stops.clone()
    } else {
        Value::List(
            vec![
                Value::record([
                    ("offset", Value::scalar(0)),
                    ("color", Value::Color(a.color_or("from", "blue3")?)),
                ]),
                Value::record([
                    ("offset", Value::scalar(1)),
                    ("color", Value::Color(a.color_or("to", "purple3")?)),
                ]),
            ]
            .into(),
        )
    };
    let value = Value::record([
        (
            "angle",
            a.get("angle")
                .cloned()
                .unwrap_or_else(|| Value::num(0.into(), Unit::Angle)),
        ),
        ("stops", stops),
    ]);
    Paint::from_value(&value).map(|paint| paint.value())
}

#[derive(Clone, Copy)]
enum Prop {
    Pt(&'static str, u32),
    Num(&'static str, u32),
    Str(&'static str, &'static str),
    Color(&'static str, &'static str),
    Bool(&'static str),
    Enum(&'static str, &'static str, &'static str),
}
macro_rules! presets {
    ($($name:literal => [$($variant:ident($($arg:literal),+)),* $(,)?];)*) => {
        const PRESETS: &[(&str, &[Prop])] = &[$(($name, &[$(Prop::$variant($($arg),+)),*])),*];
    };
}
presets! {
    "card"            => [Pt("radius", 12), Color("fill", "card_bg_dark"), Pt("padding", 12)];
    "raised"          => [Pt("radius", 8), Color("fill", "dark3"), Pt("padding", 8)];
    "pill"            => [Str("radius", "full"), Pt("padding", 8)];
    "suggested"       => [Color("fill", "blue3")];
    "destructive"     => [Color("fill", "red3")];
    "rounded"         => [Pt("radius", 8)];
    "rounded-sm"      => [Pt("radius", 4)];
    "rounded-lg"      => [Pt("radius", 12)];
    "rounded-xl"      => [Pt("radius", 18)];
    "rounded-none"    => [Pt("radius", 0)];
    "rounded-full"    => [Str("radius", "full")];
    "flex"            => [Str("flex_direction", "row")];
    "flex-row"        => [Str("flex_direction", "row")];
    "flex-col"        => [Str("flex_direction", "column")];
    "relative"        => [Str("position_mode", "relative")];
    "absolute"        => [Str("position_mode", "absolute")];
    "items-start"     => [Enum("align", "Align", "Start")];
    "items-center"    => [Enum("align", "Align", "Center")];
    "items-end"       => [Enum("align", "Align", "End")];
    "justify-start"   => [Enum("justify", "Justify", "Start")];
    "justify-center"  => [Enum("justify", "Justify", "Center")];
    "justify-end"     => [Enum("justify", "Justify", "End")];
    "justify-between" => [Enum("justify", "Justify", "SpaceBetween")];
    "justify-around"  => [Enum("justify", "Justify", "SpaceAround")];
    "flex-wrap"       => [Bool("wrap")];
    "text-sm"         => [Pt("font_size", 12)];
    "text-base"       => [Pt("font_size", 16)];
    "text-lg"         => [Pt("font_size", 20)];
    "text-xl"         => [Pt("font_size", 24)];
    "title"           => [Pt("font_size", 32)];
    "grow"            => [Num("flex_grow", 1)];
    "grow-0"          => [Num("flex_grow", 0)];
    "shrink"          => [Num("flex_shrink", 1)];
    "shrink-0"        => [Num("flex_shrink", 0)];
    "flex-none"       => [Num("flex_grow", 0), Num("flex_shrink", 0)];
    "flex-1"          => [Num("flex_grow", 1), Num("flex_shrink", 1), Pt("flex_basis", 0)];
    "border"          => [Pt("border_width", 1)];
}

#[derive(Clone, Copy)]
enum Values {
    Length { relative: bool },
    Color,
    Border,
    Choices(fn() -> Vec<&'static str>, fn(&str) -> Result<(), String>),
}
macro_rules! choices {
    ($ty:path) => {
        Values::Choices(
            || <$ty>::VALUES.iter().map(|(n, _)| *n).collect(),
            |v| <$ty>::parse(v).map(|_| ()),
        )
    };
}
// Prefix order matters: axis policies precede the shorthand policy.
const FAMILIES: &[(&str, &str, Values)] = &[
    (
        "whitespace-",
        "white_space",
        choices!(ebi_core::text::WhiteSpace),
    ),
    (
        "wrap-",
        "overflow_wrap",
        choices!(ebi_core::text::OverflowWrap),
    ),
    ("overflow-x-", "overflow_x", choices!(Overflow)),
    ("overflow-y-", "overflow_y", choices!(Overflow)),
    ("overflow-", "overflow", choices!(Overflow)),
    ("w-", "width", Values::Length { relative: true }),
    ("h-", "height", Values::Length { relative: true }),
    ("basis-", "flex_basis", Values::Length { relative: true }),
    ("p-", "padding", Values::Length { relative: false }),
    ("gap-", "gap", Values::Length { relative: false }),
    ("rounded-", "radius", Values::Length { relative: false }),
    ("bg-", "fill", Values::Color),
    ("text-", "fill", Values::Color),
    ("border-", "border_color", Values::Border),
];

/// Resolved constructor arguments from the same utility lowering used by parsing.
#[derive(Clone, Debug)]
pub struct Description {
    pub token: String,
    pub properties: Vec<(String, String)>,
    pub note: Option<String>,
}
impl Description {
    pub fn property_names(&self) -> impl Iterator<Item = &str> {
        self.properties
            .iter()
            .map(|(name, _)| name.as_str())
            .chain(self.note.iter().map(|_| "fill"))
    }
    pub fn detail(&self) -> String {
        if let Some(note) = &self.note {
            return note.clone();
        }
        self.properties
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
    pub fn markdown(&self) -> String {
        if let Some(note) = &self.note {
            return format!("Native gradient utility `{}`.\n\n{note}", self.token);
        }
        format!(
            "```ebi\n{}\n```\n\nNative utility `{}`. Numeric sizes use logical **pt**, independent of output resolution; `%` sizes use the parent layout box. Explicit properties override utilities.",
            self.detail(),
            self.token
        )
    }
}
/// Describe a valid utility, including target-element compatibility checks.
pub fn describe(element: &str, token: &str) -> Result<Description, String> {
    if let Some(note) = gradient::description(element, token)? {
        return Ok(Description {
            token: token.into(),
            properties: vec![],
            note: Some(note),
        });
    }
    fn literal(expression: &Expr) -> String {
        match &expression.kind {
            ExprKind::Number(value) | ExprKind::Name(value) => value.clone(),
            ExprKind::String(value) => format!("{value:?}"),
            ExprKind::Bool(value) => value.to_string(),
            ExprKind::Member(base, member) => format!("{}.{member}", literal(base)),
            ExprKind::Call { callee, args, .. } => format!(
                "{}({})",
                literal(callee),
                args.iter()
                    .map(|(_, value)| literal(value))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            _ => unreachable!("native utilities only lower to literals and Color calls"),
        }
    }
    let builtin = crate::prelude::builtin(element)
        .ok_or_else(|| format!("<{element}> has no registered native utilities"))?;
    Ok(Description {
        token: token.into(),
        note: None,
        properties: lower(element, token, Span::default(), |name| {
            builtin
                .parameters
                .iter()
                .any(|parameter| parameter.name == name)
        })?
        .into_iter()
        .map(|(name, value)| (name, literal(&value)))
        .collect(),
    })
}
/// Concrete completions, filtered by the registered constructor's supported properties.
/// Families accept arbitrary nonnegative sizes; these are useful starting values.
pub fn completions(element: &str, prefix: &str) -> Vec<Description> {
    let mut tokens: std::collections::BTreeSet<String> =
        PRESETS.iter().map(|(name, _)| (*name).into()).collect();
    for &(family_prefix, _, kind) in FAMILIES {
        if !prefix.starts_with(family_prefix) && !family_prefix.starts_with(prefix) {
            continue;
        }
        let mut values: Vec<String> = match kind {
            Values::Length { .. } | Values::Border => [0, 4, 8, 12, 16, 24, 32, 64, 100, 180, 320]
                .iter()
                .map(ToString::to_string)
                .collect(),
            Values::Color => vec![],
            Values::Choices(list, _) => list().into_iter().map(str::to_owned).collect(),
        };
        if matches!(kind, Values::Length { relative: true }) {
            values.extend(["full", "25%", "50%", "75%", "100%"].map(str::to_owned));
        }
        if matches!(kind, Values::Color | Values::Border) {
            values.extend(Color::names().map(str::to_owned));
        }
        tokens.extend(
            values
                .into_iter()
                .map(|value| format!("{family_prefix}{value}")),
        );
    }
    tokens.extend(gradient::completions(prefix));
    tokens
        .into_iter()
        .filter(|token| token.starts_with(prefix))
        .filter_map(|token| describe(element, &token).ok())
        .collect()
}

pub(super) fn ast_call(name: &str, args: Vec<(Option<String>, Expr)>, span: Span) -> Expr {
    Expr::call(Expr::name(name, span), args.into(), span)
}

pub(super) fn ast_color(value: &str, span: Span) -> Expr {
    ast_call("Color", vec![(None, Expr::string(value, span))], span)
}

/// Utilities lower to ordinary typed arguments before checking or evaluation.
/// This keeps markup, constructors, reflection, and signals on one property path.
pub(crate) fn lower(
    name: &str,
    token: &str,
    span: Span,
    supports: impl Fn(&str) -> bool,
) -> Result<Vec<(String, Expr)>, String> {
    let expr = |kind| Expr::new(kind, span);
    let text = |v: &str| expr(ExprKind::String(v.into()));
    let number = |v: String| expr(ExprKind::Number(v));
    let color = |v: &str| -> Result<Expr, String> {
        Color::parse(v)?;
        Ok(ast_color(v, span))
    };
    let mut args = Vec::new();
    let mut set = |key: &str, value: Expr| args.push((key.to_owned(), value));
    if let Some((_, props)) = PRESETS.iter().find(|(n, _)| *n == token) {
        for &prop in *props {
            match prop {
                Prop::Pt(k, v) => set(k, number(format!("{v}pt"))),
                Prop::Num(k, v) => set(k, number(v.to_string())),
                Prop::Str(k, v) => set(k, text(v)),
                Prop::Color(k, v) => set(k, color(v)?),
                Prop::Bool(k) => set(k, expr(ExprKind::Bool(true))),
                Prop::Enum(k, ty, case) => set(
                    k,
                    expr(ExprKind::Member(
                        Box::new(expr(ExprKind::Name(ty.into()))),
                        case.into(),
                    )),
                ),
            }
        }
    } else if let Some((property, kind, value)) =
        FAMILIES.iter().find_map(|&(prefix, property, kind)| {
            token.strip_prefix(prefix).map(|v| (property, kind, v))
        })
    {
        match kind {
            Values::Length { relative } => {
                let literal = if relative && value == "full" {
                    "100%".into()
                } else if relative && value.ends_with('%') {
                    nonnegative(&value[..value.len() - 1], token)?;
                    value.into()
                } else {
                    nonnegative(value, token)?;
                    format!("{value}pt")
                };
                set(property, number(literal));
            }
            Values::Color => set(property, color(value)?),
            Values::Border => {
                if value
                    .as_bytes()
                    .first()
                    .is_some_and(|b| b.is_ascii_digit() || matches!(b, b'-' | b'.'))
                {
                    nonnegative(value, token)?;
                    set("border_width", number(format!("{value}pt")));
                } else {
                    set("border_color", color(value)?);
                }
            }
            Values::Choices(_, parse) => {
                parse(value)?;
                set(property, text(value));
            }
        }
    } else {
        return Err(unknown(token));
    }
    for (key, _) in &args {
        if !supports(key) {
            return Err(format!(
                "utility '{token}' supplies '{key}', which <{name}> does not support"
            ));
        }
    }
    Ok(args)
}

fn nonnegative(value: &str, token: &str) -> Result<Fraction, String> {
    let value = math::decimal(value)
        .map_err(|_| format!("utility '{token}' requires a nonnegative logical point value"))?;
    if !math::finite(&value) || value < Fraction::from(0) {
        Err(format!("utility '{token}' must be finite and nonnegative"))
    } else {
        Ok(value)
    }
}
fn unknown(token: &str) -> String {
    let families = FAMILIES
        .iter()
        .map(|(prefix, _, _)| format!("{prefix}VALUE"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "unknown native utility '{token}'; use a native preset such as flex, or {families}. Numeric sizes are nonnegative logical pt; w-, h- and basis- also accept percentages/full."
    )
}

/// Whether native utility tokens or an explicit fill occupy an exclusive slot.
pub fn conflicts(existing: &str, candidate: &str) -> bool {
    gradient::conflicts(existing, candidate)
}
