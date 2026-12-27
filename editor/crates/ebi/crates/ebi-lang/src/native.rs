use crate::Limits;
use ebi_core::{
    args::Args,
    verify::{Predicate, Relation},
    *,
};
use std::sync::Arc;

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

    pub(crate) fn charge_cost(
        &mut self,
        name: &str,
        cost: ebi_core::code::values::NativeCost,
    ) -> Result<(), String> {
        let bytes = cost.bytes.max(cost.output_bytes);
        if bytes > self.limits.data.max_bytes {
            return Err(format!(
                "{name} requires {bytes} construction or retained bytes, exceeding the host byte budget {}",
                self.limits.data.max_bytes
            ));
        }
        self.charge_work(cost.work)
    }

    pub(crate) fn is_reactive(&self, id: &str, property: Property) -> bool {
        self.animation.reactive.binding(id, property).is_some()
    }

    pub(crate) fn value_budget(&self) -> (usize, usize) {
        (self.limits.data.max_bytes, self.limits.data.max_values)
    }

    pub(crate) fn charge_value(
        &self,
        value: &Value,
        bytes: &mut usize,
        items: &mut usize,
    ) -> Result<(), String> {
        value_budget::charge(value, bytes, items, self.limits.data.max_depth)
    }

    pub(crate) fn window(&self) -> math::temporal::Window {
        math::temporal::Window {
            cycle: self.cycle,
            clip: self.clip,
        }
    }

    pub(crate) fn schedule(&mut self, motions: &[Motion]) -> Result<(), String> {
        let (start, duration, easing, window) =
            (*self.cursor, self.duration, self.easing, self.window());
        self.animation
            .schedule_in_window(motions, start, duration, easing, window)
    }

    pub(crate) fn schedule_property(
        &mut self,
        element: Element,
        property: Property,
        from: Option<Value>,
        to: Value,
    ) -> Result<(), String> {
        self.schedule(&[Motion {
            element,
            property,
            from,
            to,
            reveal: None,
            horizontal: None,
            easing: None,
        }])
    }
}

pub(crate) fn configuration_builtin(
    operation: ebi_core::code::values::Native,
) -> crate::prelude::Builtin {
    crate::prelude::op_builtin(
        operation.name(),
        operation.documentation(),
        operation.signature(),
        configuration,
    )
    .with_check(|builtin, actuals| {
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
    })
}

pub(crate) fn configuration(
    name: &str,
    args: &crate::prelude::ArgMap,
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
    native.evaluate(args, |cost| context.charge_cost(name, cost))
}

pub(crate) fn fraction(
    _name: &str,
    args: &crate::prelude::ArgMap,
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
    args: &crate::prelude::ArgMap,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let function = math::linear::list_function(name).expect("registered numeric List function");
    let a = Args::new(args);
    let values = ["a", "b"]
        .into_iter()
        .take(function.arity())
        .map(|name| a.req(name).cloned())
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
        let Value::List(list) = &values[0] else {
            return Err("matrix requires nested Lists".into());
        };
        math::linear::matrix::work(function, list)?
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
    args: &crate::prelude::ArgMap,
    context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    let (end, start, step) = (
        a.usize("end")?,
        a.usize_or("start", 0)?,
        a.usize_or("step", 1)?,
    );
    let count = math::range_count(start, end, step)?;
    if count > context.limits.max_iterations {
        return Err(format!(
            "range would create {count} items; iteration limit is {}",
            context.limits.max_iterations
        ));
    }
    let values = (start..end)
        .step_by(step)
        .map(|v| Value::scalar(v as u64))
        .collect();
    Ok(Value::List(List::typed(Type::number(), values)))
}

pub(crate) fn get(
    _name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    a.req("items")?.lookup(a.req("index")?)
}

pub(crate) fn data(
    _name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    Ok(Value::Data(ebi_data::to_shared_json(
        Args::new(args).req("value")?,
    )?))
}

pub(crate) fn keys(
    _name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    let keys: Vec<String> = match Args::new(args).req("value")? {
        Value::Dict(values) => values.keys().cloned().collect(),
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
        keys.into_iter().map(|k| Value::String(k.into())).collect(),
    )))
}

pub(crate) fn some(
    _name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    Ok(Value::some(Args::new(args).req("value")?.clone()))
}

pub(crate) fn unwrap(
    _name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    match a.req("option")? {
        Value::Some(value) => Ok(value.as_ref().clone()),
        Value::None => Ok(a.req("default")?.clone()),
        _ => Err("expected Option".into()),
    }
}

pub(crate) fn str(
    _name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    math::format::value(
        a.req("value")?,
        a.str_or("format", "")?,
        a.opt_str("conversion")?,
    )
    .map(|text| Value::String(text.into()))
}

pub(crate) fn cast(
    name: &str,
    args: &crate::prelude::ArgMap,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let (cast, fallible) = math::cast::Cast::function(name).expect("registered cast");
    let value = Args::new(args).req("value")?;
    if let Value::String(text) = value {
        context.charge_work(text.len())?;
    }
    cast.call(value, fallible)
        .map_err(|message| format!("{name}: {message}"))
}

pub(crate) fn bg(
    _name: &str,
    args: &crate::prelude::ArgMap,
    context: Context<'_>,
) -> Result<Value, String> {
    context.animation.background = Args::new(args).color("color")?;
    Ok(Value::Unit)
}

pub(crate) fn always(
    _name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    let Value::Predicate(mut predicate) = Args::new(args).req("condition")?.clone() else {
        return Err("always requires a visual relationship".into());
    };
    Arc::make_mut(&mut predicate).continuous = true;
    Ok(Value::Predicate(predicate))
}

pub(crate) fn math_function(
    name: &str,
    args: &crate::prelude::ArgMap,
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

pub(crate) const RELATIONS: &[(&str, Relation, &str)] = &[
    (
        "above",
        Relation::Above,
        "Build a layout predicate requiring one element to lie above another with the optional gap.",
    ),
    (
        "below",
        Relation::Below,
        "Build a layout predicate requiring one element to lie below another with the optional gap.",
    ),
    (
        "left_of",
        Relation::LeftOf,
        "Build a layout predicate requiring one element to lie left of another with the optional gap.",
    ),
    (
        "right_of",
        Relation::RightOf,
        "Build a layout predicate requiring one element to lie right of another with the optional gap.",
    ),
    (
        "overlaps",
        Relation::Overlaps,
        "Build a layout predicate requiring two elements' bounds to intersect.",
    ),
    (
        "disjoint",
        Relation::Disjoint,
        "Build a layout predicate requiring two elements to remain separated.",
    ),
    (
        "contains",
        Relation::Contains,
        "Build a layout predicate requiring the first element to enclose the second with the optional inset.",
    ),
    (
        "touches",
        Relation::Touches,
        "Build a layout predicate requiring two bounds to touch within the specified tolerance.",
    ),
];

pub(crate) fn relationship(
    name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    let inside = name == "inside_canvas";
    let left = a.element(if inside { "element" } else { "a" })?;
    let right = (!inside)
        .then(|| a.element("b").map(|e| e.as_ref().clone()))
        .transpose()?;
    let relation = RELATIONS
        .iter()
        .find_map(|&(n, r, _)| (n == name).then_some(r))
        .unwrap_or(Relation::InsideCanvas);
    let gap = number(args, "gap", 0.into())?;
    if gap < 0.into() {
        return Err("relationship gap must be nonnegative".into());
    }
    Ok(Value::Predicate(Arc::new(Predicate {
        left: left.as_ref().clone(),
        right,
        relation,
        gap,
        continuous: false,
    })))
}

pub(crate) fn element(
    name: &str,
    args: &crate::prelude::ArgMap,
    mut context: Context<'_>,
) -> Result<Value, String> {
    if name == "Outline"
        && let Some(path) = args.get("path")
    {
        let len = match path {
            Value::String(d) => d.len(),
            Value::Record(fields) => fields
                .get("path")
                .and_then(|v| v.string().ok())
                .map_or(1, str::len),
            _ => 1,
        };
        context.charge_work(len.max(1))?;
    }
    make_element(name, args, context.module, context.identity, context.span)
}

pub(crate) fn make_element(
    name: &str,
    args: &crate::prelude::ArgMap,
    module: &str,
    identity: &[String],
    span: Span,
) -> Result<Value, String> {
    let a = Args::new(args);
    let font_weight = a
        .get("font_weight")
        .map(text::parse_font_weight)
        .transpose()?;
    let mut shaped_position = None;
    let geometry = match name {
        "Outline" => {
            let (d, default_pos) = match a.req("path")? {
                Value::String(d) => (d.as_ref(), None),
                Value::Record(fields) => {
                    let rec = Args::named(fields, "Outline");
                    let pos = rec.vec2("position")?;
                    if !matches!(pos.unit, Unit::Length | Unit::Percent) {
                        return Err(
                            "position requires a two-element numeric List with matching pt or % units"
                                .into(),
                        );
                    }
                    (rec.str("path")?, Some(pos))
                }
                _ => {
                    return Err(
                        "Outline requires an SVG path String, ShapedPart, or ShapedGlyph".into(),
                    );
                }
            };
            let segments = math::outline::parse_svg_path(d, math::outline::MAX_OUTLINE_SEGMENTS)?;
            let bounds = math::outline::bounds(&segments);
            shaped_position = default_pos;
            Geometry::Outline {
                outline: Arc::new(segments),
                bounds,
            }
        }
        "TracedPath" => Geometry::Polyline {
            points: Arc::new(vec![a.element("target")?.position]),
            width: positive(args, "width", 1.into())?,
        },
        "Path" => {
            let start = a.vec2("start")?;
            let segments = math::path::parse(a.req("segments")?)?;
            let closed = a.bool_or("closed", false)?;
            let bounds = math::path::bounds(&math::path::build(start, &segments, closed)?);
            Geometry::Path {
                start,
                segments: Arc::new(segments),
                closed,
                bounds,
                width: if closed && !args.contains_key("width") {
                    None
                } else {
                    Some(positive(args, "width", 1.into())?)
                },
            }
        }
        "Box" => Geometry::Box {
            children: a
                .get("children")
                .map(|value| {
                    value
                        .list()?
                        .iter()
                        .map(|v| v.element().map(|c| c.as_ref().clone()))
                        .collect::<Result<imbl::Vector<_>, String>>()
                })
                .transpose()?
                .unwrap_or_default(),
            radius: CornerRadius::default(),
        },
        "Text" => {
            let Value::Font(font) = a.req("font")? else {
                return Err(
                    "Text requires Font(\"file.ttf\") or Font([\"Family\", \"sans-serif\"])".into(),
                );
            };
            let Value::String(text) = a.req("text")? else {
                return Err("expected a string".into());
            };
            let size = positive(args, "font_size", 24.into())?;
            let weight = font_weight.unwrap_or_else(|| text::NORMAL_FONT_WEIGHT.into());
            ebi_data::font::geometry(font, text.clone(), size, weight, false)?.0
        }
        _ => return Err(format!("native '{name}' has no implementation")),
    };
    let mut result = make_element_with_geometry(name, args, geometry, module, identity, span)?;
    if let Value::Element(element) = &mut result {
        if let Some(weight) = font_weight {
            Arc::make_mut(element).layout.text.font_weight = Some(weight);
        }
        if let Some(pos) = shaped_position {
            let el = Arc::make_mut(element);
            if !args.contains_key("position") {
                el.position = pos;
            }
            if !args.contains_key("position_mode") {
                el.layout.position_mode = PositionMode::Absolute;
            }
        }
    }
    Ok(result)
}

pub(crate) fn default_element_id(
    args: Args<'_>,
    module: &str,
    identity: &[String],
    span: Span,
) -> Result<String, String> {
    let id = args
        .opt_str("id")?
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{module}:{}:{}", span.start, identity.join("/")));
    if id.is_empty() {
        return Err("element id must be nonempty".into());
    }
    Ok(id)
}

/// All native elements share one layout/style initializer; media supplies its real geometry.
pub(crate) fn make_element_with_geometry(
    name: &str,
    args: &crate::prelude::ArgMap,
    geometry: Geometry,
    module: &str,
    identity: &[String],
    span: Span,
) -> Result<Value, String> {
    let a = Args::new(args);
    let id = default_element_id(a, module, identity, span)?;
    let group = matches!(geometry, Geometry::Box { .. });
    let position = a.opt_vec2("position")?.unwrap_or(Vec2::zero(Unit::Length));
    if !matches!(position.unit, Unit::Length | Unit::Percent) {
        return Err(
            "position requires a two-element numeric List with matching pt or % units".into(),
        );
    }
    let fill = match a.get("fill") {
        Some(value) => Paint::from_value(value)?,
        None => Color::parse(if name == "Box" {
            "transparent"
        } else {
            "light1"
        })?
        .into(),
    };
    let opacity = number(args, "opacity", 1.into())?;
    if !(Fraction::from(0)..=Fraction::from(1)).contains(&opacity) {
        return Err("opacity must be in [0, 1]".into());
    }
    let default_align = if group { Align::Start } else { Align::Center };
    let traced = name == "TracedPath";
    let mut layout = Layout {
        text: text::Layout {
            cursors: a
                .get("cursors")
                .map(text::Cursor::list)
                .transpose()?
                .unwrap_or_default(),
            white_space: a.opt_parsed("white_space", text::WhiteSpace::parse)?,
            overflow_wrap: a.opt_parsed("overflow_wrap", text::OverflowWrap::parse)?,
            ..Default::default()
        },
        x_align: a.enum_or("x_align", default_align)?,
        y_align: a.enum_or("y_align", default_align)?,
        position_mode: if traced {
            PositionMode::Absolute
        } else {
            a.parsed(
                "position_mode",
                PositionMode::default(),
                PositionMode::parse,
            )?
        },
        direction: a
            .opt_parsed("flex_direction", Direction::parse)?
            .or_else(|| (name == "Box").then_some(Direction::Column)),
        flex: args.contains_key("flex_direction"),
        flex_grow: number(args, "flex_grow", 0.into())?,
        flex_shrink: number(args, "flex_shrink", 1.into())?,
        flex_basis: a.opt_number("flex_basis")?,
        gap: number(args, "gap", 0.into())?,
        padding: number(args, "padding", 0.into())?,
        corner_style: a.parsed("corner_style", CornerStyle::default(), CornerStyle::parse)?,
        material: a
            .get("material")
            .map(Material::from_value)
            .transpose()?
            .map(Arc::new),
        effects: a.get("effects").map(effect::list).transpose()?.flatten(),
        justify: a.enum_or("justify", Justify::Start)?,
        align: a.enum_or("align", Align::Start)?,
        wrap: a.bool_or("wrap", false)?,
        stroke_style: paint::StrokeStyle::from_values(a.get("cap"), a.get("join"))?,
        trace: traced
            .then(|| math::trace::Trace::read(a).map(Arc::new))
            .transpose()?,
        projected_anchor: traced,
        width: if traced || name == "Path" {
            None
        } else {
            a.opt_number("width")?
        },
        height: a.opt_number("height")?,
        ..Default::default()
    };
    let default_overflow = a.parsed("overflow", Overflow::default(), Overflow::parse)?;
    let overflow_x = a.parsed("overflow_x", default_overflow, Overflow::parse)?;
    let overflow_y = a.parsed("overflow_y", default_overflow, Overflow::parse)?;
    if (overflow_x.clips() || overflow_y.clips()) && geometry.children().is_none() {
        return Err(format!(
            "{name} has no scrollable children; put it inside a container with overflow"
        ));
    }
    layout.configure_overflow(overflow_x, overflow_y, a.opt_vec2("scroll")?)?;
    if layout.flex_grow < 0.into()
        || layout.flex_shrink < 0.into()
        || !math::finite(&layout.flex_grow)
        || !math::finite(&layout.flex_shrink)
    {
        return Err("flex_grow and flex_shrink must be finite and nonnegative".into());
    }
    if layout.width.into_iter().chain(layout.height).any(|v| {
        !matches!(v.unit, Unit::Length | Unit::Percent)
            || !math::finite(&v.value)
            || v.value < 0.into()
            || v.value == 0.into() && name != "Box"
    }) {
        return Err("layout width and height must be positive".into());
    }
    if layout.gap < 0.into() || layout.padding < 0.into() {
        return Err("layout gap and padding must be nonnegative".into());
    }
    let border_width = nonnegative(
        args,
        "border_width",
        if args.contains_key("border_color") {
            1.into()
        } else {
            0.into()
        },
    )?;
    let stroke = (border_width > 0.into())
        .then(|| {
            Ok::<_, String>(paint::Stroke {
                paint: a.color_or("border_color", "light5")?.into(),
                width: border_width,
            })
        })
        .transpose()?;
    let mut element = Element {
        id,
        geometry: geometry.into(),
        position,
        rotation: number(args, "rotation", 0.into())?,
        scale: nonnegative(args, "scale", 1.into())?,
        opacity,
        fill,
        stroke,
        reveal: Reveal::default(),
        horizontal: HorizontalTransform::default(),
        layout,
    };
    if name == "Path" {
        for (key, property) in [("progress", Property::Reveal), ("span", Property::PathSpan)] {
            if let Some(value) = a.opt(key) {
                element.set(property, value.clone())?;
            }
        }
    }
    if matches!(
        element.geometry.as_ref(),
        Geometry::Box { .. } | Geometry::Media { .. }
    ) && let Some(radius) = a.get("radius")
    {
        element.set_corner_radius(CornerRadius::from_value(radius)?);
    }
    Ok(Value::Element(Arc::new(element)))
}

pub(crate) fn overlay(
    args: &crate::prelude::ArgMap,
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
    args: &crate::prelude::ArgMap,
    context: &Context<'_>,
    projection: math::projection::Plot,
    size: [f64; 2],
) -> Result<Value, String> {
    let mut layout: imbl::OrdMap<String, Value> = args
        .iter()
        .filter(|(key, _)| crate::prelude::element_parameter_type(key).is_some())
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    for (key, size) in ["width", "height"].into_iter().zip(size) {
        layout
            .entry(key.into())
            .or_insert(Value::length(math::from_visual_f64(size)?));
    }
    if !matches!(projection, math::projection::Plot::Scene(_)) {
        layout.remove("fill");
    }
    let mut root = overlay(&layout, context.module, context.identity, context.span)?;
    math::projection::Plot::update(Arc::make_mut(&mut root), projection)?;
    Ok(Value::Element(root))
}

/// Native composites share the same Box representation as authored containers.
/// Generated chart coordinates are normalized once into an intrinsic, non-flow box.
pub(crate) fn composition(
    args: &crate::prelude::ArgMap,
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
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        let mut bounds = Vec::with_capacity(children.len());
        for child in children.iter_mut() {
            layout::resolve(child, 0., 0.)?;
            let b = verify::bounds(child)?;
            for axis in 0..2 {
                low[axis] = low[axis].min(b.min.values[axis]);
                high[axis] = high[axis].max(b.max.values[axis]);
            }
            bounds.push(b);
        }
        for (child, bounds) in children.iter_mut().zip(bounds) {
            child.position =
                Vec2::length(bounds.min.values[0] - low[0], bounds.min.values[1] - low[1]);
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
    args: &crate::prelude::ArgMap,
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
    args: &crate::prelude::ArgMap,
    name: &str,
    default: Fraction,
) -> Result<Fraction, String> {
    let value = number(args, name, default)?;
    if value <= 0.into() {
        Err(format!("{name} must be positive"))
    } else {
        Ok(value)
    }
}

fn nonnegative(
    args: &crate::prelude::ArgMap,
    name: &str,
    default: Fraction,
) -> Result<Fraction, String> {
    let value = number(args, name, default)?;
    if !math::finite(&value) || value < 0.into() {
        Err(format!("{name} must be finite and nonnegative"))
    } else {
        Ok(value)
    }
}

pub(crate) const TIMECODE_FIELDS: [&str; 4] = ["hours", "minutes", "seconds", "frames"];

pub(crate) fn timecode(
    name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    use math::temporal;
    let a = Args::new(args);
    let rate = a.number("fps")?.value;
    if name == "frame_index" {
        return Ok(Value::scalar(temporal::frame_index(
            a.number("time")?.value,
            rate,
        )?));
    }
    let frame =
        math::integer_i64(a.number("frame")?.value).ok_or("timecode frame is out of range")?;
    let value = temporal::smpte_timecode(frame, rate, a.bool_or("drop_frame", false)?)
        .ok_or("timecode requires a nonnegative frame and positive rate in range")?;
    if name == "timecode" {
        return Ok(Value::String(temporal::format_smpte_timecode(value).into()));
    }
    Ok(Value::record(
        TIMECODE_FIELDS
            .into_iter()
            .zip([value.hours, value.minutes, value.seconds, value.frames])
            .map(|(name, v)| (name, Value::scalar(v))),
    ))
}

pub(crate) fn lerp(
    _name: &str,
    args: &crate::prelude::ArgMap,
    mut context: Context<'_>,
) -> Result<Value, String> {
    use math::operations::{binary, binary_work};
    let a = Args::new(args);
    let mut combine = |operator, left, right| {
        context.charge_work(binary_work(operator, &left, &right))?;
        binary(operator, left, right)
    };
    let start = a.req("a")?.clone();
    let delta = combine("-", a.req("b")?.clone(), start.clone())?;
    let delta = combine("*", delta, a.req("progress")?.clone())?;
    combine("+", start, delta)
}

pub(crate) fn shape_text(
    _name: &str,
    args: &crate::prelude::ArgMap,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::named(args, "shape_text");
    let text = a.str("text")?;
    let Value::Font(font) = a.req("font")? else {
        return Err(
            "shape_text requires Font(\"file.ttf\") or Font([\"Family\", \"sans-serif\"])".into(),
        );
    };
    let size = positive(args, "font_size", 24.into())?;
    let weight = a
        .get("font_weight")
        .map(text::parse_font_weight)
        .transpose()?
        .unwrap_or_else(|| text::NORMAL_FONT_WEIGHT.into());
    let italic = a.bool_or("italic", false)?;
    let width = a
        .opt_number("width")?
        .map(|n| {
            if n.unit != Unit::Length || !math::finite(&n.value) || n.value <= 0.into() {
                Err("shape_text width must be a positive Length".to_owned())
            } else {
                Ok(n.value)
            }
        })
        .transpose()?;
    let white_space = a.parsed(
        "white_space",
        text::WhiteSpace::Normal,
        text::WhiteSpace::parse,
    )?;
    let overflow_wrap = a.parsed(
        "overflow_wrap",
        text::OverflowWrap::Normal,
        text::OverflowWrap::parse,
    )?;
    let tracking = match a.opt_number("tracking")? {
        Some(n) => {
            if n.unit != Unit::Length || !math::finite(&n.value) {
                return Err("shape_text tracking must be a finite Length".into());
            }
            n.value
        }
        None => 0.into(),
    };
    let line_spacing = positive(args, "line_spacing", 1.into())?;
    let align = a.parsed(
        "align",
        math::outline::TextAlign::Left,
        math::outline::TextAlign::parse,
    )?;
    let split = a.parsed(
        "split",
        math::outline::SplitMode::Components,
        math::outline::SplitMode::parse,
    )?;
    context.charge_work(text.len().max(1))?;
    let options = ebi_data::font::ShapeTextOptions {
        size,
        weight,
        italic,
        recipe: text::Recipe {
            white_space,
            overflow_wrap,
            width,
        },
        tracking,
        line_spacing,
        align,
        split,
    };
    let shaped = ebi_data::font::shape_text(font, text, &options, context.limits.data.max_bytes)?;
    let path_work = shaped
        .glyphs
        .iter()
        .map(|g| g.path.len())
        .chain(shaped.parts.iter().map(|p| p.path.len()))
        .fold(0usize, usize::saturating_add);
    context.charge_work(
        shaped
            .glyphs
            .len()
            .saturating_add(shaped.parts.len())
            .saturating_add(path_work / 16)
            .max(1),
    )?;

    let (mut bytes, mut items) = context.value_budget();
    let pt = |v: [f64; 2]| Value::from_vector(v.to_vec(), Unit::Length);
    let part_ty = math::outline::part_type();
    let glyph_ty = math::outline::glyph_type();
    let mut glyphs = Vec::with_capacity(shaped.glyphs.len());
    let mut all_parts = Vec::with_capacity(shaped.parts.len());

    for g in &shaped.glyphs {
        let mut glyph_parts = Vec::with_capacity(g.parts.len());
        for p in &g.parts {
            let value = Value::record([
                ("text", Value::String(p.text.clone())),
                ("glyph_index", Value::scalar(p.glyph_index)),
                ("part_index", Value::scalar(p.part_index)),
                ("position", pt(p.position)?),
                ("size", pt(p.size)?),
                (
                    "bounds",
                    Value::record([("min", pt(p.bounds_min)?), ("max", pt(p.bounds_max)?)]),
                ),
                ("path", Value::String(p.path.clone())),
                ("contours", Value::scalar(p.contours)),
            ]);
            context.charge_value(&value, &mut bytes, &mut items)?;
            all_parts.push(value.clone());
            glyph_parts.push(value);
        }
        let glyph = Value::record([
            ("text", Value::String(g.text.clone())),
            ("index", Value::scalar(g.index)),
            ("character", Value::scalar(g.character)),
            ("line", Value::scalar(g.line)),
            ("position", pt(g.position)?),
            ("size", pt(g.size)?),
            ("advance", Value::length(math::from_f64(g.advance)?)),
            ("path", Value::String(g.path.clone())),
            (
                "parts",
                Value::List(List::typed(part_ty.clone(), glyph_parts)),
            ),
        ]);
        context.charge_value(&glyph, &mut bytes, &mut items)?;
        glyphs.push(glyph);
    }

    let result = Value::record([
        ("width", Value::length(math::from_f64(shaped.width)?)),
        ("height", Value::length(math::from_f64(shaped.height)?)),
        ("baseline", Value::length(math::from_f64(shaped.baseline)?)),
        ("glyphs", Value::List(List::typed(glyph_ty, glyphs))),
        ("parts", Value::List(List::typed(part_ty, all_parts))),
    ]);
    Ok(result)
}
