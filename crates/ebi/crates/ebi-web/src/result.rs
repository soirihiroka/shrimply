use ebi_core::{
    Color, Value,
    dataframe::{Expression, Frame},
    math,
};
use ebi_data::Limits;
use serde::Serialize;
use serde_json::Value as Json;

const MAX_INSPECTED_VALUES: usize = 2_000;
const MAX_TABLE_ROWS: usize = 100;
const MAX_TEXT_CHARS: usize = 2_000;

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(super) enum Node {
    Scalar {
        text: String,
        tone: &'static str,
    },
    Tree {
        label: String,
        entries: Vec<(String, Node)>,
        omitted: usize,
    },
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<Node>>,
        truncated: bool,
    },
}

pub(super) fn inspect(value: &Value, limits: Limits) -> Node {
    Inspector {
        remaining: MAX_INSPECTED_VALUES,
        limits,
    }
    .value(value)
}

pub(super) fn input_default(value: &Value) -> Option<String> {
    if let Value::Color(color) = value
        && let Ok(hex) = color_hex(color)
        && Color::parse(&hex).is_ok_and(|parsed| &parsed == color)
    {
        return Some(Json::String(hex).to_string());
    }
    ebi_data::to_json(value).ok().map(|json| json.to_string())
}

fn color_hex(color: &Color) -> Result<String, String> {
    let [r, g, b, a] = color.rgba8()?;
    Ok(if a == u8::MAX {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    })
}

struct Inspector {
    remaining: usize,
    limits: Limits,
}

fn scalar(text: impl AsRef<str>, tone: &'static str) -> Node {
    let mut chars = text.as_ref().chars();
    let mut text: String = chars.by_ref().take(MAX_TEXT_CHARS).collect();
    if chars.next().is_some() {
        text.push('…');
    }
    Node::Scalar { text, tone }
}

fn indexed<T>(items: impl Iterator<Item = T>) -> impl Iterator<Item = (String, T)> {
    items
        .enumerate()
        .map(|(index, item)| (index.to_string(), item))
}

impl Inspector {
    fn value(&mut self, value: &Value) -> Node {
        match value {
            Value::Some(value) => self.value(value),
            Value::None => scalar("None", "muted"),
            Value::Unit => scalar("()", "muted"),
            Value::Bool(value) => scalar(value.to_string(), "boolean"),
            Value::String(value) => scalar(value, "string"),
            Value::Number(number) => {
                let text = if number.unit == ebi_core::Unit::Duration {
                    math::format::value(value, "", None)
                } else {
                    number
                        .display_parts()
                        .map(|(value, suffix)| format!("{value}{suffix}"))
                };
                scalar(text.unwrap_or_else(|_| number.value.to_string()), "number")
            }
            Value::Fraction(value) => scalar(value.to_string(), "number"),
            Value::Color(color) => color_hex(color).map_or_else(
                |message| scalar(message, "muted"),
                |text| scalar(text, "color"),
            ),
            Value::List(list) => self.tree(
                format!("List ({})", list.len()),
                list.len(),
                indexed(list.values.iter()),
                Self::value,
            ),
            Value::Array { shape, values, .. } => self.tree(
                format!(
                    "Array [{}]",
                    shape
                        .iter()
                        .map(usize::to_string)
                        .collect::<Vec<_>>()
                        .join(" × ")
                ),
                values.len(),
                indexed(values.iter()),
                Self::value,
            ),
            Value::Record(fields) => self.tree(
                format!("Record ({})", fields.len()),
                fields.len(),
                fields.iter().map(|(key, item)| (key.clone(), item)),
                Self::value,
            ),
            Value::Variant { tag, fields, .. } if !fields.is_empty() => self.tree(
                tag.clone(),
                fields.len(),
                indexed(fields.iter()),
                Self::value,
            ),
            Value::Variant { tag, .. } => scalar(tag, "muted"),
            Value::Data(value) => self.json(value),
            Value::Dict(fields) => self.tree(
                format!("Dict ({})", fields.len()),
                fields.len(),
                fields.iter().map(|(key, item)| (key.clone(), item)),
                Self::json,
            ),
            Value::DataFrame(frame) if !frame.groups.is_empty() => scalar(
                format!("DataFrame grouped by {}", frame.groups.join(", ")),
                "muted",
            ),
            Value::DataFrame(frame) => self.table(frame),
            Value::Series(series) => {
                let name = match series.expression.as_ref() {
                    Expression::Column(name) => name,
                    _ => "Value",
                };
                series.frame.project_series(name, series).map_or_else(
                    |message| scalar(message, "muted"),
                    |frame| self.table(&frame),
                )
            }
            Value::Texture(texture) => scalar(
                format!("Texture {} × {}", texture.width(), texture.height()),
                "muted",
            ),
            Value::Code(code) => scalar(&code.text, "plain"),
            Value::Random(seed) => scalar(format!("Random({seed})"), "muted"),
            Value::Sql(sql) => scalar(&sql.text, "plain"),
            Value::SqlIdent(name) => scalar(name, "plain"),
            Value::Template(template) => template.render(self.limits.max_bytes).map_or_else(
                |message| scalar(message, "muted"),
                |text| scalar(text, "plain"),
            ),
            Value::Function { key, .. } => scalar(key, "muted"),
            value => scalar(value.ty().to_string(), "muted"),
        }
    }

    fn json(&mut self, value: &Json) -> Node {
        match value {
            Json::Object(fields) => self.tree(
                format!("Object ({})", fields.len()),
                fields.len(),
                fields.iter().map(|(key, item)| (key.clone(), item)),
                Self::json,
            ),
            Json::Array(values) => self.tree(
                format!("Array ({})", values.len()),
                values.len(),
                indexed(values.iter()),
                Self::json,
            ),
            Json::String(value) => scalar(value, "string"),
            Json::Bool(_) => scalar(value.to_string(), "boolean"),
            Json::Number(_) => scalar(value.to_string(), "number"),
            Json::Null => scalar("null", "muted"),
        }
    }

    fn tree<T>(
        &mut self,
        label: String,
        len: usize,
        entries: impl IntoIterator<Item = (String, T)>,
        show: impl Fn(&mut Self, T) -> Node,
    ) -> Node {
        let mut nodes = Vec::new();
        for (key, value) in entries {
            if self.remaining == 0 {
                break;
            }
            self.remaining -= 1;
            nodes.push((key, show(self, value)));
        }
        Node::Tree {
            label,
            omitted: len - nodes.len(),
            entries: nodes,
        }
    }

    fn table(&mut self, frame: &Frame) -> Node {
        if self.remaining < frame.schema.len() {
            return scalar(
                "DataFrame exceeds the remaining result display limit",
                "muted",
            );
        }
        let columns: Vec<_> = frame.schema.keys().cloned().collect();
        let max_rows = MAX_TABLE_ROWS.min(self.remaining / columns.len());
        let result = frame
            .limit(max_rows + 1, false)
            .and_then(|frame| ebi_data::dataframe::collect(&frame, None, self.limits));
        let values = match result {
            Ok(Value::List(list)) => list.values,
            Ok(_) => unreachable!("a DataFrame query returns a list of records"),
            Err(message) => return scalar(message, "muted"),
        };
        let truncated = values.len() > max_rows;
        let rows = values
            .iter()
            .take(max_rows)
            .map(|value| {
                let Value::Record(fields) = value else {
                    unreachable!("a DataFrame row is a record");
                };
                self.remaining -= columns.len();
                columns
                    .iter()
                    .map(|column| self.value(&fields[column]))
                    .collect()
            })
            .collect();
        Node::Table {
            columns,
            rows,
            truncated,
        }
    }
}
