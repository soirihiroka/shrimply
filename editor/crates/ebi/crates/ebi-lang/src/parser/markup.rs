//! XML notation parses as a call with named arguments and shorthand attributes.
use super::*;
use crate::formatter::{Body, Doc, FormatOptions, Sink, Tag, simple_text};

enum Embedded {
    Attribute(Option<(usize, usize)>),
    Child,
}

pub(super) fn attribute_len(text: &str) -> usize {
    text.bytes()
        .take_while(|byte| {
            byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'%')
        })
        .count()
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
            args: args.into(),
            markup: None,
        },
        span,
    }
}
struct MarkupCall {
    callee: Expr,
    types: Vec<TypeExpr>,
    bare: Vec<BareAttribute>,
}

impl MarkupCall {
    fn finish(self, args: Vec<(Option<String>, Expr)>, span: Span) -> Expr {
        Expr::new(
            ExprKind::Call {
                callee: Box::new(self.callee),
                types: self.types,
                args: args.into(),
                markup: Some(self.bare),
            },
            span,
        )
    }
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
    fn markup_callee(&mut self) -> Result<(String, Expr), Diagnostic> {
        let mut span = self.span();
        let mut tag = self.name()?;
        span.end = span.start + tag.len();
        self.highlight(span.start, span.end, "tag");
        let mut callee = Expr::new(ExprKind::Name(tag.clone()), span);
        while self.offset == span.end && self.rest().starts_with('.') {
            self.advance(1);
            let start = self.offset;
            let member = self.name()?;
            span.end = start + member.len();
            self.highlight(start, span.end, "tag");
            tag.push('.');
            tag.push_str(&member);
            callee = Expr::new(ExprKind::Member(Box::new(callee), member), span);
        }
        Ok((tag, callee))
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
            return Err(self.error("expected a callable name after '<'"));
        }
        let (tag, callee) = self.markup_callee()?;
        tag_span = callee.span;
        let (types, head_end) = if self.offset == tag_span.end && self.rest().starts_with('<') {
            self.call_type_arguments()?
        } else {
            (Vec::new(), tag_span.end)
        };
        let head = &self.text[tag_span.start..head_end];
        let mut markup_call = MarkupCall {
            callee,
            types,
            bare: Vec::new(),
        };
        let constructor = tag.as_str();
        let mut layout = options.map(|_| Tag::new(self.text, &tag, head, head_end));
        if let (Some(index), Some(openings)) = (opening, &mut self.markup) {
            openings[index].name = tag.clone();
            openings[index].name_span = tag_span;
            openings[index].span.start = head_end;
        }
        let mut args: Vec<(Option<String>, Expr)> = Vec::new();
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
                return Ok((markup_call.finish(args, span), doc));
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
            let count = attribute_len(self.rest());
            let attribute = self.rest()[..count].to_owned();
            self.highlight(self.offset, self.offset + count, "property");
            self.charge();
            self.advance(count);
            attribute_span.end = self.offset;
            self.trivia();
            let assigned = self.rest().starts_with('=');
            let builtin = crate::prelude::builtin(constructor);
            let boolean = builtin.is_some_and(|builtin| {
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
            if !assigned {
                if let Some(layout) = &mut layout {
                    layout.attribute(attribute_span.start..attribute_span.end, &attribute, None);
                }
                markup_call.bare.push(BareAttribute {
                    name: attribute,
                    span: attribute_span,
                });
                continue;
            }
            if args
                .iter()
                .any(|(name, _)| name.as_deref() == Some(attribute.as_str()))
            {
                return Err(self.error(format!("duplicate '{attribute}' attribute on <{tag}>")));
            }
            self.expect("=")?;
            let (value, attribute_end, value_doc) = {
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
                    let end = value.span.end;
                    let doc =
                        options.map(|_| (value_start, Doc::text(&self.text[value_start..end])));
                    (value, end, doc)
                } else if self.is("{") {
                    let (value, doc) = self.markup_embedded(
                        options,
                        Embedded::Attribute(opening.zip(attribute_index)),
                    )?;
                    (value, self.offset, doc.map(|doc| (value_start, doc)))
                } else {
                    return Err(self.error(format!("attribute '{attribute}' requires a quoted string or {{expression}}; write {attribute}={{value}}")));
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
            return Ok((markup_call.finish(args, span), doc));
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
                let (closing, _) = self.markup_callee()?;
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
        Ok((markup_call.finish(args, span), doc))
    }
}
