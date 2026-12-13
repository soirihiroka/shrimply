//! Named and anonymous callables share invocation, validation and persistent captures.
use super::*;

type ArgumentConversions = Vec<(String, Value)>;

impl Function {
    pub(super) fn from_statement(module: String, statement: &Statement, clause: usize) -> Self {
        let StatementKind::Function {
            capabilities,
            name,
            parameters,
            body,
            ..
        } = &statement.kind
        else {
            unreachable!("function AST");
        };
        let mut references = BTreeSet::new();
        crate::ast::function_references(statement, &mut references);
        Self {
            capabilities: *capabilities,
            references,
            module,
            name: name.clone(),
            parameters: parameters.clone(),
            body: body.clone(),
            clause,
            span: statement.span,
        }
    }
}

impl FunctionGroup {
    pub(super) fn unbound_parameters(&self) -> impl Iterator<Item = &Parameter> {
        self.clauses[0]
            .parameters
            .iter()
            .filter(|parameter| !self.bound.contains_key(&parameter.name))
    }
}

impl Runtime<'_, '_> {
    pub(super) fn function_group(&self, key: &str) -> Option<&Arc<FunctionGroup>> {
        self.cp
            .closures
            .get(key)
            .or_else(|| self.functions.get(key))
    }
    pub(super) fn closure(
        &mut self,
        statement: &Statement,
        env: &Env,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let StatementKind::Function { name, .. } = &statement.kind else {
            unreachable!("anonymous function AST");
        };
        let location = (self.module.clone(), span.start, span.end);
        let definition = if let Some(definition) = self.cp.anonymous_definitions.get(&location) {
            definition.clone()
        } else {
            let definition = Arc::new(Function::from_statement(self.module.clone(), statement, 0));
            let serialized =
                serde_json::to_vec(&definition).expect("serializable function definition");
            let fingerprint = digest(&serialized);
            let syntax_bytes = serialized
                .len()
                .saturating_add(std::mem::size_of::<ClosureDefinition>())
                .saturating_add(
                    definition
                        .references
                        .iter()
                        .map(|name| name.len() + std::mem::size_of::<String>() * 2)
                        .sum::<usize>(),
                );
            self.charge_retained_bytes(
                syntax_bytes,
                "anonymous function definition exceeds the retained-data budget",
                span,
            )?;
            let definition = Arc::new(ClosureDefinition {
                function: definition,
                fingerprint,
            });
            self.cp
                .anonymous_definitions
                .insert(location, definition.clone());
            definition
        };
        let captures: Env = definition
            .function
            .references
            .iter()
            .filter_map(|name| {
                env.get(name)
                    .cloned()
                    .map(|binding| (name.clone(), binding))
            })
            .collect();
        let capture_bytes = captures.len()
            * (std::mem::size_of::<Binding>() + std::mem::size_of::<String>() * 2)
            + captures.keys().map(String::len).sum::<usize>();
        for id in captures.values().filter_map(Binding::reactive_id) {
            self.cp.reactive.retain(id);
        }
        self.store_closure(
            name,
            FunctionGroup {
                clauses: vec![definition.function.clone()],
                fingerprint: definition.fingerprint.clone(),
                captures: Some(captures),
                types: self.type_bindings.clone(),
                bound: Values::new(),
                definition: None,
            },
            capture_bytes,
            span,
        )
    }

    fn store_closure(
        &mut self,
        name: &str,
        group: FunctionGroup,
        capture_bytes: usize,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        self.cp
            .retained_resources
            .charge_types(&group.types, &mut self.cp.retained_bytes)
            .map_err(self.err("S303", span))?;
        let key = format!("{}::{}#{}", self.module, name, self.cp.next_closure);
        let overhead = std::mem::size_of::<FunctionGroup>()
            + capture_bytes
            + key.len() * 2
            + group.fingerprint.len();
        self.charge_retained_bytes(
            overhead,
            "function captures exceed the preparation byte budget",
            span,
        )?;
        self.charge_retained_items(
            1,
            "function closures exceed the preparation value budget",
            span,
        )?;
        self.cp.next_closure = self
            .cp
            .next_closure
            .checked_add(1)
            .expect("bounded closure identity overflow");
        let signature = self.callable_signature(&group).ok_or_else(|| {
            self.error(
                "S140",
                "function closure is missing its checked signature",
                span,
            )
        })?;
        let ty = Arc::new(Type::Function(signature));
        self.charge_type(&ty, span)?;
        self.cp.closures.insert(key.clone(), Arc::new(group));
        Ok(Value::Function { key, ty })
    }

    pub(super) fn partial_application(
        &mut self,
        key: &str,
        group: &FunctionGroup,
        arguments: Vec<(Option<String>, Value)>,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        self.record_function(key, group);
        let mut closure = group.clone();
        closure.types = self.call_type_bindings(span, &group.types);
        closure.definition.get_or_insert_with(|| key.to_owned());
        let mut capture_bytes = 0;
        for (name, value) in arguments {
            let name = name.expect("checked named partial argument");
            self.retain_binding_value(&value, span)?;
            capture_bytes += name.len() + std::mem::size_of::<(String, Value)>();
            assert!(
                closure.bound.insert(name, value).is_none(),
                "checked unbound argument"
            );
        }
        self.store_closure(&group.clauses[0].name, closure, capture_bytes, span)
    }

    pub(super) fn callable_signature(&self, group: &FunctionGroup) -> Option<Signature> {
        let signature = self.function_signature(group.clauses.first()?)?;
        Some(crate::analysis::remaining_signature(
            signature,
            &group.types,
            |name| group.bound.contains_key(name),
        ))
    }

    pub(super) fn function_signature(&self, function: &Function) -> Option<&Signature> {
        let module = self.module_by_id(&function.module)?;
        module
            .checked
            .anonymous_functions
            .get(&(function.span.start, function.span.end))
            .or_else(|| {
                module
                    .checked
                    .exports
                    .get(&function.name)
                    .and_then(|ty| ty.signatures().get(function.clause))
            })
    }
    pub(super) fn record_function(&mut self, key: &str, group: &FunctionGroup) {
        let key = group.definition.as_deref().unwrap_or(key);
        if !self.cp.used_functions.contains_key(key) {
            self.cp.used_functions.insert(
                key.to_owned(),
                (group.fingerprint.clone(), self.root_statement),
            );
        }
    }
    pub(super) fn call_type_bindings(&self, span: Span, captured: &TypeBindings) -> TypeBindings {
        let inferred = self
            .checked()
            .and_then(|c| c.call_types.get(&span_key(span)))
            .filter(|map| !map.is_empty());
        if inferred.is_none() {
            if captured.is_empty() {
                return self.type_bindings.clone();
            }
            if self.type_bindings.is_empty() {
                return captured.clone();
            }
        }
        let mut bindings = captured.as_ref().clone();
        if let Some(inferred) = inferred {
            bindings.extend(
                inferred
                    .iter()
                    .map(|(n, ty)| (n.clone(), ty.substitute(&self.type_bindings))),
            );
        } else {
            bindings.extend(
                self.type_bindings
                    .iter()
                    .map(|(n, ty)| (n.clone(), ty.clone())),
            );
        }
        Arc::new(bindings)
    }
    pub(super) fn charge_capture_types(&mut self, span: Span) -> Result<(), Diagnostic> {
        self.cp
            .retained_resources
            .charge_types(&self.type_bindings, &mut self.cp.retained_bytes)
            .map_err(self.err("S303", span))
    }
    pub(super) fn typed_value(
        &self,
        value: &Value,
        expected: &Type,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        value.with_type(expected).map_err(self.err("S140", span))
    }
    fn validate_clause_arg(
        &mut self,
        ty: &Type,
        value: &Value,
        span: Span,
    ) -> Result<bool, Diagnostic> {
        let available = self
            .limits
            .max_operations
            .saturating_sub(self.cp.logical_operations);
        let (mut remaining, mut exhausted) = (available, false);
        let result = ebi_core::validation::validate_typed_value(ty, value, &mut |v| {
            let work = match v {
                Value::String(text) => text.len().max(1) as u64,
                _ => 1,
            };
            remaining = remaining.checked_sub(work).ok_or_else(|| {
                exhausted = true;
                "function clause validation exceeded the operation budget".to_string()
            })?;
            Ok(())
        });
        self.charge_work(
            if exhausted {
                available
            } else {
                available - remaining
            },
            span,
        )?;
        if exhausted {
            return Err(self.error("S303", "function clause validation exceeded the operation budget; narrow the input schema to avoid repeated data scans", span));
        }
        Ok(result.is_ok())
    }
    pub(super) fn select_function(
        &mut self,
        group: &FunctionGroup,
        evaluated: &Values,
        substitutions: &BTreeMap<String, Type>,
        span: Span,
    ) -> Result<(Arc<Function>, ArgumentConversions), Diagnostic> {
        let first = group
            .clauses
            .first()
            .ok_or_else(|| self.error("S140", "function has no checked clauses", span))?;
        if group.clauses.len() == 1 {
            return Ok((first.clone(), Vec::new()));
        }
        let mut arguments = Values::new();
        for (name, value) in evaluated {
            arguments.insert(name.clone(), self.sample_signal(value.clone(), span)?);
        }
        let mut conversion_error = None;
        for allow_conversion in [false, true] {
            if allow_conversion && !arguments.values().any(math::cast::is_scalar) {
                break;
            }
            let mut selected = None;
            let mut best = (usize::MAX, usize::MAX);
            let mut ambiguous = false;
            'clause: for function in &group.clauses {
                let signature = self.function_signature(function).ok_or_else(|| {
                    self.error(
                        "S140",
                        "function clause is missing its checked signature",
                        span,
                    )
                })?;
                let parameters = signature
                    .parameters
                    .iter()
                    .map(|parameter| {
                        (
                            parameter.name.clone(),
                            parameter.ty.substitute(substitutions),
                            parameter.kind,
                        )
                    })
                    .collect::<Vec<_>>();
                let mut conversions = Vec::new();
                let mut cost = (0, 0);
                for (name, ty, kind) in parameters {
                    let Some(value) = arguments.get(&name) else {
                        continue;
                    };
                    if !self.validate_clause_arg(&ty, value, span)? {
                        if !allow_conversion || kind == BindingKind::Sig {
                            continue 'clause;
                        }
                        let (converted, conversion) = match math::cast::fallback_value(
                            &ty,
                            value,
                            math::cast::CastContext::Argument,
                        ) {
                            Ok(Some(converted)) => converted,
                            Ok(None) => continue 'clause,
                            Err(message) => {
                                conversion_error.get_or_insert(message);
                                continue 'clause;
                            }
                        };
                        conversions.push((name, converted));
                        let (casts, text) = conversion.cost();
                        cost.0 += casts;
                        cost.1 += text;
                    }
                }
                match cost.cmp(&best) {
                    std::cmp::Ordering::Less => {
                        selected = Some((function.clone(), conversions));
                        best = cost;
                        ambiguous = false;
                    }
                    std::cmp::Ordering::Equal => ambiguous = true,
                    std::cmp::Ordering::Greater => {}
                }
            }
            if let Some(selected) = selected {
                if ambiguous {
                    let message = if best.0 == 0 {
                        "matches multiple clauses for these arguments; supply an explicit argument to distinguish defaulted clauses"
                    } else {
                        "matches multiple clauses after implicit conversion; use float(...) or str(...) to select the intended clause"
                    };
                    return Err(self.error(
                        "S140",
                        format!("function '{}' {message}", first.name),
                        span,
                    ));
                }
                return Ok(selected);
            }
        }
        if let Some(message) = conversion_error {
            return Err(self.error("S305", format!("{}: {message}", first.name), span));
        }
        Err(self.error("S140",format!("function '{}' has no clause matching the supplied values; checked alternatives: {}",first.name,group.clauses.iter().filter_map(|function|self.function_signature(function)).map(|signature|signature.parameters.iter().map(|parameter|format!("{}: {}",parameter.name,parameter.ty)).collect::<Vec<_>>().join(", ")).collect::<Vec<_>>().join(" | ")),span))
    }
}
