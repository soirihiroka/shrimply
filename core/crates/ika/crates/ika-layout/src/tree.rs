//! Recursive measurement and placement for retained scene trees.

use crate::{
    flow::{Align, Basis, Child, Direction, Flow, Justify, Plan},
    scroll,
};
use fraction::Fraction;
use ika_animation::math::{
    arithmetic, finite, float_arithmetic as calc, from_visual_f64, motion_lerp, to_f64,
    visual_lerp, visual_product,
};
use std::{collections::BTreeMap, sync::Arc};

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

pub fn resolve<N: Node>(
    node: &mut N,
    viewport: [f64; 2],
    host: &mut impl Host<N>,
) -> Result<(), String> {
    let mut measured = Measurement {
        inputs: BTreeMap::new(),
        plans: BTreeMap::new(),
    };
    measure_boxes(
        node,
        Constraints::fixed(viewport),
        &mut measured,
        host,
        N::Text::default(),
        false,
    )?;
    place(node, viewport, false, &measured, host)
}

struct Measurement<D> {
    inputs: BTreeMap<String, [Option<D>; 2]>,
    plans: BTreeMap<String, Arc<Plan>>,
}

impl<D: Dimension> Measurement<D> {
    fn remember(&mut self, node: &impl Node<Dimension = D>) {
        self.inputs
            .entry(node.id().to_owned())
            .or_insert(node.size());
    }

    fn input(&self, node: &impl Node<Dimension = D>) -> [Option<D>; 2] {
        self.inputs
            .get(node.id())
            .copied()
            .unwrap_or_else(|| node.size())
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
        Self {
            width,
            height: Some(height),
            fit_width: false,
        }
    }

    fn inset(self, padding: f64) -> Self {
        Self {
            width: (self.width - 2. * padding).max(0.),
            height: self.height.map(|height| (height - 2. * padding).max(0.)),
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
        .map(|[width, height]| Ok::<_, String>([to_f64(width)?, to_f64(height)?]))
        .transpose()?;
    let width = to_length(node.size()[0])?
        .or(physical.map(|size| size[0]))
        .unwrap_or(parent.width);
    if is_text {
        node.constrain_text(from_visual_f64((width - 2. * padding).max(0.))?);
    }
    host.measure(node)?;
    let height = to_length(node.size()[1])?
        .or(physical.map(|size| size[1]))
        .or(if is_box { None } else { parent.height });
    let available = Constraints {
        width,
        height,
        fit_width,
    }
    .inset(padding);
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
            .all(|size| size >= 0. && size.is_finite() && size == f64::from(size as f32))
    {
        node.set_size(point_size::<N::Dimension>([width, height])?);
        return Ok(());
    }
    let mut flow_len = child_count;
    if fit_width && let Some(destination_len) = host.destination_len(node.id())? {
        // Leaving elements are appended after destination items and must not enter flow.
        flow_len = flow_len.min(destination_len);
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
            Constraints {
                width,
                height,
                fit_width,
            },
            None,
        )?;
        let used = Constraints {
            width: plan.size[0],
            height,
            fit_width: false,
        };
        let available = used.inset(padding);
        if fit_width {
            let content_width = from_visual_f64(available.width)?;
            let mut replan = false;
            for child in node.children_mut().take(flow_len) {
                let absolute = child.child_style().absolute;
                let target = match measured.input(child)[0] {
                    Some(width) if width.is_percentage() => {
                        Some(percentage_length(width.value(), available.width)?)
                    }
                    None if direction == Direction::Column
                        && !child.box_style().flex
                        && child.kind() == Kind::Box =>
                    {
                        Some(content_width)
                    }
                    _ => None,
                };
                let resize = target.is_some_and(|target| {
                    child.size()[0].is_none_or(|width| width.value() != target)
                });
                if absolute || resize {
                    measured.restore(child);
                    measure_boxes(child, available, measured, host, text, true)?;
                    replan |= !absolute;
                }
                replan |= !absolute && is_percentage(child.child_style().basis);
            }
            if replan {
                plan = flow_positions(node.children().take(flow_len), style, used, None)?;
            }
        }
        if style.flex {
            let main_axis = usize::from(direction == Direction::Column);
            let mut changed = false;
            for (child, item) in node.children_mut().take(flow_len).zip(plan.items.iter()) {
                if child.child_style().absolute {
                    continue;
                }
                let size_changed = |size: [f64; 2]| {
                    size.into_iter().zip(item.size).any(|(a, b)| {
                        (a - b).abs() > f64::from(f32::EPSILON) * a.abs().max(b.abs()).max(1.)
                    })
                };
                if size_changed(item.input_size) {
                    measured.restore(child);
                    let mut dimensions = measured.input(child);
                    for (axis, field) in dimensions.iter_mut().enumerate() {
                        if axis == main_axis || field.is_some() {
                            *field = Some(N::Dimension::points(from_visual_f64(item.size[axis])?));
                        }
                    }
                    child.set_size(dimensions);
                    measure_boxes(child, available, measured, host, text, true)?;
                    // Preserve the flex allocation when remeasurement fits it.
                    changed |= size_changed(extent(child, true)?);
                }
            }
            if changed {
                plan = flow_positions(node.children().take(flow_len), style, used, Some(&plan))?;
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
        let mut low = [0.0f64; 2];
        let mut high = [0.0f64; 2];
        for child in node.children() {
            let (child_low, child_high) = child.positioned_bounds()?;
            for axis in 0..2 {
                low[axis] = low[axis].min(child_low[axis]);
                high[axis] = high[axis].max(child_high[axis]);
            }
        }
        let mut dimensions = node.size();
        for (axis, field) in dimensions.iter_mut().enumerate() {
            if field.is_none() {
                *field = Some(N::Dimension::points(from_visual_f64(
                    high[axis] - low[axis] + 2. * padding,
                )?));
            }
        }
        node.set_size(dimensions);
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
    resolve_dimensions(node, parent)?;
    let anchor = node.anchor();
    if anchor.horizontal_origin.is_percentage() {
        let width = to_length(node.size()[0])?.unwrap_or(parent[0]);
        node.set_horizontal_origin(from_visual_f64(calc(
            "+",
            calc("*", to_f64(anchor.horizontal_origin.value())?, width)?,
            to_f64(anchor.horizontal_offset)?,
        )?)?);
    }
    let (position, percent) = node.position();
    if percent {
        let mut resolved = *position;
        for axis in 0..2 {
            resolved[axis] = calc("*", resolved[axis], parent[axis])?;
        }
        node.place(resolved, false);
    }
    if anchor.projected {
        let (position, _) = node.position();
        for axis in 0..2 {
            position[axis] = calc("+", position[axis], parent[axis] / 2.)?;
        }
        return Ok(());
    }

    let (low, high) = frame_bounds(node, Some(parent), in_flow)?;
    let (position, _) = node.position();
    for axis in 0..2 {
        let alignment = match anchor.alignment[axis] {
            Align::Start => 0.,
            Align::Center => 0.5,
            Align::End => 1.,
        };
        let own = calc(
            "+",
            low[axis],
            calc("*", calc("-", high[axis], low[axis])?, alignment)?,
        )?;
        position[axis] = calc(
            "+",
            position[axis],
            calc(
                "+",
                calc("-", calc("*", parent[axis], alignment)?, own)?,
                anchor.offset[axis],
            )?,
        )?;
    }

    if node.child_count().is_some_and(|count| count != 0) {
        let [width, height] = node.size();
        let width = to_length(width)?.unwrap_or(parent[0]);
        let height = to_length(height)?.unwrap_or(parent[1]);
        let style = node.box_style();
        if style.direction.is_some() {
            let animated = host
                .list_transition(node.id())?
                .map(|selection| list_positions(node, style, [width, height], selection))
                .transpose()?;
            let positions = if animated.is_none() {
                Some(if let Some(plan) = measured.plans.get(node.id()) {
                    plan.clone()
                } else {
                    flow_positions(
                        node.children(),
                        style,
                        Constraints::fixed([width, height]),
                        None,
                    )?
                })
            } else {
                None
            };
            for (index, child) in node.children_mut().enumerate() {
                let absolute = child.child_style().absolute;
                if style.flex
                    && !absolute
                    && let Some(plan) = &positions
                {
                    child.set_size(point_size::<N::Dimension>(plan.items[index].size)?);
                }
                let position = if let Some(animated) = &animated {
                    let item = &animated[index];
                    let opacity = child.appearance().0;
                    *opacity = visual_product(*opacity, item.opacity)?;
                    let mut position = item.position;
                    if item.scale != Fraction::from(1) && !absolute {
                        let (low, high) = frame_bounds(child, Some([width, height]), false)?;
                        let shrink = calc("-", 1., to_f64(item.scale)?)?;
                        for axis in 0..2 {
                            let center = calc("+", low[axis] / 2., high[axis] / 2.)?;
                            position[axis] = calc("+", position[axis], calc("*", center, shrink)?)?;
                        }
                    }
                    if item.scale != Fraction::from(1) {
                        let scale = child.appearance().1;
                        *scale = visual_product(*scale, item.scale)?;
                    }
                    position
                } else {
                    positions.as_ref().expect("static flow positions").items[index].position
                };
                if !absolute {
                    child.place(position, true);
                }
                place(child, [width, height], !absolute, measured, host)?;
            }
        } else {
            let padding = to_f64(style.padding)?;
            for child in node.children_mut() {
                place(
                    child,
                    [
                        (width - 2. * padding).max(0.),
                        (height - 2. * padding).max(0.),
                    ],
                    false,
                    measured,
                    host,
                )?;
                let (position, _) = child.position();
                for value in position {
                    *value = calc("+", *value, padding)?;
                }
            }
        }
    }
    if node.position().0.iter().any(|value| !value.is_finite()) {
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
        for (axis, dimension) in node.size().into_iter().enumerate() {
            size[axis] = to_length(dimension)?
                .or_else(|| parent.map(|parent| parent[axis]))
                .ok_or("flow child Box requires resolved dimensions")?;
        }
        // Flow places the layout box. Its border and transform affect paint.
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
    let dimensions = if kind == Kind::Media {
        [None, None]
    } else {
        node.size()
    };
    for (axis, dimension) in dimensions.into_iter().enumerate() {
        low[axis] = calc("-", low[axis], padding)?;
        high[axis] = if let Some(dimension) = dimension {
            calc(
                "+",
                low[axis],
                calc("*", to_f64(dimension.value())?, scale)?,
            )?
        } else {
            calc("+", high[axis], padding)?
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
    let basis = |basis: N::Dimension| {
        let value = to_f64(basis.value())?;
        if value >= 0. && basis.is_points() {
            Ok(Basis::Length(value))
        } else if value >= 0. && basis.is_percentage() {
            Ok(Basis::Percent(value))
        } else {
            Err("flex_basis requires nonnegative points or a percentage".to_string())
        }
    };
    let mut children = children
        .map(|child| {
            let child_style = child.child_style();
            let absolute = child_style.absolute;
            let size = if absolute {
                [0.; 2]
            } else {
                extent(child, true)?
            };
            let grow = to_f64(child_style.grow)?;
            let shrink = to_f64(child_style.shrink)?;
            if grow < 0. || shrink < 0. {
                return Err("flex factors must be nonnegative".into());
            }
            let basis = child_style.basis.map(basis).transpose()?;
            let flexible = style.flex && !absolute;
            Ok(Child {
                size,
                grow: if flexible { grow } else { 0. },
                shrink: if flexible { shrink } else { 0. },
                basis: if flexible { basis } else { None },
                absolute,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Flow {
        width: constraints.width,
        fit: constraints.fit_width,
        height: constraints.height,
        gap: to_f64(style.gap)?,
        padding: to_f64(style.padding)?,
        direction: style.direction.ok_or("flow layout requires a direction")?,
        justify: style.justify,
        align: style.align,
        wrap: style.wrap,
    }
    .resolve(&mut children, previous)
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
    // Entry/exit should be a subtle emphasis, not shrinking the item to a dot.
    const LIST_SCALE_PERCENT: u64 = 92;
    let minimum_scale = Fraction::new(LIST_SCALE_PERCENT, 100u64);
    let by_id: BTreeMap<_, _> = node.children().map(|child| (child.id(), child)).collect();
    let endpoint = |items: &[&N]| {
        flow_positions(
            items
                .iter()
                .map(|&item| by_id.get(item.id()).copied().unwrap_or(item)),
            style,
            Constraints::fixed(size),
            None,
        )
    };
    let from_positions = endpoint(&selection.from)?;
    let to_positions = endpoint(&selection.to)?;
    let from: BTreeMap<_, _> = selection
        .from
        .iter()
        .zip(from_positions.items.iter())
        .map(|(node, item)| (node.id(), item.position))
        .collect();
    let to: BTreeMap<_, _> = selection
        .to
        .iter()
        .zip(to_positions.items.iter())
        .map(|(node, item)| (node.id(), item.position))
        .collect();
    node.children()
        .map(|child| {
            let a = from.get(child.id());
            let b = to.get(child.id());
            let leaving = a.is_some() && b.is_none();
            let entering = a.is_none() && b.is_some();
            let visibility = if leaving {
                arithmetic("-", 1.into(), selection.appearance)?
            } else if entering {
                selection.appearance
            } else {
                1.into()
            };
            let a = a
                .or(b)
                .ok_or("list transition is missing a child identity")?;
            let b = b.unwrap_or(a);
            let scale = if leaving {
                visual_lerp(minimum_scale, 1.into(), visibility)?
            } else if entering {
                visual_lerp(minimum_scale, 1.into(), selection.progress.max(0.into()))?
            } else {
                1.into()
            };
            Ok(ListPlacement {
                position: [
                    motion_lerp(a[0], b[0], selection.progress, true)?,
                    motion_lerp(a[1], b[1], selection.progress, true)?,
                ],
                opacity: visibility,
                scale,
            })
        })
        .collect()
}

fn to_length(dimension: Option<impl Dimension>) -> Result<Option<f64>, String> {
    dimension
        .map(|dimension| to_f64(dimension.value()))
        .transpose()
}

fn point_size<D: Dimension>([width, height]: [f64; 2]) -> Result<[Option<D>; 2], String> {
    Ok([
        Some(D::points(from_visual_f64(width)?)),
        Some(D::points(from_visual_f64(height)?)),
    ])
}

fn is_percentage(dimension: Option<impl Dimension>) -> bool {
    dimension.is_some_and(Dimension::is_percentage)
}

fn percentage_length(value: Fraction, parent: f64) -> Result<Fraction, String> {
    from_visual_f64(calc("*", to_f64(value)?, parent)?)
}

fn resolve_dimensions<N: Node>(node: &mut N, parent: [f64; 2]) -> Result<(), String> {
    let mut size = node.size();
    for (axis, field) in size.iter_mut().enumerate() {
        if let Some(dimension) = field {
            if dimension.is_percentage() {
                *dimension =
                    N::Dimension::points(percentage_length(dimension.value(), parent[axis])?);
            }
            if !dimension.is_points()
                || !finite(&dimension.value())
                || dimension.value() < Fraction::from(0)
            {
                return Err(format!(
                    "{}.{} must resolve to a positive finite length inside its parent",
                    node.id(),
                    if axis == 0 { "width" } else { "height" },
                ));
            }
        }
    }
    node.set_size(size);
    node.resize_media()
}
