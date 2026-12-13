//! Function effects are explicit contracts, checked at their source operations and calls.
use super::*;
use ebi_core::{FnCapabilities, FnCapability};

pub(super) fn binding_capability(kind: BindingKind) -> Option<FnCapability> {
    match kind {
        BindingKind::Mut => Some(FnCapability::Mut),
        BindingKind::Sig => Some(FnCapability::Sig),
        BindingKind::Let => None,
    }
}

pub(super) fn signature_capabilities(ty: &Type) -> FnCapabilities {
    ty.signatures()
        .iter()
        .fold(FnCapabilities::default(), |acc, s| {
            acc.union(s.capabilities)
        })
}

impl Checker<'_> {
    pub(super) fn require_capabilities(
        &self,
        required: FnCapabilities,
        span: Span,
        reason: &str,
    ) -> Result<(), Diagnostic> {
        let Some(allowed) = self.function_capabilities else {
            return Ok(());
        };
        if allowed.allows(required) {
            return Ok(());
        }
        let caps = allowed.union(required);
        let name = self
            .function
            .as_deref()
            .expect("active function capability contract");
        let (label, decl) = if name.starts_with("$fn") {
            ("anonymous function".to_owned(), format!("fn<{caps}> (...)"))
        } else {
            (format!("function '{name}'"), format!("fn<{caps}> {name}"))
        };
        return Err(self.error("S133", format!("{label} requires capabilities <{caps}>: {reason}; declare {decl} or move this operation to a capable caller"), span));
    }
    pub(super) fn require_capability(
        &self,
        capability: FnCapability,
        span: Span,
        reason: &str,
    ) -> Result<(), Diagnostic> {
        let mut required = FnCapabilities::default();
        required.insert(capability);
        self.require_capabilities(required, span, reason)
    }
    pub(super) fn resolve_parameters<'p>(
        &self,
        parameters: impl IntoIterator<Item = (BindingKind, &'p str, &'p TypeExpr, Span)>,
        variables: &BTreeMap<String, Type>,
        depth: usize,
        check_shadowing: bool,
        default_span: Span,
    ) -> Result<Vec<ebi_core::FunctionParameter>, Diagnostic> {
        let mut seen = BTreeSet::new();
        parameters
            .into_iter()
            .map(|(kind, name, ty, name_span)| {
                if check_shadowing {
                    self.fresh(name, default_span)?;
                } else {
                    if prelude::protected(name) { return Err(self.error("S101", format!("'{name}' is protected and cannot be a function parameter"), default_span)); }
                }
                if !seen.insert(name) { return Err(self.error("S103", format!("duplicate parameter '{name}'"), default_span)); }
                let ty = self.resolve_in(ty, variables, depth, default_span)?;
                if ty.contains_signal() { return Err(self.error("S106", "write sig before the parameter name, for example fn f(sig value:Number), rather than using sig in its value type", name_span)); }
                Ok(ebi_core::FunctionParameter {
                    name: name.to_owned(),
                    ty,
                    kind,
                })
            })
            .collect()
    }
    pub(super) fn resolve_callable_type(
        &self,
        capabilities: FnCapabilities,
        parameters: &[(BindingKind, String, TypeExpr)],
        result: &TypeExpr,
        variables: &BTreeMap<String, Type>,
        depth: usize,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        let parameters = self.resolve_parameters(
            parameters.iter().map(|(k, n, t)| (*k, n.as_str(), t, span)),
            variables,
            depth + 1,
            false,
            span,
        )?;
        let result = self.resolve_in(result, variables, depth + 1, span)?;
        let mut required = FnCapabilities::default();
        for cap in parameters
            .iter()
            .filter_map(|p| binding_capability(p.kind))
            .chain(result.contains_signal().then_some(FnCapability::Sig))
        {
            required.insert(cap);
        }
        let needed = capabilities.union(required);
        if !capabilities.allows(required) {
            return Err(self.error("S133", format!("function type requires capabilities <{needed}>; write fn<{needed}>(...) with explicit permissions for its mutable/signal interface"), span));
        }
        Ok(Type::Function(Signature {
            capabilities,
            generics: vec![],
            parameters,
            result: Box::new(result),
            default_count: 0,
            mutates: capabilities.contains(FnCapability::Mut),
        }))
    }
    pub(super) fn check_name_capture(&self, name: &str, span: Span) -> Result<(), Diagnostic> {
        let Some(function) = &self.function else {
            return Ok(());
        };
        if self.lookup_binding(name).is_some_and(|binding| {
            binding.function.as_ref() != Some(function)
                && (binding.kind != BindingKind::Let
                    || matches!(self.env.get(name).map(Arc::as_ref), Some(Type::Signal(_))))
        }) {
            self.require_capability(
                FnCapability::Ref,
                span,
                &format!("reading outer mutable or signal binding '{name}' is an external read"),
            )?;
        }
        Ok(())
    }
    pub(super) fn call_effects(
        &self,
        expr: &Expr,
    ) -> Option<(Option<&'static str>, FnCapabilities, bool)> {
        if self.checked.partial_calls.contains(&span_key(expr.span)) {
            return None;
        }
        let ExprKind::Call { callee, args, .. } = &expr.kind else {
            return None;
        };
        let args = self.checked.call_arguments(expr.span, args);
        let name_mutates = matches!(&callee.kind, ExprKind::Name(n) if self.mutations.contains(n));
        if let Some(call) = crate::timing::builtin_call(callee, args, &self.checked.native_methods)
        {
            let mut caps = call.capabilities(self);
            let mut mutates = name_mutates;
            if let Some(cb) = crate::list_functions::callback_type(&call, self) {
                caps = caps.union(signature_capabilities(cb));
                mutates |= cb.signatures().iter().any(|s| s.mutates);
            }
            Some((Some(call.builtin.name), caps, mutates))
        } else if let Some(ty) = crate::analysis::lookup(callee, self) {
            Some((
                None,
                signature_capabilities(ty),
                name_mutates || ty.signatures().iter().any(|s| s.mutates),
            ))
        } else {
            name_mutates.then_some((None, FnCapabilities::default(), true))
        }
    }
    pub(super) fn check_call_capabilities(&self, expr: &Expr) -> Result<(), Diagnostic> {
        if self.function_capabilities.is_none() {
            return Ok(());
        }
        let Some((builtin, required, _)) = self.call_effects(expr) else {
            return Ok(());
        };
        let reason = match builtin {
            Some(name) => format!("calling '{name}' uses its declared effect contract"),
            None => "a pure function cannot call an impure function; callee capabilities must be allowed by its caller".into(),
        };
        self.require_capabilities(required, expr.span, &reason)
    }
}
