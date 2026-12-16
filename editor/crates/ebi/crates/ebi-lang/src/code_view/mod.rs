//! Native source-code elements and timeline presentation methods.
mod edits;
mod patch_edit;
mod selectors;
mod syntax;
use crate::{
    native::Context,
    prelude::{Builtin, Execution, Parameter, op_builtin, params},
};
use ebi_core::{
    args::Args,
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
    for operation in Native::CODE_VALUES {
        output.push(op_builtin(
            operation.name(),
            operation.documentation(),
            operation.signature(),
            execute,
        ));
    }
    output.push(
        Builtin::new(
            NAME,
            "Render source code with syntax highlighting, optional line numbers, folding, selections, and animated edits.",
            params![
                ?"src": Type::String, ?"code": Type::String, ?"lang": Language::ty(), ?"font": Type::Font,
                ?"font_size": Type::length(), ?"line_height": Type::length(), ?"tab_size": Type::number(),
                ?"line_numbers": Type::Bool, ?"scope_indicators": Type::Bool, ?"theme": theme_type(),
                ?"spans": Type::list(span_type()), ..common, ..[crate::prelude::corner_radius_parameter()],
                ?"cursors": ebi_core::text::Cursor::list_type(),
            ],
            Type::Element,
            crate::prelude::Execution::Source(execute),
        )
        .with_content(crate::prelude::MarkupContent::Literal {
            parameter: "code",
            dedent: true,
        })
        .with_check(check_code_args),
    );
}
fn has_param(builtin: &Builtin, actuals: &[Type], name: &str) -> bool {
    builtin
        .parameters
        .iter()
        .zip(actuals)
        .any(|(p, ty)| p.name == name && *ty != Type::Unit)
}

fn check_code_args(builtin: &Builtin, actuals: &[Type]) -> Result<Type, String> {
    let has = |name| has_param(builtin, actuals, name);
    match builtin.name {
        NAME if has("src") == has("code") => {
            return Err("provide exactly one Code source: src=\"file.py\", code=String, or a literal markup body".into());
        }
        "Code.range" if !selectors::QUERY_KINDS.iter().any(|k| has(k)) => {
            return Err("Code.range requires name=, level=, line=, character=, or regex=; use view.ranges() to list all syntax ranges".into());
        }
        "Element.edit" if !has("text") && !has("font") => {
            return Err("edit requires text or font=".into());
        }
        "Code.patch" if has("patch") == has("src") => {
            return Err("Code.patch requires exactly one of patch=String or src=String".into());
        }
        "CodeRange.edit" if has("code") == has("src") => {
            return Err(
                "range.edit requires exactly one replacement: code=String or src=\"file.py\""
                    .into(),
            );
        }
        _ => {}
    }
    Ok(builtin.result.clone())
}

pub(super) fn apply_style_options(
    options: &mut Options,
    args: &crate::prelude::ArgMap,
    mut created: Option<&mut Vec<Value>>,
) -> Result<(), String> {
    let a = Args::new(args);
    if let Some(value) = a.get("spans") {
        if let Some(out) = created.as_deref_mut() {
            out.push(value.clone());
        }
        options.spans = spans(value)?;
    }
    if let Some(value) = a.get("theme") {
        if let Some(out) = created {
            out.push(value.clone());
        }
        options.theme = Arc::new(theme(value)?);
    }
    options.line_numbers = a.bool_or("line_numbers", options.line_numbers)?;
    options.scope_indicators = a.bool_or("scope_indicators", options.scope_indicators)?;
    Ok(())
}

pub(super) fn validate_override_ranges(
    owner: &str,
    document: &ebi_core::code::Document,
    overrides: &[ebi_core::code::view::Override],
) -> Result<(), String> {
    let ranges: Vec<_> = overrides.iter().map(|s| s.range.clone()).collect();
    ebi_core::code::view::validate_ranges(owner, document, &ranges)
}

pub(crate) fn methods() -> &'static [Builtin] {
    static METHODS: std::sync::OnceLock<Vec<Builtin>> = std::sync::OnceLock::new();
    METHODS.get_or_init(|| {
        let mut methods = Vec::new();
        for (name, documentation, arguments, result, schedule) in [
            ("Element.edit", "Animate a change to Text, Code, or Tex. For Tex, use part= and occurrence= to replace a fragment or matches= to pair terms across formulas.", params![?"text": Type::String, ?"font": Type::Font, ?"animation": PatchAnimation::ty()], Type::Unit, true),
            ("Code.patch", "Apply an inline unified diff with patch=, or use src= for a diff or replacement file. Optionally restrict the edit to a range.", params![?"src": Type::String, ?"animation": PatchAnimation::ty(), ?"file": Type::String, ?"range": range_type()], Type::Unit, true),
            ("Code.select", "Highlight Code ranges or a Tex part. Omit the selection to clear it.", params![?"ranges": Type::list(range_type())], Type::Unit, true),
            ("Code.style", "Schedule changes to presentation settings such as style spans, theme, or line numbers.", params![?"spans": Type::list(span_type()), ?"theme": theme_type(), ?"line_numbers": Type::Bool, ?"scope_indicators": Type::Bool], Type::Unit, true),
            ("Code.fold", "Schedule folding of the syntax scope identified by the range.", params!["range": range_type()], Type::Unit, true),
            ("Code.unfold", "Schedule expansion of the syntax scope identified by the range.", params!["range": range_type()], Type::Unit, true),
            ("Code.range", "Find one source range by syntax name or level, source coordinates, regex, or occurrence.", selectors::parameters(false), range_type(), false),
            ("Code.ranges", "Find all source ranges that match a syntax, coordinate, or regex selector.", selectors::parameters(true), Type::list(range_type()), false),
            ("CodeRange.fold", "Schedule folding of the syntax scope identified by this range.", vec![], Type::Unit, true),
            ("CodeRange.unfold", "Schedule expansion of the syntax scope identified by this range.", vec![], Type::Unit, true),
            ("CodeRange.select", "Schedule a selection highlight for this range in its owning view.", vec![], Type::Unit, true),
            ("CodeRange.scroll_to", "Scroll the owning view to this range with the requested alignment.", params![?"align": crate::scrolling::alignment_type()], Type::Unit, true),
            ("CodeRange.style", "Apply a style override to this range in its owning view.", params!["style": style_type()], Type::Unit, true),
            ("CodeRange.edit", "Replace the selected source with inline code, replacement source, or a unified patch scoped to the range.", params![?"code": Type::String, ?"src": Type::String, ?"animation": PatchAnimation::ty(), ?"file": Type::String], Type::Unit, true),
        ] {
            let mut ps = if name.starts_with("CodeRange.") {
                params!["range": range_type()]
            } else {
                params!["view": Type::Element]
            };
            ps.extend(arguments);
            if schedule {
                ps.extend(params![?"duration": crate::animation_plan::duration_type(), ?"ease": ebi_core::easing_type()]);
            }
            let unfolding = match name {
                "Code.fold" | "CodeRange.fold" => Some(false),
                "Code.unfold" | "CodeRange.unfold" => Some(true),
                _ => None,
            };
            if let Some(unfolding) = unfolding {
                ps.extend(params![?"animation": PatchAnimation::fold_ty(unfolding)]);
            } else if name == "Code.patch" {
                ps.extend(params![?"patch": Type::String]);
            }
            if matches!(name, "Element.edit" | "Code.select") {
                ps.extend(crate::latex::part_parameters());
            }
            if name == "Code.select" {
                ps.extend(params![?"color": Type::Color]);
            } else if name == "Element.edit" {
                ps.push(crate::latex::matches_parameter());
            }
            let mut builtin = Builtin::new(
                name,
                documentation,
                ps,
                if schedule { Type::Animation } else { result },
                if matches!(name, "Code.patch" | "CodeRange.edit") {
                    Execution::Source(execute)
                } else {
                    Execution::Native(execute)
                },
            )
            .with_timing(crate::timing::Timing {
                default: if unfolding.is_some() {
                    Fraction::new(1u64, 10u64)
                } else if schedule && name != "Element.edit" {
                    Fraction::new(3u64, 10u64)
                } else {
                    0.into()
                },
                ..Default::default()
            });
            if matches!(name, "Code.range" | "Code.ranges" | "Element.edit" | "Code.patch" | "CodeRange.edit") {
                builtin = builtin.with_check(check_code_args);
            }
            crate::prelude::finalize(&mut builtin);
            methods.push(builtin);
        }
        methods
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
    let bound = |property| context.is_reactive(&view.id, property);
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
    args: &crate::prelude::ArgMap,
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
    args: &crate::prelude::ArgMap,
    mut context: Context<'_>,
) -> Result<Value, String> {
    if matches!(name, "Code.patch" | "Code.select") {
        if let Some(Value::Element(view)) = args.get("view")
            && ebi_core::math::latex::content(view).is_ok()
        {
            return crate::latex::execute_effect(name, view, args, context);
        }
        if ["part", "occurrence", "matches", "color"]
            .iter()
            .any(|key| args.contains_key(*key))
        {
            return Err(
                "part=, occurrence=, matches=, and selection color= require a Tex Box".into(),
            );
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
            let a = Args::new(args);
            let document = if let Some(value) = a.get("document") {
                document(value)?
            } else {
                if args.contains_key("src") {
                    return Err("Code src was not loaded by the source runtime".into());
                }
                let text = a.get("code").ok_or(
                    r#"Code requires src="file.py", code=String, or a literal markup body"#,
                )?;
                let Value::String(text) = text else {
                    return Err("Code code must be String".into());
                };
                let language = Language::parse(a.str_or("lang", "plain")?)?;
                Arc::new(ebi_core::code::Document::source_shared(
                    "",
                    text.clone(),
                    language,
                )?)
            };
            document.source()?;
            context.charge_work(document.text.len())?;
            let document = Arc::new(syntax::parse(document.as_ref().clone())?);
            let font = match a.get("font") {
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
            if let Some(value) = a.get("tab_size") {
                options.tab_size = integer(value, "tab_size")?;
                if !(1..=32).contains(&options.tab_size) {
                    return Err("Code tab_size must be an integer from 1 to 32".into());
                }
            }
            apply_style_options(&mut options, args, None)?;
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
            validate_override_ranges(&root.id, &document, &options.spans)?;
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
            element.layout.x_align = a.enum_or("x_align", Align::Center)?;
            element.layout.y_align = a.enum_or("y_align", Align::Center)?;
            Ok(Value::Element(root))
        }
        "Code.range" | "Code.ranges" => selectors::query(args, &mut context, name == "Code.ranges"),
        _ => edits::execute(name, args, context),
    }
}
