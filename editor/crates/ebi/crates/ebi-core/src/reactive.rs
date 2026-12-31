//! Bounded, typed expressions and exact cell tracks retained by scene properties.
//! Playback evaluates this DAG, never source-language syntax or user functions.
use crate::math::spatial::field_context;
use crate::{Easing, Fraction, Property, Track, Type, Value, math, timeline_diff};
use imbl::{OrdMap, Vector};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, mem::size_of, sync::Arc};

pub mod chart;

pub type CellId = u64;
pub type CellInputs = BTreeMap<CellId, Value>;
pub type NodeId = usize;
pub const MAX_REACTIVE_NODES: usize = 65_536;
pub const MAX_REACTIVE_DEPTH: usize = 128;
pub const MAX_REACTIVE_TRACKS: usize = 65_536;
pub const MAX_REACTIVE_BINDINGS: usize = 65_536;
pub const MAX_REACTIVE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FieldLimits {
    pub iterations: usize,
    pub values: usize,
    pub depth: usize,
    pub work: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Node {
    SampleInput(usize),
    Chart(Arc<chart::Chart>),
    Constant(Value),
    Cell(CellId),
    Unary {
        op: String,
        value: NodeId,
    },
    Binary {
        op: String,
        left: NodeId,
        right: NodeId,
    },
    Conditional {
        condition: NodeId,
        yes: NodeId,
        no: NodeId,
    },
    Math {
        name: String,
        args: Vec<NodeId>,
    },
    Template {
        parts: Arc<[crate::TemplatePart<NodeId>]>,
    },
    Index {
        list: NodeId,
        index: usize,
    },
    Field {
        record: NodeId,
        name: String,
    },
    List {
        values: Vec<NodeId>,
    },
    Record {
        fields: BTreeMap<String, NodeId>,
    },
    NativeConfig {
        operation: crate::code::values::Native,
        arguments: BTreeMap<String, NodeId>,
    },
    Seconds(NodeId),
    Coerce {
        value: NodeId,
        expected: Type,
        context: math::cast::CastContext,
    },
    /// Resolve a field function's typed argument from the live geometry. Its
    /// body is lowered to ordinary nodes, so playback needs no language runtime.
    GeometryField {
        consumer: math::spatial::Op,
        socket: String,
        request: Arc<Type>,
        arguments: BTreeMap<String, NodeId>,
    },
    FieldRow {
        request: Arc<Type>,
    },
    MapField {
        columns: NodeId,
        input: NodeId,
        body: NodeId,
        selection: Option<NodeId>,
        result: Arc<Type>,
        record: bool,
        limits: FieldLimits,
    },
}

impl Node {
    fn evaluate_config(
        &self,
        args: &OrdMap<String, Value>,
        reserve: impl FnMut(crate::code::values::NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        match self {
            Self::NativeConfig { operation, .. } => operation.evaluate(args, reserve),
            Self::GeometryField {
                consumer,
                socket,
                request,
                ..
            } => consumer.field_inputs(socket, crate::args::Args::new(args), request, reserve),
            _ => unreachable!(),
        }
    }

    fn visit_children(&self, mut visit: impl FnMut(NodeId)) {
        match self {
            Self::Constant(_) | Self::Cell(_) | Self::SampleInput(_) | Self::FieldRow { .. } => {}
            Self::MapField {
                columns,
                input,
                body,
                selection,
                ..
            } => {
                visit(*columns);
                visit(*input);
                visit(*body);
                if let Some(mask) = selection {
                    visit(*mask);
                }
            }
            Self::Chart(chart) => chart
                .arguments
                .values()
                .chain(chart.callbacks.values())
                .copied()
                .for_each(visit),
            Self::Unary { value, .. }
            | Self::Seconds(value)
            | Self::Coerce { value, .. }
            | Self::Index { list: value, .. }
            | Self::Field { record: value, .. } => visit(*value),
            Self::Binary { left, right, .. } => {
                visit(*left);
                visit(*right);
            }
            Self::Conditional { condition, yes, no } => {
                visit(*condition);
                visit(*yes);
                visit(*no);
            }
            Self::Math { args, .. } | Self::List { values: args } => {
                args.iter().copied().for_each(visit)
            }
            Self::Record { fields }
            | Self::GeometryField {
                arguments: fields, ..
            }
            | Self::NativeConfig {
                arguments: fields, ..
            } => fields.values().copied().for_each(visit),
            Self::Template { parts } => {
                for part in parts.iter() {
                    if let crate::TemplatePart::Hole { value, format, .. } = part {
                        visit(*value);
                        if let Some(f) = format {
                            visit(*f);
                        }
                    }
                }
            }
        }
    }

    fn same_shape(&self, other: &Self) -> bool {
        use crate::TemplatePart::{Hole, Text};
        match (self, other) {
            (Self::SampleInput(a), Self::SampleInput(b)) => a == b,
            (
                Self::MapField {
                    result: a,
                    selection: x,
                    record: m,
                    limits: p,
                    ..
                },
                Self::MapField {
                    result: b,
                    selection: y,
                    record: n,
                    limits: q,
                    ..
                },
            ) => a == b && x.is_some() == y.is_some() && m == n && p == q,
            (Self::Chart(a), Self::Chart(b)) => a == b,
            (Self::Unary { op: a, .. }, Self::Unary { op: b, .. })
            | (Self::Binary { op: a, .. }, Self::Binary { op: b, .. })
            | (Self::Field { name: a, .. }, Self::Field { name: b, .. }) => a == b,
            (Self::Conditional { .. }, Self::Conditional { .. })
            | (Self::Seconds(_), Self::Seconds(_)) => true,
            (Self::Index { index: a, .. }, Self::Index { index: b, .. }) => a == b,
            (
                Self::Coerce {
                    expected: a,
                    context: c,
                    ..
                },
                Self::Coerce {
                    expected: b,
                    context: d,
                    ..
                },
            ) => a == b && c == d,
            (Self::Math { name: a, args: x }, Self::Math { name: b, args: y }) => {
                a == b && x.len() == y.len()
            }
            (Self::List { values: a }, Self::List { values: b }) => a.len() == b.len(),
            (Self::Record { fields: a }, Self::Record { fields: b }) => a.keys().eq(b.keys()),
            (
                Self::GeometryField {
                    consumer: a,
                    socket: x,
                    request: p,
                    arguments: l,
                },
                Self::GeometryField {
                    consumer: b,
                    socket: y,
                    request: q,
                    arguments: r,
                },
            ) => a == b && x == y && p == q && l.keys().eq(r.keys()),
            (
                Self::NativeConfig {
                    operation: a,
                    arguments: x,
                },
                Self::NativeConfig {
                    operation: b,
                    arguments: y,
                },
            ) => a == b && x.keys().eq(y.keys()),
            (Self::Template { parts: a }, Self::Template { parts: b }) => {
                a.len() == b.len()
                    && a.iter().zip(b.iter()).all(|pair| match pair {
                        (Text(a), Text(b)) => a == b,
                        (
                            Hole {
                                format: x,
                                conversion: u,
                                ..
                            },
                            Hole {
                                format: y,
                                conversion: v,
                                ..
                            },
                        ) => x.is_some() == y.is_some() && u == v,
                        _ => false,
                    })
            }
            _ => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Expression {
    operation: Node,
    ty: Type,
    depth: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CellChannel {
    pub ty: Arc<Type>,
    pub initial: Value,
    pub tracks: Vector<Track>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "GraphData")]
pub struct ReactiveGraph {
    nodes: Vector<Expression>,
    pub(crate) cells: OrdMap<CellId, CellChannel>,
    pub(crate) bindings: OrdMap<String, OrdMap<Property, NodeId>>,
    pub(crate) background: Option<NodeId>,
    #[serde(skip)]
    track_count: usize,
    #[serde(skip)]
    binding_count: usize,
    #[serde(skip)]
    metadata_bytes: usize,
    native_byte_limit: usize,
}

impl Default for ReactiveGraph {
    fn default() -> Self {
        Self {
            nodes: Vector::new(),
            cells: OrdMap::new(),
            bindings: OrdMap::new(),
            background: None,
            track_count: 0,
            binding_count: 0,
            metadata_bytes: 0,
            native_byte_limit: MAX_REACTIVE_BYTES,
        }
    }
}

#[derive(Deserialize)]
struct GraphData {
    nodes: Vector<Expression>,
    cells: OrdMap<CellId, CellChannel>,
    bindings: OrdMap<String, OrdMap<Property, NodeId>>,
    #[serde(default)]
    background: Option<NodeId>,
    native_byte_limit: Option<usize>,
}

impl TryFrom<GraphData> for ReactiveGraph {
    type Error = String;
    fn try_from(data: GraphData) -> Result<Self, String> {
        let native_byte_limit = data.native_byte_limit.unwrap_or(MAX_REACTIVE_BYTES);
        if native_byte_limit > MAX_REACTIVE_BYTES {
            return Err("retained native byte limit exceeds its hard budget".into());
        }
        let mut graph = Self {
            nodes: data.nodes,
            cells: data.cells,
            bindings: data.bindings,
            ..Default::default()
        };
        graph.set_native_byte_limit(native_byte_limit)?;
        graph.set_background(data.background)?;
        (graph.track_count, graph.binding_count, graph.metadata_bytes) =
            graph.validated_counts()?;
        Ok(graph)
    }
}

impl ReactiveGraph {
    pub fn set_native_byte_limit(&mut self, bytes: usize) -> Result<(), String> {
        let limit = bytes.min(MAX_REACTIVE_BYTES);
        // Restored prefixes can have been prepared under a larger host budget.
        // Scan only when reducing the ceiling, not on every node insertion.
        if limit < self.native_byte_limit {
            let constants = self.nodes.iter().filter_map(|e| match &e.operation {
                Node::Constant(v) => Some(v),
                _ => None,
            });
            let cells = self.cells.values().flat_map(|c| {
                std::iter::once(&c.initial).chain(c.tracks.iter().flat_map(|t| [&t.from, &t.to]))
            });
            for value in constants.chain(cells) {
                if let Value::Texture(t) = value
                    && t.retained_bytes() > limit
                {
                    return Err("retained texture exceeds the host byte budget".into());
                }
            }
        }
        self.native_byte_limit = limit;
        Ok(())
    }

    pub fn has_cell(&self, id: CellId) -> bool {
        self.cells.contains_key(&id)
    }
    pub fn has_bindings(&self) -> bool {
        !self.bindings.is_empty()
    }
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn node_type(&self, id: NodeId) -> Option<&Type> {
        self.nodes.get(id).map(|n| &n.ty)
    }
    pub fn metadata_bytes(&self) -> usize {
        self.metadata_bytes
    }
    pub fn binding(&self, element: &str, property: Property) -> Option<NodeId> {
        self.bindings.get(element)?.get(&property).copied()
    }
    pub fn properties(&self, element: &str) -> Option<&OrdMap<Property, NodeId>> {
        self.bindings.get(element)
    }

    pub fn set_background(&mut self, node: Option<NodeId>) -> Result<(), String> {
        if node.is_some_and(|n| self.node_type(n) != Some(&Type::Color)) {
            return Err("retained background requires a Color expression".into());
        }
        self.background = node;
        Ok(())
    }

    /// Conservative leaf-cell dependencies for preparation-time property getters.
    /// A bounded walk avoids duplicating dependency sets on every retained node.
    pub fn cell_dependencies(&self, root: NodeId) -> Result<imbl::OrdSet<CellId>, String> {
        self.dependency_cells(vec![root])
    }

    pub(crate) fn dependency_cells(
        &self,
        mut pending: Vec<NodeId>,
    ) -> Result<imbl::OrdSet<CellId>, String> {
        let mut visited = std::collections::BTreeSet::new();
        let mut cells = imbl::OrdSet::new();
        while let Some(id) = pending.pop() {
            if !visited.insert(id) {
                continue;
            }
            let expr = self
                .nodes
                .get(id)
                .ok_or("retained dependency lookup references a missing node")?;
            match &expr.operation {
                Node::Cell(id) => {
                    cells.insert(*id);
                }
                op => op.visit_children(|child| pending.push(child)),
            }
        }
        Ok(cells)
    }

    fn reserve(&self, additional: usize) -> Result<usize, String> {
        let bytes = self
            .metadata_bytes
            .checked_add(additional)
            .ok_or("retained metadata size overflow")?;
        if bytes > MAX_REACTIVE_BYTES {
            Err("retained expression/cell/property metadata exceeds its byte budget".into())
        } else {
            Ok(bytes)
        }
    }

    /// Register the initial value once. Later program writes are exact timed events.
    pub fn set_cell(&mut self, id: CellId, value: Value) -> Result<(), String> {
        self.set_typed_cell(id, value.ty(), value)
    }

    /// Retain the declared schema, including union alternatives and empty Option/List element types.
    pub fn set_typed_cell(&mut self, id: CellId, ty: Type, value: Value) -> Result<(), String> {
        let schema_bytes = state_schema_bytes(&ty)?;
        let value_bytes = state_value_bytes(&ty, &value)?;
        if self.cells.contains_key(&id) {
            return Err(format!("reactive cell {id} is already registered"));
        }
        if self.cells.len() >= MAX_REACTIVE_NODES {
            return Err("retained reactive cell limit exceeded".into());
        }
        let bytes = self
            .reserve(size_of::<CellChannel>() + size_of::<CellId>() + schema_bytes + value_bytes)?;
        self.cells.insert(
            id,
            CellChannel {
                ty: Arc::new(ty),
                initial: value,
                tracks: Vector::new(),
            },
        );
        self.metadata_bytes = bytes;
        Ok(())
    }

    pub fn sample_cell(&self, id: CellId, time: Fraction) -> Result<Value, String> {
        check_time(time)?;
        self.sample_cell_at(id, time)
    }

    fn sample_cell_at(&self, id: CellId, time: Fraction) -> Result<Value, String> {
        let cell = self
            .cells
            .get(&id)
            .ok_or_else(|| format!("unknown reactive cell {id}"))?;
        timeline_diff::at(&cell.tracks, time)?.map_or_else(
            || Ok(cell.initial.clone()),
            |track| {
                if track.curve.is_some() || interpolated_type(&cell.ty) {
                    track.sample(time)
                } else if track.progress(time)? >= 1.into() {
                    Ok(track.to.clone())
                } else {
                    Ok(track.from.clone())
                }
            },
        )
    }

    /// Override the initial sample without changing the prepared graph.
    pub fn with_inputs(&self, inputs: &CellInputs) -> Result<Self, String> {
        let mut graph = self.clone();
        for (&id, value) in inputs {
            graph.write_cell(id, 0.into(), value.clone())?;
        }
        Ok(graph)
    }

    pub fn write_cell(&mut self, id: CellId, time: Fraction, value: Value) -> Result<(), String> {
        self.write_cell_in_window(
            id,
            time,
            0.into(),
            value,
            Easing::Linear,
            Default::default(),
        )
    }

    pub fn animate_cell(
        &mut self,
        id: CellId,
        start: Fraction,
        end: Fraction,
        to: Value,
        easing: Easing,
    ) -> Result<(), String> {
        if end <= start {
            return Err("cell animation requires a positive duration".into());
        }
        self.write_cell_in_window(
            id,
            start,
            math::arithmetic("-", end, start)?,
            to,
            easing,
            Default::default(),
        )
    }

    pub fn write_cell_in_window(
        &mut self,
        id: CellId,
        start: Fraction,
        duration: Fraction,
        to: Value,
        easing: Easing,
        window: crate::math::temporal::Window,
    ) -> Result<(), String> {
        self.write_cell_track(id, start, duration, (to, None), easing, window)
    }

    pub fn write_curve_cell_in_window(
        &mut self,
        id: CellId,
        start: Fraction,
        duration: Fraction,
        curve: Arc<crate::curve::Curve>,
        window: crate::math::temporal::Window,
    ) -> Result<(), String> {
        curve
            .duration()
            .ok_or("animate(curve=...) requires keyframed Curve timestamps")?;
        let to = curve.at(1.into())?;
        self.write_cell_track(
            id,
            start,
            duration,
            (to, Some(curve)),
            Easing::Linear,
            window,
        )
    }

    fn write_cell_track(
        &mut self,
        id: CellId,
        start: Fraction,
        duration: Fraction,
        (mut to, curve): (Value, Option<Arc<crate::curve::Curve>>),
        easing: Easing,
        window: crate::math::temporal::Window,
    ) -> Result<(), String> {
        math::temporal::writer_end(start, duration)?;
        let Some(interval) = window.interval(start, duration)? else {
            return Ok(());
        };
        let (start, end, cycle) = (interval.start, interval.end, interval.cycle);
        check_track_timing(start, end)?;
        if let Some(curve) = &curve
            && let Some((ns, ne)) = interval.interpolation
        {
            to = curve.at(math::progress(end, ns, ne)?)?;
        }
        let cell = self
            .cells
            .get(&id)
            .ok_or_else(|| format!("unknown reactive cell {id}"))?;
        let value_bytes = state_value_bytes(&cell.ty, &to).map_err(|e| {
            format!(
                "cell assignment/animation must preserve its declared type {}: {e}",
                cell.ty
            )
        })?;
        let curve_bytes = if let Some(curve) = &curve {
            if !cell.ty.accepts(&curve.value_type()) {
                return Err(format!(
                    "animated curve value {} does not preserve target type {}",
                    curve.value_type(),
                    cell.ty
                ));
            }
            curve.resident_bytes()
        } else {
            0
        };
        // Insert after equal-time events: the last source write wins at an instant.
        let index = timeline_diff::slot(&cell.tracks, start);
        if timeline_diff::overlaps_at(&cell.tracks, index, start, end, cycle) {
            return Err(format!(
                "overlapping writes for reactive cell {id}; schedule each writer outside the other animation's interval"
            ));
        }
        if self.track_count >= MAX_REACTIVE_TRACKS {
            return Err("retained cell-track limit exceeded".into());
        }
        let from = self.sample_cell(id, start)?;
        let track = Track {
            curve,
            morph: None,
            interpolation: interval.interpolation,
            cycle,
            start,
            end,
            from,
            to,
            easing,
            bounded: false,
            reveal: None,
            horizontal: None,
        };
        // An animation's implicit starting value comes from its chronological
        // predecessor, even when that earlier write was prepared later in source order.
        let successor = cell.tracks.get(index).map(|next| {
            let mut next = next.clone();
            next.from = track.to.clone();
            next
        });
        for candidate in std::iter::once(&track).chain(successor.as_ref()) {
            check_track_midpoint(&cell.ty, candidate)?;
        }
        let bytes = self.reserve(2 * size_of::<Track>() + value_bytes + curve_bytes)?;
        let mut tracks = cell.tracks.clone();
        tracks.insert(index, track);
        if let Some(successor) = successor {
            tracks[index + 1] = successor;
        }
        self.cells
            .get_mut(&id)
            .expect("validated reactive cell")
            .tracks = tracks;
        self.track_count += 1;
        self.metadata_bytes = bytes;
        Ok(())
    }

    pub fn insert_node(&mut self, operation: Node, limit: usize) -> Result<NodeId, String> {
        self.insert_node_budgeted(operation, limit, &mut 0, u64::MAX)
    }

    /// Static immediate inputs become immutable constants; sampling never rebuilds them.
    pub fn insert_node_budgeted(
        &mut self,
        operation: Node,
        limit: usize,
        native_work: &mut u64,
        native_limit: u64,
    ) -> Result<NodeId, String> {
        // A literal record projection depends only on its selected child; edits
        // to unrelated fields must not invalidate or evaluate that child.
        if let Node::Field { record, name } = &operation
            && let Some(Expression {
                operation: Node::Record { fields },
                ..
            }) = self.nodes.get(*record)
            && let Some(child) = fields.get(name)
        {
            return Ok(*child);
        }
        if self.nodes.len() >= limit.min(MAX_REACTIVE_NODES) {
            return Err("retained expression node limit exceeded; move constant constructors or lists into a let binding before sig (for example let curve=Curve(...)), or simplify the signal".into());
        }
        let id = self.nodes.len();
        let (mut ty, mut depth) = self.describe(&operation, id)?;
        if depth > MAX_REACTIVE_DEPTH {
            return Err("retained expression dependency depth exceeded".into());
        }
        let constant = |id: &NodeId| match &self.nodes[*id].operation {
            Node::Constant(v) => Some(v.clone()),
            _ => None,
        };
        let const_map = |m: &BTreeMap<String, NodeId>| {
            m.iter()
                .map(|(n, id)| constant(id).map(|v| (n.clone(), v)))
                .collect::<Option<OrdMap<_, _>>>()
        };
        let folded = match &operation {
            Node::List { values } => {
                values
                    .iter()
                    .map(constant)
                    .collect::<Option<Vec<_>>>()
                    .map(|vs| {
                        let Type::List(inner, _) = &ty else {
                            unreachable!("checked List")
                        };
                        Value::List(crate::List::typed(inner.as_ref().clone(), vs))
                    })
            }
            Node::Record { fields } => const_map(fields).map(Value::Record),
            Node::Field { record, name } => {
                constant(record).and_then(|v| v.fields().ok()?.get(name).cloned())
            }
            Node::NativeConfig { arguments, .. } | Node::GeometryField { arguments, .. } => {
                if let Some(arguments) = const_map(arguments) {
                    let mut reservation_error = None;
                    // Folding is optional: a failing pure call must stay lazy when its
                    // parent short-circuits, rather than becoming a preparation error.
                    let value = operation.evaluate_config(&arguments, |cost| {
                        if cost.bytes.max(cost.output_bytes) > self.native_byte_limit {
                            let msg = "constant native folding exceeds the host byte budget".to_string();
                            reservation_error = Some(msg.clone());
                            return Err(msg);
                        }
                        let req = u64::try_from(cost.work).map_err(|_| "native folding work count overflow")?;
                        let total = native_work.checked_add(req).ok_or("native folding work count overflow")?;
                        if total > native_limit {
                            let msg = "constant native folding exceeds the remaining native preparation work budget".to_string();
                            reservation_error = Some(msg.clone());
                            return Err(msg);
                        }
                        *native_work = total;
                        Ok(())
                    });
                    if let Some(err) = reservation_error {
                        return Err(err);
                    }
                    value.ok()
                } else {
                    None
                }
            }
            _ => None,
        };
        let operation = if let Some(value) = folded {
            crate::validate_value(&ty, &value)?;
            ty = leaf_type(&value)?;
            depth = 1;
            Node::Constant(value)
        } else {
            operation
        };
        if let Node::Constant(Value::Texture(t)) = &operation
            && t.retained_bytes() > self.native_byte_limit
        {
            return Err("retained texture exceeds the host byte budget".into());
        }
        let bytes = self.reserve(node_bytes(&operation)?)?;
        self.nodes.push_back(Expression {
            operation,
            ty,
            depth,
        });
        self.metadata_bytes = bytes;
        Ok(id)
    }

    pub fn bind(
        &mut self,
        element: String,
        property: Property,
        node: NodeId,
    ) -> Result<(), String> {
        if element.is_empty() {
            return Err("retained properties require a nonempty element identity".into());
        }
        let expr = self
            .nodes
            .get(node)
            .ok_or("retained property references a missing expression")?;
        property.check_type(&expr.ty)?;
        if let Some(previous) = self.binding(&element, property) {
            return if previous == node {
                Ok(())
            } else {
                Err(format!(
                    "multiple retained writers for {element}.{property:?}"
                ))
            };
        }
        if self.binding_count >= MAX_REACTIVE_BINDINGS {
            return Err("retained property binding limit exceeded".into());
        }
        let additional = if self.bindings.contains_key(&element) {
            0
        } else {
            element.len() + size_of::<String>()
        } + 2 * (size_of::<Property>() + size_of::<NodeId>());
        let bytes = self.reserve(additional)?;
        self.bindings
            .entry(element)
            .or_default()
            .insert(property, node);
        self.binding_count += 1;
        self.metadata_bytes = bytes;
        Ok(())
    }

    fn shader_arguments(&self, node: NodeId) -> Option<&BTreeMap<String, NodeId>> {
        match &self.nodes.get(node)?.operation {
            Node::NativeConfig {
                operation: crate::code::values::Native::Texture(crate::math::texture::Op::Shader),
                arguments,
            } => Some(arguments),
            _ => None,
        }
    }

    pub fn has_shader_images(&self) -> bool {
        self.bindings
            .values()
            .filter_map(|p| p.get(&Property::Texture))
            .any(|&node| {
                self.shader_arguments(node)
                    .is_some_and(|args| args.contains_key("size"))
            })
    }

    pub fn sampler(&self, time: Fraction) -> Result<Sampler<'_>, String> {
        check_time(time)?;
        Ok(Sampler {
            graph: self,
            time,
            values: vec![None; self.nodes.len().div_ceil(SAMPLE_PAGE_SIZE)],
            evaluated: 0,
            inputs: Vec::new(),
            field_rows: Vec::new(),
            scratch: Vec::new(),
            history: Vec::new(),
            historical: false,
            history_work: 0,
            native_work: 0,
            native_work_limit: math::texture::MAX_WORK as u64,
            texture_bytes: self.native_byte_limit,
            texture_items: MAX_REACTIVE_NODES,
            texture_budget: crate::value_budget::Budget::default(),
            use_shader_images: false,
            shader_images: Default::default(),
        })
    }

    fn describe(&self, operation: &Node, before: usize) -> Result<(Type, usize), String> {
        let child = |id: NodeId| -> Result<&Expression, String> {
            if id >= before {
                return Err("retained expression must reference earlier nodes; forward references and cycles are forbidden".into());
            }
            self.nodes
                .get(id)
                .ok_or_else(|| "retained expression references a missing node".into())
        };
        let mut child_depth = 0usize;
        let mut child_err = None;
        operation.visit_children(|id| {
            if child_err.is_none() {
                match child(id) {
                    Ok(c) => child_depth = child_depth.max(c.depth),
                    Err(e) => child_err = Some(e),
                }
            }
        });
        if let Some(err) = child_err {
            return Err(err);
        }
        let depth = child_depth + 1;
        let ty = match operation {
            Node::SampleInput(_) => Type::number(),
            Node::FieldRow { request } => {
                field_context::row_request(request)?.ok_or("expected a row field context")?;
                request.as_ref().clone()
            }
            Node::MapField {
                columns,
                input,
                body,
                selection,
                result,
                record,
                ..
            } => {
                let Node::FieldRow { request } = &self.nodes[*input].operation else {
                    return Err("field callback needs a row input".into());
                };
                let expected =
                    field_context::row_request(request)?.ok_or("expected a row field context")?;
                let projection = &self.nodes[*columns].ty;
                let Type::Record(mut actual) = projection.clone() else {
                    return Err("expected projected row columns".into());
                };
                if let Some(exterior) = actual.remove("exterior")
                    && exterior != **request
                {
                    return Err("invalid exterior row schema".into());
                }
                if let Some(mask) = actual.remove("topology")
                    && !Type::list(Type::Bool).accepts(&mask)
                {
                    return Err("invalid topology mask".into());
                }
                if !expected.accepts(&Type::Record(actual)) {
                    return Err("projected columns do not match the callback's row context".into());
                }
                if let Some(mask) = selection
                    && !math::spatial::selection_type().accepts(&self.nodes[*mask].ty)
                {
                    return Err("field selection requires a Boolean or a list of Booleans".into());
                }
                if !result.accepts(&self.nodes[*body].ty) {
                    return Err(format!(
                        "field callback expected {result}, got {}",
                        self.nodes[*body].ty
                    ));
                }
                field_context::row_result_type(result, *record, projection)?
            }
            Node::Chart(chart) => chart.check(self)?,
            Node::Constant(value) => leaf_type(value)?,
            Node::Cell(id) => {
                let cell = self
                    .cells
                    .get(id)
                    .ok_or("retained expression references a missing cell")?;
                if !matches!(
                    cell.ty.as_ref(),
                    Type::Numeric(_)
                        | Type::RefinedNumeric(_)
                        | Type::Fraction
                        | Type::Bool
                        | Type::String
                        | Type::StringLiteral(_)
                        | Type::Union(_)
                        | Type::Color
                        | Type::Font
                        | Type::Code(_)
                        | Type::List(_, _)
                        | Type::Record(_)
                        | Type::Option(_)
                        | Type::Enum { .. }
                ) {
                    return Err(format!(
                        "state of type {} cannot be used by a native animated argument; use scalar, font, code, enum or structured configuration values",
                        cell.ty
                    ));
                }
                cell.ty.as_ref().clone()
            }
            Node::GeometryField {
                consumer,
                socket,
                request,
                arguments,
            } => {
                if !consumer.accepts_field(socket) {
                    return Err(format!("{} has no field input {socket}", consumer.name()));
                }
                let source = arguments
                    .get(consumer.field_source())
                    .map(|id| &self.nodes[*id].ty);
                consumer.check_field(source, request)?;
                request.as_ref().clone()
            }
            Node::NativeConfig {
                operation,
                arguments,
            } => {
                let actuals = arguments
                    .iter()
                    .map(|(n, id)| (n.clone(), self.nodes[*id].ty.clone()))
                    .collect();
                operation.check(&actuals)?
            }
            Node::Seconds(id) => math::cast::seconds_type(&self.nodes[*id].ty),
            Node::Coerce {
                value,
                expected,
                context,
            } => {
                let actual = &self.nodes[*value].ty;
                math::cast::coerce_type(expected, actual, *context)
                    .ok_or_else(|| format!("cannot convert {actual} to {expected}"))?
                    .0
            }
            Node::List { values } => {
                let element = if values.is_empty() {
                    Type::Unknown
                } else {
                    Type::union(values.iter().map(|id| self.nodes[*id].ty.clone()))?
                };
                Type::vec(element, values.len())
            }
            Node::Record { fields } => Type::Record(
                fields
                    .iter()
                    .map(|(n, id)| (n.clone(), self.nodes[*id].ty.clone()))
                    .collect(),
            ),
            Node::Unary { op, value } => math::operations::unary_type(op, &self.nodes[*value].ty)?,
            Node::Binary { op, left, right } => {
                math::operations::binary_type(op, &self.nodes[*left].ty, &self.nodes[*right].ty)?
            }
            Node::Conditional { condition, yes, no } => {
                if !Type::Bool.accepts(&self.nodes[*condition].ty) {
                    return Err("retained conditional requires a Bool condition".into());
                }
                Type::union([self.nodes[*yes].ty.clone(), self.nodes[*no].ty.clone()])?
            }
            Node::Index { list, index } => self.nodes[*list]
                .ty
                .fixed_index(*index)?
                .ok_or("retained indexing requires a List with a known fixed length")?,
            Node::Field { record, name } => self.nodes[*record].ty.record_field(name)?,
            Node::Template { parts } => {
                for part in parts.iter() {
                    if let crate::TemplatePart::Hole {
                        format, conversion, ..
                    } = part
                    {
                        if let Some(f) = format
                            && !Type::String.accepts(&self.nodes[*f].ty)
                        {
                            return Err("retained template format requires a String".into());
                        }
                        if conversion.is_some_and(|v| !matches!(v, 's' | 'r' | 'a')) {
                            return Err("retained template conversion requires s, r or a".into());
                        }
                    }
                }
                Type::String
            }
            Node::Math { name, args } => {
                let actuals: Vec<_> = args.iter().map(|id| self.nodes[*id].ty.clone()).collect();
                if let Some(f) = math::linear::list_function(name) {
                    f.result_type(&actuals)?
                } else if let Some((cast, fallible)) = math::cast::Cast::function(name) {
                    if !matches!(actuals.as_slice(), [value] if cast.accepts(value)) {
                        return Err(format!("invalid retained {name} argument"));
                    }
                    cast.function_result(fallible)
                } else {
                    math::functions::function(name)
                        .ok_or_else(|| format!("'{name}' is not a retained math function"))?
                        .result_type(&actuals)?
                }
            }
        };
        Ok((ty, depth))
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.validated_counts()? != (self.track_count, self.binding_count, self.metadata_bytes) {
            return Err("invalid retained metadata accounting".into());
        }
        Ok(())
    }

    fn validated_counts(&self) -> Result<(usize, usize, usize), String> {
        if self.nodes.len() > MAX_REACTIVE_NODES || self.cells.len() > MAX_REACTIVE_NODES {
            return Err("retained reactive node/cell limit exceeded".into());
        }
        let (mut tracks, mut state_bytes) = (0usize, 0usize);
        let mut add_state = |amount: usize| -> Result<(), String> {
            state_bytes = state_bytes
                .checked_add(amount)
                .ok_or("retained state size overflow")?;
            if state_bytes > MAX_REACTIVE_BYTES {
                return Err("retained state exceeds its byte budget".into());
            }
            Ok(())
        };
        for cell in self.cells.values() {
            add_state(state_schema_bytes(&cell.ty)?)?;
            add_state(state_value_bytes(&cell.ty, &cell.initial)?)?;
            let (mut prev_end, mut prev_val) = (None, &cell.initial);
            for track in &cell.tracks {
                add_state(validate_cell_track(&cell.ty, track, prev_end, prev_val)?)?;
                prev_end = Some(track.end);
                prev_val = &track.to;
                tracks = tracks
                    .checked_add(1)
                    .ok_or("retained track count overflow")?;
                if tracks > MAX_REACTIVE_TRACKS {
                    return Err("retained cell-track limit exceeded".into());
                }
            }
        }
        for (index, node) in self.nodes.iter().enumerate() {
            let (ty, depth) = self.describe(&node.operation, index)?;
            if ty != node.ty || depth != node.depth || depth > MAX_REACTIVE_DEPTH {
                return Err("invalid retained expression type/depth metadata".into());
            }
        }
        let mut bindings = 0usize;
        for (id, properties) in &self.bindings {
            if id.is_empty() {
                return Err("retained element identity is empty".into());
            }
            for (&property, &node) in properties {
                property.check_type(
                    &self
                        .nodes
                        .get(node)
                        .ok_or("retained property references a missing node")?
                        .ty,
                )?;
                bindings += 1;
                if bindings > MAX_REACTIVE_BINDINGS {
                    return Err("retained property binding limit exceeded".into());
                }
            }
        }
        let bytes = self.nodes.iter().try_fold(0usize, |b, n| {
            b.checked_add(node_bytes(&n.operation)?)
                .ok_or_else(|| "retained metadata accounting overflow".to_owned())
        })? + self.cells.len() * (size_of::<CellChannel>() + size_of::<CellId>())
            + tracks * 2 * size_of::<Track>()
            + state_bytes
            + self
                .bindings
                .keys()
                .map(|id| id.len() + size_of::<String>())
                .sum::<usize>()
            + bindings * 2 * (size_of::<Property>() + size_of::<NodeId>());
        if bytes > MAX_REACTIVE_BYTES {
            return Err("invalid or oversized retained metadata accounting".into());
        }
        Ok((tracks, bindings, bytes))
    }

    /// Visit changed property bindings reachable from the supplied scene roots.
    /// Shared expression pairs are compared once, with bounded diff metadata.
    /// Times are clamped to the element's birth, including future live-list items.
    pub fn visit_changed_bindings(
        &self,
        next: &Self,
        mut birth: impl FnMut(&str) -> Option<Fraction>,
        mut visit: impl FnMut(&str, Property, Fraction),
    ) {
        let mut memo = std::collections::HashMap::new();
        for id in timeline_diff::keys(self.bindings.keys(), next.bindings.keys()) {
            let Some(birth) = birth(id) else { continue };
            let (a, b) = (self.bindings.get(id), next.bindings.get(id));
            let empty = OrdMap::new();
            for property in
                timeline_diff::keys(a.unwrap_or(&empty).keys(), b.unwrap_or(&empty).keys())
            {
                let changed = match (
                    a.and_then(|p| p.get(property)),
                    b.and_then(|p| p.get(property)),
                ) {
                    (Some(&a), Some(&b)) => self.node_changed_from(next, a, b, &mut memo),
                    _ => Some(0.into()),
                };
                if let Some(time) = changed {
                    visit(id, *property, time.max(birth));
                }
            }
        }
    }

    /// Compare only expression trees reachable from visible properties. A changed
    /// value cannot invalidate a frame before the element using it exists.
    pub(crate) fn changed_from(
        &self,
        next: &Self,
        birth: impl FnMut(&str) -> Option<Fraction>,
    ) -> Option<Fraction> {
        let mut earliest = match (self.background, next.background) {
            (Some(a), Some(b)) => self.node_changed_from(next, a, b, &mut Default::default()),
            (None, None) => None,
            _ => Some(0.into()),
        };
        self.visit_changed_bindings(next, birth, |_, _, time| {
            earliest = crate::earlier(earliest, Some(time))
        });
        earliest
    }

    fn node_changed_from(
        &self,
        next: &Self,
        a: NodeId,
        b: NodeId,
        memo: &mut std::collections::HashMap<(NodeId, NodeId), Option<Fraction>>,
    ) -> Option<Fraction> {
        if let Some(&result) = memo.get(&(a, b)) {
            return result;
        }
        // Adversarial DAG rewiring can produce more pairs than either graph
        // has nodes. Cap diff metadata and conservatively invalidate uncertain
        // bindings rather than letting a patch allocate quadratic memory.
        if memo.len() >= MAX_REACTIVE_NODES {
            return Some(0.into());
        }
        // Validated nodes refer only to earlier nodes, so this recursion is bounded
        // by MAX_REACTIVE_DEPTH and memoized once per shared pair of subexpressions.
        let (left, right, zero) = (&self.nodes[a], &next.nodes[b], Some(Fraction::from(0)));
        let changed = if left.ty != right.ty {
            zero
        } else {
            match (&left.operation, &right.operation) {
                (Node::Constant(a), Node::Constant(b)) if a == b => None,
                // Two equally typed row parameters can belong to different nested maps.
                (Node::FieldRow { .. }, Node::FieldRow { .. }) if a == b => None,
                (Node::Cell(a), Node::Cell(b)) => {
                    let (a, b) = (&self.cells[a], &next.cells[b]);
                    if a.ty != b.ty || a.initial != b.initial {
                        zero
                    } else {
                        timeline_diff::first_change(&a.tracks, &b.tracks, Track::changed_from)
                    }
                }
                (a_op, b_op) if a_op.same_shape(b_op) => {
                    let (mut ca, mut cb) = (Vec::new(), Vec::new());
                    a_op.visit_children(|id| ca.push(id));
                    b_op.visit_children(|id| cb.push(id));
                    ca.into_iter().zip(cb).fold(None, |time, (x, y)| {
                        crate::earlier(time, self.node_changed_from(next, x, y, memo))
                    })
                }
                _ => zero,
            }
        };
        if memo.len() < MAX_REACTIVE_NODES {
            memo.insert((a, b), changed);
        }
        changed
    }
}

fn node_bytes(node: &Node) -> Result<usize, String> {
    Ok(size_of::<Expression>()
        + match node {
            Node::Chart(chart) => {
                size_of::<chart::Chart>()
                    + chart.name.len()
                    + chart
                        .arguments
                        .keys()
                        .chain(chart.callbacks.keys())
                        .map(|s| size_of::<(String, NodeId)>() + s.len())
                        .sum::<usize>()
            }
            Node::Constant(v) => state_value_bytes(&v.ty(), v)?,
            Node::Unary { op, .. } | Node::Binary { op, .. } => op.len(),
            Node::Math { name, args } => name.len() + args.len() * size_of::<NodeId>(),
            Node::Coerce { expected, .. } => state_schema_bytes(expected)?,
            Node::FieldRow { request: expected }
            | Node::MapField {
                result: expected, ..
            } => state_schema_bytes(expected)?,
            Node::Field { name, .. } => name.len(),
            Node::List { values } => values.len() * size_of::<NodeId>(),
            Node::Record { fields }
            | Node::GeometryField {
                arguments: fields, ..
            }
            | Node::NativeConfig {
                arguments: fields, ..
            } => {
                let schema = if let Node::GeometryField {
                    request, socket, ..
                } = node
                {
                    socket.len() + state_schema_bytes(request)?
                } else {
                    0
                };
                schema
                    + fields
                        .keys()
                        .map(|n| n.len() + size_of::<(String, NodeId)>())
                        .sum::<usize>()
            }
            Node::Template { parts } => {
                std::mem::size_of_val(parts.as_ref())
                    + parts
                        .iter()
                        .map(|p| match p {
                            crate::TemplatePart::Text(t) => t.len(),
                            _ => 0,
                        })
                        .sum::<usize>()
            }
            _ => 0,
        })
}

/// A frame-local memo shared by every retained property in a scene sample.
pub struct Sampler<'a> {
    graph: &'a ReactiveGraph,
    time: Fraction,
    values: Vec<Option<Box<[Option<Value>]>>>,
    evaluated: usize,
    inputs: Vec<Value>,
    field_rows: Vec<(NodeId, Value)>,
    scratch: Vec<NodeId>,
    history: Vec<Option<Box<[Option<Value>]>>>,
    historical: bool,
    history_work: usize,
    native_work: usize,
    native_work_limit: u64,
    texture_bytes: usize,
    texture_items: usize,
    texture_budget: crate::value_budget::Budget,
    pub(crate) use_shader_images: bool,
    shader_images: BTreeMap<NodeId, Arc<crate::media::Asset>>,
}
const SAMPLE_PAGE_SIZE: usize = 64;

impl Sampler<'_> {
    pub fn evaluated_nodes(&self) -> usize {
        self.evaluated
    }

    fn native_arguments(
        &mut self,
        arguments: &BTreeMap<String, NodeId>,
    ) -> Result<OrdMap<String, Value>, String> {
        arguments
            .iter()
            .map(|(n, id)| self.value(*id).map(|v| (n.clone(), v)))
            .collect()
    }

    fn reserve_native(&mut self, cost: crate::code::values::NativeCost) -> Result<(), String> {
        self.native_work = self
            .native_work
            .checked_add(cost.work)
            .ok_or("retained native work count overflow")?;
        if self.native_work as u64 > self.native_work_limit {
            return Err("retained native sampling exceeds the frame work budget".into());
        }
        if cost.bytes.max(cost.output_bytes) > self.texture_bytes {
            return Err("retained native sampling exceeds the remaining frame byte budget".into());
        }
        Ok(())
    }

    pub(crate) fn shader_image(
        &mut self,
        id: NodeId,
    ) -> Result<Option<Arc<crate::media::Asset>>, String> {
        use crate::math::texture::shader;
        if !self.use_shader_images {
            return Ok(None);
        }
        if let Some(image) = self.shader_images.get(&id) {
            return Ok(Some(image.clone()));
        }
        let Some(arguments) = self
            .graph
            .shader_arguments(id)
            .filter(|a| a.contains_key("size"))
        else {
            return Ok(None);
        };
        let args = self.native_arguments(arguments)?;
        let mut cost = shader::cost(&args)?;
        cost.bytes = cost.output_bytes;
        self.reserve_native(cost)?;
        self.texture_bytes -= cost.output_bytes;
        let asset = Arc::new(crate::media::Asset::from_shader(Arc::new(shader::image(
            &args,
        )?)));
        self.shader_images.insert(id, asset.clone());
        self.evaluated += 1;
        Ok(Some(asset))
    }

    // Historical positions share a second sparse memo for the entire frame. The current
    // sample stays intact, and all times use the same native work and texture budgets.
    pub(crate) fn historical_value(&mut self, id: NodeId, time: Fraction) -> Result<Value, String> {
        if time == self.time {
            return self.value(id);
        }
        if self.history.is_empty() {
            self.history.resize_with(self.values.len(), || None);
        }
        let current = std::mem::replace(&mut self.time, time);
        std::mem::swap(&mut self.values, &mut self.history);
        self.historical = true;
        let result = self.scratch_value(id);
        self.historical = false;
        std::mem::swap(&mut self.values, &mut self.history);
        self.time = current;
        result
    }

    fn scratch_value(&mut self, root: NodeId) -> Result<Value, String> {
        // Nested rows may depend on an enclosing row, plot input or historical
        // sample. Only discard entries computed during this invocation.
        let start = self.scratch.len();
        let result = self.value(root);
        for id in self.scratch.drain(start..) {
            if let Some(page) = &mut self.values[id / SAMPLE_PAGE_SIZE] {
                page[id % SAMPLE_PAGE_SIZE] = None;
            }
        }
        result
    }

    fn map_field(&mut self, node: &Node) -> Result<Value, String> {
        let Node::MapField {
            input,
            body,
            columns,
            selection,
            ref result,
            record,
            limits,
        } = *node
        else {
            unreachable!()
        };
        if self.field_rows.iter().any(|(id, _)| *id == input) {
            return Err("cannot rebind an active row field input".into());
        }
        let graph = self.graph;
        // Apply host limits before evaluating projected columns and nested maps.
        self.native_work_limit = self.native_work_limit.min(limits.work);
        self.texture_items = self.texture_items.min(limits.values);
        let request = &graph.nodes[input].ty;
        let columns = self.value(columns)?;
        let (n, cost) = field_context::row_cost(result, record, &columns)?;
        if cost.work > self.texture_items {
            return Err("field output exceeds the frame value budget".into());
        }
        self.reserve_native(cost)?;
        let selection = selection.map(|id| self.value(id)).transpose()?;
        let mut bytes = self.texture_bytes;
        let mut items = self.texture_items;
        let depth = limits.depth.min(MAX_REACTIVE_DEPTH);
        let mut shared = crate::value_budget::Budget::default();
        let output =
            field_context::RowResults::new(result, record, n, &columns, selection.as_ref())?;
        output.map(
            limits.iterations,
            |i| {
                let row = field_context::row_input(&columns, request, i)?;
                self.field_rows.push((input, row));
                let sample = self.scratch_value(body);
                self.field_rows.pop();
                let value = sample.map_err(|e| format!("field row {i}: {e}"))?;
                crate::value_budget::charge_with_budget(
                    &value,
                    &mut bytes,
                    &mut items,
                    depth,
                    &mut shared,
                )?;
                Ok(value)
            },
            std::convert::identity,
        )
    }

    pub fn value(&mut self, id: NodeId) -> Result<Value, String> {
        let (page, slot) = (id / SAMPLE_PAGE_SIZE, id % SAMPLE_PAGE_SIZE);
        if let Some(Some(value)) = self
            .values
            .get(page)
            .and_then(Option::as_deref)
            .and_then(|v| v.get(slot))
        {
            return Ok(value.clone());
        }
        let graph = self.graph;
        let node = &graph
            .nodes
            .get(id)
            .ok_or("retained sampler references a missing node")?
            .operation;
        if self.historical {
            self.history_work += 1;
            if self.history_work > MAX_REACTIVE_NODES {
                return Err(
                    "TracedPath exceeds the frame expression budget; reduce samples".into(),
                );
            }
            if matches!(node, Node::Chart(_)) {
                return Err(
                    "TracedPath cannot resample live plot kernels. Animate the position directly"
                        .into(),
                );
            }
        }
        if !self.field_rows.is_empty() {
            // Bound even pure arithmetic in nested callbacks by the same work
            // counter as all native kernels evaluated during this frame.
            self.reserve_native(crate::code::values::NativeCost {
                work: 1,
                bytes: 0,
                output_bytes: 0,
            })?;
            if matches!(node, Node::Chart(_)) {
                return Err("a row field cannot evaluate a live plot".into());
            }
        }
        let value = match node {
            Node::FieldRow { .. } => self
                .field_rows
                .iter()
                .rev()
                .find(|(input, _)| *input == id)
                .map(|(_, value)| value.clone())
                .ok_or("field input evaluated outside its row callback")?,
            Node::MapField { .. } => self.map_field(node)?,
            Node::SampleInput(i) => self
                .inputs
                .get(*i)
                .cloned()
                .ok_or("missing plot sample coordinate")?,
            Node::Chart(chart) => self.chart(chart)?,
            node @ (Node::NativeConfig { arguments, .. }
            | Node::GeometryField { arguments, .. }) => {
                let arguments = self.native_arguments(arguments)?;
                node.evaluate_config(&arguments, |cost| self.reserve_native(cost))?
            }
            Node::Constant(value) => value.clone(),
            Node::List { values } => {
                let Type::List(ty, _) = &graph.nodes[id].ty else {
                    unreachable!("validated retained list")
                };
                let items = values
                    .iter()
                    .map(|id| self.value(*id))
                    .collect::<Result<Vec<_>, _>>()?;
                Value::List(crate::List::typed(ty.as_ref().clone(), items))
            }
            Node::Record { fields } => Value::Record(self.native_arguments(fields)?),
            Node::Cell(cell) => self.graph.sample_cell_at(*cell, self.time)?,
            Node::Unary { op, value } => math::operations::unary(op, self.value(*value)?)?,
            Node::Binary { op, left, right } => {
                let left = self.value(*left)?;
                if op == "and" && !left.boolean()? || op == "or" && left.boolean()? {
                    left
                } else {
                    math::operations::binary(op, left, self.value(*right)?)?
                }
            }
            Node::Conditional { condition, yes, no } => {
                let branch = if self.value(*condition)?.boolean()? {
                    *yes
                } else {
                    *no
                };
                self.value(branch)?
            }
            Node::Template { parts } => Value::String(
                crate::template::render_with(
                    parts,
                    |id| self.value(*id),
                    math::format::MAX_OUTPUT_BYTES,
                )?
                .into(),
            ),
            Node::Math { name, args } => {
                let mut values = args.iter().map(|id| self.value(*id));
                if let Some(f) = math::linear::list_function(name) {
                    f.evaluate(&values.collect::<Result<Vec<_>, _>>()?)?
                } else if let Some((cast, fallible)) = math::cast::Cast::function(name) {
                    cast.call(&values.next().expect("checked cast argument")?, fallible)?
                } else {
                    let nums = values.map(|v| v?.number()).collect::<Result<Vec<_>, _>>()?;
                    Value::Number(math::functions::evaluate(name, &nums)?)
                }
            }
            Node::Seconds(value) => math::cast::seconds(self.value(*value)?)?,
            Node::Coerce {
                value,
                expected,
                context,
            } => math::cast::coerce_value(expected, self.value(*value)?, *context)?,
            Node::Index { list, index } => self
                .value(*list)?
                .list()?
                .get(*index)
                .cloned()
                .ok_or("retained List index is out of range")?,
            Node::Field { record, name } => {
                let Value::Record(fields) = self.value(*record)? else {
                    return Err(format!(
                        "retained field '{name}' requires the checked record value"
                    ));
                };
                fields.get(name).cloned().ok_or_else(|| {
                    format!(
                        "retained field '{name}' is missing; available fields: {}",
                        fields
                            .keys()
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })?
            }
        };
        match node {
            // Row inputs borrow already-checked columns, potentially the
            // complete geometry. Never rescan all points for every sample.
            Node::FieldRow { .. }
            | Node::Constant(_)
            | Node::Chart(_)
            | Node::Index { .. }
            | Node::Field { .. }
            | Node::Conditional { .. } => {}
            Node::NativeConfig {
                operation: crate::code::values::Native::MeshShader(_),
                ..
            } => {
                crate::math::mesh_shader::Program::validate_reactive_budget(
                    &value,
                    MAX_REACTIVE_BYTES,
                    MAX_REACTIVE_NODES,
                )?;
            }
            _ => validate_leaf(&value, false)?,
        }
        let depth = match node {
            Node::MapField { limits, .. } => Some(limits.depth.min(MAX_REACTIVE_DEPTH)),
            _ if matches!(value, Value::Texture(_)) => Some(MAX_REACTIVE_DEPTH),
            _ => None,
        };
        if let Some(depth) = depth {
            crate::value_budget::charge_with_budget(
                &value,
                &mut self.texture_bytes,
                &mut self.texture_items,
                depth,
                &mut self.texture_budget,
            )?;
        }
        // A seek only allocates slots for the parts of the graph it visits.
        let values = self.values[page].get_or_insert_with(|| {
            vec![None; (graph.nodes.len() - page * SAMPLE_PAGE_SIZE).min(SAMPLE_PAGE_SIZE)]
                .into_boxed_slice()
        });
        values[slot] = Some(value.clone());
        if self.historical || !self.inputs.is_empty() || !self.field_rows.is_empty() {
            self.scratch.push(id);
        }
        self.evaluated += 1;
        Ok(value)
    }
}

fn check_time(time: Fraction) -> Result<(), String> {
    timeline_diff::check_sample_time(time, "retained sample time")
}

fn check_track_timing(start: Fraction, end: Fraction) -> Result<(), String> {
    check_time(start)?;
    check_time(end)?;
    math::temporal::writer_end(start, math::arithmetic("-", end, start)?)?;
    Ok(())
}

fn check_track_midpoint(ty: &Type, track: &Track) -> Result<(), String> {
    if interpolated_type(ty) && track.end > track.start {
        track.sample(math::lerp(
            track.start,
            track.end,
            Fraction::new(1u64, 2u64),
        )?)?;
    }
    Ok(())
}

fn validate_cell_track(
    ty: &Type,
    track: &Track,
    previous_end: Option<Fraction>,
    previous_value: &Value,
) -> Result<usize, String> {
    check_track_timing(track.start, track.end)?;
    if previous_end.is_some_and(|e| e > track.start)
        || track.reveal.is_some()
        || track.horizontal.is_some()
        || track.bounded
    {
        return Err("invalid or overlapping retained cell tracks".into());
    }
    crate::validate_value(ty, &track.from)?;
    let target = state_value_bytes(ty, &track.to)?
        + if let Some(curve) = &track.curve {
            if curve.duration().is_none()
                || track.easing != Easing::Linear
                || !ty.accepts(&curve.value_type())
            {
                return Err("invalid retained keyframed curve track".into());
            }
            curve.resident_bytes()
        } else {
            0
        };
    if &track.from != previous_value {
        return Err(
            "retained track starting value differs from its chronological predecessor".into(),
        );
    }
    check_track_midpoint(ty, track)?;
    Ok(target)
}

fn state_schema_bytes(ty: &Type) -> Result<usize, String> {
    let mut remaining = MAX_REACTIVE_BYTES;
    crate::type_budget::charge(ty, &mut remaining)?;
    if !ty.is_concrete() || ty.contains_function() {
        return Err("retained state requires a complete static schema; use set_typed_cell for empty options/lists and union types".into());
    }
    Ok(MAX_REACTIVE_BYTES - remaining)
}

fn state_value_bytes(ty: &Type, value: &Value) -> Result<usize, String> {
    let (mut remaining, mut values) = (MAX_REACTIVE_BYTES, MAX_REACTIVE_BYTES / size_of::<Value>());
    crate::value_budget::charge(value, &mut remaining, &mut values, MAX_REACTIVE_DEPTH)?;
    crate::validate_value(ty, value)?;
    Ok(MAX_REACTIVE_BYTES - remaining)
}

fn interpolated_type(ty: &Type) -> bool {
    matches!(
        ty,
        Type::Numeric(_) | Type::RefinedNumeric(_) | Type::Fraction | Type::Color
    ) || matches!(ty, Type::List(inner, _) if math::operations::scalar_unit(inner).is_some())
        || crate::Paint::ty().accepts(ty)
}

fn validate_leaf(value: &Value, already_charged: bool) -> Result<(), String> {
    match value {
        Value::Number(n) if math::finite(&n.value) => Ok(()),
        Value::Fraction(v) if math::finite(v) => Ok(()),
        Value::Bool(_) => Ok(()),
        Value::String(text) if text.len() <= math::format::MAX_OUTPUT_BYTES => Ok(()),
        Value::Font(font) => font.validate(),
        Value::Element(_)
        | Value::Code(_)
        | Value::Curve(_)
        | Value::Random(_)
        | Value::Texture(_)
        | Value::SceneTexture(_)
        | Value::Model3D(_)
        | Value::Pose3D(_)
        | Value::Physics3D(_)
        | Value::Shader(_)
        | Value::List(_)
        | Value::Array { .. }
        | Value::Record(_)
        | Value::Some(_)
        | Value::None
        | Value::Variant { .. } => {
            if !already_charged {
                let (mut bytes, mut items) = (MAX_REACTIVE_BYTES, MAX_REACTIVE_NODES);
                crate::value_budget::charge(value, &mut bytes, &mut items, MAX_REACTIVE_DEPTH)?;
            }
            crate::validate_value(&value.ty(), value)
        }
        Value::Color(c) if c.has_valid_channels() => Ok(()),
        _ => Err(format!(
            "a value of type {} cannot be retained as a native animated argument; use finite scalar, font, code, enum or structured configuration values",
            value.ty()
        )),
    }
}

fn leaf_type(value: &Value) -> Result<Type, String> {
    validate_leaf(value, false)?;
    Ok(constant_schema(value))
}

// Constants cannot change their discriminants. Keep record string literals without
// walking persistent list payloads; lists already carry their checked element schema.
fn constant_schema(value: &Value) -> Type {
    match value {
        Value::String(t) => Type::StringLiteral(t.clone()),
        Value::Record(fs) => Type::Record(
            fs.iter()
                .map(|(n, v)| (n.clone(), constant_schema(v)))
                .collect(),
        ),
        _ => value.ty(),
    }
}
