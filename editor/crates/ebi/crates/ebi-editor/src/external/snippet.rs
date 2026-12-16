//! Parse TextMate insertions into indented text and linked editor fields.
use super::{CompletionEdit, Range, line_at, pointer};
use regex::{Regex, RegexBuilder};
use std::{collections::BTreeMap, iter::Peekable, path::Path, str::Chars};

// Mirrored defaults and global replacements can otherwise expand exponentially.
pub(super) const MAX_BYTES: usize = 1 << 20;

#[derive(Clone, Debug)]
pub(super) struct Field {
    pub range: Range<usize>,
    pub depth: usize,
    transform: Option<Box<Transform>>,
}

impl Field {
    pub fn render(&self, value: &str) -> Option<String> {
        match &self.transform {
            Some(transform) => transform.apply(value),
            None => Some(value.to_owned()),
        }
    }
}

struct Expansion<'a> {
    chars: Peekable<Chars<'a>>,
    source: &'a str,
    at: usize,
    uri: &'a str,
    indent: &'a str,
    text: String,
    stops: BTreeMap<u32, Vec<Field>>,
}

impl CompletionEdit {
    /// Expand a snippet at a completion prefix. The replaced prefix isn't a
    /// selection, so TM_SELECTED_TEXT falls through to its supplied default.
    pub fn snippet(range: Range<usize>, body: &str, source: &str, uri: &str) -> Option<Self> {
        source.get(range.clone())?;
        let line = source[..range.start].rsplit(['\r', '\n']).next()?;
        let mut expansion = Expansion {
            chars: body.chars().peekable(),
            source,
            at: range.start,
            uri,
            indent: &line[..line.len() - line.trim_start_matches([' ', '\t']).len()],
            text: String::with_capacity(body.len()),
            stops: BTreeMap::new(),
        };
        expansion.expand(0, true)?;
        let mut edit = Self::new(range, expansion.text);
        let exit = expansion.stops.remove(&0).unwrap_or_else(|| {
            vec![Field {
                range: edit.text.len()..edit.text.len(),
                transform: None,
                depth: 0,
            }]
        });
        edit.stops = expansion.stops.into_values().collect();
        edit.stops.push(exit);
        Some(edit)
    }
}

impl Expansion<'_> {
    fn variable(&self, name: &str) -> Option<String> {
        let path = Path::new(self.uri.strip_prefix("file://").unwrap_or(self.uri));
        let value = match name {
            "TM_CURRENT_LINE" => self.source[line_at(self.source, self.at)].trim_end_matches('\r'),
            "TM_CURRENT_WORD" => &self.source[pointer::code_word(self.source, self.at)],
            "TM_FILENAME" => path.file_name()?.to_str()?,
            "TM_FILENAME_BASE" => path.file_stem()?.to_str()?,
            "TM_DIRECTORY" => path.parent()?.to_str()?,
            "TM_FILEPATH" => path.to_str()?,
            "TM_LINE_INDEX" | "TM_LINE_NUMBER" => {
                let line = self.source[..self.at].matches('\n').count();
                return Some((line + usize::from(name == "TM_LINE_NUMBER")).to_string());
            }
            "CURSOR_INDEX" => "0",
            "CURSOR_NUMBER" => "1",
            _ => return None,
        };
        (!value.is_empty()).then(|| value.to_owned())
    }

    fn expand(&mut self, depth: usize, write: bool) -> Option<()> {
        if depth > 64 {
            return None;
        }
        while let Some(c) = self.chars.next() {
            match c {
                '}' if depth > 0 => return Some(()),
                '$' => self.field(depth, write)?,
                '\\' if matches!(self.chars.peek(), Some('$' | '}' | '\\')) => {
                    let escaped = self.chars.next()?;
                    if write {
                        self.text.push(escaped);
                    }
                }
                _ if write => {
                    self.text.push(c);
                    if c == '\n' {
                        self.text.push_str(self.indent);
                    }
                }
                _ => {}
            }
            if self.text.len() > MAX_BYTES {
                return None;
            }
        }
        (depth == 0).then_some(())
    }

    fn field(&mut self, depth: usize, write: bool) -> Option<()> {
        let braced = self.chars.next_if_eq(&'{').is_some();
        let mut index = None;
        let mut value = if self.chars.peek()?.is_ascii_digit() {
            let id = number(&mut self.chars)?;
            index = Some(id);
            self.stops
                .get(&id)
                .map(|group| self.text[group[0].range.clone()].to_owned())
        } else {
            let mut name = String::new();
            while let Some(c) = self
                .chars
                .next_if(|c| *c == '_' || c.is_ascii_alphanumeric())
            {
                name.push(c);
            }
            if name.is_empty() {
                return None;
            }
            let value = self.variable(&name);
            let fallback = braced && self.chars.peek() == Some(&':');
            if write
                && !fallback
                && value.is_none()
                && !matches!(
                    name.as_str(),
                    "TM_SELECTED_TEXT" | "TM_CURRENT_WORD" | "TM_CURRENT_LINE"
                )
            {
                return None;
            }
            value
        };
        let start = self.text.len();
        let mut transform = None;
        if braced {
            match self.chars.next()? {
                ':' => self.expand(depth + 1, write && value.is_none())?,
                '|' if index.is_some() => {
                    let mut first = true;
                    loop {
                        let c = match self.chars.next()? {
                            '|' if self.chars.next_if_eq(&'}').is_some() => break,
                            ',' => {
                                first = false;
                                continue;
                            }
                            '\\' => self.chars.next()?,
                            c => c,
                        };
                        if first && write && value.is_none() {
                            self.text.push(c);
                        }
                    }
                }
                '/' => {
                    let t = Transform::parse(&mut self.chars)?;
                    if index.is_some() && value.is_none() && write {
                        return None;
                    }
                    value = Some(t.apply(value.as_deref().unwrap_or_default())?);
                    transform = Some(Box::new(t));
                }
                '}' => {}
                _ => return None,
            }
        }
        if write {
            if let Some(value) = value {
                self.text.push_str(&value);
            }
            if let Some(id) = index {
                let fields = self.stops.entry(id).or_default();
                if fields.last().is_some_and(|f| f.range.end > start) {
                    return None;
                }
                fields.push(Field {
                    range: start..self.text.len(),
                    depth,
                    transform,
                });
            }
        }
        Some(())
    }
}

fn number(chars: &mut Peekable<Chars<'_>>) -> Option<u32> {
    let mut n = chars.next()?.to_digit(10)?;
    while let Some(c) = chars.next_if(char::is_ascii_digit) {
        n = n.checked_mul(10)?.checked_add(c.to_digit(10)?)?;
    }
    Some(n)
}

#[derive(Clone, Debug)]
struct Transform {
    pattern: Regex,
    format: Box<[Part]>,
    global: bool,
}

#[derive(Clone, Debug)]
enum Part {
    Text(Box<str>),
    Capture(usize, Box<str>),
}

impl Transform {
    fn parse(chars: &mut Peekable<Chars<'_>>) -> Option<Self> {
        let mut pattern = String::new();
        loop {
            match chars.next()? {
                '/' => break,
                '\\' => {
                    let next = chars.next()?;
                    if next != '/' {
                        pattern.push('\\');
                    }
                    pattern.push(next);
                }
                c => pattern.push(c),
            }
        }
        // Parse once for both expansion and live edits. A capture format such
        // as ${1:/capitalize} consumes its own slash.
        let mut format = Vec::new();
        let mut literal = String::new();
        loop {
            let c = chars.next()?;
            match c {
                '/' | '$' => {
                    if !literal.is_empty() {
                        format.push(Part::Text(std::mem::take(&mut literal).into()));
                    }
                    if c == '/' {
                        break;
                    }
                    let braced = chars.next_if_eq(&'{').is_some();
                    let id = number(chars)? as usize;
                    let mut spec = String::new();
                    if braced && chars.next_if_eq(&':').is_some() {
                        loop {
                            match chars.next()? {
                                '}' => break,
                                '\\' => spec.push(chars.next()?),
                                c => spec.push(c),
                            }
                        }
                    } else if braced {
                        chars.next_if_eq(&'}')?;
                    }
                    format.push(Part::Capture(id, spec.into()));
                }
                '\\' => literal.push(chars.next()?),
                _ => literal.push(c),
            }
        }
        let mut builder = RegexBuilder::new(&pattern);
        let mut global = false;
        loop {
            match chars.next()? {
                'g' => global = true,
                'i' => {
                    builder.case_insensitive(true);
                }
                'm' => {
                    builder.multi_line(true);
                }
                's' => {
                    builder.dot_matches_new_line(true);
                }
                'u' => {}
                '}' => break,
                _ => return None,
            }
        }
        Some(Self {
            pattern: builder.build().ok()?,
            format: format.into(),
            global,
        })
    }

    fn apply(&self, value: &str) -> Option<String> {
        let mut text = String::new();
        let mut start = 0;
        for captures in self.pattern.captures_iter(value) {
            let found = captures.get(0)?;
            text.push_str(&value[start..found.start()]);
            for part in &self.format {
                match part {
                    Part::Text(literal) => text.push_str(literal),
                    Part::Capture(id, spec) => {
                        let value = captures.get(*id).map_or("", |m| m.as_str());
                        format_capture(&mut text, value, spec)?;
                    }
                }
                if text.len() > MAX_BYTES {
                    return None;
                }
            }
            start = found.end();
            if !self.global {
                break;
            }
        }
        text.push_str(&value[start..]);
        (text.len() <= MAX_BYTES).then_some(text)
    }
}

fn format_capture(text: &mut String, value: &str, spec: &str) -> Option<()> {
    let capitalize = |text: &mut String, word: &str| {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            text.extend(first.to_uppercase());
            text.push_str(chars.as_str());
        }
    };
    match spec {
        "/upcase" => text.push_str(&value.to_uppercase()),
        "/downcase" => text.push_str(&value.to_lowercase()),
        "/capitalize" => capitalize(text, value),
        "/camelcase" | "/pascalcase" => {
            for (i, word) in value
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .enumerate()
            {
                if i == 0 && spec == "/camelcase" {
                    text.push_str(&word.to_lowercase());
                } else {
                    capitalize(text, word);
                }
            }
        }
        _ if spec.starts_with('/') => return None,
        _ if spec.starts_with('+') => {
            if !value.is_empty() {
                text.push_str(&spec[1..]);
            }
        }
        _ if spec.starts_with('?') => {
            let (yes, no) = spec[1..].split_once(':')?;
            text.push_str(if value.is_empty() { no } else { yes });
        }
        _ => text.push_str(if value.is_empty() {
            spec.strip_prefix('-').unwrap_or(spec)
        } else {
            value
        }),
    }
    Some(())
}
