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
    FontFace, ReadableStreamDefaultReader, Request, RequestCache, RequestInit, RequestRedirect,
    Response, ResponseInit, Window,
};

pub(super) const RESOURCE_CACHE_ENTRIES: usize = 64;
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
    downloaded: RefCell<Cache<String, Result<ResourceSnapshot, String>>>,
    missing: RefCell<BTreeSet<String>>,
    local_video: BTreeMap<String, web_sys::Blob>,
    video: RefCell<Cache<String, ika::video::Source>>,
    missing_video: RefCell<BTreeSet<String>>,
}

impl Default for WebSources {
    fn default() -> Self {
        Self {
            local: MemorySources::default(),
            downloaded: RefCell::new(Cache::new(
                ebi_data::Limits::default().max_bytes,
                RESOURCE_CACHE_ENTRIES,
            )),
            missing: RefCell::new(BTreeSet::new()),
            local_video: BTreeMap::new(),
            video: RefCell::new(Cache::new(16 * 1024, RESOURCE_CACHE_ENTRIES)),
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

    pub fn set_video(&mut self, path: String, source: web_sys::Blob) {
        self.video.get_mut().remove(&path);
        self.local_video.insert(path, source);
    }

    pub async fn probe_video(&mut self, path: String) -> Result<(), JsError> {
        let input = self.local_video.get(&path).map_or_else(
            || JsValue::from_str(&path),
            |source| JsValue::from(source.clone()),
        );
        let source = ika::video::Source::probe(input)
            .await
            .map_err(|error| JsError::new(&format!("video '{path}': {error}")))?;
        let retained = path.len() + std::mem::size_of::<ika::video::Source>();
        self.video
            .get_mut()
            .insert(path, Arc::new(source), retained);
        Ok(())
    }

    pub async fn fetch(&mut self, path: String, budget: usize) -> Result<usize, JsError> {
        let window = web_sys::window()
            .ok_or_else(|| JsError::new("Ebi resource downloads require a browser window"))?;
        let overhead = path.len() + std::mem::size_of::<ResourceSnapshot>();
        let remaining = budget
            .checked_sub(overhead)
            .ok_or_else(|| JsError::new("Ebi resources exceed the browser download budget"))?;
        let reply = JsFuture::from(request(&window, &path)?)
            .await
            .map_err(|error| js_error(&format!("could not fetch '{path}'"), error))?;
        let reply = reply
            .dyn_into::<Response>()
            .map_err(|error| js_error("invalid Ebi resource response", error))?;
        if reply.status() == 404 && is_google_font_resource(&path) {
            if catalog(&path) && !reply.url().is_empty() {
                let _ = save_font(&path, 404, &[]).await;
            }
            self.downloaded.get_mut().insert(
                path,
                Arc::new(Err("remote resource returned HTTP 404".into())),
                overhead,
            );
            return Ok(overhead);
        }
        let bytes = response(&path, reply, remaining).await?;
        let size = bytes.len() + overhead;
        let fingerprint = digest(&bytes);
        self.downloaded
            .get_mut()
            .insert(path, Arc::new(Ok((Arc::new(bytes), fingerprint))), size);
        Ok(size)
    }
}

impl Sources for WebSources {
    fn open_video(&self, path: &str) -> Result<ika::video::Source, String> {
        if let Some(source) = self.video.borrow_mut().get(&path.to_owned()) {
            return Ok(source.as_ref().clone());
        }
        if is_remote(path) || self.local_video.contains_key(path) {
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
        let key = path.to_owned();
        if let Some(snapshot) = self.downloaded.borrow_mut().get(&key) {
            return snapshot.as_ref().clone();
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
    JsFuture::from(Promise::all(&fonts))
        .await
        .map_err(|error| js_error("Could not load the Ebi fonts", error))?;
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
    let window = web_sys::window()
        .ok_or_else(|| JsError::new("Ebi resource downloads require a browser window"))?;
    let urls = match face {
        WebFont::Sans => &URBANIST_FACES,
        WebFont::Monospace => &MONOSPACE_FACES,
        WebFont::Fallback => &FALLBACK_FACES,
    };
    let mut budget = ebi_data::Limits::default().max_bytes;
    let faces = read_faces(urls, request_faces(&window, urls)?, &mut budget).await?;
    ebi_data::font::register_font_faces(&faces).map_err(|error| JsError::new(&error))?;
    if face == WebFont::Monospace {
        register_editor_font(&window, &faces[0]).await?;
    }
    Ok(())
}

async fn register_editor_font(window: &Window, bytes: &[u8]) -> Result<(), JsError> {
    let editor = FontFace::new_with_u8_array(WebFont::Monospace.family(), bytes)
        .map_err(|error| js_error("could not create the editor font", error))?;
    JsFuture::from(
        editor
            .loaded()
            .map_err(|error| js_error("could not load the editor font", error))?,
    )
    .await
    .map_err(|error| js_error("could not load the editor font", error))?;
    let document = window
        .document()
        .ok_or_else(|| JsError::new("Ebi needs a browser document"))?;
    document
        .fonts()
        .add(&editor)
        .map_err(|error| js_error("could not register the editor font", error))?;
    Ok(())
}

fn request_faces(window: &Window, urls: &[&str]) -> Result<JsFuture, JsError> {
    let requests = urls
        .iter()
        .map(|url| request(window, url))
        .collect::<Result<Array, _>>()?;
    Ok(JsFuture::from(Promise::all(&requests)))
}

async fn read_faces(
    urls: &[&str],
    replies: JsFuture,
    budget: &mut usize,
) -> Result<Vec<Arc<Vec<u8>>>, JsError> {
    let replies = replies
        .await
        .map_err(|error| js_error("could not fetch the default Google Fonts", error))?;
    let mut faces = Vec::with_capacity(urls.len());
    for (url, reply) in urls.iter().zip(Array::from(&replies).iter()) {
        let reply = reply
            .dyn_into::<Response>()
            .map_err(|error| js_error("invalid Ebi font response", error))?;
        let bytes = response(url, reply, *budget).await?;
        *budget -= bytes.len();
        faces.push(Arc::new(bytes));
    }
    Ok(faces)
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
        .map_err(|error| js_error("could not request an Ebi resource", error))?;
    if !google_font {
        return Ok(window.fetch_with_request(&request));
    }
    let window = window.clone();
    Ok(future_to_promise(async move {
        let cached = match font_cache(&window).await {
            Some(cache) => JsFuture::from(cache.match_with_request(&request))
                .await
                .ok()
                .and_then(|response| response.dyn_into::<Response>().ok()),
            None => None,
        };
        if let Some(response) = &cached
            && (response.status() == 200
                || response
                    .headers()
                    .get("X-Ebi-Retry-After")
                    .ok()
                    .flatten()
                    .and_then(|value| value.parse::<f64>().ok())
                    .is_some_and(|expiry| expiry > Date::now()))
        {
            return Ok(Clone::clone(response).into());
        }
        JsFuture::from(window.fetch_with_request(&request))
            .await
            .or_else(|error| cached.map(Into::into).ok_or(error))
    }))
}

fn catalog(url: &str) -> bool {
    url.split(['?', '#'])
        .next()
        .is_some_and(|path| path.ends_with("/METADATA.pb"))
}

async fn font_cache(window: &Window) -> Option<web_sys::Cache> {
    let storage: JsValue = window.caches().ok()?.into();
    let storage: web_sys::CacheStorage = storage.dyn_into().ok()?;
    JsFuture::from(storage.open(FONT_CACHE))
        .await
        .ok()?
        .dyn_into()
        .ok()
}

async fn save_font(url: &str, status: u16, bytes: &[u8]) -> Option<()> {
    let window = web_sys::window()?;
    let cache = font_cache(&window).await?;
    let payload = Uint8Array::from(bytes);
    let options = ResponseInit::new();
    options.set_status(status);
    let entry = Response::new_with_opt_js_u8_array_and_init(Some(&payload), &options).ok()?;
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

    let entries: Array = JsFuture::from(cache.match_all())
        .await
        .ok()?
        .dyn_into()
        .ok()?;
    let mut remaining = ebi_data::Limits::default().max_bytes;
    for (index, cached) in entries.iter().rev().enumerate() {
        let cached: Response = cached.dyn_into().ok()?;
        let headers = cached.headers();
        let length = headers
            .get("Content-Length")
            .ok()
            .flatten()
            .and_then(|length| length.parse().ok());
        if let Some(left) = length.and_then(|length| remaining.checked_sub(length))
            && index < RESOURCE_CACHE_ENTRIES
        {
            remaining = left;
        } else if let Ok(Some(url)) = headers.get("X-Ebi-Font-Url") {
            let _ = JsFuture::from(cache.delete_with_str(&url)).await;
        }
    }
    Some(())
}

async fn response(url: &str, response: Response, budget: usize) -> Result<Vec<u8>, JsError> {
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
    let reader = body
        .get_reader()
        .dyn_into::<ReadableStreamDefaultReader>()
        .map_err(|error| js_error(&context, error))?;
    let mut bytes = Vec::new();
    loop {
        let chunk = JsFuture::from(reader.read())
            .await
            .map_err(|error| js_error(&context, error))?;
        if Reflect::get(&chunk, &JsValue::from_str("done"))
            .map_err(|error| js_error(&context, error))?
            .as_bool()
            == Some(true)
        {
            break;
        }
        let value = Reflect::get(&chunk, &JsValue::from_str("value"))
            .map_err(|error| js_error(&context, error))?;
        let chunk = Uint8Array::new(&value);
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
        let valid = if catalog(url) {
            std::str::from_utf8(&bytes)
                .is_ok_and(|text| text.lines().any(|line| line.starts_with("name: ")))
        } else {
            ebi_data::font::validate(&bytes).is_ok()
        };
        if valid {
            let _ = save_font(url, 200, &bytes).await;
        }
    }
    Ok(bytes)
}

fn js_error(context: &str, error: impl Into<JsValue>) -> JsError {
    let error = error.into();
    let message = error
        .as_string()
        .or_else(|| {
            Reflect::get(&error, &JsValue::from_str("message"))
                .ok()?
                .as_string()
        })
        .unwrap_or_else(|| format!("{error:?}"));
    JsError::new(&format!("{context}: {message}"))
}
