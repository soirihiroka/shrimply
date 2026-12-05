//! One source-read boundary for data imports and watched native element assets.
use super::*;

#[derive(serde::Serialize)]
enum ResourceKind<'a> {
    Data(&'a Type),
    Media,
    Font,
}

impl Runtime<'_, '_> {
    pub(super) fn read_video_resource(
        &mut self,
        args: &imbl::OrdMap<String, Value>,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = args;
            Err(self.error("S306", "this host has no seekable video provider", span))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let result = (|| {
                let path = args.get("src").ok_or("Video requires src")?.string()?;
                let path = if path.contains("://") {
                    source::canonical_url(path)?
                } else {
                    source::resolve(&self.module, path)?
                };
                let read = self.snapshot.provider.open_video(&path)?;
                let version = read.cache_key();
                let dependency = format!("{}{path}", source::VIDEO_DEPENDENCY);
                self.snapshot
                    .track_video(dependency.clone(), version.clone());
                self.used_resources
                    .entry(dependency)
                    .or_insert((version.clone(), self.root_statement));
                let offset = args
                    .get("offset")
                    .map(Value::number)
                    .transpose()?
                    .map_or(Fraction::from(0), |value| value.value);
                let rate = args
                    .get("rate")
                    .map(Value::number)
                    .transpose()?
                    .map_or(Fraction::from(1), |value| value.value);
                let repeat = matches!(args.get("loop"), Some(Value::Bool(true)));
                if [offset, rate]
                    .into_iter()
                    .any(|value| !ebi_core::math::finite(&value) || value < Fraction::from(0))
                {
                    return Err("Video offset and rate must be finite and nonnegative".into());
                }
                let key = digest(
                    &serde_json::to_vec(&(
                        SEMANTICS_VERSION,
                        &path,
                        &version,
                        offset,
                        rate,
                        repeat,
                    ))
                    .map_err(|error| error.to_string())?,
                );
                if let Some(value) = self.assets.get(&key) {
                    self.statistics.reused_assets += 1;
                    return Ok(value);
                }
                let source = ika::video::Source::open_snapshot(read)?;
                let metadata = source.metadata();
                let asset = ebi_core::media::Asset::from_video(
                    ebi_core::media::Video {
                        revision: version,
                        duration: metadata.duration.seconds,
                        offset,
                        rate,
                        repeat,
                        source: Some(source),
                    },
                    metadata.display_size(),
                )?;
                let value = crate::media::resource(&path, Arc::new(asset))?;
                self.assets.insert(key, value.clone());
                self.statistics.decoded_assets += 1;
                Ok(value)
            })();
            result.map_err(|error: String| self.error("S306", error, span))
        }
    }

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
