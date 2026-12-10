//! Lower explicit signal properties once to the renderer's bounded typed DAG.
use super::*;
use ebi_core::reactive::{Node, NodeId};
use reactive::{Binding, Id, Node as Stored};
impl Runtime<'_, '_> {
    pub(super) fn infer_constructor_id(
        &self,
        name: &str,
        args: &[(Option<String>, Expr)],
        values: &mut Vec<(Option<String>, Value)>,
        span: Span,
    ) {
        let Some((start, binding)) = &self.named_constructor else {
            return;
        };
        if *start != span.start {
            return;
        }
        let Some(builtin) =
            prelude::builtin(name).filter(|builtin| builtin.result == Type::Element)
        else {
            return;
        };
        let Some(index) = builtin
            .parameters
            .iter()
            .position(|parameter| parameter.name == "id")
        else {
            return;
        };
        if args.iter().any(|(name, _)| name.as_deref() == Some("id"))
            || args.iter().filter(|(name, _)| name.is_none()).count() > index
        {
            return;
        }
        let binding = if self
            .loaded
            .last()
            .is_some_and(|root| root.id == self.module)
        {
            binding.clone()
        } else {
            format!("{}::{binding}", self.module)
        };
        let id = if self.identity.is_empty() {
            binding
        } else {
            format!("{binding}@{}", self.identity.join("/"))
        };
        values.push((Some("id".into()), Value::String(id.into())));
    }
    pub(super) fn ensure_animated_cell(&mut self, id: Id, span: Span) -> Result<(), Diagnostic> {
        self.refresh_cell(id, span)?;
        if !self.animation.reactive.has_cell(id) {
            let Some(Stored::Cell(cell)) = self.reactive.nodes.get(&id) else {
                return Err(self.error("S140", "animation target must be a mutable cell", span));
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
        self.reactive.retain(id);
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
            let name = if let Some(label) = label {
                label.as_str()
            } else {
                let name = builtin
                    .parameters
                    .get(positional)
                    .expect("checked animation argument")
                    .name;
                positional += 1;
                name
            };
            if name == builtin.parameters[0].name {
                let ExprKind::Name(name) = &expression.kind else {
                    return Err(self.error(
                        "S140",
                        "animate target must name a mutable binding",
                        expression.span,
                    ));
                };
                let Some(Binding::Reactive(id)) = env.get(name) else {
                    return Err(self.error(
                        "S140",
                        format!("animate target '{name}' must be declared with mut"),
                        expression.span,
                    ));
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
                return Err(self.error(
                    "S140",
                    "animate curve must be a typed Curve(keys=...)",
                    span,
                ));
            }
            None => None,
        };
        let duration = if let Some(curve)=&curve {
            let natural=curve.duration().ok_or_else(||self.error("S140","animate(curve=...) requires Keyframe timestamps, not geometric points",span))?;
            if values.contains_key("ease"){return Err(self.error("S140","keyframed curves define their own time handles; remove ease= or adjust Keyframe handles",span));}
            if values.contains_key("duration"){builtin.timing.value(values.get("duration"))}else{Ok(natural)}
        }else{builtin.timing.value(values.get("duration"))}
            .map_err(|message| self.error("S304", message, span))?;
        let easing = crate::timing::easing(values.get("ease"))
            .map_err(|message| self.error("S304", message, span))?;
        let to = if let Some(curve) = &curve {
            curve
                .at(1.into())
                .map_err(|e| self.error("S140", e, span))?
        } else {
            values
                .remove("to")
                .ok_or_else(|| self.error("S140", "animate requires to=... or curve=...", span))?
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
        animation.origin = Some(plan::Origin {
            checkpoint: self.root_statement,
            location: self.source_location(span),
            binding: None,
        });
        Arc::new(animation)
    }
    pub(super) fn signal_in(&self, expr: &Expr, env: &Env) -> bool {
        fn binding<'b>(
            runtime: &'b Runtime<'_, '_>,
            expr: &Expr,
            env: &'b Env,
        ) -> Option<&'b Binding> {
            match &expr.kind {
                ExprKind::Name(name) => env.get(name),
                ExprKind::Member(base, name) => {
                    if let Some(Binding::Module(module)) = binding(runtime, base, env) {
                        runtime
                            .globals
                            .get(module)
                            .and_then(|scope| scope.get(name))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        fn node(
            runtime: &Runtime<'_, '_>,
            expr: &Expr,
            env: &Env,
            visited: &mut BTreeSet<String>,
        ) -> bool {
            if matches!(
                binding(runtime, expr, env),
                Some(Binding::Reactive(_) | Binding::Value(Value::Signal(_)))
            ) {
                return true;
            }
            if let ExprKind::Call { callee, .. } = &expr.kind
                && let Some(Binding::Value(Value::Function { key, .. })) =
                    binding(runtime, callee, env)
                && visited.insert(key.clone())
                && let Some(group) = runtime.function_group(key)
            {
                for function in &group.clauses {
                    if let Some(scope) = runtime.globals.get(&function.module) {
                        let mut found = false;
                        for statement in &function.body {
                            statement.visit_expressions(&mut |expr| {
                                if !found {
                                    found = node(runtime, expr, scope, visited);
                                }
                            });
                        }
                        if found {
                            return true;
                        }
                    }
                }
            }
            false
        }
        fn inspect(
            runtime: &Runtime<'_, '_>,
            expr: &Expr,
            env: &Env,
            visited: &mut BTreeSet<String>,
        ) -> bool {
            let mut found = false;
            expr.visit_while(&mut |expr| {
                found |= node(runtime, expr, env, visited);
                !found
            });
            found
        }
        inspect(self, expr, env, &mut BTreeSet::new())
    }
    pub(super) fn retain_constructor_signals(
        &mut self,
        name: &str,
        value: &Value,
        args: &[(Option<String>, Expr)],
        observed: &[ObservedSignals],
        env: &Env,
        has_receiver: bool,
    ) -> Result<(), Diagnostic> {
        let Value::Element(element) = value else {
            return Ok(());
        };
        let Some(builtin) = prelude::builtin(name) else {
            return Ok(());
        };
        for (index, ((label, expr), observed)) in args.iter().zip(observed).enumerate() {
            let label = label
                .as_deref()
                .or_else(|| {
                    builtin
                        .parameters
                        .get(index + usize::from(has_receiver))
                        .map(|parameter| parameter.name)
                })
                .unwrap_or("");
            let projection = crate::spatial::retained_property(name, label)
                .or_else(|| crate::charts::retained_property(name, label));
            if label == "children" && projection.is_none() {
                if name == "Plot"
                    && !matches!(expr.kind, ExprKind::List(_))
                    && (self.signal_in(expr, env) || !observed.is_empty())
                {
                    return Err(self.error("S140", "Plot requires fixed children; animate the signals that position or draw the children", expr.span));
                }
                if name != "Plot" && self.bind_list_children(element, expr, env)? {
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
                            return Err(self.error("S140","reactive child topology is unsupported; animate properties of a fixed child, or snapshot the child choice with let before placing it in children",child.span));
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
                return Err(self.error(
                    "S140",
                    format!("Tex {label} needs a fixed value; snapshot the input with let and use .edit() to animate formula changes"),
                    expr.span,
                ));
            }
            if matches!(name, "Axes.plot" | "FunctionGraph") && label == "parameter" {
                let function = args
                    .iter()
                    .enumerate()
                    .find(|(index, (name, _))| {
                        name.as_deref()
                            .unwrap_or(if *index == 0 { "function" } else { "" })
                            == "function"
                    })
                    .map(|(_, (_, value))| value)
                    .expect("checked plot function");
                let parameter = self.lower_retained_argument(expr, observed, env)?;
                self.retain_plot_parameter(element, function, parameter, env)?;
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
                    !args.iter().enumerate().any(|(index, (name, _))| {
                        name.as_deref().or_else(|| {
                            builtin
                                .parameters
                                .get(index + usize::from(has_receiver))
                                .map(|parameter| parameter.name)
                        }) == Some(*axis)
                    })
                })
                .map(|(_, property)| property)
                .collect::<Vec<_>>()
            } else {
                vec![property_name(label).ok_or_else(||self.error("S140",format!("'{label}' is not a retained animation property; snapshot dynamic topology/metadata with let, and retain scalar properties such as radius, width, position or fill"),expr.span))?]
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
        self.animation
            .reactive
            .set_native_byte_limit(self.limits.data.max_bytes)
            .map_err(|error| self.error("S140", error, span))?;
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
                    .saturating_sub(self.logical_native_work),
            )
            .map_err(|e| self.error("S140", e, span))?;
        self.charge_native_work(work, span)?;
        Ok(node)
    }
    fn lower_binding(
        &mut self,
        binding: &Binding,
        span: Span,
        depth: usize,
    ) -> Result<NodeId, Diagnostic> {
        match binding {
            Binding::Value(Value::Signal(signal)) => {
                self.lower_binding(&Binding::Reactive(signal.id), span, depth)
            }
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
            Binding::Reactive(id) => {
                if let Some(node) = self.reactive.lowered.get(id) {
                    return Ok(*node);
                }
                let node = self.reactive.nodes.get(id).cloned().ok_or_else(|| {
                    self.error("S140", "signal refers to an expired local binding", span)
                })?;
                let node = match node {
                    Stored::Cell(_) => {
                        self.ensure_animated_cell(*id, span)?;
                        self.graph_node(Node::Cell(*id), span)?
                    }
                    Stored::Signal(signal) => {
                        if signal.dependencies.is_empty()
                            && !signal.temporal
                            && let Some(value) = signal.cached
                        {
                            let node = self.graph_node(Node::Constant(value), span)?;
                            self.reactive.lowered.insert(*id, node);
                            return Ok(node);
                        }
                        let previous = std::mem::replace(&mut self.module, signal.module.clone());
                        let previous_types =
                            std::mem::replace(&mut self.type_bindings, signal.types.clone());
                        let result = self.lower_expression(
                            &signal.expression,
                            &signal.scope,
                            &BTreeMap::new(),
                            depth + 1,
                        );
                        self.module = previous;
                        self.type_bindings = previous_types;
                        result?
                    }
                };
                self.reactive.lowered.insert(*id, node);
                Ok(node)
            }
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
            return Err(self.error(
                "S303",
                "retained signal expression exceeds the bounded call-depth limit",
                expr.span,
            ));
        }
        if let Some(signal) = self.observed_signal(expr) {
            return self.lower_binding(&Binding::Reactive(signal.id), expr.span, depth + 1);
        }
        match &expr.kind {
            ExprKind::List(values) => {
                let values = values.iter().map(|value| self.lower_expression(value, env, locals, depth + 1)).collect::<Result<Vec<_>, _>>()?;
                self.graph_node(Node::List { values }, expr.span)
            }
            ExprKind::Record(fields) => {
                let fields = fields.iter().map(|(name, value)| self.lower_expression(value, env, locals, depth + 1).map(|node| (name.clone(), node))).collect::<Result<BTreeMap<_, _>, _>>()?;
                self.graph_node(Node::Record { fields }, expr.span)
            }
            ExprKind::Template(parts) => {
                let parts = parts.iter().map(|part| {
                    Ok(match part {
                        ebi_core::TemplatePart::Text(text) => ebi_core::TemplatePart::Text(text.clone()),
                        ebi_core::TemplatePart::Hole { value, format, conversion } => ebi_core::TemplatePart::Hole {
                            value: self.lower_expression(value, env, locals, depth + 1)?,
                            format: format.as_ref().map(|format| self.lower_expression(format, env, locals, depth + 1)).transpose()?,
                            conversion: *conversion,
                        },
                    })
                }).collect::<Result<Vec<_>, Diagnostic>>()?;
                self.graph_node(Node::Template { parts: parts.into() }, expr.span)
            }
            ExprKind::Name(name)=>{
                if let Some(node)=locals.get(name){return Ok(*node);}
                if let Some(declaration)=prelude::values().get(name.as_str()){return self.graph_node(Node::Constant(declaration.value.clone()),expr.span);}
                let binding=env.get(name).cloned().ok_or_else(||self.error("S120",format!("unknown retained expression name '{name}'"),expr.span))?;
                self.lower_binding(&binding,expr.span,depth)
            }
            ExprKind::Unary(op,value)=>{let value=self.lower_expression(value,env,locals,depth+1)?;self.graph_node(Node::Unary{op:op.clone(),value},expr.span)},
            ExprKind::Binary(op,left,right)=>{let left=self.lower_expression(left,env,locals,depth+1)?;let right=self.lower_expression(right,env,locals,depth+1)?;self.graph_node(Node::Binary{op:op.clone(),left,right},expr.span)},
            ExprKind::Conditional { condition, yes, no } => {
                let condition = self.lower_expression(condition, env, locals, depth + 1)?;
                let yes = self.lower_expression(yes, env, locals, depth + 1)?;
                let no = self.lower_expression(no, env, locals, depth + 1)?;
                self.graph_node(Node::Conditional { condition, yes, no }, expr.span)
            }
            ExprKind::Index(base,index)=>{
                let index=crate::list_functions::constant_count(Some(index),None).ok_or_else(||self.error("S140","retained List indexing requires a constant nonnegative index",index.span))?;
                let list=self.lower_expression(base,env,locals,depth+1)?;
                self.graph_node(Node::Index{list,index},expr.span)
            }
            ExprKind::Member(base,name)=>{
                let mut names = BTreeSet::new();
                dependencies(base, &mut names);
                if names.iter().any(|name| locals.contains_key(name)) {
                    let record = self.lower_expression(base, env, locals, depth + 1)?;
                    return self.graph_node(Node::Field { record, name: name.clone() }, expr.span);
                }
                if let ExprKind::Name(alias)=&base.kind && let Some(Binding::Module(module))=env.get(alias){let binding=self.globals.get(module).and_then(|scope|scope.get(name)).cloned().ok_or_else(||self.error("S120",format!("module '{alias}' has no export '{name}'"),expr.span))?;return self.lower_binding(&binding,expr.span,depth);}
                match self.expression(base,env)? {
                    Value::Record(fields) if !self.signal_in(base,env)=>{
                        let value=fields.get(name).cloned().ok_or_else(||self.error("S140",format!("unknown record field '{name}'"),expr.span))?;self.graph_node(Node::Constant(value),expr.span)
                    }
                    Value::Record(_)=>{
                        let record=self.lower_expression(base,env,locals,depth+1)?;
                        self.graph_node(Node::Field{record,name:name.clone()},expr.span)
                    }
                    Value::Element(element)=>{
                        let property=property_name(name).ok_or_else(||self.error("S140","unsupported retained element property",expr.span))?;
                        self.animation.reactive.binding(&element.id,property).ok_or_else(||self.error("S140","retaining an element's ordinary motion property is unsupported; derive both properties from the same mut input, or snapshot this getter with let",expr.span))
                    }
                    _ if !self.signal_in(base,env)=>{let value=self.expression(expr,env)?;self.graph_node(Node::Constant(value),expr.span)},
                    _=>Err(self.error("S140","retained structured field access requires scalar/List inputs; snapshot the record with let or expose its components as scalar cells",expr.span)),
                }
            }
            ExprKind::Call{callee,args,..}=>{
                let args = self.call_arguments(&self.module, expr, args);
                let native_call = self.loaded.iter().find(|module| module.id == self.module)
                    .and_then(|module| crate::timing::builtin_call(callee, args, &module.checked.native_methods));
                if let Some(call) = native_call {
                    let name = call.builtin.name;
                    let supplied = call.builtin.parameters.iter().enumerate().filter_map(|(index, parameter)| {
                        call.argument(index).map(|value| (parameter.name, value))
                    });
                    if let Some(operation) = ebi_core::code::values::Native::from_name(name) {
                        let mut arguments = BTreeMap::new();
                        for (name, value) in supplied {
                            if let Some(stage) = crate::textures::ShaderTarget::mesh_parameter(call.builtin.name, name) {
                                let fields = self.lower_shader_arguments(crate::textures::ShaderTarget::Mesh(stage), value, env, locals, depth)?;
                                let node = self.graph_node(Node::NativeConfig {
                                    operation: ebi_core::code::values::Native::MeshShader(stage), arguments: fields,
                                }, expr.span)?;
                                arguments.insert(name.into(), node);
                            } else if let prelude::Execution::Shader { target } = call.builtin.execute
                                && target != crate::textures::ShaderTarget::Source
                                && name == "shader"
                            {
                                arguments.extend(self.lower_shader_arguments(target, value, env, locals, depth)?);
                            } else {
                                arguments.insert(name.to_owned(), self.lower_expression(value, env, locals, depth + 1)?);
                            }
                        }
                        return self.graph_node(Node::NativeConfig { operation, arguments }, expr.span);
                    }
                    if name == "str" && args.len() == 1 {
                        let value = call.argument(0).expect("checked str value");
                        let value = self.lower_expression(value, env, locals, depth + 1)?;
                        return self.graph_node(Node::Template { parts: vec![
                            ebi_core::TemplatePart::Hole { value, format: None, conversion: None },
                        ].into() }, expr.span);
                    }
                    if math::functions::function(name).is_none()
                        && math::linear::list_function(name).is_none()
                        && math::cast::Cast::function(name).is_none()
                    {
                        let mut names = BTreeSet::new();
                        dependencies(expr, &mut names);
                        if !self.has_live_observation(expr) && names.iter().all(|name| {
                            !locals.contains_key(name) && !env.get(name).is_some_and(Binding::is_dynamic)
                        }) {
                            let value = self.expression(expr, env)?;
                            return self.graph_node(Node::Constant(value), expr.span);
                        }
                    }
                    let args = supplied.map(|(_, value)| self.lower_expression(value, env, locals, depth + 1))
                        .collect::<Result<_, _>>()?;
                    return self.graph_node(Node::Math { name: name.to_owned(), args }, expr.span);
                }
                let Value::Function { key, .. } = self.expression(callee, env)? else {
                    return Err(self.error("S140", "retained signals require direct pure helper calls", expr.span));
                };
                let arguments = args.iter().map(|(name, value)| Ok((
                    name.clone(), self.lower_expression(value, env, locals, depth + 1)?,
                ))).collect::<Result<Vec<_>, Diagnostic>>()?;
                self.lower_function(&key, arguments, expr.span, depth)
            }
            ExprKind::Number(_)|ExprKind::String(_)|ExprKind::Bool(_)=>{let value=self.expression(expr,env)?;self.graph_node(Node::Constant(value),expr.span)},
            _=>Err(self.error("S140","this signal operation cannot be retained for native playback; use scalar math, numeric Lists, colors, and straight-line pure helpers, or snapshot it with let",expr.span)),
        }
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
                    .map_err(|error| self.error("S140", error, value.span))?;
                for (name, node) in names
                    .iter()
                    .filter_map(|name| locals.get(name).map(|node| (name, *node)))
                {
                    let sample = sampler
                        .value(node)
                        .map_err(|error| self.error("S140", error, value.span))?;
                    scope.insert(name.clone(), Binding::Value(sample));
                }
            }
            if let ExprKind::Call { args, .. } = &value.kind {
                for (name, argument) in args.iter() {
                    let mut dependencies_of_argument = BTreeSet::new();
                    dependencies(argument, &mut dependencies_of_argument);
                    if let Some(name) = name
                        && dependencies_of_argument
                            .iter()
                            .any(|name| locals.contains_key(name))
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
        let mut arguments = BTreeMap::new();
        for (name, setting) in std::iter::once(("wgsl", program.source)).chain(program.settings) {
            arguments.insert(
                name.into(),
                self.graph_node(Node::Constant(setting), value.span)?,
            );
        }
        let fields = program
            .bound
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
            return Err(self.error(
                "S140",
                "bind live shader arguments directly on the shader function",
                value.span,
            ));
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
            return Err(self.error("S140","retained animated helpers require one straight-line clause; snapshot a guarded helper call with let before retaining it",span));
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
        let scope = group.captures.clone().unwrap_or_else(|| {
            self.globals
                .get(&function.module)
                .cloned()
                .unwrap_or_default()
        });
        let bindings = self.call_type_bindings(span, &group.types);
        let previous_types = std::mem::replace(&mut self.type_bindings, bindings);
        let previous = std::mem::replace(&mut self.module, function.module.clone());
        let result = (|| {
            for parameter in &function.parameters {
                let name = &parameter.name;
                let default = &parameter.default;
                if !inputs.contains_key(name) {
                    let default = default.as_ref().ok_or_else(|| {
                        self.error(
                            "S140",
                            format!("retained helper is missing argument '{name}'"),
                            span,
                        )
                    })?;
                    inputs.insert(
                        name.clone(),
                        self.lower_expression(default, &scope, &inputs, depth + 1)?,
                    );
                }
            }
            for statement in &function.body {
                match &statement.kind {
                            StatementKind::Bind{kind:BindingKind::Let|BindingKind::Mut,name,value,..}=>{let node=self.lower_expression(value,&scope,&inputs,depth+1)?;inputs.insert(name.clone(),node);},
                            StatementKind::Assign{name,value} if inputs.contains_key(name)=>{let node=self.lower_expression(value,&scope,&inputs,depth+1)?;inputs.insert(name.clone(),node);},
                            StatementKind::Return(Some(value))=>return self.lower_expression(value,&scope,&inputs,depth+1),
                            _=>return Err(self.error("S140","retained animated helpers require straight-line pure arithmetic and return; snapshot branching/data work with let or express it as signal arithmetic",statement.span)),
                        }
            }
            Err(self.error(
                "S140",
                "retained helper must return a supported scalar, numeric List, or Color value",
                span,
            ))
        })();
        self.module = previous;
        self.type_bindings = previous_types;
        result
    }

    fn retain_plot_parameter(
        &mut self,
        element: &Element,
        function: &Expr,
        parameter: NodeId,
        env: &Env,
    ) -> Result<(), Diagnostic> {
        use ebi_core::math::projection::Plot;
        let Some(Plot::Plane(plane)) = element.layout.plot.as_deref() else {
            return Err(self.error(
                "S140",
                "retained function plot requires Cartesian coordinates",
                function.span,
            ));
        };
        let Value::Function { key, .. } = self.expression(function, env)? else {
            return Err(self.error("S140", "expected a plotting function", function.span));
        };
        let mut values = Vec::with_capacity(plane.points.len());
        for &[x, _] in plane.points.iter() {
            let value = math::chart::coordinates::sample_fraction(x)
                .map_err(|error| self.error("S140", error, function.span))?;
            let x = self.graph_node(
                Node::Constant(Value::Number(Number {
                    value,
                    unit: Unit::Number,
                })),
                function.span,
            )?;
            let y =
                self.lower_function(&key, vec![(None, x), (None, parameter)], function.span, 0)?;
            values.push(self.graph_node(Node::List { values: vec![x, y] }, function.span)?);
        }
        if values.is_empty() {
            return Ok(());
        }
        let node = self.graph_node(Node::List { values }, function.span)?;
        self.animation
            .reactive
            .bind(element.id.clone(), Property::PlotPoints, node)
            .map_err(|error| self.error("S140", error, function.span))
    }
}

pub(super) fn property_name(name: &str) -> Option<Property> {
    if let Some((_, property)) = ebi_core::code::view::INPUTS
        .iter()
        .find(|(input, _)| *input == name)
    {
        return Some(*property);
    }
    Some(match name {
        "position" => Property::Position,
        "position_mode" => Property::PositionMode,
        "scroll" => Property::Scroll,
        "white_space" => Property::WhiteSpace,
        "overflow_wrap" => Property::OverflowWrap,
        "overflow" => Property::Overflow,
        "overflow_x" => Property::OverflowX,
        "overflow_y" => Property::OverflowY,
        "rotation" => Property::Rotation,
        "segments" => Property::PathSegments,
        "scale" => Property::Scale,
        "opacity" => Property::Opacity,
        "fill" => Property::Fill,
        "radius" => Property::Radius,
        "material" => Property::Material,
        "corner_style" => Property::CornerStyle,
        "effects" => Property::Effects,
        "width" => Property::Width,
        "height" => Property::Height,
        "text" => Property::Text,
        "cursors" => Property::TextCursors,
        "font" => Property::Font,
        "font_size" => Property::FontSize,
        "font_weight" => Property::FontWeight,
        "x_align" => Property::XAlign,
        "y_align" => Property::YAlign,
        _ => return None,
    })
}
