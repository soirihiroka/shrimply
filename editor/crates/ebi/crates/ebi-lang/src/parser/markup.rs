//! XML notation parses as a call with named arguments and shorthand attributes.
use super::*;
use crate::formatter::{Body, Doc, FormatOptions, HTML_ENTITIES, Sink, Tag, simple_text};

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

fn has_arg(args: &[(Option<String>, Expr)], name: &str) -> bool {
    args.iter().any(|(arg, _)| arg.as_deref() == Some(name))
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

/// Remove the enclosing markup indentation, preserving the code's relative indentation and EOLs.
fn dedent_literal(text: &str) -> String {
    let mut remaining = text;
    let lines: Vec<&str> = std::iter::from_fn(|| {
        (!remaining.is_empty()).then(|| {
            let end = remaining
                .find(['\r', '\n'])
                .map_or(remaining.len(), |i| i + Parser::eol_len(&remaining[i..]));
            let (line, rest) = remaining.split_at(end);
            remaining = rest;
            line
        })
    })
    .collect();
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
            let len = line
                .bytes()
                .take_while(|b| matches!(b, b' ' | b'\t'))
                .count();
            &line[..len]
        })
        .reduce(|a, b| &a[..a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count()])
        .unwrap_or("");
    lines
        .iter()
        .map(|line| line.strip_prefix(margin).unwrap_or(line))
        .collect()
}

impl Parser<'_> {
    fn with_opening<R>(
        &mut self,
        opening: Option<usize>,
        f: impl FnOnce(&mut super::MarkupOpening) -> R,
    ) -> Option<R> {
        Some(f(&mut self.meta.markup.as_mut()?[opening?]))
    }

    fn markup_callee(&mut self) -> Result<(String, Expr), Diagnostic> {
        let mut span = self.span();
        let mut tag = self.name()?;
        span.end = span.start + tag.len();
        self.highlight(span.start, span.end, "tag");
        let mut callee = Expr::name(tag.clone(), span);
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
        if let Some(doc) = doc {
            self.fmt(|sink| sink.markup(doc));
        }
        Ok(expr)
    }

    fn markup_node(
        &mut self,
        options: Option<FormatOptions>,
    ) -> Result<(Expr, Option<Doc>), Diagnostic> {
        self.with_depth(
            96,
            "native markup nesting exceeds 96 elements; split the component into functions",
            |p| {
                if let Some(openings) = &p.meta.markup {
                    p.markup_stack.push(openings.len());
                }
                let result = p.markup_element(options);
                if p.meta.markup.is_some() {
                    p.markup_stack.pop();
                }
                result
            },
        )
    }
    fn markup_embedded(
        &mut self,
        options: Option<FormatOptions>,
        embedded: Embedded,
    ) -> Result<(Expr, Option<Doc>), Diagnostic> {
        self.formatting = options.map(Sink::new);
        self.fmt(Sink::interpolation);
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
            if let Embedded::Attribute(Some((opening, attribute))) = embedded {
                let offset = self.offset;
                self.with_opening(Some(opening), |o| {
                    o.attributes[attribute]
                        .value
                        .as_mut()
                        .expect("attribute value metadata")
                        .start = offset;
                });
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

    fn finish_markup(
        &self,
        call: MarkupCall,
        args: Vec<(Option<String>, Expr)>,
        span: Span,
        layout: Option<Tag<'_>>,
        opener_end: usize,
        body: Option<(std::ops::Range<usize>, Body)>,
    ) -> Result<(Expr, Option<Doc>), Diagnostic> {
        let end = self.offset;
        let doc = layout.map(|tag| tag.finish(opener_end, body, end));
        Ok((call.finish(args, self.span_to(span, end)), doc))
    }

    fn markup_element(
        &mut self,
        options: Option<FormatOptions>,
    ) -> Result<(Expr, Option<Doc>), Diagnostic> {
        let span = self.span();
        self.charge();
        self.consume_punct(1);
        let mut tag_span = self.span();
        tag_span.end = tag_span.start;
        let parent = self.markup_stack.iter().rev().nth(1).copied();
        let opening = self.meta.markup.as_mut().map(|openings| {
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
        let builtin = crate::prelude::builtin(tag.as_str());
        let mut layout = options.map(|_| Tag::new(self.text, &tag, head, head_end));
        self.with_opening(opening, |o| {
            o.name = tag.clone();
            o.name_span = tag_span;
            o.span.start = head_end;
        });
        let mut args: Vec<(Option<String>, Expr)> = Vec::new();
        let opener_end = loop {
            self.trivia();
            self.skip_lines();
            if self.rest().starts_with("/>") {
                self.consume_punct(2);
                let offset = self.offset;
                self.with_opening(opening, |o| {
                    o.span.end = offset - 2;
                    o.opening_end = Some(offset);
                    o.element_span.end = offset;
                    o.self_closing = true;
                });
                return self.finish_markup(markup_call, args, span, layout, offset - 2, None);
            }
            if self.rest().starts_with('>') {
                self.consume_punct(1);
                let offset = self.offset;
                self.with_opening(opening, |o| {
                    o.span.end = offset - 1;
                    o.opening_end = Some(offset);
                });
                break offset;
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
            let boolean = builtin.is_some_and(|builtin| {
                builtin.parameters.iter().any(|parameter| {
                    parameter.name == attribute && parameter.ty == ebi_core::Type::Bool
                })
            });
            let attribute_index = self.with_opening(opening, |o| {
                let index = o.attributes.len();
                o.attributes.push(super::MarkupAttribute {
                    name: attribute.clone(),
                    span: attribute_span,
                    value: None,
                    utility: !assigned && !boolean,
                });
                index
            });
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
            if has_arg(&args, &attribute) {
                return Err(self.error(format!("duplicate '{attribute}' attribute on <{tag}>")));
            }
            self.expect("=")?;
            let (value, attribute_end, value_doc) = {
                let value_start = self.offset;
                if let Some(attr) = attribute_index {
                    self.with_opening(opening, |o| {
                        o.attributes[attr].value = Some(Span {
                            start: value_start,
                            end: usize::MAX,
                            ..attribute_span
                        });
                    });
                }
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
            if let Some(attr) = attribute_index {
                self.with_opening(opening, |o| o.attributes[attr].value = Some(value.span));
            }
            if let Some(layout) = &mut layout {
                layout.attribute(attribute_span.start..attribute_end, &attribute, value_doc);
            }
            args.push((Some(attribute), value));
        };
        if let Some(crate::prelude::MarkupContent::Literal { parameter, dedent }) =
            builtin.map(|builtin| builtin.content)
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
                {
                    let (offset, len) = (self.offset, self.text.len());
                    self.with_opening(opening, |o| {
                        o.closing = Some(Span {
                            start: offset + start + 2,
                            end: len,
                            ..span
                        });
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
            if !body.trim().is_empty() {
                if has_arg(&args, parameter) {
                    return Err(self.error(format!(
                        "<{tag}> cannot specify both {parameter}= and a literal body"
                    )));
                }
                args.push((Some(parameter.into()), Expr::string(body, body_span)));
            }
            let offset = self.offset;
            self.highlight(offset, offset + 2, "punctuation");
            self.highlight(offset + 2, offset + 2 + tag.len(), "tag");
            self.highlight(
                offset + closing.len() - 1,
                offset + closing.len(),
                "punctuation",
            );
            self.with_opening(opening, |o| {
                o.closing = Some(Span {
                    start: offset + 2,
                    end: offset + 2 + tag.len(),
                    ..span
                });
                o.element_span.end = offset + closing.len();
            });
            self.advance(closing.len());
            return self.finish_markup(
                markup_call,
                args,
                span,
                layout,
                opener_end - 1,
                Some((opener_end..body_span.end, Body::Verbatim)),
            );
        }
        let text_element = builtin.is_some_and(|builtin| {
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
                self.consume_punct(2);
                let start = self.offset;
                self.with_opening(opening, |o| {
                    o.closing = Some(Span {
                        start,
                        end: start,
                        ..span
                    });
                });
                let (closing, _) = self.markup_callee()?;
                let offset = self.offset;
                self.with_opening(opening, |o| {
                    o.closing.as_mut().expect("closing tag metadata").end = offset;
                });
                if closing != tag {
                    return Err(self.error(format!(
                        "closing </{closing}> does not match <{tag}>; expected </{tag}>"
                    )));
                }
                if !self.rest().starts_with('>') {
                    return Err(self.error(format!("expected '>' after </{tag}")));
                }
                self.consume_punct(1);
                let offset = self.offset;
                self.with_opening(opening, |o| o.element_span.end = offset);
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
                self.check_failure()?;
                if self.rest().starts_with("{{") || self.rest().starts_with("}}") {
                    literal.push(self.rest().as_bytes()[0] as char);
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
            let literal = HTML_ENTITIES
                .iter()
                .fold(literal, |text, (entity, ch)| text.replace(entity, ch));
            if text_element {
                text.push(ebi_core::TemplatePart::Text(literal.into()));
            } else if !literal.trim().is_empty() {
                let empty = self.span_to(literal_span, literal_span.start);
                children.push(Expr::call(
                    Expr::name("Text", empty),
                    [(Some("text".into()), Expr::string(literal, empty))].into(),
                    literal_span,
                ));
            }
        }
        let full_span = self.span_now(span);
        if text_element {
            if !text.is_empty() {
                if has_arg(&args, "text") {
                    return Err(self.error(format!(
                        "<{tag}> cannot specify both text= and text children"
                    )));
                }
                let kind = if let [ebi_core::TemplatePart::Text(body)] = text.as_slice() {
                    if simple_text(body) {
                        let source = self.text;
                        self.with_opening(opening, |o| {
                            if let Some(start) = o.opening_end
                                && let Some(end) = o.closing.and_then(|s| s.start.checked_sub(2))
                                && source.get(start..end) == Some(body.as_ref())
                            {
                                o.text_body = Some(body.clone());
                            }
                        });
                    }
                    ExprKind::String(body.to_string())
                } else {
                    ExprKind::Template(text)
                };
                args.push((Some("text".into()), Expr::new(kind, body_span)));
            }
        } else if !children.is_empty() {
            if has_arg(&args, "children") {
                return Err(self.error(format!(
                    "<{tag}> cannot specify both children= and nested children"
                )));
            }
            args.push((Some("children".into()), Expr::list(children, full_span)));
        }
        let body = if text_element {
            Body::Text
        } else {
            Body::Children
        };
        self.finish_markup(
            markup_call,
            args,
            span,
            layout,
            opener_end - 1,
            Some((opener_end..body_span.end, body)),
        )
    }
}
