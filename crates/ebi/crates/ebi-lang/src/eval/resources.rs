//! One source-read boundary for data imports and watched native element assets.
use super::*;

#[derive(serde::Serialize)]
enum ResourceKind<'a> {
    Data(&'a Type),
    Media,
    Font,
}

impl Runtime<'_, '_> {
    pub(super) fn read_resource(
        &mut self,
        path: &str,
        ty: &Type,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        self.load_resource(path, ResourceKind::Data(ty), span)
    }
    pub(super) fn read_media_resource(
        &mut self,
        path: &str,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        self.load_resource(path, ResourceKind::Media, span)
    }
    pub(super) fn font(&mut self, value: &Value, span: Span) -> Result<Value, Diagnostic> {
        if let Value::String(path) = value {
            return self.load_resource(path, ResourceKind::Font, span);
        }
        let names: Arc<[String]> = value
            .list()
            .and_then(|list| {
                list.iter()
                    .map(|item| item.string().map(str::to_owned))
                    .collect::<Result<Vec<_>, _>>()
                    .map(Arc::from)
            })
            .map_err(|error| self.error("S305", error, span))?;
        let font = ebi_core::Font::Family(names);
        font.validate()
            .map_err(|error| self.error("S305", error, span))?;
        #[cfg(any(feature = "native-text", target_arch = "wasm32"))]
        if let ebi_core::Font::Family(names) = &font {
            for name in names.iter() {
                if crate::source::generic_font(name) {
                    #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
                    if name.eq_ignore_ascii_case(ebi_core::Font::DEFAULT_FAMILY) {
                        self.prepare_default_sans(span);
                    }
                    continue;
                }
                if !ebi_data::font::family_available(name)
                    .map_err(|error| self.error("S305", error, span))?
                {
                    self.load_google_family(name, span)?;
                }
            }
        }
        Ok(Value::Font(font))
    }

    fn load_resource(
        &mut self,
        path: &str,
        kind: ResourceKind<'_>,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let path = if path.contains("://") {
            match &kind {
                ResourceKind::Font => {
                    Err("Font expects a project file path or a list of font families".into())
                }
                ResourceKind::Data(_) | ResourceKind::Media => source::canonical_url(path),
            }
        } else if matches!(kind, ResourceKind::Font)
            && (path.starts_with('/') || std::path::Path::new(path).is_absolute())
        {
            Ok(path.to_owned())
        } else {
            source::resolve(&self.module, path)
        }
        .map_err(|e| self.error("S201", e, span))?;
        self.progress
            .emit(Phase::Reading, Some(0), None, Some(&path));
        let bytes = self
            .snapshot
            .read(&path)
            .map_err(|e| self.error("S201", e, span))?;
        self.progress.emit(
            Phase::Reading,
            Some(bytes.len() as u64),
            Some(bytes.len() as u64),
            Some(&path),
        );
        let version = self.snapshot.fingerprint(&path);
        self.used_resources
            .entry(path.clone())
            .or_insert((version.clone(), self.root_statement));
        let key = digest(
            &serde_json::to_vec(&(SEMANTICS_VERSION, &path, &kind, self.limits.data, version))
                .map_err(|e| self.error("S301", e.to_string(), span))?,
        );
        if let Some(value) = self.assets.get(&key) {
            self.statistics.reused_assets += 1;
            return Ok(value);
        }
        self.progress.emit(Phase::Decoding, None, None, Some(&path));
        let value = match kind {
            ResourceKind::Font if bytes.len() > self.limits.data.max_bytes => {
                Err("font asset exceeds byte limit".into())
            }
            ResourceKind::Font => {
                ebi_data::font::validate(&bytes).map(|()| Value::Font(ebi_core::Font::Asset(bytes)))
            }
            ResourceKind::Data(ty) => {
                let url = source::is_remote(&path)
                    .then(|| url::Url::parse(&path).expect("canonical resource URL"));
                let filename = url.as_ref().map_or(path.as_str(), url::Url::path);
                ebi_data::decode(filename, &bytes, ty, self.limits.data)
            }
            ResourceKind::Media => ebi_data::media::decode(bytes, self.limits.data)
                .and_then(|asset| crate::media::resource(&path, asset)),
        }
        .map_err(|e| self.error("S306", format!("reading '{path}': {e}"), span))?;
        self.statistics.decoded_assets += 1;
        self.assets.insert(key, value.clone());
        self.report_evaluation(Some(span));
        Ok(value)
    }
}
