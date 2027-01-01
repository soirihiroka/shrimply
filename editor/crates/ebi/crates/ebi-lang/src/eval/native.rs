//! Ordered native dispatch, shared asset caches, and bounded host work.
use super::*;
use ebi_core::math::spatial::{Op, field_context};
use resources::ResourceKind;

impl Runtime<'_, '_> {
    pub(super) fn native(
        &mut self,
        name: &str,
        arguments: Vec<(Option<String>, Value)>,
        span: Span,
    ) -> Result<(Value, Option<Values>), Diagnostic> {
        self.list_edit = None;
        if let Some(host) = &self.host
            && let Some(builtin) = host.interface.functions.get(name)
        {
            let ordered = order_values(&arguments, builtin.parameters.iter().map(|p| p.name));
            let value = (host.call)(name, &ordered).map_err(self.err("S305", span))?;
            let expected = builtin.result.clone();
            self.retain_binding_value(&value, span)?;
            ebi_core::validate_value(&expected, &value).map_err(self.err("S140", span))?;
            return Ok((self.typed_value(&value, &expected, span)?, None));
        }
        let builtin = prelude::builtin(name).expect("checked builtin");
        let arguments = if name == "DataFrame.assign" {
            let mut iter = arguments.into_iter();
            let receiver = iter.next();
            let mut normalized = crate::dataframe::named_assignments(iter.collect(), |cols| {
                Value::Record(cols.into_iter().collect())
            });
            if let Some(r) = receiver {
                normalized.insert(0, r);
            }
            normalized
        } else {
            arguments
        };
        let args = order_values(&arguments, builtin.parameters.iter().map(|v| v.name));
        self.native_ordered(name, args, span)
    }

    pub(super) fn native_ordered(
        &mut self,
        name: &str,
        args: Values,
        span: Span,
    ) -> Result<(Value, Option<Values>), Diagnostic> {
        self.list_edit = None;
        let builtin = prelude::builtin(name).expect("checked builtin");
        if self.host.is_some() && !crate::expression::allows_builtin(builtin) {
            return self.fail(
                "S141",
                format!("'{name}' is unavailable in expressions"),
                span,
            );
        }
        let mut args = args;
        if name == "wait_until" {
            let at = args.get_mut("at").expect("checked cue time");
            *at = self.reflected_value(at.clone(), span, span)?;
        }
        if builtin.state_effect && !self.root_active {
            return self.fail("S115", "imported modules cannot mutate external state or register visual assertions while being imported; call a helper from the root script instead", span);
        }
        if let Some(op) = Op::from_name(name)
            && (args.contains_key("geometry") || op.voxel_fields())
        {
            self.resolve_geometry_fields(op, &mut args, span)?;
        }
        self.inject_native_resources(builtin, &mut args, span)?;
        // Retain the same resolved resources (including the default font)
        // before sampling adds temporary coordinates to the argument map.
        let static_args = ((builtin.chart || name == "QrCode")
            && builtin.result == Type::Element
            && self.host.is_none())
        .then(|| args.clone());
        let mut value = self.native_inner(builtin, args, span)?;
        if let Value::Animation(plan) = &mut value {
            let binding = self
                .named_constructor
                .as_ref()
                .filter(|(offset, _)| *offset == span.start)
                .map(|(_, name)| name.as_str().into());
            Arc::make_mut(plan).origin = Some(self.plan_origin(span, binding));
        }
        if builtin.result == Type::Element {
            self.record_element_source(&value, span)?;
        }
        Ok((value, static_args))
    }

    fn resolve_geometry_fields(
        &mut self,
        op: Op,
        args: &mut Values,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let mut bytes = self.limits.data.max_bytes;
        let mut items = self.limits.data.max_values;
        let mut shared = value_budget::Budget::default();
        // Stage changes so sibling fields always read the original component.
        let mut updates = Values::new();
        let ordered = args
            .get_key_value("selection")
            .into_iter()
            .chain(args.iter().filter(|(name, _)| name.as_str() != "selection"));
        for (socket, value) in ordered {
            if !op.accepts_field(socket) {
                continue;
            }
            let mut resolve = |callback: &Value,
                               record: bool,
                               label: &str|
             -> Result<Value, Diagnostic> {
                let Value::Function { key, ty } = callback else {
                    unreachable!()
                };
                let (request, result, columns) = field_context::signature(
                    ty,
                    args.contains_key("volume").then_some((op, socket.as_str())),
                )
                .map_err(self.err("S106", span))?;
                let input = op
                    .field_inputs(
                        socket,
                        args::Args::new(args),
                        columns.as_ref().unwrap_or(request),
                        |cost| {
                            if cost.bytes.max(cost.output_bytes) > bytes {
                                return Err("geometry field exceeds the host byte budget".into());
                            }
                            self.charge_native_work(cost.work as u64, span)
                                .map_err(|e| e.message)
                        },
                    )
                    .map_err(|e| self.error("S305", format!("{}.{label}: {e}", op.name()), span))?;
                let output = if columns.is_some() {
                    let (n, cost) = field_context::row_cost(result, record, &input)
                        .map_err(self.err("S305", span))?;
                    if cost.bytes.max(cost.output_bytes) > bytes || cost.work > items {
                        return self.fail(
                            "S303",
                            "geometry field output exceeds the value budget",
                            span,
                        );
                    }
                    self.charge_native_work(cost.work as u64, span)?;
                    let selection = if op.masks_field(socket) {
                        updates.get("selection").or_else(|| args.get("selection"))
                    } else {
                        None
                    };
                    let rows = field_context::RowResults::new(result, record, n, &input, selection)
                        .map_err(self.err("S305", span))?;
                    let invalid = self.error("S303", "", span);
                    let (mut available, mut count) = (bytes, items);
                    let mut allocations = value_budget::Budget::default();
                    rows.map(
                        self.limits.max_iterations,
                        |i| {
                            let row = field_context::row_input(&input, request, i)
                                .map_err(self.err("S305", span))?;
                            let item = self.invoke_sample(key, &[row], span, label, i).map_err(
                                |mut e| {
                                    e.message =
                                        format!("{}.{label} at row {i}: {}", op.name(), e.message);
                                    e
                                },
                            )?;
                            value_budget::charge_with_budget(
                                &item,
                                &mut available,
                                &mut count,
                                self.limits.data.max_depth,
                                &mut allocations,
                            )
                            .map_err(self.err("S303", span))?;
                            Ok(item)
                        },
                        |message| Diagnostic {
                            message,
                            ..invalid.clone()
                        },
                    )?
                } else {
                    self.invoke_sample(key, &[input], span, label, 0)?
                };
                value_budget::charge_with_budget(
                    &output,
                    &mut bytes,
                    &mut items,
                    self.limits.data.max_depth,
                    &mut shared,
                )
                .map_err(self.err("S303", span))?;
                Ok(output)
            };
            let record = socket.ends_with("fields");
            let result = match value {
                Value::Function { .. } => resolve(value, record, socket)?,
                Value::Record(fields)
                    if record && fields.values().any(|v| matches!(v, Value::Function { .. })) =>
                {
                    let mut resolved = fields.clone();
                    for (name, field) in fields {
                        if matches!(field, Value::Function { .. }) {
                            resolved.insert(
                                name.clone(),
                                resolve(field, false, &format!("{socket}.{name}"))?,
                            );
                        }
                    }
                    Value::Record(resolved)
                }
                _ => continue,
            };
            updates.insert(socket.clone(), result);
        }
        args.extend(updates);
        Ok(())
    }

    fn inject_native_resources(
        &mut self,
        builtin: &prelude::Builtin,
        args: &mut Values,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let name = builtin.name;
        let is_code = name == crate::code_view::NAME;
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
                        .map_err(self.err("S170", span))?;
                    self.charge_native_work(work, span)?;
                    args.insert(stage.parameter().into(), value);
                }
            }
        }
        if name == "Image"
            && let Some(Value::String(src)) = args.get("src").cloned()
        {
            let value = self.load_resource(&src, ResourceKind::Media, span)?;
            args.insert("asset".into(), value);
        }
        if name == "Inochi2D" {
            let value = self.read_puppet_resource(args, span)?;
            args.insert("asset".into(), value);
        }
        if name == "WavSample" {
            let value = self.read_sample_resource(args, span)?;
            args.insert("asset".into(), value);
        }
        if name == "Video" {
            let value = self.read_video_resource(args, span)?;
            args.insert("asset".into(), value);
        }
        if name == "Asciinema" {
            let value = self.read_asciinema_resource(args, span)?;
            args.insert("asset".into(), value);
        }
        if matches!(name, "Model3D" | "Clip3D") {
            let value = self.read_model3d_resource(args, span)?;
            args.insert("loaded".into(), value);
        }
        if matches!(
            name,
            crate::code_view::NAME | "Code.patch" | "CodeRange.edit"
        ) && args.contains_key("src")
        {
            let (src, language) = {
                let a = ebi_core::args::Args::new(args);
                let src = a.str("src").map_err(self.err("S305", span))?.to_owned();
                let lang = if is_code {
                    let l = a.str_or("lang", "auto").map_err(self.err("S305", span))?;
                    ebi_core::code::Language::parse(l).map_err(self.err("S305", span))?
                } else {
                    ebi_core::code::Language::Auto
                };
                (src, lang)
            };
            let document =
                self.load_resource(&src, ResourceKind::Data(&Type::Code(language)), span)?;
            args.insert(if is_code { "document" } else { "to" }.into(), document);
        }
        if !args.contains_key("font") {
            if is_code || name == "Asciinema" {
                #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
                self.prepare_default_font(true, span);
            } else if (builtin.result == Type::Element || name == "shape_text")
                && builtin
                    .parameters
                    .iter()
                    .any(|p| p.name == "font" && p.ty == Type::Font && !p.required)
            {
                #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
                self.prepare_default_font(false, span);
                args.insert("font".into(), Value::Font(ebi_core::Font::default()));
            }
        }
        Ok(())
    }

    fn native_inner(
        &mut self,
        builtin: &prelude::Builtin,
        mut args: Values,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let name = builtin.name;
        if let Some(request) =
            crate::dataframe::materialization(name, &args).map_err(self.err("S309", span))?
        {
            return self.materialize_frame(request, span);
        }
        use prelude::Execution::*;
        let evaluate = match builtin.execute {
            List => return self.list_function(builtin, &args, span),
            Font => return self.font(&args["source"], span),
            Read => {
                let ty = self.checked_result_type(span, "missing read schema")?;
                let path = ebi_core::args::Args::new(&args)
                    .str("path")
                    .map_err(self.err("S305", span))?
                    .to_owned();
                return self.load_resource(&path, ResourceKind::Data(&ty), span);
            }
            Decode => {
                let ty = self.checked_result_type(span, "missing prepared data schema")?;
                return self.with_phase(Phase::Decoding, span, |rt| {
                    let data = ebi_data::to_json(&args["value"]).map_err(rt.err("S306", span))?;
                    ebi_data::validate(&data, &ty, rt.limits.data)
                        .map_err(|e| rt.error("S306", format!("decode as {ty}: {e}"), span))
                });
            }
            Query => {
                let ty = self.checked_result_type(span, "missing prepared data schema")?;
                let sql = self.sql(&args["sql"], span)?;
                if !args.contains_key("tables")
                    || matches!(args.get("tables"), Some(Value::Dict(t)) if t.is_empty())
                {
                    args.insert("tables".into(), Value::Record(Default::default()));
                }
                let tables = &args["tables"];
                let limits = self.limits.data;
                let key = digest_json(&(
                    "sqlite",
                    SEMANTICS_VERSION,
                    &ty,
                    limits,
                    &sql.text,
                    &sql.parameters,
                    ebi_core::value_key::ValueKey(tables),
                ))
                .map_err(self.err("S301", span))?;
                let input_key = digest_json(&(ebi_core::value_key::ValueKey(tables), limits))
                    .map_err(self.err("S301", span))?;
                return self.query_cached(key, span, |databases| {
                    databases.query(
                        input_key,
                        ebi_data::sqlite::Request {
                            result: &ty,
                            sql: &sql.text,
                            tables,
                            parameters: Some(&sql.parameters),
                            limits,
                        },
                    )
                });
            }
            Assertion { required } => {
                let condition = args
                    .remove("condition")
                    .ok_or_else(|| self.error("S305", "missing assertion condition", span))?;
                let a = ebi_core::args::Args::new(&args);
                let message = a
                    .opt_str("message")
                    .map_err(self.err("S305", span))?
                    .map(str::to_string);
                let time = a
                    .opt_number("at")
                    .and_then(|n| {
                        ebi_core::math::temporal::viewport(n.map_or(self.cursor, |n| n.value))
                    })
                    .map_err(self.err("S305", span))?;
                match condition {
                    Value::Bool(value) => {
                        if args.contains_key("at") {
                            return self.fail("S305", "at applies to visual relationships; boolean assertions validate immediately", span);
                        }
                        let msg =
                            message.unwrap_or_else(|| "boolean assertion must be true".into());
                        if required {
                            return if value {
                                Ok(Value::Unit)
                            } else {
                                Err(self.error("S306", msg, span))
                            };
                        }
                        self.cp.checks.push_back(Verification {
                            evidence: if value {
                                verify::Evidence::Proved
                            } else {
                                verify::Evidence::Refuted
                            },
                            message: msg,
                            time: Some(self.cursor),
                        });
                    }
                    Value::Predicate(predicate) => {
                        self.cp.assertions.push_back(ebi_core::verify::Contract {
                            predicate,
                            time,
                            required,
                            module: self.module.clone(),
                            span,
                            message,
                        })
                    }
                    _ => {
                        return self.fail(
                            "S305",
                            "assert/check requires a boolean or relationship",
                            span,
                        );
                    }
                }
                return Ok(Value::Unit);
            }
            Native(eval) | Source(eval) | Collection(eval) | Access(eval) => eval,
            Plot { cache_expressions } => {
                let mut count = 0;
                let prev = self.cache_expressions;
                self.cache_expressions &= cache_expressions;
                let sampled = crate::charts::sample(name, &args, |function, input| {
                    let Value::Function { key, .. } = function else {
                        return Err("expected a declared plotting function".into());
                    };
                    if count >= self.limits.max_iterations {
                        return Err("plot sampling exceeds the iteration budget".into());
                    }
                    count += 1;
                    self.charge_native_work(1, span).map_err(|e| e.message)?;
                    let values = input
                        .iter()
                        .map(|&v| Ok(Value::scalar(math::chart::coordinates::sample_fraction(v)?)))
                        .collect::<Result<Vec<_>, String>>()?;
                    self.invoke_sample(key, &values, span, "plot", count)
                        .map_err(|e| format!("at {input:?}: {}", e.message))
                });
                self.cache_expressions = prev;
                let sampled =
                    sampled.map_err(|e| self.error("S305", format!("{name}: {e}"), span))?;
                args.insert("sampled".into(), sampled);
                crate::charts::evaluate_graph
            }
            Shader { target } => {
                let callback = args.remove("shader").expect("checked shader callback");
                let program = self.shader_program(&callback, span, target)?;
                if target == crate::textures::ShaderTarget::Source {
                    return Ok(program.source);
                }
                args.extend(self.shader_arguments(program, span)?);
                crate::native::configuration
            }
            Host | CellAnimation => unreachable!("handled before native_inner"),
        };
        if name == "Text" {
            let resource = format!("{}:{}", self.module, span.line);
            self.progress
                .emit(Phase::Shaping, None, None, Some(&resource));
        }
        let started = Instant::now();
        let (mut list_edit, mut created, mut native_work) = (None, Vec::new(), 0);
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
                retained_bytes: &mut self.cp.retained_bytes,
                duration: Fraction::from(0),
                easing: Easing::default(),
                cycle: None,
                clip: None,
                list_edit: &mut list_edit,
                created: &mut created,
                native_work: &mut native_work,
                remaining_work: self
                    .limits
                    .max_native_work
                    .saturating_sub(self.cp.logical_native_work),
            },
        )
        .map_err(self.err("S305", span));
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
        let elapsed = crate::elapsed_micros(started);
        self.statistics.native_micros = self.statistics.native_micros.saturating_add(elapsed);
        if native_work > 0 && elapsed > self.limits.warn_prepare_micros {
            self.warn_slow(
                "P004",
                span,
                native_work,
                format!("native '{name}' took {elapsed}us (warning budget {}us), executing {native_work} native work units. Reduce samples/resolution or reuse this immutable result outside repeated calls.", self.limits.warn_prepare_micros),
            );
        }
        if name == "Text" && result.is_ok() {
            self.report_evaluation(Some(span));
        }
        result
    }
}
