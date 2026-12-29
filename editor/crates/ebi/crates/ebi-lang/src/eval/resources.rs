//! One source-read boundary for data imports and watched native element assets.
use super::*;

#[derive(serde::Serialize)]
pub(super) enum ResourceKind<'a> {
    Data(&'a Type),
    Media,
    Font,
}

impl Runtime<'_, '_> {
    fn cached_asset(
        &mut self,
        key: String,
        decode: impl FnOnce(&mut Self) -> Result<Value, String>,
    ) -> Result<Value, String> {
        if let Some(value) = self.assets.get(&key) {
            self.statistics.reused_assets += 1;
            return Ok(value);
        }
        let value = decode(self)?;
        self.assets.insert(key, value.clone());
        self.statistics.decoded_assets += 1;
        Ok(value)
    }

    pub(super) fn resolve_path(
        &self,
        path: &str,
        allow_remote: bool,
        allow_absolute: bool,
    ) -> Result<String, String> {
        if path.contains("://") {
            if allow_remote {
                source::canonical_url(path)
            } else {
                Err("Font expects a project file path or a list of font families".into())
            }
        } else if allow_absolute
            && (path.starts_with('/') || std::path::Path::new(path).is_absolute())
        {
            Ok(path.to_owned())
        } else {
            source::resolve(&self.module, path)
        }
    }

    pub(super) fn read_tracked_bytes(
        &mut self,
        path: String,
        span: Span,
    ) -> Result<(Arc<Vec<u8>>, String), Diagnostic> {
        let bytes = self.snapshot.read(&path).map_err(self.err("S201", span))?;
        let version = self.snapshot.fingerprint(&path);
        self.record_resource(path, version.clone());
        Ok((bytes, version))
    }

    pub(super) fn read_puppet_resource(
        &mut self,
        args: &crate::prelude::ArgMap,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        use ebi_core::{
            args::Args,
            media::{Asset, Inochi2D, ParameterKey, PhysicsSwitch},
        };
        let a = Args::new(args);
        let path = a
            .str("src")
            .and_then(|src| self.resolve_path(src, true, false))
            .map_err(self.err("S201", span))?;
        let (bytes, version) = self.read_tracked_bytes(path.clone(), span)?;
        let result = (|| {
            let at = |k: Args<'_>| {
                let time = k.fraction("at", Unit::Duration)?;
                if time < Fraction::from(0) {
                    return Err(String::from("Inochi2D keys need nonnegative times"));
                }
                Ok(time)
            };
            let mut keys = Vec::new();
            for key in a.opt_list("keys")?.into_iter().flatten() {
                let k = Args::new(key.fields()?);
                keys.push(ParameterKey {
                    at: at(k)?,
                    name: k.str("name")?.into(),
                    value: panko::Vec2::new(k.f64("x")? as f32, k.f64("y")? as f32),
                });
            }
            let mut switches = Vec::new();
            for switch in a.opt_list("switches")?.into_iter().flatten() {
                let k = Args::new(switch.fields()?);
                switches.push(PhysicsSwitch {
                    at: at(k)?,
                    node: k.str("node")?.into(),
                    enabled: k.bool("enabled")?,
                });
            }
            keys.sort_by_key(|k| k.at);
            switches.sort_by_key(|k| k.at);
            let physics = a.bool_or("physics", true)?;
            let key = digest_json(&(
                SEMANTICS_VERSION,
                "inochi2d",
                &path,
                version,
                physics,
                &keys,
                &switches,
            ))?;
            self.cached_asset(key, |_| {
                let asset = Asset::from_puppet(Arc::new(Inochi2D {
                    bytes,
                    physics,
                    keys: keys.into(),
                    switches: switches.into(),
                }))?;
                crate::media::resource(&path, Arc::new(asset))
            })
        })();
        result.map_err(self.err("S306", span))
    }

    pub(super) fn read_sample_resource(
        &mut self,
        args: &crate::prelude::ArgMap,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let path = ebi_core::args::Args::new(args)
            .str("src")
            .and_then(|src| self.resolve_path(src, true, false))
            .map_err(self.err("S201", span))?;
        let (bytes, version) = self.read_tracked_bytes(path.clone(), span)?;
        let key = digest_json(&(SEMANTICS_VERSION, "wav", path, &version))
            .map_err(self.err("S305", span))?;
        self.cached_asset(key, |rt| {
            let src =
                ebi_core::audio::Source::wav(&bytes, version.into(), rt.limits.data.max_bytes)?;
            crate::animation_plan::sound::sound(
                &Default::default(),
                src,
                Box::default(),
                Box::default(),
            )
        })
        .map_err(self.err("S305", span))
    }

    pub(super) fn read_video_resource(
        &mut self,
        args: &crate::prelude::ArgMap,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let result = (|| {
            let a = ebi_core::args::Args::new(args);
            let path = self.resolve_path(a.str("src")?, true, false)?;
            let read = self.snapshot.provider.open_video(&path);
            #[cfg(not(target_arch = "wasm32"))]
            let version = read.as_ref().map(|a| a.cache_key()).map_err(Clone::clone);
            #[cfg(target_arch = "wasm32")]
            let version = read
                .as_ref()
                .map(|s| s.revision().to_owned())
                .map_err(Clone::clone);
            let dependency = format!("{}{path}", source::VIDEO_DEPENDENCY);
            self.snapshot.track_video(dependency.clone(), &version);
            let version = version?;
            self.record_resource(dependency, version.clone());
            let (offset, rate, repeat) = parse_playback_args(&a, "Video")?;
            let key = digest_json(&(SEMANTICS_VERSION, &path, &version, offset, rate, repeat))?;
            self.cached_asset(key, |_| {
                #[cfg(not(target_arch = "wasm32"))]
                let source = ika::video::Source::open_snapshot(read?)?;
                #[cfg(target_arch = "wasm32")]
                let source = read?;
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
                crate::media::resource(&path, Arc::new(asset))
            })
        })();
        result.map_err(self.err("S306", span))
    }

    pub(super) fn read_asciinema_resource(
        &mut self,
        args: &crate::prelude::ArgMap,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let path = {
            let a = ebi_core::args::Args::new(args);
            let src = a.str("src").map_err(self.err("S306", span))?;
            self.resolve_path(src, true, false)
                .map_err(self.err("S201", span))?
        };
        let (bytes, version) = self.read_tracked_bytes(path.clone(), span)?;
        let result = (|| {
            let a = ebi_core::args::Args::new(args);
            let (offset, rate, repeat) = parse_playback_args(&a, "Asciinema")?;
            let theme = match a.opt_str("theme")? {
                None => panko::code_theme::CodeTheme::Auto,
                Some(name) => panko::code_theme::CodeTheme::from_name(name)
                    .ok_or_else(|| format!("unknown Asciinema theme '{name}'"))?,
            };
            let cursor_style = match a.opt_str("cursor_style")? {
                None => ika::asciinema::CursorStyle::Block,
                Some(name) if name.trim().eq_ignore_ascii_case("beam") => {
                    ika::asciinema::CursorStyle::Bar
                }
                Some(name) => ika::asciinema::CursorStyle::from_name(name)
                    .ok_or_else(|| format!("unknown Asciinema cursor_style '{name}'"))?,
            };
            let font = match a.get("font") {
                None => None,
                Some(Value::Font(f)) => Some(f.clone()),
                Some(_) => return Err("Asciinema font must be a Font".into()),
            };
            let to_f32 = |name: &str, default: f32| -> Result<f32, String> {
                match a.opt_number(name)? {
                    None => Ok(default),
                    Some(n) => Ok(ebi_core::math::to_f64(n.value)? as f32),
                }
            };
            let style = ika::asciinema::Style {
                theme,
                font,
                font_size: to_f32("font_size", ika::asciinema::DEFAULT_FONT_SIZE)?,
                line_height: to_f32("line_height", ika::asciinema::DEFAULT_LINE_HEIGHT)?,
                padding: to_f32("padding", ika::asciinema::DEFAULT_PADDING)?,
                show_cursor: a.bool_or("cursor", true)?,
                cursor_style,
                cursor_blink: a.bool_or("cursor_blink", true)?,
            };
            let key = digest_json(&(
                SEMANTICS_VERSION,
                "asciinema",
                &path,
                &version,
                offset,
                rate,
                repeat,
                ebi_core::media::Asciinema::style_key(&style),
            ))?;
            self.cached_asset(key, |_| {
                let asset = ebi_core::media::Asset::from_asciinema(
                    bytes.clone(),
                    offset,
                    rate,
                    repeat,
                    style,
                )?;
                crate::media::resource(&path, Arc::new(asset))
            })
        })();
        result.map_err(self.err("S306", span))
    }

    pub(super) fn read_model3d_resource(
        &mut self,
        args: &crate::prelude::ArgMap,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let (path, scale, up_mode) = {
            let a = ebi_core::args::Args::new(args);
            let src = a.str("src").map_err(self.err("S306", span))?;
            let path = self
                .resolve_path(src, true, false)
                .map_err(self.err("S201", span))?;
            let scale = a
                .positive_f64("scale", 1.0)
                .map_err(self.err("S306", span))? as f32;
            let up_mode = a
                .str_or("up", "auto")
                .map_err(self.err("S306", span))?
                .to_owned();
            (path, scale, up_mode)
        };
        let (bytes, version) = self.read_tracked_bytes(path.clone(), span)?;
        let source_up = match up_mode.as_str() {
            "auto" => ika::core_3d::import::SourceUpAxis::Auto,
            "z" | "z_up" => ika::core_3d::import::SourceUpAxis::ZUp,
            "y" | "y_up" => ika::core_3d::import::SourceUpAxis::YUp,
            other => {
                return self.fail(
                    "S306",
                    format!(
                        "unknown Model3D up axis '{other}'; expected \"auto\", \"z\", or \"y\""
                    ),
                    span,
                );
            }
        };
        let sidecars: std::cell::RefCell<Vec<(String, String)>> =
            std::cell::RefCell::new(Vec::new());
        let remote = source::is_remote(&path)
            .then(|| url::Url::parse(&path))
            .transpose()
            .map_err(|error| self.error("S201", error.to_string(), span))?;
        let options = ika::core_3d::import::ImportOptions {
            up_axis: source_up,
            unit_scale: scale,
            ..Default::default()
        };
        let key = digest_json(&(
            SEMANTICS_VERSION,
            "model3d",
            &path,
            &version,
            scale.to_bits(),
            &up_mode,
        ))
        .map_err(self.err("S301", span))?;
        // Verify cached sidecar fingerprints so edits to `.mtl`, textures, `.bin`, or USD sublayers
        // always invalidate the cached model and stay registered with the hot-reload watcher.
        if let Some(Value::Model3D(cached)) = self.assets.get(&key) {
            let mut sidecars_fresh = true;
            for (dep, expected_ver) in cached.sidecars.iter() {
                if self.snapshot.read(dep).is_err()
                    || self.snapshot.fingerprint(dep) != expected_ver.as_ref()
                {
                    sidecars_fresh = false;
                    break;
                }
            }
            if sidecars_fresh {
                for (dep, ver) in cached.sidecars.iter() {
                    self.record_resource(dep.as_ref().to_owned(), ver.as_ref().to_owned());
                }
                self.statistics.reused_assets += 1;
                return Ok(Value::Model3D(cached));
            }
        }
        let decode_result = (|| -> Result<Value, String> {
            let snapshot = std::cell::RefCell::new(&mut *self.snapshot);
            let resolve_sidecar = |rel: &str| -> Result<Vec<u8>, String> {
                let resolved = if let Some(base) = &remote {
                    let joined = base.join(rel).map_err(|error| error.to_string())?;
                    source::canonical_url(joined.as_str())?
                } else {
                    source::resolve(&path, rel)?
                };
                let mut snap = snapshot.borrow_mut();
                let data = snap.read(&resolved)?;
                let ver = snap.fingerprint(&resolved);
                sidecars.borrow_mut().push((resolved, ver));
                Ok((*data).clone())
            };
            let ext = std::path::Path::new(remote.as_ref().map_or(path.as_str(), url::Url::path))
                .extension()
                .and_then(|e| e.to_str());
            let asset = ika::core_3d::import::load_bytes(
                &bytes,
                &path,
                ext,
                options,
                Some(&resolve_sidecar),
            )
            .map_err(|e| e.to_string())?;
            let deps = sidecars.into_inner();
            let full_fingerprint = digest_json(&(&key, &deps))?;
            Ok(Value::Model3D(Arc::new(
                ebi_core::math::model_3d::Model3D::new(Arc::new(asset), full_fingerprint, deps),
            )))
        })()
        .map_err(|e| self.error("S306", format!("reading 3D model '{path}': {e}"), span))?;
        if let Value::Model3D(ref model) = decode_result {
            for (dep, ver) in model.sidecars.iter() {
                self.record_resource(dep.as_ref().to_owned(), ver.as_ref().to_owned());
            }
        }
        self.assets.insert(key, decode_result.clone());
        self.statistics.decoded_assets += 1;
        Ok(decode_result)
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
            .map_err(self.err("S305", span))?;
        let font = ebi_core::Font::Family(names);
        font.validate().map_err(self.err("S305", span))?;
        #[cfg(any(feature = "native-text", target_arch = "wasm32"))]
        if let ebi_core::Font::Family(names) = &font {
            for name in names.iter() {
                if crate::source::generic_font(name) {
                    #[cfg(all(feature = "native-text", not(target_arch = "wasm32")))]
                    if name.eq_ignore_ascii_case(ebi_core::Font::DEFAULT_FAMILY) {
                        self.prepare_default_font(false, span);
                    } else if name.eq_ignore_ascii_case("monospace") {
                        self.prepare_default_font(true, span);
                    }
                    continue;
                }
                if !ebi_data::font::family_available(name).map_err(self.err("S305", span))? {
                    self.load_google_family(name, span)?;
                }
            }
        }
        Ok(Value::Font(font))
    }

    pub(super) fn load_resource(
        &mut self,
        path: &str,
        kind: ResourceKind<'_>,
        span: Span,
    ) -> Result<Value, Diagnostic> {
        let is_font = matches!(kind, ResourceKind::Font);
        let path = self
            .resolve_path(path, !is_font, is_font)
            .map_err(self.err("S201", span))?;
        self.progress
            .emit(Phase::Reading, Some(0), None, Some(&path));
        let (bytes, version) = self.read_tracked_bytes(path.clone(), span)?;
        let len = bytes.len() as u64;
        self.progress
            .emit(Phase::Reading, Some(len), Some(len), Some(&path));
        let key = digest_json(&(SEMANTICS_VERSION, &path, &kind, self.limits.data, version))
            .map_err(self.err("S301", span))?;
        let mut decoded = false;
        let value = self
            .cached_asset(key, |rt| {
                decoded = true;
                rt.progress.emit(Phase::Decoding, None, None, Some(&path));
                match kind {
                    ResourceKind::Font if bytes.len() > rt.limits.data.max_bytes => {
                        Err("font asset exceeds byte limit".into())
                    }
                    ResourceKind::Font => ebi_data::font::validate(&bytes)
                        .map(|()| Value::Font(ebi_core::Font::Asset(bytes))),
                    ResourceKind::Data(ty) => {
                        let url = source::is_remote(&path)
                            .then(|| url::Url::parse(&path).expect("canonical resource URL"));
                        let filename = url.as_ref().map_or(path.as_str(), url::Url::path);
                        ebi_data::decode(filename, &bytes, ty, rt.limits.data)
                    }
                    ResourceKind::Media => ebi_data::media::decode(bytes, rt.limits.data)
                        .and_then(|asset| crate::media::resource(&path, asset)),
                }
            })
            .map_err(|e| self.error("S306", format!("reading '{path}': {e}"), span))?;
        if decoded {
            self.report_evaluation(Some(span));
        }
        Ok(value)
    }
}

fn parse_playback_args(
    a: &ebi_core::args::Args<'_>,
    name: &str,
) -> Result<(Fraction, Fraction, bool), String> {
    let offset = a
        .opt_number("offset")?
        .map_or(Fraction::from(0), |v| v.value);
    let rate = a.opt_number("rate")?.map_or(Fraction::from(1), |v| v.value);
    let repeat = a.bool_or("loop", false)?;
    if [offset, rate]
        .into_iter()
        .any(|v| !ebi_core::math::finite(&v) || v < Fraction::from(0))
    {
        return Err(format!(
            "{name} offset and rate must be finite and nonnegative"
        ));
    }
    Ok((offset, rate, repeat))
}
