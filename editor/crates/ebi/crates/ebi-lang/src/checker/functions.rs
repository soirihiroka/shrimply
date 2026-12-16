//! One function-body checker for named declarations and anonymous expressions.
use super::*;

impl Checker<'_> {
    pub(super) fn charge_callable_origins(
        &self,
        origins: &BTreeSet<String>,
        span: Span,
    ) -> Result<(), Diagnostic> {
        self.environment_bytes(
            std::mem::size_of::<BTreeSet<String>>()
                + origins
                    .iter()
                    .map(|name| name.len() + std::mem::size_of::<String>() * 2)
                    .sum::<usize>(),
            span,
        )
    }

    pub(super) fn record_callable_origins(
        &mut self,
        span: Span,
        origins: BTreeSet<String>,
    ) -> Result<(), Diagnostic> {
        self.charge_callable_origins(&origins, span)?;
        self.callable_origins.insert(span_key(span), origins);
        Ok(())
    }

    /// Inferred callable copies keep their lexical identity until transitive effects settle.
    pub(super) fn refresh_callable_effects(&mut self) -> Result<(), Diagnostic> {
        let facts: BTreeMap<_, _> =
            self.env
                .iter()
                .filter(|(_, ty)| !ty.signatures().is_empty())
                .map(|(name, ty)| (name.to_string(), ty.signatures().iter().any(|s| s.mutates)))
                .chain(self.anonymous_names.iter().map(|(name, loc)| {
                    (name.clone(), self.checked.anonymous_functions[loc].mutates)
                }))
                .collect();
        let refresh = |ty: &mut Type, origins: &BTreeSet<String>| {
            let mutates = origins.iter().filter_map(|o| facts.get(o)).any(|&m| m);
            for sig in ty.signatures_mut() {
                sig.mutates = mutates;
            }
        };
        for (loc, origin) in &self.callable_origins {
            if let Some(ty) = self.checked.result_types.get_mut(loc) {
                refresh(ty, origin);
            }
        }
        for (loc, origin) in &self.callable_bindings {
            if let Some(ty) = self.checked.binding_types.get_mut(loc) {
                refresh(ty, origin);
            }
        }
        for (loc, generics) in &self.callable_substitutions {
            if let Some(subs) = self.checked.call_types.get_mut(loc) {
                for (generic, origin) in generics {
                    if let Some(ty) = subs.get_mut(generic) {
                        refresh(ty, origin);
                    }
                }
            }
        }
        let exports: Vec<_> = self.binding_scopes[0]
            .iter()
            .filter(|(_, b)| !b.callable.is_empty())
            .map(|(n, b)| (n.clone(), b.callable.clone()))
            .collect();
        for (name, origin) in exports {
            refresh(self.mutate_env(&name, Span::default())?, &origin);
        }
        Ok(())
    }

    pub(super) fn check_function(
        &mut self,
        statement: &Statement,
        signature: &Signature,
        entry_guards: bool,
    ) -> Result<(), Diagnostic> {
        let StatementKind::Function {
            name,
            parameters,
            body,
            ..
        } = &statement.kind
        else {
            unreachable!("function declaration")
        };
        if self.interface.is_some() && signature.capabilities.contains(ebi_core::FnCapability::Sig)
        {
            return self.fail(
                "S141",
                "signals are unavailable in expressions",
                statement.span,
            );
        }
        let prev_fn = self.function.replace(name.clone());
        let prev_caps = self.function_capabilities.replace(signature.capabilities);
        let prev_vars = self.type_vars.clone();
        let prev_ret = self.return_type.clone();
        let checked = (|| {
            for p in parameters {
                if let Some(cap) = capabilities::binding_capability(p.kind) {
                    let msg = if p.kind == BindingKind::Mut {
                        "mutable parameters must be explicitly opted in"
                    } else {
                        "live signal parameters must be explicitly opted in"
                    };
                    self.require_capability(cap, p.name_span, msg)?;
                }
            }
            if signature.result.contains_signal() {
                self.require_capability(
                    ebi_core::FnCapability::Sig,
                    statement.span,
                    "live signal return values must be explicitly opted in",
                )?;
            }
            self.type_vars
                .extend(generic_variables(&signature.generics));
            let mut saw_default = false;
            for p in parameters {
                if let Some(default) = &p.default {
                    saw_default = true;
                    let expected = self.resolve(&p.ty, default.span)?;
                    self.check_and_expect(default, &expected, Some(CastContext::Units))?;
                } else {
                    if saw_default {
                        return self.fail(
                            "S124",
                            "required parameters must precede parameters with defaults",
                            statement.span,
                        );
                    }
                }
            }
            self.return_type = Some((*signature.result).clone());
            // A single-clause signal accepts the complete source schema.
            // Overload guards prove only the sample used to dispatch.
            let returns = self.in_scope(statement.span, |c| {
                for p in &signature.parameters {
                    c.fresh(&p.name, statement.span)?;
                    let ty = if p.kind == BindingKind::Sig && entry_guards {
                        p.ty.clone().signal_schema()
                    } else {
                        p.ty.clone()
                    };
                    c.insert_env(p.name.clone(), ty, statement.span)?;
                    c.bind_kind(&p.name, p.kind);
                }
                c.block(body)
            })?;
            if !(*signature.result == Type::Unit || returns) {
                return self.fail(
                    "S110",
                    format!(
                        "function '{name}' must return {:?} on every path",
                        signature.result
                    ),
                    statement.span,
                );
            }
            Ok(())
        })();
        self.function = prev_fn;
        self.function_capabilities = prev_caps;
        self.type_vars = prev_vars;
        self.return_type = prev_ret;
        checked
    }

    fn check_signal_capture(&self, expr: &Expr) -> Result<(), Diagnostic> {
        if crate::analysis::returns_signal(expr, self) {
            return Ok(());
        }
        try_visit(
            |f| expr.visit(f),
            |node| {
                if matches!(node.kind, ExprKind::Reflect { .. }) || self.call_state_effect(node) {
                    return self.fail("S131", "sig captures must be pure: compute scheduling, mutation, assertions and reflected defaults into a let binding before capturing the result", node.span);
                }
                Ok(())
            },
        )
    }

    pub(super) fn check_signal_purity(&self, statements: &[Statement]) -> Result<(), Diagnostic> {
        fn walk(c: &Checker<'_>, body: &[Statement], live_return: bool) -> Result<(), Diagnostic> {
            for stmt in body {
                try_visit(
                    |f| stmt.visit_own_expressions(f),
                    |expr| match &expr.kind {
                        ExprKind::Function(decl) => walk(c, std::slice::from_ref(decl), false),
                        _ => Ok(()),
                    },
                )?;
                match &stmt.kind {
                    StatementKind::Bind {
                        kind: BindingKind::Sig,
                        value,
                        ..
                    } if !matches!(value.kind, ExprKind::Reflect { .. }) => {
                        c.check_signal_capture(value)?
                    }
                    StatementKind::Return(Some(value)) if live_return => {
                        c.check_signal_capture(value)?;
                    }
                    StatementKind::Function {
                        parameters,
                        name,
                        body,
                        ..
                    } => {
                        for p in parameters.iter().filter(|p| p.kind == BindingKind::Sig) {
                            if let Some(default) = &p.default {
                                c.check_signal_capture(default)?;
                            }
                        }
                        let returns_sig = c
                            .env
                            .get(name.as_str())
                            .map(Arc::as_ref)
                            .or_else(|| {
                                c.anonymous_names
                                    .get(name)
                                    .and_then(|loc| c.checked.result_types.get(loc))
                            })
                            .is_some_and(|ty| {
                                ty.signatures()
                                    .iter()
                                    .any(|s| matches!(s.result.as_ref(), Type::Signal(_)))
                            });
                        walk(c, body, returns_sig)?;
                    }
                    _ => try_visit(
                        |f| stmt.visit_child_blocks(f),
                        |child| walk(c, child, live_return),
                    )?,
                }
            }
            Ok(())
        }
        walk(self, statements, false)?;
        for stmt in statements {
            try_visit(
                |f| stmt.visit_all_expressions(f),
                |expr| {
                    let ExprKind::Call { callee, args, .. } = &expr.kind else {
                        return Ok(());
                    };
                    let Some(sig) = crate::analysis::lookup(callee, self)
                        .and_then(|ty| ty.signatures().first())
                    else {
                        return Ok(());
                    };
                    let mut positional = 0;
                    for (label, value) in self.checked.call_arguments(expr.span, args) {
                        let param = match label {
                            Some(label) => sig.parameters.iter().find(|p| &p.name == label),
                            None => {
                                let p = sig.parameters.get(positional);
                                positional += 1;
                                p
                            }
                        };
                        if param.is_some_and(|p| p.kind == BindingKind::Sig) {
                            self.check_signal_capture(value)?;
                        }
                    }
                    Ok(())
                },
            )?;
        }
        Ok(())
    }
}
