//! Pure temporal composition. Only the returned root is lowered into the shared scene IR.
mod cells;
pub(crate) mod presentation;
pub(crate) mod sound;
use crate::{
    Limits,
    native::{self, Context},
    prelude::{Builtin, Execution, opt, params, register_builtins},
};
use ebi_core::{
    args::Args,
    plan::{self, Flow, Node, Style, TimeDimension},
    *,
};
use std::sync::Arc;

pub(crate) fn duration_type() -> Type {
    Type::union_of([
        Type::duration(),
        Type::string_choices(["auto", "match_parent"]),
    ])
}
pub(crate) fn dimension(value: Option<&Value>) -> Result<TimeDimension, String> {
    match value {
        None => Ok(TimeDimension::Auto),
        Some(Value::String(s)) if s.as_ref() == "auto" => Ok(TimeDimension::Auto),
        Some(Value::String(s)) if s.as_ref() == "match_parent" => Ok(TimeDimension::MatchParent),
        Some(value) => {
            let number = value.number()?;
            if number.unit != Unit::Duration {
                return Err("Animation duration needs time units, auto or match_parent".into());
            }
            Ok(TimeDimension::Fixed(number.value))
        }
    }
}
pub(crate) fn sized_effect(
    operation: &str,
    arguments: imbl::OrdMap<String, Value>,
    default: Fraction,
    easing: Easing,
    children: imbl::Vector<Arc<plan::Animation>>,
) -> Result<Value, String> {
    let requested = dimension(arguments.get("duration"))?;
    let duration = match requested {
        TimeDimension::Fixed(d) => d,
        _ => default,
    };
    math::temporal::nonnegative("duration", duration)?;
    let mut animation = plan::Animation::new(Node::Effect {
        effect: plan::Effect {
            operation: operation.into(),
            arguments,
            duration,
            easing,
        },
        children,
    });
    animation.style.duration = requested;
    Ok(Value::Animation(Arc::new(animation)))
}
pub(crate) fn children_type() -> Type {
    Type::list(Type::union_of([Type::Animation, Type::Element]))
}
pub(crate) fn register(out: &mut Vec<Builtin>) {
    let duration = Type::duration();
    let timing_params = [
        "gap",
        "padding",
        "padding_start",
        "padding_end",
        "margin",
        "margin_start",
        "margin_end",
        "offset",
    ]
    .map(|name| opt(name, duration.clone()));
    sound::register(out);
    for name in ["Animation", "Audio"] {
        let audio = name == "Audio";
        let p = params![
            ?"children": if audio { Type::list(Type::Animation) } else {children_type()},
            ..(!audio).then(|| opt("target", crate::animations::target_type())),
            ?"duration": duration_type(),
            ?"flow": Type::string_choices(["parallel", "sequence"]),
            ?"justify": Type::union_of([Justify::ty(), Type::string_choices(["start", "end", "center", "between", "around", "evenly"])]),
            ..timing_params.clone(),
            ?"position_mode": PositionMode::ty(),
            ?"overflow": Overflow::ty(),
            ?"stagger": duration.clone(),
        ];
        out.push(Builtin::pure(name, if audio { "Lay out notes, samples and rests in parallel or sequence on the shared animation clock." } else { "Group actions into a timed plan. Set the flow, spacing, or duration to control how the child actions are scheduled." },p,Type::Animation,construct));
    }
    register_builtins! { out;
        pure "wait"("duration": Type::union_of([duration.clone(), Type::Forever])) -> Type::Animation, construct, "Insert a pause of the requested duration into the animation timeline.";
        pure "wait_until"("name": Type::String, "at": duration.clone()) -> Type::Animation, construct, "Wait for a named, editable time in the entry sequence. The name must be a unique string literal.";
        pure "page"() -> Type::Animation, construct, "Create a page boundary in the animation timeline.";
        exec "animate"("target": Type::Unknown, ?"to": Type::Unknown, ?"duration": duration, ?"ease": easing_type(), ?"curve": curve::native::curve_type())
            -> Type::Animation, Execution::CellAnimation, "Schedule an element or property transition to a target value with duration, easing, or a curve.";
    }
    out.extend(crate::animations::wrappers());
}
pub(crate) fn methods() -> &'static [Builtin] {
    static REPEAT: std::sync::OnceLock<Builtin> = std::sync::OnceLock::new();
    std::slice::from_ref(REPEAT.get_or_init(|| {
        Builtin::pure(
            "Animation.repeat",
            "Repeat an animation for a count of cycles or use `forever` to keep cycling.",
            params!["animation": Type::Animation, "count": Type::union_of([Type::number(), Type::Forever])],
            Type::Animation,
            construct,
        )
    }))
}
pub(crate) fn element_plan(element: Arc<ebi_core::Element>) -> Arc<plan::Animation> {
    Arc::new(plan::Animation::new(Node::Element(element)))
}
fn children(args: &crate::prelude::ArgMap) -> Result<imbl::Vector<Arc<plan::Animation>>, String> {
    let a = Args::new(args);
    let mut children = a
        .opt_list("children")?
        .into_iter()
        .flatten()
        .map(|value| match value {
            Value::Animation(plan) => Ok(plan.clone()),
            Value::Element(element) => Ok(element_plan(element.clone())),
            _ => Err(format!(
                "Animation child has type {}; expected Animation or Element",
                value.ty()
            )),
        })
        .collect::<Result<imbl::Vector<_>, String>>()?;
    if let Some(step) = a.opt_number("stagger")? {
        let step = math::temporal::nonnegative("stagger", step.value)?;
        if a.str_or("flow", "parallel")? != "parallel" {
            return Err("stagger requires parallel flow; use gap in a sequence".into());
        }
        let mut delay = Fraction::from(0);
        for child in children
            .iter_mut()
            .filter(|c| c.style.position_mode != PositionMode::Absolute)
            .skip(1)
        {
            delay = math::temporal::end(delay, step)?;
            let style = &mut Arc::make_mut(child).style;
            style.margin_start = math::temporal::end(style.margin_start, delay)?;
        }
    }
    Ok(children)
}
pub(crate) fn wrapper(
    name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    let operation =
        crate::animations::wrapper_operation(name).ok_or("unknown animation wrapper")?;
    let mut arguments = args.clone();
    arguments.remove("children");
    crate::animations::effect(operation, arguments, children(args)?)
}

fn construct(
    name: &str,
    args: &crate::prelude::ArgMap,
    _context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    let node = match name {
        "wait" => Node::Hold(if matches!(a.get("duration"), Some(Value::Forever)) {
            None
        } else {
            Some(crate::timing::Timing::default().value(a.get("duration"))?)
        }),
        "wait_until" => Node::WaitUntil(a.fraction("at", Unit::Duration)?),
        "page" => Node::Page,
        "Animation.repeat" => {
            let Some(Value::Animation(animation)) = a.get("animation") else {
                return Err("repeat requires an Animation".into());
            };
            let count = if matches!(a.get("count"), Some(Value::Forever)) {
                None
            } else {
                Some(a.usize("count")?)
            };
            if count == Some(0) {
                return Ok(Value::Animation(Arc::new(plan::Animation::new(
                    Node::Hold(Some(0.into())),
                ))));
            }
            if count == Some(1) {
                return Ok(Value::Animation(animation.clone()));
            }
            if animation.style == Style::default()
                && let Node::Repeat {
                    animation: base,
                    count: Some(inner),
                } = animation.node.as_ref()
            {
                let count = count
                    .map(|count| count.checked_mul(*inner).ok_or("repeat count overflow"))
                    .transpose()?;
                Node::Repeat {
                    animation: base.clone(),
                    count,
                }
            } else {
                Node::Repeat {
                    animation: animation.clone(),
                    count,
                }
            }
        }
        "animate" => return Err("animate target must name a mutable binding".into()),
        _ if args.contains_key("target") => Node::Scope {
            elements: a.elements("target")?.into_iter().collect(),
            children: children(args)?,
        },
        _ => Node::Container(children(args)?),
    };
    let mut animation = plan::Animation::new(node);
    if matches!(name, "Animation" | "Audio") {
        let time = |key, default| native::number(args, key, default);
        let padding = time("padding", 0.into())?;
        let margin = time("margin", 0.into())?;
        animation.style = Style {
            duration: dimension(a.get("duration"))?,
            flow: match a.str_or("flow", "parallel")? {
                "parallel" => Flow::Parallel,
                "sequence" => Flow::Sequence,
                _ => return Err("Animation flow must be parallel or sequence".into()),
            },
            justify: match a.get("justify") {
                Some(Value::Variant { tag, .. }) => Justify::from_name(tag)?,
                Some(value) => match value.string()? {
                    "start" => Justify::Start,
                    "end" => Justify::End,
                    "center" => Justify::Center,
                    "between" => Justify::SpaceBetween,
                    "around" => Justify::SpaceAround,
                    "evenly" => Justify::SpaceEvenly,
                    _ => {
                        return Err(
                            "justify must be start, end, center, between, around or evenly".into(),
                        );
                    }
                },
                None => Justify::Start,
            },
            gap: time("gap", 0.into())?,
            padding_start: time("padding_start", padding)?,
            padding_end: time("padding_end", padding)?,
            margin_start: time("margin_start", margin)?,
            margin_end: time("margin_end", margin)?,
            offset: time("offset", 0.into())?,
            position_mode: a.parsed(
                "position_mode",
                PositionMode::Relative,
                PositionMode::parse,
            )?,
            overflow: a.parsed("overflow", Overflow::Hidden, Overflow::parse)?,
        };
    }
    Ok(Value::Animation(Arc::new(animation)))
}

pub(crate) struct Lowered {
    pub animation: ebi_core::Animation,
    pub layout: Arc<[plan::Receipt]>,
    pub native_work: u64,
}
pub(crate) fn measure(
    plan: &plan::Animation,
    available: Option<Fraction>,
    limits: &Limits,
) -> Result<(Fraction, bool, Arc<[plan::Receipt]>), plan::LayoutError> {
    let layout = layout(plan, available, limits)?;
    let indefinite = layout.duration.is_none();
    let finite = layout.finite_prefix;
    Ok((finite, indefinite, layout.receipts))
}
pub(crate) fn lower(
    plan: &plan::Animation,
    base: &ebi_core::Animation,
    available: Option<Fraction>,
    limits: &Limits,
) -> Result<Lowered, plan::LayoutError> {
    lower_layout(layout(plan, available, limits)?, base, limits)
}

fn layout(
    plan: &plan::Animation,
    available: Option<Fraction>,
    limits: &Limits,
) -> Result<plan::Layout, plan::LayoutError> {
    plan.layout(
        available,
        limits.max_operations.try_into().unwrap_or(usize::MAX),
    )
}

fn lower_layout(
    layout: plan::Layout,
    base: &ebi_core::Animation,
    limits: &Limits,
) -> Result<Lowered, plan::LayoutError> {
    let mut animation = base.clone();
    let mut budget = limits.data.max_bytes;
    let mut work = 0;
    let mut pending = Pending {
        remaining: limits.max_operations.try_into().unwrap_or(usize::MAX),
        ..Default::default()
    };
    collect(&layout.placements, 0, &Arc::from([]), &mut pending)?;
    animation.audio.append(pending.audio);
    for (id, mount) in pending.fallbacks {
        if !pending.referenced.contains(&id) {
            pending.mounts.entry(id).or_insert(mount);
        }
    }
    let mut descendants = std::collections::BTreeSet::new();
    for mount in pending.mounts.values() {
        if let Some(children) = mount.element.geometry.children() {
            for child in children {
                let mut ids = Vec::new();
                child.ids(&mut ids);
                descendants.extend(ids);
            }
        }
    }
    let mut roots: Vec<_> = pending
        .mounts
        .values()
        .filter(|mount| !descendants.contains(&mount.element.id))
        .cloned()
        .collect();
    for mount in &mut roots {
        let mut ids = Vec::new();
        mount.element.ids(&mut ids);
        for id in ids {
            if let Some(child) = pending.mounts.get(&id) {
                mount.birth = mount.birth.min(child.birth);
                if mount.cycle != child.cycle {
                    mount.cycle = None;
                }
            }
        }
    }
    roots.sort_by_key(|mount| mount.order);
    if roots.len() > limits.max_elements || pending.mounts.len() > limits.max_elements {
        return Err("Animation exceeds the element budget before mounting".into());
    }
    for root in roots {
        mount(&mut animation, &root.element, root.birth)?;
        animation
            .layers
            .back_mut()
            .expect("mounted visual root")
            .cycle = root.cycle;
    }
    pending.actions.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .expect("validated finite action starts")
    });
    for action in pending.actions {
        lower_action(&action, &mut animation, limits, &mut budget, &mut work)
            .map_err(|message| error_at(action.placement, message))?;
    }

    animation.validate_traces()?;
    animation.indefinite = layout.duration.is_none();
    animation.duration = layout.finite_prefix;
    if animation.element_count() > limits.max_elements {
        return Err("Animation exceeds the element budget".into());
    }
    Ok(Lowered {
        animation,
        layout: layout.receipts,
        native_work: work,
    })
}
fn mount(
    animation: &mut ebi_core::Animation,
    element: &Element,
    start: Fraction,
) -> Result<(), String> {
    if let Some(existing) = animation.find(&element.id) {
        if existing != element {
            return Err(format!(
                "element identity '{}' refers to different element definitions",
                element.id
            ));
        }
        Ok(())
    } else {
        animation.add(element.clone(), start)
    }
}
fn error_at(placement: &plan::Placement, message: impl Into<String>) -> plan::LayoutError {
    match &placement.animation.origin {
        Some(origin) => plan::LayoutError::InvalidAt {
            location: origin.location.clone(),
            message: message.into(),
        },
        None => plan::LayoutError::Invalid(message.into()),
    }
}

#[derive(Clone)]
struct Mount {
    element: Arc<Element>,
    birth: Fraction,
    cycle: Option<math::cycle::Cycle>,
    order: usize,
}
impl Mount {
    fn new(
        element: &Arc<Element>,
        placement: &plan::Placement,
        cycle: Option<math::cycle::Cycle>,
        order: usize,
    ) -> Self {
        Self {
            element: element.clone(),
            birth: placement
                .clip
                .map_or(placement.start, |(start, _)| placement.start.max(start)),
            cycle,
            order,
        }
    }
}
struct Action<'a> {
    placement: &'a plan::Placement,
    targets: Arc<[Arc<Element>]>,
    cycle: Option<math::cycle::Cycle>,
    start: Fraction,
    duration: Fraction,
    easing: Easing,
}
#[derive(Default)]
struct Pending<'a> {
    actions: Vec<Action<'a>>,
    audio: imbl::Vector<audio::Event>,
    mounts: std::collections::BTreeMap<String, Mount>,
    fallbacks: std::collections::BTreeMap<String, Mount>,
    referenced: std::collections::BTreeSet<String>,
    remaining: usize,
}
impl<'a> Pending<'a> {
    fn charge(&mut self, count: usize, message: &str) -> Result<(), String> {
        self.remaining = self.remaining.checked_sub(count).ok_or(message)?;
        Ok(())
    }
    fn reference(
        &mut self,
        element: &Arc<Element>,
        placement: &plan::Placement,
        cycle: Option<math::cycle::Cycle>,
        order: usize,
        active: bool,
    ) -> Result<(), String> {
        self.charge(
            1,
            "Animation visual references exceed the lowering work budget",
        )?;
        self.referenced.insert(element.id.clone());
        if !active {
            return Ok(());
        }
        let value = Mount::new(element, placement, cycle, order);
        if let Some(old) = self.mounts.get_mut(&element.id) {
            if !Arc::ptr_eq(&old.element, element) && old.element != *element {
                return Err(format!(
                    "element identity '{}' refers to different definitions",
                    element.id
                ));
            }
            old.birth = old.birth.min(value.birth);
            old.order = old.order.min(order);
            if old.cycle != cycle {
                old.cycle = None;
            }
        } else {
            self.mounts.insert(element.id.clone(), value);
        }
        Ok(())
    }
    fn push_action(
        &mut self,
        placement: &'a plan::Placement,
        targets: Arc<[Arc<Element>]>,
        cycle: Option<math::cycle::Cycle>,
        active: bool,
    ) -> Result<bool, String> {
        if active && let Some(action) = compile_action(placement, targets, cycle)? {
            self.actions.push(action);
            return Ok(true);
        }
        Ok(false)
    }
}
fn compile_action<'a>(
    placement: &'a plan::Placement,
    targets: Arc<[Arc<Element>]>,
    cycle: Option<math::cycle::Cycle>,
) -> Result<Option<Action<'a>>, String> {
    let (duration, easing) = match placement.animation.node.as_ref() {
        Node::Effect { effect, .. } => (
            if matches!(
                placement.animation.style.duration,
                TimeDimension::MatchParent | TimeDimension::Fixed(_)
            ) {
                placement
                    .duration
                    .ok_or("effect duration must resolve to a finite temporal extent")?
            } else {
                effect.duration
            },
            effect.easing,
        ),
        Node::Cell {
            duration, easing, ..
        } => (*duration, *easing),
        _ => return Err("only animation actions can be lowered".into()),
    };
    let Some(interval) = (math::temporal::Window {
        cycle,
        clip: placement.clip,
    })
    .interval(placement.start, duration)?
    else {
        return Ok(None);
    };
    math::temporal::writer_end(placement.start, duration)?;
    Ok(Some(Action {
        placement,
        targets,
        cycle,
        start: interval.start,
        duration,
        easing,
    }))
}
fn collect<'a>(
    nodes: &'a [plan::Placement],
    index: usize,
    inherited: &Arc<[Arc<Element>]>,
    pending: &mut Pending<'a>,
) -> Result<(), String> {
    let placement = &nodes[index];
    let active = !placement
        .clip
        .is_some_and(|(a, b)| b < a || placement.start > b || a == b && placement.start != a);
    pending.charge(1, "Animation actions exceed the lowering work budget")?;
    let mut scope = inherited.clone();
    let cycle = placement.clock.as_deref().copied();
    match placement.animation.node.as_ref() {
        Node::Scope { .. } => {
            scope = placement.targets.clone();
            if active {
                pending.charge(
                    scope.len(),
                    "Animation scope targets exceed the lowering work budget",
                )?;
                for element in scope.iter() {
                    pending
                        .fallbacks
                        .entry(element.id.clone())
                        .or_insert_with(|| Mount::new(element, placement, cycle, index));
                }
            }
        }
        Node::Sound { voice, .. } if active => {
            pending
                .audio
                .push_back(audio::Event::at(placement, voice.clone())?);
        }
        Node::Element(element) => pending.reference(element, placement, cycle, index, active)?,
        Node::Effect { effect, .. } => {
            let unbound = crate::animations::definition(&effect.operation).is_some()
                && !effect.arguments.contains_key("element");
            if unbound {
                if !placement.targets.is_empty() {
                    scope = placement.targets.clone();
                }
                if scope.is_empty() {
                    return Err(format!(
                        "{} has no visual target; set Animation target={{element}} or nest an Element inside the effect",
                        effect.operation
                    ));
                }
            }
            let targets = if unbound {
                scope.clone()
            } else {
                Arc::from([])
            };
            let action_active = pending.push_action(placement, targets, cycle, active)?;
            if unbound {
                for element in scope.iter() {
                    pending.reference(element, placement, cycle, index, action_active)?;
                }
            }
            for element in effect.elements() {
                pending.reference(element, placement, cycle, index, action_active)?;
            }
        }
        Node::Cell { .. } => {
            pending.push_action(placement, Arc::from([]), cycle, active)?;
        }
        _ => {}
    }
    let mut child = index + 1;
    while child < placement.end {
        collect(nodes, child, &scope, pending)?;
        child = nodes[child].end;
    }
    Ok(())
}
fn lower_action(
    action: &Action<'_>,
    animation: &mut ebi_core::Animation,
    limits: &Limits,
    budget: &mut usize,
    work: &mut u64,
) -> Result<(), String> {
    let placement = action.placement;
    let plan = &placement.animation;
    let duration = action.duration;
    let easing = action.easing;
    let mut cursor = placement.start;
    let mut list_edit = None;
    let mut created = Vec::new();
    let origin = plan.origin.as_ref();
    let context = Context {
        module: origin.map_or("<animation>", |origin| origin.location.source.as_ref()),
        identity: &[],
        span: origin.map_or(Span::default(), |origin| origin.location.span),
        animation,
        cursor: &mut cursor,
        limits,
        retained_bytes: budget,
        duration,
        easing,
        cycle: action.cycle,
        clip: placement.clip,
        list_edit: &mut list_edit,
        created: &mut created,
        native_work: work,
        remaining_work: limits.max_native_work,
    };
    match plan.node.as_ref() {
        Node::Effect { effect, .. } => {
            if effect.operation.as_ref() == "Arrange" {
                return sound::arrange(&effect.arguments, context);
            }
            let mut arguments = effect.arguments.clone();
            if !action.targets.is_empty() {
                arguments.insert(
                    "element".into(),
                    if action.targets.len() == 1 {
                        Value::Element(action.targets[0].clone())
                    } else {
                        Value::List(action.targets.iter().cloned().map(Value::Element).collect())
                    },
                );
            }
            if crate::animations::definition(&effect.operation).is_some() {
                crate::animations::execute_effect(&effect.operation, &arguments, context)?;
            } else if effect.operation.as_ref() == "Element.scroll_to" {
                crate::scrolling::execute_effect(&effect.operation, &arguments, context)?;
            } else {
                crate::code_view::execute_effect(&effect.operation, &arguments, context)?;
            }
        }
        Node::Cell {
            cell, to, curve, ..
        } => cells::write_cell_track(*cell, to.clone(), curve.clone(), context)?,
        _ => unreachable!("validated action"),
    }
    Ok(())
}
