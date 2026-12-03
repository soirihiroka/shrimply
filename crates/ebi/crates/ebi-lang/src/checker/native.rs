//! Native constructor and host-operation argument/type checking.
use super::*;

impl Checker<'_> {
    fn check_easing_literal(&self, parameter: &str, expression: &Expr) -> Result<(), Diagnostic> {
        if let Some(message) = crate::editing::easing_literal_error(parameter, expression) {
            return Err(self.error("S304", message, expression.span));
        }
        Ok(())
    }

    pub(super) fn native(
        &mut self,
        expr: &Expr,
        name: &str,
        receiver: Option<&Expr>,
        env: &Environment,
        expected: Option<&Type>,
        variables: &BTreeMap<String, Type>,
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
        let host_builtin = self
            .interface
            .and_then(|interface| interface.functions.get(name))
            .cloned();
        let builtin = host_builtin
            .as_ref()
            .or_else(|| prelude::builtin(name))
            .ok_or_else(|| self.error("S120", format!("unknown function '{name}'"), expr.span))?;
        let lowered = if markup.is_some() {
            let parameters = builtin
                .parameters
                .iter()
                .skip(usize::from(receiver.is_some()))
                .map(|parameter| (parameter.name, parameter.ty.clone()))
                .collect();
            self.lower_markup_arguments(expr, parameters)?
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
            return Err(self.error(
                "S141",
                format!("'{name}' is unavailable in expressions"),
                expr.span,
            ));
        }
        if matches!(builtin.execute, prelude::Execution::CellAnimation) {
            let parameters = builtin
                .parameters
                .iter()
                .map(|parameter| (parameter.name, parameter.ty.clone(), parameter.required))
                .collect::<Vec<_>>();
            let ordered = self.arguments(args, &parameters, expr.span)?;
            let target = ordered[0].expect("animation target");
            let ExprKind::Name(binding) = &target.kind else {
                return Err(self.error("S140","animate target must be a mutable binding name, such as animate(phase, to=360deg, duration=2s)",target.span));
            };
            if self
                .binding_scopes
                .iter()
                .rev()
                .find_map(|scope| scope.get(binding))
                .is_none_or(|binding| binding.kind != BindingKind::Mut)
            {
                return Err(self.error("S140",format!("animate target '{binding}' must be declared with mut; animate the input of a sig instead"),target.span));
            }
            let ty = self.expression(target, env, None, variables)?;
            let to = ordered[1];
            let curve = ordered[4];
            if to.is_some() == curve.is_some() {
                return Err(self.error(
                    "S140",
                    "animate requires exactly one of to=... or curve=...",
                    expr.span,
                ));
            }
            if to.is_some() && ordered[2].is_none() {
                return Err(self.error("S140","animate(to=...) requires duration=...; keyframed curves can infer their duration",expr.span));
            }
            if curve.is_some() && ordered[3].is_some() {
                return Err(self.error(
                    "S140",
                    "animate(curve=...) uses the keyframe handles; remove ease=",
                    expr.span,
                ));
            }
            if let Some(value) = to {
                let actual = self.expression(value, env, Some(&ty), variables)?;
                let actual = self.coerce_argument(&ty, actual, value.span)?;
                self.expect(&ty, &actual, value.span)?;
            }
            for (parameter, argument) in builtin.parameters.iter().zip(ordered).skip(2) {
                if let Some(argument) = argument {
                    self.check_easing_literal(parameter.name, argument)?;
                    let expected = if parameter.name == "curve" {
                        Type::Curve(Box::new(ty.clone()))
                    } else {
                        parameter.ty.clone()
                    };
                    let actual = self.expression(argument, env, Some(&expected), variables)?;
                    let actual = self.coerce_argument(&expected, actual, argument.span)?;
                    self.expect(&expected, &actual, argument.span)?;
                }
            }
            return Ok(Type::Animation);
        }
        if crate::dataframe::definition(name).is_some() {
            if !types.is_empty() {
                return Err(self.error("S123", "DataFrame operations infer their schema from the typed input; no explicit type arguments are needed", expr.span));
            }
            return self.frame_native(expr, builtin, args, env, variables);
        }
        if matches!(builtin.execute, prelude::Execution::List) {
            if !types.is_empty() {
                return Err(self.error(
                    "S123",
                    "List methods infer type arguments from the items and callback",
                    expr.span,
                ));
            }
            return self.list_function(expr, builtin, args, env, expected, variables);
        }
        if builtin.result == Type::Data && builtin.name == "Data" {
            if !types.is_empty() {
                return Err(self.error("S123", "Data does not take type arguments", expr.span));
            }
            let params = builtin
                .parameters
                .iter()
                .map(|p| (p.name, p.ty.clone(), p.required))
                .collect::<Vec<_>>();
            let ordered = self.arguments(args, &params, expr.span)?;
            self.data_expression(ordered[0].expect("required data argument"), env, variables)?;
            return Ok(Type::Data);
        }
        if matches!(
            builtin.execute,
            prelude::Execution::Decode | prelude::Execution::Query
        ) {
            if matches!(builtin.execute, prelude::Execution::Decode)
                && types.is_empty()
                && expected.is_none()
            {
                return Err(self.error(
                    "S125",
                    "write decode<ResultType>(data) or annotate the binding",
                    expr.span,
                ));
            }
            let result = if types.len() == 1 {
                self.resolve(&types[0], variables, 0, expr.span)?
            } else if types.is_empty() {
                let expected = expected.cloned().unwrap_or(Type::List(
                    Box::new(Type::Dict),
                    ebi_core::ListLength::Unknown,
                ));
                if matches!(builtin.execute, prelude::Execution::Query) {
                    let Type::List(row, _) = expected else {
                        return Err(self.error("S125", "query produces List<Row>", expr.span));
                    };
                    *row
                } else {
                    expected
                }
            } else {
                return Err(self.error(
                    "S125",
                    format!("{name} requires one type argument"),
                    expr.span,
                ));
            };
            if !result.readable() || result == Type::Font {
                return Err(self.error(
                    "S125",
                    format!("{result} is not a data schema"),
                    expr.span,
                ));
            }
            let params = builtin
                .parameters
                .iter()
                .map(|p| (p.name, p.ty.clone(), p.required))
                .collect::<Vec<_>>();
            let ordered = self.arguments(args, &params, expr.span)?;
            let empty_tables = ordered.get(1).is_some_and(|arg| matches!(arg, Some(Expr { kind: ExprKind::Dict(fields), .. }) if fields.is_empty()));
            if matches!(builtin.execute, prelude::Execution::Query) {
                self.sql_template(ordered[0].expect("required SQL input"), env, variables)?;
            }
            let mut actuals = vec![];
            for (param, arg) in builtin.parameters.iter().zip(ordered) {
                if let Some(arg) = arg {
                    let actual = self.expression(arg, env, Some(&param.ty), variables)?;
                    if param.name == "sql" && Type::String.accepts(&actual) {
                        return Err(self.error("S125","query accepts structured Template or Sql, not an already rendered String. Pass the literal directly, use let statement:Template=\"...\", or construct Sql(\"...\"); string concatenation is not a safe SQL template",arg.span));
                    }
                    self.expect(&param.ty, &actual, arg.span)?;
                    actuals.push(actual);
                } else {
                    actuals.push(Type::Unit);
                }
            }
            if matches!(builtin.execute, prelude::Execution::Decode) {
                if !matches!(actuals[0], Type::Data | Type::Dict) {
                    return Err(self.error("S106", "decode<T> requires Data or Dict", expr.span));
                }
                self.result_types
                    .insert((expr.span.start, expr.span.end), result.clone());
                return Ok(result);
            }
            ebi_data::sqlite::validate_row_type(&result)
                .map_err(|message| self.error("S125", message, expr.span))?;
            let empty = BTreeMap::new();
            let tables =
                match &actuals[1] {
                    Type::Record(tables) => tables,
                    Type::Unit => &empty,
                    Type::Dict if empty_tables => &empty,
                    _ => return Err(self.error(
                        "S106",
                        "query inputs must be named lists, for example tables={samples=samples}",
                        expr.span,
                    )),
                };
            for (name, table) in tables {
                let Type::List(row, _) = table else {
                    return Err(self.error(
                        "S106",
                        format!("SQL input '{name}' must be a List<T>, found {table}"),
                        expr.span,
                    ));
                };
                ebi_data::sqlite::validate_row_type(row).map_err(|message| {
                    self.error("S125", format!("SQL input '{name}': {message}"), expr.span)
                })?;
            }
            let length = if let Some(Type::List(_, length)) = expected {
                *length
            } else {
                ebi_core::ListLength::Unknown
            };
            let result = Type::List(Box::new(result), length);
            self.result_types
                .insert((expr.span.start, expr.span.end), result.clone());
            return Ok(result);
        }
        if matches!(builtin.execute, prelude::Execution::Read) {
            let ty = if types.len() == 1 {
                self.resolve(&types[0], variables, 0, expr.span)?
            } else if types.is_empty() {
                expected.cloned().ok_or_else(||self.error("S125","cannot infer read result. Write read<List<Row>>(\"file.csv\") or annotate the binding.",expr.span))?
            } else {
                return Err(self.error("S125", "read requires one type argument", expr.span));
            };
            if ty == Type::Font {
                return Err(self.error(
                    "S125",
                    r#"use Font("file.ttf") or Font(["Family", "sans-serif"])"#,
                    expr.span,
                ));
            }
            if !ty.readable() {
                return Err(self.error(
                    "S125",
                    format!("{ty:?} is not a readable data type"),
                    expr.span,
                ));
            }
            let params = builtin
                .parameters
                .iter()
                .map(|p| (p.name, p.ty.clone(), p.required))
                .collect::<Vec<_>>();
            let ordered = self.arguments(args, &params, expr.span)?;
            let path = ordered[0].ok_or_else(|| self.error("S125", "missing path", expr.span))?;
            let actual = self.expression(path, env, Some(&Type::String), variables)?;
            let actual = self.coerce_argument(&Type::String, actual, path.span)?;
            self.expect(&Type::String, &actual, path.span)?;
            self.result_types
                .insert((expr.span.start, expr.span.end), ty.clone());
            return Ok(ty);
        }
        if !types.is_empty() {
            return Err(self.error(
                "S123",
                format!("'{name}' does not accept explicit type arguments"),
                expr.span,
            ));
        }
        let parameters = builtin
            .parameters
            .iter()
            .map(|p| (p.name, p.ty.clone(), p.required))
            .collect::<Vec<_>>();
        let ordered = self.arguments(args, &parameters, expr.span)?;
        let mut actuals = vec![];
        for (parameter, value) in builtin.parameters.iter().zip(ordered.iter().copied()) {
            if let Some(value) = value {
                self.check_easing_literal(parameter.name, value)?;
                let expected = match (name, parameter.name, actuals.first()) {
                    ("get", "index", Some(Type::Dict)) => &Type::String,
                    ("get", "index", Some(Type::List(..) | Type::Array(_))) => {
                        &Type::Numeric(Unit::Number)
                    }
                    ("unwrap", "default", Some(Type::Option(inner))) => inner,
                    _ => &parameter.ty,
                };
                if matches!(builtin.execute, prelude::Execution::Shader { .. })
                    && parameter.name == "shader"
                {
                    let ty = self.expression(value, env, None, variables)?;
                    let Type::Function(signature) = &ty else {
                        return Err(self.error(
                            "S106",
                            "shader requires one declared pixel function",
                            value.span,
                        ));
                    };
                    if !crate::textures::pixel_shader(signature) {
                        return Err(self.error(
                            "S106",
                            format!("expected a shader taking one ShaderContext and returning Color, found {ty}; bind any other parameters by name before passing the function"),
                            value.span,
                        ));
                    }
                    actuals.push(ty);
                    continue;
                }
                let ty = self.expression(value, env, Some(expected), variables)?;
                let cast = ebi_core::math::cast::Cast::function(name).map(|(cast, _)| cast);
                let ty = if cast.is_none() {
                    self.coerce_argument(expected, ty, value.span)?
                } else {
                    ty
                };
                if !cast.is_some_and(|cast| cast.accepts(&ty)) {
                    self.expect(expected, &ty, value.span)?;
                }
                actuals.push(ty);
            } else {
                actuals.push(Type::Unit);
            }
        }
        if builtin.name == "Sql" {
            self.sql_template(ordered[0].expect("required SQL template"), env, variables)?;
        }
        if builtin.name == "str" {
            let argument = |name| {
                builtin
                    .parameters
                    .iter()
                    .position(|parameter| parameter.name == name)
                    .and_then(|index| ordered[index])
            };
            let format = argument("format");
            let conversion = argument("conversion");
            let known_conversion = conversion.map(|expression| match &expression.kind {
                ExprKind::String(value) => value.as_str(),
                // Every valid runtime conversion produces String; its actual
                // label is checked when the dynamic value is evaluated.
                _ => "s",
            });
            if let Some(conversion) = conversion
                && let ExprKind::String(label) = &conversion.kind
            {
                ebi_core::math::format::validate("", &Type::Unknown, Some(label)).map_err(
                    |message| self.error("S106", format!("str: {message}"), conversion.span),
                )?;
            }
            if let Some(format) = format
                && let ExprKind::String(specification) = &format.kind
            {
                ebi_core::math::format::validate(specification, &actuals[0], known_conversion)
                    .map_err(|message| {
                        self.error("S106", format!("str: {message}"), format.span)
                    })?;
            }
        }
        let mut result = (builtin.check)(builtin, &actuals)
            .map_err(|e| self.error("S106", format!("{name}: {e}"), expr.span))?;
        if matches!(builtin.execute, prelude::Execution::Assertion { .. }) {
            let condition = ordered[0].expect("checked assertion condition");
            let condition_type = self.copy_type(&actuals[0], condition.span)?;
            self.result_types
                .insert((condition.span.start, condition.span.end), condition_type);
            if builtin
                .capabilities_for_arguments(actuals.iter())
                .contains(ebi_core::FnCapability::Mut)
                && let Some(function) = &self.function
            {
                self.mutations.insert(function.clone());
            }
        }

        if name == "range" {
            let count = |name, default| {
                let at = builtin
                    .parameters
                    .iter()
                    .position(|parameter| parameter.name == name)?;
                crate::list_functions::constant_count(ordered[at], default)
            };
            if let (Some(start), Some(end), Some(step)) = (
                count("start", Some(0)),
                count("end", None),
                count("step", Some(1)),
            ) {
                let length = ebi_core::math::range_count(start, end, step)
                    .map_err(|reason| self.error("S106", reason, expr.span))?;
                result = Type::List(
                    Box::new(Type::Numeric(Unit::Number)),
                    ebi_core::ListLength::Exact(length),
                );
            }
            self.result_types.insert(
                (expr.span.start, expr.span.end),
                self.copy_type(&result, expr.span)?,
            );
        }
        Ok(result)
    }
}
