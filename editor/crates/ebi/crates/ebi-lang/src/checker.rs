mod capabilities;
mod clauses;
mod dataframe;
mod environment;
mod functions;
mod list_functions;
mod lists;
mod markup;
mod native;
mod templates;
use crate::{ast::*, prelude};
use clauses::{generic_variable, generic_variables, infer};
use ebi_core::math::cast::{CastContext, coerce_type};
use ebi_core::{Diagnostic, GenericParameter, Number, Signature, Span, Type, TypeBound, Unit};
pub(crate) use environment::{Environment, TypeScope};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Alias {
    pub parameters: Vec<GenericParameter<Type, TypeBound>>,
    pub body: TypeExpr,
}
/// Resolved once from the checked receiver, shared by runtime and editor tooling.
#[derive(Clone, Debug, serde::Serialize)]
pub struct NativeMethod {
    pub name: String,
    pub materializes: bool,
}
#[derive(Clone, Debug, serde::Serialize)]
pub(crate) enum ExpressionContext {
    Template,
    RenderTemplate,
    Coerce(Type, CastContext),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub(crate) enum ModuleMode {
    Import,
    #[default]
    Scene,
    Result,
    Repl,
}

impl ModuleMode {
    pub(crate) fn captures_result(self) -> bool {
        matches!(self, Self::Result | Self::Repl)
    }
}

#[derive(Clone, Debug, Default, serde::Serialize)]
pub struct Checked {
    /// Statement start -> index in the named export's canonical signatures.
    pub function_clauses: BTreeMap<usize, usize>,
    pub anonymous_functions: BTreeMap<(usize, usize), Signature>,
    pub exports: BTreeMap<String, Type>,
    pub dynamic_exports: BTreeSet<String>,
    pub schemas: BTreeMap<String, Type>,
    pub result_types: BTreeMap<(usize, usize), Type>,
    pub(crate) expression_contexts: BTreeMap<(usize, usize), ExpressionContext>,
    pub native_methods: BTreeMap<(usize, usize), NativeMethod>,
    pub(crate) partial_calls: BTreeSet<(usize, usize)>,
    pub(crate) markup_arguments: BTreeMap<(usize, usize), CallArguments>,
    pub call_types: BTreeMap<(usize, usize), BTreeMap<String, Type>>,
    pub reflected: BTreeMap<usize, Arc<ebi_core::reflection::Declaration>>,
    pub binding_types: BTreeMap<usize, Type>,
    /// Present when entry execution can collect or return an Animation value.
    pub output_type: Option<Type>,
    pub(crate) mode: ModuleMode,
    pub(crate) result_expression: Option<usize>,
}

impl Checked {
    pub(crate) fn is_result_expression(&self, statement: &Statement) -> bool {
        self.result_expression == Some(statement.span.start)
    }

    pub(crate) fn call_arguments<'a>(
        &'a self,
        span: Span,
        original: &'a [(Option<String>, Expr)],
    ) -> &'a [(Option<String>, Expr)] {
        markup::arguments(&self.markup_arguments, span, original)
    }
}

pub(crate) use crate::ast::span_key;
pub(super) fn strip_signal(ty: &Type) -> &Type {
    match ty {
        Type::Signal(inner) => inner,
        other => other,
    }
}
pub(super) fn join_types<'a>(types: impl IntoIterator<Item = &'a Type>) -> String {
    types
        .into_iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}
pub(super) fn try_visit<T>(
    visit: impl FnOnce(&mut dyn FnMut(T)),
    mut f: impl FnMut(T) -> Result<(), Diagnostic>,
) -> Result<(), Diagnostic> {
    let mut err = None;
    visit(&mut |item| {
        if err.is_none()
            && let Err(e) = f(item)
        {
            err = Some(e);
        }
    });
    err.map_or(Ok(()), Err)
}

pub(crate) fn check(
    source: &str,
    module: &Module,
    imports: &BTreeMap<String, Arc<Checked>>,
    mode: ModuleMode,
    type_budget: &std::cell::Cell<usize>,
    limits: &crate::Limits,
) -> Result<Checked, Diagnostic> {
    check_module(source, module, imports, mode, type_budget, limits, None)
}

pub(crate) fn check_expression(
    source: &str,
    module: &Module,
    type_budget: &std::cell::Cell<usize>,
    limits: &crate::Limits,
    interface: &crate::expression::Interface,
) -> Result<Checked, Diagnostic> {
    check_module(
        source,
        module,
        &BTreeMap::new(),
        ModuleMode::Result,
        type_budget,
        limits,
        Some(interface),
    )
}

fn pure_constructor_type(parameters: Vec<(String, Type)>, result: Type) -> Type {
    Type::Function(Signature {
        capabilities: Default::default(),
        mutates: false,
        generics: vec![],
        default_count: 0,
        parameters: parameters
            .into_iter()
            .map(|(name, ty)| ebi_core::FunctionParameter {
                name,
                ty,
                kind: BindingKind::Let,
            })
            .collect(),
        result: Box::new(result),
    })
}

fn check_module(
    source: &str,
    module: &Module,
    imports: &BTreeMap<String, Arc<Checked>>,
    mode: ModuleMode,
    type_budget: &std::cell::Cell<usize>,
    limits: &crate::Limits,
    interface: Option<&crate::expression::Interface>,
) -> Result<Checked, Diagnostic> {
    let result_expression = module
        .statements
        .last()
        .filter(|s| mode.captures_result() && matches!(s.kind, StatementKind::Expr(_)))
        .map(|s| s.span.start);
    let mut checker = Checker {
        source,
        interface,
        type_budget,
        checked: Checked {
            mode,
            result_expression,
            ..Default::default()
        },
        env: Environment::new(),
        type_vars: BTreeMap::new(),
        return_type: interface.map(|i| i.result.clone()),
        aliases: BTreeMap::new(),
        reflection_names: crate::reflection::identities(source, module)?,
        anonymous_names: BTreeMap::new(),
        callable_origins: BTreeMap::new(),
        callable_bindings: BTreeMap::new(),
        callable_substitutions: BTreeMap::new(),
        binding_scopes: vec![BTreeMap::new()],
        mutations: BTreeSet::new(),
        function: None,
        function_capabilities: None,
        external_reads: BTreeSet::new(),
        calls: BTreeMap::new(),
        collects_output: false,
    };
    if let Some(interface) = interface {
        for (name, ty) in &interface.inputs {
            checker.check_expression_type(ty, Span::default())?;
            checker.bind_kind(name, BindingKind::Let);
            checker.insert_env(name.clone(), ty.clone(), Span::default())?;
        }
        checker.check_expression_type(&interface.result, Span::default())?;
    }
    // Type declarations are resolved in declaration order; recursive types are deliberately rejected.
    for statement in &module.statements {
        match &statement.kind {
            StatementKind::Alias { name, generics, ty } => {
                checker.fresh(name, statement.span)?;
                let resolved = checker.generic_parameters(generics, statement.span)?;
                let parameters = generic_variables(&resolved);
                let resolved_type = if generics.is_empty() {
                    Some(checker.resolve_in(ty, &parameters, 0, statement.span)?)
                } else {
                    checker.resolve_type(ty, &parameters, 0, statement.span, true)?;
                    None
                };
                checker.aliases.insert(
                    name.clone(),
                    Alias {
                        parameters: resolved,
                        body: ty.clone(),
                    },
                );
                if let Some(ty) = resolved_type {
                    checker.checked.schemas.insert(name.clone(), ty);
                }
            }
            StatementKind::Enum { name, variants } => {
                checker.fresh(name, statement.span)?;
                let mut out = BTreeMap::new();
                for (tag, fields) in variants {
                    if out.contains_key(tag) {
                        return Err(checker.error(
                            "S103",
                            format!("duplicate enum variant '{tag}'"),
                            statement.span,
                        ));
                    }
                    let fields = fields
                        .iter()
                        .map(|v| checker.resolve(v, statement.span))
                        .collect::<Result<Vec<_>, _>>()?;
                    out.insert(tag.clone(), fields);
                }
                if out.is_empty() {
                    return Err(checker.error("S103", "enum must have a variant", statement.span));
                }
                let ty = Type::Enum {
                    name: format!("{source}::{name}"),
                    variants: out.clone(),
                };
                let schema = checker.copy_type(&ty, statement.span)?;
                checker.checked.schemas.insert(name.clone(), schema);
                let mut namespace = BTreeMap::new();
                for (tag, fields) in out {
                    let result = checker.copy_type(&ty, statement.span)?;
                    let field = if fields.is_empty() {
                        result
                    } else {
                        pure_constructor_type(
                            fields
                                .into_iter()
                                .enumerate()
                                .map(|(i, t)| (format!("value{i}"), t))
                                .collect(),
                            result,
                        )
                    };
                    namespace.insert(tag, field);
                }
                checker.insert_env(name.clone(), Type::Record(namespace), statement.span)?;
            }
            StatementKind::Import { path, alias } => {
                checker.fresh(alias, statement.span)?;
                let imported = imports.get(path).ok_or_else(|| {
                    checker.error(
                        "S104",
                        format!("module '{path}' was not loaded"),
                        statement.span,
                    )
                })?;
                imported
                    .charge_import_interface(type_budget, alias)
                    .map_err(checker.err("S105", statement.span))?;
                for (name, ty) in &imported.schemas {
                    checker
                        .checked
                        .schemas
                        .insert(format!("{alias}.{name}"), ty.clone());
                }
                for name in &imported.dynamic_exports {
                    let name = format!("{alias}.{name}");
                    checker.environment_bytes(
                        name.len() + std::mem::size_of::<String>(),
                        statement.span,
                    )?;
                    checker.external_reads.insert(name);
                }
                checker.insert_env(
                    alias.clone(),
                    Type::Record(imported.exports.clone()),
                    statement.span,
                )?;
            }
            _ => {}
        }
    }
    let constructors: Vec<_> = checker
        .aliases
        .iter()
        .filter(|(_, alias)| alias.parameters.is_empty())
        .filter_map(|(name, _)| {
            let ty = checker.checked.schemas[name].clone();
            if let Type::Record(fields) = &ty {
                Some((
                    name.clone(),
                    pure_constructor_type(
                        fields.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
                        ty,
                    ),
                ))
            } else {
                None
            }
        })
        .collect();
    for (name, ctor) in constructors {
        checker.insert_env(name, ctor, Span::default())?;
    }
    let function_clauses = checker.declare_clauses(&module.statements)?;
    let mut entry_returns = false;
    for statement in &module.statements {
        match &statement.kind {
            StatementKind::Alias { .. }
            | StatementKind::Enum { .. }
            | StatementKind::Import { .. } => {}
            StatementKind::Function { name, .. } => {
                let sigs = checker.env[name.as_str()].signatures();
                let sig = sigs[function_clauses[&statement.span.start]].clone();
                let overloaded = sigs.len() > 1;
                checker.check_function(statement, &sig, overloaded)?;
            }
            _ => {
                if mode == ModuleMode::Result && entry_returns {
                    return Err(checker.error(
                        "S112",
                        "unreachable statement after return",
                        statement.span,
                    ));
                }
                entry_returns |= checker.block(std::slice::from_ref(statement))?;
            }
        }
    }
    if interface.is_some() && !entry_returns {
        return Err(checker.error(
            "S110",
            "expression must return a value on every path",
            module.statements.last().map_or(Span::default(), |s| s.span),
        ));
    }
    // Reject all direct/indirect recursion and propagate scheduling effects.
    fn acyclic(
        name: &str,
        calls: &BTreeMap<String, BTreeSet<String>>,
        active: &mut BTreeSet<String>,
        done: &mut BTreeSet<String>,
        depth: usize,
        limit: usize,
    ) -> bool {
        if depth > limit {
            return false;
        }
        if done.contains(name) {
            return true;
        }
        if !active.insert(name.into()) {
            return false;
        }
        let ok = calls.get(name).is_none_or(|next| {
            next.iter()
                .all(|v| acyclic(v, calls, active, done, depth + 1, limit))
        });
        active.remove(name);
        if ok {
            done.insert(name.into());
        }
        ok
    }
    let mut done = BTreeSet::new();
    for name in checker.calls.keys() {
        if !acyclic(
            name,
            &checker.calls,
            &mut BTreeSet::new(),
            &mut done,
            0,
            limits.max_call_depth,
        ) {
            return Err(checker.error("S111", format!("recursive or excessively deep call chain involving '{name}'; use bounded for/repeat"), Span::default()));
        }
    }
    loop {
        let before = checker.mutations.len();
        for (name, calls) in &checker.calls {
            if calls.iter().any(|v| checker.mutations.contains(v)) {
                checker.mutations.insert(name.clone());
            }
        }
        if before == checker.mutations.len() {
            break;
        }
    }
    for name in checker.mutations.clone() {
        if let Some(loc) = checker.anonymous_names.get(&name) {
            checker
                .checked
                .anonymous_functions
                .get_mut(loc)
                .expect("checked anonymous function")
                .mutates = true;
        } else if checker.env.contains_key(name.as_str()) {
            for sig in checker.mutate_env(&name, Span::default())?.signatures_mut() {
                sig.mutates = true;
            }
        }
    }
    checker.refresh_callable_effects()?;
    for statement in &module.statements {
        try_visit(
            |f| statement.visit_expressions(f),
            |expr| {
                if let ExprKind::Reflect { value, .. } = &expr.kind {
                    checker.reject_state_effects(
                        |f| value.visit(f),
                        "S113",
                        "a reflected default must not mutate captured cells, change scene configuration, or register visual assertions; compute its default with pure value-building functions",
                    )?;
                }
                Ok(())
            },
        )?;
    }
    checker.check_signal_purity(&module.statements)?;
    if mode == ModuleMode::Import {
        for statement in &module.statements {
            checker.reject_state_effects(
                |f| statement.visit_expressions(f),
                "S115",
                "imported modules cannot mutate external state or register visual assertions during initialization; export a helper and call it from the entry script instead",
            )?;
        }
    }
    for (&loc, sig) in &checker.checked.anonymous_functions {
        checker
            .checked
            .result_types
            .insert(loc, Type::Function(sig.clone()));
    }
    checker.checked.dynamic_exports = checker
        .external_reads
        .iter()
        .cloned()
        .chain(
            checker.binding_scopes[0]
                .iter()
                .filter(|(name, b)| {
                    b.kind != BindingKind::Let
                        || checker
                            .env
                            .get(name.as_str())
                            .is_some_and(|ty| ty.contains_signal())
                })
                .map(|(name, _)| name.clone()),
        )
        .collect();
    checker.checked.output_type = interface
        .map(|i| i.result.clone())
        .or_else(|| (entry_returns || checker.collects_output).then_some(Type::Animation));
    checker.checked.function_clauses = function_clauses;
    checker.checked.exports = checker
        .env
        .into_iter()
        .map(|(name, ty)| (name.to_string(), Arc::unwrap_or_clone(ty)))
        .collect();
    Ok(checker.checked)
}

#[derive(Clone)]
struct BindingInfo {
    kind: BindingKind,
    function: Option<String>,
    callable: BTreeSet<String>,
}
struct Checker<'a> {
    source: &'a str,
    interface: Option<&'a crate::expression::Interface>,
    type_budget: &'a std::cell::Cell<usize>,
    checked: Checked,
    env: Environment,
    type_vars: BTreeMap<String, Type>,
    return_type: Option<Type>,
    aliases: BTreeMap<String, Alias>,
    reflection_names: BTreeMap<usize, String>,
    anonymous_names: BTreeMap<String, (usize, usize)>,
    callable_origins: BTreeMap<(usize, usize), BTreeSet<String>>,
    callable_bindings: BTreeMap<usize, BTreeSet<String>>,
    callable_substitutions: BTreeMap<(usize, usize), BTreeMap<String, BTreeSet<String>>>,
    binding_scopes: Vec<BTreeMap<String, BindingInfo>>,
    mutations: BTreeSet<String>,
    function: Option<String>,
    function_capabilities: Option<ebi_core::FnCapabilities>,
    external_reads: BTreeSet<String>,
    calls: BTreeMap<String, BTreeSet<String>>,
    collects_output: bool,
}

fn is_numeric_range(name: &str, args: &[TypeExpr]) -> bool {
    name != "List"
        && args
            .iter()
            .any(|arg| matches!(arg.argument().1, TypeExpr::NumericArgument(_)))
}
fn prelude_type_def(name: &str) -> Option<&'static prelude::TypeDefinition> {
    prelude::types().get(name).map(|d| &d.definition)
}
pub(super) fn param_index(builtin: &prelude::Builtin, name: &str) -> Option<usize> {
    builtin.parameters.iter().position(|p| p.name == name)
}

impl<'a> Checker<'a> {
    fn error(&self, code: &str, message: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic::new(code, message, self.source, span)
    }
    pub(super) fn fail<T>(
        &self,
        code: &str,
        message: impl Into<String>,
        span: Span,
    ) -> Result<T, Diagnostic> {
        Err(self.error(code, message, span))
    }
    pub(super) fn err<M: Into<String>>(
        &self,
        code: &'static str,
        span: Span,
    ) -> impl FnOnce(M) -> Diagnostic + '_ {
        move |msg| self.error(code, msg, span)
    }
    pub(super) fn union_types(
        &self,
        types: impl IntoIterator<Item = Type>,
        code: &'static str,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        Type::union(types).map_err(self.err(code, span))
    }
    pub(super) fn record_result(&mut self, span: Span, ty: &Type) -> Result<(), Diagnostic> {
        let copied = self.copy_type(ty, span)?;
        self.checked.result_types.insert(span_key(span), copied);
        Ok(())
    }
    fn charge_type_bytes(&self, bytes: usize, message: &str, span: Span) -> Result<(), Diagnostic> {
        self.type_budget.set(
            self.type_budget
                .get()
                .checked_sub(bytes)
                .ok_or_else(|| self.error("S105", message, span))?,
        );
        Ok(())
    }
    pub(super) fn lookup_binding(&self, name: &str) -> Option<&BindingInfo> {
        self.binding_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(name))
    }
    pub(super) fn builtin(&self, name: &str) -> Option<&'a prelude::Builtin> {
        self.interface
            .and_then(|i| i.functions.get(name))
            .or_else(|| prelude::builtin(name))
    }
    fn check_expression_type(&self, ty: &Type, span: Span) -> Result<(), Diagnostic> {
        if self.interface.is_some() && !crate::expression::allows_type(ty) {
            return self.fail("S141", format!("{ty} is unavailable in expressions"), span);
        }
        Ok(())
    }
    pub(super) fn call_state_effect(&self, expr: &Expr) -> bool {
        self.call_effects(expr)
            .is_some_and(|(builtin, caps, mutates)| {
                mutates || builtin.is_some() && caps.contains(ebi_core::FnCapability::Mut)
            })
    }
    fn reaches_mutation(&self, root: &str) -> bool {
        let mut pending = vec![root];
        let mut seen = BTreeSet::new();
        while let Some(current) = pending.pop() {
            if self.mutations.contains(current) {
                return true;
            }
            if seen.insert(current)
                && let Some(calls) = self.calls.get(current)
            {
                pending.extend(calls.iter().map(String::as_str));
            }
        }
        false
    }
    pub(super) fn bind_kind(&mut self, name: &str, kind: BindingKind) {
        self.binding_scopes
            .last_mut()
            .expect("binding scope")
            .insert(
                name.into(),
                BindingInfo {
                    kind,
                    function: self.function.clone(),
                    callable: BTreeSet::new(),
                },
            );
    }
    fn writable(&mut self, name: &str, span: Span) -> Result<Type, Diagnostic> {
        if prelude::protected(name) {
            return self.fail(
                "S101",
                format!("'{name}' is a protected Ebi name and cannot be assigned"),
                span,
            );
        }
        let ty = self.env.get(name).cloned().ok_or_else(|| {
            self.error(
                "S120",
                format!("cannot assign unknown binding '{name}'; declare it first with mut {name} = value"),
                span,
            )
        })?;
        let binding = self.lookup_binding(name).cloned();
        match binding.as_ref().map(|b| b.kind) {
            Some(BindingKind::Mut) => {}
            Some(BindingKind::Sig) => return self.fail("S130", format!("signal '{name}' is read-only; assign one of its mut dependencies instead"), span),
            _ => return self.fail("S130", format!("binding '{name}' is immutable; declare it with mut {name} = value if it needs reassignment. let bindings and function parameters are snapshots."), span),
        }
        if let Some(function) = &self.function
            && binding.is_some_and(|b| b.function.as_ref() != Some(function))
        {
            self.require_capability(
                ebi_core::FnCapability::Mut,
                span,
                &format!("assigning outer mutable binding '{name}' changes external state"),
            )?;
            self.mutations.insert(function.clone());
        }
        self.copy_type(&ty, span)
    }
    pub(super) fn fresh(&self, name: &str, span: Span) -> Result<(), Diagnostic> {
        if prelude::protected(name)
            || self
                .interface
                .is_some_and(|i| i.functions.contains_key(name))
        {
            return self.fail(
                "S101",
                format!(
                    "'{name}' is a protected Ebi name and cannot be redefined, including in parameters. Choose a different name, for example '{}_value'.",
                    name.to_ascii_lowercase()
                ),
                span,
            );
        }
        if self.env.contains_key(name)
            || self.aliases.contains_key(name)
            || self.checked.schemas.contains_key(name)
        {
            return self.fail(
                "S102",
                format!("'{name}' is already defined; shadowing is forbidden. Choose a distinct binding name."),
                span,
            );
        }
        Ok(())
    }
    pub(super) fn check_constraint(
        &self,
        name: &str,
        bound: &TypeBound,
        actual: &Type,
        span: Span,
        label: &str,
    ) -> Result<(), Diagnostic> {
        if !bound.accepts(actual) {
            return self.fail(
                "S106",
                format!("{label} {actual} does not satisfy constraint {bound:?} for '{name}'"),
                span,
            );
        }
        Ok(())
    }
    fn generic_parameters(
        &self,
        parameters: &[GenericParameter<TypeExpr>],
        span: Span,
    ) -> Result<Vec<GenericParameter<Type, TypeBound>>, Diagnostic> {
        let mut seen = BTreeSet::new();
        let mut variables = BTreeMap::new();
        let mut out = vec![];
        let mut default_seen = false;
        for parameter in parameters {
            self.fresh(&parameter.name, span)?;
            if !seen.insert(&parameter.name) {
                return self.fail(
                    "S103",
                    format!("duplicate type parameter '{}'", parameter.name),
                    span,
                );
            }
            let constraint = parameter
                .constraint
                .as_ref()
                .map(|expr| {
                    if let TypeExpr::Named(name, args) = expr
                        && let Some(prelude::TypeDefinition::Bound(bound)) = prelude_type_def(name)
                    {
                        if !args.is_empty() {
                            return self.fail("S105", "constraints take no type arguments", span);
                        }
                        return Ok(bound.clone());
                    }
                    self.resolve_in(expr, &variables, 0, span)
                        .map(|ty| TypeBound::Type(Box::new(ty)))
                })
                .transpose()?;
            let default = parameter
                .default
                .as_ref()
                .map(|ty| self.resolve_in(ty, &variables, 0, span))
                .transpose()?;
            if default_seen && default.is_none() {
                return self.fail(
                    "S123",
                    "generic parameters without defaults must precede parameters with defaults",
                    span,
                );
            }
            default_seen |= default.is_some();
            if let (Some(bound), Some(ty)) = (&constraint, &default) {
                self.check_constraint(&parameter.name, bound, ty, span, "default type")?;
            }
            let parameter = GenericParameter {
                name: parameter.name.clone(),
                constraint,
                default,
            };
            variables.insert(parameter.name.clone(), generic_variable(&parameter));
            out.push(parameter);
        }
        Ok(out)
    }
    pub(super) fn resolve(&self, expr: &TypeExpr, span: Span) -> Result<Type, Diagnostic> {
        self.resolve_in(expr, &self.type_vars, 0, span)
    }
    pub(super) fn resolve_in(
        &self,
        expr: &TypeExpr,
        variables: &BTreeMap<String, Type>,
        depth: usize,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        Ok(self
            .resolve_type(expr, variables, depth, span, false)?
            .expect("concrete type resolution"))
    }
    // Unified type resolver and generic-alias template validator. When `template`
    // is true, returns Ok(None) for subtrees depending on generic type variables.
    fn resolve_type(
        &self,
        expr: &TypeExpr,
        variables: &BTreeMap<String, Type>,
        depth: usize,
        span: Span,
        template: bool,
    ) -> Result<Option<Type>, Diagnostic> {
        if depth > 64 {
            return self.fail("S105", "type expansion limit exceeded", span);
        }
        self.charge_type_bytes(
            std::mem::size_of::<Type>(),
            "resolved type budget exceeded",
            span,
        )?;
        let ty = match expr {
            TypeExpr::NumericArgument(_) | TypeExpr::NamedArgument(..) => {
                return self.fail("S105", "expected a type, found a type argument", span);
            }
            TypeExpr::Refined(inner, op, bound) => {
                let Some(base) = self.resolve_type(inner, variables, depth + 1, span, template)?
                else {
                    return Ok(None);
                };
                let domain = base.numeric_domain().ok_or_else(|| {
                    self.error(
                        "S106",
                        format!(
                            "numeric refinement requires a concrete numeric type, found {base}"
                        ),
                        span,
                    )
                })?;
                domain
                    .constrained(op, *bound)
                    .map(Type::RefinedNumeric)
                    .map_err(self.err("S106", span))?
            }
            TypeExpr::StringLiteral(value) => {
                self.charge_type_bytes(value.len(), "resolved type budget exceeded", span)?;
                Type::StringLiteral(value.clone().into())
            }
            TypeExpr::Signal(inner) => {
                let Some(inner) = self.resolve_type(inner, variables, depth + 1, span, template)?
                else {
                    return Ok(None);
                };
                Type::signal(inner)
            }
            TypeExpr::Intersection(values) | TypeExpr::Union(values) => {
                let Some(resolved) =
                    self.resolve_all(values, variables, depth + 1, span, template)?
                else {
                    return Ok(None);
                };
                if matches!(expr, TypeExpr::Union(_)) {
                    self.union_types(resolved, "S105", span)?
                } else {
                    let mut iter = resolved.into_iter();
                    let first = iter.next().ok_or_else(|| {
                        self.error("S105", "record composition needs at least one type", span)
                    })?;
                    iter.try_fold(first, |acc, right| {
                        crate::type_algebra::intersection(acc, right, self.type_budget)
                            .map_err(self.err("S105", span))
                    })?
                }
            }
            TypeExpr::Difference(left, right) => {
                let l = self.resolve_type(left, variables, depth + 1, span, template)?;
                let r = self.resolve_type(right, variables, depth + 1, span, template)?;
                let (Some(left), Some(right)) = (l, r) else {
                    return Ok(None);
                };
                crate::type_algebra::difference(left, right, self.type_budget)
                    .map_err(self.err("S105", span))?
            }
            TypeExpr::Function(caps, params, result) => {
                if template
                    && self
                        .resolve_all(
                            params
                                .iter()
                                .map(|(_, _, ty)| ty)
                                .chain(std::iter::once(result.as_ref())),
                            variables,
                            depth + 1,
                            span,
                            true,
                        )?
                        .is_none()
                {
                    return Ok(None);
                }
                self.resolve_callable_type(*caps, params, result, variables, depth, span)?
            }
            TypeExpr::Record(fields) => {
                let mut out = BTreeMap::new();
                let mut seen = BTreeSet::new();
                let mut dependent = false;
                for (name, ty) in fields {
                    self.unique_field(!seen.insert(name), name, span)?;
                    match self.resolve_type(ty, variables, depth + 1, span, template)? {
                        Some(ty) => {
                            out.insert(name.clone(), ty);
                        }
                        None => dependent = true,
                    }
                }
                if dependent {
                    return Ok(None);
                }
                Type::Record(out)
            }
            TypeExpr::Named(name, args) => {
                if is_numeric_range(name, args) {
                    let slots = crate::ast::type_argument_slots(args, &["min", "max", "step"])
                        .map_err(self.err("S105", span))?;
                    let Some(base) = self.resolve_type(
                        &TypeExpr::Named(name.clone(), vec![]),
                        variables,
                        depth + 1,
                        span,
                        template,
                    )?
                    else {
                        return Ok(None);
                    };
                    let domain = base.numeric_domain().ok_or_else(|| {
                        self.error(
                            "S106",
                            format!("numeric range requires a concrete numeric type, found {base}"),
                            span,
                        )
                    })?;
                    let [min, max, step] = slots.as_slice() else {
                        unreachable!("three numeric parameters")
                    };
                    let bound = |arg: Option<&TypeExpr>| match arg {
                        Some(TypeExpr::NumericArgument(n)) => Ok(Some(*n)),
                        Some(_) => Err(self.error(
                            "S106",
                            "numeric range arguments require fixed numeric literals",
                            span,
                        )),
                        None => Ok(None),
                    };
                    domain
                        .with_range([bound(*min)?, bound(*max)?, bound(*step)?])
                        .map(Type::RefinedNumeric)
                        .map_err(self.err("S106", span))?
                } else if matches!(prelude_type_def(name), Some(prelude::TypeDefinition::List)) {
                    let (inner, length) = self.list_type_arguments(args, span)?;
                    let Some(inner) =
                        self.resolve_type(inner, variables, depth + 1, span, template)?
                    else {
                        return Ok(None);
                    };
                    Type::List(Box::new(inner), length)
                } else if let Some(ty) = variables.get(name) {
                    self.ensure_no_type_args(name, args, span)?;
                    if template {
                        return Ok(None);
                    }
                    self.copy_type(ty, span)?
                } else if template {
                    if !(prelude_type_def(name).is_some()
                        || self.aliases.contains_key(name)
                        || self.checked.schemas.contains_key(name))
                    {
                        return self.fail("S105", format!("unknown type '{name}'"), span);
                    }
                    if self
                        .resolve_all(
                            args.iter()
                                .map(|arg| arg.argument().1)
                                .filter(|arg| !matches!(arg, TypeExpr::NumericArgument(_))),
                            variables,
                            depth + 1,
                            span,
                            true,
                        )?
                        .is_none()
                    {
                        return Ok(None);
                    }
                    return self.resolve_type(expr, variables, depth, span, false);
                } else if let Some(ty) = self.checked.schemas.get(name) {
                    self.ensure_no_type_args(name, args, span)?;
                    self.copy_type(ty, span)?
                } else if let Some(def) = prelude_type_def(name) {
                    let resolved_args = if matches!(def, prelude::TypeDefinition::Container(_)) {
                        crate::ast::type_argument_slots(args, &["T"])
                            .map_err(self.err("S105", span))?
                            .into_iter()
                            .flatten()
                            .map(|arg| self.resolve_in(arg, variables, depth + 1, span))
                            .collect::<Result<Vec<_>, _>>()?
                    } else {
                        self.ensure_no_type_args(name, args, span)?;
                        vec![]
                    };
                    def.instantiate(resolved_args)
                        .map_err(|e| self.error("S105", format!("type '{name}' {e}"), span))?
                } else if let Some(alias) = self.aliases.get(name) {
                    let names: Vec<_> = alias.parameters.iter().map(|p| p.name.as_str()).collect();
                    let slots = crate::ast::type_argument_slots(args, &names)
                        .map_err(self.err("S105", span))?;
                    let mut vars = variables.clone();
                    for (param, arg) in alias.parameters.iter().zip(slots) {
                        let actual = if let Some(arg) = arg {
                            self.resolve_in(arg, variables, depth + 1, span)?
                        } else if let Some(default) = &param.default {
                            self.substitute(default, &vars, span)?
                        } else {
                            return self.fail(
                                "S105",
                                format!(
                                    "type '{name}' requires a type argument for '{}'",
                                    param.name
                                ),
                                span,
                            );
                        };
                        if let Some(bound) = &param.constraint {
                            self.check_constraint(
                                &param.name,
                                &bound.substitute(&vars),
                                &actual,
                                span,
                                "type",
                            )?;
                        }
                        vars.insert(param.name.clone(), actual);
                    }
                    self.resolve_in(&alias.body, &vars, depth + 1, span)?
                } else {
                    return self.fail("S105", format!("unknown type '{name}'"), span);
                }
            }
        };
        let nested = match &ty {
            Type::Signal(inner) => inner.contains_signal(),
            _ => ty.contains_signal(),
        };
        if nested {
            return self.fail("S106", "containers hold value snapshots; place sig around the entire value type, such as sig List<Number>, rather than inside a container", span);
        }
        self.check_expression_type(&ty, span)?;
        Ok(Some(ty))
    }
    pub(super) fn expect(
        &self,
        expected: &Type,
        actual: &Type,
        span: Span,
    ) -> Result<(), Diagnostic> {
        if !expected.accepts(actual) {
            return self.fail("S106", format!("type mismatch: expected {expected}, found {actual}. Units and record fields must match; no lossy conversion is applied."), span);
        }
        Ok(())
    }
    pub(super) fn expect_coerced(
        &mut self,
        expected: &Type,
        actual: Type,
        span: Span,
        context: CastContext,
    ) -> Result<Type, Diagnostic> {
        let actual = self.coerce_scalar(expected, actual, span, context)?;
        self.expect(expected, &actual, span)?;
        Ok(actual)
    }
    pub(super) fn check_and_expect(
        &mut self,
        expr: &Expr,
        expected: &Type,
        context: Option<CastContext>,
    ) -> Result<Type, Diagnostic> {
        let actual = self.expression(expr, Some(expected))?;
        match context {
            Some(context) => self.expect_coerced(expected, actual, expr.span, context),
            None => {
                self.expect(expected, &actual, expr.span)?;
                Ok(actual)
            }
        }
    }
    pub(super) fn coerce_argument(
        &mut self,
        expected: &Type,
        actual: Type,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        self.coerce_scalar(expected, actual, span, CastContext::Argument)
    }
    fn coerce_scalar(
        &mut self,
        expected: &Type,
        actual: Type,
        span: Span,
        context: CastContext,
    ) -> Result<Type, Diagnostic> {
        if !expected.accepts(&actual)
            && let Some((coerced, Some(_))) = coerce_type(expected, &actual, context)
        {
            let expected = self.copy_type(expected, span)?;
            self.checked
                .expression_contexts
                .insert(span_key(span), ExpressionContext::Coerce(expected, context));
            return Ok(coerced);
        }
        Ok(actual)
    }
    fn narrow_branch(
        &mut self,
        condition: &Expr,
        truth: bool,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let ExprKind::Binary(op, left, right) = &condition.kind else {
            return Ok(());
        };
        if !matches!(op.as_str(), "==" | "!=") {
            return Ok(());
        }
        let (target, literal) = match (&left.kind, &right.kind) {
            (_, ExprKind::String(v)) => (left, v),
            (ExprKind::String(v), _) => (right, v),
            _ => return Ok(()),
        };
        self.narrow_string_binding(target, literal, truth == (op == "=="), span)
    }
    fn narrow_string_binding(
        &mut self,
        target: &Expr,
        literal: &str,
        equal: bool,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let Some(qualified) = target.qualified_name() else {
            return Ok(());
        };
        let mut names = qualified.split('.');
        let name = names.next().expect("qualified name");
        if self
            .lookup_binding(name)
            .is_none_or(|b| b.kind != BindingKind::Let)
        {
            return Ok(());
        }
        let Some(ty) = self.env.get(name) else {
            return Ok(());
        };
        if let Some(narrowed) =
            crate::type_algebra::narrow_string(ty, &names.collect::<Vec<_>>(), literal, equal)
        {
            self.charge_type(&narrowed, span)?;
            self.insert_env(name.into(), narrowed, span)?;
        }
        Ok(())
    }
    fn check_return(&mut self, expr: Option<&Expr>, span: Span) -> Result<(), Diagnostic> {
        if self.return_type.is_none()
            && self.checked.mode == ModuleMode::Result
            && self.function.is_none()
        {
            if let Some(expr) = expr {
                self.expression(expr, None)?;
            }
            return Ok(());
        }
        let expected = self
            .return_type
            .clone()
            .or_else(|| {
                (self.checked.mode == ModuleMode::Scene && self.function.is_none())
                    .then_some(Type::Animation)
            })
            .ok_or_else(|| self.error("S110", "return is only valid inside fn", span))?;
        let expected = strip_signal(&expected);
        if let Some(expr) = expr {
            let context = if self.interface.is_some() && self.function.is_none() {
                CastContext::Argument
            } else {
                CastContext::Units
            };
            self.check_and_expect(expr, expected, Some(context))?;
            Ok(())
        } else {
            self.expect(expected, &Type::Unit, span)
        }
    }

    pub(super) fn block(&mut self, body: &[Statement]) -> Result<bool, Diagnostic> {
        let mut returned = false;
        for statement in body {
            if returned {
                return self.fail("S112", "unreachable statement after return", statement.span);
            }
            match &statement.kind {
                StatementKind::Bind {
                    kind,
                    name,
                    annotation,
                    value,
                } => {
                    if self.interface.is_some_and(|i| !i.ports)
                        && (*kind == BindingKind::Sig || statement.exported)
                    {
                        return self.fail(
                            "S141",
                            "signals are unavailable in expressions",
                            statement.span,
                        );
                    }
                    self.fresh(name, statement.span)?;
                    let expected = annotation
                        .as_ref()
                        .map(|t| self.resolve(t, statement.span))
                        .transpose()?;
                    if *kind != BindingKind::Let && matches!(expected, Some(Type::Signal(_))) {
                        return self.fail("S106", "sig and mut declarations already choose their binding mode; use sig name:Number or mut name:Number without repeating sig in the type", statement.span);
                    }
                    let mut ty = self.expression(value, expected.as_ref().map(strip_signal))?;
                    if *kind == BindingKind::Let
                        && expected.is_none()
                        && crate::analysis::returns_signal(value, self)
                    {
                        ty = Type::signal(ty);
                    }
                    if *kind != BindingKind::Let
                        && let Type::Signal(inner) = ty
                    {
                        ty = *inner;
                    }
                    if let Some(expected) = &expected {
                        if let Type::Signal(inner) = expected {
                            self.expect(inner, &ty, value.span)?;
                        } else {
                            ty =
                                self.expect_coerced(expected, ty, value.span, CastContext::Units)?;
                        }
                    }
                    let ty = expected.unwrap_or_else(|| {
                        if *kind == BindingKind::Let
                            && let ExprKind::String(v) = &value.kind
                        {
                            Type::StringLiteral(v.clone().into())
                        } else if *kind == BindingKind::Mut {
                            ty.editable_schema()
                        } else if *kind == BindingKind::Sig
                            && !matches!(value.kind, ExprKind::Call { .. })
                        {
                            // Checked call results already guarantee their tags and dimensions.
                            ty.widen_literals()
                        } else {
                            ty
                        }
                    });
                    if ty.contains_signal() && !matches!(ty, Type::Signal(_)) {
                        return self.fail("S106", "containers hold value snapshots; put sig around the entire value type instead, for example sig List<Number>", statement.span);
                    }
                    if ty.unresolved() {
                        return self.fail("S107", format!("cannot infer a complete static type for '{name}'; add an annotation, for example let {name}: List<Number> = [] or let {name}: Option<Number> = None"), statement.span);
                    }
                    if ty.contains_function() && *kind != BindingKind::Let {
                        return self.fail(
                            "S111",
                            "function values require an immutable let binding",
                            statement.span,
                        );
                    }
                    if statement.exported && !ty.reflectable() {
                        return self.fail(
                            "S113",
                            format!("cannot export {ty}; export a data value"),
                            statement.span,
                        );
                    }
                    if *kind == BindingKind::Sig
                        && matches!(value.kind, ExprKind::Reflect { .. })
                        && let Some(decl) = self.checked.reflected.get_mut(&value.span.start)
                    {
                        Arc::make_mut(decl).signal = true;
                    }
                    let copied = self.copy_type(&ty, statement.span)?;
                    self.checked
                        .binding_types
                        .insert(statement.span.start, copied);
                    self.bind_kind(name, *kind);
                    if let Some(origin) = self.callable_origins.get(&span_key(value.span)).cloned()
                    {
                        self.charge_callable_origins(&origin, statement.span)?;
                        self.callable_bindings
                            .insert(statement.span.start, origin.clone());
                        self.binding_scopes
                            .last_mut()
                            .expect("binding scope")
                            .get_mut(name)
                            .expect("declared binding")
                            .callable = origin;
                    }
                    self.insert_env(name.clone(), ty, statement.span)?;
                }
                StatementKind::Assign { name, value } => {
                    let expected = self.writable(name, statement.span)?;
                    self.check_and_expect(value, &expected, Some(CastContext::Units))?;
                    if self.checked.mode == ModuleMode::Import && self.function.is_none() {
                        return self.fail("S115", "imported modules may initialize mutable cells but cannot reassign them while importing; perform the edit in a helper called from the root script", statement.span);
                    }
                }
                StatementKind::Expr(expr)
                    if self.checked.result_expression == Some(statement.span.start)
                        && self.return_type.is_some() =>
                {
                    self.check_return(Some(expr), statement.span)?;
                    returned = true;
                }
                StatementKind::Expr(expr) => {
                    let ty = self.expression(expr, None)?;
                    if matches!(ty, Type::Animation | Type::Element)
                        && self.checked.mode != ModuleMode::Import
                        && self.function.is_none()
                    {
                        self.collects_output = true;
                    } else {
                        if !(matches!(ty, Type::Animation | Type::Unit)
                            || self.checked.result_expression == Some(statement.span.start)
                            || self.checked.mode.captures_result()
                                && self.function.is_none()
                                && self.binding_scopes.len() == 1)
                        {
                            return self.fail("S114", format!("unused {ty} value; bind it with let or return it from a function"), expr.span);
                        }
                    }
                }
                StatementKind::Return(expr) => {
                    self.check_return(expr.as_ref(), statement.span)?;
                    returned = true;
                }
                StatementKind::If { condition, yes, no } => {
                    self.check_and_expect(condition, &Type::Bool, None)?;
                    let a = self.in_scope(statement.span, |c| {
                        c.narrow_branch(condition, true, statement.span)?;
                        c.block(yes)
                    })?;
                    let b = self.in_scope(statement.span, |c| {
                        c.narrow_branch(condition, false, statement.span)?;
                        c.block(no)
                    })?;
                    returned = a && b;
                }
                StatementKind::For {
                    name,
                    iterable,
                    body,
                } => {
                    self.fresh(name, statement.span)?;
                    let inner = match self.expression(iterable, None)? {
                        Type::List(t, _) | Type::Array(t) => *t,
                        _ => {
                            return self.fail(
                                "S116",
                                "for requires a finite List or Array",
                                iterable.span,
                            );
                        }
                    };
                    self.in_scope(statement.span, |c| {
                        c.insert_env(name.clone(), inner, statement.span)?;
                        c.block(body)
                    })?;
                }
                StatementKind::Repeat { count, body } => {
                    let ty = self.expression(count, None)?;
                    self.expect(&Type::number(), &ty, count.span)?;
                    self.in_scope(statement.span, |c| c.block(body))?;
                }
                StatementKind::Match { value, cases } => {
                    returned = self.check_match(value, cases, statement.span)?;
                }
                _ => {
                    return self.fail(
                        "S118",
                        "definitions and imports are only valid at module scope",
                        statement.span,
                    );
                }
            }
        }
        Ok(returned)
    }

    fn check_match(
        &mut self,
        value: &Expr,
        cases: &[Case],
        span: Span,
    ) -> Result<bool, Diagnostic> {
        let ty = self.expression(value, None)?;
        let variants = match &ty {
            Type::Enum { variants, .. } => Some(variants),
            _ if Type::String.accepts(&ty) => None,
            _ => {
                return self.fail("S117", "match requires an enum or string value", value.span);
            }
        };
        let literals = ty.string_literals();
        let (mut covered, mut wildcard, mut all) = (BTreeSet::new(), false, true);
        for case in cases {
            if wildcard {
                return self.fail("S117", "case after wildcard is unreachable", case.span);
            }
            let (name, fields): (Option<&str>, &[Type]) = match &case.pattern {
                Pattern::Wildcard => {
                    wildcard = true;
                    (None, &[])
                }
                Pattern::String(literal) if variants.is_none() => {
                    if literals
                        .as_ref()
                        .is_some_and(|c| !c.contains(&literal.as_str()))
                    {
                        return self.fail(
                            "S117",
                            format!("case {literal:?} cannot match {ty}"),
                            case.span,
                        );
                    }
                    (Some(literal), &[])
                }
                Pattern::Variant { qualifier, tag } if let Some(variants) = variants => {
                    if let Some(qualifier) = qualifier {
                        let resolved =
                            self.resolve(&TypeExpr::Named(qualifier.clone(), vec![]), case.span)?;
                        self.expect(&ty, &resolved, case.span)?;
                    }
                    let fields = variants.get(tag).ok_or_else(|| {
                        self.error("S117", format!("unknown variant '{tag}'"), case.span)
                    })?;
                    (Some(tag), fields)
                }
                _ => {
                    return self.fail(
                        "S117",
                        format!("case pattern does not match {ty}"),
                        case.span,
                    );
                }
            };
            if let Some(name) = name {
                if !covered.insert(name) {
                    return self.fail("S117", format!("duplicate case '{name}'"), case.span);
                }
                if fields.len() != case.bindings.len() {
                    return self.fail(
                        "S117",
                        format!("case '{name}' requires {} bindings", fields.len()),
                        case.span,
                    );
                }
            }
            all &= self.in_scope(span, |c| {
                if let Pattern::String(literal) = &case.pattern {
                    c.narrow_string_binding(value, literal, true, case.span)?;
                }
                for (name, ty) in case.bindings.iter().zip(fields) {
                    c.fresh(name, case.span)?;
                    c.insert_env(name.clone(), ty.clone(), span)?;
                }
                c.block(&case.body)
            })?;
        }
        if !wildcard {
            let domain = variants
                .map(|v| v.keys().map(String::as_str).collect())
                .or(literals)
                .ok_or_else(|| {
                    self.error(
                        "S117",
                        "non-exhaustive string match; add a case _ fallback",
                        value.span,
                    )
                })?;
            let missing = domain
                .into_iter()
                .filter(|n| !covered.contains(n))
                .map(|n| {
                    if variants.is_some() {
                        n.to_owned()
                    } else {
                        format!("{n:?}")
                    }
                })
                .collect::<Vec<_>>()
                .join(", ");
            if !missing.is_empty() {
                return self.fail(
                    "S117",
                    format!("non-exhaustive match; add cases for {missing}"),
                    value.span,
                );
            }
        }
        Ok(all)
    }

    pub(super) fn expression(
        &mut self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        let mut actual = self.expression_inner(expr, expected)?;
        self.check_expression_type(&actual, expr.span)?;
        self.check_call_capabilities(expr)?;
        if !actual.signatures().is_empty()
            || actual.contains_animation()
            || matches!(actual, Type::Signal(_)) && matches!(expr.kind, ExprKind::Call { .. })
        {
            self.record_result(expr.span, &actual)?;
        }
        if !expected.is_some_and(|ty| matches!(ty, Type::Signal(_)))
            && let Type::Signal(inner) = actual
        {
            actual = *inner;
        }
        if expected == Some(&Type::String) && actual == Type::Template {
            self.checked
                .expression_contexts
                .insert(span_key(expr.span), ExpressionContext::RenderTemplate);
            Ok(Type::String)
        } else {
            Ok(actual)
        }
    }

    fn expression_inner(
        &mut self,
        expr: &Expr,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        match &expr.kind {
            ExprKind::Function(declaration) => {
                let StatementKind::Function { name, .. } = &declaration.kind else {
                    unreachable!("anonymous function AST")
                };
                let mut signature = self.in_scope(expr.span, |c| {
                    c.declare_clauses(std::slice::from_ref(declaration.as_ref()))?;
                    Ok(c.env[name.as_str()].signatures()[0].clone())
                })?;
                self.check_function(declaration, &signature, false)?;
                signature.mutates = self.reaches_mutation(name);
                self.record_callable_origins(expr.span, BTreeSet::from([name.clone()]))?;
                let key = span_key(expr.span);
                self.anonymous_names.insert(name.clone(), key);
                self.checked
                    .anonymous_functions
                    .insert(key, signature.clone());
                Ok(Type::Function(signature))
            }
            ExprKind::Reflect { value, options } => {
                if self.interface.is_some_and(|i| !i.ports) {
                    return self.fail(
                        "S141",
                        "reflection is unavailable in expressions",
                        expr.span,
                    );
                }
                let actual = self.expression(value, expected)?;
                let actual = if let Some(expected) = expected {
                    self.coerce_scalar(expected, actual, value.span, CastContext::Units)?
                } else {
                    actual
                };
                let ty = expected
                    .filter(|ty| {
                        crate::reflection::concrete_schema(ty)
                            && ty.reflectable()
                            && (ty.accepts(&actual)
                                || matches!(ty, Type::RefinedNumeric(d)
                                    if d.step().is_some() && actual.numeric_unit() == Some(d.unit)))
                    })
                    .cloned()
                    .unwrap_or_else(|| actual.editable_schema());
                if !crate::reflection::concrete_schema(&ty) {
                    return self.fail("S113", "cannot infer a concrete static type for this reflected default; symbolic generic parameters and untyped empty values cannot be exposed. Add a concrete annotation or explicit generic arguments, for example let optional:Option<Number>=reflect(None)", expr.span);
                }
                if !ty.reflectable() {
                    return self.fail("S113", format!("{ty} cannot be exposed as an editable input; reflect a concrete data value such as Color, String, Number, a list, or a record"), expr.span);
                }
                let name = self.reflection_names.get(&expr.span.start).ok_or_else(|| {
                    self.error("S113", "reflect(...) must execute exactly once at module scope; bind the input above the function, loop, or branch", expr.span)
                })?;
                let decl = options
                    .resolve(self.source, name, ty.clone(), expr.span)
                    .map_err(self.err("S113", expr.span))?;
                self.checked.reflected.insert(expr.span.start, decl);
                Ok(ty)
            }
            ExprKind::Number(text) => {
                let n = Number::parse(text).map_err(self.err("S119", expr.span))?;
                Ok(if expected.is_some_and(clauses::refined_context) {
                    Type::RefinedNumeric(ebi_core::math::domain::NumericDomain::singleton(n))
                } else {
                    Type::Numeric(n.unit)
                })
            }
            ExprKind::String(value) => {
                if expected.is_some_and(|ty| !ty.string_literal_choices().is_empty()) {
                    Ok(Type::StringLiteral(value.clone().into()))
                } else if crate::templates::expected(expected) {
                    self.checked
                        .expression_contexts
                        .insert(span_key(expr.span), ExpressionContext::Template);
                    Ok(Type::Template)
                } else {
                    Ok(Type::String)
                }
            }
            ExprKind::Template(parts) => self.template(expr, parts, expected),
            ExprKind::Bool(_) => Ok(Type::Bool),
            ExprKind::None => Ok(expected
                .filter(|t| matches!(t, Type::Option(_)))
                .cloned()
                .unwrap_or_else(|| Type::opt(Type::Unknown))),
            ExprKind::Name(name) => {
                self.check_name_capture(name, expr.span)?;
                // References can escape through aliases, parameters and returned callables.
                // Include their lexical origin in the same bounded call graph.
                if self
                    .env
                    .get(name.as_str())
                    .is_some_and(|ty| !ty.signatures().is_empty())
                {
                    let origin = self
                        .lookup_binding(name)
                        .map(|b| b.callable.clone())
                        .filter(|o| !o.is_empty())
                        .unwrap_or_else(|| BTreeSet::from([name.clone()]));
                    self.record_callable_origins(expr.span, origin.clone())?;
                    if let Some(function) = &self.function {
                        self.calls
                            .entry(function.clone())
                            .or_default()
                            .extend(origin);
                    }
                }
                if let Some(decl) = prelude::values().get(name.as_str()) {
                    Ok(decl.value.ty())
                } else if let Some(ty) = self.env.get(name.as_str()) {
                    self.copy_type(strip_signal(ty), expr.span)
                } else {
                    let literal_hint = || {
                        expected
                            .map(Type::string_literal_choices)
                            .filter(|v| v.contains(&name.as_str()))
                            .map(|_| {
                                format!(
                                    " Did you mean {name:?}? This argument expects a quoted string value ({}).",
                                    expected.expect("literal context")
                                )
                            })
                            .unwrap_or_default()
                    };
                    if let Some(builtin) = self.builtin(name) {
                        if self.interface.is_some() && !crate::expression::allows_builtin(builtin) {
                            return self.fail(
                                "S141",
                                format!("'{name}' is unavailable in expressions"),
                                expr.span,
                            );
                        }
                        let call = if builtin.parameters.iter().all(|p| !p.required) {
                            format!("{name}()")
                        } else {
                            format!("{name}(...)")
                        };
                        let hint = literal_hint();
                        self.fail(
                            "S123",
                            format!("'{name}' is a function; call it as '{call}'.{hint}"),
                            expr.span,
                        )
                    } else {
                        let hint = literal_hint();
                        let context = if self.interface.is_some() {
                            "User names are case-sensitive."
                        } else {
                            "Standard constructors such as Box and Color need no import; user names are case-sensitive."
                        };
                        self.fail(
                            "S120",
                            format!("unknown name '{name}'.{hint} {context}"),
                            expr.span,
                        )
                    }
                }
            }
            ExprKind::List(items) => self.list_literal(items, expected),
            ExprKind::Record(fields) => {
                let mut out = BTreeMap::new();
                for (name, value) in fields {
                    self.unique_field(out.contains_key(name), name, value.span)?;
                    let wanted = match expected {
                        Some(Type::Record(f)) => f.get(name).cloned(),
                        Some(Type::Union(types)) => {
                            Type::union(types.iter().filter_map(|ty| match ty {
                                Type::Record(f) => f.get(name).cloned(),
                                _ => None,
                            }))
                            .ok()
                        }
                        _ => None,
                    };
                    out.insert(name.clone(), self.expression(value, wanted.as_ref())?);
                }
                Ok(Type::Record(out))
            }
            ExprKind::Dict(entries) => {
                for (key, value) in entries {
                    self.check_and_expect(key, &Type::String, None)?;
                    self.data_expression(value)?;
                }
                Ok(Type::Dict)
            }
            ExprKind::Unary(op, value) => {
                if expected.is_some_and(clauses::refined_context)
                    && let Some(ty) = clauses::literal_type(expr)
                {
                    return Ok(ty);
                }
                let ty = self.expression(value, None)?;
                ebi_core::math::operations::unary_type(op, &ty).map_err(self.err("S106", expr.span))
            }
            ExprKind::Binary(op, a, b) => {
                let left = self.expression(a, None)?;
                let context = (op == "+" && matches!(left, Type::List(..)))
                    .then(|| {
                        self.copy_type(&left, expr.span)
                            .map(Type::without_list_lengths)
                    })
                    .transpose()?;
                let expected_right = (!(op == "*"
                    && ebi_core::math::linear::matrix::shape(&left).is_some()))
                .then_some(context.as_ref().unwrap_or(&left));
                let right = self.expression(b, expected_right)?;
                ebi_core::math::operations::binary_type(op, &left, &right)
                    .map_err(self.err("S106", expr.span))
            }
            ExprKind::Conditional { condition, yes, no } => {
                self.check_and_expect(condition, &Type::Bool, None)?;
                let mut types = Vec::with_capacity(2);
                for (arm, truth) in [(yes, true), (no, false)] {
                    types.push(self.in_scope(arm.span, |c| {
                        c.narrow_branch(condition, truth, arm.span)?;
                        c.expression(arm, expected)
                    })?);
                }
                self.union_types(types, "S106", expr.span)
            }
            ExprKind::Member(base, name) => {
                if expr
                    .qualified_name()
                    .is_some_and(|n| self.external_reads.contains(&n))
                {
                    self.require_capability(
                        ebi_core::FnCapability::Ref,
                        expr.span,
                        "reading a mutable or signal export from an imported module is an external read",
                    )?;
                }
                let ty = self.expression(base, None)?;
                if ty == Type::Element {
                    self.require_capability(
                        ebi_core::FnCapability::Ref,
                        expr.span,
                        "element getters sample the external animation timeline; pass an explicit snapshot to a pure function",
                    )?;
                }
                let ty =
                    crate::type_algebra::member(ty, name).map_err(self.err("S121", expr.span))?;
                if !ty.signatures().is_empty()
                    && let Some(name) = expr.qualified_name()
                    && crate::analysis::constructor_name(&name, &self.checked.schemas)
                {
                    self.environment_bytes(name.len(), expr.span)?;
                    self.callable_origins
                        .insert(span_key(expr.span), BTreeSet::from([name]));
                }
                Ok(ty)
            }
            ExprKind::Index(base, index) => {
                let ty = self.expression(base, None)?;
                let idx = self.expression(index, None)?;
                if let Type::DataFrame { row, groups } = &ty {
                    return self.frame_index(row, groups, index, &idx, expr.span);
                }
                if matches!(ty, Type::Dict | Type::Data) {
                    if ty == Type::Dict {
                        self.expect_coerced(&Type::String, idx, index.span, CastContext::Argument)?;
                    } else {
                        if !(Type::String.accepts(&idx) || idx == Type::number()) {
                            return self.fail(
                                "S122",
                                "Data keys must be String or array indices must be Number",
                                index.span,
                            );
                        }
                    }
                    return Ok(Type::Data);
                }
                self.expect(&Type::number(), &idx, index.span)?;
                if let Some(i) = crate::list_functions::constant_count(Some(index), None)
                    && let Some(inner) = ty.fixed_index(i).map_err(self.err("S122", expr.span))?
                {
                    // Preserve the checked cardinality proof for runtime indexing.
                    self.record_result(base.span, &ty)?;
                    return Ok(inner);
                }
                match ty {
                    Type::List(t, _) | Type::Array(t) => Ok(Type::Option(t)),
                    _ => {
                        Err(self.error("S122", "indexing requires a finite collection", expr.span))
                    }
                }
            }
            ExprKind::Call { .. } => self.call(expr, expected),
        }
    }

    fn call(&mut self, expr: &Expr, expected: Option<&Type>) -> Result<Type, Diagnostic> {
        let ExprKind::Call {
            callee,
            types,
            args,
            markup,
        } = &expr.kind
        else {
            unreachable!()
        };
        // Controls are removed before parameter binding, so validate the original
        // call once, before native, method, function, or constructor dispatch.
        let mut names = BTreeSet::new();
        for (name, value) in args.iter() {
            if let Some(name) = name {
                if !names.insert(name.as_str()) {
                    return self.fail(
                        "S124",
                        format!("argument '{name}' supplied twice"),
                        value.span,
                    );
                }
            } else {
                if !names.is_empty() {
                    return self.fail(
                        "S124",
                        "positional arguments must precede named arguments",
                        value.span,
                    );
                }
            }
        }
        if let Some(builtin) = prelude::qualified_builtin(callee) {
            return self.native(expr, builtin.name, None, expected);
        }
        if let ExprKind::Member(base, name) = &callee.kind {
            let receiver = self.expression(base, None)?;
            if let Some(builtin) = prelude::methods_for(&receiver)
                .find(|b| b.name.rsplit('.').next() == Some(name.as_str()))
            {
                self.checked.native_methods.insert(
                    span_key(callee.span),
                    NativeMethod {
                        name: builtin.name.into(),
                        materializes: crate::dataframe::definition(builtin.name).is_some_and(|d| {
                            d.materialization
                                .applies(matches!(receiver, Type::Series(_)))
                        }),
                    },
                );
                return self.native(expr, builtin.name, Some(base), expected);
            }
            if crate::animations::definition(name).is_some()
                && !matches!(&receiver, Type::Record(f) if f.contains_key(name))
            {
                return self.fail("S123", format!("{name} is an animation method for Element or List<Element>; this receiver has type {receiver}"), base.span);
            }
            if receiver == Type::Element
                && let Some(builtin) =
                    prelude::builtin(name).filter(|v| v.result == Type::Predicate)
            {
                if !types.is_empty() {
                    return self.fail(
                        "S123",
                        "relationship methods take no type arguments",
                        expr.span,
                    );
                }
                return self.native(expr, builtin.name, Some(base), expected);
            }
        }
        if let ExprKind::Name(name) = &callee.kind
            && self.builtin(name).is_some()
        {
            return self.native(expr, name, None, expected);
        }
        let ty = self.expression(callee, None)?;
        let Some(first_signature) = ty.signatures().first() else {
            return self.fail("S123", format!("cannot call {ty:?}"), callee.span);
        };
        let mut signature = first_signature.clone();
        let overloaded = ty.signatures().len() > 1;
        let mut substitutions = BTreeMap::new();
        let gnames: Vec<_> = signature.generics.iter().map(|p| p.name.as_str()).collect();
        let slots =
            crate::ast::type_argument_slots(types, &gnames).map_err(self.err("S123", expr.span))?;
        for (param, ty) in signature.generics.iter().zip(slots) {
            if let Some(ty) = ty {
                substitutions.insert(param.name.clone(), self.resolve(ty, expr.span)?);
            }
        }
        let xml = if markup.is_some() {
            let params = first_signature
                .parameters
                .iter()
                .enumerate()
                .map(|(i, p)| {
                    let ty = if overloaded {
                        clauses::union_param_type(ty.signatures(), i)
                            .map_err(self.err("S106", expr.span))?
                    } else {
                        p.ty.clone()
                    };
                    Ok((
                        p.name.as_str(),
                        self.substitute(&ty, &substitutions, expr.span)?,
                    ))
                })
                .collect::<Result<_, Diagnostic>>()?;
            self.lower_markup_arguments(expr, params)?
        } else {
            None
        };
        let args = xml.as_deref().unwrap_or(args);
        let (ordered, pretyped) = if overloaded {
            let (selected, ordered, actual) =
                self.clause_signature(ty.signatures(), args, expr.span)?;
            signature = selected;
            (ordered, Some(actual))
        } else {
            let named_partial = !args.is_empty()
                && args.iter().all(|(n, _)| n.is_some())
                && !self
                    .callable_origins
                    .get(&span_key(callee.span))
                    .is_some_and(|o| {
                        o.iter()
                            .any(|n| crate::analysis::constructor_name(n, &self.checked.schemas))
                    });
            (
                self.signature_arguments(args, &signature, named_partial, expr.span)?,
                None,
            )
        };
        let partial = ordered[..signature.parameters.len() - signature.default_count]
            .iter()
            .any(Option::is_none);
        if partial {
            self.checked.partial_calls.insert(span_key(expr.span));
        } else if signature.mutates
            && let Some(function) = &self.function
        {
            self.mutations.insert(function.clone());
        }
        // Inference holes from an enclosing call do not bind a nested call's
        // generics. Declared type variables in the lexical scope still can.
        if let Some(expected) = expected.filter(|expected| {
            !partial
                && !expected.contains(&|ty| match ty {
                    Type::Variable(n) | Type::BoundedVariable(n, _) => {
                        !self.type_vars.contains_key(n)
                    }
                    _ => false,
                })
        }) {
            infer(
                &signature.result,
                expected,
                &mut substitutions,
                self.type_budget,
            )
            .map_err(self.err("S106", expr.span))?;
        }
        for (index, (decl, value)) in signature.parameters.iter().zip(ordered).enumerate() {
            let Some(value) = value else {
                continue;
            };
            let parameter = &decl.ty;
            let wanted = self.substitute(parameter, &substitutions, expr.span)?;
            let actual = if let Some(actual) = pretyped.as_ref().and_then(|t| t[index].as_ref()) {
                actual.clone()
            } else {
                let actual = self.expression(value, Some(&wanted))?;
                self.coerce_argument(&wanted, actual, value.span)?
            };
            if let Type::Variable(generic) | Type::BoundedVariable(generic, _) = parameter
                && let Some(origins) = self.callable_origins.get(&span_key(value.span)).cloned()
            {
                self.charge_callable_origins(&origins, expr.span)?;
                self.callable_substitutions
                    .entry(span_key(expr.span))
                    .or_default()
                    .entry(generic.clone())
                    .or_default()
                    .extend(origins);
            }
            infer(parameter, &actual, &mut substitutions, self.type_budget)
                .map_err(self.err("S106", value.span))?;
            let expected = self.substitute(parameter, &substitutions, value.span)?;
            if !(overloaded
                && (expected.overlaps(&actual)
                    || decl.kind != BindingKind::Sig
                        && ebi_core::math::cast::Cast::cheapest(&expected, &actual).is_some()))
            {
                self.expect(&expected, &actual, value.span)?;
            }
        }
        if let Type::Variable(generic) | Type::BoundedVariable(generic, _) =
            signature.result.as_ref()
            && let Some(origins) = self
                .callable_substitutions
                .get(&span_key(expr.span))
                .and_then(|v| v.get(generic))
                .cloned()
        {
            self.record_callable_origins(expr.span, origins)?;
        }
        self.complete_generics(&signature, &mut substitutions, expr.span)?;
        let stored = self.copy_substitutions(&substitutions, expr.span)?;
        self.checked.call_types.insert(span_key(expr.span), stored);
        if partial {
            if let Some(origins) = self.callable_origins.get(&span_key(callee.span)).cloned() {
                self.record_callable_origins(expr.span, origins)?;
            }
            return Ok(Type::Function(crate::analysis::remaining_signature(
                &signature,
                &substitutions,
                |name| args.iter().any(|(bound, _)| bound.as_deref() == Some(name)),
            )));
        }
        self.substitute(&signature.result, &substitutions, expr.span)
    }

    pub(super) fn signature_arguments<'e>(
        &self,
        args: &'e [(Option<String>, Expr)],
        sig: &Signature,
        allow_partial: bool,
        span: Span,
    ) -> Result<Vec<Option<&'e Expr>>, Diagnostic> {
        let required = sig.parameters.len() - sig.default_count;
        self.arguments(
            args,
            sig.parameters
                .iter()
                .enumerate()
                .map(|(i, p)| (p.name.as_str(), !allow_partial && i < required)),
            span,
        )
    }
    pub(super) fn builtin_arguments<'e>(
        &self,
        args: &'e [(Option<String>, Expr)],
        builtin: &prelude::Builtin,
        span: Span,
    ) -> Result<Vec<Option<&'e Expr>>, Diagnostic> {
        self.arguments(
            args,
            builtin.parameters.iter().map(|p| (p.name, p.required)),
            span,
        )
    }
    fn arguments<'e, 'b>(
        &self,
        args: &'e [(Option<String>, Expr)],
        parameters: impl IntoIterator<Item = (&'b str, bool)>,
        span: Span,
    ) -> Result<Vec<Option<&'e Expr>>, Diagnostic> {
        let parameters: Vec<_> = parameters.into_iter().collect();
        let names: Vec<_> = parameters.iter().map(|(n, _)| *n).collect();
        let slots = crate::ast::argument_slots(args.iter().map(|(n, _)| n.as_deref()), &names)
            .map_err(|(i, m)| self.error("S124", m, args[i].1.span))?;
        let ordered: Vec<_> = slots.into_iter().map(|s| s.map(|i| &args[i].1)).collect();
        for ((name, required), value) in parameters.iter().zip(&ordered) {
            if *required && value.is_none() {
                return self.fail("S124", format!("missing required argument '{name}'"), span);
            }
        }
        Ok(ordered)
    }
    pub(super) fn data_expression(&mut self, expr: &Expr) -> Result<(), Diagnostic> {
        match &expr.kind {
            ExprKind::None => Ok(()),
            ExprKind::List(items) => items.iter().try_for_each(|i| self.data_expression(i)),
            ExprKind::Record(fields) => {
                let mut names = BTreeSet::new();
                for (name, value) in fields {
                    self.unique_field(!names.insert(name), name, value.span)?;
                    self.data_expression(value)?;
                }
                Ok(())
            }
            _ => {
                let ty = self.expression(expr, None)?;
                if !ty.data_convertible() {
                    return self.fail(
                        "S106",
                        format!("{ty} cannot be converted to unstructured data"),
                        expr.span,
                    );
                }
                Ok(())
            }
        }
    }

    fn reject_state_effects<'e>(
        &self,
        visit: impl FnOnce(&mut dyn FnMut(&'e Expr)),
        code: &str,
        message: &str,
    ) -> Result<(), Diagnostic> {
        try_visit(visit, |expr| {
            if self.call_state_effect(expr) {
                return self.fail(code, message, expr.span);
            }
            Ok(())
        })
    }

    fn resolve_all<'e>(
        &self,
        exprs: impl IntoIterator<Item = &'e TypeExpr>,
        variables: &BTreeMap<String, Type>,
        depth: usize,
        span: Span,
        template: bool,
    ) -> Result<Option<Vec<Type>>, Diagnostic> {
        let mut resolved = Vec::new();
        let mut dependent = false;
        for expr in exprs {
            match self.resolve_type(expr, variables, depth, span, template)? {
                Some(ty) => resolved.push(ty),
                None => dependent = true,
            }
        }
        Ok((!dependent).then_some(resolved))
    }

    fn ensure_no_type_args(
        &self,
        name: &str,
        args: &[TypeExpr],
        span: Span,
    ) -> Result<(), Diagnostic> {
        if !args.is_empty() {
            return self.fail("S105", format!("type '{name}' takes no arguments"), span);
        }
        Ok(())
    }

    fn unique_field(&self, duplicate: bool, name: &str, span: Span) -> Result<(), Diagnostic> {
        if duplicate {
            return self.fail("S103", format!("duplicate field '{name}'"), span);
        }
        Ok(())
    }
}
