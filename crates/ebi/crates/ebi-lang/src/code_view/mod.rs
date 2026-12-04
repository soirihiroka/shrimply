//! Native source-code elements and timeline presentation methods.
mod edits;
mod patch_edit;
mod selectors;
mod syntax;
use crate::{
    native::Context,
    native_types,
    prelude::{Builtin, Execution, Parameter},
};
use ebi_core::{
    code::{
        Language,
        view::{Options, PatchAnimation, Range},
    },
    *,
};
use std::sync::Arc;

use ebi_core::code::values::*;

pub(crate) const NAME: &str = "Code";

pub(crate) fn register(output: &mut Vec<Builtin>, common: Vec<Parameter>) {
    let p = |name, ty, required| Parameter { name, ty, required };
    for operation in Native::CODE_VALUES {
        let (parameters, result) = operation.signature();
        output.push(Builtin {
            name: operation.name(),
            documentation: operation.documentation(),
            parameters: parameters
                .into_iter()
                .map(|(name, ty, required)| p(name, ty, required))
                .collect(),
            result,
            state_effect: false,
            timing: Default::default(),
            content: Default::default(),
            execute: Execution::Native(execute),
            check: native_types::fixed,
        });
    }
    let mut parameters = vec![
        p("src", Type::String, false),
        p("code", Type::String, false),
        p("lang", Language::ty(), false),
        p("font", Type::Font, false),
        p("font_size", Type::Numeric(Unit::Length), false),
        p("line_height", Type::Numeric(Unit::Length), false),
        p("tab_size", Type::Numeric(Unit::Number), false),
        p("line_numbers", Type::Bool, false),
        p("scope_indicators", Type::Bool, false),
        p("theme", theme_type(), false),
        p(
            "spans",
            Type::List(Box::new(span_type()), ebi_core::ListLength::Unknown),
            false,
        ),
    ];
    parameters.extend(common);
    parameters.push(crate::prelude::corner_radius_parameter());
    parameters.push(p("cursors", ebi_core::text::Cursor::list_type(), false));
    output.push(Builtin {
        name: NAME,
        documentation: "Render source code with syntax highlighting, optional line numbers, folding, selections, and animated edits.",
        parameters,
        result: Type::Element,
        state_effect: false,
        timing: Default::default(),
        content: crate::prelude::MarkupContent::Literal {
            parameter: "code",
            dedent: true,
        },
        execute: Execution::Source(execute),
        check: check_source,
    });
}
fn check_source(builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    let src = actuals.first().is_some_and(|ty| *ty != Type::Unit);
    let code = actuals.get(1).is_some_and(|ty| *ty != Type::Unit);
    if src == code {
        return Err("provide exactly one Code source: src=\"file.py\", code=String, or a literal markup body".into());
    }
    Ok(builtin.result.clone())
}

fn check_query(builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    if builtin.name == "Code.range"
        && !builtin
            .parameters
            .iter()
            .zip(actuals)
            .any(|(parameter, ty)| {
                selectors::QUERY_KINDS.contains(&parameter.name) && *ty != Type::Unit
            })
    {
        return Err("Code.range requires name=, level=, line=, character=, or regex=; use view.ranges() to list all syntax ranges".into());
    }
    Ok(builtin.result.clone())
}
fn check_edit(builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    let present = |name| {
        builtin
            .parameters
            .iter()
            .zip(actuals)
            .any(|(parameter, ty)| parameter.name == name && *ty != Type::Unit)
    };
    if builtin.name == "Element.edit" {
        if !present("text") && !present("font") {
            return Err("edit requires text or font=".into());
        }
    } else if builtin.name == "Code.patch" {
        if present("patch") == present("src") {
            return Err("Code.patch requires exactly one of patch=String or src=String".into());
        }
    } else if present("code") == present("src") {
        return Err(
            "range.edit requires exactly one replacement: code=String or src=\"file.py\"".into(),
        );
    }
    Ok(builtin.result.clone())
}

pub(crate) fn methods() -> &'static [Builtin] {
    static METHODS: std::sync::OnceLock<Vec<Builtin>> = std::sync::OnceLock::new();
    METHODS.get_or_init(|| {
        let p = |name, ty, required| Parameter { name, ty, required };
        let mut methods = Vec::new();
        for (name, documentation, arguments, result, schedule) in [
            (
                "Element.edit", "Animate a change to Text, Code, or Tex. Use part= and occurrence= to replace a particular Tex fragment.",
                vec![
                    p("text", Type::String, false),
                    p("font", Type::Font, false),
                    p("animation", PatchAnimation::ty(), false),
                ],
                Type::Unit,
                true,
            ),
            (
                "Code.patch", "Apply an inline unified diff with patch=, or use src= for a diff or replacement file. Optionally restrict the edit to a range.",
                vec![
                    p("src", Type::String, false),
                    p("animation", PatchAnimation::ty(), false),
                    p("file", Type::String, false),
                    p("range", range_type(), false),
                ],
                Type::Unit,
                true,
            ),
            (
                "Code.select", "Highlight Code ranges or a Tex part. Omit the selection to clear it.",
                vec![p(
                    "ranges",
                    Type::List(Box::new(range_type()), ebi_core::ListLength::Unknown),
                    false,
                )],
                Type::Unit,
                true,
            ),
            (
                "Code.style", "Schedule changes to presentation settings such as style spans, theme, or line numbers.",
                vec![
                    p(
                        "spans",
                        Type::List(Box::new(span_type()), ebi_core::ListLength::Unknown),
                        false,
                    ),
                    p("theme", theme_type(), false),
                    p("line_numbers", Type::Bool, false),
                    p("scope_indicators", Type::Bool, false),
                ],
                Type::Unit,
                true,
            ),
            (
                "Code.fold", "Schedule folding of the syntax scope identified by the range.",
                vec![p("range", range_type(), true)],
                Type::Unit,
                true,
            ),
            (
                "Code.unfold", "Schedule expansion of the syntax scope identified by the range.",
                vec![p("range", range_type(), true)],
                Type::Unit,
                true,
            ),
            (
                "Code.range", "Find one source range by syntax name or level, source coordinates, regex, or occurrence.",
                selectors::parameters(false),
                range_type(),
                false,
            ),
            (
                "Code.ranges", "Find all source ranges that match a syntax, coordinate, or regex selector.",
                selectors::parameters(true),
                Type::List(Box::new(range_type()), ebi_core::ListLength::Unknown),
                false,
            ),
            ("CodeRange.fold", "Schedule folding of the syntax scope identified by this range.", vec![], Type::Unit, true),
            ("CodeRange.unfold", "Schedule expansion of the syntax scope identified by this range.", vec![], Type::Unit, true),
            ("CodeRange.select", "Schedule a selection highlight for this range in its owning view.", vec![], Type::Unit, true),
            (
                "CodeRange.scroll_to", "Scroll the owning view to this range with the requested alignment.",
                vec![p("align", crate::scrolling::alignment_type(), false)],
                Type::Unit,
                true,
            ),
            (
                "CodeRange.style", "Apply a style override to this range in its owning view.",
                vec![p("style", style_type(), true)],
                Type::Unit,
                true,
            ),
            (
                "CodeRange.edit", "Replace the selected source with inline code, replacement source, or a unified patch scoped to the range.",
                vec![
                    p("code", Type::String, false),
                    p("src", Type::String, false),
                    p("animation", PatchAnimation::ty(), false),
                    p("file", Type::String, false),
                ],
                Type::Unit,
                true,
            ),
        ] {
            let mut parameters = vec![if name.starts_with("CodeRange.") {
                p("range", range_type(), true)
            } else {
                p("view", Type::Element, true)
            }];
            parameters.extend(arguments);
            if schedule {
                parameters.extend([
                    p("duration", crate::animation_plan::duration_type(), false),
                    p("ease", ebi_core::easing_type(), false),
                ]);
            }
            let unfolding = match name {
                "Code.fold" | "CodeRange.fold" => Some(false),
                "Code.unfold" | "CodeRange.unfold" => Some(true),
                _ => None,
            };
            if let Some(unfolding) = unfolding {
                parameters.push(p("animation", PatchAnimation::fold_ty(unfolding), false));
            } else if name == "Code.patch" {
                parameters.push(p("patch", Type::String, false));
            }
            if matches!(name, "Element.edit" | "Code.select") {
                parameters.extend(crate::latex::part_parameters());
            }
            if name == "Code.select" {
                parameters.push(p("color", Type::Color, false));
            }
            let mut builtin = Builtin {
                name,
                documentation,
                parameters,
                result: if schedule { Type::Animation } else { result },
                state_effect: false,
                timing: crate::timing::Timing {
                    default: if unfolding.is_some() {
                        Fraction::new(1u64, 10u64)
                    } else if schedule && name != "Element.edit" {
                        Fraction::new(3u64, 10u64)
                    } else {
                        0.into()
                    },
                    ..Default::default()
                },
                content: Default::default(),
                execute: if matches!(name, "Code.patch" | "CodeRange.edit") {
                    Execution::Source(execute)
                } else {
                    Execution::Native(execute)
                },
                check: if matches!(name, "Code.range" | "Code.ranges") {
                    check_query
                } else if matches!(name, "Element.edit" | "Code.patch" | "CodeRange.edit") {
                    check_edit
                } else {
                    native_types::fixed
                },
            };
            crate::prelude::finalize(&mut builtin);
            methods.push(builtin);
        }
        methods
    })
}
pub(crate) fn methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    methods().iter().filter(move |method| {
        if method.name.starts_with("CodeRange.") {
            range_type().accepts(receiver)
        } else {
            *receiver == Type::Element
        }
    })
}
fn current_document(
    view: &Value,
    context: &Context<'_>,
) -> Result<Arc<ebi_core::code::Document>, String> {
    let Value::Element(view) = view else {
        return Err("code method requires Code".into());
    };
    let Geometry::Code { document, .. } = view.geometry.as_ref() else {
        return Err(format!("'{}' is not a Code", view.id));
    };
    let document = context
        .animation
        .code_views
        .get(&view.id)
        .map(|state| state.presentation(*context.cursor))
        .transpose()?
        .flatten()
        .map(|presentation| presentation.current().document.clone())
        .unwrap_or_else(|| document.clone());
    sample_document(view, document, context)
}

/// Apply retained code/language inputs to the caller's current source revision.
fn sample_document(
    view: &Element,
    document: Arc<ebi_core::code::Document>,
    context: &Context<'_>,
) -> Result<Arc<ebi_core::code::Document>, String> {
    let bound = |property| {
        context
            .animation
            .reactive
            .binding(&view.id, property)
            .is_some()
    };
    if !bound(Property::Code) && !bound(Property::CodeLanguage) {
        return Ok(document);
    }
    let text = if bound(Property::Code) {
        match context
            .animation
            .sample_property(view, Property::Code, *context.cursor)?
        {
            Value::String(text) => text,
            _ => return Err("Code code source must be String".into()),
        }
    } else {
        document.text.clone()
    };
    let language = if bound(Property::CodeLanguage) {
        Language::parse(
            context
                .animation
                .sample_property(view, Property::CodeLanguage, *context.cursor)?
                .string()?,
        )?
    } else {
        document.language
    };
    let language = if language == Language::Auto {
        Language::detect(&document.path)
    } else {
        language
    };
    if text == document.text && language == document.language {
        return Ok(document);
    }
    ebi_core::code::Document::source_shared(&document.path, text, language)
        .and_then(syntax::parse)
        .map(Arc::new)
}

fn execute(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let builtin = crate::prelude::builtin(name).expect("registered code operation");
    if builtin.result == Type::Animation {
        let easing = if args.get("ease").is_none()
            && matches!(name, "Element.edit" | "Code.select")
            && matches!(args.get("view"), Some(Value::Element(view)) if ebi_core::math::latex::content(view).is_ok())
        {
            Easing::Smootherstep
        } else {
            crate::timing::easing(args.get("ease"))?
        };
        let mut arguments = args.clone();
        if name == "Code.patch"
            && let Some(Value::String(patch)) = arguments.remove("patch")
        {
            context.charge_work(patch.len())?;
            let document =
                ebi_core::code::Document::read_shared("inline.patch", patch, Language::Auto)?;
            arguments.insert("to".into(), Value::Code(Arc::new(document)));
        }
        let operation = if name == "Element.edit" {
            if let Some(text) = arguments.remove("text") {
                arguments.insert("code".into(), text);
            }
            "Code.patch"
        } else {
            name
        };
        return crate::animation_plan::sized_effect(
            operation,
            arguments,
            builtin.timing.default,
            easing,
            Default::default(),
        );
    }
    execute_effect(name, args, context)
}

pub(crate) fn execute_effect(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    if matches!(name, "Code.patch" | "Code.select") {
        if let Some(Value::Element(view)) = args.get("view")
            && ebi_core::math::latex::content(view).is_ok()
        {
            return crate::latex::execute_effect(name, view, args, context);
        }
        if ["part", "occurrence", "color"]
            .iter()
            .any(|key| args.contains_key(*key))
        {
            return Err("part=, occurrence=, and selection color= require a Tex Box".into());
        }
    }
    syntax::install();
    if name.starts_with("CodeRange.") {
        return selectors::action(name, args, context);
    }
    if let Some(operation) = Native::from_name(name) {
        return operation.execute(args);
    }

    match name {
        NAME => {
            let document = if let Some(value) = args.get("document") {
                document(value)?
            } else {
                if args.contains_key("src") {
                    return Err("Code src was not loaded by the source runtime".into());
                }
                let text = args.get("code").ok_or(
                    r#"Code requires src="file.py", code=String, or a literal markup body"#,
                )?;
                let Value::String(text) = text else {
                    return Err("Code code must be String".into());
                };
                let language = Language::parse(
                    args.get("lang")
                        .map(Value::string)
                        .transpose()?
                        .unwrap_or("plain"),
                )?;
                Arc::new(ebi_core::code::Document::source_shared(
                    "",
                    text.clone(),
                    language,
                )?)
            };
            document.source()?;
            context.charge_work(document.text.len())?;
            let document = Arc::new(syntax::parse(document.as_ref().clone())?);
            let font = match args.get("font") {
                Some(Value::Font(font)) => font.clone(),
                None => Font::family("monospace", "monospace")?,
                _ => return Err("Code font requires Font".into()),
            };
            let size = crate::native::number(args, "font_size", 24.into())?;
            let mut options = Options::new(font, size);
            options.line_height = crate::native::number(args, "line_height", options.line_height)?;
            options.auto_line_height = !args.contains_key("line_height");
            if size <= 0.into() || options.line_height <= 0.into() {
                return Err("Code font_size and line_height must be positive".into());
            }
            if let Some(value) = args.get("tab_size") {
                options.tab_size = integer(value, "tab_size")?;
                if !(1..=32).contains(&options.tab_size) {
                    return Err("Code tab_size must be an integer from 1 to 32".into());
                }
            }
            if let Some(value) = args.get("line_numbers") {
                options.line_numbers = value.boolean()?;
            }
            if let Some(value) = args.get("scope_indicators") {
                options.scope_indicators = value.boolean()?;
            }
            if let Some(value) = args.get("theme") {
                options.theme = Arc::new(theme(value)?);
            }
            if let Some(value) = args.get("spans") {
                options.spans = spans(value)?;
            }
            let options = Arc::new(options);
            let mut group_args = args.clone();
            if !group_args.contains_key("overflow")
                && args.contains_key("width")
                && args.contains_key("height")
            {
                group_args.insert("overflow".into(), Value::String("auto".into()));
            }
            group_args.remove("font");
            group_args.insert(
                "children".into(),
                Value::List(List::typed(Type::Element, vec![])),
            );
            let Value::Element(mut root) = crate::native::composition(
                &group_args,
                context.module,
                context.identity,
                context.span,
            )?
            else {
                unreachable!()
            };
            ebi_core::code::view::validate_ranges(
                &root.id,
                &document,
                &options
                    .spans
                    .iter()
                    .map(|span| span.range.clone())
                    .collect::<Vec<_>>(),
            )?;
            let element = Arc::make_mut(&mut root);
            let radius = element.corner_radius().clone();
            element.geometry = Arc::new(Geometry::Code {
                document,
                options,
                pending: true,
                source_changed: false,
                presentation: None,
                children: Default::default(),
            });
            element.set_corner_radius(radius);
            element.layout.x_align = match args.get("x_align") {
                Some(Value::Variant { tag, .. }) => Align::from_name(tag)?,
                _ => Align::Center,
            };
            element.layout.y_align = match args.get("y_align") {
                Some(Value::Variant { tag, .. }) => Align::from_name(tag)?,
                _ => Align::Center,
            };
            Ok(Value::Element(root))
        }
        "Code.range" | "Code.ranges" => selectors::query(args, &mut context, name == "Code.ranges"),
        _ => edits::execute(name, args, context),
    }
}
