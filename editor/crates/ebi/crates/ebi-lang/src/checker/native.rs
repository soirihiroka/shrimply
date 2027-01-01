//! Native constructor and host-operation argument/type checking.
use super::*;
use ebi_core::math::spatial::{Op, field_context};

pub(super) fn constant_arg_count(
    builtin: &prelude::Builtin,
    ordered: &[Option<&Expr>],
    name: &str,
    default: Option<usize>,
) -> Option<usize> {
    crate::list_functions::constant_count(ordered[param_index(builtin, name)?], default)
}

impl Checker<'_> {
    pub(super) fn native(
        &mut self,
        expr: &Expr,
        name: &str,
        receiver: Option<&Expr>,
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        let ExprKind::Call {
            types,
            args,
            markup,
            ..
        } = &expr.kind
        else {
            unreachable!()
        };
        let builtin = self
            .builtin(name)
            .ok_or_else(|| self.error("S120", format!("unknown function '{name}'"), expr.span))?;
        let lowered = if markup.is_some() {
            let params = builtin
                .parameters
                .iter()
                .skip(usize::from(receiver.is_some()))
                .map(|p| (p.name, p.ty.clone()))
                .collect();
            self.lower_markup_arguments(expr, params)?
        } else {
            None
        };
        let args = lowered.as_deref().unwrap_or(args);
        let method_args;
        let args = if let Some(receiver) = receiver {
            let mut with_receiver = Vec::with_capacity(args.len() + 1);
            with_receiver.push((None, receiver.clone()));
            if name == "DataFrame.assign" {
                with_receiver.extend(crate::dataframe::named_assignments(
                    args.to_vec(),
                    |columns| Expr::new(ExprKind::Record(columns), expr.span),
                ));
            } else {
                with_receiver.extend_from_slice(args);
            }
            method_args = with_receiver;
            &method_args
        } else {
            args
        };
        if self.interface.is_some() && !crate::expression::allows_builtin(builtin) {
            return self.fail(
                "S141",
                format!("'{name}' is unavailable in expressions"),
                expr.span,
            );
        }
        if matches!(
            builtin.execute,
            prelude::Execution::Decode | prelude::Execution::Query | prelude::Execution::Read
        ) {
            return self.check_schema_io(expr, builtin, types, args, expected);
        }
        if !types.is_empty() {
            return self.fail(
                "S123",
                format!("'{name}' does not accept explicit type arguments"),
                expr.span,
            );
        }
        if matches!(builtin.execute, prelude::Execution::CellAnimation) {
            return self.check_cell_animation(expr, builtin, args);
        }
        if crate::dataframe::definition(name).is_some() {
            return self.frame_native(expr, builtin, args);
        }
        if matches!(builtin.execute, prelude::Execution::List) {
            return self.list_function(expr, builtin, args, expected);
        }
        if builtin.result == Type::Data && builtin.name == "Data" {
            let ordered = self.builtin_arguments(args, builtin, expr.span)?;
            self.data_expression(ordered[0].expect("required data argument"))?;
            return Ok(Type::Data);
        }
        let ordered = self.builtin_arguments(args, builtin, expr.span)?;
        if name == "wait_until" {
            if self.checked.mode == ModuleMode::Import
                || self
                    .reflection_names
                    .get(&expr.span.start)
                    .map(String::as_str)
                    != Some(name)
            {
                return self.fail(
                    "S113",
                    "wait_until must be a top-level statement in the entry module",
                    expr.span,
                );
            }
            let ExprKind::String(label) = &ordered[0].expect("required cue name").kind else {
                return self.fail("S113", "wait_until requires a literal name", expr.span);
            };
            if label.trim() != label || label.chars().count() > 128 {
                return self.fail(
                    "S113",
                    "cue names allow up to 128 characters without surrounding spaces",
                    expr.span,
                );
            }
            let declaration = ebi_core::reflection::Options {
                key: Some(format!("cue.{label}")),
                label: Some(label.clone()),
            }
            .resolve(self.source, name, Type::duration(), expr.span)
            .map_err(self.err("S113", expr.span))?;
            self.checked.reflected.insert(expr.span.start, declaration);
        }
        let cast = ebi_core::math::cast::Cast::function(name).map(|(cast, _)| cast);
        // A literal key becomes part of the captured geometry's record type.
        let named_geometry = matches!(
            name,
            "StoreNamedAttribute3D"
                | "NamedAttribute3D"
                | "RenameAttribute3D"
                | "RemoveNamedAttribute3D"
                | "MeshToCurvesInfo3D"
        ) && param_index(builtin, "geometry")
            .is_some_and(|i| ordered[i].is_some());
        let spatial = Op::from_name(name);
        let grid = spatial.filter(|op| {
            op.voxel_fields()
                && param_index(builtin, "volume").is_some_and(|i| ordered[i].is_some())
        });
        let mut requests = Vec::new();
        let mut actuals = Vec::with_capacity(ordered.len());
        for (parameter, value) in builtin.parameters.iter().zip(ordered.iter().copied()) {
            let Some(value) = value else {
                actuals.push(Type::Unit);
                continue;
            };
            let expected = match (name, parameter.name, actuals.first()) {
                ("get", "index", Some(Type::Dict)) => &Type::String,
                ("get", "index", Some(Type::List(..) | Type::Array(_))) => {
                    &Type::Numeric(Unit::Number)
                }
                ("unwrap", "default", Some(Type::Option(inner))) => inner,
                _ => &parameter.ty,
            };
            let mesh_stage = crate::textures::ShaderTarget::mesh_parameter(name, parameter.name);
            let target = match builtin.execute {
                prelude::Execution::Shader { target } if parameter.name == "shader" => Some(target),
                _ => mesh_stage.map(crate::textures::ShaderTarget::Mesh),
            };
            if let Some(target) = target {
                let ty = self.expression(value, None)?;
                let Type::Function(signature) = &ty else {
                    return self.fail("S106", "shader requires a declared function", value.span);
                };
                if !target.accepts(signature) {
                    return self.fail("S106", format!("expected a shader taking {} and returning {}, found {ty}; bind other parameters by name", target.context(), target.result()), value.span);
                }
                actuals.push(mesh_stage.map_or(ty, |stage| stage.ty()));
                continue;
            }
            let ty = self.expression(value, Some(expected))?;
            if spatial.is_some_and(|op| op.accepts_field(parameter.name)) && ty.contains_function()
            {
                let record = parameter.name.ends_with("fields");
                let context = grid.map(|op| (op, parameter.name));
                let resolved = if let Type::Record(columns) = &ty
                    && record
                {
                    // Preserve the input schema for lowering. Each member may
                    // be an immediate column, a column function, or a row function.
                    self.record_result(value.span, &ty)?;
                    let inputs = match &value.kind {
                        ExprKind::Record(fields) => fields
                            .iter()
                            .map(|(k, v)| (k, v))
                            .collect::<BTreeMap<_, _>>(),
                        _ => BTreeMap::new(),
                    };
                    let mut result = BTreeMap::new();
                    for (name, item) in columns {
                        let column = if item.contains_function() {
                            let input = inputs.get(name).copied().unwrap_or(value);
                            self.geometry_field(input, item, false, context, &mut requests)?
                        } else {
                            item.clone()
                        };
                        result.insert(name.clone(), column);
                    }
                    Type::Record(result)
                } else {
                    self.geometry_field(value, &ty, record, context, &mut requests)?
                };
                self.expect(expected, &resolved, value.span)?;
                actuals.push(resolved);
                continue;
            }
            let ty = if cast.is_none() {
                self.coerce_argument(expected, ty, value.span)?
            } else {
                ty
            };
            if !cast.is_some_and(|cast| cast.accepts(&ty)) {
                self.expect(expected, &ty, value.span)?;
            }
            if named_geometry
                && matches!(parameter.name, "name" | "new_name" | "domain" | "mode")
                && let ExprKind::String(text) = &value.kind
            {
                actuals.push(Type::StringLiteral(text.clone().into()));
            } else {
                actuals.push(ty);
            }
        }
        for (span, request) in requests {
            let op = spatial.expect("only spatial kernels have field requests");
            let source = param_index(builtin, op.field_source())
                .and_then(|i| ordered[i].map(|_| &actuals[i]));
            op.check_field(source, &request)
                .map_err(self.err("S106", span))?;
        }
        if matches!(name, "GetBundleItem3D" | "StoreBundleItem3D") {
            let path = ordered[1].expect("required bundle path");
            let ExprKind::String(key) = &path.kind else {
                return self.fail(
                    "S106",
                    "typed bundle paths must be string literals",
                    path.span,
                );
            };
            actuals[1] = Type::StringLiteral(key.clone().into());
        }
        if builtin.name == "Sql" {
            self.sql_template(ordered[0].expect("required SQL template"))?;
        }
        if builtin.name == "str" {
            let arg = |name| param_index(builtin, name).and_then(|i| ordered[i]);
            let known_conv = arg("conversion").map(|e| match &e.kind {
                ExprKind::String(value) => value.as_str(),
                _ => "s",
            });
            if let Some(format) = arg("format")
                && let ExprKind::String(spec) = &format.kind
            {
                ebi_core::math::format::validate(spec, &actuals[0], known_conv)
                    .map_err(|m| self.error("S106", format!("str: {m}"), format.span))?;
            }
        }
        let mut result = (builtin.check)(builtin, &actuals)
            .map_err(|e| self.error("S106", format!("{name}: {e}"), expr.span))?;
        if matches!(builtin.execute, prelude::Execution::Assertion { .. }) {
            let condition = ordered[0].expect("checked assertion condition");
            self.record_result(condition.span, &actuals[0])?;
            if builtin
                .capabilities_for_arguments(actuals.iter())
                .contains(ebi_core::FnCapability::Mut)
                && let Some(function) = &self.function
            {
                self.mutations.insert(function.clone());
            }
        }
        if name == "range" {
            if let (Some(start), Some(end), Some(step)) = (
                constant_arg_count(builtin, &ordered, "start", Some(0)),
                constant_arg_count(builtin, &ordered, "end", None),
                constant_arg_count(builtin, &ordered, "step", Some(1)),
            ) {
                let len = ebi_core::math::range_count(start, end, step)
                    .map_err(self.err("S106", expr.span))?;
                result = Type::vec(Type::number(), len);
            }
            self.record_result(expr.span, &result)?;
        }
        Ok(result)
    }

    fn geometry_field(
        &mut self,
        value: &Expr,
        ty: &Type,
        record: bool,
        context: Option<(Op, &str)>,
        requests: &mut Vec<(Span, Type)>,
    ) -> Result<Type, Diagnostic> {
        if value
            .qualified_name()
            .is_some_and(|n| crate::analysis::constructor_name(&n, &self.checked.schemas))
        {
            return self.fail(
                "S106",
                "a geometry field requires a function, not a constructor",
                value.span,
            );
        }
        let (request, result, columns) =
            field_context::signature(ty, context).map_err(self.err("S106", value.span))?;
        if let (Some(function), ExprKind::Name(key)) = (&self.function, &value.kind) {
            self.calls
                .entry(function.clone())
                .or_default()
                .insert(key.clone());
        }
        if let Some(columns) = columns {
            let ty = field_context::row_result_type(result, record, &columns)
                .map_err(self.err("S106", value.span))?;
            requests.push((value.span, columns));
            Ok(ty)
        } else {
            requests.push((value.span, request.clone()));
            Ok(result.clone())
        }
    }

    fn check_cell_animation(
        &mut self,
        expr: &Expr,
        builtin: &prelude::Builtin,
        args: &[(Option<String>, Expr)],
    ) -> Result<Type, Diagnostic> {
        let ordered = self.builtin_arguments(args, builtin, expr.span)?;
        let target = ordered[0].expect("animation target");
        let ExprKind::Name(binding) = &target.kind else {
            return self.fail("S140", "animate target must be a mutable binding name, such as animate(phase, to=360deg, duration=2s)", target.span);
        };
        if self
            .lookup_binding(binding)
            .is_none_or(|b| b.kind != BindingKind::Mut)
        {
            return self.fail("S140", format!("animate target '{binding}' must be declared with mut; animate the input of a sig instead"), target.span);
        }
        let ty = self.expression(target, None)?;
        let (to, curve) = (ordered[1], ordered[4]);
        if to.is_some() == curve.is_some() {
            return self.fail(
                "S140",
                "animate requires exactly one of to=... or curve=...",
                expr.span,
            );
        }
        if to.is_some() && ordered[2].is_none() {
            return self.fail(
                "S140",
                "animate(to=...) requires duration=...; keyframed curves can infer their duration",
                expr.span,
            );
        }
        if curve.is_some() && ordered[3].is_some() {
            return self.fail(
                "S140",
                "animate(curve=...) uses the keyframe handles; remove ease=",
                expr.span,
            );
        }
        if let Some(value) = to {
            self.check_and_expect(value, &ty, Some(CastContext::Argument))?;
        }
        for (param, arg) in builtin.parameters.iter().zip(ordered).skip(2) {
            if let Some(arg) = arg {
                let expected = if param.name == "curve" {
                    Type::curve(ty.clone())
                } else {
                    param.ty.clone()
                };
                self.check_and_expect(arg, &expected, Some(CastContext::Argument))?;
            }
        }
        Ok(Type::Animation)
    }

    fn check_schema_io(
        &mut self,
        expr: &Expr,
        builtin: &prelude::Builtin,
        types: &[TypeExpr],
        args: &[(Option<String>, Expr)],
        expected: Option<&Type>,
    ) -> Result<Type, Diagnostic> {
        use prelude::Execution::*;
        let param = if matches!(builtin.execute, Query) {
            "Row"
        } else {
            "T"
        };
        let slot = crate::ast::type_argument_slots(types, &[param])
            .map_err(self.err("S125", expr.span))?[0];
        let schema = match (builtin.execute, slot) {
            (_, Some(ty)) => self.resolve(ty, expr.span)?,
            (Decode, None) => expected.cloned().ok_or_else(|| {
                self.error(
                    "S125",
                    "write decode<ResultType>(data) or annotate the binding",
                    expr.span,
                )
            })?,
            (Read, None) => expected.cloned().ok_or_else(|| {
                self.error(
                    "S125",
                    "cannot infer read result. Write read<List<Row>>(\"file.csv\") or annotate the binding.",
                    expr.span,
                )
            })?,
            (Query, None) => match expected.cloned().unwrap_or_else(|| Type::list(Type::Dict)) {
                Type::List(row, _) => *row,
                _ => return self.fail("S125", "query produces List<Row>", expr.span),
            },
            _ => unreachable!(),
        };
        if matches!(builtin.execute, Read) && schema == Type::Font {
            return self.fail(
                "S125",
                r#"use Font("file.ttf") or Font(["Family", "sans-serif"])"#,
                expr.span,
            );
        }
        if !(schema.readable() && schema != Type::Font) {
            return self.fail("S125", format!("{schema} is not a data schema"), expr.span);
        }
        let ordered = self.builtin_arguments(args, builtin, expr.span)?;
        let out = match builtin.execute {
            Read => {
                let path =
                    ordered[0].ok_or_else(|| self.error("S125", "missing path", expr.span))?;
                self.check_and_expect(path, &Type::String, Some(CastContext::Argument))?;
                schema
            }
            Decode => {
                let ty = self.check_and_expect(
                    ordered[0].expect("required decode data"),
                    &builtin.parameters[0].ty,
                    None,
                )?;
                if !matches!(ty, Type::Data | Type::Dict) {
                    return self.fail("S106", "decode<T> requires Data or Dict", expr.span);
                }
                schema
            }
            Query => {
                let sql_arg = ordered[0].expect("required SQL input");
                self.sql_template(sql_arg)?;
                let sql_ty = self.expression(sql_arg, Some(&builtin.parameters[0].ty))?;
                if Type::String.accepts(&sql_ty) {
                    return self.fail("S125", "query accepts structured Template or Sql, not an already rendered String. Pass the literal directly, use let statement:Template=\"...\", or construct Sql(\"...\"); string concatenation is not a safe SQL template", sql_arg.span);
                }
                self.expect(&builtin.parameters[0].ty, &sql_ty, sql_arg.span)?;
                let empty_tables = ordered.get(1).is_some_and(
                    |arg| matches!(arg, Some(Expr { kind: ExprKind::Dict(f), .. }) if f.is_empty()),
                );
                let tables_ty = ordered
                    .get(1)
                    .copied()
                    .flatten()
                    .map(|arg| self.check_and_expect(arg, &builtin.parameters[1].ty, None))
                    .transpose()?
                    .unwrap_or(Type::Unit);
                ebi_data::sqlite::validate_row_type(&schema)
                    .map_err(self.err("S125", expr.span))?;
                let empty = BTreeMap::new();
                let tables = match &tables_ty {
                    Type::Record(tables) => tables,
                    Type::Unit => &empty,
                    Type::Dict if empty_tables => &empty,
                    _ => return self.fail(
                        "S106",
                        "query inputs must be named lists, for example tables={samples=samples}",
                        expr.span,
                    ),
                };
                for (col, table) in tables {
                    let Type::List(row, _) = table else {
                        return self.fail(
                            "S106",
                            format!("SQL input '{col}' must be a List<T>, found {table}"),
                            expr.span,
                        );
                    };
                    ebi_data::sqlite::validate_row_type(row).map_err(|m| {
                        self.error("S125", format!("SQL input '{col}': {m}"), expr.span)
                    })?;
                }
                let length = match expected {
                    Some(Type::List(_, len)) => *len,
                    _ => ebi_core::ListLength::Unknown,
                };
                Type::List(Box::new(schema), length)
            }
            _ => unreachable!(),
        };
        self.checked
            .result_types
            .insert(span_key(expr.span), out.clone());
        Ok(out)
    }
}
