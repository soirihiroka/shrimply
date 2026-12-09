use crate::{Graphics, fonts};
use ebi_core::{Animation, Diagnostic, Fraction, Type, Value, Viewport};
use ebi_data::{font::WebFont, inspect};
use ebi_lang::Prepared;
use ebi_render::TextureBake;
use ebi_runtime::SourceRuntime;
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, BTreeSet};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

const ENTRY: &str = "main.ebi";

#[wasm_bindgen]
pub async fn load_default_fonts() -> Result<(), JsError> {
    fonts::load_defaults().await
}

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
        Self::for_viewport(width, height, Some(frame_rate), capture_result)
    }

    pub async fn evaluate(
        &mut self,
        source: String,
        overrides: &str,
    ) -> Result<Evaluation, JsValue> {
        let overrides = serde_json::from_str(overrides)
            .map_err(|error| JsError::new(&format!("Invalid reflected input JSON: {error}")))?;
        self.set_source(ENTRY.into(), source.into_bytes());
        let prepared = self.prepare_async(ENTRY, &overrides, None).await?;
        let animation = prepared.animation;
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
                    "default": ebi_data::to_json(&input.default).ok().map(|value| value.to_string()),
                    "range": match (input.ty.as_ref(), &input.default, &input.value) {
                        (Type::RefinedNumeric(domain), Value::Number(default), Value::Number(current)) => {
                            domain.display_controls().and_then(|([min, max], step, suffix)| {
                                use ebi_core::math::domain::editor_magnitude;
                                let default = default.display_parts().ok()?.0;
                                let current = current.display_parts().ok()?.0;
                                Some(json!({
                                    "min": min.and_then(editor_magnitude), "max": max.and_then(editor_magnitude),
                                    "step": step.and_then(editor_magnitude), "default": editor_magnitude(default)?,
                                    "value": editor_magnitude(current)?, "suffix": suffix,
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
            animation,
            metadata: json!({ "result": result, "inputs": inputs }).to_string(),
        })
    }

    pub fn set_video_source(&mut self, path: String, source: web_sys::Blob) {
        self.sources.set_video(path, source);
    }
}

impl Evaluator {
    pub(super) fn for_viewport(
        width: u32,
        height: u32,
        frame_rate: Option<u32>,
        capture_result: bool,
    ) -> Result<Self, JsError> {
        let mut viewport = Viewport {
            width,
            height,
            ..Default::default()
        };
        if let Some(rate) = frame_rate {
            viewport.rate = Fraction::from(rate);
        }
        viewport.validate().map_err(|error| JsError::new(&error))?;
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

    pub(super) fn set_source(&mut self, path: String, bytes: Vec<u8>) {
        self.sources.local.files.insert(path, bytes);
    }

    pub(super) fn prepare(
        &mut self,
        path: &str,
        overrides: &BTreeMap<String, Json>,
    ) -> Result<Prepared, Diagnostic> {
        self.sources.take_missing();
        self.sources.take_missing_video();
        self.engine.prepare_json(path, &self.sources, overrides)
    }

    pub(super) async fn prepare_async(
        &mut self,
        path: &str,
        overrides: &BTreeMap<String, Json>,
        graphics: Option<&mut Graphics>,
    ) -> Result<Prepared, JsValue> {
        let mut graphics = graphics;
        let mut headless = None;
        let mut requested = BTreeSet::new();
        let mut video_requested = BTreeSet::new();
        let mut fonts_requested = BTreeSet::new();
        let mut budget = self.engine.limits.data.max_bytes;
        for _ in 0..128 {
            let (result, bake) = TextureBake::capture(|| self.prepare(path, overrides));
            let missing = self.sources.take_missing();
            let videos = self.sources.take_missing_video();
            if result.is_ok() || missing.is_empty() && videos.is_empty() && bake.is_none() {
                if let Err(error) = &result
                    && let Some(font) = WebFont::required_by(&error.message)
                    && fonts_requested.insert(font)
                {
                    JsFuture::from(fonts::font(font)).await?;
                    continue;
                }
                return result.map_err(|diagnostic| self.diagnostic(path, diagnostic));
            }
            for video in videos {
                if video_requested.len() >= fonts::RESOURCE_CACHE_ENTRIES
                    || !video_requested.insert(video.clone())
                {
                    return Err(JsError::new(
                        "Ebi resources exceed the browser video source budget",
                    )
                    .into());
                }
                self.sources.probe_video(video).await?;
            }
            if let Some(bake) = bake {
                let graphics = match graphics.as_deref_mut() {
                    Some(graphics) => graphics,
                    None => {
                        if headless.is_none() {
                            headless = Some(Graphics::headless().await?);
                        }
                        headless.as_mut().unwrap()
                    }
                };
                graphics.bake(bake).await?;
            }
            for url in missing {
                if requested.len() >= fonts::RESOURCE_CACHE_ENTRIES
                    || !requested.insert(url.clone())
                {
                    return Err(
                        JsError::new("Ebi resources exceed the browser download budget").into(),
                    );
                }
                budget = budget.saturating_sub(self.sources.fetch(url, budget).await?);
            }
        }
        Err(JsError::new("Ebi preparation exceeded its asynchronous resource budget").into())
    }

    pub(super) fn diagnostic(&self, path: &str, diagnostic: Diagnostic) -> JsValue {
        let error: JsValue = JsError::new(&diagnostic.to_string()).into();
        let _ = js_sys::Reflect::set(&error, &"code".into(), &diagnostic.code.into());
        if diagnostic.source == path
            && let Some(bytes) = self.sources.local.files.get(path)
            && let Ok(source) = std::str::from_utf8(bytes)
            && let (Some(start), Some(end)) = (
                source.get(..diagnostic.span.start),
                source.get(..diagnostic.span.end),
            )
        {
            let range = js_sys::Array::of2(
                &JsValue::from_f64(start.encode_utf16().count() as f64),
                &JsValue::from_f64(end.encode_utf16().count() as f64),
            );
            let _ = js_sys::Reflect::set(&error, &"range".into(), &range);
        }
        error
    }
}
