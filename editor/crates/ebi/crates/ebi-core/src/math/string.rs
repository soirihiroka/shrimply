//! Bounded, literal string operations shared by interpreted and retained calls.
use super::format;
use crate::{List, ListLength, Type, Unit, Value, code::values::NativeCost};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Op {
    Trim,
    Split,
    Replace,
    PadStart,
    PadEnd,
    PadCenter,
}

impl Op {
    pub const ALL: [Self; 6] = [
        Self::Trim,
        Self::Split,
        Self::Replace,
        Self::PadStart,
        Self::PadEnd,
        Self::PadCenter,
    ];

    pub fn name(self) -> &'static str {
        self.declaration().0
    }
    pub fn documentation(self) -> &'static str {
        self.declaration().1
    }
    pub fn declaration(self) -> (&'static str, &'static str) {
        match self {
            Self::Trim => (
                "String.trim",
                "Remove leading and trailing Unicode whitespace.",
            ),
            Self::Split => (
                "String.split",
                "Split on a nonempty literal separator, preserving empty pieces.",
            ),
            Self::Replace => (
                "String.replace",
                "Replace every non-overlapping occurrence of the literal text with new text.",
            ),
            Self::PadStart => (
                "String.pad_start",
                "Prepend fill until the text reaches the requested minimum width in Unicode scalar values. The default fill is a space.",
            ),
            Self::PadEnd => (
                "String.pad_end",
                "Append fill until the text reaches the requested minimum width in Unicode scalar values. The default fill is a space.",
            ),
            Self::PadCenter => (
                "String.pad_center",
                "Center the text in a minimum width measured in Unicode scalar values, putting an odd extra fill on the right. The default fill is a space.",
            ),
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|op| op.name() == name)
    }

    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        let mut parameters = vec![("text", Type::String, true)];
        let result = match self {
            Self::Trim => Type::String,
            Self::Split => {
                parameters.push(("separator", Type::String, true));
                Type::List(Box::new(Type::String), ListLength::Unknown)
            }
            Self::Replace => {
                parameters.extend([("from", Type::String, true), ("to", Type::String, true)]);
                Type::String
            }
            Self::PadStart | Self::PadEnd | Self::PadCenter => {
                parameters.extend([
                    ("width", Type::Numeric(Unit::Number), true),
                    ("fill", Type::String, false),
                ]);
                Type::String
            }
        };
        (parameters, result)
    }

    pub fn evaluate(
        self,
        args: &imbl::OrdMap<String, Value>,
        mut reserve: impl FnMut(NativeCost) -> Result<(), String>,
    ) -> Result<Value, String> {
        let required = |name: &str| {
            args.get(name)
                .ok_or_else(|| format!("{} missing '{name}'", self.name()))
        };
        let text = |name| required(name).and_then(Value::string);
        let source = text("text")?;
        reserve(NativeCost {
            work: args
                .values()
                .filter_map(|value| value.string().ok())
                .map(str::len)
                .sum(),
            bytes: 0,
            output_bytes: 0,
        })?;
        let mut reserve_output = |bytes| {
            if bytes > format::MAX_OUTPUT_BYTES {
                return Err("String operation exceeds the output byte limit".into());
            }
            reserve(NativeCost {
                work: bytes,
                bytes,
                output_bytes: bytes,
            })
        };
        let result = match self {
            Self::Trim => {
                let trimmed = source.trim();
                if trimmed.len() == source.len() {
                    return Ok(required("text")?.clone());
                }
                reserve_output(trimmed.len())?;
                trimmed.to_owned()
            }
            Self::Split => {
                let separator = text("separator")?;
                if separator.is_empty() {
                    return Err("split separator must not be empty".into());
                }
                let count = source.matches(separator).count() + 1;
                let bytes = source
                    .len()
                    .saturating_add(count.saturating_mul(std::mem::size_of::<Value>()));
                reserve_output(bytes)?;
                return Ok(Value::List(List::typed(
                    Type::String,
                    source
                        .split(separator)
                        .map(|part| Value::String(part.into()))
                        .collect(),
                )));
            }
            Self::Replace => {
                let from = text("from")?;
                let to = text("to")?;
                let count = source.matches(from).count();
                if count == 0 || from == to {
                    return Ok(required("text")?.clone());
                }
                let bytes = (source.len() - count * from.len())
                    .saturating_add(count.saturating_mul(to.len()));
                reserve_output(bytes)?;
                source.replace(from, to)
            }
            Self::PadStart | Self::PadEnd | Self::PadCenter => {
                let width = required("width")?.number()?.usize()?;
                let fill = if let Some(value) = args.get("fill") {
                    let mut chars = value.string()?.chars();
                    chars
                        .next()
                        .filter(|_| chars.next().is_none())
                        .ok_or("padding fill must be one Unicode scalar value")?
                } else {
                    ' '
                };
                let align = match self {
                    Self::PadStart => '>',
                    Self::PadEnd => '<',
                    _ => '^',
                };
                format::pad_text(source, width, fill, align, reserve_output)?
            }
        };
        Ok(Value::String(result.into()))
    }
}
