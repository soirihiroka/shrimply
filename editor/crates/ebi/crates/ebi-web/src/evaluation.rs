use crate::{Graphics, fonts, js_err};
use ebi_core::{Animation, Diagnostic, Fraction, Type, Value, Viewport, text::utf16_at_byte};
use ebi_data::{font::WebFont, inspect};
use ebi_lang::Prepared;
use ebi_render::TextureBake;
use ebi_runtime::SourceRuntime;
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const ENTRY: &str = "main.ebi";
const ASYNC_PREPARE_BUDGET: usize = 128;

#[wasm_bindgen]
pub fn load_editor_font() -> js_sys::Promise {
    fonts::font(WebFont::Monospace)
}

#[wasm_bindgen]
pub struct Evaluation {
    pub(super) animation: Animation,
    metadata: String,
}

#[wasm_bindgen]
impl Evaluation {
    #[wasm_bindgen(getter)]
    pub fn metadata(&self) -> String {
        self.metadata.clone()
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

    pub async fn evaluate(
        &mut self,
        source: String,
        overrides: &str,
    ) -> Result<Evaluation, JsValue> {
        let overrides: BTreeMap<String, Json> = serde_json::from_str(overrides)
            .map_err(|e| JsError::new(&format!("Invalid reflected input JSON: {e}")))?;
        self.sources
            .local
            .files
            .insert(ENTRY.into(), source.into_bytes());
        let prepared = self.prepare_async(ENTRY, &overrides).await?;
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
            animation: prepared.animation,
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
        for _ in 0..ASYNC_PREPARE_BUDGET {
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
                return result.map_err(|d| self.diagnostic(path, d));
            }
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
            for url in missing {
                track_resource(
                    &mut requested,
                    &url,
                    "Ebi resources exceed the browser download budget",
                )?;
                budget = budget.saturating_sub(self.sources.fetch(url, budget).await?);
            }
        }
        Err(JsError::new("Ebi preparation exceeded its asynchronous resource budget").into())
    }

    fn diagnostic(&self, path: &str, diagnostic: Diagnostic) -> JsValue {
        let error: JsValue = JsError::new(&diagnostic.to_string()).into();
        let _ = js_sys::Reflect::set(&error, &"code".into(), &diagnostic.code.into());
        if diagnostic.source == path
            && let Some(bytes) = self.sources.local.files.get(path)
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
