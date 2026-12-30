//! Bounded, schema-driven decoding. No filesystem or network access.
#![recursion_limit = "256"]

pub mod code;
mod csv;
pub mod dataframe;
pub mod font;
pub mod inspect;
pub mod media;
mod numpy;
mod particles;
mod vdb;
pub use vdb::bake_vdb;
pub mod sqlite;
pub mod texture;
mod yaml;

use ebi_core::{Color, Number, Type, Unit, Value};
use serde_json::Value as Json;
use std::sync::Arc;

/// Width/policy changes need the same bounded shaping work as a pending source.
pub fn requires_resolution(element: &ebi_core::Element) -> bool {
    match element.geometry.as_ref() {
        ebi_core::Geometry::Code { pending, .. } => {
            *pending
                || element.layout.width.is_none()
                || element.layout.height.is_none()
                || element.layout.text.resolved != Some(element.layout.text.recipe(true))
        }
        ebi_core::Geometry::Text { pending, .. } => {
            *pending || element.layout.text.resolved != Some(element.layout.text.recipe(false))
        }
        _ => false,
    }
}

/// Deferred geometry resolution shared by rendering, layout, picking, and frame verification.
pub fn resolve_pending(
    element: &mut ebi_core::Element,
    time: ebi_core::Fraction,
) -> Result<(), String> {
    code::view::resolve_pending(element, time)?;
    font::resolve_pending(element)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct Limits {
    pub max_bytes: usize,
    pub max_values: usize,
    pub max_depth: usize,
    pub max_sql_steps: u64,
}
impl Limits {
    pub(crate) const DEFAULT: Self = Self {
        max_bytes: 64 * 1024 * 1024,
        max_values: 1024 * 1024,
        max_depth: 64,
        max_sql_steps: 1_000_000,
    };
}
impl Default for Limits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

pub(crate) fn consume(budget: &mut usize, amount: usize, message: &str) -> Result<(), String> {
    *budget = budget.checked_sub(amount).ok_or(message)?;
    Ok(())
}

pub fn decode(path: &str, bytes: &[u8], ty: &Type, limits: Limits) -> Result<Value, String> {
    if bytes.len() > limits.max_bytes {
        return Err("asset exceeds byte limit".into());
    }
    if !ty.readable() {
        return Err(format!("type {ty:?} is not readable"));
    }
    if *ty == Type::Texture {
        return texture::decode(bytes, limits).map(Value::Texture);
    }
    if let Type::Code(language) = ty {
        if limits.max_values == 0 {
            return Err("code asset exceeds value limit".into());
        }
        let text = std::str::from_utf8(bytes)
            .map_err(|error| format!("code resource '{path}' is not valid UTF-8: {error}"))?;
        return ebi_core::code::Document::read(path, text, *language)
            .and_then(code::parse)
            .map(|document| Value::Code(std::sync::Arc::new(document)));
    }
    // A string schema reads the UTF-8 source verbatim, independently
    // of extension. Structured JSON strings remain available via read<Data>/decode.
    if Type::String.accepts(ty) {
        if limits.max_values == 0 {
            return Err("text asset exceeds value limit".into());
        }
        let value = std::str::from_utf8(bytes)
            .map(|text| Value::String(text.into()))
            .map_err(|error| format!("text resource '{path}' is not valid UTF-8: {error}"))?;
        ebi_core::validate_value(ty, &value)
            .map_err(|error| format!("text resource '{path}': {error}"))?;
        return Ok(value);
    }
    let extension = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match extension.as_str() {
        "vdb" => vdb::decode(bytes, ty, limits),
        format @ ("ply" | "spz") => particles::decode(format, bytes, ty, limits),
        "csv" => csv::decode(bytes, ty, limits),
        "npy" => numpy::decode(bytes, ty, limits),
        "npz" => numpy::archive(bytes, ty, limits),
        "json" => {
            let value: Json = serde_json::from_slice(bytes).map_err(|e| format!("JSON: {e}"))?;
            validate(&value, ty, limits)
        }
        "toml" => {
            let text = std::str::from_utf8(bytes).map_err(|e| format!("TOML UTF-8: {e}"))?;
            let value: toml::Value = toml::from_str(text).map_err(|e| format!("TOML: {e}"))?;
            let value = toml_json(value)?;
            validate(&value, ty, limits)
        }
        "yaml" | "yml" => validate(&yaml::parse(bytes, limits)?, ty, limits),
        _ => Err(format!("unsupported data format '.{extension}'")),
    }
}

fn toml_json(value: toml::Value) -> Result<Json, String> {
    Ok(match value {
        toml::Value::Datetime(value) => Json::String(value.to_string()),
        toml::Value::Array(values) => Json::Array(
            values
                .into_iter()
                .map(toml_json)
                .collect::<Result<_, _>>()?,
        ),
        toml::Value::Table(values) => Json::Object(
            values
                .into_iter()
                .map(|(k, v)| Ok((k, toml_json(v)?)))
                .collect::<Result<_, String>>()?,
        ),
        value => serde_json::to_value(value).map_err(|e| e.to_string())?,
    })
}

pub(crate) fn validate_columns<'a>(
    actual: impl IntoIterator<Item = &'a str>,
    expected: &std::collections::BTreeMap<String, Type>,
    prefix: &str,
    noun: &str,
) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for name in actual {
        if !seen.insert(name) {
            return Err(format!("{prefix}duplicate {noun} '{name}'"));
        }
        if !expected.contains_key(name) {
            return Err(format!("{prefix}unknown {noun} '{name}'"));
        }
    }
    for name in expected.keys() {
        if !seen.contains(name.as_str()) {
            return Err(format!("{prefix}missing {noun} '{name}'"));
        }
    }
    Ok(())
}

pub fn validate(value: &Json, ty: &Type, limits: Limits) -> Result<Value, String> {
    Decoder::new(limits).convert(value, ty, "$", 0)
}

pub(crate) struct Decoder {
    max_depth: usize,
    budget: usize,
}

impl Decoder {
    pub(crate) fn new(limits: Limits) -> Self {
        Self {
            max_depth: limits.max_depth,
            budget: limits.max_values,
        }
    }

    pub(crate) fn charge(&mut self) -> Result<(), String> {
        consume(&mut self.budget, 1, "decoded value limit exceeded")
    }

    pub(crate) fn convert(
        &mut self,
        value: &Json,
        ty: &Type,
        path: &str,
        depth: usize,
    ) -> Result<Value, String> {
        if depth > self.max_depth {
            return Err(format!("{path}: nesting limit exceeded"));
        }
        self.charge()?;
        let bad = || format!("{path}: expected {ty}, got {}", preview(value));
        match ty {
            Type::Union(alternatives) => {
                let mut reasons = vec![];
                for alternative in alternatives {
                    match self.convert(value, alternative, path, depth) {
                        Ok(value) => return Ok(value),
                        Err(error) if reasons.len() < 4 => reasons.push(error),
                        Err(_) => {}
                    }
                }
                let extra = alternatives
                    .len()
                    .checked_sub(reasons.len())
                    .filter(|&n| n > 0)
                    .map_or(String::new(), |n| format!("; {n} more alternatives failed"));
                Err(format!(
                    "{path}: value does not match union {ty}; alternative errors: {}{extra}",
                    reasons.join("; "),
                ))
            }
            Type::Data | Type::Dict => {
                self.validate_dynamic(value, depth)?;
                if *ty == Type::Dict {
                    Ok(Value::Dict(
                        value
                            .as_object()
                            .ok_or_else(bad)?
                            .iter()
                            .map(|(k, v)| (k.clone(), Arc::new(v.clone())))
                            .collect(),
                    ))
                } else {
                    Ok(Value::Data(value.clone().into()))
                }
            }
            Type::Bool => value.as_bool().map(Value::Bool).ok_or_else(bad),
            Type::String | Type::StringLiteral(_) => {
                let decoded = value
                    .as_str()
                    .map(|v| Value::String(v.into()))
                    .ok_or_else(bad)?;
                if matches!(ty, Type::StringLiteral(_)) {
                    ebi_core::validate_value(ty, &decoded)
                        .map_err(|error| format!("{path}: {error}"))?;
                }
                Ok(decoded)
            }
            ty if let Some(unit) = ty.numeric_unit() => {
                let n = match value {
                    Json::Number(v) => {
                        ebi_core::math::cast::parse_number(&v.to_string()).map(|value| Number {
                            value,
                            unit: Unit::Number,
                        })
                    }
                    Json::String(v) => Number::parse(v),
                    _ => return Err(bad()),
                }
                .map_err(|e| format!("{path}: expected {ty}: {e}"))?;
                if n.unit != unit {
                    return Err(bad());
                }
                let decoded = Value::Number(n);
                ebi_core::validate_value(ty, &decoded)
                    .map_err(|error| format!("{path}: {error}"))?;
                Ok(decoded)
            }
            Type::Color => {
                if let Some(text) = value.as_str() {
                    return Ok(Value::Color(Color::parse(text)?));
                }
                let values = value.as_array().filter(|v| v.len() == 4).ok_or_else(bad)?;
                let mut channels = [ebi_core::Fraction::from(0); 4];
                for (i, item) in values.iter().enumerate() {
                    let Value::Fraction(ch) =
                        self.convert(item, &Type::Fraction, &format!("{path}[{i}]"), depth + 1)?
                    else {
                        unreachable!()
                    };
                    if !(ebi_core::Fraction::from(0)..=ebi_core::Fraction::from(1)).contains(&ch) {
                        return Err(format!("{path}[{i}]: color channel must be in [0,1]"));
                    }
                    channels[i] = ch;
                }
                Ok(Value::Color(Color::from(channels)))
            }
            Type::Enum { variants, .. } => {
                let (tag, fields) = if let Some(tag) = value.as_str() {
                    (tag, &[][..])
                } else {
                    let object = value.as_object().ok_or_else(bad)?;
                    if object.len() != 2 {
                        return Err(format!(
                            "{path}: enum data needs exactly 'variant' and 'fields'"
                        ));
                    }
                    (
                        object
                            .get("variant")
                            .and_then(Json::as_str)
                            .ok_or_else(bad)?,
                        object
                            .get("fields")
                            .and_then(Json::as_array)
                            .ok_or_else(bad)?
                            .as_slice(),
                    )
                };
                let types = variants.get(tag).ok_or_else(|| {
                    format!(
                        "{path}: unknown variant '{tag}'; expected {}",
                        variants.keys().cloned().collect::<Vec<_>>().join(", ")
                    )
                })?;
                if fields.len() != types.len() {
                    return Err(format!(
                        "{path}: variant '{tag}' needs {} fields",
                        types.len()
                    ));
                }
                let fields = fields
                    .iter()
                    .zip(types)
                    .enumerate()
                    .map(|(i, (v, ty))| {
                        self.convert(v, ty, &format!("{path}.fields[{i}]"), depth + 1)
                    })
                    .collect::<Result<_, _>>()?;
                Ok(Value::Variant {
                    ty: ty.clone().into(),
                    tag: tag.into(),
                    fields,
                })
            }
            Type::Fraction => {
                let text = match value {
                    Json::String(v) => v.clone(),
                    Json::Number(v) => v.to_string(),
                    _ => return Err(bad()),
                };
                Ok(Value::Fraction(ebi_core::math::cast::parse_number(&text)?))
            }
            Type::Option(_) if value.is_null() => Ok(Value::None),
            Type::Option(inner) => Ok(Value::some(self.convert(value, inner, path, depth + 1)?)),
            Type::Record(fields) => {
                let object = value.as_object().ok_or_else(bad)?;
                validate_columns(
                    object.keys().map(String::as_str),
                    fields,
                    &format!("{path}: "),
                    "field",
                )?;
                let out = fields
                    .iter()
                    .map(|(name, ty)| {
                        Ok((
                            name.clone(),
                            self.convert(&object[name], ty, &format!("{path}.{name}"), depth + 1)?,
                        ))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                Ok(Value::record(out))
            }
            Type::List(inner, _) | Type::Array(inner) => {
                let rows = value.as_array().ok_or_else(bad)?;
                if let Type::List(_, length) = ty
                    && !length.allows(rows.len())
                {
                    return Err(format!(
                        "{path}: expected {ty}, found List with {} items",
                        rows.len()
                    ));
                }
                let values = rows
                    .iter()
                    .enumerate()
                    .map(|(i, v)| self.convert(v, inner, &format!("{path}[{i}]"), depth + 1))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(match ty {
                    Type::Array(_) => Value::Array {
                        element_type: inner.clone().into(),
                        shape: vec![values.len()],
                        values: values.into(),
                    },
                    _ => Value::List(ebi_core::List::typed(inner.as_ref().clone(), values)),
                })
            }
            _ => Err(format!("{path}: {ty:?} cannot be decoded from this format")),
        }
    }

    fn validate_dynamic(&mut self, value: &Json, depth: usize) -> Result<(), String> {
        if depth > self.max_depth {
            return Err("dynamic data nesting limit exceeded".into());
        }
        let mut visit = |item| {
            self.charge()?;
            self.validate_dynamic(item, depth + 1)
        };
        match value {
            Json::Array(items) => items.iter().try_for_each(&mut visit),
            Json::Object(fields) => fields.values().try_for_each(&mut visit),
            _ => Ok(()),
        }
    }
}

fn preview(value: &Json) -> String {
    match value {
        Json::String(value) => {
            let short = value.chars().take(120).collect::<String>();
            let suffix = if value.chars().count() > 120 {
                "…"
            } else {
                ""
            };
            format!("string {short:?}{suffix}")
        }
        Json::Array(values) => format!("array with {} items", values.len()),
        Json::Object(values) => format!("object with {} fields", values.len()),
        Json::Null => "null".into(),
        Json::Bool(value) => value.to_string(),
        Json::Number(_) => "a number".into(),
    }
}

/// Reuse the payload when a value has already crossed the unstructured boundary.
pub fn to_shared_json(value: &Value) -> Result<Arc<Json>, String> {
    match value {
        Value::Data(value) => Ok(value.clone()),
        value => to_json(value).map(Arc::new),
    }
}

use std::io::{self, Write};
struct Output(Vec<u8>, usize);
impl Write for Output {
    fn write(&mut self, src: &[u8]) -> io::Result<usize> {
        if src.len() > self.1 - self.0.len() {
            return Err(io::Error::other("bake exceeds byte limit"));
        }
        self.0.extend_from_slice(src);
        Ok(src.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Convert language data to ordinary data, preserving the unstructured boundary.
/// Charge every occurrence of a shared value. Stream into a size-limited
/// buffer so JSON escaping and rational expansions cannot bypass the cap.
pub fn bake(value: &Value, mut budget: Limits) -> Result<Vec<u8>, String> {
    fn visit(v: &Value, out: &mut Output, budget: &mut Limits, depth: usize) -> Result<(), String> {
        if depth > budget.max_depth {
            return Err("bake exceeds nesting limit".into());
        }
        consume(&mut budget.max_values, 1, "bake exceeds value limit")?;
        let put = |out: &mut Output, bytes: &[u8]| out.write_all(bytes).map_err(|e| e.to_string());
        match v{
            Value::Record(fields)=>{
                put(out,b"{")?;
                for (index,(key,item)) in fields.iter().enumerate(){
                    if index>0{put(out,b",")?}
                    serde_json::to_writer(&mut *out,key).map_err(|e|e.to_string())?;
                    put(out,b":")?;
                    visit(item,out,budget,depth+1)?;
                }
                put(out,b"}")
            }
            Value::List(_)=>{
                put(out,b"[")?;
                for (index,item) in v.list()?.iter().enumerate(){
                    if index>0{put(out,b",")?}
                    visit(item,out,budget,depth+1)?;
                }
                put(out,b"]")
            }
            Value::Some(inner)=>{
                if matches!(inner.as_ref(),Value::None){return Err("nested Some(None) cannot round-trip through JSON".into())}
                visit(inner,out,budget,depth+1)
            }
            Value::String(text)=>serde_json::to_writer(out,text.as_ref()).map_err(|e|e.to_string()),
            Value::Number(_)|Value::Fraction(_)|Value::Bool(_)|Value::None|Value::Color(_)=>{
                if matches!(v,Value::Color(_)){
                    if depth==budget.max_depth{return Err("bake exceeds nesting limit".into())}
                    consume(&mut budget.max_values,4,"bake exceeds value limit")?;
                }
                serde_json::to_writer(out,&to_json(v)?).map_err(|e|e.to_string())
            }
            _=>Err("bake supports typed records, lists, options, numbers, strings, colors and booleans. Wrap explicit 3D objects in BakeGeometry3D.".into())
        }
    }
    let mut out = Output(Vec::new(), budget.max_bytes);
    visit(value, &mut out, &mut budget, 0)?;
    Ok(out.0)
}

pub fn to_json(value: &Value) -> Result<Json, String> {
    Ok(match value {
        Value::Data(value) => value.as_ref().clone(),
        Value::Dict(values) => Json::Object(
            values
                .iter()
                .map(|(k, v)| (k.clone(), v.as_ref().clone()))
                .collect(),
        ),
        Value::Bool(value) => Json::Bool(*value),
        Value::String(value) => Json::String(value.to_string()),
        Value::Number(n) => {
            if n.unit == Unit::Number && n.value.denom() == Some(&1) {
                let text = n.value.to_string();
                Json::Number(
                    text.parse::<serde_json::Number>()
                        .map_err(|e| e.to_string())?,
                )
            } else {
                let (value, suffix) = n.display_parts()?;
                Json::String(format!("{value}{suffix}"))
            }
        }
        Value::Color(color) => Json::Array(
            color
                .0
                .to_array()
                .into_iter()
                .map(|channel| Json::String(channel.to_string()))
                .collect(),
        ),
        Value::Variant { tag, fields, .. } => {
            serde_json::json!({"variant":tag,"fields":fields.iter().map(to_json).collect::<Result<Vec<_>,_>>()?})
        }
        Value::Fraction(value) => Json::String(value.to_string()),
        Value::List(_) | Value::Array { .. } => Json::Array(
            value
                .list()?
                .iter()
                .map(to_json)
                .collect::<Result<_, _>>()?,
        ),
        Value::Record(fields) => Json::Object(
            fields
                .iter()
                .map(|(k, v)| Ok((k.clone(), to_json(v)?)))
                .collect::<Result<_, String>>()?,
        ),
        Value::Some(value) => to_json(value)?,
        Value::None => Json::Null,
        _ => {
            return Err(format!(
                "{} cannot be converted to unstructured data",
                value.ty()
            ));
        }
    })
}
