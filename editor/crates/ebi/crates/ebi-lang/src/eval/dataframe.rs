use super::*;

impl Runtime<'_, '_> {
    pub(super) fn checked_native_method(&self, span: Span) -> Option<&crate::NativeMethod> {
        self.checked()?.native_methods.get(&span_key(span))
    }
    pub(super) fn frame_index(
        &self,
        frame: &ebi_core::dataframe::Frame,
        index: Value,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        if !frame.groups.is_empty() {
            return Err(self.error("S309", ebi_core::dataframe::GROUPED_ROWS_ERROR, span));
        }
        let result = match index {
            Value::String(name) => frame.column(&name).map(|s| Value::Series(Arc::new(s))),
            Value::Series(mask) => frame.filter(&mask).map(|f| Value::DataFrame(Arc::new(f))),
            Value::List(names) => names
                .iter()
                .map(|n| n.string().map(str::to_owned))
                .collect::<Result<Vec<_>, _>>()
                .and_then(|cols| frame.select(&cols))
                .map(|f| Value::DataFrame(Arc::new(f))),
            value => Err(format!(
                "DataFrame indexing expects a column name, column list, or Series<Bool> mask; found {}",
                value.ty()
            )),
        };
        result.map_err(self.err("S309", span))
    }
    pub(super) fn materialize_frame(
        &mut self,
        request: crate::dataframe::Materialization,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let key = digest_json(&(
            "dataframe",
            SEMANTICS_VERSION,
            &request.frame.fingerprint,
            request.series.as_ref().map(|s| &s.expression),
            self.limits.data,
        ))
        .map_err(self.err("S301", span))?;
        let limits = self.limits.data;
        let value = self.query_cached(key, span, |databases| {
            let q = ebi_data::dataframe::compile(&request.frame, request.series.as_ref(), limits)?;
            databases.query(
                q.input_fingerprint,
                ebi_data::sqlite::Request {
                    result: &q.result,
                    sql: &q.sql,
                    tables: &q.tables,
                    parameters: Some(&q.parameters),
                    limits,
                },
            )
        })?;
        if request.scalar {
            value
                .list()
                .map_err(self.err("S309", span))?
                .front()
                .cloned()
                .ok_or_else(|| {
                    self.error("S309", "SQLite reduction returned no scalar result", span)
                })
        } else {
            Ok(value)
        }
    }
    pub(super) fn query_cached(
        &mut self,
        key: String,
        span: Span,
        run: impl FnOnce(
            &mut ebi_data::sqlite::Databases,
        ) -> Result<ebi_data::sqlite::Execution, String>,
    ) -> Result<Value, Diagnostic> {
        if let Some(value) = self.assets.get(&key) {
            self.statistics.reused_queries += 1;
            return Ok(value);
        }
        let execution = self.with_phase(Phase::Querying, span, |rt| {
            let started = Instant::now();
            let execution = run(rt.databases).map_err(rt.err("S309", span))?;
            rt.charge_work(execution.instructions, span)?;
            rt.statistics.sql_instructions = rt
                .statistics
                .sql_instructions
                .saturating_add(execution.instructions);
            let elapsed = crate::elapsed_micros(started);
            rt.statistics.query_micros = rt.statistics.query_micros.saturating_add(elapsed);
            if elapsed > rt.limits.warn_prepare_micros {
                let rows = execution.value.list().map_or(0, |r| r.len());
                rt.warn_slow(
                    "P003",
                    span,
                    execution.instructions,
                    format!("SQLite query took {elapsed}us (warning budget {}us), returning {rows} rows. Filter before joining or grouping, reduce input tables, or reuse a prepared result outside loops.", rt.limits.warn_prepare_micros),
                );
            }
            Ok(execution)
        })?;
        self.statistics.executed_queries += 1;
        self.statistics.reused_databases += u64::from(execution.reused_database);
        self.assets.insert(key, execution.value.clone());
        Ok(execution.value)
    }
}
