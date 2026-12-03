//! Native element notation lowers directly to ordinary, typed constructor calls.
use super::*;
use crate::formatter::{Body, Doc, FormatOptions, Sink, Tag, simple_text};

enum Embedded {
    Attribute(Option<(usize, usize)>),
    Child,
}

fn call(name: &str, args: Vec<(Option<String>, Expr)>, span: Span) -> Expr {
    Expr {
        cache_id: crate::ast::next_expr_identity(),
        kind: ExprKind::Call {
            callee: Box::new(Expr {
                cache_id: crate::ast::next_expr_identity(),
                kind: ExprKind::Name(name.into()),
                span: Span {
                    end: span.start,
                    ..span
                },
            }),
            types: vec![],
            args,
        },
        span,
    }
}
fn tagged_call(name: &str, args: Vec<(Option<String>, Expr)>, span: Span, tag_span: Span) -> Expr {
    let mut expression = call(name, args, span);
    if let ExprKind::Call { callee, .. } = &mut expression.kind {
        callee.span = tag_span;
    }
    expression
}
fn string(value: String, span: Span) -> Expr {
    Expr {
        cache_id: crate::ast::next_expr_identity(),
        kind: ExprKind::String(value),
        span,
    }
}

/// Remove the enclosing markup indentation, preserving the code's relative indentation and EOLs.
fn dedent_literal(text: &str) -> String {
    let mut lines = Vec::new();
    let mut remaining = text;
    while !remaining.is_empty() {
        let end = remaining
            .find(['\r', '\n'])
            .map_or(remaining.len(), |offset| {
                offset
                    + if remaining[offset..].starts_with("\r\n") {
                        2
                    } else {
                        1
                    }
            });
        lines.push(&remaining[..end]);
        remaining = &remaining[end..];
    }
    let Some(first) = lines.iter().position(|line| !line.trim().is_empty()) else {
        return String::new();
    };
    let last = lines
        .iter()
        .rposition(|line| !line.trim().is_empty())
        .expect("nonempty literal line");
    let lines = &lines[first..=last];
    let margin = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            &line[..line
                .bytes()
                .take_while(|byte| matches!(byte, b' ' | b'\t'))
                .count()]
        })
        .reduce(|prefix, indent| {
            let length = prefix
                .bytes()
                .zip(indent.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            &prefix[..length]
        })
        .unwrap_or("");
    lines
        .iter()
        .map(|line| line.strip_prefix(margin).unwrap_or(line))
        .collect()
}

impl Parser<'_> {
    fn recover_markup_error(&mut self, error: Diagnostic) -> Result<(), Diagnostic> {
        if self.markup.is_some() {
            self.markup_diagnostic.get_or_insert(error);
            Ok(())
        } else {
            Err(error)
        }
    }
    fn merge_utilities(
        &mut self,
        mut args: Vec<(Option<String>, Expr)>,
        mut defaults: Vec<(String, Expr)>,
        gradient: &crate::utilities::Gradient,
    ) -> Result<Vec<(Option<String>, Expr)>, Diagnostic> {
        match gradient.finish(args.iter().any(|(name, _)| name.as_deref() == Some("fill"))) {
            Ok(Some(fill)) => {
                defaults.retain(|(name, _)| name != "fill");
                defaults.push(("fill".into(), fill));
            }
            Ok(None) => {}
            Err((message, span)) => {
                self.recover_markup_error(Diagnostic::new("S002", message, self.source, span))?
            }
        }
        for (key, value) in defaults {
            if !args
                .iter()
                .any(|(name, _)| name.as_deref() == Some(key.as_str()))
            {
                args.push((Some(key), value));
            }
        }
        Ok(args)
    }

    pub(super) fn markup_expression(&mut self) -> Result<Expr, Diagnostic> {
        let formatting = self.formatting.take();
        let options = formatting.as_ref().and_then(Sink::options);
        let result = self.markup_node(options);
        self.formatting = formatting;
        let (expr, doc) = result?;
        if let (Some(sink), Some(doc)) = (&mut self.formatting, doc) {
            sink.markup(doc);
        }
        Ok(expr)
    }

    fn markup_node(
        &mut self,
        options: Option<FormatOptions>,
    ) -> Result<(Expr, Option<Doc>), Diagnostic> {
        self.depth += 1;
        if self.depth > 96 {
            return Err(self.error(
                "native markup nesting exceeds 96 elements; split the component into functions",
            ));
        }
        if let Some(openings) = &self.markup {
            self.markup_stack.push(openings.len());
        }
        let result = self.markup_element(options);
        if self.markup.is_some() {
            self.markup_stack.pop();
        }
        self.depth -= 1;
        result
    }
    fn markup_embedded(
        &mut self,
        options: Option<FormatOptions>,
        embedded: Embedded,
    ) -> Result<(Expr, Option<Doc>), Diagnostic> {
        self.formatting = options.map(Sink::new);
        if let Some(sink) = &mut self.formatting {
            sink.interpolation();
        }
        let result = (|| {
            if !self.eat_token("{") {
                return Err(self.error("expected markup expression"));
            }
            if matches!(embedded, Embedded::Child) {
                *self
                    .delimiters
                    .last_mut()
                    .expect("open child interpolation") = b'(';
            }
            self.trivia();
            if let Embedded::Attribute(Some((opening, attribute))) = embedded
                && let Some(openings) = &mut self.markup
            {
                openings[opening].attributes[attribute]
                    .value
                    .as_mut()
                    .expect("attribute value metadata")
                    .start = self.offset;
            }
            let expression = self.expr(0)?;
            self.skip_lines();
            if !self.eat_token("}") {
                return Err(self.error("expected '}' after the markup expression"));
            }
            Ok(expression)
        })();
        let doc = self.formatting.take().map(Sink::fragment);
        Ok((result?, doc))
    }

    fn markup_element(
        &mut self,
        options: Option<FormatOptions>,
    ) -> Result<(Expr, Option<Doc>), Diagnostic> {
        let mut span = self.span();
        self.charge();
        self.highlight(self.offset, self.offset + 1, "punctuation");
        self.advance(1);
        let mut tag_span = self.span();
        tag_span.end = tag_span.start;
        let parent = self.markup_stack.iter().rev().nth(1).copied();
        let opening = self.markup.as_mut().map(|openings| {
            let index = openings.len();
            openings.push(super::MarkupOpening {
                name: String::new(),
                name_span: tag_span,
                parent,
                span: Span {
                    end: usize::MAX,
                    ..tag_span
                },
                element_span: Span {
                    end: usize::MAX,
                    ..span
                },
                opening_end: None,
                closing: None,
                text_body: None,
                self_closing: false,
                attributes: vec![],
            });
            index
        });
        if !self.name_start() {
            return Err(self.error("expected a native element name after '<', such as Box or Text"));
        }
        let tag = self.name()?;
        tag_span.end = tag_span.start + tag.len();
        self.highlight(tag_span.start, tag_span.end, "tag");
        let constructor = tag.as_str();
        let mut layout = options.map(|_| Tag::new(self.text, &tag, tag_span.end));
        if let (Some(index), Some(openings)) = (opening, &mut self.markup) {
            openings[index].name = tag.clone();
            openings[index].name_span = tag_span;
            openings[index].span.start = tag_span.end;
        }
        let mut args: Vec<(Option<String>, Expr)> = Vec::new();
        let mut utilities: Vec<(String, Expr)> = Vec::new();
        let mut gradient = crate::utilities::Gradient::default();
        let opener_end = loop {
            self.trivia();
            self.skip_lines();
            if self.rest().starts_with("/>") {
                self.highlight(self.offset, self.offset + 2, "punctuation");
                self.advance(2);
                span.end = self.offset;
                if let (Some(index), Some(openings)) = (opening, &mut self.markup) {
                    openings[index].span.end = self.offset - 2;
                    openings[index].opening_end = Some(self.offset);
                    openings[index].element_span.end = self.offset;
                    openings[index].self_closing = true;
                }
                let doc = layout.map(|tag| tag.finish(self.offset - 2, None, self.offset));
                return Ok((
                    tagged_call(
                        constructor,
                        self.merge_utilities(args, utilities, &gradient)?,
                        span,
                        tag_span,
                    ),
                    doc,
                ));
            }
            if self.rest().starts_with('>') {
                self.highlight(self.offset, self.offset + 1, "punctuation");
                self.advance(1);
                if let (Some(index), Some(openings)) = (opening, &mut self.markup) {
                    openings[index].span.end = self.offset - 1;
                    openings[index].opening_end = Some(self.offset);
                }
                break self.offset;
            }
            if self.eof() {
                return Err(self.error(format!(
                    "unterminated <{tag}> opening tag; expected '>' or '/>'"
                )));
            }
            let mut attribute_span = self.span();
            if !self.name_start() {
                return Err(self.error("expected a property or utility after the element name"));
            }
            let count = self
                .rest()
                .bytes()
                .take_while(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'%')
                })
                .count();
            let attribute = self.rest()[..count].to_owned();
            self.highlight(self.offset, self.offset + count, "property");
            self.charge();
            self.advance(count);
            attribute_span.end = self.offset;
            self.trivia();
            let assigned = self.rest().starts_with('=');
            let boolean = crate::prelude::builtin(constructor).is_some_and(|builtin| {
                builtin.parameters.iter().any(|parameter| {
                    parameter.name == attribute && parameter.ty == ebi_core::Type::Bool
                })
            });
            let attribute_index = if let (Some(index), Some(openings)) = (opening, &mut self.markup)
            {
                let attributes = &mut openings[index].attributes;
                let attribute_index = attributes.len();
                attributes.push(super::MarkupAttribute {
                    name: attribute.clone(),
                    span: attribute_span,
                    value: None,
                    utility: !assigned && !boolean,
                });
                Some(attribute_index)
            } else {
                None
            };
            if !assigned && !boolean {
                if let Some(layout) = &mut layout {
                    layout.attribute(attribute_span.start..attribute_span.end, &attribute, None);
                }
                let lowered = gradient
                    .apply(constructor, &attribute, attribute_span)
                    .and_then(|handled| {
                        if handled {
                            Ok(Vec::new())
                        } else {
                            crate::utilities::lower(constructor, &attribute, attribute_span)
                        }
                    });
                let lowered = match lowered {
                    Ok(lowered) => lowered,
                    Err(message) => {
                        self.recover_markup_error(Diagnostic::new(
                            "S002",
                            message,
                            self.source,
                            attribute_span,
                        ))?;
                        continue;
                    }
                };
                for (key, value) in lowered {
                    utilities.retain(|(previous, _)| *previous != key);
                    utilities.push((key, value));
                }
                continue;
            }
            if attribute == "design" {
                return Err(self.error("design= has been removed; put native utilities directly on the opening tag, such as <Box w-180 flex flex-col>"));
            }
            if args
                .iter()
                .any(|(name, _)| name.as_deref() == Some(attribute.as_str()))
            {
                return Err(self.error(format!("duplicate '{attribute}' attribute on <{tag}>")));
            }
            let mut value_doc = None;
            let mut attribute_end = attribute_span.end;
            let mut value = if self.eat("=") {
                if let (Some(index), Some(attribute), Some(openings)) =
                    (opening, attribute_index, &mut self.markup)
                {
                    openings[index].attributes[attribute].value = Some(Span {
                        start: self.offset,
                        end: usize::MAX,
                        ..attribute_span
                    });
                }
                let value_start = self.offset;
                if self.quoted() {
                    let value = self.string_expression()?;
                    attribute_end = value.span.end;
                    value_doc = options.map(|_| {
                        (
                            value_start,
                            Doc::text(&self.text[value_start..attribute_end]),
                        )
                    });
                    value
                } else if self.is("{") {
                    let (value, doc) = self.markup_embedded(
                        options,
                        Embedded::Attribute(opening.zip(attribute_index)),
                    )?;
                    attribute_end = self.offset;
                    value_doc = doc.map(|doc| (value_start, doc));
                    value
                } else {
                    return Err(self.error(format!("attribute '{attribute}' requires a quoted string or {{expression}}; write {attribute}={{value}}")));
                }
            } else {
                Expr {
                    cache_id: crate::ast::next_expr_identity(),
                    kind: ExprKind::Bool(true),
                    span: attribute_span,
                }
            };
            if let (Some(index), Some(attribute), Some(openings)) =
                (opening, attribute_index, &mut self.markup)
            {
                openings[index].attributes[attribute].value = Some(value.span);
            }
            if let Some(layout) = &mut layout {
                layout.attribute(attribute_span.start..attribute_end, &attribute, value_doc);
            }
            // Constructor metadata owns the type rule. Color-valued string
            // attributes are just the existing Color(...) call, never CSS parsing.
            if crate::prelude::builtin(constructor)
                .and_then(|builtin| {
                    builtin
                        .parameters
                        .iter()
                        .find(|parameter| parameter.name == attribute)
                })
                .is_some_and(|parameter| {
                    parameter.ty.accepts(&ebi_core::Type::Color)
                        && !parameter.ty.accepts(&ebi_core::Type::String)
                })
                && matches!(value.kind, ExprKind::String(_))
            {
                let conversion_span = Span {
                    end: value.span.end,
                    ..attribute_span
                };
                value = call("Color", vec![(None, value)], conversion_span);
            }
            args.push((Some(attribute), value));
        };
        if let Some(crate::prelude::MarkupContent::Literal { parameter, dedent }) =
            crate::prelude::builtin(constructor).map(|builtin| builtin.content)
        {
            let mut body_span = self.span();
            let closing = format!("</{tag}>");
            let count = if let Some(count) = self.rest().find(&closing) {
                count
            } else {
                if let Some(start) = self.rest().rfind("</")
                    && self.rest()[start + 2..]
                        .chars()
                        .all(|ch| ch.is_alphanumeric() || ch == '_')
                    && let (Some(index), Some(openings)) = (opening, &mut self.markup)
                {
                    openings[index].closing = Some(Span {
                        start: self.offset + start + 2,
                        end: self.text.len(),
                        ..span
                    });
                }
                return Err(
                    self.error(format!("unclosed <{tag}> literal body; expected {closing}"))
                );
            };
            let raw = &self.text[self.offset..self.offset + count];
            let body = if dedent {
                dedent_literal(raw)
            } else {
                raw.to_owned()
            };
            self.charge();
            self.highlight(self.offset, self.offset + count, "string");
            self.advance(count);
            body_span.end = self.offset;
            if !body.trim().is_empty()
                && args
                    .iter()
                    .any(|(name, _)| name.as_deref() == Some(parameter))
            {
                return Err(self.error(format!(
                    "<{tag}> cannot specify both {parameter}= and a literal body"
                )));
            }
            if !body.trim().is_empty() {
                args.push((Some(parameter.into()), string(body, body_span)));
            }
            self.highlight(self.offset, self.offset + 2, "punctuation");
            self.highlight(self.offset + 2, self.offset + 2 + tag.len(), "tag");
            self.highlight(
                self.offset + closing.len() - 1,
                self.offset + closing.len(),
                "punctuation",
            );
            if let (Some(index), Some(openings)) = (opening, &mut self.markup) {
                openings[index].closing = Some(Span {
                    start: self.offset + 2,
                    end: self.offset + 2 + tag.len(),
                    ..span
                });
                openings[index].element_span.end = self.offset + closing.len();
            }
            self.advance(closing.len());
            span.end = self.offset;
            let doc = layout.map(|tag| {
                tag.finish(
                    opener_end - 1,
                    Some((opener_end..body_span.end, Body::Verbatim)),
                    self.offset,
                )
            });
            return Ok((
                tagged_call(
                    constructor,
                    self.merge_utilities(args, utilities, &gradient)?,
                    span,
                    tag_span,
                ),
                doc,
            ));
        }
        let text_element = crate::prelude::builtin(constructor).is_some_and(|builtin| {
            builtin.result == ebi_core::Type::Element
                && builtin.parameters.iter().any(|parameter| {
                    parameter.name == "text" && parameter.ty == ebi_core::Type::String
                })
        });
        let mut body_span = self.span();
        let mut children = Vec::new();
        let mut text = Vec::new();
        loop {
            if self.eof() {
                return Err(self.error(format!("unclosed <{tag}> element; expected </{tag}>")));
            }
            if self.rest().starts_with("</") {
                body_span.end = self.offset;
                self.highlight(self.offset, self.offset + 2, "punctuation");
                self.advance(2);
                let start = self.offset;
                if let (Some(index), Some(openings)) = (opening, &mut self.markup) {
                    openings[index].closing = Some(Span {
                        start,
                        end: start,
                        ..span
                    });
                }
                let closing = self.name()?;
                if let (Some(index), Some(openings)) = (opening, &mut self.markup) {
                    openings[index]
                        .closing
                        .as_mut()
                        .expect("closing tag metadata")
                        .end = self.offset;
                }
                self.highlight(start, start + closing.len(), "tag");
                if closing != tag {
                    return Err(self.error(format!(
                        "closing </{closing}> does not match <{tag}>; expected </{tag}>"
                    )));
                }
                if !self.rest().starts_with('>') {
                    return Err(self.error(format!("expected '>' after </{tag}")));
                }
                self.highlight(self.offset, self.offset + 1, "punctuation");
                self.advance(1);
                if let (Some(index), Some(openings)) = (opening, &mut self.markup) {
                    openings[index].element_span.end = self.offset;
                }
                break;
            }
            if self.rest().starts_with('<') {
                if text_element {
                    return Err(self.error(format!(
                        "<{tag}> contains text, not nested elements; put labels inside a Box"
                    )));
                }
                let child_start = self.offset;
                let (child, doc) = self.markup_node(options)?;
                if let (Some(layout), Some(doc)) = (&mut layout, doc) {
                    layout.child(child_start..self.offset, true, doc);
                }
                children.push(child);
                continue;
            }
            if self.rest().starts_with('{') && !self.rest().starts_with("{{") {
                let expression_span = self.span();
                if text_element {
                    self.advance(1);
                    text.push(self.string_interpolation(expression_span)?);
                } else {
                    let (expression, doc) = self.markup_embedded(options, Embedded::Child)?;
                    if let (Some(layout), Some(doc)) = (&mut layout, doc) {
                        layout.child(expression_span.start..self.offset, false, doc);
                    }
                    children.push(expression);
                }
                continue;
            }
            let mut literal_span = self.span();
            let mut literal = String::new();
            while !self.eof() && !self.rest().starts_with('<') {
                self.charge();
                if self.failure.is_some() {
                    return Err(self.error("parser work limit exceeded"));
                }
                if self.rest().starts_with("{{") {
                    literal.push('{');
                    self.advance(2);
                } else if self.rest().starts_with("}}") {
                    literal.push('}');
                    self.advance(2);
                } else if self.rest().starts_with('{') {
                    break;
                } else if self.rest().starts_with('}') {
                    return Err(
                        self.error("unmatched '}' in markup text; use '}}' for a literal brace")
                    );
                } else {
                    let ch = self.rest().chars().next().expect("nonempty source");
                    literal.push(ch);
                    self.advance(ch.len_utf8());
                }
            }
            literal_span.end = self.offset;
            self.highlight(literal_span.start, literal_span.end, "string");
            let literal = literal
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&apos;", "'")
                .replace("&amp;", "&");
            if text_element {
                text.push(ebi_core::TemplatePart::Text(literal.into()));
            } else if !literal.trim().is_empty() {
                children.push(call(
                    "Text",
                    vec![(
                        Some("text".into()),
                        string(
                            literal,
                            Span {
                                end: literal_span.start,
                                ..literal_span
                            },
                        ),
                    )],
                    literal_span,
                ));
            }
        }
        span.end = self.offset;
        if text_element {
            if args.iter().any(|(name, _)| name.as_deref() == Some("text")) && !text.is_empty() {
                return Err(self.error(format!(
                    "<{tag}> cannot specify both text= and text children"
                )));
            }
            if !text.is_empty() {
                let kind = if let [ebi_core::TemplatePart::Text(body)] = text.as_slice() {
                    if simple_text(body)
                        && let (Some(index), Some(openings)) = (opening, &mut self.markup)
                        && let Some(start) = openings[index].opening_end
                        && let Some(end) = openings[index]
                            .closing
                            .and_then(|span| span.start.checked_sub(2))
                        && self.text.get(start..end) == Some(body.as_ref())
                    {
                        openings[index].text_body = Some(body.clone());
                    }
                    ExprKind::String(body.to_string())
                } else {
                    ExprKind::Template(text)
                };
                args.push((
                    Some("text".into()),
                    Expr {
                        cache_id: crate::ast::next_expr_identity(),
                        kind,
                        span: body_span,
                    },
                ));
            }
        } else if !children.is_empty() {
            if args
                .iter()
                .any(|(name, _)| name.as_deref() == Some("children"))
            {
                return Err(self.error(format!(
                    "<{tag}> cannot specify both children= and nested children"
                )));
            }
            args.push((
                Some("children".into()),
                Expr {
                    cache_id: crate::ast::next_expr_identity(),
                    kind: ExprKind::List(children),
                    span,
                },
            ));
        }
        let body = if text_element {
            Body::Text
        } else {
            Body::Children
        };
        let doc = layout.map(|tag| {
            tag.finish(
                opener_end - 1,
                Some((opener_end..body_span.end, body)),
                self.offset,
            )
        });
        Ok((
            tagged_call(
                constructor,
                self.merge_utilities(args, utilities, &gradient)?,
                span,
                tag_span,
            ),
            doc,
        ))
    }
}
