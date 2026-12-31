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
pub(crate) fn req(name: &'static str, ty: Type) -> Parameter {
    Parameter {
        name,
        ty,
        required: true,
    }
}
pub(crate) fn opt(name: &'static str, ty: Type) -> Parameter {
    Parameter {
        name,
        ty,
        required: false,
    }
}
pub(crate) fn corner_radius_parameter() -> Parameter {
    opt(
        "radius",
        Type::union_of([Type::length(), Type::StringLiteral("full".into())]),
    )
}
pub(crate) fn accepting_methods<'a>(
    methods: impl IntoIterator<Item = &'static Builtin> + 'a,
    receiver: &'a Type,
) -> impl Iterator<Item = &'static Builtin> + 'a {
    methods
        .into_iter()
        .filter(move |method| method.parameters[0].ty.accepts(receiver))
}
pub(crate) type ArgMap = imbl::OrdMap<String, ebi_core::Value>;
pub(crate) type Evaluator =
    for<'a> fn(&str, &ArgMap, native::Context<'a>) -> Result<ebi_core::Value, String>;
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
    pub(crate) chart: bool,
    pub timing: Timing,
    pub content: MarkupContent,
    pub(crate) execute: Execution,
    pub(crate) check: TypeRule,
}
impl Builtin {
    pub(crate) fn takes_element_parameter(&self, name: &str) -> bool {
        element_parameter_type(name).is_some_and(|ty| {
            self.parameters
                .iter()
                .any(|p| p.name == name && &p.ty == ty)
        })
    }

    pub(crate) fn new(
        name: &'static str,
        documentation: &'static str,
        parameters: Vec<Parameter>,
        result: Type,
        execute: Execution,
    ) -> Self {
        Self {
            name,
            documentation,
            parameters,
            result,
            state_effect: false,
            chart: false,
            timing: Default::default(),
            content: Default::default(),
            execute,
            check: native_types::fixed,
        }
    }
    pub(crate) fn pure(
        name: &'static str,
        doc: &'static str,
        params: Vec<Parameter>,
        result: Type,
        eval: Evaluator,
    ) -> Self {
        Self::new(name, doc, params, result, Execution::Native(eval))
    }
    pub(crate) fn state_effect(mut self) -> Self {
        self.state_effect = true;
        self
    }
    pub(crate) fn with_check(mut self, check: TypeRule) -> Self {
        self.check = check;
        self
    }
    pub(crate) fn with_timing(mut self, timing: Timing) -> Self {
        self.timing = timing;
        self
    }
    pub(crate) fn with_content(mut self, content: MarkupContent) -> Self {
        self.content = content;
        self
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

macro_rules! params {
    (@push $out:ident,) => {};
    (@push $out:ident, ? $name:literal : $ty:expr $(, $($rest:tt)*)?) => {
        $out.push($crate::prelude::opt($name, $ty));
        $crate::prelude::params!(@push $out, $($($rest)*)?);
    };
    (@push $out:ident, .. $iter:expr $(, $($rest:tt)*)?) => {
        $out.extend($iter);
        $crate::prelude::params!(@push $out, $($($rest)*)?);
    };
    (@push $out:ident, $name:literal : $ty:expr $(, $($rest:tt)*)?) => {
        $out.push($crate::prelude::req($name, $ty));
        $crate::prelude::params!(@push $out, $($($rest)*)?);
    };
    ($($tt:tt)*) => {{
        let mut out = Vec::new();
        $crate::prelude::params!(@push out, $($tt)*);
        out
    }};
}
pub(crate) use params;

macro_rules! register_builtins {
    (@kind pure $eval:expr) => { $crate::prelude::Execution::Native($eval) };
    (@kind access $eval:expr) => { $crate::prelude::Execution::Access($eval) };
    (@kind collection $eval:expr) => { $crate::prelude::Execution::Collection($eval) };
    (@kind source $eval:expr) => { $crate::prelude::Execution::Source($eval) };
    (@kind exec $exec:expr) => { $exec };
    ($out:expr; $(
        $kind:ident $name:literal ($($params:tt)*) -> $result:expr, $eval:expr, $doc:expr
            $(=> check $check:expr)?
            $(=> effect $effect:ident)?
        ;
    )*) => {
        $(
            #[allow(unused_mut)]
            let mut b = $crate::prelude::Builtin::new(
                $name,
                $doc,
                $crate::prelude::params![$($params)*],
                $result,
                $crate::prelude::register_builtins!(@kind $kind $eval),
            );
            $(b = b.with_check($check);)?
            $(let _ = stringify!($effect); b = b.state_effect();)?
            $out.push(b);
        )*
    };
}
pub(crate) use register_builtins;

pub(crate) fn element_parameter_type(name: &str) -> Option<&'static Type> {
    static TYPES: std::sync::LazyLock<std::collections::BTreeMap<&str, Type>> =
        std::sync::LazyLock::new(|| {
            element_parameters()
                .into_iter()
                .map(|p| (p.name, p.ty))
                .collect()
        });
    TYPES.get(name)
}

/// Shared element layout and visual inputs. Specialized arguments declared later
/// override a shared name (for example Line.width remains stroke thickness).
pub(crate) fn element_parameters() -> Vec<Parameter> {
    let overflow = ebi_core::Overflow::ty();
    params![
        ?"id": Type::String, ?"position": Type::coordinates(), ?"position_mode": ebi_core::PositionMode::ty(),
        ?"x_align": ebi_core::Align::ty(), ?"y_align": ebi_core::Align::ty(), ?"fill": ebi_core::Paint::ty(),
        ?"opacity": Type::number(), ?"effects": ebi_core::effect::list_type(), ?"rotation": Type::angle(),
        ?"scale": Type::number(), ?"width": ebi_core::Layout::dimension_type(), ?"height": ebi_core::Layout::dimension_type(),
        ?"padding": Type::length(), ?"gap": Type::length(), ?"justify": ebi_core::Justify::ty(),
        ?"align": ebi_core::Align::ty(), ?"wrap": Type::Bool, ?"white_space": ebi_core::text::WhiteSpace::ty(),
        ?"overflow_wrap": ebi_core::text::OverflowWrap::ty(), ?"flex_direction": ebi_core::Direction::ty(),
        ?"flex_grow": Type::number(), ?"flex_shrink": Type::number(), ?"flex_basis": ebi_core::Layout::dimension_type(),
        ?"border_color": Type::Color, ?"border_width": Type::length(),
        ?"overflow": overflow.clone(), ?"overflow_x": overflow.clone(), ?"overflow_y": overflow,
        ?"scroll": Type::coordinates(),
    ]
}

pub(crate) fn op_builtin(
    name: &'static str,
    documentation: &'static str,
    (parameters, result): (Vec<(&'static str, Type, bool)>, Type),
    evaluate: Evaluator,
) -> Builtin {
    Builtin::pure(
        name,
        documentation,
        parameters
            .into_iter()
            .map(|(n, ty, r)| parameter(n, ty, r))
            .collect(),
        result,
        evaluate,
    )
}

fn color_op_builtin(op: ebi_core::math::color::Op) -> Builtin {
    op_builtin(
        op.name(),
        op.documentation(),
        op.signature(),
        native::configuration,
    )
}

fn build_builtins() -> Vec<Builtin> {
    use Type::*;
    let num = Type::number();
    let length = Type::length();
    let mut out = vec![];
    crate::dataframe::register(&mut out);
    crate::templates::register(&mut out);
    crate::math::random::register(&mut out);
    out.extend(
        ebi_core::curve::native::Op::all()
            .filter(|op| !op.is_method())
            .map(|op| native::configuration_builtin(ebi_core::code::values::Native::Curve(op))),
    );
    crate::textures::register(&mut out);
    out.extend(
        ebi_core::effect::Op::ALL
            .into_iter()
            .map(|op| native::configuration_builtin(ebi_core::code::values::Native::Effect(op))),
    );
    out.extend(
        ebi_core::material::Op::ALL
            .into_iter()
            .filter(|op| *op != ebi_core::material::Op::Shader)
            .map(|op| native::configuration_builtin(ebi_core::code::values::Native::Material(op))),
    );
    out.push(native::configuration_builtin(
        ebi_core::code::values::Native::Color,
    ));
    register_builtins! { out;
        exec "Font"("source": Type::union_of([String, Type::list(String)])) -> Font, Execution::Font, "Load a font file or an ordered list of Google/system font families.";
        pure "Fraction"(?"numerator": num.clone(), ?"denominator": num.clone()) -> Fraction, native::fraction, "Construct an exact rational number from an integer numerator and a nonzero integer denominator.";
    }
    for function in ebi_core::math::linear::ListFunction::ALL {
        let (name, documentation) = function.declaration();
        let argument = function.argument_type();
        let parameters = ["a", "b"]
            .into_iter()
            .take(function.arity())
            .map(|name| req(name, argument.clone()))
            .collect();
        let result = function
            .result_type(&vec![argument; function.arity()])
            .expect("registered numeric List signature");
        out.push(
            Builtin::pure(name, documentation, parameters, result, native::list_math)
                .with_check(native_types::list_math),
        );
    }
    let common = element_parameters;
    use ebi_core::{
        math::path,
        paint::{LineCap, LineJoin},
    };
    let mut path_params =
        params!["start": path::point_type(), "segments": path::segments_type(), ..common()];
    path_params
        .iter_mut()
        .find(|p| p.name == "width")
        .expect("element width")
        .ty = length.clone();
    path_params.extend(params![
        ?"closed": Bool,
        ?"cap": LineCap::ty(),
        ?"join": LineJoin::ty(),
        ?"progress": num.clone(),
        ?"span": num.clone(),
    ]);
    let frame_type = Type::RefinedNumeric(ebi_core::math::domain::NumericDomain::all(
        Dimension::Number,
        true,
    ));
    let rate_type = Type::num(Dimension::Rate);
    register_builtins! { out;
        pure "Box"(..common(), ?"children": Type::list(Element), ..[corner_radius_parameter()], ?"corner_style": ebi_core::CornerStyle::ty(), ?"material": ebi_core::Material::ty())
            -> Element, native::element, "A rectangular element and layout container. Use children to compose horizontal, vertical, or overlaid layouts.";
        pure "TracedPath"("target": Element, ?"window": Type::duration(), ?"samples": num.clone(), ?"width": length.clone(), ?"fill": ebi_core::Paint::ty(), ?"opacity": num.clone(), ?"cap": LineCap::ty(), ?"join": LineJoin::ty(), ?"id": String)
            -> Element, native::element, "Draw the recent positions of a centered sibling over a sliding window of time.";
        pure "Path"(..path_params) -> Element, native::element, "Draw a continuous stroke of connected straight, circular, and Bézier curve segments.";
        pure "Outline"("path": Type::union_of([String, ebi_core::math::outline::part_type(), ebi_core::math::outline::glyph_type()]), ..common(), ?"cap": LineCap::ty(), ?"join": LineJoin::ty())
            -> Element, native::element, concat!(
                "Draw a closed vector outline from an SVG path string or a shaped text part or glyph. ",
                "When given a ShapedPart or ShapedGlyph, position defaults to its shaped center and position_mode defaults to \"absolute\".\n",
                "@param path SVG path data (`d`) or a ShapedPart / ShapedGlyph returned by shape_text."
            );
        pure "shape_text"("text": String, ?"font": Font, ?"font_size": length.clone(), ?"font_weight": num.clone(), ?"italic": Bool, ?"width": length.clone(), ?"white_space": ebi_core::text::WhiteSpace::ty(), ?"overflow_wrap": ebi_core::text::OverflowWrap::ty(), ?"tracking": length.clone(), ?"line_spacing": num.clone(), ?"align": ebi_core::math::outline::TextAlign::ty(), ?"split": ebi_core::math::outline::SplitMode::ty())
            -> ebi_core::math::outline::shaped_text_type(), native::shape_text, concat!(
                "Shape text into positioned glyph and sub-character vector outlines.\n",
                "@param text Source text to shape.\n",
                "@param font Font file path or ordered list of font families.\n",
                "@param font_size Size of the glyphs in points (default 24pt).\n",
                "@param font_weight Weight from 1 to 1000 (default 400).\n",
                "@param italic Use italic style when available (default false).\n",
                "@param width Optional wrapping width in points.\n",
                "@param white_space Whitespace handling (\"normal\", \"nowrap\", \"pre\", \"pre-wrap\", \"pre-line\").\n",
                "@param overflow_wrap Wrapping policy (\"normal\", \"break-word\", \"anywhere\").\n",
                "@param tracking Additional letter spacing in points (default 0pt).\n",
                "@param line_spacing Relative line height multiplier (default 1).\n",
                "@param align Horizontal line alignment: \"left\", \"center\", or \"right\".\n",
                "@param split Use \"components\" (default) to keep holes attached to their outer ink piece, or \"contours\" for raw font contours."
            );
        pure "Text"("text": String, ?"font": Font, ..common(), ?"font_size": length.clone(), ?"font_weight": num.clone(), ?"cursors": ebi_core::text::Cursor::list_type())
            -> Element, native::element, concat!(
                "Render styled text with font, wrapping, and layout options.\n",
                "@param font Font used to draw the text. Use Font with a file path or an ordered list of font families.\n",
                "@param font_size Size of the glyphs in points.\n",
                "@param font_weight Weight from 1 to 1000. Regular is 400 and bold is 700."
            );
        pure "bg"("color": Color) -> Unit, native::bg, "Set the scene background color. Accepts a color signal." => effect state;
        exec "read"("path": String) -> Unknown, Execution::Read, "Read a supported structured data file relative to the Ebi source.";
        pure "Data"("value": Unknown) -> Data, native::data, "Represent structured data that can be read, decoded, or used for typed conversion.";
        exec "decode"("value": Unknown) -> Unknown, Execution::Decode, "Decode structured data into the expected Ebi type.";
        exec "query"("sql": Type::union_of([Template, Sql]), ?"tables": Unknown) -> Unknown, Execution::Query, "Run a SQL query against named in-memory DataFrames.";
        access "keys"("value": Unknown) -> Type::list(String), native::keys, "Return the string keys of a Dict or object Data. Also available as a receiver method." => check native_types::keys;
        access "len"("items": Unknown) -> num.clone(), native::configuration, ebi_core::code::values::Native::Len.documentation() => check native_types::len;
        pure "range"("end": num.clone(), ?"start": num.clone(), ?"step": num.clone()) -> Type::list(num.clone()), native::range, "Generate ascending or descending integer values with an exclusive end and optional start and step.";
        access "get"("items": Unknown, "index": Type::Union(vec![String, num.clone()])) -> Unknown, native::get, "Look up a list or array item by its zero-based index, or a Dict or Data item by its key or index. Returns an Option. Also available as a receiver method." => check native_types::get;
        access "Some"("value": Unknown) -> Unknown, native::some, "Wrap a value in a present Option." => check native_types::some;
        access "unwrap"("option": Unknown, "default": Unknown) -> Unknown, native::unwrap, "Extract a present Option value, or use the supplied fallback for an absent Option. Also available as a receiver method." => check native_types::unwrap;
        pure "str"("value": Unknown, ?"format": String, ?"conversion": Type::string_choices(ebi_core::math::format::CONVERSIONS)) -> String, native::str, "Format a value into text, optionally using an Ebi format specifier. Durations retain units, for example `1s500ms`.";
        exec "assert"("condition": Unknown, ?"message": String, ?"at": Type::duration()) -> Unit, Execution::Assertion { required: true }, "Validate a Boolean condition or scene predicate and report the supplied message when it fails." => check native_types::assertion;
        exec "check"("condition": Unknown, ?"message": String, ?"at": Type::duration()) -> Unit, Execution::Assertion { required: false }, "Report a nonfatal diagnostic when a Boolean condition or scene predicate fails." => check native_types::assertion => effect state;
        pure "always"("condition": Predicate) -> Predicate, native::always, "Require the scene predicate to hold over the animation interval.";
        pure "inside_canvas"("element": Element) -> Predicate, native::relationship, "Build a predicate requiring an element to fit within the scene canvas.";
        pure "frame_index"("time": Type::duration(), "fps": rate_type.clone()) -> frame_type.clone(), native::timecode, "Convert elapsed time at the given frame rate into a zero-based frame index.";
        pure "lerp"("a": Unknown, "b": Unknown, "progress": num.clone()) -> Unknown, native::lerp, "Interpolate from a to b at the requested progress." => check native_types::lerp;
    }
    for (cast, name, fallible, documentation, fallible_docs) in ebi_core::math::cast::Cast::EXPLICIT
    {
        for (name, documentation, fallible) in [
            (name, documentation, false),
            (fallible, fallible_docs, true),
        ] {
            out.push(Builtin::pure(
                name,
                documentation,
                params!["value": cast.input_type()],
                cast.function_result(fallible),
                native::cast,
            ));
        }
    }
    for &(name, _, documentation) in native::RELATIONS {
        out.push(Builtin::pure(
            name,
            documentation,
            params!["a": Element, "b": Element, ?"gap": length.clone()],
            Predicate,
            native::relationship,
        ));
    }
    for (name, documentation, result) in [
        (
            "timecode",
            "Format a frame index as timecode at the given frame rate, with optional drop-frame numbering.",
            String,
        ),
        (
            "timecode_parts",
            "Return the hours, minutes, seconds, and frame fields of a timecode.",
            Type::record(
                native::TIMECODE_FIELDS
                    .into_iter()
                    .map(|f| (f, frame_type.clone())),
            ),
        ),
    ] {
        out.push(Builtin::pure(
            name,
            documentation,
            params!["frame": num.clone(), "fps": rate_type.clone(), ?"drop_frame": Bool],
            result,
            native::timecode,
        ));
    }
    for function in ebi_core::math::functions::functions() {
        let argument = function.argument_type();
        out.push(
            Builtin::pure(
                function.name,
                function.documentation,
                function
                    .parameters
                    .iter()
                    .map(|(n, r)| parameter(n, argument.clone(), *r))
                    .collect(),
                num.clone(),
                native::math_function,
            )
            .with_check(native_types::math),
        );
    }
    out.extend(crate::charts::builtins(common()));
    out.extend(crate::spatial::builtins());
    crate::code_view::register(&mut out, common());
    crate::latex::register(&mut out, common());
    crate::media::register(&mut out);
    out.extend(
        ebi_core::math::color::Op::all()
            .filter(|op| !op.is_method())
            .map(color_op_builtin),
    );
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

fn core_methods() -> &'static [Builtin] {
    static METHODS: std::sync::OnceLock<Vec<Builtin>> = std::sync::OnceLock::new();
    METHODS.get_or_init(|| {
        let mut out: Vec<Builtin> = ebi_core::curve::native::Op::all()
            .filter(|op| op.is_method())
            .map(|op| {
                let mut m =
                    native::configuration_builtin(ebi_core::code::values::Native::Curve(op));
                finalize(&mut m);
                m
            })
            .collect();
        out.extend(
            ebi_core::math::color::Op::all()
                .filter(|op| op.is_method())
                .map(color_op_builtin),
        );
        out.push(Builtin {
            name: ebi_core::math::color::Op::ALPHA_ALIAS,
            ..color_op_builtin(ebi_core::math::color::Op::Alpha)
        });
        out.extend(ebi_core::math::string::Op::ALL.into_iter().map(|op| {
            op_builtin(
                op.name(),
                op.documentation(),
                op.signature(),
                native::configuration,
            )
        }));
        out
    })
}

fn receiver_method_slices() -> [&'static [Builtin]; 8] {
    [
        crate::animation_plan::methods(),
        crate::code_view::methods(),
        crate::scrolling::methods(),
        crate::math::random::methods(),
        crate::charts::methods(),
        crate::textures::methods(),
        crate::spatial::model::methods(),
        core_methods(),
    ]
}

/// All native declarations, including receiver methods, from their owning registries.
pub fn all_builtins() -> impl Iterator<Item = &'static Builtin> {
    builtins()
        .iter()
        .chain(receiver_method_slices().into_iter().flatten())
        .chain(crate::animations::definitions().iter().map(|d| &d.builtin))
        .chain(crate::dataframe::methods())
        .chain(
            crate::list_functions::definitions()
                .iter()
                .map(|d| &d.builtin),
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
    accepting_methods(receiver_method_slices().into_iter().flatten(), receiver)
        .chain(crate::animations::methods_for(receiver))
        .chain(crate::dataframe::methods_for(receiver))
        .chain(crate::list_functions::methods_for(receiver))
        .chain(value_methods_for(receiver))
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
            ("Object3D", Plain(ebi_core::math::projection::Series::object_type()), "An object in a Scene3D, such as a solid, mesh, model, or plotted surface."),
            ("Pose3D", Plain(Type::Pose3D), "A Houdini KineFX-style composable skeletal pose with local bone transforms, root motion, and morph target weights."),
            ("Physics3D", Plain(Type::Physics3D), "A deterministic Z-up Rapier3D physics world with rigid bodies, active-ragdoll skeleton motors, and timeline checkpoint caching."),
            ("Material", Plain(ebi_core::Material::ty()), "A surface or visual effect drawn on a Box."),
            ("Effect", Plain(ebi_core::effect::ty().as_ref().clone()), "A GPU filter applied to the resolved pixels of an element."),
            ("Shader", Plain(Type::Shader), "A shader whose texture resolution is set by the Image that displays it."),
            ("VertexContext", Plain(crate::textures::mesh_context(ebi_core::math::mesh_shader::Stage::Vertex)), "The object-space position and normal of a mesh vertex."),
            ("FragmentContext", Plain(crate::textures::mesh_context(ebi_core::math::mesh_shader::Stage::Fragment)), "The interpolated object-space position and normal of a mesh fragment, and its approximate pixel footprint as a length."),
            ("MeshIndex", Plain(crate::textures::mesh_context(ebi_core::math::mesh_shader::Stage::GenerateVertices)), "The output index and vertex and triangle counts for a GPU mesh generator."),
            ("MeshVertex", Plain(crate::textures::ShaderTarget::Mesh(ebi_core::math::mesh_shader::Stage::GenerateVertices).result()), "The object-space position and normal produced by a mesh generator."),
            ("ShaderContext", Plain(crate::textures::context_type()), "The current texel's normalized coordinates u, v, and uv, the texture resolution in pixels, the width-to-height aspect ratio, and the Ebi viewport DPI."),
            ("ShapedText", Plain(ebi_core::math::outline::shaped_text_type()), "Shaped text layout metrics together with per-glyph and sub-character vector outlines."),
            ("ShapedGlyph", Plain(ebi_core::math::outline::glyph_type()), "One shaped glyph with its source cluster text, position, advance, SVG path, and sub-character parts."),
            ("VolumeGrids3D", Plain(ebi_core::math::spatial::Op::StoreGrid.signature().1), "A collection of named scalar volume grids."),
            ("ShapedPart", Plain(ebi_core::math::outline::part_type()), "One sub-character vector part of a shaped glyph with centered SVG path data and bounds."),
        ] {
            out.insert(name, TypeDeclaration::new(definition, documentation));
        }
        out.insert("Align", TypeDeclaration::enumeration::<ebi_core::Align>());
        out.insert("Justify", TypeDeclaration::enumeration::<ebi_core::Justify>());
        for (name, definition) in [
            ("Duration", Plain(Type::Numeric(Dimension::Duration))),
            ("Sql", Plain(Type::Sql)),
            ("SqlIdent", Plain(Type::SqlIdent)),
            ("Color", Plain(Type::Color)),
            ("Fraction", Plain(Type::Fraction)),
            ("Texture", Plain(Type::Texture)),
            ("SceneTexture", Plain(Type::SceneTexture)),
            ("Model3D", Plain(Type::Model3D)),
            ("Random", Plain(Type::Random)),
            ("Font", Plain(Type::Font)),
            ("Data", Plain(Type::Data)),
            ("Animation", Plain(Type::Animation)),
            ("Audio", Plain(Type::Animation)),
            ("DataFrame", Container(|row| Type::DataFrame { row, groups: Vec::new() })),
            ("Curve", Container(Type::Curve)),
        ] {
            let documentation = builtin(name).expect("declared native constructor").documentation;
            out.insert(name, TypeDeclaration::new(definition, documentation));
        }
        for builtin in builtins().iter().filter(|builtin| {
            builtin.result == Type::Element
                || builtin.name.starts_with(char::is_uppercase)
                    && match &builtin.result {
                        Type::Record(_) => true,
                        Type::Union(types) => !types.is_empty() && types.iter().all(|ty| matches!(ty, Type::Record(_))),
                        _ => false,
                    }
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
            out.insert(
                name,
                Declaration::new(ebi_core::Value::scalar(value), documentation),
            );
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
