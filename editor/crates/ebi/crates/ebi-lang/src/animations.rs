//! Element-owned animation methods share one typed registry and timeline scheduler.
use crate::{
    native::{Context, number},
    prelude::{Builtin, Execution, opt, req},
};
use ebi_core::{args::Args, *};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    MoveTo,
    Shift,
    RotateTo,
    ScaleTo,
    FillTo,
    FadeIn,
    FadeOut,
    Create,
    Uncreate,
    Write,
    Unwrite,
    GrowFromCenter,
    ShrinkToCenter,
    ExpandX,
    StretchXTo,
    Ripple,
}
pub(crate) struct Definition {
    pub builtin: Builtin,
    wrapper: &'static str,
    kind: Kind,
}
pub(crate) fn definitions() -> &'static [Definition] {
    static DEFINITIONS: std::sync::OnceLock<Vec<Definition>> = std::sync::OnceLock::new();
    DEFINITIONS.get_or_init(|| {
        let target = Type::union_of([Type::Element, Type::list(Type::Element)]);
        let position = Type::coordinates();
        [
            (
                Kind::MoveTo,
                "Element.move_to",
                "Animate this element to an absolute position or along a two-dimensional Curve.",
            ),
            (
                Kind::Shift,
                "Element.shift",
                "Animate this element by a relative displacement.",
            ),
            (
                Kind::RotateTo,
                "Element.rotate_to",
                "Animate this element to an absolute rotation.",
            ),
            (
                Kind::ScaleTo,
                "Element.scale_to",
                "Animate this element to an absolute scale factor.",
            ),
            (
                Kind::FillTo,
                "Element.fill_to",
                "Animate this element's fill to a new paint.",
            ),
            (
                Kind::FadeIn,
                "Element.fade_in",
                "Bring this element into view by increasing its opacity.",
            ),
            (
                Kind::FadeOut,
                "Element.fade_out",
                "Hide this element by reducing its opacity.",
            ),
            (
                Kind::Create,
                "Element.create",
                "Reveal this element's outline or geometry over time.",
            ),
            (
                Kind::Uncreate,
                "Element.uncreate",
                "Reverse the element's creation reveal.",
            ),
            (
                Kind::Write,
                "Element.write",
                "Reveal the element progressively in writing order.",
            ),
            (
                Kind::Unwrite,
                "Element.unwrite",
                "Reverse the element's writing reveal.",
            ),
            (
                Kind::GrowFromCenter,
                "Element.grow_from_center",
                "Grow this element from its center to full size.",
            ),
            (
                Kind::ShrinkToCenter,
                "Element.shrink_to_center",
                "Shrink this element toward its center.",
            ),
            (
                Kind::ExpandX,
                "Element.expand_x",
                "Reveal this element horizontally from an origin.",
            ),
            (
                Kind::StretchXTo,
                "Element.stretch_x_to",
                "Animate this element's horizontal stretch from a chosen origin.",
            ),
            (
                Kind::Ripple,
                "Element.ripple",
                "Play a transient press ripple on this Box.",
            ),
        ]
        .into_iter()
        .map(|(kind, name, documentation)| {
            let mut parameters = vec![req("element", target.clone())];
            let to = match kind {
                Kind::MoveTo => Some(Type::union_of([
                    position.clone(),
                    Type::curve(position.clone()),
                ])),
                Kind::Shift => Some(position.clone()),
                Kind::RotateTo => Some(Type::angle()),
                Kind::ScaleTo | Kind::StretchXTo => Some(Type::number()),
                Kind::FillTo => Some(Type::Color),
                _ => None,
            };
            if let Some(to) = to {
                parameters.push(req("to", to));
            }
            let ease = if kind == Kind::Ripple {
                Type::union_of([easing_type(), Type::curve(Type::number())])
            } else {
                easing_type()
            };
            parameters.extend([
                opt("duration", crate::animation_plan::duration_type()),
                opt("ease", ease),
            ]);
            if kind == Kind::Ripple {
                parameters.extend([
                    opt("tint", Type::Color),
                    opt("origin", Type::vec(Type::number(), 2)),
                    opt("grain", Type::number()),
                ]);
            } else if matches!(kind, Kind::ExpandX | Kind::StretchXTo) {
                parameters.extend([
                    opt("origin", Type::percent()),
                    opt("offset", Type::length()),
                ]);
            }
            let easing = match kind {
                Kind::Ripple => Easing::Linear,
                Kind::FadeIn
                | Kind::FadeOut
                | Kind::FillTo
                | Kind::Create
                | Kind::Uncreate
                | Kind::Write
                | Kind::Unwrite => Easing::Smootherstep,
                _ => Easing::Spring,
            };
            let mut builtin =
                Builtin::pure(name, documentation, parameters, Type::Animation, execute)
                    .with_timing(crate::timing::Timing {
                        default: if kind == Kind::Ripple {
                            Fraction::new(math::RIPPLE_DURATION_MS, 1000u64)
                        } else {
                            Fraction::new(3u64, 10u64)
                        },
                        easing,
                    });
            crate::prelude::finalize(&mut builtin);
            Definition {
                builtin,
                wrapper: Box::leak(format!("{kind:?}").into_boxed_str()),
                kind,
            }
        })
        .collect()
    })
}
pub(crate) fn definition(name: &str) -> Option<&'static Definition> {
    static INDEX: std::sync::OnceLock<
        std::collections::BTreeMap<&'static str, &'static Definition>,
    > = std::sync::OnceLock::new();
    INDEX
        .get_or_init(|| {
            definitions()
                .iter()
                .flat_map(|d| {
                    [
                        (d.builtin.name, d),
                        (
                            d.builtin
                                .name
                                .rsplit('.')
                                .next()
                                .expect("animation method name"),
                            d,
                        ),
                    ]
                })
                .collect()
        })
        .get(name)
        .copied()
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
    args: &imbl::OrdMap<String, Value>,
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
    args: &imbl::OrdMap<String, Value>,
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
    *context.cursor = math::temporal::writer_end(*context.cursor, context.duration)?;
    Ok(Value::Unit)
}

fn motion(
    definition: &Definition,
    args: &imbl::OrdMap<String, Value>,
    element: &Element,
    animation: &Animation,
    cursor: Fraction,
) -> Result<Motion, String> {
    let a = Args::new(args);
    let (name, kind) = (definition.builtin.name, definition.kind);
    let (property, to, from) = match kind {
        Kind::MoveTo => (Property::Position, a.req("to")?.clone(), None),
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
        Kind::FadeIn => (
            Property::Opacity,
            Value::scalar(element.opacity),
            Some(Value::scalar(0)),
        ),
        Kind::FadeOut => (Property::Opacity, Value::scalar(0), None),
        Kind::Create | Kind::Write => (Property::Reveal, Value::scalar(1), Some(Value::scalar(0))),
        Kind::Uncreate | Kind::Unwrite => (Property::Reveal, Value::scalar(0), None),
        Kind::GrowFromCenter | Kind::ShrinkToCenter => {
            if element.layout.x_align != Align::Center || element.layout.y_align != Align::Center {
                return Err(format!(
                    "{name} requires x_align: Align.Center and y_align: Align.Center; use scale_to for an edge-anchored element"
                ));
            }
            if kind == Kind::GrowFromCenter {
                (
                    Property::Scale,
                    Value::scalar(element.scale),
                    Some(Value::scalar(0)),
                )
            } else {
                (Property::Scale, Value::scalar(0), None)
            }
        }
        Kind::RotateTo => (Property::Rotation, a.req("to")?.clone(), None),
        Kind::ScaleTo => {
            let to = a.req("to")?;
            if to.number()?.value <= 0.into() {
                return Err("scale must be positive".into());
            }
            (Property::Scale, to.clone(), None)
        }
        Kind::ExpandX => (Property::StretchX, Value::scalar(1), Some(Value::scalar(0))),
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
