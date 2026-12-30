//! Lower explicit signal properties once to the renderer's bounded typed DAG.
use super::*;
use ebi_core::reactive::{Node, NodeId};
use reactive::{Binding, Id, Node as Stored};
pub(super) struct Constructor<'a> {
    pub receiver: Option<&'a Expr>,
    pub static_args: Option<Values>,
    pub span: Span,
}

impl Runtime<'_, '_> {
    pub(super) fn infer_constructor_id(
        &self,
        name: &str,
        args: &[(Option<String>, Expr)],
        values: &mut Vec<(Option<String>, Value)>,
        span: Span,
    ) {
        let Some((_, binding)) = self
            .named_constructor
            .as_ref()
            .filter(|(s, _)| *s == span.start)
        else {
            return;
        };
        let Some(index) = prelude::builtin(name)
            .filter(|b| b.result == Type::Element)
            .and_then(|b| b.parameters.iter().position(|p| p.name == "id"))
        else {
            return;
        };
        if args.iter().any(|(n, _)| n.as_deref() == Some("id"))
            || args.iter().filter(|(n, _)| n.is_none()).count() > index
        {
            return;
        }
        let qualified = if self.loaded.last().is_some_and(|r| r.id == self.module) {
            binding.clone()
        } else {
            format!("{}::{binding}", self.module)
        };
        let id = if self.identity.is_empty() {
            qualified
        } else {
            format!("{qualified}@{}", self.identity.join("/"))
        };
        values.push((Some("id".into()), Value::String(id.into())));
    }
    pub(super) fn ensure_animated_cell(&mut self, id: Id, span: Span) -> Result<(), Diagnostic> {
        self.refresh_cell(id, span)?;
        if !self.animation.reactive.has_cell(id) {
            let Some(Stored::Cell(cell)) = self.cp.reactive.nodes.get(&id) else {
                return self.fail("S140", "animation target must be a mutable cell", span);
            };
            self.animation
                .reactive
                .set_typed_cell(id, cell.ty.as_ref().clone(), cell.value.clone())
                .map_err(|e| {
                    self.error(
                        "S140",
                        format!("timed writes to '{}': {e}", cell.name),
                        span,
                    )
                })?;
        }
        self.cp.reactive.retain(id);
        Ok(())
    }
    pub(super) fn cell_animation(
        &mut self,
        builtin: &prelude::Builtin,
        args: &[(Option<String>, Expr)],
        env: &Env,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let mut positional = 0;
        let mut target = None;
        let mut values = Values::new();
        for (label, expression) in args {
            let name = match label {
                Some(label) => label.as_str(),
                None => {
                    let name = builtin.parameters[positional].name;
                    positional += 1;
                    name
                }
            };
            if name == builtin.parameters[0].name {
                let ExprKind::Name(name) = &expression.kind else {
                    return self.fail(
                        "S140",
                        "animate target must name a mutable binding",
                        expression.span,
                    );
                };
                let Some(Binding::Reactive(id)) = env.get(name) else {
                    return self.fail(
                        "S140",
                        format!("animate target '{name}' must be declared with mut"),
                        expression.span,
                    );
                };
                self.ensure_animated_cell(*id, span)?;
                target = Some(*id);
            } else {
                values.insert(name.to_owned(), self.expression(expression, env)?);
            }
        }
        let id = target.expect("checked mutable animation target");
        let curve = match values.remove("curve") {
            Some(Value::Curve(curve)) => Some(curve),
            Some(_) => {
                return self.fail(
                    "S140",
                    "animate curve must be a typed Curve(keys=...)",
                    span,
                );
            }
            None => None,
        };
        let natural = if let Some(curve) = &curve {
            let d = curve.duration().ok_or_else(|| {
                self.error(
                    "S140",
                    "animate(curve=...) requires Keyframe timestamps, not geometric points",
                    span,
                )
            })?;
            if values.contains_key("ease") {
                return self.fail("S140", "keyframed curves define their own time handles; remove ease= or adjust Keyframe handles", span);
            }
            Some(d)
        } else {
            None
        };
        let duration = match (natural, values.get("duration")) {
            (Some(d), None) => d,
            (_, arg) => builtin.timing.value(arg).map_err(self.err("S304", span))?,
        };
        let easing = crate::timing::easing(values.get("ease")).map_err(self.err("S304", span))?;
        let to = match &curve {
            Some(curve) => curve.at(1.into()).map_err(self.err("S140", span))?,
            None => values
                .remove("to")
                .ok_or_else(|| self.error("S140", "animate requires to=... or curve=...", span))?,
        };
        Ok(Value::Animation(
            self.cell_plan(id, to, duration, easing, curve, span),
        ))
    }
    pub(super) fn cell_plan(
        &mut self,
        cell: Id,
        to: Value,
        duration: Fraction,
        easing: Easing,
        curve: Option<Arc<ebi_core::curve::Curve>>,
        span: Span,
    ) -> Arc<ebi_core::plan::Animation> {
        use ebi_core::plan;
        let mut animation = plan::Animation::new(plan::Node::Cell {
            cell,
            to,
            duration,
            easing,
            curve,
        });
        animation.origin = Some(self.plan_origin(span, None));
        Arc::new(animation)
    }
    pub(super) fn signal_in(&self, expr: &Expr, env: &Env) -> bool {
        fn check_node(
            runtime: &Runtime<'_, '_>,
            node: &Expr,
            env: &Env,
            visited: &mut BTreeSet<String>,
        ) -> bool {
            if matches!(
                runtime.resolve_binding(node, env),
                Some(Binding::Reactive(_) | Binding::Value(Value::Signal(_)))
            ) {
                return true;
            }
            if let ExprKind::Call { callee, .. } = &node.kind
                && let Some(Binding::Value(Value::Function { key, .. })) =
                    runtime.resolve_binding(callee, env)
                && visited.insert(key.clone())
                && let Some(group) = runtime.function_group(key)
            {
                return group.clauses.iter().any(|function| {
                    runtime.globals.get(&function.module).is_some_and(|scope| {
                        let mut hit = false;
                        for statement in &function.body {
                            statement.visit_expressions(&mut |e| {
                                hit = hit || check_node(runtime, e, scope, visited);
                            });
                            if hit {
                                break;
                            }
                        }
                        hit
                    })
                });
            }
            false
        }
        let mut visited = BTreeSet::new();
        let mut found = false;
        expr.visit_while(&mut |node| {
            found |= check_node(self, node, env, &mut visited);
            !found
        });
        found
    }
    pub(super) fn retain_constructor_signals(
        &mut self,
        name: &str,
        value: &Value,
        args: &[(Option<String>, Expr)],
        observed: &[ObservedSignals],
        env: &Env,
        constructor: Constructor<'_>,
    ) -> Result<(), Diagnostic> {
        let Value::Element(element) = value else {
            return Ok(());
        };
        let Some(builtin) = prelude::builtin(name) else {
            return Ok(());
        };
        let offset = usize::from(constructor.receiver.is_some());
        let mut inputs = BTreeMap::new();
        let qr_params = if name == "QrCode" {
            prelude::builtin(ebi_core::math::texture::Op::QrCode.name())
                .expect("checked builtin")
                .parameters
                .as_slice()
        } else {
            &[]
        };
        if builtin.chart
            && let Some(receiver) = constructor.receiver
            && self.signal_in(receiver, env)
        {
            let node = self.lower_expression(receiver, env, &BTreeMap::new(), 0)?;
            inputs.insert("axes".to_owned(), node);
        }
        fn arg_name<'a>(
            builtin: &'static prelude::Builtin,
            index: usize,
            label: Option<&'a str>,
        ) -> Option<&'a str> {
            label.or_else(|| builtin.parameters.get(index).map(|p| p.name))
        }
        // Per-point styles and positions must change atomically, including
        // when the number of observations changes.
        let styled_points = name == "Axes.scatter"
            && constructor
                .static_args
                .as_ref()
                .is_some_and(|a| a.contains_key("colors") || a.contains_key("radii"));
        let mut positional = offset;
        for ((label, expr), observed) in args.iter().zip(observed) {
            let label = label.as_deref().unwrap_or_else(|| {
                positional += 1;
                builtin.parameters[positional - 1].name
            });
            let projection = crate::spatial::retained_property(name, label).or_else(|| {
                crate::charts::retained_property(name, label).filter(|_| !styled_points)
            });
            if label == "children" && projection.is_none() {
                let fixed = matches!(name, "Plot" | "Scene2D");
                if fixed
                    && !matches!(expr.kind, ExprKind::List(_))
                    && (self.signal_in(expr, env) || !observed.is_empty())
                {
                    return self.fail("S140", format!("{name} requires fixed children; animate the signals that position or draw the children"), expr.span);
                }
                if !fixed && self.bind_list_children(element, expr, env)? {
                    continue;
                }
                if let ExprKind::List(children) = &expr.kind {
                    for child in children {
                        if observed.fixed_children.contains(&child.cache_id) {
                            continue;
                        }
                        let native = matches!(&child.kind, ExprKind::Call { callee, .. }
                            if match &callee.kind {
                                ExprKind::Name(name) => prelude::builtin(name),
                                _ => self.checked_native_method(callee.span)
                                    .and_then(|method| prelude::builtin(&method.name)),
                            }.is_some_and(|builtin| builtin.result == Type::Element));
                        if !native && self.signal_in(child, env) {
                            return self.fail("S140","reactive child topology is unsupported; animate properties of a fixed child, or snapshot the child choice with let before placing it in children",child.span);
                        }
                    }
                    continue;
                }
                if matches!(&expr.kind,ExprKind::Name(name) if matches!(env.get(name),Some(Binding::Value(Value::List(_)))))
                {
                    continue;
                }
            }
            if !self.signal_in(expr, env) && observed.is_empty() {
                continue;
            }
            if name == "Tex"
                && matches!(
                    label,
                    "text" | "font" | "font_size" | "font_weight" | "color" | "display"
                )
            {
                return self.fail(
                    "S140",
                    format!("Tex {label} needs a fixed value; snapshot the input with let and use .edit() to animate formula changes"),
                    expr.span,
                );
            }
            let retain_qr = qr_params.iter().any(|p| p.name == label);
            let retain_chart = builtin.chart
                && projection.is_none()
                && label != "id"
                && (label == "fill" || !builtin.takes_element_parameter(label));
            if retain_qr || retain_chart {
                if retain_qr || !matches!(label, "function" | "bounded_function") {
                    inputs.insert(
                        label.to_owned(),
                        self.lower_retained_argument(expr, observed, env)?,
                    );
                }
                continue;
            }
            // Constructor shorthand supplies only axes without an explicit
            // override. Both axis bindings share the same expression node.
            let properties = if name == "Image" && label == "src" {
                vec![Property::Texture]
            } else if let Some(property) = projection {
                vec![property]
            } else if label == "overflow" {
                [
                    ("overflow_x", Property::OverflowX),
                    ("overflow_y", Property::OverflowY),
                ]
                .into_iter()
                .filter(|(axis, _)| {
                    !args.iter().enumerate().any(|(i, (l, _))| {
                        arg_name(builtin, i + offset, l.as_deref()) == Some(*axis)
                    })
                })
                .map(|(_, property)| property)
                .collect()
            } else {
                vec![Property::from_name(label).ok_or_else(||self.error("S140",format!("'{label}' is not a retained animation property; snapshot dynamic topology/metadata with let, and retain scalar properties such as radius, width, position or fill"),expr.span))?]
            };
            if properties.is_empty() {
                continue;
            }
            let node = self.lower_retained_argument(expr, observed, env)?;
            for property in properties {
                self.animation
                    .reactive
                    .bind(element.id.clone(), property, node)
                    .map_err(|error| self.error("S140", error, expr.span))?;
            }
        }
        if !inputs.is_empty()
            && let Some(mut static_args) = constructor.static_args
        {
            let span = constructor.span;
            let (property, node) = if !qr_params.is_empty() {
                for param in qr_params {
                    if !inputs.contains_key(param.name)
                        && let Some(value) = static_args.remove(param.name)
                    {
                        inputs.insert(
                            param.name.to_owned(),
                            self.graph_node(Node::Constant(value), span)?,
                        );
                    }
                }
                (
                    Property::Texture,
                    self.graph_node(
                        Node::NativeConfig {
                            operation: ebi_core::code::values::Native::Texture(
                                ebi_core::math::texture::Op::QrCode,
                            ),
                            arguments: inputs,
                        },
                        span,
                    )?,
                )
            } else {
                let mut callbacks = BTreeMap::new();
                static_args.insert("id".into(), Value::String(element.id.as_str().into()));
                let parameter = static_args.contains_key("parameter");
                for (key, value) in static_args {
                    if inputs.contains_key(&key) {
                        continue;
                    }
                    if let Value::Function { key: function, .. } = value {
                        callbacks
                            .insert(key, self.lower_sample(name, &function, parameter, span, 0)?);
                    } else {
                        inputs.insert(key, self.graph_node(Node::Constant(value), span)?);
                    }
                }
                (
                    Property::ChartGeometry,
                    self.chart_node(name, inputs, callbacks, span)?,
                )
            };
            self.animation
                .reactive
                .bind(element.id.clone(), property, node)
                .map_err(self.err("S140", span))?;
        }
        Ok(())
    }
    pub(super) fn retain_background_signal(
        &mut self,
        color: &Expr,
        observed: &ObservedSignals,
        env: &Env,
    ) -> Result<(), Diagnostic> {
        let node = if observed.is_empty() && !self.signal_in(color, env) {
            None
        } else {
            Some(self.lower_retained_argument(color, observed, env)?)
        };
        self.animation
            .reactive
            .set_background(node)
            .map_err(|error| self.error("S140", error, color.span))
    }
    fn lower_retained_argument(
        &mut self,
        expr: &Expr,
        observed: &ObservedSignals,
        env: &Env,
    ) -> Result<NodeId, Diagnostic> {
        self.signal_observations.push((false, observed.clone()));
        let result = if self.expression_mutates(expr) {
            Err(self.error("S140","retained properties require pure expressions; snapshot scheduling or mutating helper results with let first",expr.span))
        } else {
            self.lower_expression(expr, env, &BTreeMap::new(), 0)
        };
        self.signal_observations
            .pop()
            .expect("active retained argument observations");
        result
    }
    fn graph_node(&mut self, node: Node, span: Span) -> Result<NodeId, Diagnostic> {
        self.sync_reactive_byte_limit(span)?;
        let mut work = 0;
        let node = self
            .animation
            .reactive
            .insert_node_budgeted(
                node,
                self.limits.data.max_values,
                &mut work,
                self.limits
                    .max_native_work
                    .saturating_sub(self.cp.logical_native_work),
            )
            .map_err(self.err("S140", span))?;
        self.charge_native_work(work, span)?;
        Ok(node)
    }
    fn lower_reactive(&mut self, id: Id, span: Span, depth: usize) -> Result<NodeId, Diagnostic> {
        if let Some(node) = self.cp.reactive.lowered.get(&id) {
            return Ok(*node);
        }
        let stored =
            self.cp.reactive.nodes.get(&id).cloned().ok_or_else(|| {
                self.error("S140", "signal refers to an expired local binding", span)
            })?;
        let node = match stored {
            Stored::Cell(_) => {
                self.ensure_animated_cell(id, span)?;
                self.graph_node(Node::Cell(id), span)?
            }
            Stored::Signal(signal) => {
                if signal.dependencies.is_empty()
                    && !signal.temporal
                    && let Some(value) = signal.cached
                {
                    self.graph_node(Node::Constant(value), span)?
                } else {
                    self.with_module_types(signal.module, signal.types, |rt| {
                        rt.lower_expression(
                            &signal.expression,
                            &signal.scope,
                            &BTreeMap::new(),
                            depth + 1,
                        )
                    })?
                }
            }
        };
        self.cp.reactive.lowered.insert(id, node);
        Ok(node)
    }
    pub(super) fn lower_binding(
        &mut self,
        binding: &Binding,
        span: Span,
        depth: usize,
    ) -> Result<NodeId, Diagnostic> {
        if let Some(id) = binding.reactive_id() {
            return self.lower_reactive(id, span, depth);
        }
        match binding {
            Binding::Value(value) => self.graph_node(Node::Constant(value.clone()), span),
            Binding::Deferred(_) => {
                let value = self.binding_value(binding, span)?;
                self.graph_node(Node::Constant(value), span)
            }
            Binding::Module(_) => Err(self.error(
                "S140",
                "a module namespace cannot be retained as an animated property",
                span,
            )),
            Binding::Reactive(_) => unreachable!(),
        }
    }
    fn lower_expression(
        &mut self,
        expr: &Expr,
        env: &Env,
        locals: &BTreeMap<String, NodeId>,
        depth: usize,
    ) -> Result<NodeId, Diagnostic> {
        let node = self.lower_expression_inner(expr, env, locals, depth)?;
        if let Some(crate::checker::ExpressionContext::Coerce(expected, context)) =
            self.expression_context(expr.span)
        {
            return self.graph_node(
                Node::Coerce {
                    value: node,
                    expected: self.coercion_target(expected).into_owned(),
                    context: *context,
                },
                expr.span,
            );
        }
        Ok(node)
    }
    fn lower_expression_inner(
        &mut self,
        expr: &Expr,
        env: &Env,
        locals: &BTreeMap<String, NodeId>,
        depth: usize,
    ) -> Result<NodeId, Diagnostic> {
        if depth > self.limits.max_call_depth {
            return self.fail(
                "S303",
                "retained signal expression exceeds the bounded call-depth limit",
                expr.span,
            );
        }
        if let Some(signal) = self.observed_signal(expr) {
            return self.lower_reactive(signal.id, expr.span, depth + 1);
        }
        let span = expr.span;
        let sub = |rt: &mut Self, e: &Expr| rt.lower_expression(e, env, locals, depth + 1);
        match &expr.kind {
            ExprKind::List(values) => {
                let values = values.iter().map(|v| sub(self, v)).collect::<Result<Vec<_>, _>>()?;
                self.graph_node(Node::List { values }, span)
            }
            ExprKind::Record(fields) => {
                let fields = fields.iter().map(|(k, v)| Ok((k.clone(), sub(self, v)?))).collect::<Result<BTreeMap<_, _>, Diagnostic>>()?;
                self.graph_node(Node::Record { fields }, span)
            }
            ExprKind::Template(parts) => {
                let parts = templates::map_parts(parts, |e| sub(self, e))?;
                self.graph_node(Node::Template { parts: parts.into() }, span)
            }
            ExprKind::Name(name) => {
                if let Some(&node) = locals.get(name) {
                    return Ok(node);
                }
                if let Some(decl) = prelude::values().get(name.as_str()) {
                    return self.graph_node(Node::Constant(decl.value.clone()), span);
                }
                let binding = env.get(name).cloned().ok_or_else(|| self.error("S120", format!("unknown retained expression name '{name}'"), span))?;
                self.lower_binding(&binding, span, depth)
            }
            ExprKind::Unary(op, v) => {
                let value = sub(self, v)?;
                self.graph_node(Node::Unary { op: op.clone(), value }, span)
            }
            ExprKind::Binary(op, l, r) => {
                let (left, right) = (sub(self, l)?, sub(self, r)?);
                self.graph_node(Node::Binary { op: op.clone(), left, right }, span)
            }
            ExprKind::Conditional { condition, yes, no } => {
                let (condition, yes, no) = (sub(self, condition)?, sub(self, yes)?, sub(self, no)?);
                self.graph_node(Node::Conditional { condition, yes, no }, span)
            }
            ExprKind::Index(base, index) => {
                let index = crate::list_functions::constant_count(Some(index), None)
                    .ok_or_else(|| self.error("S140", "retained List indexing requires a constant nonnegative index", index.span))?;
                let list = sub(self, base)?;
                self.graph_node(Node::Index { list, index }, span)
            }
            ExprKind::Member(base, name) => {
                if references_any(base, locals) {
                    let record = sub(self, base)?;
                    return self.graph_node(Node::Field { record, name: name.clone() }, span);
                }
                if let ExprKind::Name(alias) = &base.kind && let Some(Binding::Module(module)) = env.get(alias) {
                    let binding = self.globals.get(module).and_then(|s| s.get(name)).cloned()
                        .ok_or_else(|| self.error("S120", format!("module '{alias}' has no export '{name}'"), span))?;
                    return self.lower_binding(&binding, span, depth);
                }
                match self.expression(base, env)? {
                    Value::Record(fields) if !self.signal_in(base, env) => {
                        let value = fields.get(name).cloned().ok_or_else(|| self.error("S140", format!("unknown record field '{name}'"), span))?;
                        self.graph_node(Node::Constant(value), span)
                    }
                    Value::Record(_) => {
                        let record = sub(self, base)?;
                        self.graph_node(Node::Field { record, name: name.clone() }, span)
                    }
                    Value::Element(element) => {
                        let property = Property::from_name(name).ok_or_else(|| self.error("S140", "unsupported retained element property", span))?;
                        self.animation.reactive.binding(&element.id, property).ok_or_else(|| self.error("S140", "retaining an element's ordinary motion property is unsupported; derive both properties from the same mut input, or snapshot this getter with let", span))
                    }
                    _ if !self.signal_in(base, env) => {
                        let value = self.expression(expr, env)?;
                        self.graph_node(Node::Constant(value), span)
                    }
                    _ => self.fail("S140", "retained structured field access requires scalar/List inputs; snapshot the record with let or expose its components as scalar cells", span),
                }
            }
            ExprKind::Call { callee, args, .. } => {
                let args = self.call_arguments(&self.module, expr, args);
                if let Some(call) = self.current_module().and_then(|m| crate::timing::builtin_call(callee, args, &m.checked.native_methods)) {
                    let name = call.builtin.name;
                    let supplied = call.builtin.parameters.iter().enumerate().filter_map(|(i, p)| call.argument(i).map(|v| (p.name, v)));
                    if let Some(operation) = ebi_core::code::values::Native::from_name(name) {
                        let mut arguments = BTreeMap::new();
                        let mut fields = Vec::new();
                        for (arg_name, value) in supplied.clone() {
                            if let ebi_core::code::values::Native::Plot(math::projection::native::Op::Spatial(op)) = operation
                                && op.accepts_field(arg_name)
                                && self.checked().and_then(|c| c.result_types.get(&span_key(value.span)))
                                    .is_some_and(Type::contains_function)
                            {
                                fields.push((op, arg_name, value));
                            } else if let Some(stage) = crate::textures::ShaderTarget::mesh_parameter(name, arg_name) {
                                let fields = self.lower_shader_arguments(crate::textures::ShaderTarget::Mesh(stage), value, env, locals, depth)?;
                                let node = self.graph_node(Node::NativeConfig { operation: ebi_core::code::values::Native::MeshShader(stage), arguments: fields }, span)?;
                                arguments.insert(arg_name.into(), node);
                            } else if let prelude::Execution::Shader { target } = call.builtin.execute
                                && target != crate::textures::ShaderTarget::Source && arg_name == "shader"
                            {
                                arguments.extend(self.lower_shader_arguments(target, value, env, locals, depth)?);
                            } else {
                                arguments.insert(arg_name.to_owned(), sub(self, value)?);
                            }
                        }
                        // A mask can depend on the domain of a sibling socket, never its values.
                        fields.sort_by_key(|(_, socket, _)| *socket != "selection");
                        for (consumer, socket, field) in fields {
                            let span = field.span;
                            let ty = self.checked_result_type(span, "missing checked geometry field")?;
                            let domain = consumer.domain_socket(socket, supplied.clone().map(|(name, _)| name));
                            let inputs: BTreeMap<_, _> = arguments.iter()
                                .filter(|(key, _)| consumer.field_dependency(socket, key))
                                .map(|(k, v)| (k.clone(), *v)).collect();
                            let selection = arguments.get("selection").copied().filter(|_| consumer.masks_field(socket));
                            enum Callback<'a> { Expression(&'a Expr), Bound(&'a str) }
                            let lower = |rt: &mut Self, ty: &Type, callback: Callback<'_>, record: bool| -> Result<NodeId, Diagnostic> {
                                let (request, result, columns) = math::spatial::field_context::signature(ty,inputs.contains_key("volume").then_some((consumer,socket))).map_err(rt.err("S140", span))?;
                                let projected = rt.graph_node(Node::GeometryField {
                                    consumer, socket: domain.into(),
                                    request: Arc::new(columns.as_ref().unwrap_or(request).clone()),
                                    arguments: inputs.clone(),
                                }, span)?;
                                let input = if columns.is_some() {
                                    rt.graph_node(Node::FieldRow { request: Arc::new(request.clone()) }, span)?
                                } else { projected };
                                let body = match callback {
                                    Callback::Expression(expr) => rt.lower_geometry_field(expr, input, env, locals, depth + 1)?,
                                    Callback::Bound(key) => rt.lower_function(key, vec![(None, input)], span, depth + 1)?,
                                };
                                if columns.is_none() { return Ok(body); }
                                rt.graph_node(Node::MapField {
                                    columns: projected, input, body, selection,
                                    result: Arc::new(result.clone()), record,
                                    limits: ebi_core::reactive::FieldLimits {
                                        iterations: rt.limits.max_iterations,
                                        values: rt.limits.data.max_values,
                                        depth: rt.limits.data.max_depth,
                                        work: rt.limits.max_native_work,
                                    },
                                }, span)
                            };
                            let result = if let Type::Record(items) = &ty {
                                let mut fields = BTreeMap::new();
                                if let ExprKind::Record(entries) = &field.kind {
                                    for (name, expr) in entries {
                                        let item = &items[name];
                                        let value = if item.contains_function() {
                                            lower(self, item, Callback::Expression(expr), false)?
                                        } else { sub(self, expr)? };
                                        fields.insert(name.clone(), value);
                                    }
                                } else {
                                    if references_any(field, locals) || self.signal_in(field, env) || self.has_live_observation(field) {
                                        return self.fail("S140", "pass live field bindings directly inside the field record", span);
                                    }
                                    let Value::Record(entries) = self.expression(field, env)? else {
                                        return self.fail("S140", "expected a field record", span);
                                    };
                                    for (name, entry) in &entries {
                                        let value = match entry {
                                            Value::Function { key, ty } => lower(self, ty, Callback::Bound(key), false)?,
                                            _ => self.graph_node(Node::Constant(entry.clone()), span)?,
                                        };
                                        fields.insert(name.clone(), value);
                                    }
                                }
                                self.graph_node(Node::Record { fields }, span)?
                            } else {
                                lower(self, &ty, Callback::Expression(field), socket.ends_with("fields"))?
                            };
                            arguments.insert(socket.to_owned(), result);
                        }
                        return self.graph_node(Node::NativeConfig { operation, arguments }, span);
                    }
                    if call.builtin.chart && call.builtin.result != Type::Element {
                        let mut inputs = BTreeMap::new();
                        let mut callbacks = BTreeMap::new();
                        let parameter = supplied.clone().any(|(key,_)|key=="parameter");
                        for (label, expr) in supplied {
                            if matches!(label, "function"|"bounded_function") {
                                let Value::Function { key, .. } = self.expression(expr, env)? else {
                                    return self.fail("S140","expected a plotting function",expr.span);
                                };
                                callbacks.insert(label.to_owned(), self.lower_sample(name,&key,parameter,expr.span,depth)?);
                            } else {
                                inputs.insert(label.to_owned(),sub(self,expr)?);
                            }
                        }
                        return self.chart_node(name,inputs,callbacks,span);
                    }
                    if name == "str" && args.len() == 1 {
                        let value = sub(self, call.argument(0).expect("checked str value"))?;
                        return self.graph_node(Node::Template { parts: vec![ebi_core::TemplatePart::Hole { value, format: None, conversion: None }].into() }, span);
                    }
                    if math::functions::function(name).is_none()
                        && math::linear::list_function(name).is_none()
                        && math::cast::Cast::function(name).is_none()
                    {
                        let mut names = BTreeSet::new();
                        dependencies(expr, &mut names);
                        if !self.has_live_observation(expr) && names.iter().all(|n| !locals.contains_key(n) && !env.get(n).is_some_and(Binding::is_dynamic)) {
                            let value = self.expression(expr, env)?;
                            return self.graph_node(Node::Constant(value), span);
                        }
                    }
                    let args = supplied.map(|(_, v)| sub(self, v)).collect::<Result<_, _>>()?;
                    return self.graph_node(Node::Math { name: name.to_owned(), args }, span);
                }
                let Value::Function { key, .. } = self.expression(callee, env)? else {
                    return self.fail("S140", "retained signals require direct pure helper calls", span);
                };
                let arguments = args.iter().map(|(n, v)| Ok((n.clone(), sub(self, v)?))).collect::<Result<Vec<_>, Diagnostic>>()?;
                self.lower_function(&key, arguments, span, depth)
            }
            ExprKind::Number(_) | ExprKind::String(_) | ExprKind::Bool(_) => {
                let value = self.expression(expr, env)?;
                self.graph_node(Node::Constant(value), span)
            }
            _ => self.fail("S140", "this signal operation cannot be retained for native playback; use scalar math, numeric Lists, colors, and straight-line pure helpers, or snapshot it with let", span),
        }
    }
    fn lower_geometry_field(
        &mut self,
        field: &Expr,
        context: NodeId,
        env: &Env,
        locals: &BTreeMap<String, NodeId>,
        depth: usize,
    ) -> Result<NodeId, Diagnostic> {
        // Lower named partial arguments as live dependencies. Evaluating the
        // closure here would freeze the wind or other animated inputs at t=0.
        let mut base = field;
        let mut bound = Vec::new();
        while let ExprKind::Call { callee, args, .. } = &base.kind
            && self
                .checked()
                .is_some_and(|c| c.partial_calls.contains(&span_key(base.span)))
        {
            for (label, input) in self.call_arguments(&self.module, base, args) {
                bound.push((
                    label.clone(),
                    self.lower_expression(input, env, locals, depth + 1)?,
                ));
            }
            base = callee;
        }
        if references_any(base, locals)
            || self.signal_in(base, env)
            || self.has_live_observation(base)
        {
            return self.fail(
                "S140",
                "use a fixed field helper and bind changing arguments by name",
                base.span,
            );
        }
        let Value::Function { key, .. } = self.expression(base, env)? else {
            return self.fail("S140", "expected a field function", base.span);
        };
        let parameter = self
            .function_group(&key)
            .and_then(|g| {
                g.unbound_parameters()
                    .find(|p| !bound.iter().any(|(name, _)| name.as_ref() == Some(&p.name)))
            })
            .ok_or_else(|| self.error("S140", "missing field context parameter", field.span))?;
        bound.push((Some(parameter.name.clone()), context));
        self.lower_function(&key, bound, field.span, depth)
    }

    fn lower_shader_arguments(
        &mut self,
        target: crate::textures::ShaderTarget,
        value: &Expr,
        env: &Env,
        locals: &BTreeMap<String, NodeId>,
        depth: usize,
    ) -> Result<BTreeMap<String, NodeId>, Diagnostic> {
        let mut names = BTreeSet::new();
        dependencies(value, &mut names);
        let mut scope = env.clone();
        let mut live_inputs = BTreeMap::new();
        if names.iter().any(|name| locals.contains_key(name)) {
            {
                let mut sampler = self
                    .animation
                    .reactive
                    .sampler(self.cursor)
                    .map_err(self.err("S140", value.span))?;
                for (name, node) in names
                    .iter()
                    .filter_map(|name| locals.get(name).map(|node| (name, *node)))
                {
                    let sample = sampler.value(node).map_err(self.err("S140", value.span))?;
                    scope.insert(name.clone(), Binding::Value(sample));
                }
            }
            if let ExprKind::Call { args, .. } = &value.kind {
                for (name, argument) in args.iter() {
                    if let Some(name) = name
                        && references_any(argument, locals)
                    {
                        live_inputs.insert(
                            name.clone(),
                            self.lower_expression(argument, env, locals, depth + 1)?,
                        );
                    }
                }
            }
        }
        let callback = self.expression(value, &scope)?;
        let program = self.shader_program(&callback, value.span, target)?;
        let (entries, bound) = program.into_entries();
        let mut arguments = BTreeMap::new();
        for (name, setting) in entries {
            arguments.insert(
                name.into(),
                self.graph_node(Node::Constant(setting), value.span)?,
            );
        }
        let fields = bound
            .into_iter()
            .map(|(name, input)| {
                let node = match live_inputs.remove(&name) {
                    Some(node) => Ok(node),
                    None => self.lower_binding(&Binding::Value(input), value.span, depth + 1),
                }?;
                Ok((name, node))
            })
            .collect::<Result<BTreeMap<_, _>, Diagnostic>>()?;
        if !live_inputs.is_empty() {
            return self.fail(
                "S140",
                "bind live shader arguments directly on the shader function",
                value.span,
            );
        }
        arguments.insert(
            "inputs".into(),
            self.graph_node(Node::Record { fields }, value.span)?,
        );
        Ok(arguments)
    }

    fn lower_function(
        &mut self,
        key: &str,
        arguments: Vec<(Option<String>, NodeId)>,
        span: Span,
        depth: usize,
    ) -> Result<NodeId, Diagnostic> {
        let group = self.function_group(key).cloned().ok_or_else(|| {
            self.error(
                "S140",
                "retained constructor/data calls must be snapshotted with let first",
                span,
            )
        })?;
        if group.clauses.len() != 1 {
            return self.fail("S140","retained animated helpers require one straight-line clause; snapshot a guarded helper call with let before retaining it",span);
        }
        // Lowering observes code even when the initial value sample short-circuits it.
        self.record_function(key, &group);
        let function = group.clauses[0].clone();
        let mut inputs = BTreeMap::new();
        for (name, value) in &group.bound {
            inputs.insert(
                name.clone(),
                self.lower_binding(&Binding::Value(value.clone()), span, depth + 1)?,
            );
        }
        let parameters = group.unbound_parameters().collect::<Vec<_>>();
        for (index, (label, node)) in arguments.into_iter().enumerate() {
            let name = label
                .or_else(|| {
                    parameters
                        .get(index)
                        .map(|parameter| parameter.name.clone())
                })
                .ok_or_else(|| self.error("S140", "invalid retained helper argument", span))?;
            inputs.insert(name, node);
        }
        let scope = self.function_scope(&group, &function.module);
        let bindings = self.call_type_bindings(span, &group.types);
        self.with_module_types(function.module.clone(), bindings, |rt| {
            for parameter in &function.parameters {
                let name = &parameter.name;
                if !inputs.contains_key(name) {
                    let default = parameter.default.as_ref().ok_or_else(|| {
                        rt.error("S140", format!("retained helper is missing argument '{name}'"), span)
                    })?;
                    let node = rt.lower_expression(default, &scope, &inputs, depth + 1)?;
                    inputs.insert(name.clone(), node);
                }
            }
            for statement in &function.body {
                match &statement.kind {
                    StatementKind::Bind { kind: BindingKind::Let | BindingKind::Mut, name, value, .. }
                    | StatementKind::Assign { name, value }
                        if matches!(statement.kind, StatementKind::Bind { .. }) || inputs.contains_key(name) =>
                    {
                        let node = rt.lower_expression(value, &scope, &inputs, depth + 1)?;
                        inputs.insert(name.clone(), node);
                    }
                    StatementKind::Return(Some(value)) => {
                        return rt.lower_expression(value, &scope, &inputs, depth + 1);
                    }
                    _ => {
                        return Err(rt.error("S140", "retained animated helpers require straight-line pure arithmetic and return; snapshot branching/data work with let or express it as signal arithmetic", statement.span));
                    }
                }
            }
            Err(rt.error(
                "S140",
                "retained helper must return a supported scalar, numeric List, or Color value",
                span,
            ))
        })
    }

    fn chart_node(
        &mut self,
        name: &str,
        arguments: BTreeMap<String, NodeId>,
        callbacks: BTreeMap<String, NodeId>,
        span: Span,
    ) -> Result<NodeId, Diagnostic> {
        let limits = self.limits;
        self.graph_node(
            Node::Chart(Arc::new(ebi_core::reactive::chart::Chart {
                name: name.into(),
                arguments,
                callbacks,
                max_elements: limits.max_elements,
                max_iterations: limits.max_iterations,
                max_values: limits.data.max_values,
                max_work: limits.max_native_work,
                max_bytes: limits.data.max_bytes,
            })),
            span,
        )
    }

    fn lower_sample(
        &mut self,
        name: &str,
        key: &str,
        parameter: bool,
        span: Span,
        depth: usize,
    ) -> Result<NodeId, Diagnostic> {
        let (arity, _) = crate::charts::callback(name)
            .ok_or_else(|| self.error("S140", "expected a sampled plot", span))?;
        let inputs = (0..arity + usize::from(parameter))
            .map(|i| Ok((None, self.graph_node(Node::SampleInput(i), span)?)))
            .collect::<Result<Vec<_>, Diagnostic>>()?;
        self.lower_function(key, inputs, span, depth + 1)
    }
}

fn references_any(expr: &Expr, locals: &BTreeMap<String, NodeId>) -> bool {
    if locals.is_empty() {
        return false;
    }
    let mut names = BTreeSet::new();
    dependencies(expr, &mut names);
    names.iter().any(|name| locals.contains_key(name))
}
