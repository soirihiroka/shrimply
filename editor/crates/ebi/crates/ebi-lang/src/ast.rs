use ebi_core::{FnCapabilities, GenericParameter, Span};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Module {
    pub statements: Vec<Statement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Span>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
    /// Exact identifier location for editor navigation and inferred-type hints.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_span: Option<Span>,
}

pub use ebi_core::BindingKind;
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Parameter {
    pub kind: BindingKind,
    pub name: String,
    pub name_span: Span,
    pub ty: TypeExpr,
    #[serde(default)]
    pub type_span: Span,
    pub default: Option<Expr>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum StatementKind {
    Bind {
        kind: BindingKind,
        name: String,
        annotation: Option<TypeExpr>,
        value: Expr,
    },
    Assign {
        name: String,
        value: Expr,
    },
    Alias {
        name: String,
        generics: Vec<GenericParameter<TypeExpr>>,
        ty: TypeExpr,
    },
    Enum {
        name: String,
        variants: Vec<(String, Vec<TypeExpr>)>,
    },
    Function {
        capabilities: FnCapabilities,
        name: String,
        generics: Vec<GenericParameter<TypeExpr>>,
        parameters: Vec<Parameter>,
        result: TypeExpr,
        body: Vec<Statement>,
    },
    Import {
        path: String,
        alias: String,
    },
    Expr(Expr),
    Return(Option<Expr>),
    If {
        condition: Expr,
        yes: Vec<Statement>,
        no: Vec<Statement>,
    },
    For {
        name: String,
        iterable: Expr,
        body: Vec<Statement>,
    },
    Repeat {
        count: Expr,
        body: Vec<Statement>,
    },
    Match {
        value: Expr,
        cases: Vec<Case>,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Case {
    pub pattern: Pattern,
    pub bindings: Vec<String>,
    pub body: Vec<Statement>,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Pattern {
    Variant {
        qualifier: Option<String>,
        tag: String,
    },
    String(String),
    Wildcard,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeExpr {
    Function(
        FnCapabilities,
        Vec<(BindingKind, String, TypeExpr)>,
        Box<TypeExpr>,
    ),
    NumericArgument(ebi_core::Number),
    NamedArgument(String, Box<TypeExpr>),
    Refined(Box<TypeExpr>, String, ebi_core::Number),
    StringLiteral(String),
    Named(String, Vec<TypeExpr>),
    Signal(Box<TypeExpr>),
    Record(Vec<(String, TypeExpr)>),
    Intersection(Vec<TypeExpr>),
    Union(Vec<TypeExpr>),
    Difference(Box<TypeExpr>, Box<TypeExpr>),
}

impl TypeExpr {
    pub(crate) fn argument(&self) -> (Option<&str>, &Self) {
        match self {
            Self::NamedArgument(name, value) => (Some(name), value),
            value => (None, value),
        }
    }
}

pub(crate) fn argument_slots<'a>(
    names: impl IntoIterator<Item = Option<&'a str>>,
    parameters: &[&str],
) -> Result<Vec<Option<usize>>, (usize, String)> {
    let mut slots = vec![None; parameters.len()];
    let mut saw_named = false;
    for (position, name) in names.into_iter().enumerate() {
        let index = if let Some(name) = name {
            saw_named = true;
            parameters
                .iter()
                .position(|parameter| *parameter == name)
                .ok_or_else(|| {
                    (
                        position,
                        format!(
                            "unknown argument '{name}'; accepted: {}",
                            parameters.join(", ")
                        ),
                    )
                })?
        } else if saw_named {
            return Err((
                position,
                "positional arguments must precede named arguments".into(),
            ));
        } else {
            position
        };
        let slot = slots
            .get_mut(index)
            .ok_or_else(|| (position, "too many arguments".into()))?;
        if slot.replace(position).is_some() {
            return Err((
                position,
                format!("argument '{}' supplied twice", parameters[index]),
            ));
        }
    }
    Ok(slots)
}

pub(crate) fn type_argument_slots<'a>(
    args: &'a [TypeExpr],
    parameters: &[&str],
) -> Result<Vec<Option<&'a TypeExpr>>, String> {
    argument_slots(args.iter().map(|arg| arg.argument().0), parameters)
        .map(|slots| {
            slots
                .into_iter()
                .map(|slot| slot.map(|index| args[index].argument().1))
                .collect()
        })
        .map_err(|(_, message)| message)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Expr {
    #[serde(skip, default = "next_expr_identity")]
    pub(crate) cache_id: u64,
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum ExprKind {
    /// Reuses the canonical function declaration; the generated name is not source-visible.
    Function(Box<Statement>),
    Number(String),
    String(String),
    Template(Vec<ebi_core::TemplatePart<Expr>>),
    Bool(bool),
    None,
    Name(String),
    Reflect {
        value: Box<Expr>,
        options: ebi_core::reflection::Options,
    },
    List(Vec<Expr>),
    Record(Vec<(String, Expr)>),
    Dict(Vec<(Expr, Expr)>),
    Unary(String, Box<Expr>),
    Binary(String, Box<Expr>, Box<Expr>),
    Conditional {
        condition: Box<Expr>,
        yes: Box<Expr>,
        no: Box<Expr>,
    },
    Member(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Call {
        callee: Box<Expr>,
        types: Vec<TypeExpr>,
        args: CallArguments,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        markup: Option<Vec<BareAttribute>>,
    },
}

pub type CallArguments = std::sync::Arc<[(Option<String>, Expr)]>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BareAttribute {
    pub name: String,
    pub span: Span,
}

pub(crate) fn next_expr_identity() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .expect("expression identity overflow")
}

impl Expr {
    pub fn new(kind: ExprKind, span: Span) -> Self {
        Self {
            cache_id: next_expr_identity(),
            kind,
            span,
        }
    }
    pub(crate) fn name(name: impl Into<String>, span: Span) -> Self {
        Self::new(ExprKind::Name(name.into()), span)
    }
    pub(crate) fn string(value: impl Into<String>, span: Span) -> Self {
        Self::new(ExprKind::String(value.into()), span)
    }
    pub(crate) fn number(value: ebi_core::Number, span: Span) -> Self {
        Self::new(ExprKind::Number(value), span)
    }
    pub(crate) fn bool(value: bool, span: Span) -> Self {
        Self::new(ExprKind::Bool(value), span)
    }
    pub(crate) fn list(items: Vec<Expr>, span: Span) -> Self {
        Self::new(ExprKind::List(items), span)
    }
    pub(crate) fn call(callee: Expr, args: Vec<(Option<String>, Expr)>, span: Span) -> Self {
        Self::new(
            ExprKind::Call {
                callee: Box::new(callee),
                type_args: Vec::new(),
                args: args.into(),
                bare_attributes: Vec::new(),
            },
            span,
        )
    }
    pub fn visit<'a>(&'a self, visitor: &mut impl FnMut(&'a Expr)) {
        self.visit_while(&mut |expr| {
            visitor(expr);
            true
        });
    }
    pub fn visit_while<'a>(&'a self, visitor: &mut impl FnMut(&'a Expr) -> bool) {
        self.visit_while_mode(visitor, true);
    }
    fn visit_while_mode<'a>(&'a self, visitor: &mut impl FnMut(&'a Expr) -> bool, _jobs: bool) {
        if !visitor(self) {
            return;
        }
        match &self.kind {
            ExprKind::Unary(_, value)
            | ExprKind::Member(value, _)
            | ExprKind::Reflect { value, .. } => value.visit_while_mode(visitor, _jobs),
            ExprKind::Binary(_, a, b) | ExprKind::Index(a, b) => {
                a.visit_while_mode(visitor, _jobs);
                b.visit_while_mode(visitor, _jobs);
            }
            ExprKind::Conditional { condition, yes, no } => {
                for value in [condition, yes, no] {
                    value.visit_while_mode(visitor, _jobs);
                }
            }
            ExprKind::Call { callee, args, .. } => {
                callee.visit_while_mode(visitor, _jobs);
                for (_, value) in args.iter() {
                    value.visit_while_mode(visitor, _jobs);
                }
            }
            ExprKind::Template(parts) => {
                for part in parts {
                    if let ebi_core::TemplatePart::Hole { value, format, .. } = part {
                        value.visit_while_mode(visitor, _jobs);
                        if let Some(format) = format {
                            format.visit_while_mode(visitor, _jobs)
                        }
                    }
                }
            }
            ExprKind::List(values) => {
                for value in values {
                    value.visit_while_mode(visitor, _jobs)
                }
            }
            ExprKind::Record(values) => {
                for (_, value) in values {
                    value.visit_while_mode(visitor, _jobs)
                }
            }
            ExprKind::Dict(values) => {
                for (key, value) in values {
                    key.visit_while_mode(visitor, _jobs);
                    value.visit_while_mode(visitor, _jobs);
                }
            }
            _ => {}
        }
    }
    /// Visit syntax inside function values as well as executable expressions.
    pub fn visit_all<'a>(&'a self, visitor: &mut dyn FnMut(&'a Expr)) {
        self.visit_mode(visitor, true, true);
    }
    fn visit_mode<'a>(
        &'a self,
        visitor: &mut dyn FnMut(&'a Expr),
        definitions: bool,
        nested: bool,
    ) {
        self.visit_while_mode(
            &mut |expr| {
                visitor(expr);
                if definitions && let ExprKind::Function(declaration) = &expr.kind {
                    declaration.walk_expressions(visitor, true, true);
                }
                true
            },
            nested,
        );
    }
    pub fn qualified_name(&self) -> Option<String> {
        match &self.kind {
            ExprKind::Name(name) => Some(name.clone()),
            ExprKind::Member(base, name) => Some(format!("{}.{name}", base.qualified_name()?)),
            _ => None,
        }
    }
}
/// Value dependencies preserve member paths across imported module boundaries.
pub fn value_references(expr: &Expr, names: &mut std::collections::BTreeSet<String>) {
    expr.visit_while(&mut |node| {
        if let ExprKind::Function(declaration) = &node.kind {
            function_references(declaration, names);
            return false;
        }
        if matches!(node.kind, ExprKind::Name(_) | ExprKind::Member(..))
            && let Some(name) = node.qualified_name()
        {
            names.insert(name);
            return false;
        }
        true
    });
}
pub fn referenced_names(expr: &Expr, names: &mut std::collections::BTreeSet<String>) {
    expr.visit(&mut |node| {
        if let ExprKind::Function(declaration) = &node.kind {
            function_references(declaration, names);
        } else if let ExprKind::Name(name) = &node.kind {
            names.insert(name.clone());
        }
    });
}
impl Statement {
    pub(crate) fn visit_child_blocks<'a>(&'a self, mut visitor: impl FnMut(&'a [Statement])) {
        match &self.kind {
            StatementKind::Function { body, .. }
            | StatementKind::For { body, .. }
            | StatementKind::Repeat { body, .. } => visitor(body),
            StatementKind::If { yes, no, .. } => {
                visitor(yes);
                visitor(no);
            }
            StatementKind::Match { cases, .. } => {
                for case in cases {
                    visitor(&case.body);
                }
            }
            _ => {}
        }
    }
    /// Visit every declaration and executable statement, including function bodies.
    pub fn visit<'a>(&'a self, visitor: &mut impl FnMut(&'a Statement)) {
        visitor(self);
        self.visit_child_blocks(|block| {
            for statement in block {
                statement.visit(visitor);
            }
        });
    }
    /// Visit executable expressions, excluding nested function declarations.
    pub fn visit_expressions<'a>(&'a self, visitor: &mut impl FnMut(&'a Expr)) {
        self.walk_expressions(visitor, false, true);
    }
    /// Visit all expression syntax, including named and anonymous function bodies.
    pub fn visit_all_expressions<'a>(&'a self, visitor: &mut dyn FnMut(&'a Expr)) {
        self.walk_expressions(visitor, true, true);
    }
    /// Visit expressions owned by this statement, excluding child statement bodies.
    pub fn visit_own_expressions<'a>(&'a self, visitor: &mut dyn FnMut(&'a Expr)) {
        self.walk_expressions(visitor, false, false);
    }
    fn walk_expressions<'a>(
        &'a self,
        visitor: &mut dyn FnMut(&'a Expr),
        definitions: bool,
        nested: bool,
    ) {
        match &self.kind {
            StatementKind::Bind { value, .. }
            | StatementKind::Assign { value, .. }
            | StatementKind::Expr(value)
            | StatementKind::Return(Some(value)) => value.visit_mode(visitor, definitions, nested),
            StatementKind::Return(None) => {}
            StatementKind::If { condition, yes, no } => {
                condition.visit_mode(visitor, definitions, nested);
                for statement in yes.iter().chain(no) {
                    if nested {
                        statement.walk_expressions(visitor, definitions, true);
                    }
                }
            }
            StatementKind::For { iterable, body, .. } => {
                iterable.visit_mode(visitor, definitions, nested);
                for statement in body {
                    if nested {
                        statement.walk_expressions(visitor, definitions, true);
                    }
                }
            }
            StatementKind::Repeat { count, body } => {
                count.visit_mode(visitor, definitions, nested);
                for statement in body {
                    if nested {
                        statement.walk_expressions(visitor, definitions, true);
                    }
                }
            }
            StatementKind::Match { value, cases } => {
                value.visit_mode(visitor, definitions, nested);
                for case in cases {
                    for statement in &case.body {
                        if nested {
                            statement.walk_expressions(visitor, definitions, true);
                        }
                    }
                }
            }
            StatementKind::Function {
                parameters, body, ..
            } if definitions => {
                for parameter in parameters {
                    if let Some(default) = &parameter.default {
                        default.visit_mode(visitor, true, nested);
                    }
                }
                for statement in body {
                    if nested {
                        statement.walk_expressions(visitor, true, true);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Lexical dependencies of a function value, including nested closure factories.
pub fn function_references(
    declaration: &Statement,
    names: &mut std::collections::BTreeSet<String>,
) {
    let StatementKind::Function {
        parameters, body, ..
    } = &declaration.kind
    else {
        return;
    };
    for statement in body {
        statement.visit(&mut |statement| {
            if let StatementKind::Assign { name, .. } = &statement.kind {
                names.insert(name.clone());
            }
        });
        statement.visit_expressions(&mut |expr| {
            if let ExprKind::Function(declaration) = &expr.kind {
                function_references(declaration, names);
            } else if let ExprKind::Name(name) = &expr.kind {
                names.insert(name.clone());
            }
        });
    }
    for parameter in parameters {
        names.remove(&parameter.name);
        if let Some(default) = &parameter.default {
            referenced_names(default, names);
        }
    }
}
