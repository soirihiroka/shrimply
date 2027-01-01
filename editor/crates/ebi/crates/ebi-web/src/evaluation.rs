use crate::{Graphics, fonts, js_err};
use ebi_core::{Diagnostic, Fraction, Type, Value, Viewport, text::utf16_at_byte};
use ebi_data::{font::WebFont, inspect};
use ebi_lang::{Prepared, source::is_google_font_resource};
use ebi_render::TextureBake;
use ebi_runtime::SourceRuntime;
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const ENTRY: &str = "main.ebi";
const ASYNC_PREPARE_BUDGET: usize = 128;
const MAX_ZIP_ENTRIES: usize = 512;

#[wasm_bindgen]
pub fn load_editor_font() -> js_sys::Promise {
    fonts::font(WebFont::Monospace)
}

#[wasm_bindgen]
pub struct Evaluation {
    pub(super) prepared: Prepared,
    metadata: String,
}

#[wasm_bindgen]
impl Evaluation {
    #[wasm_bindgen(getter)]
    pub fn metadata(&self) -> String {
        self.metadata.clone()
    }
}

// The editor sends JSON source per field so even nested numbers remain exact.
// Direct callers can pass a JSON object of already typed values.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Overrides {
    Values(BTreeMap<String, Json>),
    Fields(Vec<(String, String)>),
}

fn parse_overrides(source: &str) -> serde_json::Result<BTreeMap<String, Json>> {
    match serde_json::from_str(source)? {
        Overrides::Values(values) => Ok(values),
        Overrides::Fields(fields) => fields
            .into_iter()
            .map(|(key, text)| Ok((key, serde_json::from_str(&text)?)))
            .collect(),
    }
}

#[wasm_bindgen]
pub struct Evaluator {
    sources: fonts::WebSources,
    engine: SourceRuntime,
}

#[wasm_bindgen]
impl Evaluator {
    #[wasm_bindgen(constructor)]
    pub fn new(
        width: u32,
        height: u32,
        frame_rate: u32,
        capture_result: bool,
    ) -> Result<Self, JsError> {
        let viewport = Viewport {
            width,
            height,
            rate: Fraction::from(frame_rate),
            ..Default::default()
        };
        viewport.validate().map_err(js_err)?;
        let engine = SourceRuntime::new(viewport);
        ebi_data::font::configure_web_fonts();
        ebi_render::install_texture_drawing();
        ebi_render::install_texture_shader();
        Ok(Self {
            sources: fonts::WebSources::default(),
            engine: if capture_result {
                engine.with_result()
            } else {
                engine
            },
        })
    }

    pub fn set_file(&mut self, path: &str, bytes: &[u8]) -> Result<(), JsError> {
        let path = normalize_local_path(path)?;
        self.sources.invalidate_local(&path);
        self.sources.local.files.insert(path, bytes.to_vec());
        Ok(())
    }

    pub fn remove_file(&mut self, path: &str) -> Result<(), JsError> {
        let path = normalize_local_path(path)?;
        self.sources.invalidate_local(&path);
        self.sources.local.files.remove(&path);
        Ok(())
    }

    pub fn clear_files(&mut self) {
        self.sources.clear_local();
    }

    pub async fn evaluate(
        &mut self,
        source: String,
        overrides: &str,
    ) -> Result<Evaluation, JsValue> {
        self.sources
            .local
            .files
            .insert(ENTRY.into(), source.into_bytes());
        self.evaluate_entry(ENTRY, overrides).await
    }

    pub async fn evaluate_entry(
        &mut self,
        entry: &str,
        overrides: &str,
    ) -> Result<Evaluation, JsValue> {
        let entry = normalize_local_path(entry)?;
        let overrides = parse_overrides(overrides)
            .map_err(|e| JsError::new(&format!("Invalid reflected input JSON: {e}")))?;
        let prepared = self.prepare_async(&entry, &overrides).await?;
        let result = (!matches!(prepared.result, Value::Unit | Value::Animation(_)))
            .then(|| inspect::inspect(&prepared.result, self.engine.limits.data));
        let inputs: Vec<_> = prepared
            .reflected
            .iter()
            .map(|input| {
                let editor = match input.ty.as_ref() {
                    Type::Color => "color",
                    Type::Bool => "boolean",
                    Type::String | Type::StringLiteral(_) => "text",
                    ty if ty.numeric_unit().is_some() || *ty == Type::Fraction => "number",
                    _ => "json",
                };
                json!({
                    "key": input.key,
                    "label": input.label,
                    "type": input.ty.to_string(),
                    "editor": editor,
                    "default": ebi_data::to_json(&input.default).ok().map(|v| v.to_string()),
                    "range": match (input.ty.as_ref(), &input.default, &input.value) {
                        (Type::RefinedNumeric(domain), Value::Number(default), Value::Number(current)) => {
                            domain.display_controls().and_then(|([min, max], step, suffix)| {
                                use ebi_core::math::domain::editor_magnitude as mag;
                                Some(json!({
                                    "min": min.and_then(mag), "max": max.and_then(mag),
                                    "step": step.and_then(mag),
                                    "default": mag(default.display_parts().ok()?.0)?,
                                    "value": mag(current.display_parts().ok()?.0)?,
                                    "suffix": suffix,
                                }))
                            })
                        }
                        _ => None,
                    },
                    "color": match &input.value {
                        Value::Color(color) => inspect::color_hex(color).ok(),
                        _ => None,
                    },
                })
            })
            .collect();
        Ok(Evaluation {
            prepared,
            metadata: json!({ "result": result, "inputs": inputs }).to_string(),
        })
    }
}

impl Evaluator {
    async fn prepare_async(
        &mut self,
        path: &str,
        overrides: &BTreeMap<String, Json>,
    ) -> Result<Prepared, JsValue> {
        let mut headless = None;
        let (mut requested, mut video_requested, mut fonts_requested) =
            (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        let mut budget = self.engine.limits.data.max_bytes;
        let mut attempts = 0;
        while attempts < ASYNC_PREPARE_BUDGET {
            attempts += 1;
            let (result, bake) = TextureBake::capture(|| {
                self.sources.take_missing();
                self.sources.take_missing_video();
                self.engine.prepare_json(path, &self.sources, overrides)
            });
            let missing = self.sources.take_missing();
            let videos = self.sources.take_missing_video();
            if result.is_ok() || (missing.is_empty() && videos.is_empty() && bake.is_none()) {
                if let Err(error) = &result
                    && let Some(font) = WebFont::required_by(&error.message)
                    && fonts_requested.insert(font)
                {
                    JsFuture::from(fonts::font(font)).await?;
                    continue;
                }
                return result.map_err(|d| self.diagnostic(d));
            }
            let mut fonts_only = videos.is_empty() && bake.is_none() && !missing.is_empty();
            for video in videos {
                track_resource(
                    &mut video_requested,
                    &video,
                    "Ebi resources exceed the browser video source budget",
                )?;
                self.sources.probe_video(video).await?;
            }
            if let Some(bake) = bake {
                let gpu = match &mut headless {
                    Some(gpu) => gpu,
                    None => headless.insert(Graphics::headless().await?),
                };
                gpu.bake(bake).await?;
            }
            // Font lookups populate a separate cache. Only count preparation
            // retries that aren't waiting on a new Google Fonts file.
            for url in missing {
                if !is_google_font_resource(&url) {
                    fonts_only = false;
                    track_resource(
                        &mut requested,
                        &url,
                        "Ebi resources exceed the browser download budget",
                    )?;
                }
                budget = budget.saturating_sub(self.sources.fetch(url, budget).await?);
            }
            if fonts_only {
                attempts -= 1;
            }
        }
        Err(JsError::new("Ebi preparation exceeded its asynchronous resource budget").into())
    }

    fn diagnostic(&self, diagnostic: Diagnostic) -> JsValue {
        let error: JsValue = JsError::new(&diagnostic.to_string()).into();
        let _ = js_sys::Reflect::set(&error, &"code".into(), &diagnostic.code.into());
        let _ = js_sys::Reflect::set(&error, &"source".into(), &diagnostic.source.as_str().into());
        if let Some(bytes) = self.sources.local.files.get(diagnostic.source.as_str())
            && let Ok(source) = std::str::from_utf8(bytes)
            && diagnostic.span.end <= source.len()
        {
            let range = js_sys::Array::of2(
                &JsValue::from_f64(utf16_at_byte(source, diagnostic.span.start) as f64),
                &JsValue::from_f64(utf16_at_byte(source, diagnostic.span.end) as f64),
            );
            let _ = js_sys::Reflect::set(&error, &"range".into(), &range);
        }
        error
    }
}

fn track_resource(seen: &mut BTreeSet<String>, key: &str, message: &str) -> Result<(), JsError> {
    if seen.len() >= fonts::RESOURCE_CACHE_ENTRIES || !seen.insert(key.to_owned()) {
        return Err(JsError::new(message));
    }
    Ok(())
}

#[wasm_bindgen]
pub fn export_zip(entries: js_sys::Array) -> Result<Vec<u8>, JsError> {
    use std::io::{Cursor, Write};
    use wasm_bindgen::JsCast;
    use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

    let mut files = BTreeMap::new();
    for item in entries.iter() {
        let pair: js_sys::Array = item
            .dyn_into()
            .map_err(|_| JsError::new("ZIP entry must be a [path, bytes] pair"))?;
        let raw_path = pair
            .get(0)
            .as_string()
            .ok_or_else(|| JsError::new("ZIP entry path must be a string"))?;
        let path = normalize_local_path(&raw_path)?;
        let bytes = js_sys::Uint8Array::new(&pair.get(1)).to_vec();
        files.insert(path, bytes);
    }
    check_path_collisions(&files)?;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (path, bytes) in &files {
        writer.start_file(path, options).map_err(js_err)?;
        writer.write_all(bytes).map_err(js_err)?;
    }
    Ok(writer.finish().map_err(js_err)?.into_inner())
}

#[wasm_bindgen]
pub fn import_zip(bytes: &[u8]) -> Result<js_sys::Array, JsError> {
    use std::io::{Cursor, Read};

    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(js_err)?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(JsError::new("ZIP archive contains too many entries"));
    }
    let mut files = BTreeMap::new();
    let mut total = 0usize;
    let limit = ebi_data::Limits::default().max_bytes;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(js_err)?;
        if entry.is_dir() {
            continue;
        }
        let path = normalize_local_path(&entry.name().map_err(js_err)?)?;
        if path.starts_with("__MACOSX/") || path.ends_with("/.DS_Store") || path == ".DS_Store" {
            continue;
        }
        let remaining = limit
            .checked_sub(total)
            .ok_or_else(|| JsError::new("ZIP archive exceeds its byte budget"))?;
        let mut content = Vec::new();
        entry
            .by_ref()
            .take(remaining as u64 + 1)
            .read_to_end(&mut content)
            .map_err(js_err)?;
        if content.len() > remaining {
            return Err(JsError::new("ZIP archive exceeds its byte budget"));
        }
        total += content.len();
        files.insert(path, content);
    }
    if files.is_empty() {
        return Err(JsError::new("ZIP archive contains no files"));
    }
    check_path_collisions(&files)?;
    let out = js_sys::Array::new();
    for (path, content) in files {
        let pair = js_sys::Array::of2(
            &JsValue::from_str(&path),
            &js_sys::Uint8Array::from(content.as_slice()).into(),
        );
        out.push(&pair);
    }
    Ok(out)
}

fn normalize_local_path(path: &str) -> Result<String, JsError> {
    let cleaned = path.replace('\\', "/");
    let normalized = ebi_runtime::ebi_lang::source::resolve("", cleaned.trim_start_matches('/'))
        .map_err(js_err)?;
    if normalized.is_empty() {
        return Err(JsError::new("File path cannot be empty"));
    }
    Ok(normalized)
}

fn check_path_collisions(files: &BTreeMap<String, Vec<u8>>) -> Result<(), JsError> {
    let mut previous: Option<&str> = None;
    for path in files.keys() {
        if let Some(prev) = previous
            && path.starts_with(prev)
            && path.as_bytes().get(prev.len()) == Some(&b'/')
        {
            return Err(js_err(format_args!(
                "File path '{prev}' conflicts with directory in '{path}'"
            )));
        }
        previous = Some(path.as_str());
    }
    Ok(())
}
