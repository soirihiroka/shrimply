use crate::js_err;
use ebi_core::{cache::Cache, digest};
use ebi_data::font::WebFont;
use ebi_runtime::ebi_lang::{
    MemorySources, Sources,
    source::{is_google_font_resource, is_remote},
};
use js_sys::{Array, Date, Promise, Reflect, Uint8Array};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use wasm_bindgen::{JsCast, JsError, JsValue};
use wasm_bindgen_futures::{JsFuture, future_to_promise};
use web_sys::{
    Blob, FontFace, Headers, ReadableStreamDefaultReader, Request, RequestCache, RequestInit,
    RequestRedirect, Response, ResponseInit, Window,
};

pub(super) const RESOURCE_CACHE_ENTRIES: usize = 64;
const VIDEO_CACHE_BYTES: usize = 16 * 1024;
const FONT_CACHE: &str = "ebi-google-fonts-v1";
const CATALOG_MISS_MS: f64 = 5.0 * 60.0 * 1000.0;
const MONOSPACE_FACES: [&str; 2] = [
    "https://raw.githubusercontent.com/google/fonts/main/ofl/jetbrainsmono/JetBrainsMono[wght].ttf",
    "https://raw.githubusercontent.com/google/fonts/main/ofl/jetbrainsmono/JetBrainsMono-Italic[wght].ttf",
];
const FALLBACK_FACES: [&str; 2] = [
    "https://raw.githubusercontent.com/google/fonts/main/ofl/notosans/NotoSans[wdth,wght].ttf",
    "https://raw.githubusercontent.com/google/fonts/main/ofl/notosans/NotoSans-Italic[wdth,wght].ttf",
];
const URBANIST_FACES: [&str; 2] = [
    "https://raw.githubusercontent.com/google/fonts/main/ofl/urbanist/Urbanist[wght].ttf",
    "https://raw.githubusercontent.com/google/fonts/main/ofl/urbanist/Urbanist-Italic[wght].ttf",
];

type ResourceSnapshot = (Arc<Vec<u8>>, String);

thread_local! {
    static FONTS: RefCell<BTreeMap<WebFont, Promise>> = const { RefCell::new(BTreeMap::new()) };
}

pub(super) struct WebSources {
    pub local: MemorySources,
    google_fonts: BTreeMap<String, Result<ResourceSnapshot, String>>,
    downloaded: RefCell<Cache<String, ResourceSnapshot>>,
    missing: RefCell<BTreeSet<String>>,
    video: RefCell<Cache<String, ika::video::Source>>,
    missing_video: RefCell<BTreeSet<String>>,
}

impl Default for WebSources {
    fn default() -> Self {
        Self {
            local: MemorySources::default(),
            google_fonts: BTreeMap::new(),
            downloaded: RefCell::new(Cache::new(
                ebi_data::Limits::default().max_bytes,
                RESOURCE_CACHE_ENTRIES,
            )),
            missing: RefCell::new(BTreeSet::new()),
            video: RefCell::new(Cache::new(VIDEO_CACHE_BYTES, RESOURCE_CACHE_ENTRIES)),
            missing_video: RefCell::new(BTreeSet::new()),
        }
    }
}

impl WebSources {
    pub fn take_missing(&mut self) -> BTreeSet<String> {
        std::mem::take(self.missing.get_mut())
    }

    pub fn take_missing_video(&mut self) -> BTreeSet<String> {
        std::mem::take(self.missing_video.get_mut())
    }

    pub fn invalidate_local(&mut self, path: &str) {
        self.video.get_mut().remove(&path.to_owned());
    }

    pub fn clear_local(&mut self) {
        let keys: Vec<String> = self.local.files.keys().cloned().collect();
        self.local.files.clear();
        let video = self.video.get_mut();
        for key in keys {
            video.remove(&key);
        }
    }

    pub async fn probe_video(&mut self, path: String) -> Result<(), JsError> {
        let input = if let Some(bytes) = self.local.files.get(&path) {
            let parts = Array::of1(&Uint8Array::from(bytes.as_slice()));
            Blob::new_with_u8_array_sequence(&parts)
                .map_err(|e| js_error(&format!("video '{path}'"), e))?
                .into()
        } else {
            JsValue::from_str(&path)
        };
        let source = ika::video::Source::probe(input)
            .await
            .map_err(|e| JsError::new(&format!("video '{path}': {e}")))?;
        let retained = path.len() + std::mem::size_of::<ika::video::Source>();
        self.video
            .get_mut()
            .insert(path, Arc::new(source), retained);
        Ok(())
    }

    pub async fn fetch(&mut self, path: String, budget: usize) -> Result<usize, JsError> {
        let window = browser_window()?;
        let overhead = path.len() + std::mem::size_of::<ResourceSnapshot>();
        let google_font = is_google_font_resource(&path);
        let remaining = if google_font {
            usize::MAX
        } else {
            budget
                .checked_sub(overhead)
                .ok_or_else(|| JsError::new("Ebi resources exceed the browser download budget"))?
        };
        let reply: Response = await_js(
            request(&window, &path)?,
            &format!("could not fetch '{path}'"),
        )
        .await?
        .dyn_into()
        .map_err(|e| js_error("invalid Ebi resource response", e))?;
        if reply.status() == 404 && google_font {
            if is_catalog(&path) && !reply.url().is_empty() {
                let _ = save_font(&path, 404, &[]).await;
            }
            self.google_fonts
                .insert(path, Err("remote resource returned HTTP 404".into()));
            return Ok(0);
        }
        let bytes = read_response(&path, reply, remaining).await?;
        let size = bytes.len() + overhead;
        let fingerprint = digest(&bytes);
        let snapshot = (Arc::new(bytes), fingerprint);
        if google_font {
            self.google_fonts.insert(path, Ok(snapshot));
            return Ok(0);
        }
        self.downloaded
            .get_mut()
            .insert(path, Arc::new(snapshot), size);
        Ok(size)
    }
}

impl Sources for WebSources {
    fn open_video(&self, path: &str) -> Result<ika::video::Source, String> {
        if let Some(source) = self.video.borrow_mut().get(&path.to_owned()) {
            return Ok(source.as_ref().clone());
        }
        if is_remote(path) || self.local.files.contains_key(path) {
            self.missing_video.borrow_mut().insert(path.into());
        }
        Err(format!("seekable video '{path}' has not been loaded"))
    }

    fn read(&self, path: &str) -> Result<Vec<u8>, String> {
        self.read_snapshot(path)
            .map(|(bytes, _)| bytes.as_ref().clone())
    }

    fn read_snapshot(&self, path: &str) -> Result<ResourceSnapshot, String> {
        let result = self.local.read_snapshot(path);
        if result.is_ok() || !is_remote(path) {
            return result;
        }
        if let Some(snapshot) = self.google_fonts.get(path) {
            return snapshot.clone();
        }
        let key = path.to_owned();
        if let Some(snapshot) = self.downloaded.borrow_mut().get(&key) {
            return Ok(snapshot.as_ref().clone());
        }
        self.missing.borrow_mut().insert(key);
        Err(format!("remote resource '{path}' has not been loaded"))
    }
}

pub(super) async fn load_defaults() -> Result<(), JsError> {
    let fonts: Array = [WebFont::Sans, WebFont::Monospace, WebFont::Fallback]
        .into_iter()
        .map(font)
        .collect();
    await_js(Promise::all(&fonts), "Could not load the Ebi fonts").await?;
    Ok(())
}

pub(super) fn font(face: WebFont) -> Promise {
    FONTS.with_borrow_mut(|fonts| {
        fonts
            .entry(face)
            .or_insert_with(|| {
                future_to_promise(async move {
                    if let Err(error) = load_font(face).await {
                        let error = if face == WebFont::Sans {
                            match JsFuture::from(font(WebFont::Fallback)).await {
                                Ok(_) => {
                                    WebFont::use_sans_fallback();
                                    return Ok(JsValue::UNDEFINED);
                                }
                                Err(error) => error,
                            }
                        } else {
                            error.into()
                        };
                        FONTS.with_borrow_mut(|fonts| fonts.remove(&face));
                        return Err(error);
                    }
                    Ok(JsValue::UNDEFINED)
                })
            })
            .clone()
    })
}

async fn load_font(face: WebFont) -> Result<(), JsError> {
    ebi_data::font::configure_web_fonts();
    let window = browser_window()?;
    let urls = match face {
        WebFont::Sans => &URBANIST_FACES,
        WebFont::Monospace => &MONOSPACE_FACES,
        WebFont::Fallback => &FALLBACK_FACES,
    };
    let requests = urls
        .iter()
        .map(|url| request(&window, url))
        .collect::<Result<Array, _>>()?;
    let replies = await_js(
        Promise::all(&requests),
        "could not fetch the default Google Fonts",
    )
    .await?;
    let mut faces = Vec::with_capacity(urls.len());
    for (url, reply) in urls.iter().zip(Array::from(&replies).iter()) {
        let reply: Response = reply
            .dyn_into()
            .map_err(|e| js_error("invalid Ebi font response", e))?;
        let bytes = read_response(url, reply, usize::MAX).await?;
        faces.push(Arc::new(bytes));
    }
    ebi_data::font::register_google_font_faces(&faces).map_err(js_err)?;
    if face == WebFont::Monospace {
        let ctx = "could not register the editor font";
        let err = |e| js_error(ctx, e);
        let editor =
            FontFace::new_with_u8_array(WebFont::Monospace.family(), &faces[0]).map_err(err)?;
        await_js(editor.loaded().map_err(err)?, ctx).await?;
        window
            .document()
            .ok_or_else(|| JsError::new("Ebi needs a browser document"))?
            .fonts()
            .add(&editor)
            .map_err(err)?;
    }
    Ok(())
}

fn browser_window() -> Result<Window, JsError> {
    web_sys::window().ok_or_else(|| JsError::new("Ebi resource downloads require a browser window"))
}

fn request(window: &Window, url: &str) -> Result<Promise, JsError> {
    let google_font = is_google_font_resource(url);
    let options = RequestInit::new();
    if google_font {
        options.set_redirect(RequestRedirect::Error);
    } else {
        options.set_cache(RequestCache::NoStore);
    }
    let request = Request::new_with_str_and_init(url, &options)
        .map_err(|e| js_error("could not request an Ebi resource", e))?;
    if !google_font {
        return Ok(window.fetch_with_request(&request));
    }
    let window = window.clone();
    Ok(future_to_promise(async move {
        let cached: Option<Response> = match font_cache(&window).await {
            Some(cache) => await_cast(cache.match_with_request(&request)).await,
            None => None,
        };
        if let Some(response) = &cached
            && (response.status() == 200
                || header_get(&response.headers(), "X-Ebi-Retry-After")
                    .and_then(|v| v.parse::<f64>().ok())
                    .is_some_and(|expiry| expiry > Date::now()))
        {
            return Ok(Clone::clone(response).into());
        }
        JsFuture::from(window.fetch_with_request(&request))
            .await
            .or_else(|e| cached.map(Into::into).ok_or(e))
    }))
}

fn is_catalog(url: &str) -> bool {
    url.split(['?', '#'])
        .next()
        .is_some_and(|p| p.ends_with("/METADATA.pb"))
}

async fn font_cache(window: &Window) -> Option<web_sys::Cache> {
    let storage: web_sys::CacheStorage = JsValue::from(window.caches().ok()?).dyn_into().ok()?;
    await_cast(storage.open(FONT_CACHE)).await
}

async fn save_font(url: &str, status: u16, bytes: &[u8]) -> Option<()> {
    let cache = font_cache(&web_sys::window()?).await?;
    let options = ResponseInit::new();
    options.set_status(status);
    let entry =
        Response::new_with_opt_js_u8_array_and_init(Some(&Uint8Array::from(bytes)), &options)
            .ok()?;
    let headers = entry.headers();
    headers.set("X-Ebi-Font-Url", url).ok()?;
    headers
        .set("Content-Length", &bytes.len().to_string())
        .ok()?;
    if status == 404 {
        headers
            .set(
                "X-Ebi-Retry-After",
                &(Date::now() + CATALOG_MISS_MS).to_string(),
            )
            .ok()?;
    }
    JsFuture::from(cache.put_with_str(url, &entry)).await.ok()?;
    evict_cache(&cache).await
}

async fn evict_cache(cache: &web_sys::Cache) -> Option<()> {
    let entries: Array = await_cast(cache.match_all()).await?;
    let mut remaining = ebi_data::Limits::default().max_bytes;
    for (index, cached) in entries.iter().rev().enumerate() {
        let headers = cached.dyn_into::<Response>().ok()?.headers();
        let length = header_get(&headers, "Content-Length").and_then(|l| l.parse().ok());
        if let Some(left) = length.and_then(|l| remaining.checked_sub(l))
            && index < RESOURCE_CACHE_ENTRIES
        {
            remaining = left;
        } else if let Some(url) = header_get(&headers, "X-Ebi-Font-Url") {
            let _ = JsFuture::from(cache.delete_with_str(&url)).await;
        }
    }
    Some(())
}

async fn read_response(url: &str, response: Response, budget: usize) -> Result<Vec<u8>, JsError> {
    let context = format!("could not load resource '{url}'");
    if !response.ok() {
        return Err(JsError::new(&format!(
            "{context}: HTTP {}",
            response.status()
        )));
    }
    let Some(body) = response.body() else {
        return Ok(Vec::new());
    };
    let err = |e| js_error(&context, e);
    let reader: ReadableStreamDefaultReader = body
        .get_reader()
        .dyn_into()
        .map_err(|e| js_error(&context, e))?;
    let mut bytes = Vec::new();
    loop {
        let chunk = await_js(reader.read(), &context).await?;
        if reflect_get(&chunk, "done").map_err(err)?.as_bool() == Some(true) {
            break;
        }
        let chunk = Uint8Array::new(&reflect_get(&chunk, "value").map_err(err)?);
        let len = chunk.length() as usize;
        if len > budget.saturating_sub(bytes.len()) {
            let _ = reader.cancel();
            return Err(JsError::new(&format!(
                "{context}: resource exceeds its byte budget"
            )));
        }
        let start = bytes.len();
        bytes.resize(start + len, 0);
        chunk.copy_to(&mut bytes[start..]);
    }
    if response.status() == 200 && !response.url().is_empty() && is_google_font_resource(url) {
        let valid = if is_catalog(url) {
            std::str::from_utf8(&bytes).is_ok_and(|t| t.lines().any(|l| l.starts_with("name: ")))
        } else {
            ebi_data::font::validate(&bytes).is_ok()
        };
        if valid {
            let _ = save_font(url, 200, &bytes).await;
        }
    }
    Ok(bytes)
}

fn reflect_get(target: &JsValue, key: &str) -> Result<JsValue, JsValue> {
    Reflect::get(target, &JsValue::from_str(key))
}

fn header_get(headers: &Headers, name: &str) -> Option<String> {
    headers.get(name).ok().flatten()
}

async fn await_js(promise: Promise, context: &str) -> Result<JsValue, JsError> {
    JsFuture::from(promise)
        .await
        .map_err(|e| js_error(context, e))
}

async fn await_cast<T: JsCast>(promise: Promise) -> Option<T> {
    JsFuture::from(promise).await.ok()?.dyn_into().ok()
}

fn js_error(context: &str, error: impl Into<JsValue>) -> JsError {
    let error = error.into();
    let message = error
        .as_string()
        .or_else(|| reflect_get(&error, "message").ok()?.as_string())
        .unwrap_or_else(|| format!("{error:?}"));
    JsError::new(&format!("{context}: {message}"))
}
