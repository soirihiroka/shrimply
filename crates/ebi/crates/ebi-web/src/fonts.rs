use ebi_core::{cache::Cache, digest};
use ebi_runtime::ebi_lang::{
    MemorySources, Sources,
    source::{is_google_font_resource, is_remote},
};
use js_sys::{Array, Promise, Reflect, Uint8Array};
use std::{
    cell::{OnceCell, RefCell},
    collections::BTreeSet,
    sync::Arc,
};
use wasm_bindgen::{JsCast, JsError, JsValue};
use wasm_bindgen_futures::JsFuture;
use web_sys::{
    FontFace, ReadableStreamDefaultReader, Request, RequestInit, RequestRedirect, Response, Window,
};

const DEFAULT_FAMILY: &str = "JetBrains Mono";
pub(super) const RESOURCE_CACHE_ENTRIES: usize = 64;
// TrueType URLs from the Google Fonts CSS API, including the extended character sets.
const DEFAULT_FACES: [&str; 4] = [
    "https://fonts.gstatic.com/s/jetbrainsmono/v24/tDbY2o-flEEny0FZhsfKu5WU4zr3E_BX0PnT8RD8yKxjPQ.ttf",
    "https://fonts.gstatic.com/s/jetbrainsmono/v24/tDbY2o-flEEny0FZhsfKu5WU4zr3E_BX0PnT8RD8L6tjPQ.ttf",
    "https://fonts.gstatic.com/s/jetbrainsmono/v24/tDba2o-flEEny0FZhsfKu5WU4xD-IQ-PuZJJXxfpAO-LflOQ.ttf",
    "https://fonts.gstatic.com/s/jetbrainsmono/v24/tDba2o-flEEny0FZhsfKu5WU4xD-IQ-PuZJJXxfpAO9seVOQ.ttf",
];

type ResourceSnapshot = (Arc<Vec<u8>>, String);

thread_local! {
    static DEFAULTS: OnceCell<()> = const { OnceCell::new() };
}

pub(super) struct WebSources {
    pub local: MemorySources,
    downloaded: RefCell<Cache<String, Result<ResourceSnapshot, String>>>,
    missing: RefCell<BTreeSet<String>>,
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
        }
    }
}

impl WebSources {
    pub fn take_missing(&mut self) -> BTreeSet<String> {
        std::mem::take(self.missing.get_mut())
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
        if reply.status() == 404 {
            self.downloaded.get_mut().insert(
                path,
                Arc::new(Err("remote resource returned HTTP 404".into())),
                overhead,
            );
            return Ok(overhead);
        }
        let bytes = response(&path, reply.into(), remaining).await?;
        let size = bytes.len() + overhead;
        let fingerprint = digest(&bytes);
        self.downloaded
            .get_mut()
            .insert(path, Arc::new(Ok((Arc::new(bytes), fingerprint))), size);
        Ok(size)
    }
}

impl Sources for WebSources {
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
    if DEFAULTS.with(|fonts| fonts.get().is_some()) {
        return Ok(());
    }
    let window = web_sys::window()
        .ok_or_else(|| JsError::new("Ebi resource downloads require a browser window"))?;
    let requests = DEFAULT_FACES
        .into_iter()
        .map(|url| request(&window, url))
        .collect::<Result<Array, _>>()?;
    let replies = JsFuture::from(Promise::all(&requests))
        .await
        .map_err(|error| js_error("could not fetch JetBrains Mono from Google Fonts", error))?;
    let mut faces = Vec::with_capacity(DEFAULT_FACES.len());
    let mut budget = ebi_data::Limits::default().max_bytes;
    for (url, reply) in DEFAULT_FACES.into_iter().zip(Array::from(&replies).iter()) {
        let bytes = response(url, reply, budget).await?;
        budget -= bytes.len();
        faces.push(Arc::new(bytes));
    }
    if DEFAULTS.with(|fonts| fonts.get().is_some()) {
        return Ok(());
    }
    let editor = FontFace::new_with_u8_array(DEFAULT_FAMILY, &faces[0])
        .map_err(|error| js_error("could not create the editor font", error))?;
    JsFuture::from(
        editor
            .loaded()
            .map_err(|error| js_error("could not load the editor font", error))?,
    )
    .await
    .map_err(|error| js_error("could not load the editor font", error))?;
    if DEFAULTS.with(|fonts| fonts.get().is_some()) {
        return Ok(());
    }
    let document = window
        .document()
        .ok_or_else(|| JsError::new("Ebi needs a browser document"))?;
    document
        .fonts()
        .add(&editor)
        .map_err(|error| js_error("could not register the editor font", error))?;
    ebi_data::font::configure_web_fonts(DEFAULT_FAMILY, faces)
        .map_err(|error| JsError::new(&error))?;
    DEFAULTS.with(|fonts| {
        let _ = fonts.set(());
    });
    Ok(())
}

fn request(window: &Window, url: &str) -> Result<Promise, JsError> {
    let options = RequestInit::new();
    if is_google_font_resource(url) || DEFAULT_FACES.contains(&url) {
        options.set_redirect(RequestRedirect::Error);
    }
    let request = Request::new_with_str_and_init(url, &options)
        .map_err(|error| js_error("could not request an Ebi resource", error))?;
    Ok(window.fetch_with_request(&request))
}

async fn response(url: &str, reply: JsValue, budget: usize) -> Result<Vec<u8>, JsError> {
    let context = format!("could not load resource '{url}'");
    let response = reply
        .dyn_into::<Response>()
        .map_err(|error| js_error(&context, error))?;
    if !response.ok() {
        return Err(JsError::new(&format!(
            "{context}: HTTP {}",
            response.status()
        )));
    }
    let reader = response
        .body()
        .ok_or_else(|| JsError::new(&format!("{context}: empty response")))?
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
            return Ok(bytes);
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
