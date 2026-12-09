//! Ordered native dispatch, shared asset caches, and bounded host work.
use super::*;

impl Runtime<'_, '_> {
    pub(super) fn native(
        &mut self,
        name: &str,
        arguments: Vec<(Option<String>, Value)>,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        self.list_edit = None;
        if let Some(host) = &self.host
            && let Some(builtin) = host.interface.functions.get(name)
        {
            let params = builtin
                .parameters
                .iter()
                .map(|parameter| parameter.name.to_owned())
                .collect::<Vec<_>>();
            let value = (host.call)(name, &order_values(&arguments, &params))
                .map_err(|message| self.error("S305", message, span))?;
            let expected = builtin.result.clone();
            self.retain_binding_value(&value, span)?;
            ebi_core::validate_value(&expected, &value)
                .map_err(|message| self.error("S140", message, span))?;
            return self.typed_value(&value, &expected, span);
        }
        let builtin = prelude::builtin(name).expect("checked builtin");
        if self.host.is_some() && !crate::expression::allows_builtin(builtin) {
            return Err(self.error(
                "S141",
                format!("'{name}' is unavailable in expressions"),
                span,
            ));
        }
        let duration = Fraction::from(0);
        let easing = Easing::default();
        let mut value = self.native_inner(builtin, arguments, duration, easing, span)?;
        if let Value::Animation(plan) = &mut value {
            let binding = self
                .named_constructor
                .as_ref()
                .filter(|(offset, _)| *offset == span.start)
                .map(|(_, name)| name.as_str().into());
            std::sync::Arc::make_mut(plan).origin = Some(ebi_core::plan::Origin {
                checkpoint: self.root_statement,
                location: self.source_location(span),
                binding,
            });
        }
        if builtin.result == Type::Element {
            self.record_element_source(&value, span)?;
        }
        Ok(value)
    }
    fn native_inner(
        &mut self,
        builtin: &prelude::Builtin,
        arguments: Vec<(Option<String>, Value)>,
        duration: Fraction,
        easing: Easing,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let name = builtin.name;
        if builtin.state_effect && !self.root_active {
            return Err(self.error("S115","imported modules cannot mutate external state or register visual assertions while being imported; call a helper from the root script instead",span));
        }
        let arguments = if name == "DataFrame.assign" {
            let mut arguments = arguments.into_iter();
            let receiver = arguments.next();
            let mut normalized =
                crate::dataframe::named_assignments(arguments.collect(), |columns| {
                    Value::Record(columns.into_iter().collect())
                });
            if let Some(receiver) = receiver {
                normalized.insert(0, receiver)
            }
            normalized
        } else {
            arguments
        };
        let params = builtin
            .parameters
            .iter()
            .map(|v| v.name.to_string())
            .collect::<Vec<_>>();
        let mut args = order_values(&arguments, &params);
        if name == "Mesh3D" {
            for stage in ebi_core::math::mesh_shader::Stage::ALL {
                if let Some(callback) = args.remove(stage.parameter()) {
                    let program = self.shader_program(
                        &callback,
                        span,
                        crate::textures::ShaderTarget::Mesh(stage),
                    )?;
                    let arguments = self.shader_arguments(program, span)?;
                    let mut work = 0;
                    let value = ebi_core::code::values::Native::MeshShader(stage)
                        .evaluate(&arguments, |cost| {
                            if cost.bytes > self.limits.data.max_bytes {
                                return Err("mesh shader exceeds the host byte budget".into());
                            }
                            work = cost.work as u64;
                            Ok(())
                        })
                        .map_err(|error| self.error("S170", error, span))?;
                    self.charge_native_work(work, span)?;
                    args.insert(stage.parameter().into(), value);
                }
            }
        }
        if matches!(builtin.execute, prelude::Execution::List) {
            return self.list_function(builtin, &args, span);
        }
        if name == "Image"
            && let Some(Value::String(src)) = args.get("src")
        {
            let value = self.read_media_resource(src, span)?;
            args.insert("asset".into(), value);
        }
        if name == "Video" {
            let value = self.read_video_resource(&args, span)?;
            args.insert("asset".into(), value);
        }
        let is_code = name == crate::code_view::NAME;
        if matches!(
            name,
            crate::code_view::NAME | "Code.patch" | "CodeRange.edit"
        ) && let Some(src) = args.get("src")
        {
            let language = if is_code {
                let language = args
                    .get("lang")
                    .map(Value::string)
                    .transpose()
                    .map_err(|e| self.error("S305", e, span))?
                    .unwrap_or("auto");
                ebi_core::code::Language::parse(language)
                    .map_err(|e| self.error("S305", e, span))?
            } else {
                ebi_core::code::Language::Auto
            };
            let document = self.read_resource(
                src.string().map_err(|e| self.error("S305", e, span))?,
                &Type::Code(language),
                span,
            )?;
            args.insert(if is_code { "document" } else { "to" }.into(), document);
        }
        for parameter in builtin.parameters.iter().filter(|parameter| {
            builtin.result == Type::Element
                && !is_code
                && parameter.name == "font"
                && parameter.ty == Type::Font
                && !parameter.required
        }) {
            args.entry(parameter.name.to_owned()).or_insert_with(|| {
                #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
                self.prepare_default_sans(span);
                Value::Font(ebi_core::Font::default())
            });
        }
        #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
        if is_code && !args.contains_key("font") {
            self.prepare_default_monospace(span);
        }
        if let Some(request) = crate::dataframe::materialization(name, &args)
            .map_err(|message| self.error("S309", message, span))?
        {
            return self.materialize_frame(request, span);
        }
        if matches!(builtin.execute, prelude::Execution::Font) {
            return self.font(&args["source"], span);
        }
        if matches!(builtin.execute, prelude::Execution::Read) {
            let ty = self
                .loaded
                .iter()
                .find(|v| v.id == self.module)
                .and_then(|v| v.checked.result_types.get(&(span.start, span.end)))
                .ok_or_else(|| self.error("S301", "missing read schema", span))?
                .substitute(&self.type_bindings);
            let path = args
                .get("path")
                .ok_or_else(|| self.error("S305", "missing path", span))?
                .string()
                .map_err(|e| self.error("S305", e, span))?;
            return self.read_resource(path, &ty, span);
        }
        if matches!(
            builtin.execute,
            prelude::Execution::Decode | prelude::Execution::Query
        ) {
            let ty = self
                .loaded
                .iter()
                .find(|v| v.id == self.module)
                .and_then(|v| v.checked.result_types.get(&(span.start, span.end)))
                .ok_or_else(|| self.error("S301", "missing prepared data schema", span))?
                .substitute(&self.type_bindings);
            return if matches!(builtin.execute, prelude::Execution::Decode) {
                let resource = format!("{}:{}", self.module, span.line);
                self.progress
                    .emit(Phase::Decoding, None, None, Some(&resource));
                let data =
                    ebi_data::to_json(&args["value"]).map_err(|e| self.error("S306", e, span))?;
                let value = ebi_data::validate(&data, &ty, self.limits.data)
                    .map_err(|e| self.error("S306", format!("decode as {ty}: {e}"), span))?;
                self.report_evaluation(Some(span));
                Ok(value)
            } else {
                let sql = self.sql(&args["sql"], span)?;
                if !args.contains_key("tables")
                    || matches!(args.get("tables"),Some(Value::Dict(tables)) if tables.is_empty())
                {
                    args.insert("tables".into(), Value::Record(Default::default()));
                }
                let key = digest(
                    &serde_json::to_vec(&(
                        "sqlite",
                        SEMANTICS_VERSION,
                        &ty,
                        self.limits.data,
                        &sql.text,
                        &sql.parameters,
                        ebi_core::value_key::ValueKey(&args["tables"]),
                    ))
                    .map_err(|e| self.error("S301", e.to_string(), span))?,
                );
                self.query_cached(
                    key,
                    digest(
                        &serde_json::to_vec(&(
                            ebi_core::value_key::ValueKey(&args["tables"]),
                            self.limits.data,
                        ))
                        .map_err(|error| self.error("S301", error.to_string(), span))?,
                    ),
                    ebi_data::sqlite::Request {
                        result: &ty,
                        sql: &sql.text,
                        tables: &args["tables"],
                        parameters: Some(&sql.parameters),
                        limits: self.limits.data,
                    },
                    span,
                )
            };
        }
        if let prelude::Execution::Assertion { required } = builtin.execute {
            let condition = args
                .remove("condition")
                .ok_or_else(|| self.error("S305", "missing assertion condition", span))?;
            let message = args
                .get("message")
                .map(Value::string)
                .transpose()
                .map_err(|e| self.error("S305", e, span))?
                .map(str::to_string);
            let time = args
                .get("at")
                .map(|value| value.number().map(|number| number.value))
                .transpose()
                .and_then(|time| ebi_core::math::temporal::viewport(time.unwrap_or(self.cursor)))
                .map_err(|message| self.error("S305", message, span))?;
            match condition {
                Value::Bool(value) => {
                    if args.contains_key("at") {
                        return Err(self.error("S305","at applies to visual relationships; boolean assertions validate immediately",span));
                    }
                    if required {
                        return if value {
                            Ok(Value::Unit)
                        } else {
                            Err(self.error(
                                "S306",
                                message.unwrap_or_else(|| "boolean assertion must be true".into()),
                                span,
                            ))
                        };
                    }
                    let verification = Verification {
                        evidence: if value {
                            verify::Evidence::Proved
                        } else {
                            verify::Evidence::Refuted
                        },
                        message: message.unwrap_or_else(|| "boolean assertion must be true".into()),
                        time: Some(self.cursor),
                    };
                    self.checks.push_back(verification);
                }
                Value::Predicate(predicate) => self.assertions.push_back(Assertion {
                    predicate,
                    time,
                    required,
                    module: self.module.clone(),
                    span,
                    message,
                }),
                _ => {
                    return Err(self.error(
                        "S305",
                        "assert/check requires a boolean or relationship",
                        span,
                    ));
                }
            }
            return Ok(Value::Unit);
        }
        let evaluate = match builtin.execute {
            prelude::Execution::Native(evaluate)
            | prelude::Execution::Source(evaluate)
            | prelude::Execution::Collection(evaluate)
            | prelude::Execution::Access(evaluate) => evaluate,
            prelude::Execution::Plot { cache_expressions } => {
                let mut count = 0;
                let previous = self.cache_expressions;
                self.cache_expressions &= cache_expressions;
                let sampled = crate::charts::sample(name, &args, |function, input| {
                    let Value::Function { key, .. } = function else {
                        return Err("expected a declared plotting function".into());
                    };
                    if count >= self.limits.max_iterations {
                        return Err("plot sampling exceeds the iteration budget".into());
                    }
                    count += 1;
                    self.charge_native_work(1, span)
                        .map_err(|error| error.message)?;
                    let values = input
                        .iter()
                        .map(|&value| {
                            Ok(Value::Number(Number {
                                value: math::chart::coordinates::sample_fraction(value)?,
                                unit: Unit::Number,
                            }))
                        })
                        .collect::<Result<Vec<_>, String>>()?;
                    self.invoke_sample(key, &values, span, "plot", count)
                        .map_err(|error| format!("at {input:?}: {}", error.message))
                });
                self.cache_expressions = previous;
                let sampled = sampled
                    .map_err(|error| self.error("S305", format!("{name}: {error}"), span))?;
                args.insert("sampled".into(), sampled);
                crate::charts::evaluate_graph
            }
            prelude::Execution::Shader { target } => {
                let callback = args.remove("shader").expect("checked shader callback");
                let program = self.shader_program(&callback, span, target)?;
                if target == crate::textures::ShaderTarget::Source {
                    return Ok(program.source);
                }
                args.extend(self.shader_arguments(program, span)?);
                crate::native::configuration
            }
            _ => unreachable!("registered host operation was handled above"),
        };
        if name == "Text" {
            let resource = format!("{}:{}", self.module, span.line);
            self.progress
                .emit(Phase::Shaping, None, None, Some(&resource));
        }
        let native_started = Instant::now();
        let mut list_edit = None;
        let mut created = Vec::new();
        let mut native_work = 0;
        let result = evaluate(
            name,
            &args,
            crate::native::Context {
                module: &self.module,
                identity: &self.identity,
                span,
                animation: &mut self.animation,
                cursor: &mut self.cursor,
                limits: self.limits,
                retained_bytes: &mut self.retained_bytes,
                duration,
                easing,
                cycle: None,
                clip: None,
                list_edit: &mut list_edit,
                created: &mut created,
                native_work: &mut native_work,
                remaining_work: self
                    .limits
                    .max_native_work
                    .saturating_sub(self.logical_native_work),
            },
        )
        .map_err(|e| self.error("S305", e, span));
        self.charge_native_work(native_work, span)?;
        if result.is_ok() {
            for value in created {
                self.retain_binding_value(&value, span)?;
                self.record_element_source(&value, span)?;
            }
            if builtin.state_effect {
                self.check_elements(span)?;
            }
            self.list_edit = list_edit.map(|delta| crate::lists::EditReceipt {
                module: self.module.clone(),
                span,
                delta,
            });
        }
        let native_micros = native_started
            .elapsed()
            .as_micros()
            .try_into()
            .unwrap_or(u64::MAX);
        self.statistics.native_micros = self.statistics.native_micros.saturating_add(native_micros);
        if native_work > 0 && native_micros > self.limits.warn_prepare_micros {
            self.performance.push(PerformanceWarning {
                code: "P004".into(),
                message: format!("native '{name}' took {native_micros}us (warning budget {}us), executing {native_work} native work units. Reduce samples/resolution or reuse this immutable result outside repeated calls.",self.limits.warn_prepare_micros),
                source:self.module.clone(),span,operations:native_work,
            });
        }
        if name == "Text" && result.is_ok() {
            self.report_evaluation(Some(span));
        }
        result
    }
}
