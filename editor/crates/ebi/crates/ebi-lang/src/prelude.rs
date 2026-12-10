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
pub(crate) fn corner_radius_parameter() -> Parameter {
    parameter(
        "radius",
        Type::union([
            Type::Numeric(Dimension::Length),
            Type::StringLiteral("full".into()),
        ])
        .expect("corner radius"),
        false,
    )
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
    /// Pure collection operations that reuse persistent inputs without hashing them.
    Collection(Evaluator),
    /// Higher-order list operations call declared functions through the runtime.
    List,
    /// Sample a pure plotting callback using the checked Ebi evaluator.
    Plot {
        cache_expressions: bool,
    },
    Shader {
        target: crate::textures::ShaderTarget,
    },
    CellAnimation,
    Read,
    Font,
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
    /// Markdown with the same optional doc tags as Ebi function comments.
    pub documentation: &'static str,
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
        documentation: &'static str,
        parameters: Vec<Parameter>,
        result: Type,
        evaluate: Evaluator,
    ) -> Self {
        Self {
            name,
            documentation,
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
        if matches!(self.execute, Execution::Read | Execution::Font)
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
                    .is_none_or(|ty| !matches!(ty, Type::Unit | Type::Texture | Type::Shader))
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
        p("effects", ebi_core::effect::list_type()),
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
        p("flex_direction", Type::string_choices(["row", "column"])),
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
    crate::math::random::register(&mut out);
    crate::curves::register(&mut out);
    crate::textures::register(&mut out);
    out.extend(ebi_core::effect::Op::ALL.into_iter().map(|operation| {
        native::configuration_builtin(ebi_core::code::values::Native::Effect(operation))
    }));
    out.extend(
        ebi_core::material::Op::ALL
            .into_iter()
            .filter(|operation| *operation != ebi_core::material::Op::Shader)
            .map(|operation| {
                native::configuration_builtin(ebi_core::code::values::Native::Material(operation))
            }),
    );
    let mut add = |name, documentation, parameters, result, state_effect, execute, check| {
        out.push(Builtin {
            name,
            documentation,
            parameters,
            result,
            state_effect,
            timing: Default::default(),
            content: Default::default(),
            execute,
            check,
        })
    };
    let color = ebi_core::code::values::Native::Color;
    let (parameters, result) = color.signature();
    add(
        color.name(),
        color.documentation(),
        parameters
            .into_iter()
            .map(|(name, ty, required)| p(name, ty, required))
            .collect(),
        result,
        false,
        Execution::Native(native::configuration),
        native_types::fixed,
    );
    add(
        "Font",
        "Load a font file or an ordered list of Google/system font families.",
        vec![p(
            "source",
            Type::union([
                String,
                Type::List(Box::new(String), ebi_core::ListLength::Unknown),
            ])
            .expect("font input union"),
            true,
        )],
        Font,
        false,
        Execution::Font,
        native_types::fixed,
    );
    add(
        "Fraction",
        "Construct an exact rational number from an integer numerator and a nonzero integer denominator.",
        vec![
            p("numerator", num.clone(), false),
            p("denominator", num.clone(), false),
        ],
        Fraction,
        false,
        Execution::Native(native::fraction),
        native_types::fixed,
    );
    for &(name, function, documentation) in ebi_core::math::linear::LIST_FUNCTIONS {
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
            documentation,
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
        corner_radius_parameter(),
        p("corner_style", ebi_core::CornerStyle::ty(), false),
        p("material", ebi_core::Material::ty(), false),
    ]);
    add(
        "Box",
        "A rectangular element and layout container. Use children to compose horizontal, vertical, or overlaid layouts.",
        params,
        Element,
        false,
        Execution::Native(native::element),
        native_types::fixed,
    );
    use ebi_core::{math::path, paint::StrokeStyle};
    let mut params = vec![
        p("start", path::point_type(), true),
        p("segments", path::segments_type(), true),
    ];
    params.extend(common());
    params
        .iter_mut()
        .find(|parameter| parameter.name == "width")
        .expect("element width")
        .ty = length.clone();
    params.extend([
        p("closed", Bool, false),
        p(
            "cap",
            Type::string_choices(StrokeStyle::CAPS.map(|(name, _)| name)),
            false,
        ),
        p(
            "join",
            Type::string_choices(StrokeStyle::JOINS.map(|(name, _)| name)),
            false,
        ),
    ]);
    add(
        "Path",
        "Draw a continuous stroke of connected straight and circular segments.",
        params,
        Element,
        false,
        Execution::Native(native::element),
        native_types::fixed,
    );
    let mut params = vec![p("text", String, true), p("font", Font, false)];
    params.extend(common());
    params.push(p("font_size", length.clone(), false));
    params.push(p("font_weight", Numeric(Dimension::Number), false));
    params.push(p("cursors", ebi_core::text::Cursor::list_type(), false));
    add(
        "Text",
        concat!(
            "Render styled text with font, wrapping, and layout options.\n",
            "@param font Font used to draw the text. Use Font with a file path or an ordered list of font families.\n",
            "@param font_size Size of the glyphs in points.\n",
            "@param font_weight Weight from 1 to 1000. Regular is 400 and bold is 700."
        ),
        params,
        Element,
        false,
        Execution::Native(native::element),
        native_types::fixed,
    );
    add(
        "bg",
        "Set the scene background color. Accepts a color signal.",
        vec![p("color", Color, true)],
        Unit,
        true,
        Execution::Native(native::bg),
        native_types::fixed,
    );
    add(
        "read",
        "Read a supported structured data file relative to the Ebi source.",
        vec![p("path", String, true)],
        Unknown,
        false,
        Execution::Read,
        native_types::fixed,
    );
    add(
        "Data",
        "Represent structured data that can be read, decoded, or used for typed conversion.",
        vec![p("value", Unknown, true)],
        Data,
        false,
        Execution::Native(native::data),
        native_types::fixed,
    );
    add(
        "decode",
        "Decode structured data into the expected Ebi type.",
        vec![p("value", Unknown, true)],
        Unknown,
        false,
        Execution::Decode,
        native_types::fixed,
    );
    add(
        "query",
        "Run a SQL query against named in-memory DataFrames.",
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
        "Return the string keys of a Dict or object Data. Also available as a receiver method.",
        vec![p("value", Unknown, true)],
        List(Box::new(String), ebi_core::ListLength::Unknown),
        false,
        Execution::Access(native::keys),
        native_types::keys,
    );
    add(
        "len",
        ebi_core::code::values::Native::Len.documentation(),
        vec![p("items", Unknown, true)],
        num.clone(),
        false,
        Execution::Access(native::configuration),
        native_types::len,
    );
    add(
        "range",
        "Generate ascending or descending integer values with an exclusive end and optional start and step.",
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
        "Look up a list or array item by its zero-based index, or a Dict or Data item by its key or index. Returns an Option. Also available as a receiver method.",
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
        "Wrap a value in a present Option.",
        vec![p("value", Unknown, true)],
        Unknown,
        false,
        Execution::Access(native::some),
        native_types::some,
    );
    add(
        "unwrap",
        "Extract a present Option value, or use the supplied fallback for an absent Option. Also available as a receiver method.",
        vec![p("option", Unknown, true), p("default", Unknown, true)],
        Unknown,
        false,
        Execution::Access(native::unwrap),
        native_types::unwrap,
    );
    add(
        "str",
        "Format a value into text, optionally using an Ebi format specifier. Durations retain units, for example `1s500ms`.",
        vec![
            p("value", Unknown, true),
            p("format", String, false),
            p(
                "conversion",
                Type::string_choices(ebi_core::math::format::CONVERSIONS),
                false,
            ),
        ],
        String,
        false,
        Execution::Native(native::str),
        native_types::fixed,
    );
    for (cast, name, fallible, documentation, fallible_docs) in ebi_core::math::cast::Cast::EXPLICIT
    {
        for (name, documentation, fallible) in [
            (name, documentation, false),
            (fallible, fallible_docs, true),
        ] {
            add(
                name,
                documentation,
                vec![p("value", cast.input_type(), true)],
                cast.function_result(fallible),
                false,
                Execution::Native(native::cast),
                native_types::fixed,
            );
        }
    }
    add(
        "assert",
        "Validate a Boolean condition or scene predicate and report the supplied message when it fails.",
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
        "Report a nonfatal diagnostic when a Boolean condition or scene predicate fails.",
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
    for (name, documentation) in [
        (
            "above",
            "Build a layout predicate requiring one element to lie above another with the optional gap.",
        ),
        (
            "below",
            "Build a layout predicate requiring one element to lie below another with the optional gap.",
        ),
        (
            "left_of",
            "Build a layout predicate requiring one element to lie left of another with the optional gap.",
        ),
        (
            "right_of",
            "Build a layout predicate requiring one element to lie right of another with the optional gap.",
        ),
        (
            "overlaps",
            "Build a layout predicate requiring two elements' bounds to intersect.",
        ),
        (
            "disjoint",
            "Build a layout predicate requiring two elements to remain separated.",
        ),
        (
            "contains",
            "Build a layout predicate requiring the first element to enclose the second with the optional inset.",
        ),
        (
            "touches",
            "Build a layout predicate requiring two bounds to touch within the specified tolerance.",
        ),
    ] {
        add(
            name,
            documentation,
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
        "Require the scene predicate to hold over the animation interval.",
        vec![p("condition", Type::Predicate, true)],
        Type::Predicate,
        false,
        Execution::Native(native::always),
        native_types::fixed,
    );
    add(
        "inside_canvas",
        "Build a predicate requiring an element to fit within the scene canvas.",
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
        "Convert elapsed time at the given frame rate into a zero-based frame index.",
        vec![
            p("time", Type::Numeric(Dimension::Duration), true),
            p("fps", rate_type.clone(), true),
        ],
        frame_type.clone(),
        false,
        Execution::Native(native::timecode),
        native_types::fixed,
    );
    for (name, documentation, result) in [
        (
            "timecode",
            "Format a frame index as timecode at the given frame rate, with optional drop-frame numbering.",
            Type::String,
        ),
        (
            "timecode_parts",
            "Return the hours, minutes, seconds, and frame fields of a timecode.",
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
            documentation,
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
        "Interpolate from a to b at the requested progress.",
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
            function.documentation,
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
    out.extend(crate::spatial::builtins());
    crate::code_view::register(&mut out, common());
    crate::latex::register(&mut out, common());
    crate::media::register(&mut out);
    crate::colors::register(&mut out);
    out.extend(crate::utilities::builtins());
    crate::lists::register(&mut out);
    crate::collections::register(&mut out);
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

fn string_methods() -> &'static [Builtin] {
    static METHODS: std::sync::OnceLock<Vec<Builtin>> = std::sync::OnceLock::new();
    METHODS.get_or_init(|| {
        ebi_core::math::string::Op::ALL
            .into_iter()
            .map(|operation| {
                let (parameters, result) = operation.signature();
                Builtin::pure(
                    operation.name(),
                    operation.documentation(),
                    parameters
                        .into_iter()
                        .map(|(name, ty, required)| Parameter { name, ty, required })
                        .collect(),
                    result,
                    native::configuration,
                )
            })
            .collect()
    })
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
        .chain(crate::math::random::methods())
        .chain(crate::curves::methods().iter())
        .chain(crate::charts::methods())
        .chain(crate::colors::methods().iter())
        .chain(crate::textures::methods().iter())
        .chain(string_methods())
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

pub(crate) fn qualified_builtin(expr: &crate::ast::Expr) -> Option<&'static Builtin> {
    use crate::ast::ExprKind;
    let ExprKind::Member(base, name) = &expr.kind else {
        return None;
    };
    let ExprKind::Name(namespace) = &base.kind else {
        return None;
    };
    qualified_builtin_member(namespace, name)
}

pub(crate) fn qualified_builtin_member(namespace: &str, name: &str) -> Option<&'static Builtin> {
    qualified_builtins(namespace).find(|builtin| builtin.name.rsplit('.').next() == Some(name))
}

pub(crate) fn qualified_builtins(namespace: &str) -> impl Iterator<Item = &'static Builtin> {
    static QUALIFIED: std::sync::OnceLock<Vec<(&'static str, &'static Builtin)>> =
        std::sync::OnceLock::new();
    QUALIFIED
        .get_or_init(|| {
            builtins()
                .iter()
                .filter_map(|builtin| {
                    let (owner, _) = builtin.name.rsplit_once('.')?;
                    Some((owner, builtin))
                })
                .collect()
        })
        .iter()
        .filter_map(move |(owner, builtin)| (*owner == namespace).then_some(*builtin))
}

// These methods use the same registry entries as the free functions. Method
// dispatch supplies the receiver as their first positional argument.
fn value_methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    let accessors: &[&str] = match receiver {
        Type::List(..) | Type::Array(_) => &["get"],
        Type::Dict | Type::Data => &["get", "keys"],
        Type::Option(_) => &["unwrap"],
        _ => &[],
    };
    native_types::has_length(receiver)
        .then_some("len")
        .into_iter()
        .chain(accessors.iter().copied())
        .chain(
            crate::collections::DICT_METHODS
                .iter()
                .copied()
                .filter(move |_| matches!(receiver, Type::Dict)),
        )
        .chain(crate::lists::edit_names().filter(move |_| matches!(receiver, Type::List(..))))
        .map(|name| builtin(name).expect("registered value method"))
}

pub fn methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    crate::animation_plan::methods_for(receiver)
        .chain(crate::animations::methods_for(receiver))
        .chain(crate::dataframe::methods_for(receiver))
        .chain(crate::code_view::methods_for(receiver))
        .chain(crate::scrolling::methods_for(receiver))
        .chain(crate::list_functions::methods_for(receiver))
        .chain(
            crate::math::random::methods()
                .iter()
                .filter(move |_| Type::Random.accepts(receiver)),
        )
        .chain(crate::curves::methods_for(receiver))
        .chain(crate::charts::methods_for(receiver))
        .chain(crate::colors::methods_for(receiver))
        .chain(crate::textures::methods_for(receiver))
        .chain(value_methods_for(receiver))
        .chain(
            string_methods()
                .iter()
                .filter(move |_| Type::String.accepts(receiver)),
        )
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
pub struct Declaration<T> {
    pub value: T,
    pub documentation: &'static str,
}

impl<T> Declaration<T> {
    const fn new(value: T, documentation: &'static str) -> Self {
        Self {
            value,
            documentation,
        }
    }
}

pub struct TypeDeclaration {
    pub definition: TypeDefinition,
    pub documentation: &'static str,
    pub variants: &'static [(&'static str, &'static str)],
}

impl TypeDeclaration {
    pub(crate) fn variant(&self, name: &str) -> Option<(&'static str, &'static str)> {
        self.variants
            .iter()
            .copied()
            .find(|(variant, _)| *variant == name)
    }

    fn new(definition: TypeDefinition, documentation: &'static str) -> Self {
        Self {
            definition,
            documentation,
            variants: &[],
        }
    }

    fn enumeration<E: NativeEnum>() -> Self {
        Self {
            definition: TypeDefinition::Plain(E::ty()),
            documentation: E::DOCUMENTATION,
            variants: E::VARIANT_DOCUMENTATION,
        }
    }
}

pub fn types() -> &'static std::collections::BTreeMap<&'static str, TypeDeclaration> {
    static TYPES: std::sync::OnceLock<std::collections::BTreeMap<&'static str, TypeDeclaration>> =
        std::sync::OnceLock::new();
    TYPES.get_or_init(|| {
        use TypeDefinition::*;
        let mut out = std::collections::BTreeMap::new();
        for (name, definition, documentation) in [
            ("Number", Plain(Type::Numeric(Dimension::Number)), "A unitless numeric value. In a Duration parameter its magnitude represents seconds."),
            ("Int", Plain(ebi_core::math::cast::Cast::Int.result_type()), "A unitless number constrained to integer values."),
            ("Length", Plain(Type::Numeric(Dimension::Length)), "A spatial measurement, for example `24pt` or `32px`."),
            ("Angle", Plain(Type::Numeric(Dimension::Angle)), "An angle written with units, for example `90deg`."),
            ("Rate", Plain(Type::Numeric(Dimension::Rate)), "A frequency, for example a frame rate written in frames per second."),
            ("Percent", Plain(Type::Numeric(Dimension::Percent)), "A percentage written with a percent sign, such as `50%`."),
            ("Bool", Plain(Type::Bool), "A logical value, either `true` or `false`."),
            ("String", Plain(Type::String), "UTF-8 text. Use `/` between strings to join native filesystem path components."),
            ("Easing", Plain(ebi_core::easing_type()), "The easing curve used by a timed animation."),
            ("EditAnimation", Plain(ebi_core::code::view::PatchAnimation::ty()), "How Text and Code animate an edit."),
            ("CodeLanguage", Plain(ebi_core::code::Language::ty()), "The language used to highlight a Code block."),
            ("Template", Plain(Type::Template), "Interpolated text with structured values and format specifications."),
            ("Element", Plain(Type::Element), "A visual node placed in the scene and optionally animated."),
            ("Dict", Plain(Type::Dict), "A dictionary of structured data indexed by string keys."),
            ("Unit", Plain(Type::Unit), "The type of an operation that yields no value."),
            ("Forever", Plain(Type::Forever), "The type of `forever`, used for unbounded repetition."),
            ("Predicate", Plain(Type::Predicate), "A scene relationship that can be verified during animation preparation."),
            ("List", List, "A persistent ordered collection. Use `List<T, N>` to require exactly N items."),
            ("Series", Container(Type::Series), "A typed column of table data."),
            ("Array", Container(Type::Array), "A typed array whose length is determined at runtime."),
            ("Option", Container(Type::Option), "A value that can be present as `Some(value)` or absent."),
            ("Numeric", Bound(ebi_core::TypeBound::Numeric), "A generic constraint for numbers, optionally with a unit."),
            ("Readable", Bound(ebi_core::TypeBound::Readable), "A generic constraint for types that can be decoded from structured data."),
            ("Reflectable", Bound(ebi_core::TypeBound::Reflectable), "A generic constraint for types usable as reflected editor inputs."),
        ] {
            out.insert(name, TypeDeclaration::new(definition, documentation));
        }
        out.insert("Object3D", TypeDeclaration::new(Plain(ebi_core::math::projection::Series::object_type()), "An object in a Scene3D, such as a solid, mesh, or plotted surface."));
        out.insert("Material", TypeDeclaration::new(Plain(ebi_core::Material::ty()), "A surface or visual effect drawn on a Box."));
        out.insert("Effect", TypeDeclaration::new(Plain(ebi_core::effect::ty().as_ref().clone()), "A GPU filter applied to the resolved pixels of an element."));
        out.insert("Shader", TypeDeclaration::new(
            Plain(Type::Shader),
            "A shader whose texture resolution is set by the Image that displays it.",
        ));
        out.insert("VertexContext", TypeDeclaration::new(
            Plain(crate::textures::mesh_context(ebi_core::math::mesh_shader::Stage::Vertex)),
            "The object-space position and normal of a mesh vertex."));
        out.insert("FragmentContext", TypeDeclaration::new(
            Plain(crate::textures::mesh_context(ebi_core::math::mesh_shader::Stage::Fragment)),
            "The interpolated object-space position and normal of a mesh fragment, and its approximate pixel footprint as a length."));
        out.insert("MeshIndex", TypeDeclaration::new(
            Plain(crate::textures::mesh_context(ebi_core::math::mesh_shader::Stage::GenerateVertices)),
            "The output index and vertex and triangle counts for a GPU mesh generator."));
        out.insert("MeshVertex", TypeDeclaration::new(
            Plain(crate::textures::ShaderTarget::Mesh(ebi_core::math::mesh_shader::Stage::GenerateVertices).result()),
            "The object-space position and normal produced by a mesh generator."));
        out.insert("ShaderContext", TypeDeclaration::new(
            Plain(crate::textures::context_type()),
            "The current texel's normalized coordinates u, v, and uv, the texture resolution in pixels, the width-to-height aspect ratio, and the Ebi viewport DPI.",
        ));
        out.insert("Align", TypeDeclaration::enumeration::<ebi_core::Align>());
        out.insert("Justify", TypeDeclaration::enumeration::<ebi_core::Justify>());
        for (name, definition) in [
            ("Duration", Plain(Type::Numeric(Dimension::Duration))),
            ("Sql", Plain(Type::Sql)),
            ("SqlIdent", Plain(Type::SqlIdent)),
            ("Color", Plain(Type::Color)),
            ("Fraction", Plain(Type::Fraction)),
            ("Texture", Plain(Type::Texture)),
            ("Random", Plain(Type::Random)),
            ("Font", Plain(Type::Font)),
            ("Data", Plain(Type::Data)),
            ("Animation", Plain(Type::Animation)),
            ("DataFrame", Container(|row| Type::DataFrame { row, groups: Vec::new() })),
            ("Curve", Container(Type::Curve)),
        ] {
            let documentation = builtin(name).expect("declared native constructor").documentation;
            out.insert(name, TypeDeclaration::new(definition, documentation));
        }
        for builtin in builtins().iter().filter(|builtin| {
            builtin.result == Type::Element
                || builtin.name.starts_with(char::is_uppercase) && matches!(builtin.result, Type::Record(_))
        }) {
            out.insert(builtin.name, TypeDeclaration::new(Plain(builtin.result.clone()), builtin.documentation));
        }
        out
    })
}

pub fn values() -> &'static std::collections::BTreeMap<&'static str, Declaration<ebi_core::Value>> {
    static VALUES: std::sync::OnceLock<
        std::collections::BTreeMap<&'static str, Declaration<ebi_core::Value>>,
    > = std::sync::OnceLock::new();
    VALUES.get_or_init(|| {
        let mut out = std::collections::BTreeMap::new();
        out.insert(
            "forever",
            Declaration::new(
                ebi_core::Value::Forever,
                "Repeat an animation without a fixed final cycle.",
            ),
        );
        for (name, declaration) in types() {
            if let TypeDefinition::Plain(ty @ Type::Enum { variants, .. }) = &declaration.definition
                && variants.values().all(Vec::is_empty)
            {
                out.insert(
                    *name,
                    Declaration::new(ebi_core::enum_namespace(ty), declaration.documentation),
                );
            }
        }
        let pi = ebi_core::math::functions::approximate(std::f64::consts::PI)
            .expect("pi must be representable");
        for &(name, value, documentation) in ebi_core::math::functions::CONSTANTS {
            let value = match name {
                "PI" => pi,
                "TAU" => pi * ebi_core::Fraction::from(2),
                "FRAC_PI_2" => pi / ebi_core::Fraction::from(2),
                "FRAC_PI_4" => pi / ebi_core::Fraction::from(4),
                _ => ebi_core::math::from_f64(value)
                    .expect("native math constant must be representable"),
            };
            let value = ebi_core::Value::Number(ebi_core::Number {
                value,
                unit: Dimension::Number,
            });
            out.insert(name, Declaration::new(value, documentation));
        }
        out
    })
}

/// Documentation for a native declaration, including enum variants.
pub fn documentation(name: &str) -> Option<&'static str> {
    if let Some(builtin) = builtin(name) {
        return Some(builtin.documentation);
    }
    if let Some((parent, variant)) = name.split_once('.') {
        return types()
            .get(parent)?
            .variant(variant)
            .map(|(_, documentation)| documentation);
    }
    types()
        .get(name)
        .map(|declaration| declaration.documentation)
        .or_else(|| {
            values()
                .get(name)
                .map(|declaration| declaration.documentation)
        })
}

pub fn protected(name: &str) -> bool {
    types().contains_key(name)
        || builtin(name).is_some()
        || qualified_builtins(name).next().is_some()
        || values().contains_key(name)
        || crate::parser::Keyword::from_name(name).is_some()
}
