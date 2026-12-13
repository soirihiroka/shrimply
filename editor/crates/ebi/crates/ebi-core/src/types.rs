use crate::{Element, Fraction, List, Number, Unit};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Type {
    /// Internal inference hole, never a user-declarable type or a dynamic top type.
    Unknown,
    Unit,
    Forever,
    Bool,
    String,
    StringLiteral(Arc<str>),
    Code(crate::code::Language),
    Template,
    Signal(Box<Type>),
    Curve(Box<Type>),
    Sql,
    SqlIdent,
    Numeric(Unit),
    RefinedNumeric(crate::math::domain::NumericDomain),
    Fraction,
    Texture,
    Shader,
    Random,
    Color,
    Element,
    Animation,
    Predicate,
    Font,
    Data,
    Dict,
    DataFrame {
        row: Box<Type>,
        groups: Vec<String>,
    },
    Series(Box<Type>),
    List(Box<Type>, ListLength),
    Union(Vec<Type>),
    Option(Box<Type>),
    Array(Box<Type>),
    Record(BTreeMap<String, Type>),
    Enum {
        name: String,
        variants: BTreeMap<String, Vec<Type>>,
    },
    Function(Signature),
    Overloaded(Vec<Signature>),
    Variable(String),
    BoundedVariable(String, Box<TypeBound>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ListLength {
    #[default]
    Unknown,
    Exact(usize),
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Widening {
    Literals,
    Editable,
    Signal,
    ListLengths,
}
impl ListLength {
    pub fn accepts(self, actual: Self) -> bool {
        self == Self::Unknown || self == actual
    }
    pub fn allows(self, length: usize) -> bool {
        self.accepts(Self::Exact(length))
    }
    pub fn checked_add(self, other: Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Exact(a), Self::Exact(b)) => a
                .checked_add(b)
                .map(Self::Exact)
                .ok_or_else(|| "List length overflow while adding sizes".into()),
            _ => Ok(Self::Unknown),
        }
    }
    pub fn checked_mul(self, other: Self) -> Result<Self, String> {
        match (self, other) {
            (Self::Exact(0), _) | (_, Self::Exact(0)) => Ok(Self::Exact(0)),
            (Self::Exact(a), Self::Exact(b)) => a
                .checked_mul(b)
                .map(Self::Exact)
                .ok_or_else(|| "List length overflow while multiplying sizes".into()),
            _ => Ok(Self::Unknown),
        }
    }
    pub fn min(self, other: Self) -> Self {
        match (self, other) {
            (Self::Exact(0), _) | (_, Self::Exact(0)) => Self::Exact(0),
            (Self::Exact(a), Self::Exact(b)) => Self::Exact(a.min(b)),
            _ => Self::Unknown,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GenericParameter<T, B = T> {
    pub name: String,
    pub constraint: Option<B>,
    pub default: Option<T>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeBound {
    Numeric,
    Readable,
    Reflectable,
    Type(Box<Type>),
}
impl TypeBound {
    pub fn substitute(&self, bindings: &BTreeMap<String, Type>) -> Self {
        match self {
            Self::Type(ty) => Self::Type(Box::new(ty.substitute(bindings))),
            _ => self.clone(),
        }
    }
    pub fn accepts(&self, ty: &Type) -> bool {
        if let Type::Union(alternatives) = ty {
            return !alternatives.is_empty() && alternatives.iter().all(|ty| self.accepts(ty));
        }
        if let Type::BoundedVariable(_, bound) = ty {
            return self == bound.as_ref()
                || match (self, bound.as_ref()) {
                    (Self::Readable, Self::Reflectable | Self::Numeric) => true,
                    (Self::Reflectable, Self::Numeric) => true,
                    (target, Self::Type(ty)) => target.accepts(ty),
                    _ => false,
                };
        }
        match self {
            Self::Numeric => ty.numeric_unit() == Some(Unit::Number) || *ty == Type::Fraction,
            Self::Readable => ty.readable(),
            Self::Reflectable => ty.reflectable(),
            Self::Type(bound) => match (bound.as_ref(), ty) {
                (Type::Record(required), Type::Record(actual)) => required
                    .iter()
                    .all(|(name, t)| actual.get(name).is_some_and(|v| t.accepts(v))),
                _ => bound.accepts(ty),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BindingKind {
    #[default]
    Let,
    Mut,
    Sig,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionParameter {
    pub name: String,
    pub ty: Type,
    pub kind: BindingKind,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignalRef {
    pub id: u64,
    pub ty: Arc<Type>,
}

/// Explicit effects a function may observe. An empty set is a pure contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FnCapability {
    Mut,
    Sig,
    Ref,
}
impl FnCapability {
    pub const ALL: [Self; 3] = [Self::Mut, Self::Sig, Self::Ref];
    pub fn name(self) -> &'static str {
        match self {
            Self::Mut => "mut",
            Self::Sig => "sig",
            Self::Ref => "ref",
        }
    }
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|capability| capability.name() == name)
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FnCapabilities(u8);
impl FnCapabilities {
    pub fn contains(self, capability: FnCapability) -> bool {
        self.0 & (1 << capability as u8) != 0
    }
    pub fn insert(&mut self, capability: FnCapability) -> bool {
        let old = self.0;
        self.0 |= 1 << capability as u8;
        old != self.0
    }
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    pub fn allows(self, required: Self) -> bool {
        self.0 & required.0 == required.0
    }
    pub fn is_pure(self) -> bool {
        self.0 == 0
    }
}
impl std::fmt::Display for FnCapabilities {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut separator = "";
        for capability in FnCapability::ALL
            .into_iter()
            .filter(|capability| self.contains(*capability))
        {
            write!(f, "{separator}{}", capability.name())?;
            separator = ", ";
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature {
    #[serde(default)]
    pub capabilities: FnCapabilities,
    #[serde(default)]
    pub mutates: bool,
    pub generics: Vec<GenericParameter<Type, TypeBound>>,
    pub default_count: usize,
    pub parameters: Vec<FunctionParameter>,
    pub result: Box<Type>,
}

impl Signature {
    fn substitute(&self, bindings: &BTreeMap<String, Type>) -> Self {
        let bindings = bindings
            .iter()
            .filter(|(name, _)| {
                !self
                    .generics
                    .iter()
                    .any(|parameter| &parameter.name == *name)
            })
            .map(|(name, ty)| (name.clone(), ty.clone()))
            .collect();
        let mut signature = self.clone();
        for parameter in &mut signature.parameters {
            parameter.ty = parameter.ty.substitute(&bindings);
        }
        signature.result = Box::new(signature.result.substitute(&bindings));
        signature
    }
}

impl Type {
    pub fn num(unit: Unit) -> Self {
        Self::Numeric(unit)
    }
    pub fn number() -> Self {
        Self::Numeric(Unit::Number)
    }
    pub fn length() -> Self {
        Self::Numeric(Unit::Length)
    }
    pub fn duration() -> Self {
        Self::Numeric(Unit::Duration)
    }
    pub fn angle() -> Self {
        Self::Numeric(Unit::Angle)
    }
    pub fn percent() -> Self {
        Self::Numeric(Unit::Percent)
    }
    pub fn list(inner: Self) -> Self {
        Self::List(Box::new(inner), ListLength::Unknown)
    }
    pub fn vec(inner: Self, len: usize) -> Self {
        Self::List(Box::new(inner), ListLength::Exact(len))
    }
    pub fn opt(inner: Self) -> Self {
        Self::Option(Box::new(inner))
    }
    pub fn array(inner: Self) -> Self {
        Self::Array(Box::new(inner))
    }
    pub fn signal(inner: Self) -> Self {
        Self::Signal(Box::new(inner))
    }
    pub fn curve(inner: Self) -> Self {
        Self::Curve(Box::new(inner))
    }
    pub fn series(inner: Self) -> Self {
        Self::Series(Box::new(inner))
    }
    pub fn record(fields: impl IntoIterator<Item = (impl Into<String>, Self)>) -> Self {
        Self::Record(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }
    pub fn union_of(types: impl IntoIterator<Item = Self>) -> Self {
        Self::union(types).expect("nonempty union")
    }
    pub(crate) fn accepts_union(alternatives: &[Self], actual: &Self) -> bool {
        match actual {
            Self::Union(types) => {
                !types.is_empty() && types.iter().all(|ty| Self::accepts_union(alternatives, ty))
            }
            Self::BoundedVariable(_, bound) if **bound == TypeBound::Numeric => {
                alternatives.iter().any(|ty| ty.accepts(actual))
                    || Self::accepts_union(alternatives, &Self::Numeric(Unit::Number))
                        && Self::accepts_union(alternatives, &Self::Fraction)
            }
            _ => alternatives.iter().any(|ty| ty.accepts(actual)),
        }
    }

    /// Checked record projection is shared by the compiler and retained graph.
    pub fn record_field(&self, name: &str) -> Result<Self, String> {
        match self {
            Self::Record(fields) => fields.get(name).cloned().ok_or_else(|| {
                format!(
                    "unknown field '{name}'; available fields: {}",
                    fields.keys().map(String::as_str).collect::<Vec<_>>().join(", ")
                )
            }),
            Self::Union(alternatives) => Self::union(
                alternatives
                    .iter()
                    .map(|ty| ty.record_field(name))
                    .collect::<Result<Vec<_>, _>>()?,
            ),
            _ => Err(format!(
                "field '{name}' requires a statically known record; received {self}"
            )),
        }
    }
    pub fn signatures(&self) -> &[Signature] {
        match self {
            Self::Function(signature) => std::slice::from_ref(signature),
            Self::Overloaded(signatures) => signatures,
            _ => &[],
        }
    }
    pub fn signatures_mut(&mut self) -> &mut [Signature] {
        match self {
            Self::Function(signature) => std::slice::from_mut(signature),
            Self::Overloaded(signatures) => signatures,
            _ => &mut [],
        }
    }
    /// Parent-local 2D coordinates are ordinary homogeneous numeric Lists.
    pub fn coordinates() -> Self {
        Self::union(
            [Unit::Length, Unit::Percent]
                .map(|unit| Self::List(Box::new(Self::Numeric(unit)), ListLength::Exact(2))),
        )
        .expect("nonempty coordinate units")
    }
    /// A fixed, checked index is total; unknown cardinality still requires Option.
    pub fn fixed_index(&self, index: usize) -> Result<Option<Self>, String> {
        match self {
            Self::List(inner, ListLength::Exact(length)) => {
                if index >= *length {
                    return Err(format!(
                        "index {index} is out of bounds for List length {length}"
                    ));
                }
                Ok(Some(inner.as_ref().clone()))
            }
            Self::Union(types) => {
                let mut elements = Vec::with_capacity(types.len());
                for ty in types {
                    let Some(inner) = ty.fixed_index(index)? else {
                        return Ok(None);
                    };
                    elements.push(inner);
                }
                Self::union(elements).map(Some)
            }
            _ => Ok(None),
        }
    }
    pub fn concatenate(&self, other: &Self) -> Result<Self, String> {
        let (Self::List(left, a), Self::List(right, b)) = (self, other) else {
            return Err("concat requires two Lists".into());
        };
        let inner = if **left == Self::Unknown {
            right.as_ref().clone()
        } else if **right == Self::Unknown || left.accepts(right) {
            left.as_ref().clone()
        } else if right.accepts(left) {
            right.as_ref().clone()
        } else {
            left.join_list_lengths(right).ok_or_else(|| {
                format!("concat requires compatible element types, found {left} and {right}")
            })?
        };
        Ok(Self::List(Box::new(inner), a.checked_add(*b)?))
    }
    pub fn numeric_unit(&self) -> Option<Unit> {
        match self {
            Self::Numeric(unit) => Some(*unit),
            Self::RefinedNumeric(domain) => Some(domain.unit),
            _ => None,
        }
    }
    pub fn numeric_domain(&self) -> Option<crate::math::domain::NumericDomain> {
        match self {
            Self::Numeric(unit) => Some(crate::math::domain::NumericDomain::all(*unit, false)),
            Self::RefinedNumeric(domain) => Some(domain.clone()),
            _ => None,
        }
    }
    /// Homogeneous literals can contain rows of different lengths without
    /// erasing their element types. Only length facts and inference holes join.
    pub fn join_list_lengths(&self, other: &Self) -> Option<Self> {
        if self == other || *other == Self::Unknown {
            return Some(self.clone());
        }
        if *self == Self::Unknown {
            return Some(other.clone());
        }
        match (self, other) {
            (Self::List(a, la), Self::List(b, lb)) => Some(Self::List(
                Box::new(a.join_list_lengths(b)?),
                if la == lb { *la } else { ListLength::Unknown },
            )),
            (Self::Record(a), Self::Record(b)) if a.keys().eq(b.keys()) => Some(Self::Record(
                a.iter()
                    .map(|(name, ty)| Some((name.clone(), ty.join_list_lengths(&b[name])?)))
                    .collect::<Option<_>>()?,
            )),
            (Self::Option(a), Self::Option(b)) => {
                Some(Self::Option(Box::new(a.join_list_lengths(b)?)))
            }
            (Self::Array(a), Self::Array(b)) => {
                Some(Self::Array(Box::new(a.join_list_lengths(b)?)))
            }
            (Self::Curve(a), Self::Curve(b)) if a == b => Some(Self::Curve(a.clone())),
            _ => None,
        }
    }
    /// Whether two checked domains may share a value. Generic holes are
    /// conservative; disjointness must be proved before accepting clauses.
    pub fn overlaps(&self, other: &Self) -> bool {
        if let Self::Union(types) = self {
            return types.iter().any(|ty| ty.overlaps(other));
        }
        if let Self::Union(types) = other {
            return types.iter().any(|ty| self.overlaps(ty));
        }
        if let (Some(left), Some(right)) = (self.numeric_domain(), other.numeric_domain()) {
            return left.intersection(&right).is_some();
        }
        if matches!(
            self,
            Self::Unknown | Self::Variable(_) | Self::BoundedVariable(..)
        ) || matches!(
            other,
            Self::Unknown | Self::Variable(_) | Self::BoundedVariable(..)
        ) {
            return true;
        }
        match (self, other) {
            // Empty collections and None inhabit both element domains.
            (Self::List(a, la), Self::List(b, lb)) => {
                (la == lb || *la == ListLength::Unknown || *lb == ListLength::Unknown)
                    && (la.allows(0) && lb.allows(0) || a.overlaps(b))
            }
            (Self::Array(_), Self::Array(_)) | (Self::Option(_), Self::Option(_)) => true,
            (Self::Series(a), Self::Series(b))
            | (Self::Signal(a), Self::Signal(b))
            | (Self::Curve(a), Self::Curve(b)) => a.overlaps(b),
            (Self::DataFrame { row: a, groups: ga }, Self::DataFrame { row: b, groups: gb }) => {
                ga == gb && a.overlaps(b)
            }
            (Self::StringLiteral(left), Self::StringLiteral(right)) => left == right,
            (Self::Record(left), Self::Record(right)) => {
                left.len() == right.len()
                    && left
                        .iter()
                        .all(|(name, ty)| right.get(name).is_some_and(|other| ty.overlaps(other)))
            }
            _ => self.accepts(other) || other.accepts(self),
        }
    }
    /// Flatten and order alternatives once so equivalent unions share one schema.
    pub fn union(types: impl IntoIterator<Item = Type>) -> Result<Self, String> {
        fn append(ty: Type, output: &mut Vec<Type>) {
            if let Type::Union(alternatives) = ty {
                for alternative in alternatives {
                    append(alternative, output);
                }
            } else {
                output.push(ty);
            }
        }
        let mut alternatives = vec![];
        for ty in types {
            append(ty, &mut alternatives);
        }
        let mut domains = Vec::new();
        alternatives.retain(|ty| {
            if let Some(domain) = ty.numeric_domain() {
                domains.push(domain);
                false
            } else {
                true
            }
        });
        domains.sort_by(|a, b| {
            a.unit
                .cmp(&b.unit)
                .then(a.integer.cmp(&b.integer))
                .then_with(|| match (a.lower, b.lower) {
                    (Some(a), Some(b)) => {
                        a.0.partial_cmp(&b.0)
                            .expect("finite checked type bounds")
                            .then(b.1.cmp(&a.1))
                    }
                    (None, None) => std::cmp::Ordering::Equal,
                    (None, Some(_)) => std::cmp::Ordering::Less,
                    (Some(_), None) => std::cmp::Ordering::Greater,
                })
        });
        let mut merged: Vec<crate::math::domain::NumericDomain> = Vec::new();
        for domain in domains {
            if let Some(previous) = merged.last_mut()
                && let Some(union) = previous.union(&domain)
            {
                *previous = union;
            } else {
                merged.push(domain);
            }
        }
        let broad = merged
            .iter()
            .filter(|domain| !domain.integer && domain.lower.is_none() && domain.upper.is_none())
            .map(|domain| domain.unit)
            .collect::<std::collections::BTreeSet<_>>();
        alternatives.extend(
            merged
                .into_iter()
                .filter(|domain| !domain.integer || !broad.contains(&domain.unit))
                .map(|domain| {
                    if !domain.integer && domain.lower.is_none() && domain.upper.is_none() {
                        Self::Numeric(domain.unit)
                    } else {
                        Self::RefinedNumeric(domain)
                    }
                }),
        );
        alternatives
            .sort_by_cached_key(|ty| serde_json::to_vec(ty).expect("serializable semantic type"));
        alternatives.dedup();
        if alternatives.contains(&Self::String) {
            alternatives.retain(|ty| !matches!(ty, Self::StringLiteral(_)));
        }
        match alternatives.len() {
            0 => Err("a union type requires at least one alternative".into()),
            1 => Ok(alternatives
                .pop()
                .expect("one normalized union alternative")),
            _ => Ok(Self::Union(alternatives)),
        }
    }
    pub fn string_choices(values: impl IntoIterator<Item = impl Into<Arc<str>>>) -> Self {
        Self::union(
            values
                .into_iter()
                .map(|value| Self::StringLiteral(value.into())),
        )
        .expect("nonempty string choices")
    }

    /// Literal branches remain useful to editors inside mixed numeric/enum unions.
    pub fn string_literal_choices(&self) -> Vec<&str> {
        let mut values = Vec::new();
        self.collect_string_literals(&mut values);
        values
    }
    /// Finite choices only when the entire type is a closed string-literal domain.
    pub fn string_literals(&self) -> Option<Vec<&str>> {
        let mut values = Vec::new();
        self.collect_string_literals(&mut values).then_some(values)
    }
    fn collect_string_literals<'a>(&'a self, values: &mut Vec<&'a str>) -> bool {
        match self {
            Self::StringLiteral(value) => {
                values.push(value.as_ref());
                true
            }
            Self::Union(types) => types.iter().fold(true, |closed, ty| {
                ty.collect_string_literals(values) & closed
            }),
            Self::BoundedVariable(_, bound) => {
                if let TypeBound::Type(ty) = bound.as_ref() {
                    ty.collect_string_literals(values);
                }
                false
            }
            _ => false,
        }
    }
    /// Editable values infer primitive string schemas; explicit annotations can
    /// retain a finite choice. Runtime strings themselves remain ordinary strings.
    pub fn widen_literals(self) -> Self {
        self.widen(Widening::Literals)
    }
    pub fn editable_schema(self) -> Self {
        self.widen(Widening::Editable)
    }
    pub fn signal_schema(self) -> Self {
        self.widen(Widening::Signal)
    }
    pub fn without_list_lengths(self) -> Self {
        self.widen(Widening::ListLengths)
    }
    fn widen(self, mode: Widening) -> Self {
        let editable = mode != Widening::Literals;
        let literals = mode != Widening::ListLengths;
        let live = mode == Widening::Signal;
        match self {
            Self::StringLiteral(_) if literals => Self::String,
            Self::RefinedNumeric(domain) if live || literals && domain.is_singleton() => {
                Self::Numeric(domain.unit)
            }
            Self::Union(types) => Self::union(types.into_iter().map(|ty| ty.widen(mode)))
                .expect("nonempty checked union"),
            Self::List(inner, length) => Self::List(
                Box::new(inner.widen(mode)),
                if editable {
                    ListLength::Unknown
                } else {
                    length
                },
            ),
            Self::Option(inner) => Self::Option(Box::new(inner.widen(mode))),
            Self::Array(inner) => Self::Array(Box::new(inner.widen(mode))),
            Self::Signal(inner) => Self::Signal(Box::new(inner.widen(mode))),
            Self::Curve(inner) => Self::Curve(Box::new(inner.widen(Widening::Literals))),
            Self::Record(fields) => Self::Record(
                fields
                    .into_iter()
                    .map(|(name, ty)| (name, ty.widen(mode)))
                    .collect(),
            ),
            ty => ty,
        }
    }
    pub fn unresolved(&self) -> bool {
        self.incomplete(true)
    }
    /// Runtime schemas must resolve generic parameters as well as inferred units.
    pub fn is_concrete(&self) -> bool {
        !self.incomplete(false)
    }
    fn any_child(&self, predicate: &impl Fn(&Type) -> bool) -> bool {
        match self {
            Self::List(t, _)
            | Self::Option(t)
            | Self::Array(t)
            | Self::Series(t)
            | Self::Signal(t)
            | Self::Curve(t) => predicate(t),
            Self::DataFrame { row, .. } => predicate(row),
            Self::Record(fields) => fields.values().any(predicate),
            Self::Union(alternatives) => alternatives.iter().any(predicate),
            Self::Enum { variants, .. } => variants.values().flatten().any(predicate),
            _ => false,
        }
    }
    fn incomplete(&self, symbolic_parameters: bool) -> bool {
        match self {
            Self::Unknown => true,
            Self::Variable(_) | Self::BoundedVariable(..) => !symbolic_parameters,
            _ => self.any_child(&|ty| ty.incomplete(symbolic_parameters)),
        }
    }
    pub fn contains_function(&self) -> bool {
        self.contains(&|ty| !ty.signatures().is_empty())
    }
    pub fn contains_signal(&self) -> bool {
        self.contains(&|ty| matches!(ty, Self::Signal(_)))
    }
    pub fn contains_element(&self) -> bool {
        self.contains(&|ty| matches!(ty, Self::Element))
    }
    pub fn contains_animation(&self) -> bool {
        self.contains(&|ty| matches!(ty, Self::Animation))
    }
    /// Search currently contained value schemas; callable arguments/results are future values.
    /// Callers handling untrusted schemas should validate their type budget first.
    pub fn contains(&self, predicate: &impl Fn(&Type) -> bool) -> bool {
        if predicate(self) {
            return true;
        }
        match self {
            // A callable's arguments and result are future values, not payloads it contains.
            Self::Function(_) | Self::Overloaded(_) => false,
            Self::BoundedVariable(_, bound) => {
                matches!(bound.as_ref(), TypeBound::Type(ty) if ty.contains(predicate))
            }
            _ => self.any_child(&|ty| ty.contains(predicate)),
        }
    }
    pub fn accepts(&self, actual: &Type) -> bool {
        if let (Some(expected), Some(actual)) = (self.numeric_domain(), actual.numeric_domain()) {
            return expected.accepts(&actual);
        }
        if let Self::Union(alternatives) = actual {
            return !alternatives.is_empty() && alternatives.iter().all(|ty| self.accepts(ty));
        }
        if let Self::Union(alternatives) = self {
            return Self::accepts_union(alternatives, actual);
        }
        self == actual
            || matches!(actual,Self::BoundedVariable(_,bound) if matches!(bound.as_ref(),TypeBound::Type(ty) if self.accepts(ty)))
            || matches!(self, Type::Unknown)
            || match (self, actual) {
                (Self::String, Self::StringLiteral(_)) => true,
                (Self::Function(expected), Self::Function(actual)) => {
                    expected.capabilities.allows(actual.capabilities)
                        && expected.generics == actual.generics
                        && expected.parameters.len() == actual.parameters.len()
                        && expected.default_count <= actual.default_count
                        && expected.parameters.iter().zip(&actual.parameters).all(
                            |(expected, actual)| {
                                expected.name == actual.name
                                    && expected.kind == actual.kind
                                    && actual.ty.accepts(&expected.ty)
                            },
                        )
                        && expected.result.accepts(&actual.result)
                }
                (Self::Code(crate::code::Language::Auto), Self::Code(_)) => true,
                (Self::Signal(a), Self::Signal(b)) => a.accepts(b),
                (Self::Curve(a), Self::Curve(b)) => a.accepts(b),
                (Self::List(a, la), Self::List(b, lb)) => {
                    la.accepts(*lb) && (**b == Self::Unknown || a.accepts(b))
                }
                (Self::Option(a), Self::Option(b))
                | (Self::Array(a), Self::Array(b))
                | (Self::Series(a), Self::Series(b)) => **b == Self::Unknown || a.accepts(b),
                (
                    Self::DataFrame { row: a, groups: ga },
                    Self::DataFrame { row: b, groups: gb },
                ) => ga == gb && a.accepts(b),
                (Self::Record(a), Self::Record(b)) => {
                    a.len() == b.len()
                        && a.iter()
                            .all(|(name, ty)| b.get(name).is_some_and(|other| ty.accepts(other)))
                }
                _ => false,
            }
    }
    fn check_readable(&self, external: bool) -> bool {
        match self {
            Self::Bool
            | Self::String
            | Self::StringLiteral(_)
            | Self::Numeric(_)
            | Self::RefinedNumeric(_)
            | Self::Fraction
            | Self::Color
            | Self::Data
            | Self::Dict => true,
            Self::Code(_) | Self::Texture => !external,
            Self::BoundedVariable(_, bound) => match bound.as_ref() {
                TypeBound::Reflectable | TypeBound::Numeric => true,
                TypeBound::Readable => !external,
                TypeBound::Type(ty) => ty.check_readable(external),
            },
            Self::Enum { variants, .. } => variants
                .values()
                .flatten()
                .all(|ty| ty.check_readable(external)),
            Self::List(t, _) | Self::Array(t) | Self::Option(t) => t.check_readable(external),
            Self::Record(fields) => fields.values().all(|ty| ty.check_readable(external)),
            Self::Union(alternatives) => {
                !alternatives.is_empty() && alternatives.iter().all(|ty| ty.check_readable(external))
            }
            _ => false,
        }
    }
    pub fn readable(&self) -> bool {
        self.check_readable(false)
    }
    pub fn data_convertible(&self) -> bool {
        self.check_readable(true)
    }
    pub fn reflectable(&self) -> bool {
        self.check_readable(true)
    }
    pub fn substitute(&self, bindings: &BTreeMap<String, Type>) -> Type {
        match self {
            Self::Variable(name) => bindings.get(name).cloned().unwrap_or_else(|| self.clone()),
            Self::BoundedVariable(name, bound) => {
                bindings.get(name).cloned().unwrap_or_else(|| {
                    Self::BoundedVariable(name.clone(), Box::new(bound.substitute(bindings)))
                })
            }
            Self::Function(signature) => Self::Function(signature.substitute(bindings)),
            Self::Overloaded(signatures) => Self::Overloaded(
                signatures
                    .iter()
                    .map(|signature| signature.substitute(bindings))
                    .collect(),
            ),
            Self::List(t, length) => Self::List(Box::new(t.substitute(bindings)), *length),
            Self::Option(t) => Self::Option(Box::new(t.substitute(bindings))),
            Self::Array(t) => Self::Array(Box::new(t.substitute(bindings))),
            Self::Signal(t) => Self::Signal(Box::new(t.substitute(bindings))),
            Self::Curve(t) => Self::Curve(Box::new(t.substitute(bindings))),
            Self::Series(t) => Self::Series(Box::new(t.substitute(bindings))),
            Self::DataFrame { row, groups } => Self::DataFrame {
                row: Box::new(row.substitute(bindings)),
                groups: groups.clone(),
            },
            Self::Union(alternatives) => {
                Self::union(alternatives.iter().map(|ty| ty.substitute(bindings)))
                    .expect("nonempty checked union")
            }
            Self::Record(fields) => Self::Record(
                fields
                    .iter()
                    .map(|(k, v)| (k.clone(), v.substitute(bindings)))
                    .collect(),
            ),
            _ => self.clone(),
        }
    }
}

impl std::fmt::Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unknown => write!(f, "an inferred value"),
            Self::Unit => write!(f, "Unit"),
            Self::Forever => write!(f, "Forever"),
            Self::Bool => write!(f, "Bool"),
            Self::String => write!(f, "String"),
            Self::StringLiteral(value) => f.write_str(&crate::template::quote_string(value)),
            Self::Code(language) => write!(f, "Code<{}>", language.name()),
            Self::Template => write!(f, "Template"),
            Self::Signal(t) => write!(f, "sig {t}"),
            Self::Curve(t) => write!(f, "Curve<{t}>"),
            Self::Sql => write!(f, "Sql"),
            Self::SqlIdent => write!(f, "SqlIdent"),
            Self::Numeric(unit) => match unit {
                Unit::Number => f.write_str("Number"),
                Unit::Length => f.write_str("Length(pt)"),
                Unit::Duration => write!(f, "Duration({})", unit.suffix_list()),
                Unit::Angle => f.write_str("Angle(deg)"),
                Unit::Rate => f.write_str("Rate(fps)"),
                Unit::Percent => f.write_str("Percent(%)"),
            },
            Self::Fraction => write!(f, "Fraction"),
            Self::RefinedNumeric(domain) => {
                if let Some(([min, max], Some(step), suffix)) = domain.display_controls() {
                    let name = match domain.unit {
                        Unit::Number if domain.integer => "Int",
                        Unit::Number => "Number",
                        Unit::Length => "Length",
                        Unit::Duration => "Duration",
                        Unit::Angle => "Angle",
                        Unit::Rate => "Rate",
                        Unit::Percent => "Percent",
                    };
                    if let (Some(min), Some(max)) = (min, max) {
                        return write!(
                            f,
                            "{name}<{min:.64}{suffix}, {max:.64}{suffix}, {step:.64}{suffix}>"
                        );
                    }
                    write!(f, "{name}<")?;
                    if let Some(min) = min {
                        write!(f, "min={min:.64}{suffix}, ")?;
                    }
                    if let Some(max) = max {
                        write!(f, "max={max:.64}{suffix}, ")?;
                    }
                    write!(f, "step={step:.64}{suffix}>")?;
                    for (operator, bound) in [(">", domain.lower), ("<", domain.upper)] {
                        if let Some((value, false)) = bound {
                            let (value, suffix) = Number {
                                value,
                                unit: domain.unit,
                            }
                            .display_parts()
                            .map_err(|_| std::fmt::Error)?;
                            write!(f, " {operator} {value:.64}{suffix}")?;
                        }
                    }
                    return Ok(());
                }
                if domain.integer && domain.unit == Unit::Number {
                    write!(f, "Int")?;
                } else {
                    write!(f, "{}", Self::Numeric(domain.unit))?;
                }
                if let Some((value, inclusive)) = domain.lower {
                    write!(f, " {} {value}", if inclusive { ">=" } else { ">" })?;
                }
                if let Some((value, inclusive)) = domain.upper {
                    write!(f, " {} {value}", if inclusive { "<=" } else { "<" })?;
                }
                Ok(())
            }
            Self::Texture => write!(f, "Texture"),
            Self::Shader => write!(f, "Shader"),
            Self::Random => write!(f, "Random"),
            Self::Color => write!(f, "Color"),
            Self::Element => write!(f, "Element"),
            Self::Animation => write!(f, "Animation"),
            Self::Predicate => write!(f, "visual relationship"),
            Self::Font => write!(f, "Font"),
            Self::Data => write!(f, "Data"),
            Self::Dict => write!(f, "Dict"),
            Self::DataFrame { row, groups } => {
                write!(f, "DataFrame<{row}>")?;
                if !groups.is_empty() {
                    write!(f, " grouped by {}", groups.join(", "))?;
                }
                Ok(())
            }
            Self::Series(t) => write!(f, "Series<{t}>"),
            Self::List(t, ListLength::Unknown) => write!(f, "List<{t}>"),
            Self::List(t, ListLength::Exact(length)) => write!(f, "List<{t},{length}>"),
            Self::Union(alternatives) => {
                for (index, ty) in alternatives.iter().enumerate() {
                    if index > 0 {
                        write!(f, " | ")?;
                    }
                    write!(f, "{ty}")?;
                }
                Ok(())
            }
            Self::Option(t) => write!(f, "Option<{t}>"),
            Self::Array(t) => write!(f, "Array<{t}>"),
            Self::Record(fields) => {
                write!(f, "{{ ")?;
                for (i, (name, ty)) in fields.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{name}: {ty}")?;
                }
                write!(f, " }}")
            }
            Self::Enum { name, .. } | Self::Variable(name) | Self::BoundedVariable(name, _) => {
                write!(f, "{name}")
            }
            Self::Function(sig) => {
                write!(f, "fn")?;
                if !sig.capabilities.is_pure() {
                    write!(f, "<{}>", sig.capabilities)?;
                }
                write!(f, "(")?;
                for (i, parameter) in sig.parameters.iter().enumerate() {
                    let name = &parameter.name;
                    let ty = &parameter.ty;
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    if parameter.kind != BindingKind::Let {
                        write!(
                            f,
                            "{} ",
                            if parameter.kind == BindingKind::Sig {
                                "sig"
                            } else {
                                "mut"
                            }
                        )?;
                    }
                    write!(f, "{name}: {ty}")?;
                }
                write!(f, "): {}", sig.result)
            }
            Self::Overloaded(signatures) => {
                for (index, signature) in signatures.iter().enumerate() {
                    if index > 0 {
                        write!(f, " | ")?;
                    }
                    write!(f, "{}", Self::Function(signature.clone()))?;
                }
                Ok(())
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color(
    #[serde(
        serialize_with = "panko::serialize_array",
        deserialize_with = "panko::deserialize_array"
    )]
    pub panko::Color<Fraction>,
);

impl From<[Fraction; 4]> for Color {
    fn from(channels: [Fraction; 4]) -> Self {
        Self(channels.into())
    }
}

impl Color {
    pub(crate) fn has_valid_channels(&self) -> bool {
        self.0.to_array().into_iter().all(|channel| {
            matches!(channel, Fraction::Rational(sign, ratio)
                if *ratio.denom() != 0
                    && ratio.numer() <= ratio.denom()
                    && (sign == fraction::Sign::Plus || *ratio.numer() == 0))
        })
    }

    pub fn srgba(&self) -> Result<[f32; 4], String> {
        if !self.has_valid_channels() {
            return Err("color channels must be finite and in [0,1]".into());
        }
        let mut channels = [0.; 4];
        for (out, channel) in channels.iter_mut().zip(self.0.to_array()) {
            *out = crate::math::to_f64(channel)? as f32;
        }
        Ok(channels)
    }
    pub fn rgba8(&self) -> Result<[u8; 4], String> {
        Ok(panko::Color::<u8>::from_srgba(self.srgba()?).to_array())
    }
    /// Unique, lowercase names from the color tables used by `Color::parse`.
    pub fn names() -> impl Iterator<Item = &'static str> {
        static NAMES: std::sync::LazyLock<std::collections::BTreeSet<String>> =
            std::sync::LazyLock::new(|| {
                panko::Color::ADWAITA
                    .iter()
                    .map(|(name, _)| *name)
                    .chain(panko::css_color_names())
                    .map(str::to_ascii_lowercase)
                    .collect()
            });
        NAMES.iter().map(String::as_str)
    }
    pub fn parse(text: &str) -> Result<Self, String> {
        if let Some((_, color)) = panko::Color::ADWAITA
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(text))
        {
            // Shared palette RGB values originate as bytes. Recover those exact
            // values; preserve decimal alpha rather than quantizing it to a byte.
            let mut channels = panko::Color::<u8>::from_srgba(color.to_array())
                .to_array()
                .map(|channel| Fraction::new(u64::from(channel), 255u64));
            channels[3] = crate::math::decimal(&color.a.to_string())?;
            return Ok(Self::from(channels));
        }
        let color=panko::parse_css_color(text).ok_or_else(||format!(
            "unknown color '{text}'; use an Adwaita name such as 'blue3', a CSS color name/hex/rgb/hsl string, or a typed Rgb/Hsl/Oklab/Oklch constructor"
        ))?;
        Ok(Self::from(
            color
                .to_array()
                .map(|channel| Fraction::new(u64::from(channel), 255u64)),
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Vec2 {
    pub values: [f64; 2],
    pub unit: Unit,
}
impl Vec2 {
    pub fn new(x: f64, y: f64, unit: Unit) -> Self {
        Self {
            values: [x, y],
            unit,
        }
    }
    pub fn length(x: f64, y: f64) -> Self {
        Self::new(x, y, Unit::Length)
    }
    pub fn zero(unit: Unit) -> Self {
        Self {
            values: [0.0; 2],
            unit,
        }
    }
}

/// Persistent string-keyed data with shared JSON payloads.
pub type Dict = imbl::OrdMap<String, Arc<serde_json::Value>>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Unit,
    Forever,
    Bool(bool),
    String(Arc<str>),
    Code(Arc<crate::code::Document>),
    Number(Number),
    Fraction(Fraction),
    Texture(Arc<crate::math::texture::Texture>),
    Shader(Arc<crate::math::texture::shader::Kernel>),
    Curve(Arc<crate::curve::Curve>),
    Random(u64),
    Color(Color),
    List(List),
    Array {
        element_type: Arc<Type>,
        shape: Vec<usize>,
        values: crate::Values,
    },
    Record(imbl::OrdMap<String, Value>),
    Some(Arc<Value>),
    None,
    Variant {
        ty: Arc<Type>,
        tag: String,
        fields: Arc<[Value]>,
    },
    Element(Arc<Element>),
    Animation(Arc<crate::plan::Animation>),
    Predicate(Arc<crate::verify::Predicate>),
    Function {
        key: String,
        ty: Arc<Type>,
    },
    Font(crate::Font),
    Data(Arc<serde_json::Value>),
    Dict(Dict),
    Template(Arc<crate::Template>),
    Signal(SignalRef),
    Sql(Arc<crate::sql::Sql>),
    SqlIdent(Arc<str>),
    DataFrame(Arc<crate::dataframe::Frame>),
    Series(Arc<crate::dataframe::Series>),
}

impl Value {
    pub fn num(value: Fraction, unit: Unit) -> Self {
        Self::Number(Number { value, unit })
    }
    pub fn scalar(value: impl Into<Fraction>) -> Self {
        Self::num(value.into(), Unit::Number)
    }
    pub fn length(value: impl Into<Fraction>) -> Self {
        Self::num(value.into(), Unit::Length)
    }
    pub fn duration(value: impl Into<Fraction>) -> Self {
        Self::num(value.into(), Unit::Duration)
    }
    pub fn approx(value: f64, unit: Unit) -> Result<Self, String> {
        Ok(Self::num(crate::math::from_f64(value)?, unit))
    }
    pub fn some(value: Self) -> Self {
        Self::Some(Arc::new(value))
    }
    pub fn opt(value: Option<Self>) -> Self {
        value.map_or(Self::None, Self::some)
    }
    pub fn record(fields: impl IntoIterator<Item = (impl Into<String>, Self)>) -> Self {
        Self::Record(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
    }
    pub fn fields(&self) -> Result<&imbl::OrdMap<String, Value>, String> {
        match self { Self::Record(v) => Ok(v), _ => Err("expected a record".into()) }
    }
    pub fn color(&self) -> Result<&Color, String> {
        match self { Self::Color(v) => Ok(v), _ => Err("expected Color".into()) }
    }
    pub fn element(&self) -> Result<&Arc<Element>, String> {
        match self { Self::Element(v) => Ok(v), _ => Err("expected Element".into()) }
    }
    pub fn texture(&self) -> Result<&Arc<crate::math::texture::Texture>, String> {
        match self { Self::Texture(v) => Ok(v), _ => Err("expected Texture".into()) }
    }
    pub fn curve(&self) -> Result<&Arc<crate::curve::Curve>, String> {
        match self { Self::Curve(v) => Ok(v), _ => Err("expected Curve".into()) }
    }
    pub fn ty(&self) -> Type {
        match self {
            Self::Unit => Type::Unit,
            Self::Forever => Type::Forever,
            Self::Bool(_) => Type::Bool,
            Self::String(_) => Type::String,
            Self::Code(document) => Type::Code(document.language),
            Self::Template(_) => Type::Template,
            Self::Signal(signal) => Type::Signal(Box::new(signal.ty.as_ref().clone())),
            Self::Sql(_) => Type::Sql,
            Self::SqlIdent(_) => Type::SqlIdent,
            Self::Number(n) => Type::Numeric(n.unit),
            Self::Fraction(_) => Type::Fraction,
            Self::Texture(_) => Type::Texture,
            Self::Shader(_) => Type::Shader,
            Self::Curve(curve) => Type::Curve(Box::new(curve.value_type())),
            Self::Random(_) => Type::Random,
            Self::Color(_) => Type::Color,
            Self::List(v) => Type::List(
                Box::new(v.element_type.as_ref().clone()),
                ListLength::Exact(v.len()),
            ),
            Self::Array { element_type, .. } => {
                Type::Array(Box::new(element_type.as_ref().clone()))
            }
            Self::Record(v) => Type::Record(v.iter().map(|(k, v)| (k.clone(), v.ty())).collect()),
            Self::Some(v) => Type::Option(Box::new(v.ty())),
            Self::None => Type::Option(Box::new(Type::Unknown)),
            Self::Variant { ty, .. } => ty.as_ref().clone(),
            Self::Element(_) => Type::Element,
            Self::Animation(_) => Type::Animation,
            Self::Predicate(_) => Type::Predicate,
            Self::Function { ty, .. } => ty.as_ref().clone(),
            Self::Font(_) => Type::Font,
            Self::Data(_) => Type::Data,
            Self::Dict(_) => Type::Dict,
            Self::DataFrame(frame) => frame.ty(),
            Self::Series(series) => Type::Series(Box::new(series.ty.as_ref().clone())),
        }
    }
    /// Refine contextual collection schemas without changing shared source payloads.
    /// This does not introduce implicit scalar conversions.
    pub fn with_type(&self, expected: &Type) -> Result<Self, String> {
        if let (Type::List(_, length), Self::List(list)) = (expected, self)
            && !length.allows(list.len())
        {
            return Err(format!(
                "expected {expected}, found List with {} items",
                list.len()
            ));
        }
        match (expected, self) {
            (Type::List(inner, _), Self::List(list))
                if inner.as_ref() == list.element_type.as_ref() =>
            {
                return Ok(self.clone());
            }
            (Type::Array(inner), Self::Array { element_type, .. })
                if inner.as_ref() == element_type.as_ref() =>
            {
                return Ok(self.clone());
            }
            _ => {}
        }
        let actual = self.ty();
        if let Type::Union(alternatives) = expected {
            for alternative in alternatives {
                if alternative.accepts(&actual) && crate::validate_value(alternative, self).is_err()
                {
                    continue;
                }
                if let Ok(value) = self.with_type(alternative) {
                    return Ok(value);
                }
            }
            // Only the diagnostic path needs all alternative failure reasons.
            return Err(crate::validate_value(expected, self)
                .expect_err("each union alternative failed validation"));
        }
        if !expected.accepts(&actual) {
            crate::validate_value(expected, self)?;
        }
        if expected == &actual || expected.unresolved() {
            return Ok(self.clone());
        }
        Ok(match (expected, self) {
            (Type::List(inner, _), Self::List(list)) => Self::List(List::from_values(
                Arc::new(inner.as_ref().clone()),
                if list.is_empty() {
                    list.values.clone()
                } else {
                    list.values
                        .iter()
                        .map(|value| value.with_type(inner))
                        .collect::<Result<crate::Values, _>>()?
                },
            )),
            (Type::Array(inner), Self::Array { shape, values, .. }) => Self::Array {
                element_type: Arc::new(inner.as_ref().clone()),
                shape: shape.clone(),
                values: values
                    .iter()
                    .map(|value| value.with_type(inner))
                    .collect::<Result<_, _>>()?,
            },
            (Type::Record(fields), Self::Record(values)) => Self::Record(
                fields
                    .iter()
                    .map(|(name, ty)| Ok((name.clone(), values[name].with_type(ty)?)))
                    .collect::<Result<_, String>>()?,
            ),
            (Type::Option(inner), Self::Some(value)) => {
                Self::Some(Arc::new(value.with_type(inner)?))
            }
            _ => self.clone(),
        })
    }
    pub fn number(&self) -> Result<Number, String> {
        self.as_number()
            .ok_or_else(|| "expected a numeric value".into())
    }
    pub(crate) fn as_number(&self) -> Option<Number> {
        match self {
            Self::Number(n) => Some(*n),
            Self::Fraction(value) => Some(Number {
                value: *value,
                unit: Unit::Number,
            }),
            _ => None,
        }
    }
    pub fn string(&self) -> Result<&str, String> {
        match self { Self::String(v) => Ok(v), _ => Err("expected a string".into()) }
    }
    pub fn boolean(&self) -> Result<bool, String> {
        match self { Self::Bool(v) => Ok(*v), _ => Err("expected Bool".into()) }
    }
    /// Convert canonical numeric Lists at the native geometry boundary only.
    pub fn vector(&self) -> Result<(Vec<f64>, Unit), String> {
        let values = self.list()?;
        let mut unit = None;
        let values = values
            .iter()
            .map(|value| {
                let number = value.number()?;
                if unit.is_some_and(|unit| unit != number.unit) {
                    return Err("numeric List components must have matching units".into());
                }
                unit = Some(number.unit);
                crate::math::to_f64(number.value)
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok((values, unit.unwrap_or(Unit::Number)))
    }
    pub fn vec2(&self) -> Result<Vec2, String> {
        let values = self.list()?;
        if values.len() != 2 {
            return Err(format!(
                "expected a numeric List of length 2, found {} items",
                values.len()
            ));
        }
        let x = values[0].number()?;
        let y = values[1].number()?;
        if x.unit != y.unit {
            return Err("coordinate List components must have matching units".into());
        }
        Ok(Vec2 {
            values: [crate::math::to_f64(x.value)?, crate::math::to_f64(y.value)?],
            unit: x.unit,
        })
    }
    pub fn from_vector(values: Vec<f64>, unit: Unit) -> Result<Self, String> {
        let values = values
            .into_iter()
            .map(|value| {
                Ok(Value::Number(Number {
                    value: crate::math::from_f64(value)?,
                    unit,
                }))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self::List(List::typed(Type::Numeric(unit), values)))
    }
    pub fn list(&self) -> Result<&crate::Values, String> {
        match self {
            Self::List(v) => Ok(&v.values),
            Self::Array { values: v, .. } => Ok(v),
            _ => Err("expected a collection".into()),
        }
    }
    pub fn lookup(&self, key: &Value) -> Result<Value, String> {
        let value = match self {
            Self::Dict(entries) => entries.get(key.string()?).cloned().map(Self::Data),
            Self::Data(data) => match data.as_ref() {
                serde_json::Value::Object(entries) => entries.get(key.string()?).cloned().map(|value| Self::Data(value.into())),
                serde_json::Value::Array(items) => items.get(key.number()?.usize()?).cloned().map(|value| Self::Data(value.into())),
                _ => return Err("Data indexing requires an object or array; use decode<T> to validate its shape".into()),
            },
            _ => self.list()?.get(key.number()?.usize()?).cloned(),
        };
        Ok(value.map(|v| Self::Some(Arc::new(v))).unwrap_or(Self::None))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReflectedInput {
    #[serde(flatten)]
    pub declaration: Arc<crate::reflection::Declaration>,
    pub default: Value,
    pub value: Value,
}
impl std::ops::Deref for ReflectedInput {
    type Target = crate::reflection::Declaration;
    fn deref(&self) -> &Self::Target {
        &self.declaration
    }
}

/// Shared declaration drives native enum type information, values, and tag decoding.
pub trait NativeEnum: Copy + Sized + 'static {
    const NAME: &'static str;
    const VARIANTS: &'static [(&'static str, Self)];
    const DOCUMENTATION: &'static str = "";
    const VARIANT_DOCUMENTATION: &'static [(&'static str, &'static str)] = &[];
    fn from_name(name: &str) -> Result<Self, String> {
        Self::VARIANTS
            .iter()
            .find(|(tag, _)| *tag == name)
            .map(|(_, value)| *value)
            .ok_or_else(|| format!("unknown {} case '{name}'", Self::NAME))
    }
    fn ty() -> Type {
        Type::Enum {
            name: Self::NAME.into(),
            variants: Self::VARIANTS
                .iter()
                .map(|(name, _)| ((*name).into(), vec![]))
                .collect(),
        }
    }
    fn variant_value(self) -> Value
    where
        Self: PartialEq,
    {
        let tag = Self::VARIANTS
            .iter()
            .find(|(_, value)| *value == self)
            .expect("registered native enum variant")
            .0;
        Value::Variant {
            ty: Arc::new(Self::ty()),
            tag: tag.into(),
            fields: vec![].into(),
        }
    }
}
pub fn enum_namespace(ty: &Type) -> Value {
    let Type::Enum { variants, .. } = ty else {
        panic!("native enum namespace requires enum type")
    };
    Value::Record(
        variants
            .keys()
            .map(|tag| {
                (
                    tag.clone(),
                    Value::Variant {
                        ty: ty.clone().into(),
                        tag: tag.clone(),
                        fields: vec![].into(),
                    },
                )
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn union_normalization_rejects_invalid_values_even_when_primitive_types_match() {
        let invalid = [
            (
                Type::Color,
                Value::Color(Color::from([Fraction::from(2); 4])),
            ),
            (
                Type::Numeric(Unit::Number),
                Value::Number(Number {
                    value: Fraction::nan(),
                    unit: Unit::Number,
                }),
            ),
            (
                Type::List(Box::new(Type::Color), crate::ListLength::Unknown),
                Value::List(List::typed(
                    Type::Color,
                    vec![Value::Color(Color::from([Fraction::from(2); 4]))],
                )),
            ),
        ];
        for (ty, value) in invalid {
            let union = Type::union([ty, Type::String]).unwrap();
            assert!(
                value.with_type(&union).is_err(),
                "invalid runtime contents must not pass a union by their broad type alone"
            );
        }
    }
}
