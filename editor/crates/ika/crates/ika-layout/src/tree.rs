//! Recursive measurement and placement for retained scene trees.

use crate::{
    flow::{Align, Basis, Child, Direction, Flow, Justify, Plan},
    inset, resolve_len, scroll, union_bounds,
};
use fraction::Fraction;
use ika_animation::math::{
    arithmetic, finite, float_arithmetic as calc, from_visual_f64, motion_lerp, to_f64,
    visual_lerp, visual_product,
};
use std::{cell::RefCell, collections::HashMap, sync::Arc};

/// Host dimensions keep authored units through measurement and reflow.
pub trait Dimension: Copy {
    fn points(value: Fraction) -> Self;
    fn value(self) -> Fraction;
    fn is_points(self) -> bool;
    fn is_percentage(self) -> bool;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Box,
    Code,
    Text,
    Media,
    Circle,
    Other,
}

#[derive(Clone, Copy)]
pub struct BoxStyle {
    pub gap: Fraction,
    pub padding: Fraction,
    pub direction: Option<Direction>,
    pub justify: Justify,
    pub align: Align,
    pub wrap: bool,
    pub flex: bool,
}

pub struct ChildStyle<D> {
    pub absolute: bool,
    pub grow: Fraction,
    pub shrink: Fraction,
    pub basis: Option<D>,
}

pub struct Anchor<D> {
    pub alignment: [Align; 2],
    pub offset: [f64; 2],
    pub projected: bool,
    pub horizontal_origin: D,
    pub horizontal_offset: Fraction,
}

type Bounds = ([f64; 2], [f64; 2]);

/// The host retains each node and implements only its storage and paint semantics.
pub trait Node: Sized + scroll::Content {
    type Dimension: Dimension;
    type Text: Copy + Default;

    fn id(&self) -> &str;
    fn kind(&self) -> Kind;
    fn size(&self) -> [Option<Self::Dimension>; 2];
    fn set_size(&mut self, size: [Option<Self::Dimension>; 2]);
    fn child_count(&self) -> Option<usize>;
    fn children(&self) -> impl Iterator<Item = &Self>;
    fn children_mut(&mut self) -> impl Iterator<Item = &mut Self>;
    fn box_style(&self) -> BoxStyle;
    fn child_style(&self) -> ChildStyle<Self::Dimension>;
    fn anchor(&self) -> Anchor<Self::Dimension>;
    fn set_horizontal_origin(&mut self, origin: Fraction);
    fn position(&mut self) -> (&mut [f64; 2], bool);
    fn place(&mut self, position: [f64; 2], in_flow: bool);
    fn text(&self) -> Self::Text;
    fn inherit_text(&mut self, inherited: Self::Text);
    fn constrain_text(&mut self, width: Fraction);
    fn media_size(&self) -> Option<[Fraction; 2]>;
    fn resize_media(&mut self) -> Result<(), String>;
    fn scale(&self) -> Fraction;
    fn rotation(&self) -> Fraction;
    fn stroke_width(&self) -> Option<Fraction>;
    fn appearance(&mut self) -> (&mut Fraction, &mut Fraction);
    fn bounds_at_origin(&self, rotation: Fraction, scale: f64) -> Result<Bounds, String>;
    fn positioned_bounds(&self) -> Result<Bounds, String>;
}

pub struct ListTransition<'a, N> {
    pub from: Vec<&'a N>,
    pub to: Vec<&'a N>,
    pub progress: Fraction,
    pub appearance: Fraction,
}

pub trait Host<N> {
    fn measure(&mut self, node: &mut N) -> Result<(), String>;
    fn destination_len(&self, id: &str) -> Result<Option<usize>, String>;
    fn list_transition(&self, id: &str) -> Result<Option<ListTransition<'_, N>>, String>;
}

thread_local! {
    static FLOW_SCRATCH: RefCell<Vec<Child>> = const { RefCell::new(Vec::new()) };
    static PLANS_SCRATCH: RefCell<HashMap<String, Arc<Plan>>> = RefCell::new(HashMap::new());
}

pub fn resolve<N: Node>(
    node: &mut N,
    viewport: [f64; 2],
    host: &mut impl Host<N>,
) -> Result<(), String> {
    let mut measured = Measurement {
        inputs: HashMap::new(),
        plans: PLANS_SCRATCH.with_borrow_mut(std::mem::take),
    };
    measured.plans.clear();
    let result = measure_boxes(
        node,
        Constraints::fixed(viewport),
        &mut measured,
        host,
        N::Text::default(),
        false,
    )
    .and_then(|()| place(node, viewport, false, &measured, host));
    measured.plans.clear();
    PLANS_SCRATCH.with_borrow_mut(|slot| *slot = measured.plans);
    result
}

struct Measurement<D> {
    inputs: HashMap<String, [Option<D>; 2]>,
    plans: HashMap<String, Arc<Plan>>,
}

impl<D: Dimension> Measurement<D> {
    fn remember(&mut self, node: &impl Node<Dimension = D>) {
        if !self.inputs.contains_key(node.id()) {
            self.inputs.insert(node.id().to_owned(), node.size());
        }
    }

    fn input(&self, node: &impl Node<Dimension = D>) -> [Option<D>; 2] {
        self.inputs.get(node.id()).copied().unwrap_or_else(|| node.size())
    }

    fn restore(&self, node: &mut impl Node<Dimension = D>) {
        if let Some(size) = self.inputs.get(node.id()) {
            node.set_size(*size);
        }
        for child in node.children_mut() {
            self.restore(child);
        }
    }
}

#[derive(Clone, Copy)]
pub struct Constraints {
    pub width: f64,
    pub height: Option<f64>,
    pub fit_width: bool,
}

impl Constraints {
    fn fixed([width, height]: [f64; 2]) -> Self {
        Self { width, height: Some(height), fit_width: false }
    }

    fn inset(self, padding: f64) -> Self {
        Self {
            width: inset(self.width, padding),
            height: self.height.map(|h| inset(h, padding)),
            fit_width: self.fit_width,
        }
    }
}

/// Automatic block heights are measured bottom-up. Changed flex constraints
/// remeasure only affected subtrees, restoring original percentages.
fn measure_boxes<N: Node>(
    node: &mut N,
    parent: Constraints,
    measured: &mut Measurement<N::Dimension>,
    host: &mut impl Host<N>,
    inherited_text: N::Text,
    remember_inputs: bool,
) -> Result<(), String> {
    let [width, height] = node.size();
    if node.anchor().projected && width.is_none() && height.is_none() {
        return host.measure(node);
    }
    let kind = node.kind();
    let is_box = kind == Kind::Box;
    let is_text = matches!(kind, Kind::Text | Kind::Code);
    node.inherit_text(inherited_text);
    if remember_inputs && (is_box || is_text || is_percentage(width) || is_percentage(height)) {
        measured.remember(node);
    }
    if parent.height.is_none() && is_percentage(height) {
        return Err(format!(
            "{}.height is a percentage inside an automatic-height Box; set the parent's height to break the layout cycle",
            node.id()
        ));
    }
    if parent.fit_width && is_percentage(width) {
        node.set_size([None, height]);
    }
    resolve_dimensions(node, [parent.width, parent.height.unwrap_or(0.)])?;
    let style = node.box_style();
    let fit_width = is_box
        && style.direction.is_some()
        && node.size()[0].is_none()
        && (style.flex || parent.fit_width);
    let padding = to_f64(style.padding)?;
    let physical = node
        .media_size()
        .map(|[w, h]| Ok::<_, String>([to_f64(w)?, to_f64(h)?]))
        .transpose()?;
    let width = resolve_len(node.size()[0])?
        .or(physical.map(|s| s[0]))
        .unwrap_or(parent.width);
    if is_text {
        node.constrain_text(from_visual_f64(inset(width, padding))?);
    }
    host.measure(node)?;
    let height = resolve_len(node.size()[1])?
        .or(physical.map(|s| s[1]))
        .or(if is_box { None } else { parent.height });
    let available = Constraints { width, height, fit_width }.inset(padding);
    let Some(child_count) = node.child_count() else {
        return Ok(());
    };
    let style = node.box_style();
    // Empty boxes with definite dimensions and no insets use those dimensions
    // directly. Keep Taffy's coordinate precision on this path.
    if child_count == 0
        && is_box
        && style.direction.is_some()
        && !fit_width
        && style.gap == Fraction::from(0)
        && style.padding == Fraction::from(0)
        && let Some(height) = height
        && [width, height]
            .into_iter()
            .all(|s| s >= 0. && s.is_finite() && s == f64::from(s as f32))
    {
        node.set_size(point_size::<N::Dimension>([width, height])?);
        return Ok(());
    }
    let mut flow_len = child_count;
    if fit_width && let Some(dest) = host.destination_len(node.id())? {
        // Leaving elements are appended after destination items and must not enter flow.
        flow_len = flow_len.min(dest);
    }
    let text = node.text();
    for child in node.children_mut().take(flow_len) {
        if fit_width && child.child_style().absolute {
            continue;
        }
        if style.flex {
            measured.remember(child);
        }
        measure_boxes(
            child,
            available,
            measured,
            host,
            text,
            remember_inputs || fit_width || style.flex,
        )?;
    }

    if is_box && let Some(direction) = style.direction {
        let mut plan = flow_positions(
            node.children().take(flow_len),
            style,
            Constraints { width, height, fit_width },
            None,
        )?;
        let used = Constraints { width: plan.size[0], height, fit_width: false };
        let available = used.inset(padding);
        let main_axis = usize::from(direction == Direction::Column);
        for flex_pass in [false, true] {
            if !(if flex_pass { style.flex } else { fit_width }) {
                continue;
            }
            let content_width = (!flex_pass)
                .then(|| from_visual_f64(available.width))
                .transpose()?;
            let mut dirty = false;
            for (child, item) in node.children_mut().take(flow_len).zip(plan.items.iter()) {
                let absolute = child.child_style().absolute;
                if flex_pass && absolute {
                    continue;
                }
                let size_differs = |sz: [f64; 2]| {
                    sz.into_iter().zip(item.size).any(|(a, b)| {
                        (a - b).abs() > f64::from(f32::EPSILON) * a.abs().max(b.abs()).max(1.)
                    })
                };
                let remeasure = if flex_pass {
                    size_differs(item.input_size)
                } else {
                    let target = match measured.input(child)[0] {
                        Some(w) if w.is_percentage() => {
                            Some(percentage_length(w.value(), available.width)?)
                        }
                        None if direction == Direction::Column
                            && !child.box_style().flex
                            && child.kind() == Kind::Box =>
                        {
                            content_width
                        }
                        _ => None,
                    };
                    absolute
                        || target.is_some_and(|t| child.size()[0].is_none_or(|w| w.value() != t))
                };
                if remeasure {
                    measured.restore(child);
                    if flex_pass {
                        let mut dims = measured.input(child);
                        for (ax, field) in dims.iter_mut().enumerate() {
                            if ax == main_axis || field.is_some() {
                                *field = Some(N::Dimension::points(from_visual_f64(item.size[ax])?));
                            }
                        }
                        child.set_size(dims);
                    }
                    measure_boxes(child, available, measured, host, text, true)?;
                    dirty |= if flex_pass {
                        size_differs(extent(child, true)?)
                    } else {
                        !absolute
                    };
                }
                dirty |= !flex_pass && !absolute && is_percentage(child.child_style().basis);
            }
            if dirty {
                plan = flow_positions(
                    node.children().take(flow_len),
                    style,
                    used,
                    flex_pass.then_some(plan.as_ref()),
                )?;
            }
        }
        for child in node.children_mut().skip(flow_len) {
            measure_boxes(child, available, measured, host, text, remember_inputs)?;
        }
        node.set_size(point_size::<N::Dimension>(plan.size)?);
        if child_count != 0 {
            measured.plans.insert(node.id().to_owned(), plan);
        }
    } else if is_box && node.size().iter().any(Option::is_none) {
        let mut bounds = [0.0f64; 4];
        for child in node.children() {
            let (lo, hi) = child.positioned_bounds()?;
            union_bounds(&mut bounds, [lo[0], lo[1], hi[0], hi[1]]);
        }
        let mut dims = node.size();
        for (ax, field) in dims.iter_mut().enumerate() {
            if field.is_none() {
                *field = Some(N::Dimension::points(from_visual_f64(
                    bounds[ax + 2] - bounds[ax] + 2. * padding,
                )?));
            }
        }
        node.set_size(dims);
    }
    Ok(())
}

fn place<N: Node>(
    node: &mut N,
    parent: [f64; 2],
    in_flow: bool,
    measured: &Measurement<N::Dimension>,
    host: &impl Host<N>,
) -> Result<(), String> {
    if node.size().iter().flatten().any(|d| !d.is_points()) {
        resolve_dimensions(node, parent)?;
    }
    let anchor = node.anchor();
    if anchor.horizontal_origin.is_percentage() {
        let width = resolve_len(node.size()[0])?.unwrap_or(parent[0]);
        let origin = calc(
            "+",
            calc("*", to_f64(anchor.horizontal_origin.value())?, width)?,
            to_f64(anchor.horizontal_offset)?,
        )?;
        node.set_horizontal_origin(from_visual_f64(origin)?);
    }
    let (position, percent) = node.position();
    if percent {
        let resolved = [
            calc("*", position[0], parent[0])?,
            calc("*", position[1], parent[1])?,
        ];
        node.place(resolved, false);
    }
    if anchor.projected {
        let (position, _) = node.position();
        for ax in 0..2 {
            position[ax] = calc("+", position[ax], parent[ax] / 2.)?;
        }
        return Ok(());
    }

    let (low, high) = frame_bounds(node, Some(parent), in_flow)?;
    let (position, _) = node.position();
    for ax in 0..2 {
        let align = anchor.alignment[ax].factor();
        let own = calc("+", low[ax], calc("*", calc("-", high[ax], low[ax])?, align)?)?;
        let shift = calc("+", calc("-", calc("*", parent[ax], align)?, own)?, anchor.offset[ax])?;
        position[ax] = calc("+", position[ax], shift)?;
    }

    if node.child_count().is_some_and(|c| c != 0) {
        let [w, h] = node.size();
        let size = [
            resolve_len(w)?.unwrap_or(parent[0]),
            resolve_len(h)?.unwrap_or(parent[1]),
        ];
        let style = node.box_style();
        if style.direction.is_some() {
            let animated = host
                .list_transition(node.id())?
                .map(|sel| list_positions(node, style, size, sel))
                .transpose()?;
            let plan = match (&animated, measured.plans.get(node.id())) {
                (Some(_), _) => None,
                (None, Some(p)) => Some(p.clone()),
                (None, None) => {
                    Some(flow_positions(node.children(), style, Constraints::fixed(size), None)?)
                }
            };
            for (index, child) in node.children_mut().enumerate() {
                let absolute = child.child_style().absolute;
                let pos = if let Some(item) = animated.as_ref().map(|a| &a[index]) {
                    let opacity = child.appearance().0;
                    *opacity = visual_product(*opacity, item.opacity)?;
                    let mut pos = item.position;
                    if item.scale != Fraction::from(1) {
                        if !absolute {
                            let (lo, hi) = frame_bounds(child, Some(size), false)?;
                            let shrink = calc("-", 1., to_f64(item.scale)?)?;
                            for ax in 0..2 {
                                let center = calc("+", lo[ax] / 2., hi[ax] / 2.)?;
                                pos[ax] = calc("+", pos[ax], calc("*", center, shrink)?)?;
                            }
                        }
                        let scale = child.appearance().1;
                        *scale = visual_product(*scale, item.scale)?;
                    }
                    pos
                } else {
                    let item = &plan.as_ref().expect("static flow positions").items[index];
                    if style.flex && !absolute {
                        child.set_size(point_size::<N::Dimension>(item.size)?);
                        child.resize_media()?;
                    }
                    item.position
                };
                if !absolute {
                    child.place(pos, true);
                }
                place(child, size, !absolute, measured, host)?;
            }
        } else {
            let padding = to_f64(style.padding)?;
            let inner = size.map(|s| inset(s, padding));
            for child in node.children_mut() {
                place(child, inner, false, measured, host)?;
                for value in child.position().0 {
                    *value = calc("+", *value, padding)?;
                }
            }
        }
    }
    if node.position().0.iter().any(|v| !v.is_finite()) {
        return Err("layout arithmetic overflow".into());
    }
    scroll::resolve(node)
}

fn frame_bounds<N: Node>(
    node: &N,
    parent: Option<[f64; 2]>,
    in_flow: bool,
) -> Result<Bounds, String> {
    let kind = node.kind();
    if matches!(kind, Kind::Code | Kind::Box) {
        let mut size = [0.; 2];
        for (ax, dim) in node.size().into_iter().enumerate() {
            size[ax] = resolve_len(dim)?
                .or_else(|| parent.map(|p| p[ax]))
                .ok_or("flow child Box requires resolved dimensions")?;
        }
        if in_flow {
            return Ok(([0.; 2], size));
        }
        let scale = to_f64(node.scale())?;
        let half_stroke = node.stroke_width().map(to_f64).transpose()?.unwrap_or(0.) * scale / 2.;
        if half_stroke < 0. {
            return Err("stroke width must be nonnegative".into());
        }
        return Ok((
            [-half_stroke; 2],
            [
                calc("+", calc("*", size[0], scale)?, half_stroke)?,
                calc("+", calc("*", size[1], scale)?, half_stroke)?,
            ],
        ));
    }
    let scale = if in_flow { 1. } else { to_f64(node.scale())? };
    let rotation = if !in_flow && parent.is_none() && !matches!(kind, Kind::Circle | Kind::Media) {
        node.rotation()
    } else {
        Fraction::from(0)
    };
    let (mut low, mut high) = node.bounds_at_origin(rotation, scale)?;
    let padding = if node.child_count().is_none() {
        to_f64(node.box_style().padding)? * scale
    } else {
        0.
    };
    let dims = if kind == Kind::Media { [None, None] } else { node.size() };
    for (ax, dim) in dims.into_iter().enumerate() {
        low[ax] = calc("-", low[ax], padding)?;
        high[ax] = if let Some(dim) = dim {
            calc("+", low[ax], calc("*", to_f64(dim.value())?, scale)?)?
        } else {
            calc("+", high[ax], padding)?
        };
    }
    Ok((low, high))
}

pub fn extent<N: Node>(node: &N, in_flow: bool) -> Result<[f64; 2], String> {
    let (low, high) = frame_bounds(node, None, in_flow)?;
    Ok([calc("-", high[0], low[0])?, calc("-", high[1], low[1])?])
}

/// Normalize measured children for the bounded shared flex cache.
pub fn flow_positions<'a, N: Node + 'a>(
    children: impl Iterator<Item = &'a N>,
    style: BoxStyle,
    constraints: Constraints,
    previous: Option<&Plan>,
) -> Result<Arc<Plan>, String> {
    let parse_basis = |basis: N::Dimension| {
        let value = to_f64(basis.value())?;
        if value >= 0. && basis.is_points() {
            Ok(Basis::Length(value))
        } else if value >= 0. && basis.is_percentage() {
            Ok(Basis::Percent(value))
        } else {
            Err("flex_basis requires nonnegative points or a percentage".to_string())
        }
    };
    let flow = Flow {
        width: constraints.width,
        fit: constraints.fit_width,
        height: constraints.height,
        gap: to_f64(style.gap)?,
        padding: to_f64(style.padding)?,
        direction: style.direction.ok_or("flow layout requires a direction")?,
        justify: style.justify,
        align: style.align,
        wrap: style.wrap,
    };
    FLOW_SCRATCH.with_borrow_mut(|buf| {
        buf.clear();
        for child in children {
            let cs = child.child_style();
            let size = if cs.absolute { [0.; 2] } else { extent(child, true)? };
            let (grow, shrink) = (to_f64(cs.grow)?, to_f64(cs.shrink)?);
            if grow < 0. || shrink < 0. {
                return Err("flex factors must be nonnegative".into());
            }
            let basis = cs.basis.map(parse_basis).transpose()?;
            let flexible = style.flex && !cs.absolute;
            buf.push(Child {
                size,
                grow: if flexible { grow } else { 0. },
                shrink: if flexible { shrink } else { 0. },
                basis: if flexible { basis } else { None },
                absolute: cs.absolute,
            });
        }
        flow.resolve(buf, previous)
    })
}

struct ListPlacement {
    position: [f64; 2],
    opacity: Fraction,
    scale: Fraction,
}

fn list_positions<N: Node>(
    node: &N,
    style: BoxStyle,
    size: [f64; 2],
    selection: ListTransition<'_, N>,
) -> Result<Vec<ListPlacement>, String> {
    const LIST_SCALE_PERCENT: u64 = 92;
    let min_scale = Fraction::new(LIST_SCALE_PERCENT, 100u64);
    let by_id: HashMap<_, _> = node.children().map(|c| (c.id(), c)).collect();
    let mut spans: HashMap<&str, [Option<[f64; 2]>; 2]> = HashMap::with_capacity(by_id.len());
    for (slot, items) in [&selection.from, &selection.to].into_iter().enumerate() {
        let plan = flow_positions(
            items.iter().map(|&item| by_id.get(item.id()).copied().unwrap_or(item)),
            style,
            Constraints::fixed(size),
            None,
        )?;
        for (n, item) in items.iter().zip(plan.items.iter()) {
            spans.entry(n.id()).or_default()[slot] = Some(item.position);
        }
    }
    node.children()
        .map(|child| {
            let [a, b] = spans.get(child.id()).copied().unwrap_or_default();
            let (leaving, entering) = (a.is_some() && b.is_none(), a.is_none() && b.is_some());
            let opacity = if leaving {
                arithmetic("-", 1.into(), selection.appearance)?
            } else if entering {
                selection.appearance
            } else {
                1.into()
            };
            let a = a.or(b).ok_or("list transition is missing a child identity")?;
            let b = b.unwrap_or(a);
            let scale = if leaving {
                visual_lerp(min_scale, 1.into(), opacity)?
            } else if entering {
                visual_lerp(min_scale, 1.into(), selection.progress.max(0.into()))?
            } else {
                1.into()
            };
            Ok(ListPlacement {
                position: [
                    motion_lerp(a[0], b[0], selection.progress, true)?,
                    motion_lerp(a[1], b[1], selection.progress, true)?,
                ],
                opacity,
                scale,
            })
        })
        .collect()
}

fn point_size<D: Dimension>([w, h]: [f64; 2]) -> Result<[Option<D>; 2], String> {
    Ok([
        Some(D::points(from_visual_f64(w)?)),
        Some(D::points(from_visual_f64(h)?)),
    ])
}

fn is_percentage(dim: Option<impl Dimension>) -> bool {
    dim.is_some_and(Dimension::is_percentage)
}

fn percentage_length(value: Fraction, parent: f64) -> Result<Fraction, String> {
    from_visual_f64(calc("*", to_f64(value)?, parent)?)
}

fn resolve_dimensions<N: Node>(node: &mut N, parent: [f64; 2]) -> Result<(), String> {
    let mut size = node.size();
    let mut changed = false;
    for (ax, field) in size.iter_mut().enumerate() {
        if let Some(dim) = field {
            if dim.is_percentage() {
                *dim = N::Dimension::points(percentage_length(dim.value(), parent[ax])?);
                changed = true;
            }
            if !dim.is_points() || !finite(&dim.value()) || dim.value() < Fraction::from(0) {
                return Err(format!(
                    "{}.{} must resolve to a positive finite length inside its parent",
                    node.id(),
                    ["width", "height"][ax],
                ));
            }
        }
    }
    if changed {
        node.set_size(size);
    }
    node.resize_media()
}
