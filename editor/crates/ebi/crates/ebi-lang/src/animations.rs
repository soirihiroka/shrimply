//! Element-owned animation methods share one typed registry and timeline scheduler.
mod transform;

use crate::{
    native::{Context, number},
    prelude::{Builtin, Execution, opt, req},
};
use ebi_core::{args::Args, *};

macro_rules! animations {
    (@ease) => { easing_type() };
    (@ease $ce:tt) => { Type::union_of([easing_type(), Type::curve(Type::number())]) };
    (@dur) => { Fraction::new(3u64, 10u64) };
    (@dur $dur:expr) => { $dur };
    ($( $kind:ident => $name:literal, $doc:literal, $easing:ident $(, to: $to:expr)? $(, from: $from:expr)? $(, extra: [$($extra:expr),*])? $(, dur: $dur:expr)? $(, curve_ease: $ce:tt)?; )*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum Kind { $($kind),* }

        pub(crate) fn definitions() -> &'static [Definition] {
            static DEFINITIONS: std::sync::OnceLock<Vec<Definition>> = std::sync::OnceLock::new();
            DEFINITIONS.get_or_init(|| {
                let target = target_type();
                vec![$({
                    let mut parameters = vec![req("element", target.clone())];
                    $( parameters.push(req("to", $to)); )?
                    $( parameters.push(req("from", $from)); )?
                    parameters.extend([
                        opt("duration", crate::animation_plan::duration_type()),
                        opt("ease", animations!(@ease $($ce)?)),
                    ]);
                    $( parameters.extend([$($extra),*]); )?
                    let mut builtin = Builtin::pure($name, $doc, parameters, Type::Animation, execute)
                        .with_timing(crate::timing::Timing { default: animations!(@dur $($dur)?), easing: Easing::$easing });
                    crate::prelude::finalize(&mut builtin);
                    Definition { builtin, wrapper: stringify!($kind), kind: Kind::$kind }
                }),*]
            })
        }
    };
}

pub(crate) struct Definition {
    pub builtin: Builtin,
    wrapper: &'static str,
    kind: Kind,
}

pub(crate) fn target_type() -> Type {
    Type::union_of([Type::Element, Type::list(Type::Element)])
}

animations! {
    TransformTo => "Element.transform_to", "Morph Paths, Outlines, or empty Boxes into target shapes, keeping the original identities. Lists pair in order unless match_shapes is true.", Smootherstep,
        to: target_type(), extra: [opt("match_shapes", Type::Bool)];
    TransformFromCopy => "Element.transform_from_copy", "Reveal each destination by morphing a copy of a source shape. The source stays visible.", Smootherstep,
        from: target_type(), extra: [opt("match_shapes", Type::Bool)];
    MoveTo => "Element.move_to", "Animate this element to an absolute position or along a two-dimensional Curve.", Spring,
        to: Type::union_of([Type::coordinates(), Type::curve(Type::coordinates())]);
    Shift => "Element.shift", "Animate this element by a relative displacement.", Spring, to: Type::coordinates();
    RotateTo => "Element.rotate_to", "Animate this element to an absolute rotation.", Spring, to: Type::angle();
    ScaleTo => "Element.scale_to", "Animate this element to an absolute scale factor.", Spring, to: Type::number();
    FillTo => "Element.fill_to", "Animate this element's fill to a new paint.", Smootherstep, to: Type::Color;
    FadeIn => "Element.fade_in", "Bring this element into view by increasing its opacity.", Smootherstep;
    FadeOut => "Element.fade_out", "Hide this element by reducing its opacity.", Smootherstep;
    Create => "Element.create", "Reveal this element's outline or geometry over time.", Smootherstep;
    Uncreate => "Element.uncreate", "Reverse the element's creation reveal.", Smootherstep;
    Write => "Element.write", "Reveal the element progressively in writing order.", Smootherstep;
    Unwrite => "Element.unwrite", "Reverse the element's writing reveal.", Smootherstep;
    GrowFromCenter => "Element.grow_from_center", "Grow this element from its center to full size.", Spring;
    ShrinkToCenter => "Element.shrink_to_center", "Shrink this element toward its center.", Spring;
    ExpandX => "Element.expand_x", "Reveal this element horizontally from an origin.", Spring,
        extra: [opt("origin", Type::percent()), opt("offset", Type::length())];
    StretchXTo => "Element.stretch_x_to", "Animate this element's horizontal stretch from a chosen origin.", Spring,
        to: Type::number(), extra: [opt("origin", Type::percent()), opt("offset", Type::length())];
    Ripple => "Element.ripple", "Play a transient press ripple on this Box.", Linear,
        extra: [opt("tint", Type::Color), opt("origin", Type::vec(Type::number(), 2)), opt("grain", Type::number())],
        dur: Fraction::new(math::RIPPLE_DURATION_MS, 1000u64), curve_ease: true;
}

pub(crate) fn definition(name: &str) -> Option<&'static Definition> {
    definitions()
        .iter()
        .find(|d| d.builtin.name == name || d.builtin.name.strip_prefix("Element.") == Some(name))
}

pub(crate) fn methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    let eligible = definitions()[0].builtin.parameters[0].ty.accepts(receiver);
    definitions()
        .iter()
        .filter(move |_| eligible)
        .map(|definition| &definition.builtin)
}

fn execute(
    name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    effect(name, args.clone(), Default::default())
}

pub(crate) fn effect(
    name: &str,
    args: imbl::OrdMap<String, Value>,
    children: imbl::Vector<std::sync::Arc<plan::Animation>>,
) -> Result<Value, String> {
    let definition = definition(name).expect("registered animation");
    let curve = match args.get("to") {
        Some(Value::Curve(curve)) => Some(curve),
        _ => None,
    };
    let natural = curve.and_then(|curve| curve.duration());
    if natural.is_some() && args.contains_key("ease") {
        return Err("keyframed move_to curves use their own easing handles; remove ease=".into());
    }
    let easing = match args.get("ease") {
        Some(Value::Curve(_)) if definition.kind == Kind::Ripple => Easing::Linear,
        Some(ease) => Easing::parse(ease.string()?)?,
        None if curve.is_some() => Easing::Linear,
        None => definition.builtin.timing.easing,
    };
    crate::animation_plan::sized_effect(
        name,
        args,
        natural.unwrap_or(definition.builtin.timing.default),
        easing,
        children,
    )
}

pub(crate) fn wrappers() -> impl Iterator<Item = Builtin> {
    definitions().iter().map(|definition| {
        let mut builtin = definition.builtin.clone();
        builtin.name = definition.wrapper;
        builtin.parameters.remove(0);
        builtin
            .parameters
            .push(opt("children", crate::animation_plan::children_type()));
        builtin.execute = Execution::Native(crate::animation_plan::wrapper);
        builtin
    })
}

pub(crate) fn wrapper_operation(name: &str) -> Option<&'static str> {
    definitions()
        .iter()
        .find(|definition| definition.wrapper == name)
        .map(|definition| definition.builtin.name)
}

pub(crate) fn execute_effect(
    name: &str,
    args: &crate::prelude::ArgMap,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let elements = Args::new(args).elements("element")?;
    context.charge_work(elements.len())?;
    if elements.is_empty() {
        return Err(format!(
            "{name}: target list is empty; provide at least one Element"
        ));
    }
    let definition =
        definition(name).ok_or_else(|| format!("unknown animation operation {name}"))?;
    if matches!(definition.kind, Kind::TransformTo | Kind::TransformFromCopy) {
        transform::schedule(
            &elements,
            Args::new(args),
            definition.kind == Kind::TransformFromCopy,
            &mut context,
        )?;
    } else {
        let motions = elements
            .iter()
            .map(|element| {
                motion(
                    definition,
                    args,
                    element,
                    context.animation,
                    *context.cursor,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        context.schedule(&motions)?;
    }
    *context.cursor = math::temporal::writer_end(*context.cursor, context.duration)?;
    Ok(Value::Unit)
}

fn enter_exit(property: Property, target: Value, enter: bool) -> (Property, Value, Option<Value>) {
    if enter {
        (property, target, Some(Value::scalar(0)))
    } else {
        (property, Value::scalar(0), None)
    }
}

fn motion(
    definition: &Definition,
    args: &crate::prelude::ArgMap,
    element: &Element,
    animation: &Animation,
    cursor: Fraction,
) -> Result<Motion, String> {
    let a = Args::new(args);
    let (name, kind) = (definition.builtin.name, definition.kind);
    let (property, to, from) = match kind {
        Kind::TransformTo | Kind::TransformFromCopy => unreachable!("multi-property transform"),
        Kind::MoveTo => (Property::Position, a.req("to")?.clone(), None),
        Kind::RotateTo => (Property::Rotation, a.req("to")?.clone(), None),
        Kind::Shift => {
            let offset = a.vec2("to")?;
            let mut current = animation
                .sample_property(element, Property::Position, cursor)?
                .vec2()?;
            if current.values.iter().all(|v| *v == 0.0) {
                current.unit = offset.unit;
            }
            if offset.unit != current.unit {
                return Err(
                    "shift and current position must both use pt or both use percentages".into(),
                );
            }
            (
                Property::Position,
                Value::from_vector(
                    vec![
                        math::float_arithmetic("+", current.values[0], offset.values[0])?,
                        math::float_arithmetic("+", current.values[1], offset.values[1])?,
                    ],
                    current.unit,
                )?,
                None,
            )
        }
        Kind::FadeIn | Kind::FadeOut => enter_exit(
            Property::Opacity,
            Value::scalar(element.opacity),
            kind == Kind::FadeIn,
        ),
        Kind::Create | Kind::Write | Kind::Uncreate | Kind::Unwrite => enter_exit(
            Property::Reveal,
            Value::scalar(1),
            matches!(kind, Kind::Create | Kind::Write),
        ),
        Kind::GrowFromCenter | Kind::ShrinkToCenter => {
            if element.layout.x_align != Align::Center || element.layout.y_align != Align::Center {
                return Err(format!(
                    "{name} requires x_align: Align.Center and y_align: Align.Center; use scale_to for an edge-anchored element"
                ));
            }
            enter_exit(
                Property::Scale,
                Value::scalar(element.scale),
                kind == Kind::GrowFromCenter,
            )
        }
        Kind::ScaleTo => {
            let to = a.req("to")?;
            if to.number()?.value <= 0.into() {
                return Err("scale must be positive".into());
            }
            (Property::Scale, to.clone(), None)
        }
        Kind::ExpandX => enter_exit(Property::StretchX, Value::scalar(1), true),
        Kind::StretchXTo => {
            let to = a.req("to")?;
            let n = to.number()?;
            if !math::finite(&n.value) || n.value < 0.into() {
                return Err("horizontal scale must be finite and nonnegative".into());
            }
            (Property::StretchX, to.clone(), None)
        }
        Kind::Ripple => {
            if !matches!(element.geometry.as_ref(), Geometry::Box { .. }) {
                return Err("ripple requires a Box".into());
            }
            (
                Property::Ripple,
                Value::None,
                Some(ripple::Ripple::configuration(args)?),
            )
        }
        Kind::FillTo => {
            if !matches!(
                animation.sample_property(element, Property::Fill, cursor)?,
                Value::Color(_)
            ) {
                return Err("fill_to currently interpolates solid Color fills; a LinearGradient can be set as a static fill, but its stops cannot be interpolated. Animate opacity or transform the gradient-filled element instead.".into());
            }
            (Property::Fill, a.req("to")?.clone(), None)
        }
    };
    Ok(Motion {
        element: element.clone(),
        property,
        to,
        from,
        reveal: match kind {
            Kind::Create | Kind::Uncreate => Some(RevealKind::Create),
            Kind::Write | Kind::Unwrite => Some(RevealKind::Write),
            _ => None,
        },
        horizontal: (kind == Kind::ExpandX
            || kind == Kind::StretchXTo
                && (args.contains_key("origin") || args.contains_key("offset")))
        .then(|| {
            let default_origin = if matches!(element.geometry.as_ref(), Geometry::Box { .. }) {
                if element.horizontal == HorizontalTransform::default() {
                    Fraction::new(1u64, 2u64)
                } else {
                    element.horizontal.origin.value
                }
            } else {
                0.into()
            };
            Ok::<_, String>(HorizontalTransform {
                scale: 1.into(),
                origin: Number {
                    value: number(args, "origin", default_origin)?,
                    unit: Unit::Percent,
                },
                offset: number(args, "offset", element.horizontal.offset)?,
            })
        })
        .transpose()?,
        easing: None,
    })
}
