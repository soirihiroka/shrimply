//! Scroll operations use the same tracks, native layout and viewport bounds as rendering.
use crate::{
    native::Context,
    prelude::{Builtin, accepting_methods, opt, req},
};
use ebi_core::{args::Args, *};
use std::sync::OnceLock;

pub(crate) fn methods() -> &'static [Builtin] {
    static METHODS: OnceLock<Vec<Builtin>> = OnceLock::new();
    METHODS.get_or_init(|| {
        let dimension = Type::union_of([Type::length(), Type::percent()]);
        let mut method = Builtin::pure(
            "Element.scroll_to",
            "Animate a scroll container to a coordinate, line, or source range.",
            vec![
                req("view", Type::Element),
                opt("to", Type::coordinates()),
                opt("x", dimension.clone()),
                opt("y", dimension),
                opt("line", Type::number()),
                opt("range", code::values::range_type()),
                opt("align", alignment_type()),
                opt("duration", crate::animation_plan::duration_type()),
                opt("ease", easing_type()),
            ],
            Type::Animation,
            execute,
        )
        .with_timing(crate::timing::Timing {
            default: Fraction::new(3u64, 10u64),
            ..Default::default()
        });
        crate::prelude::finalize(&mut method);
        vec![method]
    })
}
pub(crate) fn alignment_type() -> Type {
    Type::string_choices(["nearest", "start", "center", "end"])
}

pub(crate) fn methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    accepting_methods(methods(), receiver)
}

fn layout_work(elements: &[Element]) -> usize {
    let mut pending: Vec<_> = elements.iter().collect();
    let mut work = 0usize;
    while let Some(element) = pending.pop() {
        work = work.saturating_add(1);
        if let Geometry::Code { document, .. } = element.geometry.as_ref() {
            work = work.saturating_add(document.text.len());
        }
        if let Some(children) = element.geometry.children() {
            pending.extend(children);
        }
    }
    work
}

pub(crate) fn execute(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    _context: Context<'_>,
) -> Result<Value, String> {
    let builtin = crate::prelude::builtin(name).expect("registered scrolling operation");
    let easing = crate::timing::easing(args.get("ease"))?;
    crate::animation_plan::sized_effect(
        name,
        args.clone(),
        builtin.timing.default,
        easing,
        Default::default(),
    )
}

pub(crate) fn execute_effect(
    _name: &str,
    args: &imbl::OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    let view = a.element("view")?;
    if !view.layout.clips() {
        return Err(format!(
            "{}.scroll_to requires a container with overflow=\"auto\", \"scroll\" or \"hidden\" and explicit width and height",
            view.id
        ));
    }
    if context
        .animation
        .reactive
        .binding(&view.id, Property::Scroll)
        .is_some()
    {
        return Err(format!(
            "{}.scroll is signal-owned; animate the mutable offset instead of calling scroll_to",
            view.id
        ));
    }
    let targets = usize::from(args.contains_key("to"))
        + usize::from(args.contains_key("x") || args.contains_key("y"))
        + usize::from(args.contains_key("line"))
        + usize::from(args.contains_key("range"));
    if targets != 1 {
        return Err("scroll_to requires one target: to=[x, y], x=/y=, line= or range=".into());
    }
    if args.contains_key("align") && !args.contains_key("line") && !args.contains_key("range") {
        return Err("scroll alignment applies to line= or range= targets".into());
    }
    let start = *context.cursor;
    if context.animation.find(&view.id).is_none() {
        context.animation.add(view.as_ref().clone(), start)?;
    }
    context.charge_work(context.animation.element_count())?;
    let (width, height) = context.animation.logical_size();
    let sampled = context
        .animation
        .layout_with(start, width, height, ebi_data::resolve_pending)?;
    context.charge_work(layout_work(&sampled))?;
    let rendered = sampled
        .iter()
        .find_map(|element| element.find(&view.id))
        .ok_or("scroll target is not visible at this timeline time")?;
    let maximum = rendered.layout.scroll_range;
    let from = rendered
        .layout
        .scroll
        .expect("scroll viewport retained by native layout");
    let as_percent = |v: Vec2| {
        Vec2::new(
            if maximum[0] == 0. {
                0.
            } else {
                v.values[0] / maximum[0]
            },
            if maximum[1] == 0. {
                0.
            } else {
                v.values[1] / maximum[1]
            },
            Unit::Percent,
        )
    };
    let mut to = from;
    if let Some(target) = a.opt_vec2("to")? {
        to = target;
    } else if args.contains_key("x") || args.contains_key("y") {
        to.unit = a
            .get("x")
            .or_else(|| a.get("y"))
            .expect("axis target")
            .number()?
            .unit;
        if to.unit == Unit::Percent {
            to = as_percent(from);
        }
        for (axis, name) in ["x", "y"].into_iter().enumerate() {
            if let Some(value) = a.opt_number(name)? {
                if value.unit != to.unit {
                    return Err("scroll_to x= and y= must use the same unit; use points for both or percentages for both".into());
                }
                to.values[axis] = math::to_f64(value.value)?;
            }
        }
    } else {
        let Geometry::Code { document, .. } = rendered.geometry.as_ref() else {
            return Err("line= and range= scrolling require Code".into());
        };
        context.charge_work(document.text.len() + document.scopes.len())?;
        let selected = if let Some(value) = a.get("range") {
            code::values::range(value)?
        } else {
            let line = a.usize("line")?;
            code::view::Range {
                start_line: line,
                start_column: 1,
                end_line: line.checked_add(1).ok_or("source line overflow")?,
                end_column: 1,
                origin: None,
            }
        };
        let [top, bottom] = ebi_data::code::range_bounds(rendered, &selected)?;
        let viewport = scrolling::viewport(rendered)?;
        let viewport_height = viewport[3] - viewport[1];
        to.values[1] = match a.str_or("align", "nearest")? {
            "nearest" if top < from.values[1] => top,
            "nearest" if bottom > from.values[1] + viewport_height => {
                if bottom - top > viewport_height {
                    top
                } else {
                    bottom - viewport_height
                }
            }
            "nearest" => from.values[1],
            "start" => top,
            "center" => (top + bottom - viewport_height) / 2.,
            "end" => bottom - viewport_height,
            other => {
                return Err(format!(
                    "unknown scroll alignment {other:?}; use nearest, start, center or end"
                ));
            }
        };
    }
    scrolling::validate(rendered, to)?;
    for (axis, maximum) in maximum.into_iter().enumerate() {
        let cap = if to.unit == Unit::Percent {
            1.
        } else {
            maximum
        };
        to.values[axis] = to.values[axis].clamp(0., cap);
    }
    let from = if to.unit == Unit::Percent {
        as_percent(from)
    } else {
        from
    };
    context.schedule_property(
        view.as_ref().clone(),
        Property::Scroll,
        Some(Value::from_vector(from.values.to_vec(), from.unit)?),
        Value::from_vector(to.values.to_vec(), to.unit)?,
    )?;
    Ok(Value::Unit)
}
