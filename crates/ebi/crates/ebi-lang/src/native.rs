use crate::Limits;
use ebi_core::{
    verify::{Predicate, Relation},
    *,
};
use std::sync::Arc;

pub(crate) fn required<'a>(
    args: &'a imbl::OrdMap<String, Value>,
    name: &str,
) -> Result<&'a Value, String> {
    args.get(name)
        .ok_or_else(|| format!("missing native argument '{name}'"))
}

pub(crate) struct Context<'a> {
    pub module: &'a str,
    pub identity: &'a [String],
    pub span: Span,
    pub animation: &'a mut Animation,
    pub cursor: &'a mut Fraction,
    pub limits: &'a Limits,
    /// Remaining shared runtime budget for newly retained native metadata.
    pub retained_bytes: &'a mut usize,
    pub duration: Fraction,
    pub easing: Easing,
    pub cycle: Option<math::cycle::Cycle>,
    pub clip: Option<(Fraction, Fraction)>,
    pub list_edit: &'a mut Option<crate::lists::EditDelta>,
    /// Native algorithms reserve bounded work before entering their expensive loops.
    pub native_work: &'a mut u64,
    pub remaining_work: u64,
    /// Fresh visual children created by timed native operations, for source provenance.
    pub created: &'a mut Vec<Value>,
}

impl Context<'_> {
    pub(crate) fn charge_work(&mut self, amount: usize) -> Result<(), String> {
        let amount = u64::try_from(amount).map_err(|_| "native operation work count overflow")?;
        *self.native_work = self
            .native_work
            .checked_add(amount)
            .ok_or("native operation work count overflow")?;
        if *self.native_work > self.remaining_work {
            return Err(format!(
                "native computation requires {} work units, but only {} remain in the native preparation budget; reduce samples/resolution or increase the host max_native_work limit",
                self.native_work, self.remaining_work
            ));
        }
        Ok(())
    }
}

pub(crate) fn configuration_builtin(
    operation: ebi_core::code::values::Native,
) -> crate::prelude::Builtin {
    use crate::prelude::{Builtin, parameter};
    let (parameters, result) = operation.signature();
    let mut builtin = Builtin::pure(
        operation.name(),
        operation.documentation(),
        parameters
            .into_iter()
            .map(|(name, ty, required)| parameter(name, ty, required))
            .collect(),
        result,
        configuration,
    );
    builtin.check = |builtin, actuals| {
        let actuals = builtin
            .parameters
            .iter()
            .zip(actuals)
            .filter(|(_, ty)| **ty != Type::Unit)
            .map(|(parameter, ty)| (parameter.name.to_string(), ty.clone()))
            .collect();
        ebi_core::code::values::Native::from_name(builtin.name)
            .expect("registered native configuration operation")
            .check(&actuals)
    };
    builtin
}

pub(crate) fn configuration(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let native = ebi_core::code::values::Native::from_name(name)
        .expect("registered native value constructor");
    #[cfg(feature = "media")]
    match native {
        ebi_core::code::values::Native::Texture(math::texture::Op::Shader) => {
            ebi_render::install_texture_shader();
        }
        #[cfg(not(target_arch = "wasm32"))]
        ebi_core::code::values::Native::Texture(math::texture::Op::Draw) => {
            ebi_render::install_texture_drawing();
        }
        _ => {}
    }
    native.evaluate(args,|cost|{
        let bytes=cost.bytes.max(cost.output_bytes);
        if bytes>context.limits.data.max_bytes{return Err(format!("{name} requires {bytes} construction or retained bytes, exceeding the host byte budget {}",context.limits.data.max_bytes));}
        context.charge_work(cost.work)
    })
}

pub(crate) fn fraction(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    let numerator = number(args, "numerator", Fraction::from(0))?;
    let denominator = number(args, "denominator", Fraction::from(1))?;
    if numerator.fract() != Fraction::from(0) || denominator.fract() != Fraction::from(0) {
        return Err("Fraction numerator and denominator must be integers".into());
    }
    Ok(Value::Fraction(math::arithmetic(
        "/",
        numerator,
        denominator,
    )?))
}

pub(crate) fn list_math(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let function = math::linear::list_function(name).expect("registered numeric List function");
    let values = ["a", "b"]
        .into_iter()
        .take(function.arity())
        .map(|name| {
            args.get(name)
                .cloned()
                .ok_or_else(|| format!("missing List argument '{name}'"))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let work = if matches!(function, math::linear::ListFunction::Concat) {
        let count = values[0]
            .list()?
            .len()
            .checked_add(values[1].list()?.len())
            .ok_or("concat length overflow")?;
        if count > context.limits.data.max_values {
            return Err("concat exceeds the List value limit".into());
        }
        count
    } else if matches!(
        function,
        math::linear::ListFunction::Transpose | math::linear::ListFunction::Inverse
    ) {
        math::linear::matrix::work(
            function,
            match &values[0] {
                Value::List(list) => list,
                _ => return Err("matrix requires nested Lists".into()),
            },
        )?
    } else {
        values[0]
            .list()?
            .len()
            .checked_mul(3)
            .ok_or("numeric List work overflow")?
    };
    context.charge_work(work)?;
    function.evaluate(&values)
}
pub(crate) fn range(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    context: Context<'_>,
) -> Result<Value, String> {
    let Context { limits, .. } = context;
    let required = |name: &str| {
        args.get(name)
            .ok_or_else(|| format!("missing argument '{name}'"))
    };
    let end = required("end")?.number()?.usize()?;
    let start = args
        .get("start")
        .map(Value::number)
        .transpose()?
        .map(Number::usize)
        .transpose()?
        .unwrap_or(0);
    let step = args
        .get("step")
        .map(Value::number)
        .transpose()?
        .map(Number::usize)
        .transpose()?
        .unwrap_or(1);
    let count = ebi_core::math::range_count(start, end, step)?;
    if count > limits.max_iterations {
        return Err(format!(
            "range would create {count} items; iteration limit is {}",
            limits.max_iterations
        ));
    }
    let values = (start..end)
        .step_by(step)
        .map(|v| {
            Value::Number(Number {
                value: Fraction::from(v as u64),
                unit: Unit::Number,
            })
        })
        .collect();
    Ok(Value::List(List::typed(
        Type::Numeric(Unit::Number),
        values,
    )))
}

pub(crate) fn get(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    let required = |name: &str| {
        args.get(name)
            .ok_or_else(|| format!("missing argument '{name}'"))
    };
    required("items")?.lookup(required("index")?)
}

pub(crate) fn data(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    Ok(Value::Data(ebi_data::to_shared_json(required(
        args, "value",
    )?)?))
}

pub(crate) fn keys(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    let required = |name: &str| {
        args.get(name)
            .ok_or_else(|| format!("missing argument '{name}'"))
    };
    let keys = match required("value")? {
        Value::Dict(values) => values.keys().cloned().collect::<Vec<_>>(),
        Value::Data(values) if values.is_object() => values
            .as_object()
            .expect("object")
            .keys()
            .cloned()
            .collect(),
        _ => return Err("keys requires Dict or object Data".into()),
    };
    Ok(Value::List(List::typed(
        Type::String,
        keys.into_iter()
            .map(|key| Value::String(key.into()))
            .collect(),
    )))
}

pub(crate) fn some(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    let required = |name: &str| {
        args.get(name)
            .ok_or_else(|| format!("missing argument '{name}'"))
    };
    Ok(Value::Some(std::sync::Arc::new(required("value")?.clone())))
}

pub(crate) fn unwrap(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    let required = |name: &str| {
        args.get(name)
            .ok_or_else(|| format!("missing argument '{name}'"))
    };
    match required("option")? {
        Value::Some(value) => Ok(value.as_ref().clone()),
        Value::None => Ok(required("default")?.clone()),
        _ => Err("expected Option".into()),
    }
}

pub(crate) fn str(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    let required = |name: &str| {
        args.get(name)
            .ok_or_else(|| format!("missing argument '{name}'"))
    };
    let format = args
        .get("format")
        .map(Value::string)
        .transpose()?
        .unwrap_or("");
    let conversion = args.get("conversion").map(Value::string).transpose()?;
    math::format::value(required("value")?, format, conversion)
        .map(|text| Value::String(text.into()))
}

pub(crate) fn cast(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let (cast, fallible) = math::cast::Cast::function(name).expect("registered cast");
    let value = required(args, "value")?;
    if let Value::String(text) = value {
        context.charge_work(text.len())?;
    }
    cast.call(value, fallible)
        .map_err(|message| format!("{name}: {message}"))
}

pub(crate) fn bg(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    context: Context<'_>,
) -> Result<Value, String> {
    let Some(Value::Color(color)) = args.get("color") else {
        return Err("bg requires a Color".into());
    };
    context.animation.background = color.clone();
    Ok(Value::Unit)
}

pub(crate) fn always(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    let required = |name: &str| {
        args.get(name)
            .ok_or_else(|| format!("missing argument '{name}'"))
    };
    let Value::Predicate(mut predicate) = required("condition")?.clone() else {
        return Err("always requires a visual relationship".into());
    };
    std::sync::Arc::make_mut(&mut predicate).continuous = true;
    Ok(Value::Predicate(predicate))
}

pub(crate) fn math_function(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    let function = math::functions::function(name).expect("registered math function");
    let values = function
        .parameters
        .iter()
        .filter_map(|(name, _)| args.get(*name))
        .map(Value::number)
        .collect::<Result<Vec<_>, _>>()?;
    let result = math::functions::evaluate(name, &values)?;
    Ok(
        if function.preserves_unit()
            && matches!(args.get(function.parameters[0].0), Some(Value::Fraction(_)))
        {
            Value::Fraction(result.value)
        } else {
            Value::Number(result)
        },
    )
}

pub(crate) fn relationship(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    let required = |name: &str| {
        args.get(name)
            .ok_or_else(|| format!("missing argument '{name}'"))
    };
    let left = if name == "inside_canvas" {
        required("element")?
    } else {
        required("a")?
    };
    let Value::Element(left) = left else {
        return Err("relationship requires Element".into());
    };
    let right = if name == "inside_canvas" {
        None
    } else {
        let Value::Element(right) = required("b")? else {
            return Err("relationship requires Element".into());
        };
        Some(right.as_ref().clone())
    };
    let relation = match name {
        "above" => Relation::Above,
        "below" => Relation::Below,
        "left_of" => Relation::LeftOf,
        "right_of" => Relation::RightOf,
        "overlaps" => Relation::Overlaps,
        "disjoint" => Relation::Disjoint,
        "contains" => Relation::Contains,
        "touches" => Relation::Touches,
        _ => Relation::InsideCanvas,
    };
    let gap = number(args, "gap", Fraction::from(0))?;
    if gap < Fraction::from(0) {
        return Err("relationship gap must be nonnegative".into());
    }
    Ok(Value::Predicate(std::sync::Arc::new(Predicate {
        left: left.as_ref().clone(),
        right,
        relation,
        gap,
        continuous: false,
    })))
}

pub(crate) fn element(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    context: Context<'_>,
) -> Result<Value, String> {
    make_element(name, args, context.module, context.identity, context.span)
}

pub(crate) fn make_element(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    module: &str,
    identity: &[String],
    span: Span,
) -> Result<Value, String> {
    let font_weight = args
        .get("font_weight")
        .map(ebi_core::text::parse_font_weight)
        .transpose()?;
    let required = |name: &str| {
        args.get(name)
            .ok_or_else(|| format!("missing argument '{name}'"))
    };
    let geometry = match name {
        "Circle" => Geometry::Circle {
            radius: positive(args, "radius", Fraction::from(32))?,
        },
        "Path" => {
            let start = required("start")?.vec2()?;
            let segments = math::path::parse(required("segments")?)?;
            let closed = args
                .get("closed")
                .map(Value::boolean)
                .transpose()?
                .unwrap_or(false);
            let bounds = math::path::bounds(&math::path::build(start, &segments, closed)?);
            Geometry::Path {
                start,
                segments: Arc::new(segments),
                closed,
                bounds,
                width: if closed && !args.contains_key("width") {
                    None
                } else {
                    Some(positive(args, "width", Fraction::from(1))?)
                },
            }
        }
        "Box" => Geometry::Box {
            children: args
                .get("children")
                .map(|value| {
                    value
                        .list()?
                        .iter()
                        .map(|value| {
                            let Value::Element(child) = value else {
                                return Err("Box children must be Elements".to_string());
                            };
                            Ok(child.as_ref().clone())
                        })
                        .collect::<Result<imbl::Vector<_>, String>>()
                })
                .transpose()?
                .unwrap_or_default(),
            radius: CornerRadius::default(),
        },
        "Line" => {
            let end = required("end")?.vec2()?;
            if end.unit != ebi_core::Unit::Length {
                return Err("Line end must be a parent-local pt offset".into());
            }
            Geometry::Line {
                end,
                width: positive(args, "width", Fraction::from(1))?,
            }
        }
        "Polygon" | "Polyline" => {
            let points = required("points")?
                .list()?
                .iter()
                .map(Value::vec2)
                .collect::<Result<Vec<_>, _>>()?;
            if name == "Polyline" && points.len() > math::chart::plot::MAX_POINTS {
                return Err(format!(
                    "Polyline supports at most {} points",
                    math::chart::plot::MAX_POINTS
                ));
            }
            let minimum = if name == "Polyline" { 2 } else { 3 };
            if points.len() < minimum {
                return Err(format!("{name} requires at least {minimum} points"));
            }
            if points.iter().any(|p| p.unit != ebi_core::Unit::Length) {
                return Err(format!("{name} vertices must be local pt offsets"));
            }
            if points
                .iter()
                .flat_map(|point| point.values)
                .any(|value| !value.is_finite())
            {
                return Err(format!("{name} coordinates must be finite"));
            }
            if name == "Polyline" {
                Geometry::Polyline {
                    points: points.into(),
                    width: positive(args, "width", Fraction::from(1))?,
                }
            } else {
                Geometry::Polygon {
                    points: points.into(),
                }
            }
        }
        "Text" => {
            let Value::Font(font) = required("font")? else {
                return Err(
                    "Text requires Font(\"file.ttf\") or Font([\"Family\", \"sans-serif\"])".into(),
                );
            };
            let Value::String(text) = required("text")? else {
                return Err("expected a string".into());
            };
            let size = positive(args, "font_size", Fraction::from(24))?;
            let weight = font_weight.unwrap_or_else(|| ebi_core::text::NORMAL_FONT_WEIGHT.into());
            ebi_data::font::geometry(font, text.clone(), size, weight, false)?.0
        }
        _ => return Err(format!("native '{name}' has no implementation")),
    };
    let mut result = make_element_with_geometry(name, args, geometry, module, identity, span)?;
    if let Some(weight) = font_weight
        && let Value::Element(element) = &mut result
    {
        Arc::make_mut(element).layout.text.font_weight = Some(weight);
    }
    Ok(result)
}

/// All native elements share one layout/style initializer; media supplies its real geometry.
pub(crate) fn make_element_with_geometry(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    geometry: Geometry,
    module: &str,
    identity: &[String],
    span: Span,
) -> Result<Value, String> {
    let id = args
        .get("id")
        .map(Value::string)
        .transpose()?
        .map(str::to_string)
        .unwrap_or_else(|| format!("{module}:{}:{}", span.start, identity.join("/")));
    if id.is_empty() {
        return Err("element id must be nonempty".into());
    }
    let group = matches!(geometry, Geometry::Box { .. });
    let position = args
        .get("position")
        .map(Value::vec2)
        .transpose()?
        .unwrap_or(Vec2::zero(Unit::Length));
    if !matches!(position.unit, Unit::Length | Unit::Percent) {
        return Err(
            "position requires a two-element numeric List with matching pt or % units".into(),
        );
    }
    let fill = match args.get("fill") {
        Some(value) => ebi_core::Paint::from_value(value)?,
        None => Color::parse(if name == "Box" {
            "transparent"
        } else {
            "light1"
        })?
        .into(),
    };
    let opacity = number(args, "opacity", Fraction::from(1))?;
    if !(Fraction::from(0)..=Fraction::from(1)).contains(&opacity) {
        return Err("opacity must be in [0, 1]".into());
    }
    let alignment = |name: &str| -> Result<Align, String> {
        let Some(value) = args.get(name) else {
            return Ok(if group { Align::Start } else { Align::Center });
        };
        let Value::Variant { tag, .. } = value else {
            return Err("alignment requires Align.Start, Align.Center or Align.End".into());
        };
        Align::from_name(tag)
    };
    let justify = match args.get("justify") {
        Some(Value::Variant { tag, .. }) => Justify::from_name(tag)?,
        None => Justify::Start,
        _ => return Err("justify requires a Justify enum case".into()),
    };
    let align = match args.get("align") {
        Some(Value::Variant { tag, .. }) => Align::from_name(tag)?,
        None => Align::Start,
        _ => return Err("align requires an Align enum case".into()),
    };
    let mut layout = Layout {
        plot: None,
        spatial_depth: None,
        projected_anchor: false,
        spatial_normal: None,
        spatial_face: None,
        spatial_path: None,
        spatial_stroke: None,
        latex: None,
        text: ebi_core::text::Layout {
            cursors: args
                .get("cursors")
                .map(ebi_core::text::Cursor::list)
                .transpose()?
                .unwrap_or_default(),
            white_space: args
                .get("white_space")
                .map(Value::string)
                .transpose()?
                .map(ebi_core::text::WhiteSpace::parse)
                .transpose()?,
            overflow_wrap: args
                .get("overflow_wrap")
                .map(Value::string)
                .transpose()?
                .map(ebi_core::text::OverflowWrap::parse)
                .transpose()?,
            ..Default::default()
        },
        x_align: alignment("x_align")?,
        y_align: alignment("y_align")?,
        position_mode: args
            .get("position_mode")
            .map(Value::string)
            .transpose()?
            .map(PositionMode::parse)
            .transpose()?
            .unwrap_or_default(),
        position_offset: [0.; 2],
        direction: match args.get("flex_direction").map(Value::string).transpose()? {
            Some("row") => Some(Direction::Row),
            Some("column") => Some(Direction::Column),
            Some(other) => {
                return Err(format!(
                    "unknown flex_direction {other:?}; use row or column"
                ));
            }
            None => (name == "Box").then_some(Direction::Column),
        },
        flex: args.contains_key("flex_direction"),
        flex_grow: number(args, "flex_grow", Fraction::from(0))?,
        flex_shrink: number(args, "flex_shrink", Fraction::from(1))?,
        flex_basis: args.get("flex_basis").map(Value::number).transpose()?,
        gap: number(args, "gap", Fraction::from(0))?,
        padding: number(args, "padding", Fraction::from(0))?,
        corner_radius: CornerRadius::default(),
        corner_style: args
            .get("corner_style")
            .map(Value::string)
            .transpose()?
            .map(CornerStyle::parse)
            .transpose()?
            .unwrap_or_default(),
        material: args
            .get("material")
            .map(Material::from_value)
            .transpose()?
            .map(Arc::new),
        ripple: None,
        effects: args
            .get("effects")
            .map(ebi_core::effect::list)
            .transpose()?
            .flatten(),
        justify,
        align,
        wrap: args
            .get("wrap")
            .map(Value::boolean)
            .transpose()?
            .unwrap_or(false),
        stroke_style: ebi_core::paint::StrokeStyle::from_values(args.get("cap"), args.get("join"))?,
        width: if matches!(name, "Line" | "Polyline" | "Path") {
            None
        } else {
            args.get("width").map(Value::number).transpose()?
        },
        height: args.get("height").map(Value::number).transpose()?,
        overflow_x: Overflow::Visible,
        overflow_y: Overflow::Visible,
        scroll: None,
        scroll_range: [0.; 2],
    };
    let overflow = |name| {
        args.get(name)
            .map(Value::string)
            .transpose()?
            .map(Overflow::parse)
            .transpose()
    };
    let default_overflow = overflow("overflow")?.unwrap_or_default();
    let overflow_x = overflow("overflow_x")?.unwrap_or(default_overflow);
    let overflow_y = overflow("overflow_y")?.unwrap_or(default_overflow);
    if (overflow_x.clips() || overflow_y.clips()) && geometry.children().is_none() {
        return Err(format!(
            "{name} has no scrollable children; put it inside a container with overflow"
        ));
    }
    let scroll = args.get("scroll").map(Value::vec2).transpose()?;
    layout.configure_overflow(overflow_x, overflow_y, scroll)?;
    if layout.flex_grow < Fraction::from(0)
        || layout.flex_shrink < Fraction::from(0)
        || !math::finite(&layout.flex_grow)
        || !math::finite(&layout.flex_shrink)
    {
        return Err("flex_grow and flex_shrink must be finite and nonnegative".into());
    }
    if layout.width.into_iter().chain(layout.height).any(|v| {
        !matches!(v.unit, Unit::Length | Unit::Percent)
            || !math::finite(&v.value)
            || v.value < Fraction::from(0)
            || v.value == Fraction::from(0) && name != "Box"
    }) {
        return Err("layout width and height must be positive".into());
    }
    if layout.gap < Fraction::from(0) || layout.padding < Fraction::from(0) {
        return Err("layout gap and padding must be nonnegative".into());
    }
    let border_width = number(
        args,
        "border_width",
        if args.contains_key("border_color") {
            Fraction::from(1)
        } else {
            Fraction::from(0)
        },
    )?;
    if !math::finite(&border_width) || border_width < Fraction::from(0) {
        return Err("border_width must be finite and nonnegative".into());
    }
    let stroke = (border_width > Fraction::from(0))
        .then(|| -> Result<ebi_core::paint::Stroke, String> {
            Ok(ebi_core::paint::Stroke {
                paint: match args.get("border_color") {
                    Some(Value::Color(color)) => color.clone().into(),
                    None => Color::parse("light5")?.into(),
                    _ => return Err("border_color requires Color".into()),
                },
                width: border_width,
            })
        })
        .transpose()?;
    let mut element = Element {
        id,
        geometry: geometry.into(),
        position,
        rotation: number(args, "rotation", Fraction::from(0))?,
        scale: positive(args, "scale", Fraction::from(1))?,
        opacity,
        fill,
        stroke,
        reveal: Reveal::default(),
        horizontal: HorizontalTransform::default(),
        layout,
    };
    if matches!(
        element.geometry.as_ref(),
        Geometry::Box { .. } | Geometry::Media { .. }
    ) && let Some(radius) = args.get("radius")
    {
        element.set_corner_radius(CornerRadius::from_value(radius)?);
    }
    Ok(Value::Element(Arc::new(element)))
}

pub(crate) fn overlay(
    args: &imbl::OrdMap<String, Value>,
    module: &str,
    identity: &[String],
    span: Span,
) -> Result<Arc<Element>, String> {
    let Value::Element(mut root) = make_element("Box", args, module, identity, span)? else {
        unreachable!()
    };
    let element = Arc::make_mut(&mut root);
    element.layout.direction = None;
    element.layout.flex = false;
    if !args.contains_key("x_align") {
        element.layout.x_align = Align::Center;
    }
    if !args.contains_key("y_align") {
        element.layout.y_align = Align::Center;
    }
    Ok(root)
}

pub(crate) fn projected_element(
    args: &imbl::OrdMap<String, Value>,
    context: &Context<'_>,
    projection: math::projection::Plot,
    size: [f64; 2],
) -> Result<Value, String> {
    let common = crate::prelude::element_parameters();
    let mut layout: imbl::OrdMap<String, Value> = args
        .iter()
        .filter(|(key, _)| {
            common
                .iter()
                .any(|parameter| parameter.name == key.as_str())
        })
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    for (key, size) in ["width", "height"].into_iter().zip(size) {
        layout.entry(key.into()).or_insert(Value::Number(Number {
            value: math::from_visual_f64(size)?,
            unit: Unit::Length,
        }));
    }
    if matches!(projection, math::projection::Plot::Plane(_)) {
        layout.remove("fill");
    }
    let mut root = overlay(&layout, context.module, context.identity, context.span)?;
    math::projection::Plot::update(Arc::make_mut(&mut root), projection)?;
    Ok(Value::Element(root))
}

/// Native composites share the same Box representation as authored containers.
/// Generated chart coordinates are normalized once into an intrinsic, non-flow box.
pub(crate) fn composition(
    args: &imbl::OrdMap<String, Value>,
    module: &str,
    identity: &[String],
    span: Span,
) -> Result<Value, String> {
    let mut root = overlay(args, module, identity, span)?;
    let element = Arc::make_mut(&mut root);
    element.fill = Color::parse("transparent")?.into();
    let Geometry::Box { children, .. } = Arc::make_mut(&mut element.geometry) else {
        unreachable!()
    };
    if !children.is_empty() {
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        let mut bounds = Vec::with_capacity(children.len());
        for child in children.iter_mut() {
            ebi_core::layout::resolve(child, 0., 0.)?;
            let b = ebi_core::verify::bounds(child)?;
            for axis in 0..2 {
                low[axis] = low[axis].min(b.min.values[axis]);
                high[axis] = high[axis].max(b.max.values[axis]);
            }
            bounds.push(b);
        }
        for (child, bounds) in children.iter_mut().zip(bounds) {
            child.position = Vec2 {
                values: [bounds.min.values[0] - low[0], bounds.min.values[1] - low[1]],
                unit: Unit::Length,
            };
            child.layout.x_align = Align::Start;
            child.layout.y_align = Align::Start;
        }
        for axis in 0..2 {
            let anchor = if axis == 0 {
                element.layout.x_align
            } else {
                element.layout.y_align
            };
            element.layout.position_offset[axis] = math::float_arithmetic(
                "+",
                low[axis],
                math::float_arithmetic(
                    "*",
                    math::float_arithmetic("-", high[axis], low[axis])?,
                    math::to_f64(anchor.fraction())?,
                )?,
            )?;
        }
        for (axis, field) in [&mut element.layout.width, &mut element.layout.height]
            .into_iter()
            .enumerate()
        {
            if field.is_none() {
                *field = Some(Number {
                    value: math::from_visual_f64(high[axis] - low[axis])?,
                    unit: Unit::Length,
                });
            }
        }
    }
    Ok(Value::Element(root))
}

pub(crate) fn number(
    args: &imbl::OrdMap<String, Value>,
    name: &str,
    default: Fraction,
) -> Result<Fraction, String> {
    args.get(name)
        .map(|value| {
            value
                .number()
                .map_err(|error| format!("{name}: {error}; found {}", value.ty()))
        })
        .transpose()
        .map(|n| n.map_or(default, |v| v.value))
}
fn positive(
    args: &imbl::OrdMap<String, Value>,
    name: &str,
    default: Fraction,
) -> Result<Fraction, String> {
    let value = number(args, name, default)?;
    if value <= Fraction::from(0) {
        Err(format!("{name} must be positive"))
    } else {
        Ok(value)
    }
}

pub(crate) const TIMECODE_FIELDS: [&str; 4] = ["hours", "minutes", "seconds", "frames"];

pub(crate) fn timecode(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    use math::temporal;
    let rate = args["fps"].number()?.value;
    if name == "frame_index" {
        let frame = temporal::frame_index(args["time"].number()?.value, rate)?;
        return Ok(Value::Number(Number::scalar(frame)));
    }
    let frame = args["frame"].number()?.value;
    let frame = math::integer_i64(frame).ok_or("timecode frame is out of range")?;
    let drop_frame = args
        .get("drop_frame")
        .map(Value::boolean)
        .transpose()?
        .unwrap_or(false);
    let value = temporal::smpte_timecode(frame, rate, drop_frame)
        .ok_or("timecode requires a nonnegative frame and positive rate in range")?;
    if name == "timecode" {
        return Ok(Value::String(temporal::format_smpte_timecode(value).into()));
    }
    Ok(Value::Record(
        TIMECODE_FIELDS
            .into_iter()
            .zip([value.hours, value.minutes, value.seconds, value.frames])
            .map(|(name, value)| (name.to_owned(), Value::Number(Number::scalar(value))))
            .collect(),
    ))
}

pub(crate) fn lerp(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    use math::operations::{binary, binary_work};
    let mut combine = |operator, left, right| {
        context.charge_work(binary_work(operator, &left, &right))?;
        binary(operator, left, right)
    };
    let a = args["a"].clone();
    let delta = combine("-", args["b"].clone(), a.clone())?;
    let delta = combine("*", delta, args["progress"].clone())?;
    combine("+", a, delta)
}
