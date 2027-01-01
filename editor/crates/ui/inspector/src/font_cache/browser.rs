use super::{FontCapabilities, FontCatalog, FontFace, FontFamily, FontSource, MAX_RESPONSE_BYTES};
use js_sys::{Array, Uint8Array};
use std::{cell::RefCell, collections::BTreeMap, sync::Arc};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(catch, js_namespace = window, js_name = queryLocalFonts)]
    async fn query_local_fonts() -> Result<JsValue, JsValue>;
    #[derive(Clone)]
    type FontData;
    #[wasm_bindgen(method, getter)]
    fn family(this: &FontData) -> String;
    #[wasm_bindgen(method, getter)]
    fn style(this: &FontData) -> String;
    #[wasm_bindgen(method, catch)]
    async fn blob(this: &FontData) -> Result<JsValue, JsValue>;
}

thread_local! {
    static LOCAL:RefCell<BTreeMap<String,FontData>>=RefCell::default();
    static ACTIVE:RefCell<BTreeMap<String,FontCapabilities>>=RefCell::default();
}

pub const BUNDLED: &[(&str, &str)] = &[
    ("Noto Sans", "web-font.ttf"),
    ("Noto Sans JP", "notosansjp.ttf"),
    ("Urbanist", "urbanist.ttf"),
    ("JetBrains Mono", "jetbrainsmono.ttf"),
];

pub async fn browser_catalog() -> FontCatalog {
    let mut local = BTreeMap::new();
    let cache_error = match query_local_fonts().await {
        Ok(fonts) => {
            for value in Array::from(&fonts) {
                let font: FontData = value.unchecked_into();
                let family = font.family();
                if !local.contains_key(&family) || font.style().eq_ignore_ascii_case("regular") {
                    local.insert(family, font);
                }
            }
            None
        }
        Err(error) => Some(format!("Local fonts unavailable ({error:?})")),
    };
    let mut names = local.keys().cloned().collect::<Vec<_>>();
    names.extend(
        BUNDLED
            .iter()
            .filter(|(name, _)| !local.contains_key(*name))
            .map(|(name, _)| name.to_string()),
    );
    names.sort_unstable();
    LOCAL.set(local);
    FontCatalog {
        families: names
            .into_iter()
            .map(|name| FontFamily {
                name,
                source: FontSource::Local,
                revision: 0,
            })
            .collect(),
        cache_error,
    }
}

pub async fn browser_face(name: &str) -> Result<FontFace, String> {
    let source = LOCAL.with_borrow(|fonts| fonts.get(name).cloned());
    let bytes = if let Some(blob) = source {
        let blob: web_sys::Blob = blob
            .blob()
            .await
            .map_err(|e| format!("{e:?}"))?
            .unchecked_into();
        if blob.size() > MAX_RESPONSE_BYTES as f64 {
            return Err("Font exceeds the byte limit".into());
        }
        let data = JsFuture::from(blob.array_buffer())
            .await
            .map_err(|e| format!("{e:?}"))?;
        Uint8Array::new(&data).to_vec()
    } else if let Some((_, path)) = BUNDLED.iter().find(|(family, _)| *family == name) {
        reqwest::get(
            web_sys::window()
                .unwrap()
                .document()
                .unwrap()
                .base_uri()
                .unwrap()
                .unwrap()
                .parse::<reqwest::Url>()
                .and_then(|url| url.join(path))
                .map_err(|e| e.to_string())?,
        )
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?
        .to_vec()
    } else {
        return Err(format!("Font unavailable: {name}"));
    };
    FontFace::new(bytes, 0, MAX_RESPONSE_BYTES)
}

pub async fn activate_browser_family(name: &str) -> Result<(), String> {
    if ACTIVE.with_borrow(|families| families.contains_key(name)) {
        return Ok(());
    }
    let face = browser_face(name).await?;
    ika_fonts::portable::register_font_faces(
        &[Arc::new(face.bytes().to_vec())],
        Some(MAX_RESPONSE_BYTES),
    )?;
    ACTIVE.with_borrow_mut(|active| {
        active.insert(name.into(), FontCapabilities { axes: face.axes() })
    });
    Ok(())
}

pub fn local_capabilities(name: &str) -> FontCapabilities {
    ACTIVE
        .with_borrow(|active| active.get(name).cloned())
        .unwrap_or_default()
}
