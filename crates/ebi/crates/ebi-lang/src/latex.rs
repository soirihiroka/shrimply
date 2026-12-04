//! Authoring and timeline integration for the vector formula Box.
use crate::{
    native::{self, Context},
    prelude::{self, Builtin, MarkupContent, Parameter, parameter},
};
use ebi_core::{
    math::latex::{self, Formula, MathFont},
    *,
};
use imbl::{OrdMap, Vector};
use std::sync::Arc;

const BOLD_FONT_WEIGHT: u16 = 700;

pub(crate) fn register(output: &mut Vec<Builtin>, common: Vec<Parameter>) {
    let mut parameters = vec![
        parameter("text", Type::String, true),
        parameter("font_size", Type::Numeric(Unit::Length), false),
        parameter("color", Type::Color, false),
        parameter("display", Type::Bool, false),
        parameter(
            "font",
            Type::string_choices(MathFont::OPTIONS.map(|(name, _)| name)),
            false,
        ),
        parameter("font_weight", Type::Numeric(Unit::Number), false),
    ];
    parameters.extend(common);
    parameters.push(prelude::corner_radius_parameter());
    let mut builtin = Builtin::pure(
        "Latex",
        "Typeset LaTeX math in a Box. Pass math as a literal markup body or a raw string.",
        parameters,
        Type::Element,
        construct,
    );
    builtin.content = MarkupContent::Literal {
        parameter: "text",
        dedent: true,
    };
    output.push(builtin);
}

pub(crate) fn part_parameters() -> [Parameter; 2] {
    [
        parameter("part", Type::String, false),
        parameter("occurrence", Type::Numeric(Unit::Number), false),
    ]
}

fn construct(
    _name: &str,
    args: &OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let (source, display) = latex::expression(native::required(args, "text")?.string()?);
    let weight = args
        .get("font_weight")
        .map(ebi_core::text::parse_font_weight)
        .transpose()?
        .unwrap_or_else(|| ebi_core::text::NORMAL_FONT_WEIGHT.into());
    let formula = Arc::new(Formula {
        source: source.into(),
        size: native::number(args, "font_size", 24.into())?,
        font: args
            .get("font")
            .map(|value| MathFont::parse(value.string()?))
            .transpose()?
            .unwrap_or_default(),
        bold: weight > ((ebi_core::text::NORMAL_FONT_WEIGHT + BOLD_FONT_WEIGHT) / 2).into(),
        display: args
            .get("display")
            .map(Value::boolean)
            .transpose()?
            .unwrap_or(display),
        color: color(args, "light1")?,
    });
    let Value::Element(mut root) = native::make_element_with_geometry(
        "Box",
        args,
        Geometry::Box {
            children: Vector::new(),
            radius: Default::default(),
        },
        context.module,
        context.identity,
        context.span,
    )?
    else {
        unreachable!("Box constructor");
    };
    let frame = typeset(&root, formula, None, &mut context)?;
    let element = Arc::make_mut(&mut root);
    element.layout.flex = true;
    Arc::make_mut(&mut element.geometry)
        .children_mut()
        .expect("Latex Box")
        .push_back(frame);
    Ok(Value::Element(root))
}

fn color(args: &OrdMap<String, Value>, default: &str) -> Result<Color, String> {
    match args.get("color") {
        Some(Value::Color(color)) => Ok(color.clone()),
        None => Color::parse(default),
        _ => Err("Latex color requires a Color".into()),
    }
}

fn typeset(
    root: &Element,
    formula: Arc<Formula>,
    selection: Option<(std::ops::Range<usize>, &Color)>,
    context: &mut Context<'_>,
) -> Result<Element, String> {
    context.charge_work(
        formula
            .source
            .len()
            .saturating_mul(1 + usize::from(selection.is_some())),
    )?;
    let typeset = latex::typeset(
        &formula,
        selection,
        context.limits.data.max_bytes,
        context
            .limits
            .max_elements
            .min(context.limits.data.max_values),
    )?;
    context.charge_work(typeset.ink.len())?;
    let id = format!("{}/@latex", root.id);
    let [width, height] = typeset.size.map(|value| {
        Some(Number {
            value,
            unit: Unit::Length,
        })
    });
    let mut frame = Element {
        id,
        geometry: Geometry::Box {
            children: Vector::new(),
            radius: Default::default(),
        }
        .into(),
        position: Vec2::zero(Unit::Length),
        rotation: 0.into(),
        scale: 1.into(),
        opacity: 1.into(),
        fill: Color::parse("transparent")?.into(),
        stroke: None,
        reveal: Default::default(),
        horizontal: Default::default(),
        layout: Layout {
            latex: Some(formula),
            width,
            height,
            ..Default::default()
        },
    };
    let children = typeset
        .ink
        .into_iter()
        .map(|shape| Element {
            id: format!("{}/{}", frame.id, shape.key),
            position: shape.position,
            geometry: Arc::new(shape.geometry),
            fill: shape.color.into(),
            layout: Layout {
                position_mode: PositionMode::Absolute,
                x_align: Align::Start,
                y_align: Align::Start,
                ..Default::default()
            },
            ..frame.clone()
        })
        .collect();
    *Arc::make_mut(&mut frame.geometry)
        .children_mut()
        .expect("Latex content Box") = children;
    Ok(frame)
}

pub(crate) fn execute_effect(
    name: &str,
    view: &Element,
    args: &OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let select = name == "Code.select";
    if (select && args.contains_key("ranges"))
        || (!select
            && ["font", "src", "to", "range", "file"]
                .iter()
                .any(|key| args.contains_key(*key)))
    {
        return Err("Latex selection and edits use part= and optional occurrence= instead of Code ranges or files".into());
    }
    if !select
        && args
            .get("animation")
            .map(Value::string)
            .transpose()?
            .is_some_and(|value| value != "morph")
    {
        return Err("Latex edits use animation=\"morph\"".into());
    }
    let start = *context.cursor;
    let window = math::temporal::Window {
        cycle: context.cycle,
        clip: context.clip,
    };
    if window.interval(start, context.duration)?.is_none() {
        return Ok(Value::Unit);
    }
    if context
        .animation
        .tracks
        .get(&view.id)
        .and_then(|tracks| tracks.get(&Property::Latex))
        .and_then(Vector::back)
        .is_some_and(|track| {
            track.end <= start && track.interpolation.is_some_and(|(_, end)| end > track.end)
        })
    {
        return Err("the previous Latex edit was clipped before completion".into());
    }
    let Value::Element(current) =
        context
            .animation
            .sample_property(view, Property::Latex, start)?
    else {
        unreachable!("Latex formula property");
    };
    let formula = current.layout.latex.as_ref().expect("Latex formula source");
    let part = args.get("part").map(Value::string).transpose()?;
    let occurrence = args
        .get("occurrence")
        .map(|value| value.number()?.usize())
        .transpose()?;
    if occurrence.is_some() && part.is_none() {
        return Err("Latex occurrence requires part=".into());
    }
    let range = part
        .map(|part| latex::part(&formula.source, part, occurrence.unwrap_or(1)))
        .transpose()?;
    let target = if select {
        let color = color(args, "blue2")?;
        typeset(
            view,
            formula.clone(),
            range.map(|range| (range, &color)),
            &mut context,
        )?
    } else {
        let text = native::required(args, "code")?.string()?;
        let mut target = formula.as_ref().clone();
        target.source = if let Some(range) = range {
            let mut changed = formula.source.to_string();
            changed.replace_range(range, text);
            changed.into()
        } else {
            latex::expression(text).0.into()
        };
        typeset(view, Arc::new(target), None, &mut context)?
    };
    if target == *current {
        return Ok(Value::Unit);
    }
    let to = Value::Element(Arc::new(target));
    let mut retained = *context.retained_bytes;
    let mut items = context.limits.data.max_values;
    value_budget::charge(
        &to,
        &mut retained,
        &mut items,
        context.limits.data.max_depth,
    )?;
    context.animation.schedule_in_window(
        &[Motion {
            element: view.clone(),
            property: Property::Latex,
            from: Some(Value::Element(current)),
            to,
            reveal: None,
            horizontal: None,
            easing: None,
        }],
        start,
        context.duration,
        context.easing,
        window,
    )?;
    *context.retained_bytes = retained;
    Ok(Value::Unit)
}
