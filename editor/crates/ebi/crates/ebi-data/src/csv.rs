use crate::{Decoder, Limits, consume, validate_columns};
use ebi_core::{Type, Value};
use serde_json::Value as Json;

pub fn decode(bytes: &[u8], ty: &Type, limits: Limits) -> Result<Value, String> {
    let Type::List(row, length) = ty else {
        return Err("CSV requires List<Row>".into());
    };
    let Type::Record(fields) = row.as_ref() else {
        return Err("CSV row type must be a record".into());
    };
    let text = std::str::from_utf8(bytes)
        .map_err(|e| format!("CSV UTF-8: {e}"))?
        .trim_start_matches('\u{feff}');
    let rows = parse(text, limits.max_values)?;
    let Some(header) = rows.first() else {
        return Err("CSV has no header".into());
    };
    validate_columns(header.iter().map(String::as_str), fields, "", "CSV column")?;
    let data_rows = &rows[1..];
    let mut decoder = Decoder::new(limits);
    decoder.charge()?;
    if !length.allows(data_rows.len()) {
        return Err(format!(
            "$: expected {ty}, found List with {} items",
            data_rows.len()
        ));
    }
    let mut out = Vec::with_capacity(data_rows.len());
    for (index, cells) in data_rows.iter().enumerate() {
        if cells.len() != header.len() {
            return Err(format!(
                "CSV row {} has {} fields, expected {}",
                index + 2,
                cells.len(),
                header.len()
            ));
        }
        if 1 > limits.max_depth {
            return Err(format!("$[{index}]: nesting limit exceeded"));
        }
        decoder.charge()?;
        let record = header
            .iter()
            .zip(cells)
            .map(|(name, text)| {
                let col_ty = &fields[name];
                let inner = match col_ty {
                    Type::Option(inner) => inner.as_ref(),
                    _ => col_ty,
                };
                let json = if matches!(col_ty, Type::Option(_)) && text.is_empty() {
                    Json::Null
                } else if *inner == Type::Bool {
                    match text.as_str() {
                        "true" => Json::Bool(true),
                        "false" => Json::Bool(false),
                        _ => {
                            return Err(format!(
                                "CSV row {} column {name}: expected true or false",
                                index + 2
                            ));
                        }
                    }
                } else {
                    Json::String(text.clone())
                };
                let value = decoder.convert(&json, col_ty, &format!("$[{index}].{name}"), 2)?;
                Ok((name.clone(), value))
            })
            .collect::<Result<Vec<_>, String>>()?;
        out.push(Value::record(record));
    }
    Ok(Value::List(ebi_core::List::typed(
        row.as_ref().clone(),
        out,
    )))
}

fn parse(text: &str, limit: usize) -> Result<Vec<Vec<String>>, String> {
    let mut rows = vec![];
    let mut row = vec![];
    let mut field = String::new();
    let mut chars = text.chars().peekable();
    let mut quoted = false;
    let mut closed = false;
    let mut remaining = limit;
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    quoted = false;
                    closed = true;
                }
            } else {
                field.push(c);
            }
            continue;
        }
        match c {
            '"' if field.is_empty() && !closed => quoted = true,
            ',' | '\n' | '\r' => {
                row.push(std::mem::take(&mut field));
                closed = false;
                consume(&mut remaining, 1, "CSV field limit exceeded")?;
                if c != ',' {
                    if c == '\r' && chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    rows.push(std::mem::take(&mut row));
                }
            }
            _ if closed => return Err("characters after closing CSV quote".into()),
            '"' => return Err("quote in unquoted CSV field".into()),
            _ => field.push(c),
        }
    }
    if quoted {
        return Err("unterminated CSV quoted field".into());
    }
    if !row.is_empty() || !field.is_empty() || closed {
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}
