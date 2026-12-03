//! Width-aware layout shared by Ebi syntax and markup.
use super::{FormatOptions, MAX_FORMATTED_BYTES};

pub(crate) struct Doc {
    width: Option<usize>,
    node: Node,
}

enum Node {
    Text(String),
    Line {
        flat: Option<&'static str>,
        depth: usize,
        count: usize,
    },
    Group(Vec<Doc>),
    Nest(usize, Box<Doc>),
    Choice(Box<Doc>, Box<Doc>),
}

impl Doc {
    pub fn text(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            width: (!text.contains(['\n', '\r'])).then(|| text.chars().count()),
            node: Node::Text(text),
        }
    }

    pub fn is_line(&self) -> bool {
        matches!(self.node, Node::Line { .. })
    }

    pub fn line(flat: Option<&'static str>, depth: usize, count: usize) -> Self {
        Self {
            width: flat.map(str::len),
            node: Node::Line { flat, depth, count },
        }
    }

    pub fn group(mut parts: Vec<Self>) -> Self {
        if parts.len() == 1 {
            return parts.pop().expect("single document");
        }
        Self {
            width: parts
                .iter()
                .try_fold(0usize, |width, doc| width.checked_add(doc.width?)),
            node: Node::Group(parts),
        }
    }

    fn starts_with_break(&self) -> Option<bool> {
        match &self.node {
            Node::Text(text) => (!text.is_empty()).then(|| text.starts_with(['\n', '\r'])),
            Node::Line { .. } => Some(true),
            Node::Group(parts) => parts.iter().find_map(Self::starts_with_break),
            Node::Nest(_, doc) | Node::Choice(_, doc) => doc.starts_with_break(),
        }
    }

    pub fn nest(self, depth: usize) -> Self {
        if depth == 0 {
            return self;
        }
        Self {
            width: self.width,
            node: Node::Nest(depth, Box::new(self)),
        }
    }

    pub fn if_break(wide: Self, narrow: Self) -> Self {
        Self {
            width: wide.width,
            node: Node::Choice(Box::new(wide), Box::new(narrow)),
        }
    }
}

pub(super) fn print(docs: &[Doc], options: FormatOptions) -> Result<String, &'static str> {
    let mut output = String::new();
    let mut indent = 0;
    let mut column = 0;
    let mut pending = 0;
    let mut docs: Vec<_> = docs.iter().rev().map(|doc| (doc, 0, false)).collect();
    loop {
        if output.len() > MAX_FORMATTED_BYTES {
            return Err(
                "formatted source exceeds the 16 MiB output budget; split this source into smaller modules",
            );
        }
        let Some((doc, depth, flat)) = docs.pop() else {
            break;
        };
        let fits = || {
            flat || doc.width.is_some_and(|width| {
                column + width <= options.line_width
                    && fits_suffix(options.line_width - column - width, &docs)
            })
        };
        match &doc.node {
            Node::Text(text) => {
                if text.is_empty() {
                    continue;
                }
                if pending > 0 {
                    if !output.is_empty() {
                        output.extend(std::iter::repeat_n('\n', pending));
                    }
                    output.push_str(&options.indentation(indent));
                    pending = 0;
                }
                if let Some(width) = doc.width {
                    column += width;
                } else {
                    column = text
                        .rsplit(['\n', '\r'])
                        .next()
                        .unwrap_or_default()
                        .chars()
                        .count();
                }
                output.push_str(text);
            }
            Node::Line {
                flat: mode,
                depth: local,
                count,
            } => {
                if let Some(text) = mode.filter(|_| flat) {
                    if pending == 0 {
                        output.push_str(text);
                        column += text.len();
                    }
                } else {
                    pending = pending.max(*count);
                    indent = depth + local;
                    column = indent * options.indent_width;
                }
            }
            Node::Group(parts) => {
                let flat = fits();
                docs.extend(parts.iter().rev().map(|part| (part, depth, flat)));
            }
            Node::Nest(delta, part) => docs.push((part, depth + delta, flat)),
            Node::Choice(wide, narrow) => {
                docs.push((if flat { wide } else { narrow }, depth, flat))
            }
        }
    }
    if !output.is_empty() {
        output.push('\n');
    }
    Ok(output)
}

/// A following closer, type annotation, or postfix operator also uses space on this line.
fn fits_suffix(mut remaining: usize, stack: &[(&Doc, usize, bool)]) -> bool {
    for &(doc, _, flat) in stack.iter().rev() {
        let width = match &doc.node {
            Node::Line { flat: space, .. } => space.filter(|_| flat).map(str::len),
            Node::Choice(_, broken) if !flat => broken.width,
            _ if !flat
                && doc.width.is_some_and(|width| width > remaining)
                && doc.starts_with_break() == Some(true) =>
            {
                return true;
            }
            _ => doc.width,
        };
        let Some(width) = width else {
            return true;
        };
        let Some(next) = remaining.checked_sub(width) else {
            return false;
        };
        remaining = next;
    }
    true
}
