//! Authoring and timeline integration for the vector formula Box.
use crate::{
    native::{self, Context},
    prelude::{self, Builtin, MarkupContent, Parameter, opt, params},
};
use ebi_core::{
    args::Args,
    math::latex::{self, Formula, MathFont},
    *,
};
use imbl::{OrdMap, Vector};
use std::sync::Arc;

const BOLD_FONT_WEIGHT: u16 = 700;

pub(crate) fn register(output: &mut Vec<Builtin>, common: Vec<Parameter>) {
    output.push(
        Builtin::pure(
            "Tex",
            "Typeset LaTeX math in a Box. Pass math as a literal markup body or a raw string.",
            params![
                "text": Type::String, ?"font_size": Type::length(), ?"color": Type::Color,
                ?"display": Type::Bool, ?"font": MathFont::ty(),
                ?"font_weight": Type::number(), ..common, ..[prelude::corner_radius_parameter()],
            ],
            Type::Element,
            construct,
        )
        .with_content(MarkupContent::Literal {
            parameter: "text",
            dedent: true,
        }),
    );
}

pub(crate) fn part_parameters() -> [Parameter; 2] {
    [opt("part", Type::String), opt("occurrence", Type::number())]
}

pub(crate) fn matches_parameter() -> Parameter {
    let selector = Type::union_of([
        Type::String,
        Type::record([("part", Type::String), ("occurrence", Type::number())]),
    ]);
    opt(
        "matches",
        Type::list(Type::record([("from", selector.clone()), ("to", selector)])),
    )
}

fn fragment(source: &str, value: &Value) -> Result<std::ops::Range<usize>, String> {
    match value {
        Value::String(part) => latex::part(source, part, 1),
        _ => {
            let a = Args::new(value.fields()?);
            latex::part(source, a.str("part")?, a.usize("occurrence")?)
        }
    }
}

fn construct(
    _name: &str,
    args: &OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    let (source, display) = latex::expression(a.str("text")?);
    let weight = a
        .get("font_weight")
        .map(text::parse_font_weight)
        .transpose()?
        .unwrap_or_else(|| text::NORMAL_FONT_WEIGHT.into());
    let formula = Arc::new(Formula {
        source: source.into(),
        size: native::number(args, "font_size", 24.into())?,
        font: a.parsed("font", MathFont::default(), MathFont::parse)?,
        bold: weight > ((text::NORMAL_FONT_WEIGHT + BOLD_FONT_WEIGHT) / 2).into(),
        display: a.bool_or("display", display)?,
        color: a.color_or("color", "light1")?,
        matches: None,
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
        .expect("Tex Box")
        .push_back(frame);
    Ok(Value::Element(root))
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
        .expect("Tex content Box") = children;
    Ok(frame)
}

pub(crate) fn execute_effect(
    name: &str,
    view: &Element,
    args: &OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    let select = name == "Code.select";
    if (select && args.contains_key("ranges"))
        || (!select
            && ["font", "src", "to", "range", "file"]
                .iter()
                .any(|key| args.contains_key(*key)))
    {
        return Err("Tex selection and edits use part= and optional occurrence= instead of Code ranges or files".into());
    }
    if !select && a.opt_str("animation")?.is_some_and(|v| v != "morph") {
        return Err("Tex edits use animation=\"morph\"".into());
    }
    let start = *context.cursor;
    if context
        .window()
        .interval(start, context.duration)?
        .is_none()
    {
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
        return Err("the previous Tex edit was clipped before completion".into());
    }
    let Value::Element(current) =
        context
            .animation
            .sample_property(view, Property::Latex, start)?
    else {
        unreachable!("Tex formula property");
    };
    let formula = current.layout.latex.as_ref().expect("Tex formula source");
    let part = a.opt_str("part")?;
    let occurrence = a.opt_usize("occurrence")?;
    if occurrence.is_some() && part.is_none() {
        return Err("Tex occurrence requires part=".into());
    }
    let range = part
        .map(|part| latex::part(&formula.source, part, occurrence.unwrap_or(1)))
        .transpose()?;
    // Correspondence belongs only to the incoming edit, never to the next transition.
    let mut next = formula.as_ref().clone();
    next.matches = None;
    let color;
    let selection = if select {
        color = a.color_or("color", "blue2")?;
        range.map(|r| (r, &color))
    } else {
        let text = a.str("code")?;
        next.source = if let Some(range) = range {
            let mut changed = formula.source.to_string();
            changed.replace_range(range, text);
            changed.into()
        } else {
            latex::expression(text).0.into()
        };
        None
    };
    let mut target = typeset(view, Arc::new(next), selection, &mut context)?;
    if let Some(matches) = a.opt_list("matches")? {
        if matches.is_empty() || matches.len() > latex::MAX_DRAW_ITEMS {
            return Err(format!(
                "Tex matches requires 1 to {} pairs",
                latex::MAX_DRAW_ITEMS
            ));
        }
        let dest = &target
            .layout
            .latex
            .as_ref()
            .expect("typeset formula")
            .source;
        context
            .charge_work((matches.len() + 2).saturating_mul(formula.source.len() + dest.len()))?;
        let ranges = matches
            .iter()
            .map(|pair| {
                let pair = Args::new(pair.fields()?);
                Ok([
                    fragment(&formula.source, pair.req("from")?)?,
                    fragment(dest, pair.req("to")?)?,
                ])
            })
            .collect::<Result<Vec<_>, String>>()?;
        let plan = latex::Matches::new(&current, &target, ranges)?;
        Arc::make_mut(target.layout.latex.as_mut().expect("typeset formula")).matches =
            Some(Arc::new(plan));
    } else if target == *current {
        return Ok(Value::Unit);
    }
    let to = Value::Element(Arc::new(target));
    let mut retained = *context.retained_bytes;
    let mut items = context.limits.data.max_values;
    context.charge_value(&to, &mut retained, &mut items)?;
    context.schedule_property(
        view.clone(),
        Property::Latex,
        Some(Value::Element(current)),
        to,
    )?;
    *context.retained_bytes = retained;
    Ok(Value::Unit)
}
