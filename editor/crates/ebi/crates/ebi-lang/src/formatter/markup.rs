//! Layout for native elements. The parser supplies attributes and children in source order.
use super::Doc;
use std::ops::Range;

pub(crate) enum Body {
    Children,
    Text,
    Verbatim,
}

pub(crate) struct Tag<'a> {
    source: &'a str,
    name: String,
    head: &'a str,
    cursor: usize,
    attributes: Vec<Doc>,
    has_comment: bool,
    children: Vec<(Range<usize>, bool, Doc)>,
}

impl<'a> Tag<'a> {
    pub fn new(source: &'a str, name: &str, head: &'a str, end: usize) -> Self {
        Self {
            source,
            name: name.to_owned(),
            head,
            cursor: end,
            attributes: Vec::new(),
            has_comment: false,
            children: Vec::new(),
        }
    }

    pub fn attribute(&mut self, range: Range<usize>, name: &str, value: Option<(usize, Doc)>) {
        self.comments_before(range.start);
        let doc = match value {
            Some((start, doc)) if !self.source[range.start + name.len()..start].contains('#') => {
                Doc::group(vec![Doc::text(format!("{name}=")), doc])
            }
            _ => Doc::text(&self.source[range.clone()]),
        };
        self.attributes.push(doc);
        self.cursor = range.end;
    }

    pub fn child(&mut self, range: Range<usize>, element: bool, doc: Doc) {
        self.children.push((range, element, doc));
    }

    pub fn finish(
        mut self,
        opening_end: usize,
        body: Option<(Range<usize>, Body)>,
        end: usize,
    ) -> Doc {
        self.comments_before(opening_end);
        let Some((content, kind)) = body else {
            return opening(
                self.head,
                self.attributes,
                self.has_comment,
                Ending::SelfClosing,
            );
        };
        let closing = &self.source[content.end..end];
        let has_closing_comment = closing.contains('#');
        let closing_tag = if has_closing_comment {
            Doc::text(closing)
        } else {
            Doc::text(format!("</{}>", self.name))
        };
        if matches!(kind, Body::Text)
            && !has_closing_comment
            && simple_text(&self.source[content.clone()])
        {
            return opening(
                self.head,
                self.attributes,
                self.has_comment,
                Ending::Text(&self.source[content], &self.name),
            );
        }
        let open_tag = opening(self.head, self.attributes, self.has_comment, Ending::Open);
        if !matches!(kind, Body::Children) {
            return Doc::group(vec![
                open_tag,
                Doc::text(&self.source[content]),
                closing_tag,
            ]);
        }
        let expand =
            self.children.len() > 1 || self.children.iter().any(|(_, element, _)| *element);
        let mut docs = vec![open_tag];
        let mut cursor = content.start;
        for (index, (range, _, doc)) in self.children.into_iter().enumerate() {
            child_gap(
                &mut docs,
                &self.source[cursor..range.start],
                expand,
                1,
                index > 0,
            );
            docs.push(doc.nest(1));
            cursor = range.end;
        }
        let trailing = &self.source[cursor..content.end];
        if docs.len() > 1 || !trailing.trim().is_empty() {
            child_gap(&mut docs, trailing, expand, 0, false);
        }
        docs.push(closing_tag);
        Doc::group(docs)
    }

    fn comments_before(&mut self, end: usize) {
        for line in self.source[self.cursor..end].split_terminator(['\n', '\r']) {
            let comment = line.trim_start_matches([' ', '\t']);
            if comment.starts_with('#') {
                self.attributes.push(Doc::text(comment));
                self.has_comment = true;
            }
        }
    }
}

pub(crate) const HTML_ENTITIES: &[(&str, &str)] = &[
    ("&lt;", "<"),
    ("&gt;", ">"),
    ("&quot;", "\""),
    ("&apos;", "'"),
    ("&amp;", "&"),
];

pub(crate) fn simple_text(body: &str) -> bool {
    !body.is_empty()
        && !body.contains(['\n', '\r', '{', '}', '<'])
        && !HTML_ENTITIES
            .iter()
            .any(|(entity, _)| body.contains(entity))
}

enum Ending<'a> {
    Open,
    SelfClosing,
    Text(&'a str, &'a str),
}

fn opening(name: &str, attrs: Vec<Doc>, comments: bool, ending: Ending<'_>) -> Doc {
    let has_attributes = !attrs.is_empty();
    let mut docs = vec![Doc::text(format!("<{name}"))];
    for attr in attrs {
        docs.push(Doc::line((!comments).then_some(" "), 1, 1));
        docs.push(attr.nest(1));
    }
    match ending {
        Ending::Text(body, closing_name) => {
            let quoted = ebi_core::template::quote_string(body);
            docs.push(Doc::if_break(
                Doc::text(format!(">{body}</{closing_name}>")),
                Doc::group(vec![
                    Doc::line(None, 1, 1),
                    Doc::text(format!("text={{{quoted}}}")),
                    Doc::line(None, 0, 1),
                    Doc::text("/>"),
                ]),
            ));
        }
        Ending::Open | Ending::SelfClosing => {
            let (space, delimiter) = match ending {
                Ending::SelfClosing => (" ", "/>"),
                _ => ("", ">"),
            };
            if has_attributes {
                docs.push(Doc::line((!comments).then_some(space), 0, 1));
                docs.push(Doc::text(delimiter));
            } else {
                docs.push(Doc::text(format!("{space}{delimiter}")));
            }
        }
    }
    Doc::group(docs)
}

fn child_gap(docs: &mut Vec<Doc>, source: &str, expand: bool, indent: usize, interior: bool) {
    if !source.trim().is_empty() {
        docs.push(Doc::text(source));
    } else {
        let trimmed = source.trim_start_matches([' ', '\t']);
        let blank = interior
            && trimmed
                .strip_prefix("\r\n")
                .or_else(|| trimmed.strip_prefix(['\r', '\n']))
                .is_some_and(|rest| rest.contains(['\r', '\n']));
        docs.push(Doc::line(
            (!expand && !blank).then_some(""),
            indent,
            if blank { 2 } else { 1 },
        ));
    }
}
