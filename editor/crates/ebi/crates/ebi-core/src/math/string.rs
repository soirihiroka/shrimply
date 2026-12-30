//! Bounded, literal string operations shared by interpreted and retained calls.
use super::format;
use crate::args::Args;
use crate::{List, Type, Value, code::values::NativeCost};
use serde::{Deserialize, Serialize};

define_native_ops! {
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
    pub enum Op {
        TagFilter => ("String.tag_filter","Test whether any comma-separated tag matches the tag list. Empty filters match everything."),
        Reverse => ("String.reverse","Reverse Unicode scalar values."),
        Upper => ("String.upper","Convert Unicode letters to uppercase."),
        Lower => ("String.lower","Convert Unicode letters to lowercase."),
        Slice => ("String.slice","Take length characters starting at the zero-based position."),
        Matches => ("String.matches","Compare a literal key using contains, starts_with or ends_with."),
        Find => ("String.find","Return the first or last matching character position and non-overlapping count."),
        Trim => ("String.trim", "Remove leading and trailing Unicode whitespace."),
        Split => ("String.split", "Split on a nonempty literal separator, preserving empty pieces."),
        Replace => ("String.replace", "Replace every non-overlapping occurrence of the literal text with new text."),
        PadStart => ("String.pad_start", "Prepend fill until the text reaches the requested minimum width in Unicode scalar values. The default fill is a space."),
        PadEnd => ("String.pad_end", "Append fill until the text reaches the requested minimum width in Unicode scalar values. The default fill is a space."),
        PadCenter => ("String.pad_center", "Center the text in a minimum width measured in Unicode scalar values, putting an odd extra fill on the right. The default fill is a space."),
    }
}

impl Op {
    pub fn signature(self) -> (Vec<(&'static str, Type, bool)>, Type) {
        let mut parameters = vec![("text", Type::String, true)];
        let result = match self {
            Self::Trim | Self::Reverse | Self::Upper | Self::Lower => Type::String,
            Self::Slice => {
                parameters.extend([
                    ("position", Type::number(), true),
                    ("length", Type::number(), true),
                ]);
                Type::String
            }
            Self::TagFilter => {
                parameters.push(("tags", Type::list(Type::String), true));
                Type::Bool
            }
            Self::Matches => {
                parameters.extend([
                    ("key", Type::String, true),
                    ("operation", Type::String, false),
                ]);
                Type::Bool
            }
            Self::Find => {
                parameters.extend([
                    ("search", Type::String, true),
                    ("from_end", Type::Bool, false),
                ]);
                Type::record([("position", Type::number()), ("count", Type::number())])
            }

            Self::Split => {
                parameters.push(("separator", Type::String, true));
                Type::list(Type::String)
            }
            Self::Replace => {
                parameters.extend([("from", Type::String, true), ("to", Type::String, true)]);
                Type::String
            }
            Self::PadStart | Self::PadEnd | Self::PadCenter => {
                parameters.extend([
                    ("width", Type::number(), true),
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
        let a = Args::named(args, self.name());
        let source = a.str("text")?;
        reserve(NativeCost {
            work: args
                .values()
                .filter_map(|value| value.string().ok())
                .map(str::len)
                .sum(),
            bytes: 0,
            output_bytes: 0,
        })?;
        if self == Self::TagFilter {
            let tags = a.list("tags")?;
            let words = source.split(',').map(str::trim).filter(|s| !s.is_empty());
            let count = words.clone().count();
            if count == 0 {
                return Ok(Value::Bool(true));
            }
            reserve(NativeCost {
                work: tags.iter().try_fold(tags.len(), |n, t| {
                    t.string().map(|s| n.saturating_add(s.len()))
                })?,
                bytes: count.saturating_mul(40),
                output_bytes: 0,
            })?;
            let filter = words.collect::<std::collections::HashSet<_>>();
            return Ok(Value::Bool(
                tags.iter()
                    .any(|v| v.string().is_ok_and(|s| filter.contains(s))),
            ));
        }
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
            Self::TagFilter => unreachable!(),
            Self::Matches => {
                let key = a.str("key")?;
                return Ok(Value::Bool(match a.str_or("operation", "contains")? {
                    "starts_with" => source.starts_with(key),
                    "ends_with" => source.ends_with(key),
                    "contains" => source.contains(key),
                    _ => return Err("expected starts_with, ends_with or contains".into()),
                }));
            }
            Self::Find => {
                let search = a.str("search")?;
                if search.is_empty() {
                    return Err("search string must not be empty".into());
                }
                let collect = |hits: &mut dyn Iterator<Item = (usize, &str)>| {
                    let Some((first, _)) = hits.next() else {
                        return (-1, 0);
                    };
                    (
                        source[..first].chars().count() as i64,
                        hits.count() as u64 + 1,
                    )
                };
                let (index, count) = if a.bool_or("from_end", false)? {
                    collect(&mut source.rmatch_indices(search))
                } else {
                    collect(&mut source.match_indices(search))
                };
                return Ok(Value::record([
                    ("position", Value::scalar(index)),
                    ("count", Value::scalar(count)),
                ]));
            }
            Self::Slice => {
                let offset = |s: &str, n| s.char_indices().nth(n).map_or(s.len(), |(i, _)| i);
                let tail = &source[offset(source, a.usize("position")?)..];
                let piece = &tail[..offset(tail, a.usize("length")?)];
                reserve_output(piece.len())?;
                piece.to_owned()
            }
            Self::Reverse => {
                reserve_output(source.len())?;
                source.chars().rev().collect()
            }
            Self::Upper | Self::Lower => {
                let upper = self == Self::Upper;
                let bytes = source
                    .chars()
                    .map(|c| {
                        if upper {
                            c.to_uppercase().map(char::len_utf8).sum::<usize>()
                        } else {
                            c.to_lowercase().map(char::len_utf8).sum::<usize>()
                        }
                    })
                    .sum();
                reserve_output(bytes)?;
                if upper {
                    source.to_uppercase()
                } else {
                    source.to_lowercase()
                }
            }
            Self::Trim => {
                let trimmed = source.trim();
                if trimmed.len() == source.len() {
                    return Ok(a.req("text")?.clone());
                }
                reserve_output(trimmed.len())?;
                trimmed.to_owned()
            }
            Self::Split => {
                let separator = a.str("separator")?;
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
                let (from, to) = (a.str("from")?, a.str("to")?);
                let count = source.matches(from).count();
                if count == 0 || from == to {
                    return Ok(a.req("text")?.clone());
                }
                let bytes = (source.len() - count * from.len())
                    .saturating_add(count.saturating_mul(to.len()));
                reserve_output(bytes)?;
                source.replace(from, to)
            }
            Self::PadStart | Self::PadEnd | Self::PadCenter => {
                let width = a.usize("width")?;
                let fill = if let Some(text) = a.opt_str("fill")? {
                    let mut chars = text.chars();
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
