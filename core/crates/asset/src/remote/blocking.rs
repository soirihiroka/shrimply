use super::*;
use crate::{Asset, AssetSnapshot};
use reqwest::{Client, header, redirect::Policy};
use shrimply_resource_pipeline::{cache::Cache, fingerprint};
use std::{
    hash::Hash,
    io::{self, Read, Seek, SeekFrom},
    path::PathBuf,
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

const MAX_CACHE_BYTES: usize = 128 * 1024 * 1024;
const MAX_ENTRIES: usize = 128;
const DEFAULT_MAX_AGE: Duration = Duration::from_secs(30);
const MAX_MAX_AGE: Duration = Duration::from_secs(86_400);
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(20 * 60);
const BLOCK_BYTES: u64 = 2 * 1024 * 1024;
const BUDGET_ERR: &str = "remote asset exceeds its byte budget";

#[derive(Clone)]
pub struct Download {
    pub bytes: Arc<Vec<u8>>,
    pub fingerprint: String,
    pub content_type: Option<String>,
    etag: Option<String>,
    last_modified: Option<String>,
    expires: Instant,
    max_age: Option<Duration>,
}

type Slot<T> = tokio::sync::Mutex<Option<Arc<T>>>;

struct SlotCache<K, T>(OnceLock<Mutex<Cache<K, Slot<T>>>>);

impl<K: Clone + Eq + Hash, T> SlotCache<K, T> {
    const fn new() -> Self {
        Self(OnceLock::new())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Cache<K, Slot<T>>> {
        self.0
            .get_or_init(|| Mutex::new(Cache::new(MAX_CACHE_BYTES, MAX_ENTRIES)))
            .lock()
            .expect("HTTP asset cache poisoned")
    }

    fn slot(&self, key: &K, reservation: usize) -> Arc<Slot<T>> {
        let mut cache = self.lock();
        if let Some(slot) = cache.get(key) {
            return slot;
        }
        let slot = Arc::new(tokio::sync::Mutex::new(None));
        cache.insert(key.clone(), slot.clone(), reservation);
        slot
    }

    fn update_size(&self, key: K, slot: &Arc<Slot<T>>, size: usize) {
        let mut cache = self.lock();
        if cache
            .get(&key)
            .is_some_and(|current| Arc::ptr_eq(&current, slot))
        {
            cache.insert(key, slot.clone(), size);
        }
    }

    fn bytes(&self) -> usize {
        self.lock().usage().0
    }

    fn clear(&self) {
        self.lock().clear();
    }
}

static DOWNLOADS: SlotCache<String, Download> = SlotCache::new();
static RANGES: SlotCache<RangeKey, Range> = SlotCache::new();
static DISK_CACHE_DIRECTORY: OnceLock<PathBuf> = OnceLock::new();

pub fn set_disk_cache_directory(directory: PathBuf) {
    let _ = DISK_CACHE_DIRECTORY.set(directory);
}

pub fn cached_bytes() -> usize {
    DOWNLOADS.bytes() + RANGES.bytes()
}

pub fn clear_cache() {
    DOWNLOADS.clear();
    RANGES.clear();
}

pub fn load(url: &str, max_bytes: usize) -> Result<Arc<Download>, String> {
    shrimply_rpc::block_on(request_async(url, max_bytes, false)).map_err(|e| e.to_string())?
}

/// Hosts can explicitly revalidate; remote resources are never polled by file watchers.
pub fn refresh(url: &str, max_bytes: usize) -> Result<Arc<Download>, String> {
    shrimply_rpc::block_on(request_async(url, max_bytes, true)).map_err(|e| e.to_string())?
}

async fn read_response_limited(
    mut response: reqwest::Response,
    max_bytes: usize,
    reserve: usize,
) -> Result<Option<Vec<u8>>, reqwest::Error> {
    let mut out = Vec::with_capacity(reserve.min(max_bytes));
    while let Some(chunk) = response.chunk().await? {
        if out.len().saturating_add(chunk.len()) > max_bytes {
            return Ok(None);
        }
        out.extend_from_slice(&chunk);
    }
    Ok(Some(out))
}

/// Fetch the complete response for a project server capture.
pub fn copy_once(url: &str, mut destination: impl io::Write) -> Result<u64, String> {
    let url = normalized_url(url)?;
    let client = client()?.clone();
    shrimply_rpc::block_on(async move {
        let mut response = client
            .get(url)
            .header(header::ACCEPT_ENCODING, "identity")
            .timeout(CAPTURE_TIMEOUT)
            .send()
            .await
            .map_err(|e| e.without_url().to_string())?;
        if response.status() != reqwest::StatusCode::OK {
            return Err(format!(
                "HTTP {} while capturing a complete resource",
                response.status()
            ));
        }
        let mut total = 0_u64;
        while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
            destination.write_all(&chunk).map_err(|e| e.to_string())?;
            total += chunk.len() as u64;
        }
        Ok(total)
    })
    .map_err(|e| e.to_string())?
}

/// Expire an observed URL without network I/O.
pub fn invalidate(url: &str) -> Result<(), String> {
    let url = canonical_url(url)?;
    RANGES.lock().remove(&probe_key(url.as_str().into()));
    let slot = DOWNLOADS.lock().get(&url);
    if let Some(slot) = slot {
        if let Ok(mut guard) = slot.try_lock()
            && let Some(previous) = guard.as_mut()
        {
            Arc::make_mut(previous).expires = Instant::now();
        } else {
            DOWNLOADS.lock().remove(&url);
        }
    }
    Ok(())
}

fn client() -> Result<&'static Client, String> {
    static CLIENT: OnceLock<Result<Client, String>> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            Client::builder()
                .user_agent(concat!("shrimply/", env!("CARGO_PKG_VERSION")))
                .timeout(TIMEOUT)
                .redirect(Policy::custom(|attempt| {
                    if attempt.previous().first().is_some_and(|url| {
                        url.host_str() == Some("fonts.gstatic.com")
                            || url.host_str() == Some("raw.githubusercontent.com")
                                && url.path().starts_with("/google/fonts/main/")
                    }) {
                        attempt.stop()
                    } else {
                        Policy::default().redirect(attempt)
                    }
                }))
                .build()
                .map_err(|e| e.to_string())
        })
        .as_ref()
        .map_err(Clone::clone)
}

fn header_str(headers: &header::HeaderMap, name: header::HeaderName) -> Option<&str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

fn cache_policy(
    headers: &header::HeaderMap,
    previous_max_age: Option<Duration>,
) -> (bool, Option<Duration>, Instant) {
    let (mut no_store, mut no_cache, mut parsed_age) = (false, false, None);
    for part in headers
        .get_all(header::CACHE_CONTROL)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(',').map(str::trim))
    {
        if part.eq_ignore_ascii_case("no-store") {
            no_store = true;
        } else if part.eq_ignore_ascii_case("no-cache") {
            no_cache = true;
        } else if parsed_age.is_none()
            && let Some((name, age)) = part.split_once('=')
            && name.trim().eq_ignore_ascii_case("max-age")
        {
            parsed_age = age.trim().trim_matches('"').parse::<u64>().ok();
        }
    }
    let max_age = if no_store || no_cache {
        Some(Duration::ZERO)
    } else {
        parsed_age.map(Duration::from_secs).or(previous_max_age)
    };
    let age = header_str(headers, header::AGE)
        .and_then(|v| v.parse::<u64>().ok())
        .map_or(Duration::ZERO, Duration::from_secs);
    let remaining = max_age.map_or(DEFAULT_MAX_AGE, |d| d.saturating_sub(age).min(MAX_MAX_AGE));
    (no_store, max_age, Instant::now() + remaining)
}

fn google_font_disk_cache_path(url: &str) -> Option<PathBuf> {
    if !is_google_font_resource(url) {
        return None;
    }
    let root = DISK_CACHE_DIRECTORY.get().cloned().or_else(|| {
        #[cfg(target_os = "linux")]
        {
            std::env::var_os("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
                .map(|dir| dir.join("shrimply/google-fonts-ebi"))
        }
        #[cfg(target_os = "macos")]
        {
            std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join("Library/Caches/Shrimply/google-fonts-ebi"))
        }
        #[cfg(windows)]
        {
            std::env::var_os("LOCALAPPDATA")
                .map(|dir| PathBuf::from(dir).join("Shrimply").join("google-fonts-ebi"))
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        {
            None
        }
    })?;
    Some(root.join(fingerprint::digest(url.as_bytes())))
}

fn download_bytes(url: &str, d: &Download) -> usize {
    let headers: usize = [&d.content_type, &d.etag, &d.last_modified]
        .into_iter()
        .flatten()
        .map(String::len)
        .sum();
    d.bytes.len()
        + 2 * url.len()
        + d.fingerprint.len()
        + headers
        + size_of::<Download>()
        + size_of::<Slot<Download>>()
}

async fn request_async(
    url: &str,
    max_bytes: usize,
    refresh: bool,
) -> Result<Arc<Download>, String> {
    let client = client()?;
    let url = canonical_url(url)?;
    let slot = DOWNLOADS.slot(&url, size_of::<Slot<Download>>() + url.len());
    // Only requests for this URL serialize. Other assets load independently.
    let mut retained = slot.lock().await;
    if refresh && let Some(previous) = retained.as_mut() {
        Arc::make_mut(previous).expires = Instant::now();
    }
    let check_budget = |len: usize| {
        (len <= max_bytes)
            .then_some(())
            .ok_or_else(|| BUDGET_ERR.to_string())
    };
    if let Some(previous) = retained.as_ref()
        && !refresh
        && Instant::now() < previous.expires
    {
        check_budget(previous.bytes.len())?;
        return Ok(previous.clone());
    }
    let disk_path = google_font_disk_cache_path(&url);
    if !refresh
        && let Some(path) = &disk_path
        && let Ok(bytes) = tokio::fs::read(path).await
        && !bytes.is_empty()
        && bytes.len() <= max_bytes
    {
        let cached = Arc::new(Download {
            fingerprint: fingerprint::digest(&bytes),
            bytes: Arc::new(bytes),
            content_type: None,
            etag: None,
            last_modified: None,
            expires: Instant::now() + MAX_MAX_AGE,
            max_age: Some(MAX_MAX_AGE),
        });
        *retained = Some(cached.clone());
        let size = download_bytes(&url, &cached);
        DOWNLOADS.update_size(url, &slot, size);
        return Ok(cached);
    }
    let mut req = client.get(&url);
    if let Some(previous) = retained.as_ref() {
        if let Some(etag) = &previous.etag {
            req = req.header(header::IF_NONE_MATCH, etag);
        } else if let Some(modified) = &previous.last_modified {
            req = req.header(header::IF_MODIFIED_SINCE, modified);
        }
    }
    let response = req
        .send()
        .await
        .map_err(|e| format!("could not download asset '{url}': {e}"))?;
    let status = response.status();
    let headers = response.headers().clone();
    let not_modified = status == reqwest::StatusCode::NOT_MODIFIED;
    let previous_max_age = not_modified
        .then(|| retained.as_ref().and_then(|p| p.max_age))
        .flatten();
    let (no_store, max_age, expires) = cache_policy(&headers, previous_max_age);
    let mut content_type = header_str(&headers, header::CONTENT_TYPE).map(str::to_owned);
    let mut etag = header_str(&headers, header::ETAG).map(str::to_owned);
    let mut last_modified = header_str(&headers, header::LAST_MODIFIED).map(str::to_owned);
    let (bytes, digest) = if not_modified {
        let previous = retained
            .as_ref()
            .ok_or("server returned HTTP304 without a cached asset")?;
        check_budget(previous.bytes.len())?;
        content_type = content_type.or_else(|| previous.content_type.clone());
        etag = etag.or_else(|| previous.etag.clone());
        last_modified = last_modified.or_else(|| previous.last_modified.clone());
        (previous.bytes.clone(), previous.fingerprint.clone())
    } else {
        if !status.is_success() {
            return Err(format!("could not download asset '{url}': HTTP {status}"));
        }
        if response
            .content_length()
            .is_some_and(|length| length > max_bytes as u64)
        {
            return Err(BUDGET_ERR.into());
        }
        let bytes = read_response_limited(response, max_bytes, 0)
            .await
            .map_err(|e| format!("could not read remote asset '{url}': {e}"))?
            .ok_or(BUDGET_ERR)?;
        let digest = fingerprint::digest(&bytes);
        (Arc::new(bytes), digest)
    };
    let downloaded = Arc::new(Download {
        bytes,
        fingerprint: digest,
        content_type,
        etag,
        last_modified,
        expires,
        max_age,
    });
    if no_store {
        *retained = None;
    } else {
        if !not_modified
            && let Some(path) = disk_path
            && let Some(parent) = path.parent()
            && tokio::fs::create_dir_all(parent).await.is_ok()
        {
            let data = downloaded.bytes.clone();
            let _ = tokio::task::spawn_blocking(move || crate::write_atomic(&path, &data)).await;
        }
        *retained = Some(downloaded.clone());
        let size = download_bytes(&url, &downloaded);
        DOWNLOADS.update_size(url, &slot, size);
    }
    Ok(downloaded)
}

#[derive(Clone, Eq, Hash, PartialEq)]
struct RangeKey {
    url: Arc<str>,
    revision: Option<Arc<str>>,
    start: u64,
    end: u64,
}

fn probe_key(url: Arc<str>) -> RangeKey {
    RangeKey {
        url,
        revision: None,
        start: 0,
        end: 0,
    }
}

struct Range {
    bytes: Vec<u8>,
    length: u64,
    validator: Option<header::HeaderValue>,
    expires: Instant,
    unvalidated_revision: u64,
}

struct Revision {
    url: Arc<str>,
    identity: Arc<str>,
    length: u64,
    validator: Option<header::HeaderValue>,
}

struct RangeReader {
    source: Arc<Revision>,
    position: u64,
    block: Option<(u64, Arc<Range>)>,
}

/// Open a finite HTTP asset that supports byte ranges.
pub fn open_seekable(url: &str) -> Result<AssetSnapshot, String> {
    let url: Arc<str> = canonical_url(url)?.into();
    let probe = load_range(probe_key(url.clone()), None).map_err(|e| e.to_string())?;
    let identity: Arc<str> = match &probe.validator {
        Some(v) => format!("{}:{}", probe.length, fingerprint::digest(v.as_bytes())).into(),
        None => format!("unvalidated-{}", probe.unvalidated_revision).into(),
    };
    let mut asset = Asset::new(format!("{url}#{identity}"));
    let source = Arc::new(Revision {
        url,
        identity,
        length: probe.length,
        validator: probe.validator.clone(),
    });
    asset.bind_reader(source.length, move || {
        Ok(Box::new(RangeReader {
            source: source.clone(),
            position: 0,
            block: None,
        }))
    });
    asset.snapshot()
}

fn load_range(key: RangeKey, validator: Option<&header::HeaderValue>) -> io::Result<Arc<Range>> {
    let validator_owned = validator.cloned();
    shrimply_rpc::block_on(load_range_async(key, validator_owned))?
}

async fn load_range_async(
    key: RangeKey,
    validator: Option<header::HeaderValue>,
) -> io::Result<Arc<Range>> {
    let expected = (key.end - key.start + 1) as usize;
    let slot = RANGES.slot(&key, expected + key.url.len() + size_of::<Range>());
    let mut state = slot.lock().await;
    if let Some(cached) = state.as_ref()
        && Instant::now() < cached.expires
    {
        return Ok(cached.clone());
    }
    let (start, end) = (key.start, key.end);
    // Some CDNs expose unquoted ETags; If-Range would force a full response, so verify below.
    let response = client()
        .map_err(io::Error::other)?
        .get(key.url.as_ref())
        .header(header::RANGE, format!("bytes={start}-{end}"))
        .header(header::ACCEPT_ENCODING, "identity")
        .send()
        .await
        .map_err(io::Error::other)?;
    if response.status() != reqwest::StatusCode::PARTIAL_CONTENT {
        return Err(io::Error::other(format!(
            "video source did not serve the requested byte range (HTTP {})",
            response.status()
        )));
    }
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid video Content-Range");
    let headers = response.headers().clone();
    let (no_store, _, expires) = cache_policy(&headers, None);
    let (bounds, length) = header_str(&headers, header::CONTENT_RANGE)
        .and_then(|v| v.strip_prefix("bytes "))
        .and_then(|v| v.split_once('/'))
        .ok_or_else(invalid)?;
    let (first, last) = bounds.split_once('-').ok_or_else(invalid)?;
    let total = length.parse::<u64>().map_err(|_| invalid())?;
    if first.parse() != Ok(start)
        || last.parse() != Ok(end)
        || end >= total
        || end
            .checked_sub(start)
            .is_none_or(|span| span >= BLOCK_BYTES)
    {
        return Err(invalid());
    }
    let observed = headers
        .get(header::ETAG)
        .filter(|etag| !etag.as_bytes().starts_with(b"W/"))
        .or_else(|| headers.get(header::LAST_MODIFIED))
        .cloned();
    if validator.is_some() && observed != validator {
        return Err(io::Error::other(
            "video source changed during byte-range read",
        ));
    }
    let bytes = read_response_limited(response, expected, expected)
        .await
        .map_err(io::Error::other)?
        .filter(|b| b.len() == expected)
        .ok_or_else(invalid)?;
    static UNVALIDATED: AtomicU64 = AtomicU64::new(0);
    let unvalidated_revision = if key.revision.is_none() && observed.is_none() {
        UNVALIDATED.fetch_add(1, Ordering::Relaxed)
    } else {
        0
    };
    let data = Arc::new(Range {
        bytes,
        length: total,
        validator: observed,
        expires,
        unvalidated_revision,
    });
    *state = (!no_store).then(|| data.clone());
    Ok(data)
}

impl Read for RangeReader {
    fn read(&mut self, output: &mut [u8]) -> io::Result<usize> {
        if output.is_empty() || self.position >= self.source.length {
            return Ok(0);
        }
        let start = self.position / BLOCK_BYTES * BLOCK_BYTES;
        if self
            .block
            .as_ref()
            .is_none_or(|(offset, _)| start != *offset)
        {
            let end = start.saturating_add(BLOCK_BYTES).min(self.source.length) - 1;
            let block = load_range(
                RangeKey {
                    url: self.source.url.clone(),
                    revision: Some(self.source.identity.clone()),
                    start,
                    end,
                },
                self.source.validator.as_ref(),
            )?;
            if block.length != self.source.length {
                return Err(io::Error::other("video source changed size during read"));
            }
            self.block = Some((start, block));
        }
        let available = &self.block.as_ref().expect("range was loaded").1.bytes
            [(self.position - start) as usize..];
        let read = output.len().min(available.len());
        output[..read].copy_from_slice(&available[..read]);
        self.position += read as u64;
        Ok(read)
    }
}

impl Seek for RangeReader {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.position = match position {
            SeekFrom::Start(position) => Some(position),
            SeekFrom::Current(offset) => self.position.checked_add_signed(offset),
            SeekFrom::End(offset) => self.source.length.checked_add_signed(offset),
        }
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid video seek"))?;
        Ok(self.position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Seek, SeekFrom, Write},
        net::{TcpListener, TcpStream},
        sync::atomic::{AtomicUsize, Ordering},
    };
    fn read_request(stream: &mut TcpStream) -> String {
        let mut request = String::new();
        let mut input = BufReader::new(stream);
        loop {
            let mut line = String::new();
            let count = input.read_line(&mut line).unwrap();
            request.push_str(&line);
            if count == 0 || line == "\r\n" {
                return request.to_ascii_lowercase();
            }
        }
    }

    #[test]
    fn remote_video_reuses_probes_and_both_ranges_with_unquoted_etags() {
        exercise_range_cache("ETag: bare-etag\r\nAge: 26000\r\n");
        exercise_range_cache(
            "ETag: W/\"weak-etag\"\r\nCache-Control: public, max-age=31536000\r\nAge: 30000\r\n",
        );
    }

    fn exercise_range_cache(headers: &'static str) {
        const BLOCK: u64 = 2 * 1024 * 1024;
        let length = BLOCK + 5;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/video.webm", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            for (start, end, byte) in [(0, 0, 7), (0, BLOCK - 1, 7), (BLOCK, length - 1, 9)] {
                let mut stream = listener.accept().unwrap().0;
                let request = read_request(&mut stream);
                assert!(request.contains(&format!("range: bytes={start}-{end}\r\n")));
                assert!(!request.contains("if-range:"));
                let size = end - start + 1;
                write!(
                    stream,
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{end}/{length}\r\nContent-Length: {size}\r\n{headers}Connection: close\r\n\r\n"
                ).unwrap();
                stream.write_all(&vec![byte; size as usize]).unwrap();
            }
        });
        for _ in 0..2 {
            let asset = open_seekable(&url).unwrap();
            let mut reader = asset.open_reader().unwrap();
            for (position, expected) in [(0, 7), (BLOCK, 9), (0, 7)] {
                reader.seek(SeekFrom::Start(position)).unwrap();
                let mut byte = [0];
                reader.read_exact(&mut byte).unwrap();
                assert_eq!(byte, [expected]);
            }
        }
        server.join().unwrap();
    }

    #[test]
    fn remote_images_share_downloads_and_revalidate_etags_without_polling() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/image.svg", listener.local_addr().unwrap());
        let version = Arc::new(AtomicUsize::new(1));
        let current = version.clone();
        let requests = Arc::new(AtomicUsize::new(0));
        let seen = requests.clone();
        let server = std::thread::spawn(move || {
            for stream in listener.incoming().take(3) {
                let mut stream = stream.unwrap();
                let request = read_request(&mut stream);
                seen.fetch_add(1, Ordering::SeqCst);
                let version = current.load(Ordering::SeqCst);
                let etag = format!("\"v{version}\"");
                if request.contains(&format!("if-none-match: {etag}")) {
                    write!(stream,"HTTP/1.1 304 Not Modified\r\nETag: {etag}\r\nCache-Control: max-age=60\r\nConnection: close\r\n\r\n").unwrap();
                } else {
                    let body = format!(
                        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{version}\" height=\"1\"/>"
                    );
                    write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\nETag: {etag}\r\nCache-Control: max-age=60\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
                }
            }
        });
        let first = load(&url, 4096).unwrap();
        let again = load(&url, 4096).unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        assert_eq!(requests.load(Ordering::SeqCst), 1);
        assert!(
            load(&url, 1).is_err(),
            "cached bodies still obey each caller's limit"
        );
        let unchanged = refresh(&url, 4096).unwrap();
        assert!(Arc::ptr_eq(&first.bytes, &unchanged.bytes));
        version.store(2, Ordering::SeqCst);
        let changed = refresh(&url, 4096).unwrap();
        assert_ne!(changed.fingerprint, first.fingerprint);
        assert_eq!(requests.load(Ordering::SeqCst), 3);
        server.join().unwrap();
        let obsolete = Arc::downgrade(&first.bytes);
        drop(first);
        drop(again);
        drop(unchanged);
        assert!(
            obsolete.upgrade().is_none(),
            "revalidation keeps only the current body, not an ETag history"
        );
    }
    #[test]
    fn remote_image_protocols_are_explicit() {
        assert!(
            canonical_url("ftp://example.com/image.png")
                .unwrap_err()
                .contains("http")
        );
        assert_eq!(
            canonical_url("https://example.com/image.svg#view").unwrap(),
            "https://example.com/image.svg"
        );
    }
}
