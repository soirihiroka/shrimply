//! HTML white-space and wrapping controls shared by text and code elements.
use crate::{Element, Fraction, Type, Unit, Value, code::view::Presentation};
use serde::{Deserialize, Serialize};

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
                .map(|(name, ty, _)| (name, if name == "width" { Type::opt(ty) } else { ty })),
        )
    }

    pub fn list_type() -> Type {
        Type::list(Self::ty())
    }

    pub fn from_fields(fields: &imbl::OrdMap<String, Value>) -> Result<Self, String> {
        let args = crate::args::Args::named(fields, "TextCursor");
        let coordinate = |name: &str| {
            args.get(name)
                .map(|v| crate::code::values::integer(v, name))
                .transpose()
                .map(|v| v.unwrap_or(1))
        };
        let length = |name: &str| -> Result<Option<Fraction>, String> {
            let Some(value) = args.opt(name) else {
                return Ok(None);
            };
            let number = value.number()?;
            if number.unit != Unit::Length
                || !crate::math::finite(&number.value)
                || number.value < 0.into()
            {
                return Err(format!("TextCursor {name} requires a nonnegative length"));
            }
            Ok(Some(number.value))
        };
        let (line, column, width) = (coordinate("line")?, coordinate("column")?, length("width")?);
        if line == 0 || column == 0 || width == Some(0.into()) {
            return Err("TextCursor line, column, and width must be positive".into());
        }
        let shape = CursorShape::parse(args.str_or("shape", "bar")?)?;
        let color = match args.get("color") {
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
            radius: length("radius")?.unwrap_or(1.into()),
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

    pub fn list(value: &Value) -> Result<std::sync::Arc<[Self]>, String> {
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
    pub cursors: std::sync::Arc<[Cursor]>,
    #[serde(skip)]
    pub cursor_elements: std::sync::Arc<[Element]>,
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
        Recipe {
            white_space,
            overflow_wrap: if white_space.wraps() {
                self.overflow_wrap.unwrap_or(OverflowWrap::Normal)
            } else {
                OverflowWrap::Normal
            },
            width: white_space.wraps().then_some(self.width).flatten(),
        }
    }
}
pub fn tab_columns(tab_size: usize, column: usize) -> usize {
    tab_size - column % tab_size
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
