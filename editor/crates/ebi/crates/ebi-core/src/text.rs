//! HTML white-space and wrapping controls shared by text and code elements.
use crate::{Element, Fraction, Type, Unit, Value, args::Args, code::view::Presentation};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const NORMAL_FONT_WEIGHT: u16 = 400;

pub fn parse_font_weight(value: &Value) -> Result<Fraction, String> {
    let number = value.number()?;
    if number.unit != Unit::Number || !(1.into()..=1000.into()).contains(&number.value) {
        return Err("font_weight requires a Number between 1 and 1000".into());
    }
    Ok(number.value)
}

/// A sampled edit. The original text geometry still owns layout and transforms.
#[derive(Clone, Debug, PartialEq)]
pub struct EditFrame {
    pub presentation: Presentation,
    pub fragments: imbl::Vector<Element>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Cursor {
    pub line: usize,
    pub column: usize,
    pub shape: CursorShape,
    pub color: crate::Color,
    pub width: Option<Fraction>,
    pub radius: Fraction,
}

impl Cursor {
    pub fn parameters() -> Vec<(&'static str, Type, bool)> {
        vec![
            ("line", Type::number(), true),
            ("column", Type::number(), true),
            ("shape", CursorShape::ty(), false),
            ("color", Type::Color, false),
            ("width", Type::length(), false),
            ("radius", Type::length(), false),
        ]
    }

    pub fn ty() -> Type {
        Type::record(
            Self::parameters()
                .into_iter()
                .map(|(n, ty, _)| (n, if n == "width" { Type::opt(ty) } else { ty })),
        )
    }

    pub fn list_type() -> Type {
        Type::list(Self::ty())
    }

    pub fn from_fields(fields: &imbl::OrdMap<String, Value>) -> Result<Self, String> {
        let a = Args::named(fields, "TextCursor");
        let coord = |n| {
            a.get(n)
                .map(|v| crate::code::values::integer(v, n))
                .transpose()
                .map(|v| v.unwrap_or(1))
        };
        let len = |n| -> Result<Option<Fraction>, String> {
            let Some(v) = a.opt(n) else { return Ok(None) };
            let num = v.number()?;
            if num.unit != Unit::Length || !crate::math::finite(&num.value) || num.value < 0.into()
            {
                return Err(format!("TextCursor {n} requires a nonnegative length"));
            }
            Ok(Some(num.value))
        };
        let (line, column, width) = (coord("line")?, coord("column")?, len("width")?);
        if line == 0 || column == 0 || width == Some(0.into()) {
            return Err("TextCursor line, column, and width must be positive".into());
        }
        let shape = CursorShape::parse(a.str_or("shape", "bar")?)?;
        let color = match a.get("color") {
            Some(v) => v
                .color()
                .map_err(|_| "TextCursor color requires a Color")?
                .clone(),
            None => crate::Color::parse(match shape {
                CursorShape::Bar => "blue2",
                CursorShape::Block => "#62a0ea80",
            })?,
        };
        Ok(Self {
            line,
            column,
            shape,
            color,
            width,
            radius: len("radius")?.unwrap_or(1.into()),
        })
    }

    pub fn value(&self) -> Value {
        Value::record([
            ("line", Value::scalar(self.line)),
            ("column", Value::scalar(self.column)),
            ("shape", Value::String(self.shape.name().into())),
            ("color", Value::Color(self.color.clone())),
            ("width", Value::opt(self.width.map(Value::length))),
            ("radius", Value::length(self.radius)),
        ])
    }

    pub fn list(value: &Value) -> Result<Arc<[Self]>, String> {
        const MAX_CURSORS: usize = 64;
        let list = value.list()?;
        if list.len() > MAX_CURSORS {
            return Err(format!("a text view supports up to {MAX_CURSORS} cursors"));
        }
        list.iter()
            .map(|v| Self::from_fields(v.fields()?))
            .collect()
    }
}

define_string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum WhiteSpace ("WhiteSpace") {
        Normal => "normal", Nowrap => "nowrap", Pre => "pre", PreWrap => "pre-wrap", PreLine => "pre-line",
    }
}
define_string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum OverflowWrap ("OverflowWrap") {
        Normal => "normal", BreakWord => "break-word", Anywhere => "anywhere",
    }
}
define_string_enum! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
    pub enum CursorShape ("CursorShape") { Bar => "bar", Block => "block" }
}

impl WhiteSpace {
    pub fn wraps(self) -> bool {
        !matches!(self, Self::Nowrap | Self::Pre)
    }
    pub fn preserves_spaces(self) -> bool {
        matches!(self, Self::Pre | Self::PreWrap)
    }
    pub fn preserves_newlines(self) -> bool {
        !matches!(self, Self::Normal | Self::Nowrap)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Recipe {
    pub white_space: WhiteSpace,
    pub overflow_wrap: OverflowWrap,
    pub width: Option<Fraction>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    pub white_space: Option<WhiteSpace>,
    pub overflow_wrap: Option<OverflowWrap>,
    #[serde(default)]
    pub font_weight: Option<Fraction>,
    #[serde(default, skip_serializing_if = "<[_]>::is_empty")]
    pub cursors: Arc<[Cursor]>,
    #[serde(skip)]
    pub cursor_elements: Arc<[Element]>,
    /// Constraint supplied by the layout pass, never authored or retained across revisions.
    #[serde(skip)]
    pub width: Option<Fraction>,
    #[serde(skip)]
    pub resolved: Option<Recipe>,
}

impl Layout {
    pub fn font_weight(&self) -> Fraction {
        self.font_weight
            .unwrap_or_else(|| NORMAL_FONT_WEIGHT.into())
    }

    pub fn recipe(&self, code: bool) -> Recipe {
        let white_space = self.white_space.unwrap_or(if code {
            WhiteSpace::Pre
        } else {
            WhiteSpace::Normal
        });
        let wraps = white_space.wraps();
        Recipe {
            white_space,
            overflow_wrap: if wraps {
                self.overflow_wrap.unwrap_or(OverflowWrap::Normal)
            } else {
                OverflowWrap::Normal
            },
            width: self.width.filter(|_| wraps),
        }
    }
}

pub fn tab_columns(tab_size: usize, column: usize) -> usize {
    tab_size - column % tab_size
}

/// Compact UTF-8 <-> UTF-16 offset index storing only non-ASCII byte-delta checkpoints.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Utf16Index {
    len: usize,
    utf16_len: usize,
    /// `(utf8_byte_end, utf8_byte_end - utf16_unit_end)` for non-ASCII characters.
    deltas: Vec<(usize, usize)>,
}

impl Utf16Index {
    pub fn new(text: &str) -> Self {
        let mut deltas = Vec::new();
        let mut delta = 0usize;
        for (start, ch) in text.char_indices() {
            if !ch.is_ascii() {
                delta += ch.len_utf8() - ch.len_utf16();
                deltas.push((start + ch.len_utf8(), delta));
            }
        }
        Self {
            len: text.len(),
            utf16_len: text.len() - delta,
            deltas,
        }
    }

    pub fn utf16_len(&self) -> usize {
        self.utf16_len
    }

    pub fn utf16_at_byte(&self, byte: usize) -> usize {
        let byte = byte.min(self.len);
        let idx = self.deltas.partition_point(|&(end, _)| end <= byte);
        byte - idx.checked_sub(1).map_or(0, |i| self.deltas[i].1)
    }

    pub fn raw_byte_at_utf16(&self, utf16: usize) -> usize {
        let idx = self
            .deltas
            .partition_point(|&(end, delta)| end - delta <= utf16);
        utf16 + idx.checked_sub(1).map_or(0, |i| self.deltas[i].1)
    }

    pub fn byte_at_utf16(&self, text: &str, utf16: usize) -> usize {
        text.floor_char_boundary(self.raw_byte_at_utf16(utf16).min(self.len))
    }
}

/// Convert a UTF-16 insertion offset to its containing UTF-8 boundary.
pub fn byte_at_utf16(text: &str, offset: usize) -> usize {
    let mut utf16 = 0;
    for (byte, ch) in text.char_indices() {
        utf16 += ch.len_utf16();
        if utf16 > offset {
            return byte;
        }
    }
    text.len()
}

/// Measure the valid UTF-8 prefix up to a byte offset in UTF-16 units.
pub fn utf16_at_byte(text: &str, byte: usize) -> usize {
    text[..text.floor_char_boundary(byte.min(text.len()))]
        .encode_utf16()
        .count()
}

/// CSS collapsible space excludes nonbreaking and other Unicode spaces.
pub fn collapsible(ch: char) -> bool {
    matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{000c}')
}

/// Normalize a paragraph while retaining each displayed character's original UTF-8 offset.
/// Rendering and source mapping consume this same transformation.
pub fn normalize(text: &str, mode: WhiteSpace) -> (String, Vec<usize>) {
    let mut source = Vec::new();
    let output = normalize_with(text, mode, |offset, _| source.push(offset));
    (output, source)
}

pub fn normalize_plain(text: &str, mode: WhiteSpace) -> String {
    normalize_with(text, mode, |_, _| {})
}

pub fn normalize_with(
    text: &str,
    mode: WhiteSpace,
    mut source: impl FnMut(usize, usize),
) -> String {
    let mut output = String::with_capacity(text.len());
    let mut pending_space = None;
    let mut at_line_start = true;
    let mut chars = text.char_indices().peekable();
    while let Some((offset, ch)) = chars.next() {
        let ch = if ch == '\r' {
            if chars.peek().is_some_and(|(_, next)| *next == '\n') {
                chars.next();
            }
            '\n'
        } else {
            ch
        };
        if !mode.preserves_spaces() && collapsible(ch) {
            if ch == '\n' && mode.preserves_newlines() {
                pending_space = None;
                source(offset, output.len());
                output.push('\n');
                at_line_start = true;
            } else if !at_line_start && pending_space.is_none() {
                pending_space = Some(offset);
            }
            continue;
        }
        if let Some(space) = pending_space.take() {
            source(space, output.len());
            output.push(' ');
        }
        source(offset, output.len());
        output.push(ch);
        at_line_start = ch == '\n';
    }
    output
}
