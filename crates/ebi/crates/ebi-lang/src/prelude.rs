pub use crate::timing::Timing;
use crate::{native, native_types};
use ebi_core::{NativeEnum, Type, Unit as Dimension};

#[derive(Clone, Debug)]
pub struct Parameter {
    pub name: &'static str,
    pub ty: Type,
    pub required: bool,
}
pub(crate) fn parameter(name: &'static str, ty: Type, required: bool) -> Parameter {
    Parameter { name, ty, required }
}
pub(crate) type Evaluator = for<'a> fn(
    &str,
    &imbl::OrdMap<String, ebi_core::Value>,
    native::Context<'a>,
) -> Result<ebi_core::Value, String>;
pub(crate) type TypeRule = fn(&Builtin, &[Type]) -> Result<Type, String>;
#[derive(Clone, Copy, Debug)]
pub(crate) enum Execution {
    Host,
    Native(Evaluator),
    /// Watched asset reads must execute even when their argument values are unchanged.
    Source(Evaluator),
    /// Cheap accessors must not serialize/hash their entire input just to cache a lookup.
    Access(Evaluator),
    /// Higher-order list operations call declared functions through the runtime.
    List,
    CellAnimation,
    Read,
    Decode,
    Query,
    Assertion {
        required: bool,
    },
}
#[derive(Clone, Copy, Debug, Default)]
pub enum MarkupContent {
    #[default]
    Standard,
    Literal {
        parameter: &'static str,
        dedent: bool,
    },
}
#[derive(Clone, Debug)]
pub struct Builtin {
    pub name: &'static str,
    pub parameters: Vec<Parameter>,
    pub result: Type,
    /// Scene/assertion effects remain impure even when they consume zero timeline time.
    pub state_effect: bool,
    pub timing: Timing,
    pub content: MarkupContent,
    pub(crate) execute: Execution,
    pub(crate) check: TypeRule,
}
impl Builtin {
    pub(crate) fn pure(
        name: &'static str,
        parameters: Vec<Parameter>,
        result: Type,
        evaluate: Evaluator,
    ) -> Self {
        Self {
            name,
            parameters,
            result,
            state_effect: false,
            timing: Default::default(),
            content: Default::default(),
            execute: Execution::Native(evaluate),
            check: native_types::fixed,
        }
    }
    /// Capabilities arise from the one native execution registration, not a second name list.
    pub fn capabilities(&self) -> ebi_core::FnCapabilities {
        self.requirements(true)
    }
    fn requirements(&self, source_read: bool) -> ebi_core::FnCapabilities {
        let mut capabilities = ebi_core::FnCapabilities::default();
        if self.state_effect {
            capabilities.insert(ebi_core::FnCapability::Mut);
        }
        if matches!(self.execute, Execution::Read)
            || source_read && matches!(self.execute, Execution::Source(_))
        {
            capabilities.insert(ebi_core::FnCapability::Ref);
        }
        capabilities
    }
    /// Assertions are effect-polymorphic: a Bool is immediate validation, while a
    /// Predicate registers a visual contract. This rule is shared by compiler clients.
    pub fn capabilities_for_arguments<'a>(
        &self,
        actuals: impl IntoIterator<Item = &'a Type>,
    ) -> ebi_core::FnCapabilities {
        let actuals = actuals.into_iter().collect::<Vec<_>>();
        let source_read = self
            .parameters
            .iter()
            .position(|parameter| parameter.name == "src")
            .is_none_or(|index| {
                actuals
                    .get(index)
                    .is_none_or(|ty| !matches!(ty, Type::Unit | Type::Texture))
            });
        let mut capabilities = self.requirements(source_read);
        if matches!(self.execute, Execution::Assertion { .. })
            && !actuals
                .first()
                .copied()
                .is_some_and(|ty| ebi_core::TypeBound::Type(Box::new(Type::Bool)).accepts(ty))
        {
            capabilities.insert(ebi_core::FnCapability::Mut);
        }
        capabilities
    }
    pub(crate) fn uses_font_environment(&self) -> bool {
        self.result == Type::Font
            || self
                .parameters
                .iter()
                .any(|parameter| parameter.ty == Type::Font)
            || self.result == Type::Texture
                && self
                    .parameters
                    .iter()
                    .any(|parameter| parameter.ty == Type::Element)
    }
}

pub fn builtins() -> &'static [Builtin] {
    static BUILTINS: std::sync::OnceLock<Vec<Builtin>> = std::sync::OnceLock::new();
    BUILTINS.get_or_init(build_builtins)
}

/// Shared element layout and visual inputs. Specialized arguments declared later
/// override a shared name (for example Line.width remains stroke thickness).
pub(crate) fn element_parameters() -> Vec<Parameter> {
    use Type::*;
    let p = |name, ty| Parameter {
        name,
        ty,
        required: false,
    };
    let overflow = ebi_core::Overflow::ty();
    vec![
        p("id", String),
        p("position", Type::coordinates()),
        p("position_mode", ebi_core::PositionMode::ty()),
        p("x_align", ebi_core::Align::ty()),
        p("y_align", ebi_core::Align::ty()),
        p("fill", ebi_core::Paint::ty()),
        p("opacity", Numeric(Dimension::Number)),
        p("rotation", Numeric(Dimension::Angle)),
        p("scale", Numeric(Dimension::Number)),
        p("width", ebi_core::Layout::dimension_type()),
        p("height", ebi_core::Layout::dimension_type()),
        p("padding", Numeric(Dimension::Length)),
        p("gap", Numeric(Dimension::Length)),
        p("justify", ebi_core::Justify::ty()),
        p("align", ebi_core::Align::ty()),
        p("wrap", Bool),
        p("white_space", ebi_core::text::WhiteSpace::ty()),
        p("overflow_wrap", ebi_core::text::OverflowWrap::ty()),
        p("flex_direction", String),
        p("flex_grow", Numeric(Dimension::Number)),
        p("flex_shrink", Numeric(Dimension::Number)),
        p("flex_basis", ebi_core::Layout::dimension_type()),
        p("border_color", Color),
        p("border_width", Numeric(Dimension::Length)),
        p("overflow", overflow.clone()),
        p("overflow_x", overflow.clone()),
        p("overflow_y", overflow),
        p(
            "scroll",
            Type::union([
                List(
                    Box::new(Numeric(Dimension::Length)),
                    ebi_core::ListLength::Exact(2),
                ),
                List(
                    Box::new(Numeric(Dimension::Percent)),
                    ebi_core::ListLength::Exact(2),
                ),
            ])
            .expect("scroll units"),
        ),
    ]
}

fn build_builtins() -> Vec<Builtin> {
    use Type::*;
    let num = Numeric(Dimension::Number);
    let length = Numeric(Dimension::Length);
    let p = |name, ty, required| Parameter { name, ty, required };
    let mut out = vec![];
    crate::dataframe::register(&mut out);
    crate::templates::register(&mut out);
    crate::voxel::register(&mut out);
    crate::textures::register(&mut out);
    let mut add = |name, parameters, result, state_effect, execute, check| {
        out.push(Builtin {
            name,
            parameters,
            result,
            state_effect,
            timing: Default::default(),
            content: Default::default(),
            execute,
            check,
        })
    };
    for operation in [
        ebi_core::code::values::Native::Color,
        ebi_core::code::values::Native::Font,
    ] {
        let (parameters, result) = operation.signature();
        add(
            operation.name(),
            parameters
                .into_iter()
                .map(|(name, ty, required)| p(name, ty, required))
                .collect(),
            result,
            false,
            Execution::Native(native::configuration),
            native_types::fixed,
        );
    }
    add(
        "Fraction",
        vec![
            p("numerator", num.clone(), false),
            p("denominator", num.clone(), false),
        ],
        Fraction,
        false,
        Execution::Native(native::fraction),
        native_types::fixed,
    );
    for &(name, function) in ebi_core::math::linear::LIST_FUNCTIONS {
        let argument = function.argument_type();
        let parameters = ["a", "b"]
            .into_iter()
            .take(function.arity())
            .map(|name| p(name, argument.clone(), true))
            .collect();
        let result = function
            .result_type(&vec![argument; function.arity()])
            .expect("registered numeric List signature");
        add(
            name,
            parameters,
            result,
            false,
            Execution::Native(native::list_math),
            native_types::list_math,
        );
    }
    let common = element_parameters;
    let mut params = common();
    params.extend([
        p(
            "children",
            List(Box::new(Element), ebi_core::ListLength::Unknown),
            false,
        ),
        p(
            "radius",
            Type::union([length.clone(), String]).expect("corner radius"),
            false,
        ),
    ]);
    add(
        "Box",
        params,
        Element,
        false,
        Execution::Native(native::element),
        native_types::fixed,
    );
    let mut params = common();
    params.extend([
        p(
            "end",
            List(
                Box::new(Numeric(Dimension::Length)),
                ebi_core::ListLength::Exact(2),
            ),
            true,
        ),
        p("width", length.clone(), false),
    ]);
    add(
        "Line",
        params,
        Element,
        false,
        Execution::Native(native::element),
        native_types::fixed,
    );
    let mut params = common();
    params.push(p(
        "points",
        List(
            Box::new(List(
                Box::new(Numeric(Dimension::Length)),
                ebi_core::ListLength::Exact(2),
            )),
            ebi_core::ListLength::Unknown,
        ),
        true,
    ));
    add(
        "Polygon",
        params,
        Element,
        false,
        Execution::Native(native::element),
        native_types::fixed,
    );
    let mut params = vec![p("text", String, true), p("font", Font, false)];
    params.extend(common());
    params.push(p("font_size", length.clone(), false));
    for name in ["Text", "Label"] {
        add(
            name,
            params.clone(),
            Element,
            false,
            Execution::Native(native::element),
            native_types::fixed,
        );
    }
    add(
        "bg",
        vec![p("color", Color, true)],
        Unit,
        true,
        Execution::Native(native::bg),
        native_types::fixed,
    );
    add(
        "read",
        vec![p("path", String, true)],
        Unknown,
        false,
        Execution::Read,
        native_types::fixed,
    );
    add(
        "Data",
        vec![p("value", Unknown, true)],
        Data,
        false,
        Execution::Native(native::data),
        native_types::fixed,
    );
    add(
        "decode",
        vec![p("value", Unknown, true)],
        Unknown,
        false,
        Execution::Decode,
        native_types::fixed,
    );
    add(
        "query",
        vec![
            p(
                "sql",
                Type::union([Template, Sql]).expect("distinct query inputs"),
                true,
            ),
            p("tables", Unknown, false),
        ],
        Unknown,
        false,
        Execution::Query,
        native_types::fixed,
    );
    add(
        "keys",
        vec![p("value", Unknown, true)],
        List(Box::new(String), ebi_core::ListLength::Unknown),
        false,
        Execution::Access(native::keys),
        native_types::keys,
    );
    add(
        "len",
        vec![p("items", Unknown, true)],
        num.clone(),
        false,
        Execution::Access(native::len),
        native_types::len,
    );
    add(
        "range",
        vec![
            p("end", num.clone(), true),
            p("start", num.clone(), false),
            p("step", num.clone(), false),
        ],
        List(Box::new(num.clone()), ebi_core::ListLength::Unknown),
        false,
        Execution::Native(native::range),
        native_types::fixed,
    );
    add(
        "get",
        vec![
            p("items", Unknown, true),
            p("index", Type::Union(vec![String, num.clone()]), true),
        ],
        Unknown,
        false,
        Execution::Access(native::get),
        native_types::get,
    );
    add(
        "Some",
        vec![p("value", Unknown, true)],
        Unknown,
        false,
        Execution::Access(native::some),
        native_types::some,
    );
    add(
        "unwrap",
        vec![p("option", Unknown, true), p("default", Unknown, true)],
        Unknown,
        false,
        Execution::Access(native::unwrap),
        native_types::unwrap,
    );
    add(
        "str",
        vec![
            p("value", Unknown, true),
            p("format", String, false),
            p("conversion", String, false),
        ],
        String,
        false,
        Execution::Native(native::str),
        native_types::fixed,
    );
    for cast in ebi_core::math::cast::Cast::EXPLICIT {
        add(
            cast.name(),
            vec![p("value", cast.input_type(), true)],
            cast.result_type(),
            false,
            Execution::Native(native::cast),
            native_types::fixed,
        );
    }
    add(
        "assert",
        vec![
            p("condition", Unknown, true),
            p("message", String, false),
            p("at", Type::Numeric(ebi_core::Unit::Duration), false),
        ],
        Unit,
        false,
        Execution::Assertion { required: true },
        native_types::assertion,
    );
    add(
        "check",
        vec![
            p("condition", Unknown, true),
            p("message", String, false),
            p("at", Type::Numeric(ebi_core::Unit::Duration), false),
        ],
        Unit,
        true,
        Execution::Assertion { required: false },
        native_types::assertion,
    );
    for name in [
        "above", "below", "left_of", "right_of", "overlaps", "disjoint", "contains", "touches",
    ] {
        add(
            name,
            vec![
                p("a", Element, true),
                p("b", Element, true),
                p("gap", length.clone(), false),
            ],
            Type::Predicate,
            false,
            Execution::Native(native::relationship),
            native_types::fixed,
        );
    }
    add(
        "always",
        vec![p("condition", Type::Predicate, true)],
        Type::Predicate,
        false,
        Execution::Native(native::always),
        native_types::fixed,
    );
    add(
        "inside_canvas",
        vec![p("element", Element, true)],
        Type::Predicate,
        false,
        Execution::Native(native::relationship),
        native_types::fixed,
    );
    let frame_type = Type::RefinedNumeric(ebi_core::math::domain::NumericDomain::all(
        Dimension::Number,
        true,
    ));
    let rate_type = Type::Numeric(Dimension::Rate);
    add(
        "frame_index",
        vec![
            p("time", Type::Numeric(Dimension::Duration), true),
            p("fps", rate_type.clone(), true),
        ],
        frame_type.clone(),
        false,
        Execution::Native(native::timecode),
        native_types::fixed,
    );
    for (name, result) in [
        ("timecode", Type::String),
        (
            "timecode_parts",
            Type::Record(
                native::TIMECODE_FIELDS
                    .into_iter()
                    .map(|field| (field.into(), frame_type.clone()))
                    .collect(),
            ),
        ),
    ] {
        add(
            name,
            vec![
                p("frame", num.clone(), true),
                p("fps", rate_type.clone(), true),
                p("drop_frame", Type::Bool, false),
            ],
            result,
            false,
            Execution::Native(native::timecode),
            native_types::fixed,
        );
    }
    add(
        "lerp",
        vec![
            p("a", Unknown, true),
            p("b", Unknown, true),
            p("progress", num.clone(), true),
        ],
        Unknown,
        false,
        Execution::Native(native::lerp),
        native_types::lerp,
    );
    for function in ebi_core::math::functions::functions() {
        let argument = function.argument_type();
        add(
            function.name,
            function
                .parameters
                .iter()
                .map(|(name, required)| p(name, argument.clone(), *required))
                .collect(),
            num.clone(),
            false,
            Execution::Native(native::math_function),
            native_types::math,
        );
    }
    out.extend(crate::charts::builtins(common()));
    crate::code_view::register(&mut out, common());
    crate::media::register(&mut out);
    crate::colors::register(&mut out);
    out.extend(crate::utilities::builtins());
    crate::lists::register(&mut out);
    crate::animation_plan::register(&mut out);
    for builtin in &mut out {
        finalize(builtin);
    }
    out
}

pub(crate) fn finalize(builtin: &mut Builtin) {
    let mut names = std::collections::BTreeSet::new();
    builtin.parameters.reverse();
    builtin
        .parameters
        .retain(|parameter| names.insert(parameter.name));
    builtin.parameters.reverse();
}

/// All native declarations, including receiver methods, from their owning registries.
pub fn all_builtins() -> impl Iterator<Item = &'static Builtin> {
    builtins()
        .iter()
        .chain(
            crate::animations::definitions()
                .iter()
                .map(|definition| &definition.builtin),
        )
        .chain(crate::dataframe::methods())
        .chain(crate::animation_plan::methods())
        .chain(crate::code_view::methods().iter())
        .chain(crate::scrolling::methods().iter())
        .chain(crate::voxel::methods().iter())
        .chain(crate::colors::methods().iter())
        .chain(crate::textures::methods().iter())
        .chain(
            crate::list_functions::definitions()
                .iter()
                .map(|definition| &definition.builtin),
        )
}

pub fn builtin(name: &str) -> Option<&'static Builtin> {
    static INDEX: std::sync::OnceLock<std::collections::BTreeMap<&'static str, &'static Builtin>> =
        std::sync::OnceLock::new();
    INDEX
        .get_or_init(|| {
            all_builtins()
                .map(|builtin| (builtin.name, builtin))
                .collect()
        })
        .get(name)
        .copied()
}

pub fn methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    crate::animation_plan::methods_for(receiver)
        .chain(crate::animations::methods_for(receiver))
        .chain(crate::dataframe::methods_for(receiver))
        .chain(crate::code_view::methods_for(receiver))
        .chain(crate::scrolling::methods_for(receiver))
        .chain(crate::list_functions::methods_for(receiver))
        .chain(crate::voxel::methods_for(receiver))
        .chain(crate::colors::methods_for(receiver))
        .chain(crate::textures::methods_for(receiver))
}

#[derive(Clone)]
pub enum TypeDefinition {
    Plain(Type),
    List,
    Container(fn(Box<Type>) -> Type),
    Bound(ebi_core::TypeBound),
}
impl TypeDefinition {
    pub fn instantiate(&self, args: Vec<Type>) -> Result<Type, String> {
        match (self, args.as_slice()) {
            (Self::Plain(ty), []) => Ok(ty.clone()),
            (Self::List,[inner])=>Ok(Type::List(Box::new(inner.clone()),ebi_core::ListLength::Unknown)),
            (Self::Container(build), [inner]) => Ok(build(Box::new(inner.clone()))),
            (Self::Plain(_), _) => Err("takes no type arguments".into()),
            (Self::Container(_), _) => Err("requires exactly one type argument".into()),
            (Self::List,_)=>Err("requires an element type and optional nonnegative integer length: List<Number> or List<Number,3>".into()),
            (Self::Bound(_), _) => Err("is a generic constraint, not a value type".into()),
        }
    }
}
pub fn types() -> &'static std::collections::BTreeMap<&'static str, TypeDefinition> {
    static TYPES: std::sync::OnceLock<std::collections::BTreeMap<&'static str, TypeDefinition>> =
        std::sync::OnceLock::new();
    TYPES.get_or_init(|| {
        use TypeDefinition::*;
        let mut out = std::collections::BTreeMap::new();
        for (name, ty) in [
            ("Number", Type::Numeric(Dimension::Number)),
            ("Int", ebi_core::math::cast::Cast::Int.result_type()),
            ("Length", Type::Numeric(Dimension::Length)),
            ("Duration", Type::Numeric(Dimension::Duration)),
            ("Angle", Type::Numeric(Dimension::Angle)),
            ("Rate", Type::Numeric(Dimension::Rate)),
            ("Percent", Type::Numeric(Dimension::Percent)),
            ("Bool", Type::Bool),
            ("String", Type::String),
            ("Template", Type::Template),
            ("Sql", Type::Sql),
            ("SqlIdent", Type::SqlIdent),
            ("Color", Type::Color),
            ("Align", ebi_core::Align::ty()),
            ("Justify", ebi_core::Justify::ty()),
            ("Fraction", Type::Fraction),
            ("VoxelGrid", Type::VoxelGrid),
            ("VoxelMaterial", Type::VoxelMaterial),
            ("Texture", Type::Texture),
            ("VoxelLayout", Type::VoxelLayout),
            ("Density", Type::Density),
            ("Random", Type::Random),
            ("Element", Type::Element),
            ("Font", Type::Font),
            ("Data", Type::Data),
            ("Dict", Type::Dict),
            ("Unit", Type::Unit),
            ("Animation", Type::Animation),
            ("Forever", Type::Forever),
            ("Predicate", Type::Predicate),
        ] {
            out.insert(name, Plain(ty));
        }
        for builtin in builtins().iter().filter(|b| b.result == Type::Element) {
            out.insert(builtin.name, Plain(Type::Element));
        }
        // Record-valued constructors also provide usable structural type names.
        // Keep these aliases derived from the constructor registry.
        for builtin in builtins().iter().filter(|builtin| {
            builtin.name.starts_with(char::is_uppercase)
                && matches!(builtin.result, Type::Record(_))
        }) {
            out.insert(builtin.name, Plain(builtin.result.clone()));
        }
        out.insert("List", List);
        out.insert(
            "DataFrame",
            Container(|row| Type::DataFrame {
                row,
                groups: Vec::new(),
            }),
        );
        out.insert("Series", Container(Type::Series));
        out.insert("Curve", Container(Type::Curve));
        out.insert("Array", Container(Type::Array));
        out.insert("Option", Container(Type::Option));
        for (name, bound) in [
            ("Numeric", ebi_core::TypeBound::Numeric),
            ("Readable", ebi_core::TypeBound::Readable),
            ("Reflectable", ebi_core::TypeBound::Reflectable),
        ] {
            out.insert(name, Bound(bound));
        }
        out
    })
}
pub fn values() -> &'static std::collections::BTreeMap<&'static str, ebi_core::Value> {
    static VALUES: std::sync::OnceLock<std::collections::BTreeMap<&'static str, ebi_core::Value>> =
        std::sync::OnceLock::new();
    VALUES.get_or_init(|| {
        let mut out = std::collections::BTreeMap::new();
        out.insert("forever", ebi_core::Value::Forever);
        for (name, definition) in types() {
            if let TypeDefinition::Plain(ty @ Type::Enum { .. }) = definition {
                out.insert(*name, ebi_core::enum_namespace(ty));
            }
        }
        for (name, value) in ebi_core::math::functions::CONSTANTS {
            out.insert(
                *name,
                ebi_core::Value::Number(ebi_core::Number {
                    value: ebi_core::math::from_f64(*value)
                        .expect("native math constant must be representable"),
                    unit: Dimension::Number,
                }),
            );
        }
        out
    })
}
pub fn protected(name: &str) -> bool {
    types().contains_key(name)
        || builtin(name).is_some()
        || values().contains_key(name)
        || crate::parser::Keyword::from_name(name).is_some()
}
