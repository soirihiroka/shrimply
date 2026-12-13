use super::*;
use ebi_core::dataframe as frame;

fn names(expr: &Expr) -> Result<Vec<String>, String> {
    match &expr.kind {
        ExprKind::String(name) => Ok(vec![name.clone()]),
        ExprKind::List(values) => values
            .iter()
            .map(|v| match &v.kind {
                ExprKind::String(name) => Ok(name.clone()),
                _ => Err("column names must be literal Strings so their types are known before execution".into()),
            })
            .collect(),
        _ => Err("use a literal column name or list of names, such as \"value\" or [\"x\", \"y\"]; dynamic names cannot determine a static schema".into()),
    }
}

fn mapping(expr: &Expr) -> Result<BTreeMap<String, String>, String> {
    let string_val = |key: &str, value: &Expr| match &value.kind {
        ExprKind::String(s) => Ok((key.to_owned(), s.clone())),
        _ => Err(format!("column mapping '{key}' requires a literal String")),
    };
    match &expr.kind {
        ExprKind::Record(entries) => entries.iter().map(|(k, v)| string_val(k, v)).collect(),
        ExprKind::Dict(entries) => entries
            .iter()
            .map(|(k, v)| match &k.kind {
                ExprKind::String(k) => string_val(k, v),
                _ => Err("column mapping keys must be literal Strings".into()),
            })
            .collect(),
        _ => Err(
            "use a literal column mapping, such as {value=\"mean\"} or {\"value\": \"mean\"}"
                .into(),
        ),
    }
}

fn frame_type(schema: BTreeMap<String, Type>, groups: Vec<String>) -> Type {
    Type::DataFrame {
        row: Box::new(Type::Record(schema)),
        groups,
    }
}

fn opt_names(syntax: &BTreeMap<&str, &Expr>, key: &str) -> Result<Option<Vec<String>>, String> {
    syntax.get(key).map(|e| names(e)).transpose()
}

impl Checker<'_> {
    pub(super) fn frame_index(
        &self,
        row: &Type,
        groups: &[String],
        index: &Expr,
        idx: &Type,
        span: Span,
    ) -> Result<Type, Diagnostic> {
        if !groups.is_empty() {
            return Err(self.error("S122", format!("{}", frame::GROUPED_ROWS_ERROR), index.span));
        }
        let schema = match row {
            Type::Record(schema) => schema,
            Type::BoundedVariable(_, bound) => match bound.as_ref() {
                TypeBound::Type(ty) if let Type::Record(schema) = ty.as_ref() => schema,
                TypeBound::Type(_) => return Err(self.error(
                    "S122",
                    "DataFrame column access requires a known record schema or a record constraint",
                    span,
                )),
                _ => {
                    return Err(self.error(
                        "S122",
                        "DataFrame column access requires a record constraint",
                        span,
                    ));
                }
            },
            _ => {
                return Err(self.error(
                    "S122",
                    "DataFrame column access requires a known record schema or a record constraint",
                    span,
                ));
            }
        };
        let result = match idx {
            Type::String | Type::StringLiteral(_) => names(index).and_then(|cols| {
                schema
                    .get(&cols[0])
                    .cloned()
                    .map(Type::series)
                    .ok_or_else(|| frame::unknown_column(schema, &cols[0]))
            }),
            Type::List(inner, _) if Type::String.accepts(inner) => names(index)
                .and_then(|cols| frame::selected_schema(schema, &cols))
                .map(|schema| frame_type(schema, Vec::new())),
            Type::Series(inner) if **inner == Type::Bool => Ok(Type::DataFrame {
                row: Box::new(row.clone()),
                groups: groups.to_vec(),
            }),
            _ => Err(format!(
                "DataFrame indexing expects a literal column String, List<String>, or Series<Bool> filter; found {idx}"
            )),
        };
        result.map_err(self.err("S122", index.span))
    }

    pub(super) fn frame_native(
        &mut self,
        expr: &Expr,
        builtin: &prelude::Builtin,
        args: &[(Option<String>, Expr)],
    ) -> Result<Type, Diagnostic> {
        let ordered = self.builtin_arguments(args, builtin, expr.span)?;
        let (mut actual, mut syntax) = (BTreeMap::new(), BTreeMap::new());
        for (parameter, arg) in builtin.parameters.iter().zip(ordered) {
            if let Some(arg) = arg {
                let ty = self.expression(arg, None)?;
                let ty = self.expect_coerced(&parameter.ty, ty, arg.span, CastContext::Argument)?;
                actual.insert(parameter.name, ty);
                syntax.insert(parameter.name, arg);
            }
        }
        let result = (|| -> Result<Type, String> {
            if builtin.name == "DataFrame" {
                let Type::List(row, _) = &actual["rows"] else {
                    return Err(format!(
                        "DataFrame requires List<Row>, found {}",
                        actual["rows"]
                    ));
                };
                let Type::Record(schema) = row.as_ref() else {
                    return Err("DataFrame rows require a known record schema; annotate empty input as List<Row>".into());
                };
                frame::validate_schema(schema)?;
                return Ok(Type::DataFrame {
                    row: row.clone(),
                    groups: Vec::new(),
                });
            }
            let op = builtin
                .name
                .strip_prefix("DataFrame.")
                .expect("DataFrame method");
            let receiver = &actual["frame"];
            if !crate::dataframe::methods_for(receiver).any(|m| m.name == builtin.name) {
                return Err(
                    if matches!(receiver, Type::DataFrame { groups, .. } if !groups.is_empty()) {
                        "groupby creates a grouped view; aggregate it with agg(), mean(), sum(), count(), min(), or max() before selecting, sorting, merging, or materializing rows".into()
                    } else {
                        format!("{receiver} does not support {op}")
                    },
                );
            }
            if let Type::Series(inner) = receiver {
                return match op {
                    "to_list" => Ok(Type::list((**inner).clone())),
                    "isna" => Ok(Type::series(Type::Bool)),
                    "fillna" => {
                        let inner = match inner.as_ref() {
                            Type::Option(inner) => inner.as_ref(),
                            other => other,
                        };
                        let replacement = match &actual["value"] {
                            Type::Series(inner) => inner.as_ref(),
                            other => other,
                        };
                        if !inner.accepts(replacement) {
                            return Err(format!("fillna requires {inner}, found {replacement}"));
                        }
                        Ok(Type::series(inner.clone()))
                    }
                    "mean" | "sum" | "count" | "min" | "max" => frame::aggregate_type(op, inner),
                    _ => Err(format!(
                        "Series.{op} is unsupported; use arithmetic, isna(), fillna(), a reduction, or to_list()"
                    )),
                };
            }
            let Type::DataFrame { row, groups } = receiver else {
                return Err(format!(
                    "{op} requires a DataFrame or Series, found {receiver}"
                ));
            };
            match op {
                "to_list" => return Ok(Type::list((**row).clone())),
                "head" | "tail" => return Ok(receiver.clone()),
                _ => {}
            }
            let Type::Record(schema) = row.as_ref() else {
                return Err("this DataFrame operation requires a known record schema; schema-preserving head(), tail(), and to_list() also support generic rows".into());
            };
            let selected = |key| names(syntax[key]);
            let result = match op {
                "select" => frame::selected_schema(schema, &selected("columns")?)?,
                "drop" => {
                    let removed = selected("columns")?;
                    frame::selected_schema(schema, &removed)?;
                    let kept: Vec<_> = schema
                        .keys()
                        .filter(|n| !removed.contains(n))
                        .cloned()
                        .collect();
                    frame::selected_schema(schema, &kept)?
                }
                "rename" => frame::renamed_schema(schema, &mapping(syntax["columns"])?)?,
                "assign" => {
                    let Type::Record(values) = &actual["columns"] else {
                        return Err(
                            "assign requires a named record of scalar/Series expressions".into(),
                        );
                    };
                    frame::assigned_schema(schema, values)?
                }
                "sort_values" => {
                    frame::selected_schema(schema, &selected("by")?)?;
                    return Ok(receiver.clone());
                }
                "groupby" => {
                    let groups = selected("by")?;
                    if groups.is_empty() {
                        return Err("groupby requires at least one column".into());
                    }
                    frame::selected_schema(schema, &groups)?;
                    return Ok(frame_type(schema.clone(), groups));
                }
                "agg" => frame::aggregated_schema(schema, groups, &mapping(syntax["operations"])?)?,
                "mean" | "sum" | "count" | "min" | "max" => frame::aggregated_schema(
                    schema,
                    groups,
                    &frame::default_aggregations(schema, groups, op)?,
                )?,
                "merge" => {
                    let Type::DataFrame {
                        row: right,
                        groups: rg,
                    } = &actual["right"]
                    else {
                        return Err("merge right must be a DataFrame".into());
                    };
                    if !groups.is_empty() || !rg.is_empty() {
                        return Err("aggregate grouped views before merging".into());
                    }
                    let Type::Record(right) = right.as_ref() else {
                        return Err("merge requires record schemas".into());
                    };
                    let how =
                        opt_names(&syntax, "how")?.map_or_else(|| "inner".into(), |v| v[0].clone());
                    let suffixes = opt_names(&syntax, "suffixes")?
                        .unwrap_or_else(|| vec!["_x".into(), "_y".into()]);
                    if suffixes.len() != 2 {
                        return Err("merge suffixes requires exactly two Strings".into());
                    }
                    frame::merged_schema(
                        schema,
                        right,
                        &selected("on")?,
                        &how,
                        [&suffixes[0], &suffixes[1]],
                    )?
                    .0
                }
                "dropna" => {
                    if let Some(cols) = opt_names(&syntax, "subset")? {
                        frame::selected_schema(schema, &cols)?;
                    }
                    return Ok(receiver.clone());
                }
                _ => {
                    return Err(format!(
                        "DataFrame.{op} is unsupported; isna/fillna act on a column Series"
                    ));
                }
            };
            Ok(frame_type(result, Vec::new()))
        })();
        result.map_err(self.err("S125", expr.span))
    }
}
