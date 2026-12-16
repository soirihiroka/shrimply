//! The plot kernels only need a numeric domain. Keep category and time
//! metadata on the scale so each panel can share the same ticks and labels.
use super::*;
use math::chart::calendar;

pub(super) const MAX_TICKS: usize = 1000;

fn schema(extra: Option<(&str, Type)>) -> Type {
    Type::record(
        [
            ("domain", Type::vec(Type::number(), 2)),
            ("range", Type::vec(Type::length(), 2)),
            ("clamp", Type::Bool),
        ]
        .into_iter()
        .chain(extra),
    )
}

fn category_type() -> Type {
    schema(Some(("categories", Type::list(Type::String))))
}

fn date_type() -> Type {
    schema(Some(("origin", Type::String)))
}

pub(super) fn scale_type() -> Type {
    Type::union_of([schema(None), category_type(), date_type()])
}

pub(super) fn register(out: &mut Vec<Builtin>) {
    let range = || Type::vec(Type::length(), 2);
    register_builtins! { out;
        pure "LinearScale"("domain": Type::vec(Type::number(), 2), "range": range(), ?"clamp": Type::Bool)
            -> schema(None), evaluate, "Map a numeric input domain onto an output range, with optional clamping.";
        pure "CategoryScale"("domain": Type::list(Type::String), "range": range())
            -> category_type(), evaluate, "Center each unique category in an equal band, in domain order.";
        pure "DateTimeScale"("domain": Type::vec(Type::String, 2), "range": range(), ?"clamp": Type::Bool)
            -> date_type(), evaluate, "Map dates or RFC 3339 timestamps onto a UTC axis measured in seconds from its start.";
        pure "scale_input"("scale": Type::union_of([category_type(), date_type()]), "value": Type::String)
            -> Type::number(), evaluate, "Convert a category or timestamp to a numeric plot coordinate.";
        pure "scale_value"("scale": scale_type(), "value": Type::union_of([Type::number(), Type::String]))
            -> Type::length(), evaluate, "Map a number, category or date to its position on the scale.";
    }
}

fn evaluate(
    name: &str,
    args: &OrdMap<String, Value>,
    mut context: Context<'_>,
) -> Result<Value, String> {
    let a = Args::new(args);
    if matches!(name, "scale_value" | "scale_input") {
        let scale = a.req("scale")?;
        let fields = Args::new(scale.fields()?);
        let input = a.req("value")?;
        let value = match input {
            Value::String(text) => {
                if let Some(categories) = fields.opt_list("categories")? {
                    context.charge_work(categories.len())?;
                    let i = categories
                        .iter()
                        .position(|v| v == input)
                        .ok_or("unknown category on this scale")?;
                    Fraction::from(i as u64)
                } else {
                    let origin = fields
                        .opt_str("origin")?
                        .ok_or("LinearScale expects a numeric value")?;
                    calendar::elapsed(origin, text)?
                }
            }
            value => value.number()?.value,
        };
        return if name == "scale_input" {
            Ok(Value::scalar(value))
        } else {
            Value::approx(parse_scale(scale)?.map(math::to_f64(value)?)?, Unit::Length)
        };
    }
    let domain = a.req("domain")?;
    let mut fields = OrdMap::new();
    let numeric = match name {
        "CategoryScale" => {
            let labels = domain.list()?;
            if !(1..=MAX_TICKS).contains(&labels.len()) {
                return Err(format!("CategoryScale requires 1 to {MAX_TICKS} labels"));
            }
            context.charge_work(labels.len())?;
            let mut unique = BTreeSet::new();
            for label in labels {
                let text = label.string()?;
                if text.trim().is_empty() || !unique.insert(text) {
                    return Err("categories must be nonempty and unique".into());
                }
            }
            fields.insert("categories".to_owned(), domain.clone());
            Value::from_vector(vec![-0.5, labels.len() as f64 - 0.5], Unit::Number)?
        }
        "DateTimeScale" => {
            let bounds = domain.list()?;
            if bounds.len() != 2 {
                return Err("DateTimeScale needs two timestamps".into());
            }
            let span = calendar::elapsed(bounds[0].string()?, bounds[1].string()?)?;
            fields.insert("origin".to_owned(), bounds[0].clone());
            Value::List(List::typed(
                Type::number(),
                vec![Value::scalar(0), Value::scalar(span)],
            ))
        }
        _ => domain.clone(),
    };
    fields.insert("domain".to_owned(), numeric);
    fields.insert("range".to_owned(), a.req("range")?.clone());
    fields.insert("clamp".to_owned(), Value::Bool(a.bool_or("clamp", false)?));
    let scale = Value::Record(fields);
    parse_scale(&scale)?;
    Ok(scale)
}

/// Supply automatic ticks and text through the regular Axis and Grid checks.
pub(super) fn axis_args(a: Args<'_>, axis: bool) -> Result<Option<OrdMap<String, Value>>, String> {
    let scale = Args::new(a.req("scale")?.fields()?);
    let categories = scale.opt_list("categories")?;
    let origin = scale.opt_str("origin")?;
    if categories.is_none() && origin.is_none() {
        return Ok(None);
    }
    let ticks = if let Some(values) = a.opt_list("ticks")? {
        values
            .iter()
            .map(|v| Ok(v.number()?.value))
            .collect::<Result<Vec<_>, String>>()?
    } else if let Some(categories) = categories {
        let count = a.usize_in("tick_count", 1, MAX_TICKS, MAX_TICKS)?;
        let step = categories.len().div_ceil(count);
        (0..categories.len())
            .step_by(step.max(1))
            .map(|i| Fraction::from(i as u64))
            .collect()
    } else {
        let span = scale
            .list("domain")?
            .back()
            .ok_or("missing date domain")?
            .number()?
            .value;
        calendar::ticks(span, a.usize_in("tick_count", 2, 100, 4)?)?
    };
    let mut args = a.map.clone();
    if axis && a.opt("labels").is_none() && a.bool_or("show_labels", true)? {
        let labels = if let Some(origin) = origin {
            calendar::labels(origin, &ticks, a.opt_str("format")?)?
                .into_iter()
                .map(|s| Value::String(s.into()))
                .collect()
        } else {
            let categories = categories.ok_or("missing categories")?;
            if a.opt("format").is_some() {
                return Err("use labels instead of format on a categorical axis".into());
            }
            ticks
                .iter()
                .map(|&tick| {
                    let i = Number {
                        value: tick,
                        unit: Unit::Number,
                    }
                    .usize()?;
                    categories
                        .get(i)
                        .cloned()
                        .ok_or_else(|| "tick outside category domain".to_owned())
                })
                .collect::<Result<Vec<_>, String>>()?
        };
        args.insert(
            "labels".into(),
            Value::List(List::typed(Type::String, labels)),
        );
    }
    args.insert(
        "ticks".into(),
        Value::List(List::typed(
            Type::number(),
            ticks.into_iter().map(Value::scalar).collect(),
        )),
    );
    Ok(Some(args))
}
