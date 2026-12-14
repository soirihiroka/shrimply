//! Pandas-style names are a typed surface over the shared SQLite plan builder.
use crate::{
    native::Context,
    prelude::{Builtin, parameter},
};
use ebi_core::{
    Type, Value,
    args::Args,
    dataframe::{Frame, Series},
};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

const FRAME: u8 = 1;
const SERIES: u8 = 2;
const GROUPED_FRAME: u8 = 4;

#[derive(Clone, Copy)]
pub(crate) enum MaterializationEffect {
    Never,
    Always,
    SeriesOnly,
}
impl MaterializationEffect {
    pub fn applies(self, series: bool) -> bool {
        match self {
            Self::Never => false,
            Self::Always => true,
            Self::SeriesOnly => series,
        }
    }
}

pub(crate) struct Definition {
    pub name: &'static str,
    documentation: &'static str,
    pub parameters: &'static [(&'static str, bool)],
    pub materialization: MaterializationEffect,
    receivers: u8,
}

macro_rules! df_def {
    (ctor $name:literal, $doc:literal, [$($p:expr),*]) => {
        Definition { name: $name, documentation: $doc, parameters: &[$($p),*], receivers: 0, materialization: MaterializationEffect::Never }
    };
    (agg $method:literal, $doc:literal) => {
        Definition {
            name: concat!("DataFrame.", $method),
            documentation: $doc,
            parameters: &[("frame", true)],
            receivers: FRAME | SERIES | GROUPED_FRAME,
            materialization: MaterializationEffect::SeriesOnly,
        }
    };
    ($method:literal, $doc:literal $(, [$($p:expr),*])? $(; recv: $r:expr)? $(; mat: $m:ident)?) => {
        Definition {
            name: concat!("DataFrame.", $method),
            documentation: $doc,
            parameters: &[("frame", true) $(, $($p),*)?],
            receivers: df_def!(@or FRAME $(, $r)?),
            materialization: df_def!(@mat $($m)?),
        }
    };
    (@or $d:expr) => { $d };
    (@or $d:expr, $v:expr) => { $v };
    (@mat) => { MaterializationEffect::Never };
    (@mat $m:ident) => { MaterializationEffect::$m };
}

const DEFINITIONS: &[Definition] = &[
    df_def!(ctor "DataFrame", "Build a table from rows. The row type describes its columns.", [("rows", true)]),
    df_def!("to_list", "Return the table's rows as an Ebi list."; recv: FRAME | SERIES; mat: Always),
    df_def!(
        "select",
        "Keep the named columns in the requested order.",
        [("columns", true)]
    ),
    df_def!("drop", "Remove named columns.", [("columns", true)]),
    df_def!(
        "rename",
        "Rename columns according to the supplied mapping.",
        [("columns", true)]
    ),
    df_def!(
        "assign",
        "Add or replace columns with the provided values.",
        [("columns", true)]
    ),
    df_def!("head", "Keep the first n rows.", [("n", false)]),
    df_def!("tail", "Keep the last n rows.", [("n", false)]),
    df_def!(
        "sort_values",
        "Sort rows by selected columns in ascending or descending order.",
        [("by", true), ("ascending", false)]
    ),
    df_def!(
        "groupby",
        "Group rows by one or more columns for later aggregation.",
        [("by", true)]
    ),
    df_def!("agg", "Aggregate selected columns according to the specified operations, respecting groups.", [("operations", true)]; recv: FRAME | GROUPED_FRAME),
    df_def!(agg "mean", "Calculate column means, respecting groups."),
    df_def!(agg "sum", "Sum numeric columns, respecting groups."),
    df_def!(agg "count", "Count present values in the table's columns or groups."),
    df_def!(agg "min", "Calculate column minima, respecting groups."),
    df_def!(agg "max", "Calculate column maxima, respecting groups."),
    df_def!(
        "merge",
        "Join another table on key columns using the selected join strategy and collision suffixes.",
        [
            ("right", true),
            ("on", true),
            ("how", false),
            ("suffixes", false)
        ]
    ),
    df_def!("isna", "Return a table of flags marking missing values."; recv: SERIES),
    df_def!("fillna", "Replace missing values with a supplied value.", [("value", true)]; recv: SERIES),
    df_def!(
        "dropna",
        "Drop rows with missing values, optionally checking just the selected columns.",
        [("subset", false)]
    ),
];

fn registry() -> &'static [Builtin] {
    static BUILTINS: OnceLock<Vec<Builtin>> = OnceLock::new();
    BUILTINS.get_or_init(|| {
        DEFINITIONS
            .iter()
            .map(|definition| {
                let mut builtin = Builtin::new(
                    definition.name,
                    definition.documentation,
                    definition
                        .parameters
                        .iter()
                        .map(|&(name, required)| {
                            parameter(
                                name,
                                match name {
                                    "ascending" => Type::Bool,
                                    "how" => Type::String,
                                    "n" => Type::number(),
                                    _ => Type::Unknown,
                                },
                                required,
                            )
                        })
                        .collect(),
                    Type::Unknown,
                    crate::prelude::Execution::Access(execute),
                );
                crate::prelude::finalize(&mut builtin);
                builtin
            })
            .collect()
    })
}
pub(crate) fn register(output: &mut Vec<Builtin>) {
    output.push(registry()[0].clone());
}
pub fn methods() -> impl Iterator<Item = &'static Builtin> {
    registry().iter().skip(1)
}
/// Receiver support belongs to the same registry used by type checking and dispatch.
/// Editors can offer methods without copying the runtime's operation names.
pub fn methods_for(receiver: &Type) -> impl Iterator<Item = &'static Builtin> {
    let receiver = match receiver {
        Type::DataFrame { groups, .. } if groups.is_empty() => FRAME,
        Type::DataFrame { .. } => GROUPED_FRAME,
        Type::Series(_) => SERIES,
        _ => 0,
    };
    registry()
        .iter()
        .zip(DEFINITIONS)
        .skip(1)
        .filter_map(move |(builtin, definition)| {
            (definition.receivers & receiver != 0).then_some(builtin)
        })
}

pub(crate) fn definition(name: &str) -> Option<&'static Definition> {
    DEFINITIONS
        .iter()
        .find(|definition| definition.name == name)
}

fn strings(value: &Value) -> Result<Vec<String>, String> {
    if let Value::String(name) = value {
        return Ok(vec![name.to_string()]);
    }
    value
        .list()?
        .iter()
        .map(|value| value.string().map(str::to_owned))
        .collect()
}
fn mapping(value: &Value) -> Result<BTreeMap<String, String>, String> {
    match value {
        Value::Record(fields) => fields
            .iter()
            .map(|(name, value)| Ok((name.clone(), value.string()?.to_owned())))
            .collect(),
        Value::Dict(fields) => fields
            .iter()
            .map(|(name, value)| {
                value
                    .as_str()
                    .map(|value| (name.clone(), value.into()))
                    .ok_or_else(|| format!("column mapping '{name}' requires a String"))
            })
            .collect(),
        _ => Err("column mappings require a named record or string-key dictionary".into()),
    }
}
fn frame(args: &imbl::OrdMap<String, Value>) -> Result<&Frame, String> {
    match args.get("frame") {
        Some(Value::DataFrame(frame)) => Ok(frame),
        Some(value) => Err(format!(
            "DataFrame method requires DataFrame, found {}",
            value.ty()
        )),
        None => Err("missing DataFrame receiver".into()),
    }
}
pub(crate) fn execute(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    if name == "DataFrame" {
        let Some(Value::List(rows)) = args.get("rows") else {
            return Err("DataFrame requires a typed List<Row>".into());
        };
        let Type::Record(columns) = rows.element_type.as_ref() else {
            return Err("DataFrame requires typed record rows".into());
        };
        context.charge_work(rows.len().saturating_mul(columns.len().saturating_add(1)))?;
        return Frame::new(rows.clone()).map(|frame| Value::DataFrame(Arc::new(frame)));
    }
    let operation = name
        .strip_prefix("DataFrame.")
        .ok_or("unknown DataFrame operation")?;
    if let Some(Value::Series(series)) = args.get("frame") {
        return match operation {
            "isna" => series.isna().map(|series| Value::Series(Arc::new(series))),
            "fillna" => series
                .fillna(args.get("value").ok_or("fillna requires value")?)
                .map(|series| Value::Series(Arc::new(series))),
            _ => Err(format!(
                "Series.{operation} is not a lazy column operation; use to_list() to request values"
            )),
        };
    }
    let a = Args::new(args);
    let frame = frame(args)?;
    let result = match operation {
        "select" => frame.select(&strings(a.req("columns")?)?),
        "drop" => frame.drop_columns(&strings(a.req("columns")?)?),
        "rename" => frame.rename(&mapping(a.req("columns")?)?),
        "assign" => {
            let Value::Record(values) = a.req("columns")? else {
                return Err("assign requires a named record of scalar/Series expressions, such as assign({ratio=df[\"a\"]/df[\"b\"]})".into());
            };
            frame.assign(&values.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
        }
        "head" | "tail" => frame.limit(a.usize_or("n", 5)?, operation == "tail"),
        "sort_values" => frame.sort(strings(a.req("by")?)?, a.bool_or("ascending", true)?),
        "groupby" => frame.groupby(strings(a.req("by")?)?),
        "agg" => frame.aggregate(&mapping(a.req("operations")?)?),
        "mean" | "sum" | "count" | "min" | "max" => {
            let operations =
                ebi_core::dataframe::default_aggregations(&frame.schema, &frame.groups, operation)?;
            frame.aggregate(&operations)
        }
        "merge" => {
            let Value::DataFrame(right) = a.req("right")? else {
                return Err("merge right must be a DataFrame".into());
            };
            let suffixes = a
                .get("suffixes")
                .map(strings)
                .transpose()?
                .unwrap_or_else(|| vec!["_x".into(), "_y".into()]);
            if suffixes.len() != 2 {
                return Err("merge suffixes must contain exactly two Strings".into());
            }
            frame.merge(
                right,
                strings(a.req("on")?)?,
                a.str_or("how", "inner")?,
                [&suffixes[0], &suffixes[1]],
            )
        }
        "dropna" => {
            let names = a
                .get("subset")
                .map(strings)
                .transpose()?
                .unwrap_or_else(|| frame.schema.keys().cloned().collect());
            let mask = names.into_iter().try_fold(None::<Series>, |prev, name| {
                let present = frame.column(&name)?.isna()?.unary("not")?;
                Ok::<_, String>(Some(match prev {
                    Some(previous) => Series::binary(
                        "and",
                        Value::Series(Arc::new(previous)),
                        Value::Series(Arc::new(present)),
                    )?,
                    None => present,
                }))
            })?;
            match mask {
                Some(mask) => frame.filter(&mask),
                None => Ok(frame.clone()),
            }
        }
        _ => Err(format!(
            "DataFrame.{operation} is not supported for this receiver"
        )),
    }?;
    Ok(Value::DataFrame(Arc::new(result)))
}

pub(crate) struct Materialization {
    pub frame: Frame,
    pub series: Option<Series>,
    pub scalar: bool,
}
impl Materialization {
    fn scalar_agg(frame: &Frame, column: &str, op: &str) -> Result<Self, String> {
        let aggregate = frame.aggregate(&BTreeMap::from([(column.into(), op.into())]))?;
        let series = aggregate.column(column)?;
        Ok(Self {
            frame: aggregate,
            series: Some(series),
            scalar: true,
        })
    }
}
pub(crate) fn materialization(
    name: &str,
    args: &imbl::OrdMap<String, Value>,
) -> Result<Option<Materialization>, String> {
    if name == "len" {
        let frame = match args.get("items") {
            Some(Value::DataFrame(frame)) => Some(frame.as_ref()),
            Some(Value::Series(series)) => Some(&series.frame),
            _ => None,
        };
        if let Some(frame) = frame {
            if !frame.groups.is_empty() {
                return Err("aggregate a grouped DataFrame before requesting its length".into());
            }
            let column = frame
                .schema
                .keys()
                .next()
                .ok_or("DataFrame has no columns")?;
            return Ok(Some(Materialization::scalar_agg(frame, column, "size")?));
        }
    }
    let Some(definition) = definition(name) else {
        return Ok(None);
    };
    if !definition
        .materialization
        .applies(matches!(args.get("frame"), Some(Value::Series(_))))
    {
        return Ok(None);
    }
    let operation = name.strip_prefix("DataFrame.").unwrap_or(name);
    let value = args.get("frame").ok_or("missing DataFrame receiver")?;
    match (operation, value) {
        ("to_list", Value::DataFrame(frame)) => Ok(Some(Materialization {
            frame: frame.as_ref().clone(),
            series: None,
            scalar: false,
        })),
        ("to_list", Value::Series(series)) => Ok(Some(Materialization {
            frame: series.frame.clone(),
            series: Some(series.as_ref().clone()),
            scalar: false,
        })),
        ("mean" | "sum" | "count" | "min" | "max", Value::Series(series)) => {
            let selected = series.frame.project_series("value", series)?;
            Ok(Some(Materialization::scalar_agg(
                &selected, "value", operation,
            )?))
        }
        _ => Ok(None),
    }
}

/// Named assigned columns are sugar for the same record argument. Timeline
/// controls remain ordinary controls, with no second evaluator or plan form.
pub(crate) fn named_assignments<T>(
    arguments: Vec<(Option<String>, T)>,
    pack: impl FnOnce(Vec<(String, T)>) -> T,
) -> Vec<(Option<String>, T)> {
    if arguments
        .iter()
        .any(|(name, _)| name.is_none() || name.as_deref() == Some("columns"))
    {
        return arguments;
    }
    let (columns, mut controls): (Vec<_>, Vec<_>) = arguments
        .into_iter()
        .partition(|(name, _)| !matches!(name.as_deref(), Some("duration" | "ease")));
    if !columns.is_empty() {
        controls.insert(
            0,
            (
                Some("columns".into()),
                pack(
                    columns
                        .into_iter()
                        .map(|(name, value)| (name.expect("named assignment"), value))
                        .collect(),
                ),
            ),
        )
    }
    controls
}
